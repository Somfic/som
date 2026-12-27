//! The tokens a file is laid out from: as written, but for the `;`s that do nothing, each
//! knowing the whitespace it had before it and what it does there, which decides the space
//! around it: an operator between two values, a prefix one, or a generic's `<` and `>`.

use std::collections::HashSet;

use som_lexer::{Token, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    Plain,
    /// Between two values, binding as tightly as this: `+` is 11, `||` 2. An `else` taking
    /// what's left of `x.get(i) else 0` is 1; `=`, `+=`, `->` and `=>` are 0, and are never
    /// where a line is broken.
    Binary(u8),
    /// Before a value: `-x`, `*p`, `&v`, `!done`.
    Prefix,
    /// `-1` in `if negative -1 else 1`: set apart before it and not after, which in a
    /// condition makes it the branch, so it's kept as written.
    PrefixAfterSpace,
    /// The `<` and `>` around a type's arguments, `List<i32>`.
    GenericOpen,
    GenericClose,
}

#[derive(Clone, Debug)]
pub(crate) struct Tok {
    pub kind: TokenKind,
    pub text: String,
    /// Where it starts in the file, and on which line, from 0.
    pub start: usize,
    pub line: usize,
    /// How many new lines there were before it, after the token before.
    pub newlines: usize,
    /// Whether there was whitespace before it, and after it.
    pub spaced: bool,
    pub spaced_after: bool,
    /// Whether it is a `.name` on a line of its own that goes on a chain of calls.
    pub chain: bool,
    /// Whether it's the `where` after an impl's target or a function's signature, or in what that says.
    pub starts_where: bool,
    pub in_where: bool,
    /// Where it starts on its line, from 0.
    pub col: usize,
    pub role: Role,
}

impl Tok {
    pub fn is_comment(&self) -> bool {
        self.kind == TokenKind::Comment
    }

    /// Whether a line starting with it goes on with the line before: `+ 1`, `else 0`, `= x`.
    /// `-x` and `(a, b)` start lines of their own; so does `.len`, short for `self.len`.
    pub fn continues_line(&self) -> bool {
        match self.kind {
            TokenKind::Else | TokenKind::As => true,
            _ if self.in_where => true,
            _ => self.chain || matches!(self.role, Role::Binary(_)) && self.spaced_after,
        }
    }
}

/// The tokens of `source`, with the `;`s starting at `dropped` left out.
pub(crate) fn tokens(source: &str, lexed: &[Token], dropped: &HashSet<usize>) -> Vec<Tok> {
    let mut toks: Vec<Tok> = Vec::new();
    let mut end = 0;
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line_of = |offset: usize| line_starts.partition_point(|&s| s <= offset) - 1;
    for token in lexed {
        if matches!(token.kind, TokenKind::Whitespace | TokenKind::Eof) {
            continue;
        }
        let start = token.span.start_offset;
        if token.kind == TokenKind::Semicolon && dropped.contains(&start) {
            continue;
        }
        let between = &source[end.min(start)..start];
        let spaced = between.chars().any(char::is_whitespace);
        if let Some(last) = toks.last_mut() {
            last.spaced_after = spaced;
        }
        toks.push(Tok {
            kind: token.kind,
            text: token.text.trim_end().to_string(),
            start,
            line: line_of(start),
            newlines: between.matches('\n').count(),
            spaced,
            spaced_after: false,
            chain: false,
            starts_where: false,
            in_where: false,
            col: start - line_starts[line_of(start)],
            role: Role::Plain,
        });
        end = start + token.text.len();
    }
    if let Some(last) = toks.last_mut() {
        last.spaced_after = true;
    }
    generics(&mut toks);
    let mut toks = glued(toks);
    roles(&mut toks);
    chains(&mut toks);
    wheres(&mut toks);
    toks
}

