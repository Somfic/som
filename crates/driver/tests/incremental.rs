//! A program built again after each edit, from what's kept of its packages in memory (`som build
//! --watch`) and in its file (`som build`), against the same program built whole: the same errors,
//! warnings, output and exit code, whatever changed.

use som_driver::incremental::{Incremental, NotBuilt};
use som_driver::{BuildOptions, Failed, Options, Session};
use std::path::{Path, PathBuf};

/// What building and running a program comes to.
#[derive(PartialEq, Debug)]
enum Outcome {
    Ran { output: String, code: Option<i32>, warnings: Vec<String> },
    Wrong(Vec<String>),
}

fn said(diagnostics: impl Iterator<Item = som_base::Diagnostic>) -> Vec<String> {
    diagnostics.map(|d| som_term::plain(&d)).collect()
}

fn ran(checked: &som_driver::Checked, exe: &Path) -> Outcome {
    let run = std::process::Command::new(exe).output().unwrap();
    Outcome::Ran {
        output: String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr),
        code: run.status.code(),
        warnings: said(checked.warnings.iter().map(|w| w.to_diagnostic())),
    }
}

fn wrong(failed: Failed) -> Outcome {
    Outcome::Wrong(said(failed.errors.iter().map(|e| e.to_diagnostic())))
}

fn whole(path: &Path, output: &Path) -> Outcome {
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    let options = Options::default();
    let session = Session::saved_or_check(path, &options).expect("the packages have no errors");
    let (ast, errors) = som_driver::load_on_session(&session, path, &options.toolchain);
    if !errors.is_empty() {
        let errors = errors.into_iter().map(som_driver::Error::Load).collect();
        return wrong(Failed { errors, warnings: Vec::new() });
    }
    match som_driver::check_loaded_on(ast, &options, &session) {
        Ok(checked) => {
            let exe = som_driver::build(&checked, output, &BuildOptions::default()).unwrap();
            ran(&checked, &exe)
        }
        Err(failed) => wrong(failed),
    }
}

fn again(program: &mut Incremental, output: &Path) -> Outcome {
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    match program.build(output, &BuildOptions::default()) {
        Ok((checked, exe)) => ran(&checked, &exe),
        Err(NotBuilt::Failed(failed)) => wrong(failed),
        Err(NotBuilt::Build(e)) => panic!("{}", som_term::plain(&e.to_diagnostic())),
    }
}

const PACKAGE: &str = r#"
use som::io;

pub trait Shape {
    pub fn area(&self) -> i32
}

pub struct Square { pub side: i32 }

impl Shape for Square {
    fn area(&self) -> i32 = self.side * self.side
}

pub struct Loud { pub name: string }

impl Drop for Loud {
    fn drop(&mut self) { io::println("bye {self.name}") }
}

pub struct Pair<T> { pub a: T, pub b: T }

impl Pair where T is Copy {
    pub fn first(&self) -> T = self.a
    pub fn swapped(&self) -> Pair<T> = Pair { a: self.b, b: self.a }
}

pub fn twice<F is fn(i32) -> i32>(f: F, x: i32) -> i32 = f(f(x))

@require i < 3
pub fn at(i: usize) -> i32 {
    let xs = [10, 20, 30]
    xs[i]
}

pub fn total(shapes: &List<any Shape>) -> i32 {
    let mut sum = 0
    for s in shapes { sum += s.area() }
    sum
}

pub @const SIDES: i32 = 4
"#;

const PROGRAM: &str = r#"
use som::io;
use shapes;

@const SPEED: i32 = 1

struct Own { n: i32 }

impl shapes::Shape for Own {
    fn area(&self) -> i32 = self.n
}

fn step(x: i32) -> i32 = x + SPEED

fn main() -> i32 {
    let loud = shapes::Loud { name: "one" }
    let shapes: List<any shapes::Shape> = [shapes::Square { side: 3 }, Own { n: 5 }]
    let pair = shapes::Pair { a: 7, b: 9 }.swapped()
    io::println("{shapes::twice(step, 1)} {shapes::total(&shapes)} {pair.first()} {shapes::at(1)}")
    io::println(loud.name)
    // here
    shapes::SIDES
}
"#;

/// The program in a folder of its own beside its package, and what builds each way.
struct Both {
    dir: tempfile::TempDir,
    program: Incremental,
}

