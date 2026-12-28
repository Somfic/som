//! The standard library's functions the compiler makes are those it says it does. One that isn't
//! in `BuiltinFunc` is an error wherever std is checked; this is the other way around.

use som_ast::Expr;
use som_driver::{Options, analyze};
use som_lang::BuiltinFunc;
use som_resolve::DefKind;

#[test]
fn each_is_in_std_with_a_builtin_body() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.som");
    std::fs::write(&path, "fn main() -> i32 = 0\n").unwrap();
    let analysis = analyze(&path, &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let (ast, names) = (&analysis.ast, &analysis.names);
    let written: Vec<_> = (ast.exprs.iter())
        .filter(|(_, expr)| matches!(expr, Expr::Builtin))
        .map(|(id, _)| ast.exprs.span(id))
        .collect();
    let mut found = Vec::new();
    for (id, func) in ast.funcs.iter() {
        let def = names.func(id);
        let (Some(builtin), Some(body)) = (names.builtin(def), func.body) else {
            continue;
        };
        assert!(matches!(names.def(def).kind, DefKind::Func(_)));
        let body = ast.exprs.span(body);
        if (written.iter()).any(|at| {
            at.source.identifier() == body.source.identifier()
                && at.start_offset >= body.start_offset
                && at.start_offset < body.start_offset + body.length
        }) {
            found.push(builtin);
        }
    }
    let missing: Vec<_> = BuiltinFunc::ALL.iter().filter(|b| !found.contains(b)).collect();
    assert!(missing.is_empty(), "no `@builtin` function in std for {missing:?}");
}
