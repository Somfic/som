//! The file with the lines it has: indented by the brackets open at each line's start, and
//! spaced within each line. What's laid out when the whole layout can't be.

use som_lexer::TokenKind;

use crate::tokens::{Tok, space};

pub(crate) fn lines(toks: &[Tok], indent: usize) -> String {
    let mut out = String::new();
    // The line each bracket still open was opened on.
    let mut open: Vec<usize> = Vec::new();
    for (k, tok) in toks.iter().enumerate() {
        if k > 0 && tok.newlines > 0 {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push_str(if tok.newlines > 1 { "\n\n" } else { "\n" });
            let closes = matches!(
                tok.kind,
                TokenKind::CloseParen | TokenKind::CloseBracket | TokenKind::CloseBrace
            );
            // A line starting with a `}` is as far in as the line its `{` is on.
            let skip = match (closes, open.last()) {
                (true, Some(&line)) => Some(line),
                _ => None,
            };
            let mut lines: Vec<usize> = open.iter().copied().filter(|&l| Some(l) != skip).collect();
            lines.dedup();
            // A line going on with the one before is indented further; an `else` lines up with
            // its `if`.
            let goes_on = tok.continues_line() && tok.kind != TokenKind::Else;
            let depth = lines.len() + usize::from(goes_on);
            out.extend(std::iter::repeat_n(' ', depth * indent));
        } else if k > 0 && space(&toks[k - 1], tok) {
            out.push(' ');
        }
        out.push_str(&tok.text);
        match tok.kind {
            TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace => {
                open.push(tok.line);
            }
            TokenKind::CloseParen | TokenKind::CloseBracket | TokenKind::CloseBrace => {
                open.pop();
            }
            _ => {}
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
    out
}
