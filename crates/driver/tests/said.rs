//! What a program or package has the compiler say, `@meta::warn("…")`: each with where it points, which is the
//! program's own code, and the same however the program is built.

use som_driver::incremental::{Incremental, NotBuilt};
use som_driver::{BuildOptions, Error, Options, Warning, check};
use std::path::Path;

const PACKAGE: &str = r#"use som::meta

pub struct Grid<N: usize> { cells: [u8; N] }

impl<N: usize> Grid<N> {
    pub fn new() -> Self {
        limit<N>()
        Self { cells: [0; N] }
    }
}

fn limit<N: usize>() {
    @if N > 64 { @meta::warn("a Grid of {N} is slow") }
    @if N == 0 { @panic("a Grid needs a cell") }
}

pub fn named(name: string) -> i32 {
    if name.len > 3 { meta::hint("`{name}` could be shorter") }
    if name.len == 0 { meta::error("a name can't be empty") }
    1
}

fn its_own() -> usize {
    let grid: Grid<99> = Grid::new()
    grid.cells.len
}
"#;

/// A program using the package, and what's said of it: `warning: … | the code it points at`.
fn with_package(program: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["grid", "app"] {
        std::fs::create_dir(dir.path().join(folder)).unwrap();
    }
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    write("grid/@package.som", "Package { name: \"grid\" }\n");
    write("grid/grid.som", PACKAGE);
    write("app/@package.som", "Package { name: \"app\", uses: [local(\"../grid\")] }\n");
    write("app/main.som", program);
    let main = dir.path().join("app/main.som");
    let whole = said(&main);
    // Made, gone on from, and read back from its file.
    let output = dir.path().join("app/.build/app");
    let mut kept = Incremental::new(&main, Options::default());
    for _ in 0..2 {
        assert_eq!(built(&mut kept, &output), whole);
    }
    assert_eq!(built(&mut Incremental::new(&main, Options::default()), &output), whole);
    whole
}

fn built(program: &mut Incremental, output: &Path) -> Vec<String> {
    match program.build(output, &BuildOptions::default()) {
        Ok((checked, _)) => shown(&checked.warnings, &[]),
        Err(NotBuilt::Failed(failed)) => shown(&failed.warnings, &failed.errors),
        Err(_) => panic!("it builds"),
    }
}

fn said(main: &Path) -> Vec<String> {
    match check(main, &Options::default()) {
        Ok(checked) => shown(&checked.warnings, &[]),
        Err(failed) => shown(&failed.warnings, &failed.errors),
    }
}

fn shown(warnings: &[Warning], errors: &[Error]) -> Vec<String> {
    (warnings.iter().filter(|w| w.kind() == "Reported").map(Warning::to_diagnostic))
        .chain(errors.iter().map(Error::to_diagnostic))
        .map(|d| {
            let at = d.labels.iter().find(|l| l.is_primary).expect("it points somewhere");
            format!("{:?}: {} | {}", d.severity, d.message, at.span.get_text()).to_lowercase()
        })
        .collect()
}

#[test]
fn a_packages_are_said_where_the_program_uses_it() {
    let found = with_package(
        "use grid\n\n@const ONE = @grid::named(\"longer\")\n\n\
         fn main() -> i32 {\n    let _small: Grid<8> = Grid::new()\n    let _big: Grid<100> = Grid::new()\n    ONE - 1\n}\n",
    );
    assert_eq!(
        found,
        ["hint: `longer` could be shorter | @grid::named(\"longer\")", "warning: a grid of 100 is slow | let _big: grid<100> = grid::new()"]
    );
}

#[test]
fn a_packages_errors_are_too() {
    let found = with_package(
        "use grid\n\n@const ONE = @grid::named(\"\")\n\n\
         fn main() -> i32 {\n    let _none: Grid<0> = Grid::new()\n    ONE - 1\n}\n",
    );
    let mut found = found;
    found.sort();
    assert_eq!(
        found,
        ["error: a grid needs a cell | let _none: grid<0> = grid::new()", "error: a name can't be empty | @grid::named(\"\")"]
    );
}

/// Each is said, in the order they're written, and compiling goes on after an error.
#[test]
fn a_programs_own_are_said_where_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.som");
    let program = "use som::meta\n\n\
                   fn check(n: i32) {\n    if n > 4 { meta::warn(\"{n} is a lot\") }\n    if n < 0 { meta::error(\"{n} is negative\") }\n}\n\n\
                   fn size<N: i32>() -> i32 {\n    @if N > 8 { @meta::hint(\"{N} is big\") }\n    N\n}\n\n\
                   @check(7)\n@check(-1)\n@check(-2)\n\n\
                   fn main() -> i32 = size<9>() + size<10>()\n";
    std::fs::write(&main, program).unwrap();
    assert_eq!(
        said(&main),
        [
            "warning: 7 is a lot | meta::warn(\"{n} is a lot\")",
            "hint: 9 is big | @meta::hint(\"{n} is big\")",
            "hint: 10 is big | @meta::hint(\"{n} is big\")",
            "error: -1 is negative | meta::error(\"{n} is negative\")",
            "error: -2 is negative | meta::error(\"{n} is negative\")",
        ]
    );
}
