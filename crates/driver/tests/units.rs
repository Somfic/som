//! Programs checked after libraries, each a compilation unit of its own: the standard library
//! first, then each library after the ones it uses, as `som` checks a program.
//!
//! Libraries are written in `libs/` of one folder, and programs in `programs/` of it, so a
//! program says where a library is as `use name from "../../libs/name";`, and a library
//! where another is as `use name from "../name";`. Each test gives its libraries names of
//! its own.

use som_driver::toolchain::{Target, build_dir};
use som_driver::{Error, Failed, Library, Options};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder `libs/` and `programs/` are in.
fn base() -> &'static Path {
    static ROOT: OnceLock<tempfile::TempDir> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("libs")).unwrap();
        std::fs::create_dir(dir.path().join("programs")).unwrap();
        dir
    })
    .path()
}

fn libraries() -> PathBuf {
    base().join("libs")
}

/// Library `name`, from its files.
fn library(name: &str, files: &[(&str, &str)]) {
    let folder = libraries().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    for (file, source) in files {
        std::fs::write(folder.join(file), source).unwrap();
    }
}

/// A program of one file, in a folder of its own.
fn program(source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir_in(base().join("programs")).unwrap();
    let main = dir.path().join("main.som");
    std::fs::write(&main, source).unwrap();
    (dir, main)
}

