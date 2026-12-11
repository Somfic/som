use std::ops::Range;

/// A piece of text that has values written in it, `"total: {n}"`, by byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextPart {
    /// Text as written, escapes and all.
    Literal(Range<usize>),
    /// `{{` or `}}`: the brace itself.
    Brace(Range<usize>),
    /// What's between a `{` and the `}` after it.
    Value(Range<usize>),
    /// A `{` with no `}` after it.
    Unclosed(usize),
    /// A `}` with no `{` before it.
    Unopened(usize),
}

/// The one place text is split around its values: the lexer for colouring, the parser for
/// reading them.
pub fn text_parts(text: &str) -> Vec<TextPart> {
    let mut parts = Vec::new();
    let mut literal: Option<Range<usize>> = None;
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let (part, len) = if rest.starts_with("{{") || rest.starts_with("}}") {
            (Some(TextPart::Brace(at..at + 2)), 2)
        } else if rest.starts_with('\\') {
            // An escape is text, `\u{41}`'s braces too.
            (None, escape_len(rest))
        } else if rest.starts_with('{') {
            match closing_brace(rest) {
                Some(close) => (Some(TextPart::Value(at + 1..at + close)), close + 1),
                None => (Some(TextPart::Unclosed(at)), 1),
            }
        } else if rest.starts_with('}') {
            (Some(TextPart::Unopened(at)), 1)
        } else {
            (None, rest.chars().next().map_or(1, char::len_utf8))
        };
        match part {
            None => literal.get_or_insert(at..at).end = at + len,
            Some(part) => {
                parts.extend(literal.take().map(TextPart::Literal));
                parts.push(part);
            }
        }
        at += len;
    }
    parts.extend(literal.map(TextPart::Literal));
    parts
}

/// Where the `}` closing the value that `text`'s first `{` opens is: past the braces nested
/// in it, `"{P { x: 1 }.x}"`'s, and the text and characters in it, `"{f("}")}"`'s.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = 1;
    while at < text.len() {
        let rest = &text[at..];
        let c = rest.chars().next()?;
        match c {
            '"' => {
                at += 1 + text_len(&rest[1..])?;
                continue;
            }
            '\'' => {
                at += char_len(rest);
                continue;
            }
            '{' => depth += 1,
            '}' if depth == 0 => return Some(at),
            '}' => depth -= 1,
            _ => {}
        }
        at += c.len_utf8();
    }
    None
}

/// How long the character literal at the start of `text` is, `'}'` or `'\n'`; 1, the `'`
/// alone, if it isn't one.
fn char_len(text: &str) -> usize {
    let after = &text[1..];
    let inner = match after.chars().next() {
        Some('\\') => escape_len(after),
        Some('\'' | '\n') | None => return 1,
        Some(c) => c.len_utf8(),
    };
    match after[inner..].starts_with('\'') {
        true => inner + 2,
        false => 1,
    }
}

/// How long the escape at the start of `text`, a `\`, is as written: `\n` is 2, `\u{41}` 6.
fn escape_len(text: &str) -> usize {
    match text[1..].chars().next() {
        Some('u') if text[2..].starts_with('{') => text.find('}').map_or(2, |end| end + 1),
        Some(c) => 1 + c.len_utf8(),
        None => 1,
    }
}
/// How long the text after an opening `"` is, its closing `"` included. A value in it can hold
/// text of its own, `"{if a { "yes" } else { "no" }}"`, when it ends on the line it starts on;
/// otherwise the text ends at the next `"`, so a `{` without its `}` doesn't take the rest of the
/// file in. None if there's no closing `"`.
pub(crate) fn text_len(after: &str) -> Option<usize> {
    nested_text_len(after).or_else(|| plain_text_len(after))
}

fn nested_text_len(after: &str) -> Option<usize> {
    let mut at = 0;
    while at < after.len() {
        let rest = &after[at..];
        at += if rest.starts_with('"') {
            return Some(at + 1);
        } else if rest.starts_with('\\') {
            escape_len(rest)
        } else if rest.starts_with("{{") {
            2
        } else if rest.starts_with('{') {
            let close = closing_brace(rest)?;
            if rest[..close].contains('\n') {
                return None;
            }
            close + 1
        } else {
            rest.chars().next().map_or(1, char::len_utf8)
        };
    }
    None
}

/// Up to the next `"` that isn't escaped.
fn plain_text_len(after: &str) -> Option<usize> {
    let mut chars = after.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some(i + 1),
            '\\' if chars.next().is_none_or(|(_, c)| c == '\n') => return None,
            _ => {}
        }
    }
    None
}
