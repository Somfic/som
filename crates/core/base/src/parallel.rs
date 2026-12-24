//! Work done on as many threads as there are cores.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{Scope, ScopedJoinHandle};

/// `work` of each of `items`, in their order.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            beside(scope, || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else {
                        return;
                    };
                    let done = work(item);
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(done);
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results.into_iter().map(|r| r.expect("every item was done")).collect()
}

/// Does `work` to each of `items`.
pub fn each_mut<T: Send>(items: impl Iterator<Item = T>, work: impl Fn(T) + Sync) {
    // Handed out some at a time: most take less than handing one out does.
    const SOME: usize = 32;
    let items: Vec<T> = items.collect();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len().div_ceil(SOME));
    if workers < 2 {
        return items.into_iter().for_each(work);
    }
    let left = Mutex::new(items.into_iter());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            beside(scope, || {
                loop {
                    let some: Vec<T> = left.lock().unwrap_or_else(|e| e.into_inner()).by_ref().take(SOME).collect();
                    if some.is_empty() {
                        return;
                    }
                    some.into_iter().for_each(&work);
                }
            });
        }
    });
}

/// How much stack a thread has: `work` follows a program's code as deep as it goes.
const STACK: usize = 64 << 20;

/// Starts `work` beside what `scope`'s own thread does: [`joined`] gives what it made.
pub fn beside<'scope, R: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    work: impl FnOnce() -> R + Send + 'scope,
) -> ScopedJoinHandle<'scope, R> {
    (std::thread::Builder::new().stack_size(STACK))
        .spawn_scoped(scope, work)
        .expect("the system can start a thread")
}

/// What was started [`beside`] this made, once it's done; if it panicked, so does this.
pub fn joined<R>(work: ScopedJoinHandle<R>) -> R {
    work.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

#[cfg(test)]
mod tests {
    use super::map;

    #[test]
    fn results_come_in_the_order_of_the_items() {
        let items: Vec<u64> = (0..1000).collect();
        let squares = map(&items, |&n| n * n);
        assert_eq!(squares, items.iter().map(|n| n * n).collect::<Vec<_>>());
    }

    #[test]
    fn each_item_is_changed_once() {
        let mut items: Vec<u64> = (0..1000).collect();
        super::each_mut(items.iter_mut(), |n| *n += 1);
        assert_eq!(items, (1..=1000).collect::<Vec<_>>());
    }

    #[test]
    fn no_items_is_no_results() {
        assert!(map(&[] as &[u8], |&n| n).is_empty());
    }
}
