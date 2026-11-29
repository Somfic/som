//! `SOM_TIMINGS=1`: how long each pass takes, written to stderr as it finishes.

use std::sync::OnceLock;
use std::time::Instant;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SOM_TIMINGS").is_some_and(|v| !v.is_empty() && v != "0"))
}

/// Runs `pass`, saying how long it took when timings are on.
pub(crate) fn time<T>(name: &str, pass: impl FnOnce() -> T) -> T {
    if !on() {
        return pass();
    }
    let start = Instant::now();
    let result = pass();
    eprintln!("{name:>12} {:>8.1} ms", start.elapsed().as_secs_f64() * 1000.0);
    result
}
