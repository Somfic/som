//! Programs checked after libraries, each a compilation unit of its own: the standard library
//! first, then each library after the ones it uses, as `som` checks a program.
//!
//! The libraries here are found through `$SOM_PATH`, which is set once for the whole file
//! to a folder all of them are written in: each test gives its libraries names of its own.

use som_driver::toolchain::{Target, build_dir};
use som_driver::{Error, Failed, Library, Options};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder libraries are written in, which `$SOM_PATH` is.
fn libraries() -> &'static Path {
    static ROOT: OnceLock<tempfile::TempDir> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        // Every test goes through here first, before anything reads the environment.
        unsafe { std::env::set_var("SOM_PATH", dir.path()) };
        dir
    })
    .path()
}

/// Library `name`, from its files, found by `use name;`.
fn library(name: &str, files: &[(&str, &str)]) {
    let folder = libraries().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    for (file, source) in files {
        std::fs::write(folder.join(file), source).unwrap();
    }
}

/// A program of one file, in a folder of its own.
fn program(source: &str) -> (tempfile::TempDir, PathBuf) {
    libraries();
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.som");
    std::fs::write(&main, source).unwrap();
    (dir, main)
}

fn describe(errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| format!("{}", e.to_diagnostic()))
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
        .unwrap_or_else(|e| panic!("build failed:\n{}", e.to_diagnostic()));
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
            "use diamond_base;\n\
             pub trait Left { pub fn left_weight(&self) -> i32; }\n\
             impl Left for diamond_base::Counter {\n    fn left_weight(&self) -> i32 = .n * 2;\n}\n\
             pub fn line(n: i32) -> diamond_base::Shape { diamond_base::Shape::Line(n) }\n\
             pub fn double(x: bool) -> i32 = 2 if x else 0;\n",
        )],
    );
    library(
        "diamond_right",
        &[(
            "lib.som",
            "use diamond_base;\n\
             pub trait Right { pub fn right_weight(&self) -> i32; }\n\
             impl Right for diamond_base::Counter {\n    fn right_weight(&self) -> i32 = .n * 3;\n}\n\
             pub fn length(shape: &diamond_base::Shape) -> i32 {\n    \
                 match shape { diamond_base::Shape::Dot => 0, diamond_base::Shape::Line(n) => n }\n}\n",
        )],
    );
    let (dir, main) = program(
        "use diamond_base;\nuse diamond_left;\nuse diamond_right;\n\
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
        "use arith_a;\nuse arith_b;\n\n\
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
