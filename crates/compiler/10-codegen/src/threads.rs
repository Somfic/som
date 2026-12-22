//! What `som::parallel` and `som::task` run on, put in only the programs that use it.

use som_mir::Mir;

/// What every name in it starts with.
pub(crate) const PREFIX: &str = "som_threads_";

const RUNTIME: &str = include_str!("threads.c");

/// The runtime, if `mir` calls it.
pub(crate) fn runtime(mir: &Mir) -> &'static str {
    match mir.threaded {
        true => RUNTIME,
        false => "",
    }
}
