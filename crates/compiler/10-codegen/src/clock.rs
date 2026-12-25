//! What `som::time` reads, and `--profile` times functions by: put in only the programs that do.

use som_mir::Mir;

/// The runtime's function that gives the time.
const NOW: &str = "som_clock_now";

const RUNTIME: &str = include_str!("clock.c");

/// The runtime, if `mir` calls it, or its functions are timed.
pub(crate) fn runtime(mir: &Mir, profiling: bool) -> &'static str {
    match profiling || mir.funcs.iter().any(|f| f.link_name.as_deref() == Some(NOW)) {
        true => RUNTIME,
        false => "",
    }
}
