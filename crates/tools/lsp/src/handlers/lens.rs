use std::path::Path;

use som_ast::{Func, Id, Item, Span};
use som_driver::{Analysis, Outcome};
use som_resolve::DefId;
use tower_lsp::lsp_types::{CodeLens, Command, Range, Url};

use super::tests::TestStatus;
use crate::convert;
use crate::index::items_in_file;
use crate::references::{self, Symbol};

/// The editor extension's commands the lenses run.
const RUN_COMMAND: &str = "som.run";
const RUN_TEST_COMMAND: &str = "som.runTest";
const SHOW_REFERENCES_COMMAND: &str = "som.showReferences";

/// How many references each item in `file` has, a Run button above the entry point and each
/// test of the program at `root`, and how each test did when the tests last ran.
pub(crate) fn code_lenses(
    a: &Analysis,
    file: &str,
    uri: &Url,
    root: Option<&Path>,
    tests: Option<&TestStatus>,
) -> Vec<CodeLens> {
    let mut lenses = reference_lenses(a, file, uri);
    if let Some(root) = root {
        lenses.extend(run_test_lenses(a, file, root));
    }
    if let Some(why) = not_run(a, tests) {
        lenses.extend(tests_in(a, file).map(|t| said_of_test(a, t, format!("$(circle-slash) not run: {why}"))));
    } else if let Some(tests) = tests {
        lenses.extend(test_lenses(a, file, tests));
    }
    if let Some(main) = entry_point(a, file) {
        let start = convert::span_to_range(a.ast.funcs.span(main)).start;
        lenses.push(CodeLens {
            range: Range { start, end: start },
            command: Some(Command {
                title: "$(play) Run".to_string(),
                command: RUN_COMMAND.to_string(),
                arguments: Some(vec![serde_json::Value::String(uri.to_string())]),
            }),
            data: None,
        });
    }
    lenses
}

/// The program's tests in `file`.
fn tests_in<'a>(a: &'a Analysis, file: &'a str) -> impl Iterator<Item = Id<Func>> + 'a {
    (a.names.program_tests(&a.ast).into_iter())
        .filter(move |&t| a.ast.funcs.span(t).source.identifier() == file)
}

/// Why none of the program's tests ran: they run once it has no errors, and builds.
fn not_run(a: &Analysis, tests: Option<&TestStatus>) -> Option<String> {
    if let Some(error) = a.errors.first() {
        let place = convert::som_diagnostic_to_lsp(&error.to_diagnostic()).and_then(|(file, said)| {
            let name = Path::new(&file).file_name()?.to_string_lossy().into_owned();
            Some(format!("error at {name}:{}", said.first()?.range.start.line + 1))
        });
        return Some(place.unwrap_or_else(|| "the program has errors".into()));
    }
    (tests.is_some_and(|t| t.unbuilt && !t.running)).then(|| "the tests didn't build".into())
}

/// `title` above test `t`. Nothing to do when it's clicked: it's what's known.
fn said_of_test(a: &Analysis, t: Id<Func>, title: String) -> CodeLens {
    let start = convert::span_to_range(&a.ast.funcs[t].name.span).start;
    CodeLens {
        range: Range { start, end: start },
        command: Some(Command {
            title,
            command: String::new(),
            arguments: None,
        }),
        data: None,
    }
}

/// A Run button above each of the program's tests in `file`, which runs that one alone.
fn run_test_lenses(a: &Analysis, file: &str, root: &Path) -> Vec<CodeLens> {
    tests_in(a, file)
        .map(|t| {
            let start = convert::span_to_range(&a.ast.funcs[t].name.span).start;
            CodeLens {
                range: Range { start, end: start },
                command: Some(Command {
                    title: "$(play) Run".to_string(),
                    command: RUN_TEST_COMMAND.to_string(),
                    arguments: Some(vec![
                        root.to_string_lossy().into(),
                        a.names.test_name(&a.ast, t).into(),
                    ]),
                }),
                data: None,
            }
        })
        .collect()
}

/// Above each of the program's tests in `file`: passed, failed and why, or still running.
fn test_lenses(a: &Analysis, file: &str, tests: &TestStatus) -> Vec<CodeLens> {
    let order = a.names.program_tests(&a.ast);
    // Where the run stopped, when it timed out: the test that was running.
    let stuck = tests.timed_out.and_then(|_| {
        (order.iter()).find(|&&t| {
            let name = a.names.test_name(&a.ast, t);
            !tests.results.iter().any(|r| r.name == name)
        })
    });
    (order.iter())
        .filter(|&&t| a.ast.funcs.span(t).source.identifier() == file)
        .filter_map(|&t| {
            let name = a.names.test_name(&a.ast, t);
            let result = tests.results.iter().find(|r| r.name == name);
            let title = match (tests.running, result) {
                (true, _) => "$(sync~spin) running".to_string(),
                (false, Some(r)) => match &r.outcome {
                    Outcome::Passed => "$(pass) passed".to_string(),
                    Outcome::Failed(failure) => format!("$(error) failed: {}", failure.why),
                },
                (false, None) if stuck == Some(&t) => {
                    let after = tests.timed_out?.as_secs();
                    format!("$(watch) still running after {after}s: stopped")
                }
                (false, None) if tests.timed_out.is_some() => "$(circle-slash) not run".into(),
                (false, None) => return None,
            };
            Some(said_of_test(a, t, title))
        })
        .collect()
}

