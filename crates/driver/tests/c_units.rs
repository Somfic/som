//! A program built as several C files: it runs as one does, and a build keeps what it made
//! of the units that didn't change.

use som_driver::{BuildOptions, build_units, check, run};
use std::collections::BTreeSet;
use std::path::Path;

const UNITS: usize = 4;

/// A program that uses text, optionals, closures and structs across functions, `tweak`
/// long enough to stay a function of its own, and `small` short enough to be copied.
fn program(tweak: i32) -> String {
    format!(
        "struct Point {{ x: i32, y: i32 }}
         fn small(p: &Point) -> i32 = p.x + p.y
         fn tweak(p: &Point) -> i32 {{
             let mut total = {tweak};
             let mut i = 0;
             while i < p.x {{
                 total += i;
                 i += 1;
             }}
             let mut j = 0;
             while j < p.y {{
                 total += j * 2;
                 j += 1;
             }}
             total
         }}
         fn find(xs: &List<i32>, wanted: i32) -> i32? {{
             for x in xs.iter() {{
                 if *x == wanted {{ return *x; }}
             }}
             none
         }}
         fn apply<F: fn(i32) -> i32>(f: F, x: i32) -> i32 = f(f(x))
         fn main() -> i32 {{
             let p = Point {{ x: 3, y: 4 }};
             let mut xs: List<i32> = List::empty();
             xs.push(5);
             xs.push(7);
             let found = find(&xs, 7) else {{ return 99 }};
             let doubled = apply(x => x * 2, found);
             let name = \"abc\";
             small(&p) + tweak(&p) + doubled + name.len as i32
         }}\n"
    )
}

fn objects(dir: &Path) -> BTreeSet<String> {
    let cache = dir.join(".objects");
    std::fs::read_dir(cache)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// Builds `source` in `dir` as units, and runs it: its exit code.
fn built(dir: &Path, source: &str) -> i32 {
    let file = dir.join("main.som");
    std::fs::write(&file, source).unwrap();
    let checked = check(&file, &Default::default()).expect("it compiles");
    let exe = build_units(&checked, UNITS, &dir.join("program"), &BuildOptions::default())
        .unwrap_or_else(|e| panic!("it builds: {:?}", e));
    run(&checked, &exe, &[]).unwrap().code().expect("it exits")
}

#[test]
fn a_program_in_units_runs_as_one_file_does() {
    let dir = tempfile::tempdir().unwrap();
    // small 7, tweak 10 + (0 + 1 + 2) + (0 + 2 + 4 + 6) = 25, doubled 28, name 3.
    assert_eq!(built(dir.path(), &program(10)), 7 + 25 + 28 + 3);
}

#[test]
fn a_build_keeps_the_units_that_didnt_change() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path(), &program(10));
    let first = objects(dir.path());
    assert!(first.len() >= 2, "{first:?}");

    // As it was: nothing to compile.
    built(dir.path(), &program(10));
    assert_eq!(objects(dir.path()), first);

    // One function's body changed: its unit is compiled again, and no other.
    assert_eq!(built(dir.path(), &program(11)), 7 + 26 + 28 + 3);
    let second = objects(dir.path());
    assert_eq!(second.difference(&first).count(), 1, "{first:?} {second:?}");
}
