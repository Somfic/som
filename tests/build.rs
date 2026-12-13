//! Generates one `#[test]` per case in `tests/corpus`, and one per package in `packages` and per
//! example in `example`, which only have to check.
//!
//! A case is either a single `.som` file, or a directory containing `main.som`
//! (a multi-file project). The expectation lives in the case's header comments.

#[allow(dead_code)] // the build script only needs what decides whether a case is ignored
#[path = "src/header.rs"]
mod header;

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// The packages and examples known not to check, and why: each test is ignored until it's fixed.
const FAILING: &[(&str, &str)] = &[
    (
        "packages/wgpu",
        "checked as the root, `webgpu.h`'s `WGPU_*_INIT` macros aren't found as `X::INIT` (TODO.md)",
    ),
    (
        "example/nbody",
        "11 indices `gpu::Buffer::get`'s `@require` can't prove (TODO.md)",
    ),
];

fn main() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let corpus = corpus
        .canonicalize()
        .expect("the corpus directory should exist");
    println!("cargo:rerun-if-changed={}", corpus.display());
    // `SOM_TARGET=web` runs the corpus built for the web: what it can't do there is skipped.
    println!("cargo:rerun-if-env-changed=SOM_TARGET");
    let web = std::env::var("SOM_TARGET").is_ok_and(|t| t == "web" || t.starts_with("wasm32"));

    let mut out = String::new();
    let mut categories: Vec<PathBuf> = read_sorted(&corpus)
        .into_iter()
        .filter(|p| p.is_dir())
        .collect();
    categories.sort();

    for category in categories {
        let name = ident(category.file_name().unwrap().to_str().unwrap());
        writeln!(out, "mod {name} {{").unwrap();
        for case in read_sorted(&category) {
            println!("cargo:rerun-if-changed={}", case.display());
            let main = if case.is_dir() {
                case.join("main.som")
            } else {
                case.clone()
            };
            if main.extension().is_none_or(|e| e != "som") || !main.exists() {
                continue;
            }
            let header = header::Header::parse(&fs::read_to_string(&main).unwrap());
            let test_name = ident(case.file_stem().unwrap().to_str().unwrap());
            let not_here = header.not_on_web.as_ref().filter(|_| web);
            if let Some(reason) = header.ignore.as_ref().or(not_here) {
                writeln!(out, "    #[ignore = {reason:?}]").unwrap();
            }
            writeln!(out, "    #[test]").unwrap();
            writeln!(
                out,
                "    fn {test_name}() {{ crate::run_case({:?}); }}",
                case.display().to_string()
            )
            .unwrap();
        }
        writeln!(out, "}}").unwrap();
    }

    // The repository's own libraries and examples, each checked as a whole: one test per
    // folder with som in it, `repo::packages::wgpu`, `repo::examples::sponza`.
    let repo = corpus.parent().unwrap().parent().unwrap();
    writeln!(out, "mod repo {{").unwrap();
    for (module, folder) in [("packages", "packages"), ("examples", "example")] {
        let folder = repo.join(folder);
        println!("cargo:rerun-if-changed={}", folder.display());
        writeln!(out, "mod {module} {{").unwrap();
        for project in read_sorted(&folder) {
            let has_som = project.is_dir()
                && read_sorted(&project)
                    .iter()
                    .any(|f| f.extension().is_some_and(|e| e == "som"));
            if !has_som {
                continue;
            }
            let name = project.file_name().unwrap().to_str().unwrap();
            let at = format!("{}/{name}", folder.file_name().unwrap().to_str().unwrap());
            if let Some((_, reason)) = FAILING.iter().find(|(p, _)| *p == at) {
                writeln!(out, "    #[ignore = {reason:?}]").unwrap();
            }
            writeln!(out, "    #[test]").unwrap();
            writeln!(
                out,
                "    fn {}() {{ crate::check_project({:?}); }}",
                ident(name),
                project.display().to_string()
            )
            .unwrap();
        }
        writeln!(out, "}}").unwrap();
    }
    writeln!(out, "}}").unwrap();

    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("cases.rs");
    fs::write(dest, out).unwrap();
}

fn read_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    entries
}

fn ident(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}
