#[path = "../examples/lsp-check/suite.rs"]
mod suite;

#[test]
fn stdio_compliance() {
    assert!(suite::run(&[env!("CARGO_BIN_EXE_rftex-lsp").into()]));
}