fn describe(errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| som_term::plain(&e.to_diagnostic()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The program checked after the libraries it uses, as `som` does it: each checked after
/// only what it uses, and saved, or read as saved.
fn check_after_libraries(main: &Path) -> Result<som_driver::Checked, Failed> {
    let options = Options::default();
    let session = Library::saved_or_check(main, &options)
        .expect("the standard library and the libraries should check");
    som_driver::check_on(main, &options, &session)
}

/// What the program exits with, checked after its libraries.
fn exit_code(main: &Path) -> i32 {
    let checked = check_after_libraries(main)
        .unwrap_or_else(|Failed { errors, .. }| panic!("errors:\n{}", describe(&errors)));
    let dir = tempfile::tempdir().unwrap();
    let exe = som_driver::build(&checked, &dir.path().join("program"), &Default::default())
        .unwrap_or_else(|e| panic!("build failed:\n{}", som_term::plain(&e.to_diagnostic())));
    let status = som_driver::run(&checked, &exe, &[]).expect("could not start the program");
    status.code().expect("program was killed by a signal")
}

/// Whether library `name` was saved for the program in `dir`.
fn saved(dir: &Path, name: &str) -> bool {
    build_dir(dir, &Target::new(None, None))
        .join(format!("{name}.somlib"))
        .is_file()
}

/// A program checked after two libraries that use a third, each adding to what's in the
/// ones before it: methods and trait impls on an earlier unit's struct, a function for its
/// enum, overloads of its functions. A pass that writes into an earlier unit's part rather
/// than its own panics (an arena's earlier units are shared, not copied), so this fails in
/// the test and not in someone's build.
#[test]
fn a_program_after_two_libraries_that_use_a_third_checks_and_runs() {
    library(
        "diamond_base",
        &[(
            "lib.som",
            "pub struct Counter { pub n: i32 }\n\
             impl Counter {\n    pub fn new(n: i32) -> Counter { Counter { n: n } }\n}\n\
             pub trait Weigh { pub fn weight(&self) -> i32; }\n\
             impl Weigh for Counter {\n    fn weight(&self) -> i32 = .n;\n}\n\
             pub enum Shape { Dot, Line(i32) }\n\
             pub fn double(x: i32) -> i32 { x * 2 }\n\
             pub fn double(x: f32) -> f32 { x * 2.0 }\n",
        )],
    );
    library(
        "diamond_left",
        &[(
            "lib.som",
            "use diamond_base from \"../diamond_base\";\n\
             pub trait Left { pub fn left_weight(&self) -> i32; }\n\
             impl Left for diamond_base::Counter {\n    fn left_weight(&self) -> i32 = .n * 2;\n}\n\
             pub fn line(n: i32) -> diamond_base::Shape { diamond_base::Shape::Line(n) }\n\
             pub fn double(x: bool) -> i32 = if x 2 else 0;\n",
        )],
    );
    library(
        "diamond_right",
        &[(
            "lib.som",
            "use diamond_base from \"../diamond_base\";\n\
             pub trait Right { pub fn right_weight(&self) -> i32; }\n\
             impl Right for diamond_base::Counter {\n    fn right_weight(&self) -> i32 = .n * 3;\n}\n\
             pub fn length(shape: &diamond_base::Shape) -> i32 {\n    \
                 match shape { diamond_base::Shape::Dot => 0, diamond_base::Shape::Line(n) => n }\n}\n",
        )],
    );
    let (dir, main) = program(
        "use diamond_base from \"../../libs/diamond_base\";\nuse diamond_left from \"../../libs/diamond_left\";\nuse diamond_right from \"../../libs/diamond_right\";\n\
         // The program's own, on a type from a library two units back.\n\
         trait Total { pub fn total(&self) -> i32; }\n\
         impl Total for diamond_base::Counter {\n    fn total(&self) -> i32 = .weight() + .left_weight() + .right_weight();\n}\n\n\
         fn main() -> i32 {\n    \
             let c = diamond_base::Counter::new(2);\n    \
             let shape = diamond_left::line(4);\n    \
             let mut sum = c.total() + diamond_right::length(&shape);\n    \
             sum = sum + diamond_base::double(3) + diamond_left::double(true);\n    \
             if diamond_base::double(1.5) != 3.0 { return 1; }\n    \
             sum\n}\n",
    );

    // total (2 + 4 + 6), the line 4, double(3) 6, double(true) 2
    assert_eq!(exit_code(&main), 24);
    for name in ["diamond_base", "diamond_left", "diamond_right"] {
        assert!(saved(dir.path(), name), "{name} wasn't saved");
    }
    // Again, with each library read as saved.
    assert_eq!(exit_code(&main), 24);
}

/// Value parameters' arithmetic, `A * B`, is kept as a sum of terms sorted by their types'
/// ids, which differ from one library's numbering of its own unit to another's. Two libraries
/// that don't use each other each say it of their own parameters, and the program, taking
/// both in, has the two meet as one.
#[test]
fn arithmetic_in_types_meets_across_libraries_that_dont_use_each_other() {
    library(
        "arith_a",
        &[(
            "lib.som",
            "pub fn cross<A: usize, B: usize>(x: [i32; A], y: [i32; B]) -> [i32; A * B] {\n    \
                 let mut cells = [0; A * B];\n    \
                 for i in 0..A { for j in 0..B { cells.set(i * B + j, (x.get(i) else 0) * (y.get(j) else 0)); } }\n    \
                 cells\n}\n",
        )],
    );
    library(
        "arith_b",
        &[(
            "lib.som",
            // `B * A`: the same product, written the other way round.
            "pub fn cross_flipped<A: usize, B: usize>(x: [i32; A], y: [i32; B]) -> [i32; B * A] {\n    \
                 let mut cells = [0; B * A];\n    \
                 for i in 0..A { for j in 0..B { cells.set(j * A + i, (x.get(i) else 0) * (y.get(j) else 0)); } }\n    \
                 cells\n}\n\
             pub fn total<N: usize>(cells: [i32; N]) -> i32 {\n    \
                 let mut sum = 0;\n    for i in 0..N { sum = sum + (cells.get(i) else 0); }\n    sum\n}\n",
        )],
    );
    let (_dir, main) = program(
        "use arith_a from \"../../libs/arith_a\";\nuse arith_b from \"../../libs/arith_b\";\n\n\
         /// One length, `X * Y`, from each library's own way of writing it.\n\
         fn both<X: usize, Y: usize>(x: [i32; X], y: [i32; Y]) -> i32 {\n    \
             let a: [i32; X * Y] = arith_a::cross(x, y);\n    \
             let b: [i32; Y * X] = arith_b::cross_flipped(x, y);\n    \
             arith_b::total(a) + arith_b::total(b)\n}\n\n\
         fn main() -> i32 { both([1, 2], [3, 4, 5]) }\n",
    );

    // Each is (1 + 2) * (3 + 4 + 5) = 36.
    assert_eq!(exit_code(&main), 72);
}

/// What the editor shows of the program: its analysis, with `overlay` as the files' unsaved
/// text.
fn analyzed(main: &Path, overlay: &[(PathBuf, &str)]) -> som_driver::Analysis {
    let options = Options {
        overlay: overlay.iter().map(|(p, t)| (p.clone(), t.to_string())).collect(),
        ..Options::default()
    };
    som_driver::analyze(main, &options)
}

/// The errors' kinds, each with where it is.
fn found(analysis: &som_driver::Analysis) -> Vec<String> {
    analysis.errors.iter().map(|e| format!("{} {}", e.kind(), som_term::plain(&e.to_diagnostic()))).collect()
}

fn library_file(name: &str) -> PathBuf {
    libraries().join(name).join("lib.som")
}

/// A library with an error of its own, a program using it is told what and where: in the
/// library's file, as when it's loaded with the program.
#[test]
fn a_library_with_a_type_error_is_reported_where_it_is() {
    library(
        "errs_types",
        &[("lib.som", "pub fn answer() -> i32 {\n    true\n}\n")],
    );
    let (_dir, main) = program("use errs_types from \"../../libs/errs_types\";\n\nfn main() -> i32 = errs_types::answer();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(
        errors.iter().any(|e| e.starts_with("Mismatch") && e.contains("errs_types/lib.som:2")),
        "{errors:#?}"
    );
    // As `som check` would say it.
    let Err(Failed { errors, .. }) = check_after_libraries(&main) else {
        panic!("a library with an error checked");
    };
    assert!(describe(&errors).contains("errs_types/lib.som:2"), "{}", describe(&errors));
}

/// A library with a syntax error is the same.
#[test]
fn a_library_that_doesnt_parse_is_reported_where_it_is() {
    library("errs_syntax", &[("lib.som", "pub fn answer() -> i32 {\n    1 +\n}\n")]);
    let (_dir, main) = program("use errs_syntax from \"../../libs/errs_syntax\";\n\nfn main() -> i32 = errs_syntax::answer();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("errs_syntax/lib.som")), "{errors:#?}");
}

/// A library being edited, with unsaved changes, is checked with the program as it is in the
/// editor, and the saved part isn't what's used while it is: its errors are shown as they're
/// typed, and gone when they're fixed.
#[test]
fn a_library_being_edited_is_checked_as_it_is_in_the_editor() {
    let good = "pub fn answer() -> i32 {\n    42\n}\n";
    library("edits", &[("lib.som", good)]);
    let (dir, main) = program("use edits from \"../../libs/edits\";\n\nfn main() -> i32 = edits::answer();\n");
    let file = library_file("edits");

    // Checked, and saved, as it is on disk.
    assert!(found(&analyzed(&main, &[])).is_empty());
    assert!(saved(dir.path(), "edits"));

    let errors = found(&analyzed(&main, &[(file.clone(), "pub fn answer() -> i32 {\n    true\n}\n")]));
    assert!(
        errors.iter().any(|e| e.starts_with("Mismatch") && e.contains("edits/lib.som:2")),
        "{errors:#?}"
    );
    // Typed past the end of what it was, so what's saved is out of date, not what's wrong.
    assert!(found(&analyzed(&main, &[(file.clone(), good)])).is_empty());
    assert!(found(&analyzed(&main, &[])).is_empty());
}

/// A library that uses one being edited is checked with the program too, and what's wrong in
/// the one it uses is found once.
#[test]
fn a_library_using_one_being_edited_is_checked_with_the_program() {
    let base = "pub fn answer() -> i32 {\n    42\n}\n";
    library("edits_base", &[("lib.som", base)]);
    library(
        "edits_on_top",
        &[("lib.som", "use edits_base from \"../edits_base\";\n\npub fn twice() -> i32 = edits_base::answer() * 2;\n")],
    );
    let (_dir, main) = program("use edits_on_top from \"../../libs/edits_on_top\";\n\nfn main() -> i32 = edits_on_top::twice();\n");

    let errors = found(&analyzed(
        &main,
        &[(library_file("edits_base"), "pub fn answer() -> i32 {\n    true\n}\n")],
    ));
    let mismatches: Vec<_> = errors.iter().filter(|e| e.starts_with("Mismatch")).collect();
    assert_eq!(mismatches.len(), 1, "{errors:#?}");
    assert!(mismatches[0].contains("edits_base/lib.som:2"));
}

/// A library with errors doesn't keep the ones checked before it from being used as saved,
/// and the ones after it that are fine aren't blamed: only what's wrong is said, once.
#[test]
fn a_broken_library_leaves_the_others_as_they_are() {
    library("chain_first", &[("lib.som", "pub fn one() -> i32 = 1;\n")]);
    library("chain_broken", &[("lib.som", "pub fn two() -> i32 {\n    \"two\"\n}\n")]);
    library(
        "chain_last",
        &[("lib.som", "use chain_broken from \"../chain_broken\";\n\npub fn three() -> i32 = chain_broken::two() + 1;\n")],
    );
    let (dir, main) = program(
        "use chain_first from \"../../libs/chain_first\";\nuse chain_last from \"../../libs/chain_last\";\n\nfn main() -> i32 = chain_first::one() + chain_last::three();\n",
    );

    let errors = found(&analyzed(&main, &[]));
    let mismatches: Vec<_> = errors.iter().filter(|e| e.starts_with("Mismatch")).collect();
    assert_eq!(mismatches.len(), 1, "{errors:#?}");
    assert!(mismatches[0].contains("chain_broken/lib.som:2"), "{errors:#?}");
    assert!(saved(dir.path(), "chain_first"));
    assert!(!saved(dir.path(), "chain_broken"));
    assert!(!saved(dir.path(), "chain_last"));

    // Fixed, all of it is checked and saved, and the program runs.
    std::fs::write(library_file("chain_broken"), "pub fn two() -> i32 = 2;\n").unwrap();
    assert_eq!(exit_code(&main), 4);
    for name in ["chain_first", "chain_broken", "chain_last"] {
        assert!(saved(dir.path(), name), "{name} wasn't saved");
    }
}

/// What the borrow checker and the prover say of a library's bodies is said once, where it's
/// first checked, and to every program that uses it, whether or not the program calls what's
/// wrong.
#[test]
fn what_the_borrow_checker_finds_in_a_library_is_found_in_a_program_using_it() {
    library(
        "errs_borrow",
        &[(
            "lib.som",
            "pub struct Big { pub a: i32, pub b: i32, pub c: i32 }\n\
             fn take(x: Big) -> i32 { x.a }\n\
             pub fn twice(b: Big) -> i32 {\n    take(b);\n    take(b)\n}\n\
             pub fn generic<T>(value: T) -> i32 {\n    let a = value;\n    let b = value;\n    0\n}\n\
             pub fn fine() -> i32 = 1;\n",
        )],
    );
    // Calling only what's fine.
    let (_dir, main) = program("use errs_borrow from \"../../libs/errs_borrow\";\n\nfn main() -> i32 = errs_borrow::fine();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(
        errors.iter().any(|e| e.starts_with("UseAfterMove") && e.contains("errs_borrow/lib.som:5")),
        "{errors:#?}"
    );
    assert!(
        errors.iter().any(|e| e.starts_with("UseAfterMove") && e.contains("errs_borrow/lib.som:9")),
        "{errors:#?}"
    );
    let Err(Failed { errors, .. }) = check_after_libraries(&main) else {
        panic!("a library with a use after a move checked");
    };
    assert!(describe(&errors).contains("errs_borrow/lib.som:5"), "{}", describe(&errors));
}

#[test]
fn what_the_prover_finds_in_a_library_is_found_in_a_program_using_it() {
    library(
        "errs_prove",
        &[(
            "lib.som",
            "@require b != 0, \"dividing by zero has no answer\"\n\
             fn divide(a: i32, b: i32) -> i32 = a / b;\n\
             pub fn tenth(n: i32) -> i32 = divide(10, n - n);\n\
             pub fn fine() -> i32 = 1;\n",
        )],
    );
    let (_dir, main) = program("use errs_prove from \"../../libs/errs_prove\";\n\nfn main() -> i32 = errs_prove::fine();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(
        errors.iter().any(|e| e.starts_with("Unproven") && e.contains("errs_prove/lib.som:3")),
        "{errors:#?}"
    );
}

/// What a library works out while compiling, `@assert(…)` among it, is checked with it.
#[test]
fn an_assert_in_a_library_that_fails_is_found_in_a_program_using_it() {
    library(
        "errs_assert",
        &[(
            "lib.som",
            "@assert(1 + 1 == 3, \"arithmetic is broken\");\n\npub fn fine() -> i32 = 1;\n",
        )],
    );
    let (_dir, main) = program("use errs_assert from \"../../libs/errs_assert\";\n\nfn main() -> i32 = errs_assert::fine();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(
        errors.iter().any(|e| e.contains("arithmetic is broken") && e.contains("errs_assert/lib.som:1")),
        "{errors:#?}"
    );
}

/// A library is the name it's used by, whatever its folder is called.
#[test]
fn a_library_can_be_used_by_another_name_than_its_folders() {
    library("renamed_folder", &[("lib.som", "pub fn answer() -> i32 = 42;\n")]);
    let (_dir, main) = program(
        "use better from \"../../libs/renamed_folder\";\n\nfn main() -> i32 = better::answer();\n",
    );

    assert_eq!(exit_code(&main), 42);
}

/// With no `from`, a name that isn't a module of the program is the library `libs/<name>`
/// nearest up the directories from it.
#[test]
fn a_library_in_libs_is_found_without_from() {
    library("undeclared", &[("lib.som", "pub fn answer() -> i32 = 42;\n")]);
    let (_dir, main) = program("use undeclared;\n\nfn main() -> i32 = undeclared::answer();\n");

    assert_eq!(exit_code(&main), 42);
}

/// With no `from` and no `libs/<name>` up the directories, it isn't found.
#[test]
fn a_library_in_no_libs_folder_isnt_found() {
    let (_dir, main) = program("use nowhere_at_all;\n\nfn main() -> i32 = nowhere_at_all::answer();\n");

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("module `nowhere_at_all` not found")), "{errors:#?}");
}

/// Declared once, at the root, the rest of the program uses the library by its name: also
/// from its modules in folders of their own.
#[test]
fn a_library_declared_at_the_root_is_used_by_the_modules_below_it() {
    library("shared_lib", &[("lib.som", "pub fn answer() -> i32 = 40;\n")]);
    let (dir, main) = program(
        "use shared_lib from \"../../libs/shared_lib\";\nuse helpers;\n\n\
         fn main() -> i32 = helpers::more() + shared_lib::answer();\n",
    );
    let helpers = dir.path().join("helpers");
    std::fs::create_dir(&helpers).unwrap();
    std::fs::write(
        helpers.join("lib.som"),
        "use shared_lib;\n\npub fn more() -> i32 = shared_lib::answer() / 20;\n",
    )
    .unwrap();

    assert_eq!(exit_code(&main), 42);
}

/// A library is declared at the root of what uses it: not in one of its modules, where the
/// rest of it couldn't see it.
#[test]
fn a_library_declared_below_the_root_is_an_error() {
    library("deep_lib", &[("lib.som", "pub fn answer() -> i32 = 42;\n")]);
    let (dir, main) = program("use helpers;\n\nfn main() -> i32 = helpers::more();\n");
    let helpers = dir.path().join("helpers");
    std::fs::create_dir(&helpers).unwrap();
    std::fs::write(
        helpers.join("lib.som"),
        "use deep_lib from \"../../../libs/deep_lib\";\n\npub fn more() -> i32 = deep_lib::answer();\n",
    )
    .unwrap();

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("is declared at the root")), "{errors:#?}");
}

