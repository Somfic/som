//! What's going on, redrawn in place as it changes: a few lines at the bottom of the terminal,
//! drawn again a few times a second over what they were, and taken away when it's done.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often it's drawn again.
const EVERY: Duration = Duration::from_millis(80);

pub struct Live {
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// How many lines are drawn now, to draw over.
    drawn: Arc<Mutex<usize>>,
}

impl Live {
    /// Draws what `draw` gives, again and again, after `after`: what's over quickly isn't shown
    /// at all. Not drawn at all where colours aren't, in a file or a pipe.
    pub fn start(after: Duration, draw: impl Fn() -> String + Send + 'static) -> Live {
        let done = Arc::new(AtomicBool::new(false));
        let drawn = Arc::new(Mutex::new(0));
        let thread = crate::color().then(|| {
            let (done, drawn) = (done.clone(), drawn.clone());
            std::thread::spawn(move || {
                let mut waited = Duration::ZERO;
                while !done.load(Ordering::Relaxed) {
                    std::thread::sleep(EVERY);
                    waited += EVERY;
                    if waited < after {
                        continue;
                    }
                    let text = draw();
                    // Drawn, or not, before it's taken away.
                    let mut drawn = drawn.lock().unwrap_or_else(|e| e.into_inner());
                    if done.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut stderr = std::io::stderr().lock();
                    let _ = write!(stderr, "{}{text}", erase(*drawn));
                    let _ = stderr.flush();
                    *drawn = text.lines().count();
                }
            })
        });
        Live { done, thread, drawn }
    }

    /// Stops drawing, and takes away what was drawn.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let mut drawn = self.drawn.lock().unwrap_or_else(|e| e.into_inner());
        if *drawn > 0 {
            let mut stderr = std::io::stderr().lock();
            let _ = write!(stderr, "{}", erase(*drawn));
            let _ = stderr.flush();
            *drawn = 0;
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.end();
    }
}

/// Back to the start of the `lines` drawn last, and everything after it cleared.
fn erase(lines: usize) -> String {
    match lines {
        0 => String::new(),
        lines => format!("\x1b[{lines}F\x1b[J"),
    }
}
