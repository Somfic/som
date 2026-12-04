use som_base::message::{func, ty};
use som_base::{Diagnostic, Fix, Label, Source, Span, msg};
use som_term::{RenderOptions, diagnostic, message, plain};
use std::sync::Arc;

#[test]
fn colour_has_no_backticks_and_one_colour_per_kind() {
    let m = msg![func("main"), " returns ", ty("i32")];
    let coloured = message(&m, RenderOptions { color: true, highlight: None });
    assert!(!coloured.contains('`'), "{coloured:?}");
    assert!(
        coloured.contains("\x1b[38;2;137;180;250mmain"),
        "functions are blue: {coloured:?}"
    );
    assert!(
        coloured.contains("\x1b[38;2;249;226;175mi32"),
        "types are yellow: {coloured:?}"
    );
}

#[test]
fn diagnostics_render_plain_without_colour() {
    let d = Diagnostic::error(msg!["cannot find ", func("helpr")]).with_hint(msg![
        "did you mean ",
        func("helper"),
        "?"
    ]);
    assert_eq!(
        plain(&d),
        "error: cannot find `helpr`\n\n     ┆ did you mean `helper`?\n"
    );
    let coloured = diagnostic::render(&d, RenderOptions { color: true, highlight: None });
    assert!(coloured.contains('\x1b'));
}

#[test]
fn fixes_render_as_a_diff_of_the_changed_node() {
    let source = Arc::new(Source::from_raw("fn main() {\n    init_windw(1, 2);\n}\n"));
    let name = Span::from_range(16..26, source.clone());
    let diagnostic = Diagnostic::error("cannot find function `init_windw`")
        .with_label(Label::primary(name.clone(), "not found"))
        .with_fix(Fix::replace("change to `init_window`", name, "init_window"))
        .with_fix(Fix::add_line("add `use raylib;`", source, "use raylib;"));
    let text = plain(&diagnostic);
    for expected in [
        "   2 -     init_windw(1, 2);\n   2 +     init_window(1, 2);\n",
        "   1 + use raylib;\n   2 │   fn main() {\n",
    ] {
        assert!(text.contains(expected), "missing:\n{expected}\nin:\n{text}");
    }
}

#[test]
fn fixes_across_lines_render_each_line() {
    let text =
        "extern \"raylib\" {\n    fn InitWindow();\n    fn CloseWindow();\n}\nfn main() {}\n";
    let source = Arc::new(Source::from_raw(text));
    let block = Span::from_range(0..text.find("}\n").unwrap() + 1, source.clone());
    let line = text.find("    fn Close").unwrap();
    let close = Span::from_range(line..text.find("}\n").unwrap(), source);
    let diagnostic = Diagnostic::warning("already declared")
        .with_fix(Fix::replace(
            "replace the block",
            block,
            "extern \"raylib\";",
        ))
        .with_fix(Fix::replace("remove `CloseWindow`", close, ""));
    let rendered = plain(&diagnostic);
    for expected in [
        "   1 - extern \"raylib\" {\n   2 -     fn InitWindow();\n   3 -     fn CloseWindow();\n   4 - }\n   1 + extern \"raylib\";\n",
    ] {
        assert!(
            rendered.contains(expected),
            "missing:\n{expected}\nin:\n{rendered}"
        );
    }
    // Removing whole lines leaves nothing to add, and the next line alone.
    assert!(
        rendered.ends_with("▪ remove `CloseWindow`\n   3 -     fn CloseWindow();\n"),
        "{rendered}"
    );
}
