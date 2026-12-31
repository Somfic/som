use som_base::message::code;
use som_base::{Diagnostic, Label, Message, Notes, Span, msg};

/// Why a shader can't be compiled for the GPU, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderError {
    /// The shader being compiled.
    pub shader: String,
    pub message: Message,
    pub span: Span,
    pub label: Message,
    pub notes: Notes,
    /// How the shader gets to `span`: each call from the shader in, by the function it calls.
    pub calls: Vec<(String, Span)>,
}

impl ShaderError {
    pub fn to_diagnostic(&self) -> Diagnostic {
        let mut d = Diagnostic::error(self.message.clone())
            .with_label(Label::primary(self.span.clone(), self.label.clone()));
        for (name, span) in &self.calls {
            d = d.with_label(Label::secondary(
                span.clone(),
                msg![code(format!("{name}(…)")), " is called here"],
            ));
        }
        d = d.with_reason(msg![
            "while compiling shader ",
            code(&self.shader),
            " for the GPU"
        ]);
        d.with_notes(self.notes.clone())
    }
}

/// What went wrong, before it's known how the shader got there.
pub(crate) struct Problem {
    pub message: Message,
    pub span: Span,
    pub label: Message,
    pub notes: Notes,
}

/// A type the GPU doesn't have: `what` it is, and what to use instead.
#[derive(Debug)]
pub(crate) struct NoGpu {
    pub what: Message,
    pub notes: Notes,
}

impl NoGpu {
    pub fn new(what: impl Into<Message>, notes: Notes) -> Self {
        NoGpu {
            what: what.into(),
            notes,
        }
    }

    /// The problem it is at `span`, where `label` says what has the type.
    pub fn at(self, span: &Span, label: Message) -> Problem {
        Problem {
            message: msg!["the GPU has no ", self.what],
            span: span.clone(),
            label,
            notes: self.notes,
        }
    }
}
