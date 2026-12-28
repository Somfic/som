use std::path::Path;

use som_ast::{Func, Id, Item, Span};
use som_driver::{Analysis, Outcome};
use som_lang::Builtin;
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

// In a lens, `\u{a0}` follows an icon, `$(play)`: VS Code leaves out a plain space there.

/// How many references each item in `file` has, a Run button above the entry point and each
/// test of the program at `root`, and how each test did when the tests last ran: `tests` is
/// `None` where they don't run by themselves.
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
    if let Some(tests) = tests {
        if let Some(why) = not_run(a, tests) {
            lenses.extend(tests_in(a, file).map(|t| said_of_test(a, t, format!("$(circle-slash)\u{a0}not run: {why}"))));
        } else {
            lenses.extend(test_lenses(a, file, tests));
        }
    }
    if let Some(main) = entry_point(a, file) {
        lenses.push(CodeLens {
            range: above(a.ast.funcs.span(main)),
            command: Some(Command {
                title: "$(play)\u{a0}run".to_string(),
                command: RUN_COMMAND.to_string(),
                arguments: Some(vec![serde_json::Value::String(uri.to_string())]),
            }),
            data: None,
        });
    }
    lenses
}

/// Where a lens of the item named at `name` goes: its line, or that of the first attribute above it, `@test`.
fn above(name: &Span) -> Range {
    let mut start = convert::span_to_range(name).start;
    let lines: Vec<&str> = name.source.content().lines().take(start.line as usize).collect();
    for (line, text) in lines.iter().enumerate().rev() {
        let text = text.trim();
        if is_attribute(text) {
            start.line = line as u32;
            start.character = start.character.min(text.len() as u32);
        } else if !text.starts_with("//") {
            break;
        }
    }
    Range { start, end: start }
}

/// Whether `line` says something of the item below it: `@test`, `@require i < 3`, `@Copy @Eq`. `@const LEN = 3` is an
/// item of its own, and `@draft file` is of the file.
fn is_attribute(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('@') else {
        return false;
    };
    let name = rest.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default();
    let of_an_item = [
        Builtin::Test,
        Builtin::Draft,
        Builtin::Task,
        Builtin::Requires,
        Builtin::Contract,
        Builtin::Effect,
        Builtin::Unchanged,
        Builtin::Attribute,
    ];
    name.starts_with(|c: char| c.is_ascii_uppercase())
        || (of_an_item.iter().any(|b| b.name().trim_start_matches('@') == name)
            && !line.starts_with("@draft file"))
}

/// The program's tests in `file`.
fn tests_in<'a>(a: &'a Analysis, file: &'a str) -> impl Iterator<Item = Id<Func>> + 'a {
    (a.names.program_tests(&a.ast).into_iter())
        .filter(move |&t| a.ast.funcs.span(t).source.identifier() == file)
}

/// Why none of the program's tests ran: they run once it has no errors, and builds.
fn not_run(a: &Analysis, tests: &TestStatus) -> Option<String> {
    if let Some(error) = a.errors.first() {
        let place = convert::som_diagnostic_to_lsp(&error.to_diagnostic()).and_then(|(file, said)| {
            let name = Path::new(&file).file_name()?.to_string_lossy().into_owned();
            Some(format!("error at {name}:{}", said.first()?.range.start.line + 1))
        });
        return Some(place.unwrap_or_else(|| "the program has errors".into()));
    }
    (tests.unbuilt && !tests.running).then(|| "the tests didn't build".into())
}

