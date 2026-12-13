//! Runs every program in `corpus/` through the compiler and checks it against
//! its header. `build.rs` generates one test per case into the `cases` module.

mod cache;
mod header;

pub use header::{Expect, Header};

use som_driver::toolchain::{Target, Toolchain, Triple};
use som_driver::{Error, Failed};
use std::path::Path;

/// How much memory the run (and what it starts) can take, in GB, unless `SOM_CORPUS_MEMORY_GB`
/// says otherwise: a case the compiler loops on then fails, rather than filling the machine.
const MEMORY_GB: u64 = 16;

fn cap_memory() {
    static CAPPED: std::sync::Once = std::sync::Once::new();
    CAPPED.call_once(|| {
        let gb = std::env::var("SOM_CORPUS_MEMORY_GB")
            .ok()
            .and_then(|gb| gb.parse().ok())
            .unwrap_or(MEMORY_GB);
        // The heap rather than the address space: node reserves far more of that than it uses.
        let bytes = gb << 30;
        let limit = libc::rlimit {
            rlim_cur: bytes,
            rlim_max: bytes,
        };
        unsafe { libc::setrlimit(libc::RLIMIT_DATA, &limit) };
    });
}

pub fn run_case(path: &str) {
    cap_memory();
    let path = Path::new(path);
    let main = if path.is_dir() {
        path.join("main.som")
    } else {
        path.to_path_buf()
    };
    let header = Header::parse(&std::fs::read_to_string(&main).unwrap());

    // `SOM_NO_OPTIMIZE=1`: the program as lowering made it, which has to work too.
    // `SOM_TARGET=web`: built for another system, and run there (the web's under node).
    let triple = std::env::var("SOM_TARGET").ok().map(|name| {
        Triple::named(&name).unwrap_or_else(|| panic!("SOM_TARGET: no system is called `{name}`"))
    });
    let options = som_driver::Options {
        no_optimize: std::env::var_os("SOM_NO_OPTIMIZE").is_some(),
        test: header.tests,
        toolchain: Toolchain {
            target: Target::new(triple, None),
            ..Toolchain::default()
        },
        ..Default::default()
    };
    // The standard library, checked once for every case (`SOM_CORPUS_WHOLE=1`: with each).
    let result = match library(&options) {
        Some(library) => som_driver::check_on(path, &options, library),
        None => som_driver::check(path, &options),
    };

    if let Ok(checked) = &result {
        let problems = checked.mir.validate();
        assert!(
            problems.is_empty(),
            "invalid MIR (a compiler bug):\n{}",
            problems.join("\n")
        );
    }

    // A program that needs a C library or header that isn't here can't be checked.
    if let (Expect::Ok | Expect::Exit(_), Err(Failed { errors, .. })) = (&header.expect, &result) {
        if skip_missing(path, errors) {
            return;
        }
    }

    match (&header.expect, result) {
        (Expect::Ok, Ok(_)) => {}
        (Expect::Exit(expected), Ok(checked)) => {
            let c = som_driver::emit_c(&checked)
                .unwrap_or_else(|e| panic!("build failed:\n{}", som_term::plain(&e.to_diagnostic())));
            let cache = cache::Cache::open();
            let key = cache.as_ref().map(|_| cache::key(&checked, &c));
            let cached = (cache.as_ref().zip(key.as_deref())).and_then(|(cache, key)| cache.get(key));
            let code = cached.unwrap_or_else(|| {
                let code = build_and_run(&checked, c);
                if let (Some(cache), Some(key)) = (&cache, &key) {
                    cache.put(key, code);
                }
                code
            });
            // Exit codes are truncated to a byte by the OS.
            assert_eq!(
                code,
                expected & 0xff,
                "wrong exit code for {}",
                path.display()
            );
        }
        (Expect::Error(kinds), Err(Failed { errors, .. })) => {
            for kind in kinds {
                assert!(
                    errors.iter().any(|e| &e.kind() == kind),
                    "expected a `{kind}` error, got:\n{}",
                    describe(&errors)
                );
            }
        }
        (Expect::Error(_), Ok(_)) => {
            panic!("expected an error, but {} compiled cleanly", path.display())
        }
        (_, Err(Failed { errors, .. })) => {
            panic!("expected success, got errors:\n{}", describe(&errors))
        }
    }
}

/// A library or example of the repository's, a folder: it checks without errors. Where a C library
/// it uses isn't built here, or a header it imports isn't installed, it can't be checked, which
/// is said and passes.
pub fn check_project(path: &str) {
    cap_memory();
    let path = Path::new(path);
    let options = som_driver::Options::default();
    let result = match library(&options) {
        Some(library) => som_driver::check_on(path, &options, library),
        None => som_driver::check(path, &options),
    };
    let Err(Failed { errors, .. }) = result else {
        return;
    };
    if skip_missing(path, &errors) {
        return;
    }
    panic!("{} has errors:\n{}", path.display(), describe(&errors));
}

/// Whether the errors say a C library isn't built here or a header isn't installed, so what has
/// them can't be checked: it is said, and passes.
fn skip_missing(path: &Path, errors: &[Error]) -> bool {
    let missing: Vec<&Error> = errors
        .iter()
        .filter(|e| matches!(e.kind().as_str(), "LibraryNotFound" | "HeaderNotFound"))
        .collect();
    if missing.is_empty() {
        return false;
    }
    eprintln!(
        "skipped {}: what it needs isn't here\n{}",
        path.display(),
        missing
            .iter()
            .map(|e| som_term::plain(&e.to_diagnostic()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    true
}

/// The standard library for the cases' system, checked once.
fn library(options: &som_driver::Options) -> Option<&'static som_driver::Session> {
    // Its errors are kept too, so each case fails at once rather than checking it again.
    static LIBRARY: std::sync::OnceLock<Result<som_driver::Session, String>> =
        std::sync::OnceLock::new();
    if std::env::var_os("SOM_CORPUS_WHOLE").is_some() {
        return None;
    }
    let library = LIBRARY.get_or_init(|| {
        let options = som_driver::Options {
            toolchain: options.toolchain.clone(),
            ..Default::default()
        };
        som_driver::Session::check(&options).map_err(|Failed { errors, .. }| describe(&errors))
    });
    match library {
        Ok(library) => Some(library),
        Err(errors) => panic!("the standard library has errors:\n{errors}"),
    }
}

/// Builds the program from its C and runs it: what it exited with.
fn build_and_run(checked: &som_driver::Checked, c: String) -> i32 {
    let dir = tempfile::tempdir().unwrap();
    let exe = som_driver::build_c(checked, c, &dir.path().join("program"), &Default::default())
        .unwrap_or_else(|e| panic!("build failed:\n{}", som_term::plain(&e.to_diagnostic())));
    let status = som_driver::run(checked, &exe, &[]).expect("could not start the program");
    status.code().expect("program was killed by a signal")
}

fn describe(errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| som_term::plain(&e.to_diagnostic()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The standard library, checked as the program: the only time its own bodies are proven
/// and borrow-checked, as a program only lowers what it reaches of it.
#[test]
fn the_standard_library_checks() {
    let root = som_driver::stdlib::root().expect("the standard library should be found");
    let options = som_driver::Options::default();
    if let Err(Failed { errors, .. }) = som_driver::check(&root.join("prelude.som"), &options) {
        panic!("the standard library has errors:\n{}", describe(&errors));
    }
}

#[cfg(test)]
mod cases {
    include!(concat!(env!("OUT_DIR"), "/cases.rs"));
}
