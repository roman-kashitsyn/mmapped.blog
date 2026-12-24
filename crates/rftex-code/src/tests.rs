use rftex_doc::document::{HighlightRole as Role, Inline, MathDisplay};

fn s(text: &str) -> Inline {
    Inline::Str(text.to_string())
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Keyword => "kw",
        Role::Defun => "defun",
        Role::String => "str",
        Role::Comment => "comment",
        Role::Variable => "var",
        Role::Typedef => "typedef",
        Role::Identifier => "id",
    }
}

/// A compact view of highlighted inlines: `<role:text>` for a span.
fn dump(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Str(text) => text.clone(),
            Inline::Highlighted(role, body) => format!("<{}:{}>", role_name(*role), dump(body)),
            Inline::Strong(body) => format!("{{b:{}}}", dump(body)),
            Inline::Anchor(id) => format!("{{anchor:{id}}}"),
            Inline::CircledRef(n) => format!("{{circled:{n}}}"),
            Inline::Link { url, body } => format!("{{link:{url}:{}}}", dump(body)),
            _ => "{inline}".to_string(),
        })
        .collect()
}

fn highlight(classes: &[&str], body: Vec<Inline>) -> Vec<Inline> {
    let classes: Vec<String> = classes.iter().map(|class| class.to_string()).collect();
    super::highlight(&classes, &body).unwrap_or(body)
}

#[track_caller]
fn check(language: &str, source: &str, expected: &str) {
    assert_eq!(
        dump(&highlight(&[language], vec![s(source)])),
        expected,
        "{source}"
    );
}

#[test]
fn unknown_languages_stay_unchanged() {
    let body = vec![s("func main() {}")];
    assert_eq!(highlight(&["good"], body.clone()), body);
    assert_eq!(highlight(&["golang"], body.clone()), body);
}

#[test]
fn go() {
    check(
        "go",
        "package main\n// hi\nvar msg = \"ok\"\n",
        "<kw:package> <id:main>\n<comment:// hi>\n<kw:var> <var:msg> = <str:\"ok\">\n",
    );
    check(
        "go",
        "func (s *Server) Serve(n int) error { x := n; return nil }",
        "<kw:func> (<var:s> *<id:Server>) <defun:Serve>(<var:n> <id:int>) <id:error> \
         { <var:x> := <id:n>; <kw:return> nil }",
    );
    check(
        "go",
        "type Server struct{}",
        "<kw:type> <typedef:Server> <kw:struct>{}",
    );
}

#[test]
fn rust() {
    check(
        "rust",
        "pub fn add(x: i32, mut y: i32) -> i32 { let z = x; z }",
        "<kw:pub> <kw:fn> <defun:add>(<var:x>: <id:i32>, <kw:mut> <var:y>: <id:i32>) -> <id:i32> \
         { <kw:let> <var:z> = <id:x>; <id:z> }",
    );
    check(
        "rust",
        "fn new(&self) -> Self { self }",
        "<kw:fn> <defun:new>(&<kw:self>) -> <kw:Self> { <kw:self> }",
    );
    check(
        "rust",
        "fn f() -> Self::Target { Self(Self::new()) }",
        "<kw:fn> <defun:f>() -> <kw:Self>::<id:Target> { <kw:Self>(<kw:Self>::<id:new>()) }",
    );
    check(
        "rust",
        "const S: &'static str = if true { \"a\" } else { \"b\" };",
        "<kw:const> <var:S>: &'<kw:static> <id:str> = <kw:if> <kw:true> { <str:\"a\"> } \
         <kw:else> { <str:\"b\"> };",
    );
    check(
        "rust",
        "struct Server<T> { value: T }",
        "<kw:struct> <typedef:Server><<id:T>> { <id:value>: <id:T> }",
    );
    check(
        "rust",
        "// one\n/* two */ \"three\"",
        "<comment:// one>\n<comment:/* two */> <str:\"three\">",
    );
}

#[test]
fn rust_contextual_keywords_in_macros_are_names() {
    check(
        "rust",
        "fn f() { X::default(); m!(X::default()); }",
        "<kw:fn> <defun:f>() { <id:X>::<id:default>(); <id:m>!(<id:X>::default()); }",
    );
    check(
        "rust",
        "impl A for B { default fn f() {} }",
        "<kw:impl> <id:A> <kw:for> <id:B> { <kw:default> <kw:fn> <defun:f>() {} }",
    );
}

