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
                    let _ = stderr.write_all(over(*drawn, &text).as_bytes());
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

/// `text` drawn over the `drawn` lines drawn last, as one write: each line over the one that was
/// there, the rest of it cleared, and what's left under it after. Nothing is cleared first, so it
/// doesn't flash; and where the terminal can, it shows the whole of it at once (a synchronized
/// update), not as it comes.
fn over(drawn: usize, text: &str) -> String {
    let mut out = String::from("\x1b[?2026h");
    if drawn > 0 {
        out += &format!("\x1b[{drawn}F");
    }
    for line in text.lines() {
        out += line;
        out += "\x1b[K\n";
    }
    out += "\x1b[J\x1b[?2026l";
    out
}

/// Back to the start of the `lines` drawn last, and everything after it cleared.
fn erase(lines: usize) -> String {
    match lines {
        0 => String::new(),
        lines => format!("\x1b[{lines}F\x1b[J"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_drawn_over_the_last_without_clearing_it_first() {
        let frame = over(2, "one\ntwo\nthree\n");
        assert!(frame.starts_with("\x1b[?2026h\x1b[2F"), "{frame:?}");
        // Each line clears only what's left of itself; what's under all of them after.
        assert!(!frame[..frame.find("three").unwrap()].contains("\x1b[J"), "{frame:?}");
        assert!(frame.ends_with("three\x1b[K\n\x1b[J\x1b[?2026l"), "{frame:?}");
        assert!(over(0, "one\n").starts_with("\x1b[?2026hone"), "nothing to go back over");
    }
}