/// Marks each `where T is Hash, N: usize`, up to the `{` or `=` after it: only there is a `where` followed by a
/// name.
fn wheres(toks: &mut [Tok]) {
    for i in 1..toks.len() {
        let starts = toks[i].text == som_lang::WHERE_KEYWORD
            && toks[i - 1].kind != TokenKind::Dot
            && (toks.get(i + 1)).is_some_and(|t| {
                t.kind == TokenKind::Ident && t.newlines == 0 && t.text.starts_with(|c: char| c.is_uppercase())
            });
        if !starts {
            continue;
        }
        toks[i].starts_where = true;
        let mut generic = 0usize;
        for tok in &mut toks[i..] {
            match tok.role {
                Role::GenericOpen => generic += 1,
                Role::GenericClose => generic = generic.saturating_sub(1),
                _ => {}
            }
            if generic == 0 && matches!(tok.kind, TokenKind::OpenBrace | TokenKind::Equals) || tok.is_comment() {
                break;
            }
            tok.in_where = true;
        }
    }
}

/// Marks the `<` and `>` around type arguments: a `<` right after a name, `List<`, `impl<`,
/// with a `>` for it before anything only a value could have, `{` or `&&`.
fn generics(toks: &mut [Tok]) {
    let names = |k: TokenKind| {
        matches!(
            k,
            TokenKind::Ident
                | TokenKind::Primitive(_)
                | TokenKind::SelfType
                | TokenKind::Impl
                | TokenKind::DoubleColon
                | TokenKind::Builtin
        )
    };
    let mut i = 0;
    while i < toks.len() {
        let opens = toks[i].kind == TokenKind::LessThan
            && !toks[i].spaced
            && i > 0
            && names(toks[i - 1].kind)
            && toks[i].role == Role::Plain;
        if opens && let Some(closes) = generic_close(toks, i) {
            let mut depth = 0;
            for j in i..=closes {
                match toks[j].kind {
                    TokenKind::LessThan if j == i || names(toks[j - 1].kind) && !toks[j].spaced => {
                        depth += 1;
                        toks[j].role = Role::GenericOpen;
                    }
                    TokenKind::GreaterThan if depth > 0 => {
                        depth -= 1;
                        toks[j].role = Role::GenericClose;
                    }
                    _ => {}
                }
            }
        }
        i += 1;
    }
}

/// The `>` closing the `<` at `open`, if there's one before what can't be in type arguments.
fn generic_close(toks: &[Tok], open: usize) -> Option<usize> {
    let (mut angles, mut brackets) = (0usize, 0usize);
    for (j, tok) in toks.iter().enumerate().skip(open) {
        match tok.kind {
            TokenKind::LessThan => angles += 1,
            TokenKind::GreaterThan => {
                angles -= 1;
                if angles == 0 {
                    return (brackets == 0).then_some(j);
                }
            }
            TokenKind::OpenParen | TokenKind::OpenBracket => brackets += 1,
            TokenKind::CloseParen | TokenKind::CloseBracket => {
                brackets = brackets.checked_sub(1)?;
            }
            // `From<[T; N]>`: an array's length is after one.
            TokenKind::Semicolon if brackets > 0 => {}
            TokenKind::OpenBrace
            | TokenKind::CloseBrace
            | TokenKind::Semicolon
            | TokenKind::FatArrow
            | TokenKind::AndAnd
            | TokenKind::PipePipe
            | TokenKind::Text
            | TokenKind::Comment => return None,
            _ => {}
        }
    }
    None
}

/// One operator written as two tokens, side by side: `<<`, `>>=`, `|=`. The lexer keeps
/// them apart so that `List<List<i32>>` closes twice.
fn glued(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    for tok in toks {
        if let Some(last) = out.last_mut()
            && !tok.spaced
            && last.role == Role::Plain
            && tok.role == Role::Plain
            && let Some(role) = glue(last.kind, tok.kind)
        {
            last.text.push_str(&tok.text);
            last.role = role;
            last.spaced_after = tok.spaced_after;
            continue;
        }
        out.push(tok);
    }
    out
}

fn glue(first: TokenKind, second: TokenKind) -> Option<Role> {
    use TokenKind::*;
    match (first, second) {
        (LessThan, LessThan) | (GreaterThan, GreaterThan) => Some(Role::Binary(SHIFT)),
        (LessThan, LessThanOrEqual)
        | (GreaterThan, GreaterThanOrEqual)
        | (Pipe, Equals)
        | (Ampersand, Equals)
        | (Caret, Equals) => Some(Role::Binary(0)),
        _ => Option::None,
    }
}

