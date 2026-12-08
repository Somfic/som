//! Everything the CLI tells the user is a [`Diagnostic`], so it has the same shape
//! whether things went well or not, and whether or not it points into source code. How it's
//! shown is `som_term`'s; this gives it som's highlighting for code.

use som_base::{Diagnostic, Message};

pub use som_term::color;

/// `success("built", path)` shows `built: <path>`.
pub fn success(what: &'static str, subject: impl Into<Message>) {
    diagnostic(&Diagnostic::success(what, subject));
}

pub fn diagnostic(diagnostic: &Diagnostic) {
    // Not in the box of a build going on, but above it: the box is drawn again under it, as the
    // build may go on after a warning.
    crate::progress::hide();
    som_term::print_diagnostic(diagnostic, Some(som_driver::highlight));
    crate::progress::show();
}

pub fn error(message: impl Into<Message>) {
    diagnostic(&Diagnostic::error(message));
}