/// A folder that isn't there, or is on another machine, is said.
#[test]
fn a_source_that_isnt_a_folder_here_is_said() {
    let (_dir, main) = program(
        "use nowhere from \"../../libs/nowhere\";\nuse remote from \"https://example.com/remote.git\";\n\n\
         fn main() -> i32 = 0;\n",
    );

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("there's no folder there")), "{errors:#?}");
    assert!(errors.iter().any(|e| e.contains("a package from a git repository is named in `@package.som`")), "{errors:#?}");
}

/// A name is one library in a program: two libraries that use the same name for different
/// folders can't be told apart by the program that uses both.
#[test]
fn one_name_for_two_folders_is_an_error() {
    library("conflict_one", &[("lib.som", "pub fn one() -> i32 = 1;\n")]);
    library("conflict_two", &[("lib.som", "pub fn two() -> i32 = 2;\n")]);
    library(
        "conflict_left",
        &[("lib.som", "use shared from \"../conflict_one\";\n\npub fn left() -> i32 = shared::one();\n")],
    );
    library(
        "conflict_right",
        &[("lib.som", "use shared from \"../conflict_two\";\n\npub fn right() -> i32 = shared::two();\n")],
    );
    let (_dir, main) = program(
        "use conflict_left from \"../../libs/conflict_left\";\n\
         use conflict_right from \"../../libs/conflict_right\";\n\n\
         fn main() -> i32 = conflict_left::left() + conflict_right::right();\n",
    );

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("package `shared` is two different folders")), "{errors:#?}");
}