const SHIFT: u8 = 10;

/// How tightly an operator between two values binds, as the parser has it.
fn precedence(kind: TokenKind) -> Option<u8> {
    use TokenKind::*;
    Some(match kind {
        PipePipe => 2,
        AndAnd => 3,
        DoubleEquals | NotEquals => 5,
        LessThan | GreaterThan | LessThanOrEqual | GreaterThanOrEqual => 6,
        Pipe => 7,
        Caret => 8,
        Ampersand => 9,
        Plus | Minus | PlusPercent | MinusPercent | PlusPipe | MinusPipe => 11,
        Star | Slash | Percentage | StarPercent | StarPipe => 12,
        Equals | PlusEquals | MinusEquals | StarEquals | SlashEquals | PercentageEquals
        | PlusPercentEquals | MinusPercentEquals | StarPercentEquals | PlusPipeEquals
        | MinusPipeEquals | StarPipeEquals | Arrow | FatArrow => 0,
        _ => return Option::None,
    })
}

fn roles(toks: &mut [Tok]) {
    let mut before: Option<usize> = None;
    for i in 0..toks.len() {
        if toks[i].is_comment() {
            continue;
        }
        let value_before = before.is_some_and(|b| {
            // `x as f32 - 1`: a type a cast ends with ends the value.
            toks[b].kind.ends_value()
                || toks[b].role == Role::GenericClose
                || matches!(toks[b].kind, TokenKind::Primitive(_))
        });
        let tok = &toks[i];
        // `D { v } * w`: spaced as an operator between two values is, or tight on both sides.
        // `if done { … } *p = 1` isn't.
        let after_brace = before.is_some_and(|b| toks[b].kind == TokenKind::CloseBrace);
        // `-> i32! {`, `-> ! {`: a type's `!`, that it may be a failure, not the one before a value.
        let fails = tok.newlines == 0
            && (value_before || before.is_some_and(|b| toks[b].kind == TokenKind::Arrow));
        let value_before = value_before
            || after_brace && (tok.spaced_after || !tok.spaced && tok.newlines == 0);
        let prefix_too = matches!(
            tok.kind,
            TokenKind::Minus | TokenKind::Star | TokenKind::Ampersand | TokenKind::AndAnd
        );
        let role = match tok.kind {
            _ if tok.role != Role::Plain => tok.role,
            TokenKind::Bang if fails => Role::Plain,
            TokenKind::Bang | TokenKind::Tilde => Role::Prefix,
            // `use extern "c"::* {`: every name there is, not the pointer to what follows.
            TokenKind::Star if before.is_some_and(|b| toks[b].kind == TokenKind::DoubleColon) => {
                Role::Plain
            }
            TokenKind::Else => match before.map(|b| toks[b].kind) {
                Some(TokenKind::CloseBrace) | None => Role::Plain,
                _ => Role::Binary(1),
            },
            kind => match precedence(kind) {
                Some(_) if prefix_too && !value_before => Role::Prefix,
                // A new line's `-x` is the next item; `- x` goes on with the one before.
                Some(_) if prefix_too && tok.newlines > 0 && !tok.spaced_after => Role::Prefix,
                Some(_) if prefix_too && tok.spaced && !tok.spaced_after => Role::PrefixAfterSpace,
                Some(p) => Role::Binary(p),
                None => Role::Plain,
            },
        };
        toks[i].role = role;
        before = Some(i);
    }
}

fn keyword(kind: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        kind,
        Fn | Prop | Extern | Struct | Impl | Pub | Mod | Pkg | Enum | Trait | Type | Match | Let
            | If | Else | Mut | Out | Use | And | As | Or | Loop | While | Break | Continue
            | Return | Fail | Any | Distinct | For | In
    )
}

fn opens(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace
    )
}

/// Whether there's a space between `prev` and `next`, on one line.
pub(crate) fn space(prev: &Tok, next: &Tok) -> bool {
    let spaced = layout_space(prev, next);
    spaced || som_lexer::would_join(&prev.text, &next.text)
}

