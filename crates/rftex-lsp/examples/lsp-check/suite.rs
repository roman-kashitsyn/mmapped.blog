//! Exercises the LSP 3.17 lifecycle and JSON-RPC envelope without language fixtures.

use std::error::Error;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{self, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
const LIMIT: Duration = Duration::from_secs(15);

struct Client {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Client {
    fn send(&mut self, mut message: Value) -> Result<()> {
        message["jsonrpc"] = json!("2.0");
        let body = message.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len())?;
        self.input.flush()?;
        Ok(())
    }

    // Inspect the wire format directly so deserialization cannot hide missing fields.
    fn read(&mut self) -> Result<Value> {
        let mut length = None;
        loop {
            let mut line = String::new();
            if self.output.by_ref().take(8192).read_line(&mut line)? == 0 {
                return Err("server closed stdout before replying".into());
            }
            let header = line
                .strip_suffix("\r\n")
                .ok_or("malformed or oversized header")?;
            if header.is_empty() {
                break;
            }
            let (key, value) = header.split_once(':').ok_or("invalid header")?;
            if key.eq_ignore_ascii_case("Content-Length") {
                if length.is_some() {
                    return Err("duplicate Content-Length".into());
                }
                length = Some(value.trim().parse::<usize>()?);
            }
        }
        let size = length.ok_or("missing Content-Length")?;
        if size > 16 * 1024 * 1024 {
            return Err("message exceeds tester's 16 MiB limit".into());
        }
        let mut body = vec![0; size];
        self.output.read_exact(&mut body)?;
        let message: Value = serde_json::from_slice(&body)?;
        if message["jsonrpc"] != "2.0" {
            return Err(format!("invalid JSON-RPC version in {message}").into());
        }
        Ok(message)
    }

    fn request(&mut self, id: Value, method: &str, params: Value) -> Result<Value> {
        let mut request = json!({"id":id,"method":method});
        if !params.is_null() {
            request["params"] = params;
        }
        self.send(request)?;
        loop {
            let msg = self.read()?;
            if let Some(name) = msg.get("method") {
                if msg.get("result").is_some() || msg.get("error").is_some() {
                    return Err(format!("unexpected response fields in {msg}").into());
                }
                let name = name.as_str().ok_or("non-string method")?;
                if method == "initialize" {
                    let permitted = match msg.get("id") {
                        Some(_) => name == "window/showMessageRequest",
                        None => matches!(
                            name,
                            "window/showMessage" | "window/logMessage" | "telemetry/event"
                        ),
                    };
                    if !permitted {
                        return Err(format!("unexpected {name} during initialization").into());
                    }
                }
                if let Some(id) = msg.get("id") {
                    let reply = if name == "window/showMessageRequest" {
                        json!({"id":id,"result":null})
                    } else {
                        json!({"id":id,"error":{"code":-32601,"message":"Unsupported method"}})
                    };
                    self.send(reply)?;
                }
                continue;
            }
            if msg["id"] != id || msg.get("error").is_some() == msg.get("result").is_some() {
                return Err(format!("{method}: invalid response for id {id}: {msg}").into());
            }
            return Ok(msg);
        }
    }

    fn expect_error(&mut self, method: &str, params: Value, code: i32) -> Result<()> {
        let msg = self.request(json!("probe-😀"), method, params)?;
        if msg["error"]["code"] != code || !msg["error"]["message"].is_string() {
            return Err(format!("{method}: expected error {code}, received {msg}").into());
        }
        Ok(())
    }

    fn initialize(&mut self) -> Result<Value> {
        let msg = self.request(
            json!(1),
            "initialize",
            json!({
                "processId":process::id(), "rootUri":null, "capabilities":{}
            }),
        )?;
        if !msg["result"]["capabilities"].is_object() {
            return Err(format!("expected server capabilities, received {msg}").into());
        }
        self.send(json!({"method":"initialized","params":{}}))?;
        Ok(msg["result"]["capabilities"].clone())
    }

    fn shutdown(&mut self) -> Result<()> {
        let response = self.request(json!(2), "shutdown", Value::Null)?;
        if response.get("result") != Some(&Value::Null) {
            return Err(format!("expected null shutdown result, received {response}").into());
        }
        Ok(())
    }
}

type Probe = fn(&mut Client) -> Result<()>;

// Keep stdin open until the process exits so EOF cannot masquerade as handling exit.
fn check(command: &[OsString], probe: Probe, expected: i32) -> Result<()> {
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Early exit probes intentionally trigger errors on the server.
        .stderr(if cfg!(test) && expected == 1 {
            Stdio::null()
        } else {
            Stdio::inherit()
        })
        .spawn()?;
    let mut client = Client {
        input: child.stdin.take().unwrap(),
        output: BufReader::new(child.stdout.take().unwrap()),
    };
    let (tx, rx) = mpsc::channel();
    let deadline = Instant::now() + LIMIT;
    thread::spawn(move || {
        let result = probe(&mut client).and_then(|()| client.send(json!({"method":"exit"})));
        let _ = tx.send((client, result));
    });
    let result = (|| -> Result<()> {
        let (_client, result) = rx.recv_timeout(LIMIT)?;
        result?;
        loop {
            if let Some(status) = child.try_wait()? {
                if status.code() != Some(expected) {
                    return Err(format!("expected exit code {expected}, got {status}").into());
                }
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("server did not exit".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub fn run(command: &[OsString]) -> bool {
    let cases: &[(&str, Probe, i32)] = &[
        (
            "initialize, shutdown and exit",
            |c| {
                c.initialize()?;
                c.shutdown()
            },
            0,
        ),
        ("exit before initialize", |_| Ok(()), 1),
        ("exit without shutdown", |c| c.initialize().map(|_| ()), 1),
        (
            "request before initialize",
            |c| {
                c.expect_error("workspace/symbol", json!({"query":"x"}), -32002)?;
                c.initialize()?;
                c.shutdown()
            },
            0,
        ),
        (
            "unknown notification and request",
            |c| {
                c.initialize()?;
                c.send(json!({"method":"$/unknown","params":{}}))?;
                c.expect_error("$/unknown", json!({}), -32601)?;
                c.shutdown()
            },
            0,
        ),
        (
            "invalid definition parameters when supported",
            |c| {
                let capabilities = c.initialize()?;
                let provider = &capabilities["definitionProvider"];
                if provider == true || provider.is_object() {
                    c.expect_error(
                        "textDocument/definition",
                        json!({"position":"invalid"}),
                        -32602,
                    )?;
                } else {
                    println!("  definitionProvider unavailable, skipping parameter check");
                }
                c.shutdown()
            },
            0,
        ),
        (
            "request after shutdown",
            |c| {
                c.initialize()?;
                c.shutdown()?;
                c.expect_error("workspace/symbol", json!({"query":"x"}), -32600)
            },
            0,
        ),
    ];
    let mut passed = true;
    for &(name, probe, expected) in cases {
        match check(command, probe, expected) {
            Ok(()) => println!("PASS {name}"),
            Err(err) => {
                eprintln!("FAIL {name}: {err}");
                passed = false;
            }
        }
    }
    passed
}
