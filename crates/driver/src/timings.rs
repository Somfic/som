//! How long each pass takes: told, as each starts and finishes, to whoever [`listen`]s (`som
//! build` shows them as they go); and with `SOM_TIMINGS=1`, written to stderr as each finishes, with when it started.

use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

/// A pass of the build: `typecheck`, or a library's, `check` of `wgpu`.
#[derive(Debug, Clone, Copy)]
pub struct Pass<'a> {
    /// The library it's of, if it's one's.
    pub group: Option<&'a str>,
    pub step: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    Started(Pass<'a>),
    Finished(Pass<'a>, Duration),
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;

static LISTENER: RwLock<Option<Listener>> = RwLock::new(None);

/// Tells `listener` of each pass from now on, on the thread that runs it; or, with `None`, no
/// one any more.
pub fn listen(listener: Option<Listener>) {
    *LISTENER.write().unwrap_or_else(|e| e.into_inner()) = listener;
}

fn tell(event: Event) {
    if let Some(listener) = &*LISTENER.read().unwrap_or_else(|e| e.into_inner()) {
        listener(event);
    }
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SOM_TIMINGS").is_some_and(|v| !v.is_empty() && v != "0"))
}

/// When the first pass started: what the others are said to have started after.
fn first() -> Instant {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    *FIRST.get_or_init(Instant::now)
}

/// Runs pass `step`, saying how long it took.
pub(crate) fn time<T>(step: &str, pass: impl FnOnce() -> T) -> T {
    time_in(None, step, pass)
}

/// Runs `step` of library `group`'s passes, `check` of `wgpu`, saying how long it took.
pub(crate) fn time_in<T>(group: Option<&str>, step: &str, pass: impl FnOnce() -> T) -> T {
    let named = Pass { group, step };
    // How far along it is, as it says: not as the pass before it said.
    som_base::progress::clear();
    tell(Event::Started(named));
    first();
    let start = Instant::now();
    let result = pass();
    let took = start.elapsed();
    som_base::progress::clear();
    tell(Event::Finished(named, took));
    if on() {
        let name = match group {
            Some(group) => format!("{step} {group}"),
            None => step.to_string(),
        };
        let began = start.saturating_duration_since(first()).as_secs_f64() * 1000.0;
        eprintln!("{name:>12} {:>8.1} ms  from {began:>8.1} ms", took.as_secs_f64() * 1000.0);
    }
    result
}

/// What a pass's group starts with when it's a step of an extern library's line in the build's
/// progress, `extern:jolt`: its `clone`, `patch` and `build`.
pub const EXTERN: &str = "extern:";