fn layout_space(prev: &Tok, next: &Tok) -> bool {
    use TokenKind::*;
    let (p, n) = (prev.kind, next.kind);
    if next.is_comment() {
        return true;
    }
    if prev.is_comment() {
        return true;
    }
    if matches!(p, OpenParen | OpenBracket) || matches!(n, CloseParen | CloseBracket) {
        return false;
    }
    if p == OpenBrace {
        return n != CloseBrace;
    }
    if n == CloseBrace {
        return true;
    }
    if matches!(n, Comma | Semicolon) || p == DoubleColon || n == DoubleColon {
        return false;
    }
    if prev.role == Role::GenericOpen || next.role == Role::GenericOpen {
        return false;
    }
    if next.role == Role::GenericClose {
        return false;
    }
    if n == Bang && next.role == Role::Plain {
        return p == Arrow;
    }
    if prev.role == Role::GenericClose {
        return !matches!(n, OpenParen | OpenBracket | GreaterThan | Question | Dot | Colon);
    }
    // `x as * as cstr`: a pointer type of nothing in particular ends there, not `*as`.
    if matches!(prev.role, Role::Prefix | Role::PrefixAfterSpace) {
        return matches!(n, As | And | Or | Else | In);
    }
    if next.role == Role::PrefixAfterSpace {
        return true;
    }
    if matches!(prev.role, Role::Binary(_)) || matches!(next.role, Role::Binary(_)) {
        return true;
    }
    if p == Comma || p == Colon {
        return true;
    }
    // `enum { Over, Add }?`: the field's type, after its `}`.
    if n == Colon || n == Question && (prev.kind.ends_value() || p == CloseBrace) {
        return false;
    }
    // `v.len`, `0..n`: tight after a value; `.len` alone is `self.len`, spaced as a value.
    if matches!(n, Dot | DotDot | DotDotEquals) && (p.ends_value() || p == CloseBrace && !next.spaced) {
        return false;
    }
    if matches!(p, Dot | DotDot | DotDotEquals | SingleQuote) {
        return false;
    }
    // `f(x)` and `xs[0]`; after a value, as written, as `if n < 10 (n as char)` is the branch.
    if matches!(n, OpenParen | OpenBracket) {
        if p.ends_value() || p == Builtin {
            return next.spaced;
        }
        if p == Fn {
            return false;
        }
        return keyword(p) || p == CloseBrace;
    }
    if n == OpenBrace {
        return !opens(p);
    }
    if keyword(p) || keyword(n) || p == CloseBrace {
        return true;
    }
    if (p.ends_value() || p == Builtin) && (n.ends_value() || n == Builtin) {
        return true;
    }
    next.spaced
}

/// Marks the `.name` that start a line and go on the chain of calls above them, as the parser
/// reads them: the line before ends a value and is indented less, or is a line of the chain too,
/// as far in.
fn chains(toks: &mut [Tok]) {
    for i in 0..toks.len() {
        toks[i].chain = chain_at(toks, i);
    }
}

fn chain_at(toks: &[Tok], dot: usize) -> bool {
    let tok = &toks[dot];
    if tok.kind != TokenKind::Dot
        || tok.newlines == 0
        || tok.spaced_after
        || !toks.get(dot + 1).is_some_and(|t| t.kind == TokenKind::Ident)
    {
        return false;
    }
    let Some(last) = (0..dot).rev().find(|&i| !toks[i].is_comment()) else {
        return false;
    };
    if !toks[last].kind.ends_value() && toks[last].kind != TokenKind::CloseBrace {
        return false;
    }
    let first = (0..=last)
        .rev()
        .take_while(|&i| toks[i].line == toks[last].line || toks[i].is_comment())
        .last()
        .unwrap_or(last);
    let above = (first..=last).find(|&i| !toks[i].is_comment()).unwrap_or(last);
    match toks[above].kind == TokenKind::Dot {
        true => tok.col >= toks[above].col && chain_at(toks, above),
        false => tok.col > toks[above].col,
    }
}
