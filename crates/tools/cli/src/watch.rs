//! `som build --watch`: the program is built, and each time a file of it or of its packages is
//! saved it's built again by the same process, which has the packages in memory and compiled
//! (see `som_driver::incremental`). Each build checks all that a build from nothing does.

use crate::{BuildArgs, build_extern, build_options, can_write, default_output, left_unproven, options, report, ui};
use som_base::{message, msg};
use som_driver::incremental::{Incremental, NotBuilt};
use som_driver::toolchain::{Os, Target};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// How often the program's own files are looked at.
const EVERY: Duration = Duration::from_millis(20);

/// After how many of those its packages' are too, of which there are thousands.
const PACKAGES_EVERY: usize = 50;

/// Builds the program at `path` for `target`, to `output` if it's given, whenever it changes,
/// until it's stopped.
pub(crate) fn run(path: &Path, output: Option<&Path>, build: &BuildArgs, target: &Target) -> ExitCode {
    if target.os() == Os::Web || crate::is_library(path) || !build.check.emit.is_empty() {
        ui::error(msg![
            message::command("--watch"),
            " builds a program for this computer or another, without ",
            message::command("--emit"),
            ": not a library or a page",
        ]);
        return ExitCode::FAILURE;
    }
    let output = output.map_or_else(|| default_output(path, target), Path::to_path_buf);
    let options = options(&build.check, target, false);
    if !can_write(&output, &options.toolchain) {
        return ExitCode::FAILURE;
    }
    let build_packages = || build_extern(path, &build.check, &build.trust, target, "som build --watch");
    let mut program = Incremental::new(path, options);
    let mut ready = build_packages();
    let (mut near, mut seen) = (program.look_near(), program.look());
    loop {
        if ready {
            let started = Instant::now();
            match program.build(&output, &build_options(build)) {
                Ok((checked, exe)) => {
                    for warning in &checked.warnings {
                        ui::warning(warning);
                    }
                    let took = format!(" in {:.2} s", started.elapsed().as_secs_f64());
                    ui::success("built", msg![message::path(exe.display()), took, left_unproven(checked.unproven)]);
                }
                Err(NotBuilt::Failed(failed)) => report(path, failed),
                Err(NotBuilt::Build(e)) => ui::diagnostic(&e.to_diagnostic()),
            }
        }
        // Which packages it has may be known only since it was built.
        let now = program.look();
        let mut changed = !now.only_more_than(&seen) && now != seen;
        let mut beyond = changed && now.beyond_som(&seen);
        seen = now;
        let mut looked = 0;
        while !changed {
            std::thread::sleep(EVERY);
            looked += 1;
            changed = program.look_near() != near;
            if !changed && looked % PACKAGES_EVERY == 0 {
                let now = program.look();
                changed = now != seen;
                beyond |= now.beyond_som(&seen);
                seen = now;
            }
        }
        // An editor can write a file in steps.
        let mut settled = program.look_near();
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let now = program.look_near();
            if now == settled {
                break;
            }
            settled = now;
        }
        if !ready || beyond || settled.beyond_som(&near) {
            ready = build_packages();
        }
        // The packages' files are looked at by the build, and here once it's done.
        seen.replace(&near, &settled);
        near = settled;
    }
}
