use crate::Message;

/// What goes with a headline, each in the place it's shown: words alone are the label on the
/// code, and `reason(…)` and `advice(…)` lines of their own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    /// A fact about the code underlined: never an instruction, nor the headline again.
    pub label: Option<Message>,
    pub reasons: Vec<Message>,
    pub advice: Vec<Message>,
}

/// The rule behind an error, or where it came up.
pub fn reason(reason: impl Into<Message>) -> Notes {
    Notes::default().reason(reason)
}

/// What to do about an error.
pub fn advice(advice: impl Into<Message>) -> Notes {
    Notes::default().advice(advice)
}

/// What's so of the code underlined.
pub fn label(label: impl Into<Message>) -> Notes {
    Notes {
        label: Some(label.into()),
        ..Notes::default()
    }
}

impl Notes {
    pub fn reason(mut self, reason: impl Into<Message>) -> Self {
        self.reasons.push(reason.into());
        self
    }

    pub fn advice(mut self, advice: impl Into<Message>) -> Self {
        self.advice.push(advice.into());
        self
    }
}

impl From<Message> for Notes {
    fn from(words: Message) -> Self {
        label(words)
    }
}

impl From<&str> for Notes {
    fn from(words: &str) -> Self {
        label(words)
    }
}

impl From<String> for Notes {
    fn from(words: String) -> Self {
        label(words)
    }
}
