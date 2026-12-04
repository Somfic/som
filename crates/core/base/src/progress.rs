//! How far along the pass that's running is, for whoever's showing it: `312` of `1600`
//! functions. A pass says so as it goes, which costs two stores; it's read only to show it.
//! What's said is the last pass's until another says otherwise, so whoever times the passes
//! [`clear`]s it as each starts and ends.

use std::sync::atomic::{AtomicU64, Ordering};

static DONE: AtomicU64 = AtomicU64::new(0);
static OF: AtomicU64 = AtomicU64::new(0);

/// `done` of `of` things done.
pub fn done(done: usize, of: usize) {
    OF.store(of as u64, Ordering::Relaxed);
    DONE.store(done as u64, Ordering::Relaxed);
}

/// Nothing said yet.
pub fn clear() {
    OF.store(0, Ordering::Relaxed);
    DONE.store(0, Ordering::Relaxed);
}

/// How far along it is, if it's said: done, of how many.
pub fn now() -> Option<(u64, u64)> {
    let of = OF.load(Ordering::Relaxed);
    let done = DONE.load(Ordering::Relaxed);
    (of > 0).then_some((done.min(of), of))
}