/// `main` in the root module, if `file` has it.
fn entry_point(a: &Analysis, file: &str) -> Option<Id<Func>> {
    items_in_file(&a.ast, file)
        .into_iter()
        .find_map(|item| match item {
            Item::Func(id)
                if &*a.ast.funcs[*id].name.name == som_lang::ENTRY_POINT
                    && a.names.def(a.names.func(*id)).module == a.ast.root_module() =>
            {
                Some(*id)
            }
            _ => None,
        })
}

/// "N references" above each function, type, trait and constant in `file`, and each method
/// in its impl blocks: opening them in a peek.
fn reference_lenses(a: &Analysis, file: &str, uri: &Url) -> Vec<CodeLens> {
    let all = references::occurrences(a);
    let mut names: Vec<(Symbol, Span)> = Vec::new();
    let mut add = |def: DefId, span: &Span| names.push((Symbol::Def(def), span.clone()));
    for item in items_in_file(&a.ast, file) {
        match item {
            Item::Func(f) => add(a.names.func(*f), &a.ast.funcs[*f].name.span),
            Item::Struct(s) => add(a.names.strukt(*s), &a.ast.structs[*s].name.span),
            Item::Trait(t) => add(a.names.trait_def(*t), &a.ast.traits[*t].name.span),
            Item::Const(c) => add(a.names.const_def(*c), &a.ast.consts[*c].name.span),
            Item::Impl(block) => {
                let named = |m: &&Id<Func>| !som_lang::is_default_name(&a.ast.funcs[**m].name.name);
                for &m in block.methods.iter().filter(named) {
                    add(a.names.func(m), &a.ast.funcs[m].name.span);
                }
            }
            Item::Extern(_) | Item::Alias(_) | Item::Use(_) => {}
        }
    }
    (names.into_iter())
        .map(|(symbol, span)| {
            let family = references::family(a, symbol);
            let count = (all.iter())
                .filter(|o| family.contains(&o.symbol) && !o.definition)
                .count();
            let title = match count {
                1 => "1 reference".to_string(),
                n => format!("{n} references"),
            };
            let range = convert::span_to_range(&span);
            CodeLens {
                range,
                command: Some(Command {
                    title,
                    command: SHOW_REFERENCES_COMMAND.to_string(),
                    arguments: Some(vec![
                        serde_json::Value::String(uri.to_string()),
                        range.start.line.into(),
                        range.start.character.into(),
                    ]),
                }),
                data: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::analyzed;

    #[test]
    fn each_test_has_a_button_that_runs_it_alone() {
        let source = "@test\nfn adds() {}\n\n@test\nfn adds_twice() {}\n\nfn main() {}\n";
        let (dir, main, a) = analyzed(source);
        let uri = Url::from_file_path(&main).unwrap();
        // Before the tests have ever run, too.
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), None);
        let runs: Vec<(u32, Vec<serde_json::Value>)> = (lenses.into_iter())
            .filter_map(|lens| Some((lens.range.start.line, lens.command?)))
            .filter(|(_, command)| command.command == RUN_TEST_COMMAND)
            .map(|(line, command)| (line, command.arguments.unwrap()))
            .collect();
        let root = serde_json::Value::from(dir.path().to_string_lossy());
        let expected = vec![
            (1, vec![root.clone(), "adds".into()]),
            (4, vec![root, "adds_twice".into()]),
        ];
        assert_eq!(runs, expected);
    }

    #[test]
    fn tests_a_program_with_errors_doesnt_run_say_so() {
        let source = "@test\nfn adds() {}\n\nfn main() {\n    let x: i32 = \"text\"\n}\n";
        let (dir, main, a) = analyzed(source);
        let uri = Url::from_file_path(&main).unwrap();
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), None);
        let said = |title: &str| {
            (lenses.iter()).any(|l| l.range.start.line == 1 && l.command.as_ref().unwrap().title == title)
        };
        assert!(said("$(circle-slash) not run: error at main.som:5"), "{lenses:?}");
    }

    #[test]
    fn tests_that_didnt_build_say_so() {
        let (dir, main, a) = analyzed("@test\nfn adds() {}\n\nfn main() {}\n");
        let uri = Url::from_file_path(&main).unwrap();
        let status = TestStatus { unbuilt: true, ..Default::default() };
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), Some(&status));
        let title = "$(circle-slash) not run: the tests didn't build";
        assert!(lenses.iter().any(|l| l.command.as_ref().unwrap().title == title), "{lenses:?}");
    }
}
