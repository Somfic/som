//! Runs every program in `corpus/` through the compiler and checks it against
//! its header. `build.rs` generates one test per case into the `cases` module.

mod header;

pub use header::{Expect, Header};

use som_driver::toolchain::{Target, Toolchain, Triple};
use som_driver::{Error, Failed};
use std::path::Path;

pub fn run_case(path: &str) {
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
    let result = som_driver::check(path, &options);

    if let Ok(checked) = &result {
        let problems = checked.mir.validate();
        assert!(
            problems.is_empty(),
            "invalid MIR (a compiler bug):\n{}",
            problems.join("\n")
        );
    }

    match (&header.expect, result) {
        (Expect::Ok, Ok(_)) => {}
        (Expect::Exit(expected), Ok(checked)) => {
            let dir = tempfile::tempdir().unwrap();
            let exe = som_driver::build(&checked, &dir.path().join("program"), &Default::default())
                .unwrap_or_else(|e| panic!("build failed:\n{}", e.to_diagnostic()));
            let status = som_driver::run(&checked, &exe, &[]).expect("could not start the program");
            let code = status.code().expect("program was killed by a signal");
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

fn describe(errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| format!("{}", e.to_diagnostic()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod cases {
    include!(concat!(env!("OUT_DIR"), "/cases.rs"));
}