#[test]
fn scala_interpolations_are_code() {
    check(
        "scala",
        "val s = s\"count=${n + 1}\"",
        "<kw:val> s = <str:s\"count=$>{n + 1}<str:\">",
    );
}

#[test]
fn rust_function_without_its_end() {
    check(
        "rust",
        "#[update]\nasync fn observe() -> Report {\n    let f = faulty();\n",
        "#[<id:update>]\n<kw:async> <kw:fn> <defun:observe>() -> <id:Report> {\n    \
         <kw:let> <var:f> = <id:faulty>();\n",
    );
    check(
        "rust",
        "pub fn get<T>(x: T) -> T where T: Copy {\n    x\n",
        "<kw:pub> <kw:fn> <defun:get><<id:T>>(<var:x>: <id:T>) -> <id:T> <kw:where> <id:T>: <id:Copy> {\n    <id:x>\n",
    );
}

#[test]
fn c() {
    check(
        "c",
        "int main(void) { return 0; }",
        "<kw:int> <defun:main>(<kw:void>) { <kw:return> 0; }",
    );
    check(
        "c",
        "void f(int a[], char *s) { int n = 0; }",
        "<kw:void> <defun:f>(<kw:int> <var:a>[], <kw:char> *<var:s>) { <kw:int> <var:n> = 0; }",
    );
    check(
        "c",
        "typedef struct node Node;",
        "<kw:typedef> <kw:struct> <id:node> <typedef:Node>;",
    );
    check(
        "c",
        "typedef int (*cmp_t)(int);",
        "<kw:typedef> <kw:int> (*<typedef:cmp_t>)(<kw:int>);",
    );
    check(
        "c",
        "char c = 'x'; goto done;",
        "<kw:char> <var:c> = <str:'x'>; <kw:goto> <id:done>;",
    );
    check(
        "c",
        "void f(char *restrict p) { auto int a; register int r = _Alignof(int); }",
        "<kw:void> <defun:f>(<kw:char> *<kw:restrict> <var:p>) { <kw:auto> <kw:int> <var:a>; \
         <kw:register> <kw:int> <var:r> = <kw:_Alignof>(<kw:int>); }",
    );
}

#[test]
fn cpp() {
    check(
        "cpp",
        "class Foo { void f(); };\nvoid Foo::f() {}",
        "<kw:class> <typedef:Foo> { <kw:void> <defun:f>(); };\n\
         <kw:void> <id:Foo>::<defun:f>() {}",
    );
    check(
        "cpp",
        "auto n = alignof(int);",
        "<kw:auto> <var:n> = <kw:alignof>(<kw:int>);",
    );
}

#[test]
fn ocaml() {
    check(
        "ocaml",
        "let rec map f xs = xs\nlet n = 1",
        "<kw:let> <kw:rec> <defun:map> <id:f> <id:xs> = <id:xs>\n<kw:let> <var:n> = 1",
    );
    check(
        "ocaml",
        "type server = { port : int } (* note *)",
        "<kw:type> <typedef:server> = { <id:port> : <id:int> } <comment:(* note *)>",
    );
    check(
        "ocaml",
        "module type Monoid = sig end",
        "<kw:module> <kw:type> <typedef:Monoid> = <kw:sig> <kw:end>",
    );
    check("ocaml", "let b = true", "<kw:let> <var:b> = <kw:true>");
}

