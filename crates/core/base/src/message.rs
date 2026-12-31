//! A diagnostic's text: plain words mixed with tagged parts of the program, each shown in
//! its theme colour in a terminal, or between backticks without colour.

use std::fmt::Display;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message(pub Vec<Part>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    /// Syntax-highlighted som.
    Code(String),
    Type(String),
    Name(Kind, String),
    Path(String),
    /// A shell command, flag or environment variable.
    Command(String),
    /// How many errors, warnings or hints, `2 warnings`: in their colour, and plain without.
    Tally(Tally, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tally {
    Errors,
    Warnings,
    Hints,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Var,
    Func,
    Struct,
    Field,
    Keyword,
    Module,
}

/// A [`Message`] from parts, strings (plain text) and other messages.
#[macro_export]
macro_rules! msg {
    ($($part:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut message = $crate::message::Message::default();
        $(message.push($part);)*
        message
    }};
}

/// `2 warnings`, `1 error`: `count` of `what`, said as one or many.
pub fn tally(kind: Tally, count: usize) -> Part {
    let what = match kind {
        Tally::Errors => "error",
        Tally::Warnings => "warning",
        Tally::Hints => "hint",
    };
    let plural = if count == 1 { "" } else { "s" };
    Part::Tally(kind, format!("{count} {what}{plural}"))
}

pub fn code(s: impl Display) -> Part {
    Part::Code(s.to_string())
}

pub fn ty(s: impl Display) -> Part {
    Part::Type(s.to_string())
}

pub fn path(s: impl Display) -> Part {
    Part::Path(s.to_string())
}

pub fn command(s: impl Display) -> Part {
    Part::Command(s.to_string())
}

pub fn var(s: impl Display) -> Part {
    Part::Name(Kind::Var, s.to_string())
}

pub fn func(s: impl Display) -> Part {
    Part::Name(Kind::Func, s.to_string())
}

pub fn struct_name(s: impl Display) -> Part {
    Part::Name(Kind::Struct, s.to_string())
}

pub fn field(s: impl Display) -> Part {
    Part::Name(Kind::Field, s.to_string())
}

pub fn keyword(s: impl Display) -> Part {
    Part::Name(Kind::Keyword, s.to_string())
}

pub fn module(s: impl Display) -> Part {
    Part::Name(Kind::Module, s.to_string())
}

impl From<&str> for Part {
    fn from(s: &str) -> Self {
        Part::Text(s.to_string())
    }
}

impl From<String> for Part {
    fn from(s: String) -> Self {
        Part::Text(s)
    }
}

impl From<&String> for Part {
    fn from(s: &String) -> Self {
        Part::Text(s.clone())
    }
}

impl From<&str> for Message {
    fn from(s: &str) -> Self {
        Message::written(s)
    }
}

impl From<String> for Message {
    fn from(s: String) -> Self {
        Message::written(&s)
    }
}

impl From<&String> for Message {
    fn from(s: &String) -> Self {
        Message::written(s)
    }
}

impl From<Part> for Message {
    fn from(part: Part) -> Self {
        Message(vec![part])
    }
}

impl Message {
    /// Plain words, with what's between backticks in them as code: "remove the `mut`" is
    /// highlighted as `msg!["remove the ", code("mut")]` is. An odd backtick is left as it is.
    fn written(s: &str) -> Message {
        if !s.contains('`') || s.matches('`').count() % 2 == 1 {
            return Message(vec![Part::Text(s.to_string())]);
        }
        let parts = s.split('`').enumerate().map(|(i, piece)| match i % 2 {
            0 => Part::Text(piece.to_string()),
            _ => Part::Code(piece.to_string()),
        });
        Message(parts.filter(|p| !matches!(p, Part::Text(t) if t.is_empty())).collect())
    }

    pub fn push(&mut self, more: impl Into<Message>) {
        self.0.extend(more.into().0);
    }

    /// Without colour: each tagged part between backticks. `som_term` shows it in colour.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        for part in &self.0 {
            match part {
                Part::Text(s) | Part::Tally(_, s) => out.push_str(s),
                _ => {
                    out.push('`');
                    out.push_str(part.content());
                    out.push('`');
                }
            }
        }
        out
    }

    /// `a`, `a and b`, `a, b and c`, with `last` for the final `and`.
    pub fn list(items: impl IntoIterator<Item = Part>, last: &str) -> Message {
        let items: Vec<Part> = items.into_iter().collect();
        let mut out = Message(Vec::new());
        let count = items.len();
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                out.0.push(if i + 1 == count { last } else { ", " }.into());
            }
            out.0.push(item);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|p| p.content().is_empty())
    }
}

impl Part {
    fn content(&self) -> &str {
        match self {
            Part::Text(s)
            | Part::Code(s)
            | Part::Type(s)
            | Part::Path(s)
            | Part::Command(s)
            | Part::Tally(_, s)
            | Part::Name(_, s) => s,
        }
    }
}

impl Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.plain())
    }
}
