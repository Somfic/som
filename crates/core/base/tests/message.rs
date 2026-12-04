use som_base::message::{Kind, Part, code, command, path, ty};
use som_base::msg;

#[test]
fn plain_puts_tagged_parts_in_backticks() {
    let m = msg![
        "expected ",
        ty("i32"),
        ", found ",
        ty("bool"),
        " in ",
        path("main.som")
    ];
    assert_eq!(m.plain(), "expected `i32`, found `bool` in `main.som`");
    assert_eq!(m.to_string(), m.plain());
}

#[test]
fn strings_convert_to_plain_text() {
    let m: som_base::Message = "just words".into();
    assert_eq!(m.0, [Part::Text("just words".into())]);
    assert_eq!(
        msg![command("--cc"), code("use std;")].plain(),
        "`--cc``use std;`"
    );
    assert_eq!(
        som_base::message::module("som"),
        Part::Name(Kind::Module, "som".into())
    );
}