#[test]
fn fsharp() {
    check(
        "fsharp",
        "let rec go (n : int) = n\nlet mutable ok = true",
        "<kw:let> <kw:rec> <defun:go> (<id:n> : <id:int>) = <id:n>\n\
         <kw:let> <kw:mutable> <var:ok> = <kw:true>",
    );
    check(
        "fsharp",
        "let f = fun x -> x\nlet (a, b) = 'x', \"y\" // note",
        "<kw:let> <defun:f> = <kw:fun> <id:x> -> <id:x>\n\
         <kw:let> (<var:a>, <var:b>) = <str:'x'>, <str:\"y\"> <comment:// note>",
    );
    check(
        "fsharp",
        "type Shape =\n    | Circle of float\n    member this.Area() = 1",
        "<kw:type> <typedef:Shape> =\n    | <id:Circle> <kw:of> <id:float>\n    \
         <kw:member> <id:this>.<defun:Area>() = 1",
    );
    // Wildcards and unused parameters are not strings.
    check(
        "fsharp",
        "let f _x y = match y with _ -> 1",
        "<kw:let> <defun:f> _x <id:y> = <kw:match> <id:y> <kw:with> _ -> 1",
    );
}

#[test]
fn commented_out_code_stays_a_comment() {
    check(
        "scheme",
        "#;(define x \"ignored\") x",
        "<comment:#;(define x \"ignored\")> x",
    );
}

#[test]
fn python_keeps_its_indentation_around_markup() {
    let body = vec![
        s("def area(r):\n    "),
        Inline::Strong(vec![s("return")]),
        s(" r * r\n"),
    ];
    assert_eq!(
        dump(&highlight(&["python"], body)),
        "<kw:def> <defun:area>(<var:r>):\n    <kw:{b:return}> <id:r> * <id:r>\n"
    );
}

#[test]
fn markup_survives_highlighting() {
    let body = vec![
        s("async fn update("),
        Inline::Strong(vec![s("pic: Buf")]),
        s(") "),
        Inline::CircledRef(1),
        s("{} // see "),
        Inline::Link {
            url: "#x".to_string(),
            body: vec![s("here")],
        },
        s("\nfn f() {}"),
        Inline::Anchor("f".to_string()),
    ];
    assert_eq!(
        dump(&highlight(&["rust"], body)),
        "<kw:async> <kw:fn> <defun:update>({b:<var:pic>: <id:Buf>}) {circled:1}{} \
         <comment:// see {link:#x:here}>\n<kw:fn> <defun:f>() {}{anchor:f}"
    );
}

#[test]
fn malformed_code_is_not_an_error() {
    // The grammar cannot tell that these are a string and a comment.
    check(
        "go",
        "\"unterminated\n/* block",
        "\"unterminated\n/* <id:block>",
    );
    check("rust", "fn (", "<kw:fn> (");
}

#[test]
fn whitespace_inlines_separate_code() {
    let body = vec![s("let"), Inline::NumericSpace, s("x = 1;")];
    assert_eq!(
        dump(&highlight(&["rust"], body)),
        "<kw:let>{inline}<var:x> = 1;"
    );
    let body = vec![s("// note"), Inline::LineBreak, s("let x = 1;")];
    assert_eq!(
        dump(&highlight(&["rust"], body)),
        "<comment:// note>{inline}<kw:let> <var:x> = 1;"
    );
}

#[test]
fn whitespace_inside_a_comment_stays_in_it() {
    let body = vec![s("// a"), Inline::NumericSpace, s("b")];
    assert_eq!(dump(&highlight(&["rust"], body)), "<comment:// a{inline}b>");
}

#[test]
fn math_stands_for_a_name() {
    let math = || Inline::Math(MathDisplay::Inline, vec![]);
    let body = vec![s("int r = a/"), math(), s("/b; return r;")];
    assert_eq!(
        dump(&highlight(&["c"], body)),
        "<kw:int> <var:r> = <id:a>/<id:{inline}>/<id:b>; <kw:return> <id:r>;"
    );
}

#[test]
fn callouts_keep_code_apart() {
    let body = vec![s("int r = a/"), Inline::CircledRef(1), s("/b;")];
    assert_eq!(
        dump(&highlight(&["c"], body)),
        "<kw:int> <var:r> = <id:a>/{circled:1}/<id:b>;"
    );
}

#[test]
fn long_lines_split_in_linear_time() {
    // Every string is a segment of its own, and the line has no break.
    let count = 100_000;
    let line = format!("[{}1]", "\"a\",".repeat(count));
    let body = highlight(&["json"], vec![s(&line)]);
    let strings = body
        .iter()
        .filter(|inline| matches!(inline, Inline::Highlighted(Role::String, _)))
        .count();
    assert_eq!(strings, count);
}
