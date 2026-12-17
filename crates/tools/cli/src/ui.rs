//! Everything the CLI tells the user is a [`Diagnostic`], so it has the same shape
//! whether things went well or not, and whether or not it points into source code. How it's
//! shown is `som_term`'s; this gives it som's highlighting for code.

use som_base::{Diagnostic, Message};

pub use som_term::color;

/// `success("built", path)` shows `built: <path>`.
pub fn success(what: &'static str, subject: impl Into<Message>) {
    diagnostic(&Diagnostic::success(what, subject));
}

/// Whether hints are shown: only with `--hints`.
static HINTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn show_hints(shown: bool) {
    HINTS.store(shown, std::sync::atomic::Ordering::Relaxed);
}

/// Shows `warning`, unless it's a hint and hints aren't asked for: one that's nothing wrong,
/// only better written otherwise, like a needless call or `;`.
pub fn warning(warning: &som_driver::Warning) {
    if shown(warning) {
        self::diagnostic(&warning.to_diagnostic());
    }
}

/// Whether [`warning`] shows `warning`.
pub fn shown(warning: &som_driver::Warning) -> bool {
    let hint = warning.is_needless()
        || matches!(warning.to_diagnostic().severity, som_base::diagnostics::Severity::Hint);
    !hint || HINTS.load(std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    /// While [`kept`] runs: what would be shown, kept instead.
    static KEPT: std::cell::RefCell<Option<Vec<Diagnostic>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f`, keeping what it would show instead of showing it: `som check --fix` shows only
/// what it didn't fix.
pub fn kept<T>(f: impl FnOnce() -> T) -> (T, Vec<Diagnostic>) {
    KEPT.with(|kept| *kept.borrow_mut() = Some(Vec::new()));
    let result = f();
    (result, KEPT.with(|kept| kept.borrow_mut().take()).unwrap_or_default())
}

/// How many errors, warnings and hints have been shown since [`tally`] was last asked.
static SHOWN: [std::sync::atomic::AtomicUsize; 3] = [const { std::sync::atomic::AtomicUsize::new(0) }; 3];

/// `, 2 warnings, 5 hints`: how many of each were shown since it was last asked, those
/// there were any of, with what's being said of the errors left to the caller.
pub fn tally() -> Message {
    use som_base::message::{Tally, tally};
    let mut out = Message::default();
    for (i, kind) in [Tally::Errors, Tally::Warnings, Tally::Hints].into_iter().enumerate() {
        let count = SHOWN[i].swap(0, std::sync::atomic::Ordering::Relaxed);
        if count > 0 && kind != Tally::Errors {
            out.push(", ");
            out.push(tally(kind, count));
        }
    }
    out
}

pub fn diagnostic(diagnostic: &Diagnostic) {
    let keeping = KEPT.with(|kept| kept.borrow_mut().as_mut().map(|k| k.push(diagnostic.clone())));
    if keeping.is_some() {
        return;
    }
    use som_base::diagnostics::Severity;
    let shown = match diagnostic.severity {
        Severity::Error => Some(0),
        Severity::Warning => Some(1),
        Severity::Hint => Some(2),
        _ => None,
    };
    if let Some(i) = shown {
        SHOWN[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    // Not in the box of a build going on, but above it: the box is drawn again under it, as the
    // build may go on after a warning.
    crate::progress::hide();
    som_term::print_diagnostic(diagnostic, Some(som_driver::highlight));
    crate::progress::show();
}

pub fn error(message: impl Into<Message>) {
    diagnostic(&Diagnostic::error(message));
}
