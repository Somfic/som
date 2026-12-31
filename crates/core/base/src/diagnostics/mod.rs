use std::fmt::Display;
use std::sync::Arc;

use crate::message::Message;
use crate::{Source, Span};

mod notes;
mod palette;
mod text;

pub use notes::{Notes, advice, label, reason};
pub use palette::*;
pub use text::{closest_match, edit_distance, pascal_case, snake_case};

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    /// Lines from elsewhere, like a C compiler's output, shown as they are.
    pub trace: Vec<String>,
    /// What's wrong, in one clause: not why, nor what to do.
    pub message: Message,
    /// The rule behind it, or where it came up: what no label can say of one place.
    pub reasons: Vec<Message>,
    /// What to do about it, one thing each.
    pub advice: Vec<Message>,
    pub labels: Vec<Label>,
    pub fixes: Vec<Fix>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub title: Message,
    /// An empty span inserts.
    pub edits: Vec<(Span, String)>,
}

impl Fix {
    pub fn change_to(span: Span, text: impl Into<String>) -> Fix {
        let text = text.into();
        Fix::replace(
            crate::msg!["change to ", crate::message::code(&text)],
            span,
            text,
        )
    }

    pub fn replace(title: impl Into<Message>, span: Span, text: impl Into<String>) -> Fix {
        Fix {
            title: title.into(),
            edits: vec![(span, text.into())],
        }
    }

    pub fn add_line(title: impl Into<Message>, source: Arc<Source>, line: &str) -> Fix {
        Fix {
            title: title.into(),
            edits: vec![(Span::from_range(0..0, source), format!("{line}\n"))],
        }
    }
}

impl Diagnostic {
    fn new(severity: Severity, message: impl Into<Message>) -> Self {
        Self {
            severity,
            trace: vec![],
            message: message.into(),
            reasons: vec![],
            advice: vec![],
            labels: vec![],
            fixes: vec![],
        }
    }

    pub fn error(message: impl Into<Message>) -> Self {
        Self::new(Severity::Error, message)
    }

    pub fn warning(message: impl Into<Message>) -> Self {
        Self::new(Severity::Warning, message)
    }

    pub fn hint(message: impl Into<Message>) -> Self {
        Self::new(Severity::Hint, message)
    }

    pub fn success(what: &'static str, message: impl Into<Message>) -> Self {
        Self::new(Severity::Success(what), message)
    }

    pub fn note(message: impl Into<Message>) -> Self {
        Self::new(Severity::Note, message)
    }

    pub fn with_label(mut self, label: impl Into<Label>) -> Self {
        self.labels.push(label.into());
        self
    }

    pub fn with_reason(mut self, reason: impl Into<Message>) -> Self {
        self.reasons.push(reason.into());
        self
    }

    /// The reasons and advice of `notes`; its label is for a span the caller has.
    pub fn with_notes(mut self, notes: Notes) -> Self {
        self.reasons.extend(notes.reasons);
        self.advice.extend(notes.advice);
        self
    }

    pub fn with_advice(mut self, advice: impl Into<Message>) -> Self {
        self.advice.push(advice.into());
        self
    }

    pub fn with_fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
        self
    }

    pub fn with_trace(mut self, trace: impl Into<String>) -> Self {
        self.trace.push(trace.into());
        self
    }
}

#[derive(Debug, Clone)]
pub enum Severity {
    Error,
    Warning,
    Note,
    /// Nothing's wrong, but it could be better: `fib(20)` could be `@fib(20)`.
    Hint,
    /// Labelled with what happened, like `wrote` or `built`.
    Success(&'static str),
}

impl Severity {
    /// `error`, `warning`, or what happened, `built`.
    pub fn name(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Hint => "hint",
            Severity::Success(what) => what,
        }
    }
}

impl Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone)]
pub struct Label {
    pub message: Message,
    pub span: Span,
    pub is_primary: bool,
}

impl Label {
    pub fn primary(span: Span, message: impl Into<Message>) -> Self {
        Label {
            message: message.into(),
            span,
            is_primary: true,
        }
    }

    pub fn secondary(span: Span, message: impl Into<Message>) -> Self {
        Label {
            message: message.into(),
            span,
            is_primary: false,
        }
    }
}

impl Span {
    pub fn label(&self, message: impl Into<Message>) -> Label {
        Label {
            message: message.into(),
            span: self.clone(),
            is_primary: true,
        }
    }
}