/// `title` above test `t`. Nothing to do when it's clicked: it's what's known.
fn said_of_test(a: &Analysis, t: Id<Func>, title: String) -> CodeLens {
    CodeLens {
        range: above(&a.ast.funcs[t].name.span),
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
        .map(|t| CodeLens {
            range: above(&a.ast.funcs[t].name.span),
            command: Some(Command {
                title: "$(play)\u{a0}run".to_string(),
                command: RUN_TEST_COMMAND.to_string(),
                arguments: Some(vec![
                    root.to_string_lossy().into(),
                    a.names.test_name(&a.ast, t).into(),
                ]),
            }),
            data: None,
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
                (true, _) => "$(sync~spin)\u{a0}running".to_string(),
                (false, Some(r)) => match &r.outcome {
                    Outcome::Passed => "$(pass)\u{a0}passed".to_string(),
                    Outcome::Failed(failure) => format!("$(error)\u{a0}{}", failure.why),
                },
                (false, None) if stuck == Some(&t) => {
                    let after = tests.timed_out?.as_secs();
                    format!("$(watch)\u{a0}still running after {after}s: stopped")
                }
                (false, None) if tests.timed_out.is_some() => "$(circle-slash)\u{a0}not run".into(),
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
            // Nothing can call a test.
            Item::Func(f) if a.ast.funcs[*f].test => {}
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
                range: above(&span),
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
        // Where the tests don't run by themselves, too.
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), None);
        let runs: Vec<(u32, Vec<serde_json::Value>)> = (lenses.into_iter())
            .filter_map(|lens| Some((lens.range.start.line, lens.command?)))
            .filter(|(_, command)| command.command == RUN_TEST_COMMAND)
            .map(|(line, command)| (line, command.arguments.unwrap()))
            .collect();
        let root = serde_json::Value::from(dir.path().to_string_lossy());
        let expected = vec![
            (0, vec![root.clone(), "adds".into()]),
            (3, vec![root, "adds_twice".into()]),
        ];
        assert_eq!(runs, expected);
    }

    #[test]
    fn a_lens_is_above_the_attributes() {
        let source = "@draft file\n@const LEN = 3\nfn plain() {}\n\n\
                      @Copy\n/// Said of it.\n@Eq\nstruct Point { x: i32 }\n\n\
                      impl Point {\n    @require n > 0\n    @unchanged .x\n    fn by(&self, n: i32) {}\n}\n\n\
                      fn main() {}\n";
        let (_dir, main, a) = analyzed(source);
        let uri = Url::from_file_path(&main).unwrap();
        // The line each is on, and that of the name whose references it opens.
        let mut lines: Vec<(u32, u64)> = (reference_lenses(&a, &main, &uri).into_iter())
            .map(|lens| {
                let named = lens.command.unwrap().arguments.unwrap()[1].as_u64().unwrap();
                (lens.range.start.line, named)
            })
            .collect();
        lines.sort();
        assert_eq!(lines, [(1, 1), (2, 2), (4, 7), (10, 12), (15, 15)]);
    }

    #[test]
    fn a_test_has_no_count_of_references() {
        let (_dir, main, a) = analyzed("@test\nfn adds() {}\n\nfn main() {}\n");
        let uri = Url::from_file_path(&main).unwrap();
        let lines: Vec<u32> = (reference_lenses(&a, &main, &uri).iter())
            .map(|lens| lens.range.start.line)
            .collect();
        assert_eq!(lines, [3]);
    }

    #[test]
    fn tests_a_program_with_errors_doesnt_run_say_so() {
        let source = "@test\nfn adds() {}\n\nfn main() {\n    let x: i32 = \"text\"\n}\n";
        let (dir, main, a) = analyzed(source);
        let uri = Url::from_file_path(&main).unwrap();
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), Some(&TestStatus::default()));
        let said = |title: &str| {
            (lenses.iter()).any(|l| l.range.start.line == 0 && l.command.as_ref().unwrap().title == title)
        };
        assert!(said("$(circle-slash)\u{a0}not run: error at main.som:5"), "{lenses:?}");
    }

    #[test]
    fn tests_that_didnt_build_say_so() {
        let (dir, main, a) = analyzed("@test\nfn adds() {}\n\nfn main() {}\n");
        let uri = Url::from_file_path(&main).unwrap();
        let status = TestStatus { unbuilt: true, ..Default::default() };
        let lenses = code_lenses(&a, &main, &uri, Some(dir.path()), Some(&status));
        let title = "$(circle-slash)\u{a0}not run: the tests didn't build";
        assert!(lenses.iter().any(|l| l.command.as_ref().unwrap().title == title), "{lenses:?}");
    }
}