/// A folder is one library: under two names it would be two, with types of their own.
#[test]
fn one_folder_under_two_names_is_an_error() {
    library("twice_lib", &[("lib.som", "pub fn answer() -> i32 = 42;\n")]);
    let (_dir, main) = program(
        "use first from \"../../libs/twice_lib\";\nuse second from \"../../libs/twice_lib\";\n\n\
         fn main() -> i32 = first::answer() + second::answer();\n",
    );

    let errors = found(&analyzed(&main, &[]));
    assert!(errors.iter().any(|e| e.contains("is used as `first` and as `second`")), "{errors:#?}");
}

/// Libraries that use each other are an error that says who uses whom.
#[test]
fn libraries_using_each_other_are_an_error_naming_them() {
    library(
        "cycle_a",
        &[("lib.som", "use cycle_b from \"../cycle_b\";\n\npub fn a() -> i32 = cycle_b::b();\n")],
    );
    library(
        "cycle_b",
        &[("lib.som", "use cycle_a from \"../cycle_a\";\n\npub fn b() -> i32 = cycle_a::a();\n")],
    );
    let (_dir, main) = program(
        "use cycle_a from \"../../libs/cycle_a\";\n\nfn main() -> i32 = cycle_a::a();\n",
    );

    let errors = found(&analyzed(&main, &[]));
    assert!(
        errors.iter().any(|e| e.contains("uses itself") && e.contains("`cycle_a`, which uses `cycle_b`, which uses `cycle_a`")),
        "{errors:#?}"
    );
}
