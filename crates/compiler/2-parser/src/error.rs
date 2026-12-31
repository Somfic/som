use som_base::{Diagnostic, Fix, Label, Message, Notes, Span};

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: Message,
    /// The label on `span`, and the reasons and advice below it.
    pub notes: Notes,
    pub span: Span,
    /// Putting in what's missing, where it's missing: a `;`, a `)`.
    pub fix: Option<Fix>,
}

impl ParseError {
    pub(crate) fn new(span: Span, message: impl Into<Message>, notes: impl Into<Notes>) -> Self {
        ParseError {
            message: message.into(),
            notes: notes.into(),
            span,
            fix: None,
        }
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        let d = Diagnostic::error(self.message.clone())
            .with_label(Label::primary(self.span.clone(), self.notes.label.clone().unwrap_or_default()))
            .with_notes(self.notes.clone());
        match &self.fix {
            Some(fix) => d.with_fix(fix.clone()),
            None => d,
        }
    }
}