impl Both {
    fn new() -> Both {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["shapes", "program"] {
            std::fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
        write("shapes/@package.som", "Package {\n    name: \"shapes\"\n    uses: []\n}\n");
        write("shapes/lib.som", PACKAGE);
        write("program/@package.som", "Package {\n    name: \"program\"\n    uses: [local(\"../shapes\")]\n}\n");
        write("program/main.som", PROGRAM);
        let program = Incremental::new(&dir.path().join("program/main.som"), Options::default());
        Both { dir, program }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir.path().join(file)
    }

    /// The program built each way, which have to come to the same.
    fn build(&mut self) -> Outcome {
        let main = self.path("program/main.som");
        let whole = whole(&main, &self.path("program/.build/whole"));
        // By a process that has only the file an earlier one left, whatever changed since.
        let next = again(&mut Incremental::new(&main, Options::default()), &self.path("program/.build/next"));
        assert_eq!(next, whole);
        let output = self.path("program/.build/again");
        let built = again(&mut self.program, &output);
        assert_eq!(built, whole);
        built
    }

    /// `old` replaced by `new` in `file`, and the program built; then as it was again.
    fn with(&mut self, file: &str, old: &str, new: &str) -> Outcome {
        let path = self.path(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(old), "{old} is in {file}");
        std::fs::write(&path, text.replacen(old, new, 1)).unwrap();
        let built = self.build();
        std::fs::write(&path, text).unwrap();
        built
    }

    fn prints(&mut self, file: &str, old: &str, new: &str, line: &str) {
        match self.with(file, old, new) {
            Outcome::Ran { output, .. } => assert!(output.contains(line), "{output}"),
            Outcome::Wrong(errors) => panic!("{}", errors.join("\n")),
        }
    }

    fn fails(&mut self, file: &str, old: &str, new: &str, why: &str) {
        match self.with(file, old, new) {
            Outcome::Wrong(errors) => assert!(errors.join("\n").contains(why), "{}", errors.join("\n")),
            ran => panic!("it compiled: {ran:?}"),
        }
    }
}

const MAIN: &str = "program/main.som";
const LIB: &str = "shapes/lib.som";

#[test]
fn an_edited_program_is_built_as_from_nothing() {
    let mut both = Both::new();
    let first = both.build();
    let Outcome::Ran { output, code, .. } = &first else {
        panic!("it doesn't compile: {first:?}")
    };
    assert_eq!((output.as_str(), *code), ("3 14 9 20\none\nbye one\n", Some(4)));
    assert!(!both.program.went_on());
    both.prints(MAIN, "SPEED: i32 = 1", "SPEED: i32 = 10", "21 14 9 20");
    assert!(both.program.went_on());
    // More of its packages than it reached when the base was made: another copy of a generic, another
    // function, a list of something else.
    both.prints(MAIN, "// here", "io::println(\"{shapes::Pair { a: 1.5, b: 2.5 }.swapped().first()}\")", "2.5");
    assert!(both.program.went_on());
    both.prints(MAIN, "// here", "let words: List<string> = [\"a\", \"b\"]\n    for w in &words { io::println(\"word {w}\") }", "word b");
    both.prints(MAIN, "// here", "let n = 4\n    io::println(\"{shapes::twice(x => x * n, 2)}\")", "32");
    // Its own things of new types.
    both.prints(MAIN, "struct Own { n: i32 }", "struct Own { n: i32, m: string = \"\" }", "3 14 9 20");
    assert_eq!(both.build(), first);
}

#[test]
fn another_process_goes_on_from_the_file() {
    let both = Both::new();
    let (main, output) = (both.path(MAIN), both.path("program/.build/next"));
    let build = |edit: &str| {
        std::fs::write(&main, PROGRAM.replace("// here", edit)).unwrap();
        let mut program = Incremental::new(&main, Options::default());
        (again(&mut program, &output), program.went_on())
    };
    let (first, went_on) = build("");
    assert!(!went_on);
    let (second, went_on) = build("io::println(\"more\")");
    assert!(went_on && first != second);
    // One that's cut short, or that something else wrote to, is made again.
    let file = output.with_extension("base");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(build(""), (first, false));
    std::fs::remove_dir_all(both.path("program/.build/.objects")).unwrap();
    assert!(!build("").1);
    assert!(build("").1);
}

#[test]
fn an_edit_that_is_wrong_is_found_as_from_nothing() {
    let mut both = Both::new();
    both.build();
    both.fails(MAIN, "shapes::at(1)", "shapes::at(3)", "i < 3");
    both.fails(MAIN, "// here", "let moved = loud\n    io::println(moved.name)\n    io::println(loud.name)", "moved");
    both.fails(MAIN, "// here", "@assert(SPEED == 2)", "assert");
    both.fails(MAIN, "// here", "let xs = [1, 2]\n    let i = shapes.len\n    io::println(\"{xs[i]}\")", "xs");
    both.fails(MAIN, "// here", "let wrong: string = 1", "string");
    both.fails(MAIN, "fn step(x: i32)", "fn step(x: i32", "");
    both.prints(MAIN, "SPEED: i32 = 1", "SPEED: i32 = 2", "5 14 9 20");
    assert!(both.program.went_on());
}

#[test]
fn an_edited_package_is_what_the_program_is_built_with() {
    let mut both = Both::new();
    both.build();
    both.prints(LIB, "self.side * self.side", "self.side * self.side * 2", "3 23 9 20");
    assert!(!both.program.went_on());
    both.prints(LIB, "= f(f(x))", "= f(f(f(x)))", "4 14 9 20");
    both.prints(LIB, "pub @const SIDES: i32 = 4", "pub @const SIDES: i32 = 5", "3 14 9 20");
    both.prints(LIB, "pub struct Pair<T> { pub a: T, pub b: T }", "pub struct Pair<T> { pub b: T, pub a: T }", "3 14 9 20");
    both.fails(LIB, "pub fn twice<F is fn(i32) -> i32>(f: F, x: i32)", "pub fn twice<F is fn(i32) -> i32>(f: F, x: i32, y: i32)", "twice");
    both.prints(MAIN, "SPEED: i32 = 1", "SPEED: i32 = 2", "5 14 9 20");
}

/// Each case of the corpus that runs, in a folder of its own: built whole, then from a base, then by
/// one that reads that base from its file.
/// It takes minutes: `cargo test -p som_driver --test incremental -- --ignored`, and with
/// `SOM_CASES=closures` those with that in their path.
#[test]
#[ignore = "takes minutes"]
fn the_corpus_builds_again_from_its_bases() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let wanted = std::env::var("SOM_CASES").unwrap_or_default();
    let mut cases = Vec::new();
    let mut folders = vec![corpus.canonicalize().unwrap()];
    while let Some(folder) = folders.pop() {
        if folder.join("main.som").exists() {
            cases.push(folder.join("main.som"));
            continue;
        }
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => folders.push(path),
                false if path.extension().is_some_and(|e| e == "som") => cases.push(path),
                false => {}
            }
        }
    }
    cases.sort();
    cases.retain(|case| {
        let text = std::fs::read_to_string(case).unwrap();
        text.contains("// expect: exit") && !text.contains("// ignore") && !text.contains("// run: tests")
            && case.to_string_lossy().contains(&wanted)
    });
    let results = som_base::parallel::map(&cases, |case| {
        let dir = tempfile::tempdir().unwrap();
        let single = case.file_name().is_some_and(|name| name != "main.som");
        let main = dir.path().join("main.som");
        match single {
            true => std::fs::copy(case, &main).map(|_| ()).unwrap(),
            false => copy(case.parent().unwrap(), dir.path()),
        }
        let built = std::panic::catch_unwind(|| {
            let path = if single { &main } else { dir.path() };
            let whole = whole(path, &dir.path().join(".build/whole"));
            let output = dir.path().join(".build/again");
            let first = again(&mut Incremental::new(path, Options::default()), &output);
            let mut next = Incremental::new(path, Options::default());
            let second = again(&mut next, &output);
            let same = whole == first && whole == second;
            (same, next.went_on(), format!("{whole:#?}\n{first:#?}\n{second:#?}"))
        });
        match built {
            Ok((true, went_on, _)) => {
                if !went_on {
                    println!("built whole again: {}", case.display());
                }
                Ok(went_on)
            }
            Ok((false, _, both)) => Err(format!("{}: {both}", case.display())),
            Err(_) => Err(format!("{}: panicked", case.display())),
        }
    });
    let whole = results.iter().filter(|r| **r == Ok(false)).count();
    let wrong: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    println!("{} cases, {whole} built whole again, {} wrong", results.len(), wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.iter().map(|w| w.as_str()).collect::<Vec<_>>().join("\n\n"));
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let (path, name) = entry.map(|e| (e.path(), e.file_name())).unwrap();
        match path.is_dir() {
            true if name.to_string_lossy().starts_with(".build") => {}
            true => copy(&path, &to.join(name)),
            false => std::fs::copy(&path, to.join(name)).map(|_| ()).unwrap(),
        }
    }
}
