//! `@for` over items: `@for T in [u8, u16] { impl Hash for T { … } }`. Each copy of the body
//! is the items with `T` written as that element, before anything else sees them.
//!
//! It's done on tokens, before parsing them: the tokens of a copy of the body are put where
//! the `@for` was, then parsed like anything else. Each copy's tokens keep where they're
//! written, so what's wrong in one is said where the body is.
//!
//! What it goes through can be worked out while compiling, `@for c in @columns("a.csv")`: the
//! program is then loaded without its copies, to work that out, and again with them
//! (`som_ast::Ast::elements`).

use som_ast::{
    Arm, Ast, Const, Element, Expr, Id, Ident, Path, PerType, Reflected, ReflectedInto, Stmt, Struct, TypeExpr,
    Item, Loop, LoopAt, Variant, Visibility, VariantKind, Walk, Attribute,
};
use som_base::message::code;
use som_base::{Source, Span, UnitId, advice, msg};
use som_lang::Builtin;
use som_lexer::{Token, TokenKind, WrittenAt, lex};
use std::sync::Arc;

use crate::report::RecoveryLevel;
use crate::{ParseError, Parser, StmtOrExpr};

/// What can start an item: an `@for` whose body starts with one is over items.
pub(crate) const ITEM_START: &[TokenKind] = &[
    TokenKind::Fn,
    TokenKind::Impl,
    TokenKind::Struct,
    TokenKind::Enum,
    TokenKind::Trait,
    TokenKind::Type,
    TokenKind::Pub,
    TokenKind::Mod,
    TokenKind::Pkg,
    TokenKind::Extern,
    TokenKind::Use,
    TokenKind::Builtin,
    TokenKind::Prop,
];

impl Parser<'_> {
    /// At an `@for` whose body is items, not statements: `@for T in [u8, u16] { impl … }`.
    /// In an impl block, `members`, it's methods, or anything else a block has.
    pub(crate) fn at_item_for(&self, members: bool) -> bool {
        if !self.at_builtin(Builtin::For) {
            return false;
        }
        if members {
            return true;
        }
        // Past `name in` or `(i, name) in`, then what it loops over, to the body's `{`.
        let mut n = 1;
        let mut depth = 0;
        loop {
            match self.peek_nth(n) {
                TokenKind::OpenBracket | TokenKind::OpenParen => depth += 1,
                TokenKind::CloseBracket | TokenKind::CloseParen => depth -= 1,
                TokenKind::OpenBrace if depth == 0 => break,
                TokenKind::Eof | TokenKind::Semicolon => return false,
                _ => {}
            }
            n += 1;
        }
        ITEM_START.contains(&self.peek_nth(n + 1))
    }

    /// Writes the `@for` here out: a copy of its body's tokens for each element, in its place.
    /// What's after it is then parsed as if they'd been written.
    pub(crate) fn expand_for(&mut self) {
        self.expand_copies(false);
    }

    /// [`Parser::expand_for`] in a list, of fields or variants: each copy ends with a `,`,
    /// whether the body does or not, since the next is on the same line.
    pub(crate) fn expand_for_in_list(&mut self) {
        self.expand_copies(true);
    }

    fn expand_copies(&mut self, in_list: bool) {
        let start = self.pos;
        self.advance();
        let Some((index, name, elements)) = self.parse_for_header() else {
            self.skip_for(start);
            return;
        };
        if self
            .expect(TokenKind::OpenBrace, "`{` and the items")
            .is_none()
        {
            self.skip_for(start);
            return;
        }
        // The body's tokens, trivia and all, up to its `}`.
        let body_start = self.pos;
        let end = self.closing_brace(body_start);
        let body = self.tokens[body_start..end].to_vec();
        let past = (end + 1).min(self.tokens.len() - 1);
        let mut written = Vec::new();
        for (i, element) in elements.iter().enumerate() {
            let mut at = 0;
            while at < body.len() {
                let token = &body[at];
                at += 1;
                let is = |n: &Ident| token.kind == TokenKind::Ident && *token.text == *n.name;
                if is(&name) {
                    match element {
                        // Laid out at the name it stands for, so the body's lines are where it's written.
                        Copied::Tokens(tokens) => written.extend(tokens.iter().map(|t| Token {
                            layout: Some(token.laid_out().clone()),
                            ..t.clone()
                        })),
                        Copied::Value(value) => match value_at(value, &body, at) {
                            Ok((text, past)) => {
                                written.extend(retokened(&text, &token.span));
                                at = past;
                            }
                            Err((message, hint)) => {
                                self.error_at(token.span.clone(), message, hint);
                                self.tokens.drain(start..past);
                                self.pos = start;
                                self.skip_trivia();
                                return;
                            }
                        },
                    }
                } else if index.as_ref().is_some_and(is) {
                    // `(i, v)`: the element's place in the list.
                    written.push(Token {
                        kind: TokenKind::Int,
                        text: i.to_string().into(),
                        span: token.span.clone(),
                        layout: token.layout.clone(),
                        written: None,
                    });
                } else if token.kind == TokenKind::Text {
                    match text_with(token, &name, element, index.as_ref(), i) {
                        Ok(text) => written.push(text.unwrap_or_else(|| token.clone())),
                        Err((message, hint)) => {
                            self.error_at(token.span.clone(), message, hint);
                            self.tokens.drain(start..past);
                            self.pos = start;
                            self.skip_trivia();
                            return;
                        }
                    }
                } else {
                    written.push(token.clone());
                }
            }
            let last = body.iter().rev().find(|t| !t.kind.is_trivia());
            if in_list
                && let Some(last) = last.filter(|t| t.kind != TokenKind::Comma)
            {
                written.push(Token {
                    kind: TokenKind::Comma,
                    text: ",".into(),
                    span: last.span.clone(),
                    layout: last.layout.clone(),
                    written: None,
                });
            }
        }
        let (written, not_names) = fold_idents(written);
        for (name, span) in not_names {
            self.error_at(
                span,
                msg![code(format!("{name:?}")), " can't be a name"],
                msg!["a name is letters, digits and ", code("_"), ", and doesn't start with a digit"],
            );
        }
        self.tokens.splice(start..past, written);
        self.pos = start;
        self.skip_trivia();
    }

    /// Writes out the `@for`s right among what's in the `{ … }` that was just opened: an
    /// enum's variants.
    pub(crate) fn expand_fors_within(&mut self) {
        let start = self.pos;
        let mut depth = 0usize;
        while !self.at_eof() {
            match self.peek() {
                TokenKind::OpenBrace | TokenKind::OpenParen | TokenKind::OpenBracket => depth += 1,
                TokenKind::CloseBrace if depth == 0 => break,
                TokenKind::CloseBrace | TokenKind::CloseParen | TokenKind::CloseBracket => {
                    depth = depth.saturating_sub(1)
                }
                _ if depth == 0 && self.at_builtin(Builtin::For) => {
                    self.expand_for_in_list();
                    continue;
                }
                _ => {}
            }
            self.advance();
        }
        self.pos = start;
    }

    /// `name in [a, b]`, `(i, name) in [a, b]`, `name in 0..4` or `name in @columns("a.csv")`,
    /// after `@for`: the index's name, if there is one, the element's, and each element.
    fn parse_for_header(&mut self) -> Option<(Option<Ident>, Ident, Vec<Copied>)> {
        let (index, name) = match self.eat(TokenKind::OpenParen) {
            true => {
                let index = self.parse_ident("a name for each element's index")?;
                self.expect(TokenKind::Comma, "`,` and a name for each element")?;
                let name = self.parse_ident("a name for each element")?;
                self.expect(TokenKind::CloseParen, "`)` after the names")?;
                (Some(index), name)
            }
            false => (None, self.parse_ident("a name for each element")?),
        };
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        let tokens = match self.at(TokenKind::OpenBracket) {
            true => Some(self.parse_for_elements()),
            false => self.int_range(),
        };
        let elements = match tokens {
            Some(tokens) => tokens.into_iter().map(Copied::Tokens).collect(),
            None => self.parse_for_worked_out()?,
        };
        Some((index, name, elements))
    }

    /// `@columns("a.csv")` or `COLUMNS`, worked out while compiling: its elements, or none
    /// before they're known. It's a constant of the module's, checked and run as one.
    fn parse_for_worked_out(&mut self) -> Option<Vec<Copied>> {
        let start = self.current_span();
        let value = self.parse_condition()?;
        let span = self.span_from(&start);
        let list = match self.ast.exprs[value] {
            Expr::InPlace(c) => {
                self.ast.consts.get_mut(c).in_place = false;
                c
            }
            _ => {
                let c = Const {
                    doc: None,
                    visibility: Visibility::Private,
                    name: Ident {
                        name: Const::UNNAMED.into(),
                        span: start.clone(),
                    },
                    ty: None,
                    value,
                    in_place: false,
                };
                self.ast.consts.alloc(c, span)
            }
        };
        self.add_item(Item::Const(list));
        let file = start.source.identifier().to_string();
        let offset = start.start_offset;
        let copy = (self.ast.loops.iter())
            .filter(|l| l.at.file == file && l.at.offset == offset)
            .count();
        let at = LoopAt { file, offset, copy };
        let elements = self.ast.elements.get(&at).cloned();
        self.ast.loops.push(Loop {
            at,
            list,
            written: elements.is_some(),
        });
        Some(elements.unwrap_or_default().into_iter().map(Copied::Value).collect())
    }

    /// `[a, b]`, at the `[`: each element's tokens. Elements on lines of their own need no comma.
    fn parse_for_elements(&mut self) -> Vec<Vec<Token>> {
        self.advance();
        let mut elements = vec![Vec::new()];
        let mut depth = 0;
        while !self.at_eof() {
            let token = self.peek_token().clone();
            let ended = (elements.last().and_then(|e| e.last())).is_some_and(|t: &Token| {
                t.kind.ends_value()
                    || matches!(
                        t.kind,
                        TokenKind::CloseBrace | TokenKind::GreaterThan | TokenKind::Primitive(_)
                    )
            });
            if depth == 0 && ended && self.on_new_line() && !self.line_continues() {
                elements.push(Vec::new());
            }
            match token.kind {
                TokenKind::CloseBracket if depth == 0 => break,
                TokenKind::Comma if depth == 0 => {
                    elements.push(Vec::new());
                    self.eat_comma(TokenKind::CloseBracket);
                    continue;
                }
                TokenKind::OpenBracket
                | TokenKind::OpenParen
                | TokenKind::OpenBrace
                | TokenKind::LessThan => depth += 1,
                TokenKind::CloseBracket
                | TokenKind::CloseParen
                | TokenKind::CloseBrace
                | TokenKind::GreaterThan => depth -= 1,
                _ => {}
            }
            elements.last_mut().expect("one at least").push(token);
            self.advance();
        }
        self.expect(TokenKind::CloseBracket, "`]` after the elements");
        // `[a, b,]`: a comma after the last.
        elements.into_iter().filter(|e| !e.is_empty()).collect()
    }

    /// The index of the `}` closing a body that starts at `start`, inside its `{`; or of the
    /// `Eof`, if none does.
    pub(crate) fn closing_brace(&self, start: usize) -> usize {
        let mut depth = 1;
        let mut end = start;
        while end < self.tokens.len() && self.tokens[end].kind != TokenKind::Eof {
            match self.tokens[end].kind {
                TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseBrace => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            end += 1;
        }
        end
    }

    /// At `@for v in Kind` or `@for (i, v) in Kind`: over a type, its variants, written out
    /// once every module is loaded. A list `[…]` or a range of numbers is written out at once.
    pub(crate) fn at_reflected_for(&self) -> bool {
        if !self.at_builtin(Builtin::For) {
            return false;
        }
        let mut n = 1;
        while !matches!(
            self.peek_nth(n),
            TokenKind::In | TokenKind::Eof | TokenKind::OpenBrace
        ) {
            n += 1;
        }
        // A built-in there, `@variants(Kind)`, is read here too, to be said to be unknown.
        self.peek_nth(n) == TokenKind::In
            && (self.peek_nth(n + 1) == TokenKind::Builtin
                || self.peek_nth(n + 1) == TokenKind::Ident
                    && self.peek_nth(n + 2) != TokenKind::DotDot)
    }

    /// `@for (i, v) in Kind { … }`: what each copy calls the element, the type, and the
    /// body, kept to be written out once `Kind` is known.
    pub(crate) fn parse_reflected_for(&mut self) -> Option<(Vec<Ident>, Path, Walk, Span)> {
        self.advance();
        let mut names = Vec::new();
        if self.eat(TokenKind::OpenParen) {
            loop {
                names.push(self.parse_ident("a name")?);
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::CloseParen, "`)` after the names")?;
        } else {
            names.push(self.parse_ident("a name for each element")?);
        }
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        // `@leaves(T)`: its fields, and those of its fields that are the program's structs.
        // `@itself(T)`: the type alone, one copy.
        let walk = match (self.at_builtin(Builtin::Leaves), self.at_builtin(Builtin::Itself)) {
            (true, _) => Walk::Leaves,
            (_, true) => Walk::Itself,
            _ => Walk::Fields,
        };
        let wrapped = walk != Walk::Fields;
        if wrapped {
            self.advance();
            self.expect(TokenKind::OpenParen, "`(` and a type")?;
        }
        // `@variants(Kind)`: there's no such built-in. The rest of the `@for` is skipped.
        if self.at(TokenKind::Builtin) {
            let name = self.peek_token().text.to_string();
            self.error_unknown_builtin(self.current_span(), &name);
            self.skip_to_braces();
            return None;
        }
        let of = self.parse_path("a type")?;
        if wrapped {
            self.expect(TokenKind::CloseParen, "`)` after the type")?;
        }
        let open = self.current_span();
        self.expect(TokenKind::OpenBrace, "`{` and what to write for each")?;
        // To the matching `}`: the body is what's between.
        let body_start = open.start_offset + 1;
        let mut depth = 1;
        let mut body_end = body_start;
        while !self.at_eof() {
            match self.peek() {
                TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseBrace => {
                    depth -= 1;
                    if depth == 0 {
                        body_end = self.current_span().start_offset;
                        self.advance();
                        break;
                    }
                }
                _ => {}
            }
            self.advance();
        }
        let body = Span::from_range(body_start..body_end, open.source.clone());
        Some((names, of, walk, body))
    }

    /// `0..4`, of literals: each number, as a token.
    fn int_range(&mut self) -> Option<Vec<Vec<Token>>> {
        if self.peek_nth(0) != TokenKind::Int
            || self.peek_nth(1) != TokenKind::DotDot
            || self.peek_nth(2) != TokenKind::Int
        {
            return None;
        }
        let first = self.peek_token().clone();
        self.advance_by(2);
        let last = self.peek_token().clone();
        self.advance();
        let number = |t: &Token| t.text.replace('_', "").parse::<i64>().ok();
        let (from, to) = (number(&first)?, number(&last)?);
        let token = |n: i64| Token {
            kind: TokenKind::Int,
            text: n.to_string().into(),
            span: first.span.clone(),
            layout: first.layout.clone(),
            written: None,
        };
        Some((from..to).map(|n| vec![token(n)]).collect())
    }

    /// Past an `@for` that couldn't be read, from `start`: to the end of its body.
    fn skip_for(&mut self, start: usize) {
        if self.pos == start {
            self.advance();
        }
        self.skip_to_braces();
    }
}

/// What an `@for` around items writes for its element's name.
enum Copied {
    /// An element as it's written: `u8` of `[u8, u16]`.
    Tokens(Vec<Token>),
    /// One worked out while compiling.
    Value(Element),
}

/// Element `value`, whose name is right before `body[at]`, as it's written in a copy, and
/// where what's after it starts: `c` as text or a number, `c.name` as that field.
fn value_at(
    value: &Element,
    body: &[Token],
    mut at: usize,
) -> Result<(String, usize), (som_base::Message, som_base::Message)> {
    let mut value = value;
    loop {
        let fields = match value {
            Element::Text(text) => return Ok((text_literal(text), at)),
            Element::Literal(text) => return Ok((text.clone(), at)),
            Element::Fields(fields) => fields,
        };
        let named = significant(body, at)
            .filter(|&dot| body[dot].kind == TokenKind::Dot)
            .and_then(|dot| significant(body, dot + 1));
        let has = || {
            let mut has = msg!["it has "];
            for (i, (name, _)) in fields.iter().enumerate() {
                has.push(if i == 0 { "" } else { ", " });
                has.push(code(name));
            }
            has
        };
        let Some(named) = named else {
            return Err((
                msg!["an element with fields is written out one field at a time"],
                has(),
            ));
        };
        let name = &*body[named].text;
        match fields.iter().find(|(field, _)| field == name) {
            Some((_, field)) => value = field,
            None => return Err((msg!["the element has no field ", code(name)], has())),
        }
        at = named + 1;
    }
}

/// Text token `token` as it is in the copy for the `i`th element: `{c.name}` in it is what that
/// is, and so are `c` and the index in its other `{…}` values. `None` if that changes nothing.
fn text_with(
    token: &Token,
    name: &Ident,
    element: &Copied,
    index: Option<&Ident>,
    i: usize,
) -> Result<Option<Token>, (som_base::Message, som_base::Message)> {
    let raw = crate::cursor::unquoted(&token.text);
    if !raw.contains('{') {
        return Ok(None);
    }
    let mut out = String::new();
    let mut changed = false;
    for part in som_lexer::text_parts(raw) {
        let range = match part {
            som_lexer::TextPart::Value(range) => range,
            som_lexer::TextPart::Literal(range) | som_lexer::TextPart::Brace(range) => {
                out.push_str(&raw[range]);
                continue;
            }
            // Said where the text is first read.
            _ => return Ok(None),
        };
        let tokens: Vec<Token> = (lex(Arc::new(Source::from_raw(&raw[range]))).into_iter())
            .filter(|t| t.kind != TokenKind::Eof)
            .collect();
        let mut value = String::new();
        let mut at = 0;
        // Text that's all of the value is part of the text around it.
        let mut whole = None;
        while at < tokens.len() {
            let t = &tokens[at];
            let first = significant(&tokens, 0) == Some(at);
            at += 1;
            let is = |n: &Ident| t.kind == TokenKind::Ident && *t.text == *n.name;
            if is(name) {
                changed = true;
                match element {
                    Copied::Tokens(tokens) => value.extend(tokens.iter().map(|t| &*t.text)),
                    Copied::Value(element) => {
                        let (text, past) = value_at(element, &tokens, at)?;
                        at = past;
                        if first && text.starts_with('"') && significant(&tokens, at).is_none() {
                            whole = Some(crate::cursor::unquoted(&text).to_string());
                        }
                        value.push_str(&text);
                    }
                }
            } else if index.is_some_and(is) {
                changed = true;
                value.push_str(&i.to_string());
            } else if t.kind == TokenKind::Text
                && let Some(inner) = text_with(t, name, element, index, i)?
            {
                changed = true;
                value.push_str(&inner.text);
            } else {
                value.push_str(&t.text);
            }
        }
        match whole {
            Some(text) => out.push_str(&text),
            None => {
                out.push('{');
                out.push_str(&value);
                out.push('}');
            }
        }
    }
    Ok(changed.then(|| text_token(&out, token)))
}

/// `text`, written in place of text token `token`. It has a source of its own, since a value in
/// text is read from where the text is.
fn text_token(text: &str, token: &Token) -> Token {
    let text = format!("\"{text}\"");
    // In the same file, which what's private to it can be used from.
    let file = token.span.source.identifier().to_string();
    let source = Arc::new(Source::from_raw_at(text.as_str(), file));
    Token {
        kind: TokenKind::Text,
        span: Span::from_range(0..text.len(), source),
        layout: None,
        text: text.into(),
        written: None,
    }
}

/// `text` as it's written in som.
fn text_literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '{' => out.push_str("{{"),
            '}' => out.push_str("}}"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `@ident(x, y)` in `tokens`, written out by an `@for` around items, as the one name `xy`:
/// each one not inside an `@for` still to be written out, whose names aren't there yet. It's
/// read as if it had been written, so `@ident("u32")` is the type. Also those that can't be a
/// name, and where.
fn fold_idents(tokens: Vec<Token>) -> (Vec<Token>, Vec<(String, Span)>) {
    let mut not_names = Vec::new();
    let mut out = Vec::with_capacity(tokens.len());
    // How deep in the bodies of `@for`s still to come, and the brace depth each began at.
    let mut braces = 0usize;
    let mut pending: Vec<usize> = Vec::new();
    let mut header = false;
    let mut k = 0;
    while k < tokens.len() {
        let t = &tokens[k];
        match t.kind {
            TokenKind::Builtin if *t.text == *Builtin::For.name() => header = true,
            TokenKind::OpenBrace => {
                if header {
                    pending.push(braces);
                    header = false;
                }
                braces += 1;
            }
            TokenKind::CloseBrace => {
                braces = braces.saturating_sub(1);
                if pending.last() == Some(&braces) {
                    pending.pop();
                }
            }
            TokenKind::Builtin if *t.text == *Builtin::Ident.name() && pending.is_empty() => {
                if let Some((name, close)) = joined_ident(&tokens, k) {
                    let word = name.starts_with(|c: char| c.is_alphabetic() || c == '_');
                    let read = retokened(&name, &t.span);
                    let kind = match &read[..] {
                        [one] if word => one.kind,
                        _ => {
                            not_names.push((name.clone(), t.span.clone()));
                            TokenKind::Ident
                        }
                    };
                    out.push(Token {
                        kind,
                        text: name.into(),
                        span: t.span.clone(),
                        layout: t.layout.clone(),
                        written: None,
                    });
                    k = close + 1;
                    continue;
                }
            }
            _ => {}
        }
        out.push(t.clone());
        k += 1;
    }
    (out, not_names)
}

/// `@ident(a, b, …)` at `tokens[at]`: its parts joined, and where its `)` is.
fn joined_ident(tokens: &[Token], at: usize) -> Option<(String, usize)> {
    let mut k = significant(tokens, at + 1).filter(|&o| tokens[o].kind == TokenKind::OpenParen)?;
    let mut name = String::new();
    loop {
        let part = significant(tokens, k + 1)?;
        match tokens[part].kind {
            TokenKind::Ident | TokenKind::Int => name.push_str(&tokens[part].text),
            TokenKind::Text => name.push_str(crate::cursor::unquoted(&tokens[part].text)),
            _ => return None,
        }
        let next = significant(tokens, part + 1)?;
        match tokens[next].kind {
            TokenKind::Comma => k = next,
            TokenKind::CloseParen => return Some((name, next)),
            _ => return None,
        }
    }
}

/// Writes out each `@for` over a type, once every module is loaded: `@for (i, v) in Kind
/// { v => i, }` is an arm for each of `Kind`'s variants, `v` matching it and `i` its index.
pub fn expand_reflected(ast: &mut Ast) -> Vec<ParseError> {
    let mut errors = Vec::new();
    let mut reflected = std::mem::take(&mut ast.reflected);
    // Later positions first, so earlier ones stay where they are.
    reflected.sort_by_key(|r| match r.into {
        ReflectedInto::Arms { expr, at } | ReflectedInto::Fields { expr, at } => {
            std::cmp::Reverse((0, expr.unit(), expr.index(), at))
        }
        ReflectedInto::Stmts { stmt } => std::cmp::Reverse((1, stmt.unit(), stmt.index(), 0)),
    });
    for r in reflected {
        ast.reflected_bodies.push((r.module, r.body.clone()));
        let found = reflected_type(ast, &r);
        let generic = found.is_none() && r.of.segments.len() == 1;
        if generic {
            expand_per_type(ast, &r, None, &mut errors);
            ast.generic_reflected.push(r);
            continue;
        }
        match (found, &r.into) {
            (None, _) => errors.push(ParseError::new(
                r.of.span(),
                msg![
                    "there's no enum or struct ",
                    code(r.of.name().name.to_string()),
                    " to go through"
                ],
                msg![
                    code("@for v in Kind"),
                    " goes through an enum's variants, ",
                    code("@for f in Point"),
                    " a struct's fields; not yet a generic type's"
                ],
            )),
            (Some(s), into) => {
                let written = match write_copies(ast, &r, &body_tokens(&r), s) {
                    Ok(written) => written,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                match *into {
                    ReflectedInto::Arms { expr, at } => {
                        let (arms, arm_errors) = parse_arms(ast, r.module, written);
                        errors.extend(arm_errors);
                        if let Expr::Match { arms: existing, .. } = ast.exprs.get_mut(expr) {
                            existing.splice(at..at, arms);
                        }
                    }
                    ReflectedInto::Stmts { stmt } => {
                        let (block, block_errors) =
                            parse_block(ast, r.module, written, r.body.clone());
                        *ast.stmts.get_mut(stmt) = Stmt::Expr(block);
                        errors.extend(block_errors);
                    }
                    ReflectedInto::Fields { expr, at } => {
                        let (fields, field_errors) = parse_fields(ast, r.module, written);
                        errors.extend(field_errors);
                        if let Expr::Construct {
                            fields: existing, ..
                        } = ast.exprs.get_mut(expr)
                        {
                            let fields = not_given(existing, fields);
                            existing.splice(at.min(existing.len())..at.min(existing.len()), fields);
                        }
                    }
                }
            }
        }
    }
    errors
}

/// A `@for` over a generic `T`, written out for every struct, or `only` unit `only`.s.
fn expand_per_type(ast: &mut Ast, r: &Reflected, only: Option<UnitId>, errors: &mut Vec<ParseError>) {
    match r.into {
        ReflectedInto::Arms { expr, at } => expand_per_type_match(ast, r, expr, at, only, errors),
        ReflectedInto::Stmts { stmt } => expand_per_type_stmts(ast, r, stmt, only, errors),
        ReflectedInto::Fields { expr, at } => {
            expand_per_type_construct(ast, r, expr, at, only, errors)
        }
    }
}

/// The earlier units. `@for`s over a generic `T`, written out for the structs of the unit being
/// compiled too.
pub fn expand_for_new_structs(ast: &mut Ast) -> Vec<ParseError> {
    let mut errors = Vec::new();
    let unit = ast.unit;
    for r in ast.generic_reflected.clone() {
        expand_per_type(ast, &r, Some(unit), &mut errors);
    }
    errors
}

/// The enum or struct `r` goes through: in the module it's written in, or else the only one
/// by that name.
fn reflected_type(ast: &Ast, r: &Reflected) -> Option<Id<Struct>> {
    // `Url::Scheme`, the enum written as a field's type in `Url`, or else a type `Scheme`.
    (r.of.nested()).and_then(|nested| type_named(ast, r.module, &nested)).or_else(|| type_named(ast, r.module, &r.of.name().name))
}

/// The enum or struct called `name`: `module`'s, or else the only one there is.
fn type_named(ast: &Ast, module: som_ast::ModuleId, name: &str) -> Option<Id<Struct>> {
    let found: Vec<(som_ast::ModuleId, Id<Struct>)> = ast.modules.iter_with_ids()
        .flat_map(|(m, module)| module.items.iter().map(move |item| (m, item)))
        .filter_map(|(m, item)| match item {
            som_ast::Item::Struct(s) if *ast.structs[*s].name.name == *name => Some((m, *s)),
            _ => None,
        })
        .collect();
    (found.iter().find(|(m, _)| *m == module))
        .or_else(|| (found.len() == 1).then(|| &found[0]))
        .map(|&(_, s)| s)
}

/// Among a `match`'s arms, over a generic `T`: the `match` written out for every enum, with
/// that enum's arms, each instance picking its copy.
fn expand_per_type_match(
    ast: &mut Ast,
    r: &Reflected,
    expr: Id<Expr>,
    at: usize,
    only: Option<UnitId>,
    errors: &mut Vec<ParseError>,
) {
    if only.is_none() && ast.per_type_matches.contains_key(&expr) {
        errors.push(ParseError::new(
            r.of.span(),
            msg![
                "a ",
                code("match"),
                " has one ",
                code("@for"),
                " over a generic type among its arms, for now"
            ],
            advice(msg!["write the other arms out, or go through the type once"]),
        ));
        return;
    }
    // A struct too, as an enum of one variant: itself.
    let enums: Vec<Id<Struct>> = (ast.structs.iter())
        .filter(|(id, s)| only.is_none_or(|u| id.unit() == u) && !s.handle)
        .map(|(id, _)| id)
        .collect();
    let body = body_tokens(r);
    let mut copies = Vec::new();
    for (k, e) in enums.into_iter().enumerate() {
        let written = match write_copies(ast, r, &body, e) {
            Ok(written) => written,
            Err(error) => {
                errors.push(error);
                break;
            }
        };
        let (new_arms, arm_errors) = parse_arms(ast, r.module, written);
        // Every copy is the same text: what's wrong is said for the first.
        if k == 0 && only.is_none() {
            errors.extend(arm_errors);
        }
        let Expr::Match { scrutinee, arms } = &ast.exprs[expr] else {
            break;
        };
        let scrutinee = *scrutinee;
        let mut all: Vec<Arm> = (arms.iter())
            .map(|a| Arm {
                pattern: a.pattern,
                body: a.body,
            })
            .collect();
        all.splice(at.min(all.len())..at.min(all.len()), new_arms);
        let span = ast.exprs.span(expr).clone();
        let copy = Expr::Match {
            scrutinee,
            arms: all,
        };
        copies.push((e, ast.exprs.alloc(copy, span)));
    }
    (ast.per_type_matches.entry(expr))
        .or_insert_with(|| PerType {
            of: r.of.clone(),
            arms: Vec::new(),
        })
        .arms
        .extend(copies);
}

/// Not a type there is: in a function, a generic one's, `T`. Written out for every struct,
/// the function's instances each picking theirs (whether `T` is one is the type checker's to
/// say).
fn expand_per_type_stmts(
    ast: &mut Ast,
    r: &Reflected,
    stmt: Id<Stmt>,
    only: Option<UnitId>,
    errors: &mut Vec<ParseError>,
) {
    let structs: Vec<Id<Struct>> = (ast.structs.iter())
        .filter(|(id, s)| only.is_none_or(|u| id.unit() == u) && !s.is_enum())
        .map(|(id, _)| id)
        .collect();
    let body = body_tokens(r);
    let mut arms = Vec::new();
    for (k, s) in structs.into_iter().enumerate() {
        let written = match write_copies(ast, r, &body, s) {
            Ok(written) => written,
            Err(error) => {
                errors.push(error);
                break;
            }
        };
        let (block, copy_errors) = parse_block(ast, r.module, written, r.body.clone());
        // Every copy is the same text: what's wrong is said for the first.
        if k == 0 && only.is_none() {
            errors.extend(copy_errors);
        }
        arms.push((s, block));
    }
    (ast.per_type.entry(stmt))
        .or_insert_with(|| PerType {
            of: r.of.clone(),
            arms: Vec::new(),
        })
        .arms
        .extend(arms);
}

/// `tokens` parsed as a `match`'s arms.
fn parse_arms(ast: &mut Ast, module: som_ast::ModuleId, tokens: Vec<Token>) -> (Vec<Arm>, Vec<ParseError>) {
    let mut parser = Parser::new(tokens, ast, module);
    parser.written_out = true;
    parser.skip_trivia();
    let mut arms = Vec::new();
    while !parser.at_eof() {
        let Some(arm) = parser.parse_arm() else {
            break;
        };
        let more = parser.arm_continues(&arm);
        arms.push(arm);
        if !more {
            break;
        }
    }
    (arms, parser.errors)
}

/// `tokens` parsed as a constructor's fields, `x: 1, y: 2,`.
fn parse_fields(
    ast: &mut Ast,
    module: som_ast::ModuleId,
    tokens: Vec<Token>,
) -> (Vec<(Ident, Id<Expr>)>, Vec<ParseError>) {
    let mut parser = Parser::new(tokens, ast, module);
    parser.written_out = true;
    parser.skip_trivia();
    let mut fields = Vec::new();
    while !parser.at_eof() {
        let Some(name) = parser.parse_ident("a constructor field name") else {
            break;
        };
        if parser
            .expect(TokenKind::Colon, "`:` and the field's value")
            .is_none()
        {
            break;
        }
        let Some(value) = parser.parse_expr() else {
            break;
        };
        fields.push((name, value));
        if !parser.eat(TokenKind::Comma) {
            break;
        }
    }
    (fields, parser.errors)
}

/// Of `written`, the fields `given` doesn't have: one given by name comes before the
/// reflection's.
fn not_given(
    given: &[(Ident, Id<Expr>)],
    written: Vec<(Ident, Id<Expr>)>,
) -> Vec<(Ident, Id<Expr>)> {
    (written.into_iter())
        .filter(|(name, _)| !given.iter().any(|(g, _)| g.name == name.name))
        .collect()
}

/// Among a constructor's fields, over a generic `T`: the constructor written out for every
/// struct, with that struct's fields, each instance picking its copy.
fn expand_per_type_construct(
    ast: &mut Ast,
    r: &Reflected,
    expr: Id<Expr>,
    at: usize,
    only: Option<UnitId>,
    errors: &mut Vec<ParseError>,
) {
    let structs: Vec<Id<Struct>> = (ast.structs.iter())
        .filter(|(id, s)| only.is_none_or(|u| id.unit() == u) && !s.is_enum() && !s.handle)
        .map(|(id, _)| id)
        .collect();
    let body = body_tokens(r);
    let mut copies = Vec::new();
    for (k, s) in structs.into_iter().enumerate() {
        let written = match write_copies(ast, r, &body, s) {
            Ok(written) => written,
            Err(error) => {
                errors.push(error);
                break;
            }
        };
        let (new_fields, field_errors) = parse_fields(ast, r.module, written);
        if k == 0 && only.is_none() {
            errors.extend(field_errors);
        }
        let Expr::Construct {
            ty,
            args,
            fields,
            base,
        } = &ast.exprs[expr]
        else {
            break;
        };
        let mut all = fields.clone();
        let new_fields = not_given(&all, new_fields);
        all.splice(at.min(all.len())..at.min(all.len()), new_fields);
        let copy = Expr::Construct {
            ty: ty.clone(),
            args: args.clone(),
            fields: all,
            base: *base,
        };
        let span = ast.exprs.span(expr).clone();
        let copy = ast.exprs.alloc(copy, span);
        ast.constructs_of.insert(copy, s);
        copies.push((s, copy));
    }
    (ast.per_type_constructs.entry(expr))
        .or_insert_with(|| PerType {
            of: r.of.clone(),
            arms: Vec::new(),
        })
        .arms
        .extend(copies);
}

/// `tokens` parsed as statements: a block of them.
fn parse_block(
    ast: &mut Ast,
    module: som_ast::ModuleId,
    tokens: Vec<Token>,
    span: Span,
) -> (Id<Expr>, Vec<ParseError>) {
    let mut parser = Parser::new(tokens, ast, module);
    parser.written_out = true;
    parser.skip_trivia();
    let mut stmts = Vec::new();
    while !parser.at_eof() {
        let before = parser.pos;
        match parser.parse_stmt_or_expr() {
            StmtOrExpr::Stmt(s) => {
                stmts.push(s);
                stmts.append(&mut parser.following);
            }
            StmtOrExpr::Expr(e) => {
                stmts.push(parser.expr_stmt(e));
                parser.eat(TokenKind::Semicolon);
            }
            StmtOrExpr::Error => parser.recover(RecoveryLevel::Statement),
        }
        if parser.pos == before {
            parser.advance();
        }
    }
    let errors = parser.errors;
    let block = ast.exprs.alloc(Expr::Block { stmts, value: None }, span);
    (block, errors)
}

/// What each copy writes for the element: a variant's pattern, `Circle(_)`, or a field's
/// name.
/// Each field's or variant's name: what `@name(f)` is in its copy.
fn element_names(s: &Struct) -> Vec<String> {
    match s.is_enum() {
        true => (s.variants().iter())
            .map(|v| v.name.name.to_string())
            .collect(),
        false => (s.fields.iter()).map(|f| f.name.name.to_string()).collect(),
    }
}

/// Whether `@name(element)` starts at `body[at]`: where its `)` is, if it does.
fn name_of(body: &[Token], at: usize, element: &Ident) -> Option<usize> {
    let builtin = &body[at];
    if builtin.kind != TokenKind::Builtin || *builtin.text != *Builtin::Name.name() {
        return None;
    }
    let mut next = (at + 1..body.len()).filter(|&k| !body[k].kind.is_trivia());
    let open = next.next()?;
    let name = next.next()?;
    let close = next.next()?;
    let fits = body[open].kind == TokenKind::OpenParen
        && body[name].kind == TokenKind::Ident
        && *body[name].text == *element.name
        && body[close].kind == TokenKind::CloseParen;
    fits.then_some(close)
}

/// The attributes of element `name` of struct `s`: the type's own going through `@itself`, a field's otherwise.
fn attributes_of<'a>(ast: &'a Ast, r: &Reflected, s: Id<Struct>, name: &str) -> &'a [Attribute] {
    let st = &ast.structs[s];
    match r.walk {
        Walk::Itself => &st.attributes,
        Walk::Fields => (st.fields.iter().find(|f| *f.name.name == *name)).map_or(&[][..], |f| &f.attributes[..]),
        Walk::Leaves => &[],
    }
}

/// Whether `@attribute(element, Name)` starts at `body[at]`: where its `)` is, and the name, if it does.
fn attribute_read(body: &[Token], at: usize, element: &Ident) -> Option<(usize, String)> {
    let builtin = &body[at];
    if builtin.kind != TokenKind::Builtin || *builtin.text != *Builtin::Attribute.name() {
        return None;
    }
    let mut next = (at + 1..body.len()).filter(|&k| !body[k].kind.is_trivia());
    let open = next.next()?;
    let of = next.next()?;
    let comma = next.next()?;
    let name = next.next()?;
    let close = next.next()?;
    let fits = body[open].kind == TokenKind::OpenParen
        && body[of].kind == TokenKind::Ident
        && *body[of].text == *element.name
        && body[comma].kind == TokenKind::Comma
        && body[name].kind == TokenKind::Ident
        && body[close].kind == TokenKind::CloseParen;
    fits.then(|| (close, body[name].text.to_string()))
}

/// Text token `quoted` as it is in a copy: `{@name(f)}` in it is the element's name, and
/// `f` in its other `{…}` values the element. `None` if that changes nothing.
fn text_copy(
    token: &Token,
    element: &Ident,
    name: &str,
    pattern: &str,
    index: Option<(&Ident, usize)>,
) -> Option<Token> {
    let raw = crate::cursor::unquoted(&token.text);
    if !raw.contains('{') {
        return None;
    }
    let mut out = String::new();
    let mut changed = false;
    for part in som_lexer::text_parts(raw) {
        match part {
            som_lexer::TextPart::Value(range) => {
                let code = &raw[range];
                let tokens: Vec<Token> = (lex(Arc::new(Source::from_raw(code))).into_iter())
                    .filter(|t| t.kind != TokenKind::Eof)
                    .collect();
                let solid: Vec<usize> = (0..tokens.len())
                    .filter(|&k| !tokens[k].kind.is_trivia())
                    .collect();
                if solid
                    .first()
                    .is_some_and(|&k| name_of(&tokens, k, element) == solid.last().copied())
                    && solid.len() == 4
                {
                    out.push_str(name);
                    changed = true;
                    continue;
                }
                out.push('{');
                for token in &tokens {
                    if token.kind == TokenKind::Ident && *token.text == *element.name {
                        out.push_str(pattern);
                        changed = true;
                    } else if let Some((index, i)) = index
                        && token.kind == TokenKind::Ident
                        && *token.text == *index.name
                    {
                        out.push_str(&i.to_string());
                        changed = true;
                    } else {
                        out.push_str(&token.text);
                    }
                }
                out.push('}');
            }
            som_lexer::TextPart::Literal(range) | som_lexer::TextPart::Brace(range) => {
                out.push_str(&raw[range])
            }
            // Said where the text is first read.
            _ => return None,
        }
    }
    if !changed {
        return None;
    }
    Some(text_token(&out, token))
}

/// For `@leaves(T)`: the path to each of struct `s`'s fields, `prefix` first, going into the
/// fields that are [`own_struct`]s: `camera.pos`.
fn leaves(ast: &Ast, s: Id<Struct>, prefix: &str, out: &mut Vec<String>, depth: usize) {
    for f in &ast.structs[s].fields {
        let path = format!("{prefix}{}", f.name.name);
        // A struct that holds itself never ends: as deep as that, it's a leaf.
        match own_struct(ast, s, f.ty).filter(|_| depth < 16) {
            Some(inner) => leaves(ast, inner, &format!("{path}."), out, depth + 1),
            None => out.push(path),
        }
    }
}

/// The struct `ty`, a field's type in struct `within`, names, if it's one of the program's
/// own: not the standard library's, a C library's, an enum or generic. Looked for as `ty`
/// is written, `shader::Texture` in a module ending `gpu`, and a plain name in `within`'s module
/// first, then anywhere it's the only one.
fn own_struct(ast: &Ast, within: Id<Struct>, ty: Id<TypeExpr>) -> Option<Id<Struct>> {
    let TypeExpr::Named { path, args } = &ast.types[ty] else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let name = &path.name().name;
    let qualifier: Vec<&str> = (path.segments.iter().rev().skip(1).rev())
        .map(|seg| &*seg.name)
        .collect();
    let qualifier = qualifier.join("::");
    let module_of = |s: Id<Struct>| {
        ast.modules.iter_with_ids()
            .find(|(_, m)| {
                m.items
                    .iter()
                    .any(|i| matches!(i, som_ast::Item::Struct(x) if *x == s))
            })
            .map(|(k, _)| k)
    };
    let found: Vec<(som_ast::ModuleId, Id<Struct>)> = ast.modules.iter_with_ids()
        .filter(|(_, m)| {
            qualifier.is_empty()
                || *m.name == *qualifier
                || m.name.ends_with(&format!("::{qualifier}"))
        })
        .flat_map(|(k, m)| m.items.iter().map(move |item| (k, item)))
        .filter_map(|(k, item)| match item {
            som_ast::Item::Struct(s) if ast.structs[*s].name.name == *name => Some((k, *s)),
            _ => None,
        })
        .collect();
    let home = module_of(within);
    let (module, found) = match found.iter().find(|(k, _)| Some(*k) == home) {
        Some(&here) => here,
        None if found.len() == 1 => found[0],
        None => return None,
    };
    let m = &ast.modules[module];
    let std = &*m.name == "som" || m.name.starts_with("som::");
    let foreign = m.path.to_string_lossy().starts_with('<');
    let plain = !ast.structs[found].is_enum() && ast.structs[found].generics.is_empty();
    // The standard library's plain data, `shader::Area`, goes in too; not what the language
    // knows itself (`Texture`, `Vector`), nor what keeps its fields to itself.
    let open_std = std
        && som_lang::LangStruct::from_name(name).is_none()
        && (ast.structs[found].fields.iter()).all(|f| f.visibility == som_ast::Visibility::Public);
    ((!std || open_std) && !foreign && plain).then_some(found)
}

/// Whether field `i` of struct `s` is seen from where `r` is written: it's `pub`, `lib` in
/// the same library, `mod` in the same module, or private in the same file.
fn field_seen(ast: &Ast, r: &Reflected, s: Id<Struct>, i: usize) -> bool {
    let field = &ast.structs[s].fields[i];
    match field.visibility {
        som_ast::Visibility::Public => true,
        som_ast::Visibility::Package => {
            let own = (ast.modules.iter()).find(|m| {
                m.items
                    .iter()
                    .any(|item| matches!(item, som_ast::Item::Struct(x) if *x == s))
            });
            let here = ast.modules.get(r.module);
            own.zip(here).is_some_and(|(own, here)| own.unit == here.unit)
        }
        som_ast::Visibility::Module => (ast.modules.get(r.module)).is_some_and(|m| {
            m.items
                .iter()
                .any(|item| matches!(item, som_ast::Item::Struct(x) if *x == s))
        }),
        som_ast::Visibility::Private => {
            field.name.span.source.identifier() == r.body.source.identifier()
        }
    }
}

fn element_texts(s: &Struct) -> Vec<String> {
    match s.is_enum() {
        true => s.variants().iter().map(variant_pattern).collect(),
        false => (s.fields.iter()).map(|f| f.name.name.to_string()).collect(),
    }
}

fn variant_pattern(variant: &Variant) -> String {
    let name = &variant.name.name;
    match variant.kind {
        VariantKind::Unit => name.to_string(),
        VariantKind::Tuple => {
            let blanks = vec!["_"; variant.fields.len()];
            format!("{name}({})", blanks.join(", "))
        }
        VariantKind::Named => format!("{name} {{ .. }}"),
    }
}

/// A variant among a `match`'s arms, as `v(b)` and `@for f in v` see it: an enum's
/// variant, or a struct as the one variant it has.
struct Shape {
    /// The variant's name and how it's written, `None` for a struct.
    variant: Option<(String, VariantKind)>,
    /// Its fields' names: `0`, `1` for a tuple variant's.
    fields: Vec<String>,
}

impl Shape {
    /// The pattern matching it, what it holds bound to `binder__f`, or for a struct, all of it
    /// bound to `binder`.
    fn bound(&self, binder: &str) -> String {
        let bind = |f: &String| format!("{binder}__{f}");
        match &self.variant {
            None => binder.to_string(),
            Some((name, VariantKind::Unit)) => name.clone(),
            Some((name, VariantKind::Tuple)) => {
                format!(
                    "{name}({})",
                    self.fields.iter().map(bind).collect::<Vec<_>>().join(", ")
                )
            }
            Some((name, VariantKind::Named)) => {
                let fields: Vec<String> = self
                    .fields
                    .iter()
                    .map(|f| format!("{f}: {}", bind(f)))
                    .collect();
                format!("{name} {{ {} }}", fields.join(", "))
            }
        }
    }

    /// Field `field` of what `binder` stands for.
    fn field_of(&self, binder: &str, field: &str) -> String {
        match self.variant {
            Some(_) => format!("{binder}__{field}"),
            None => member(binder, field),
        }
    }
}

/// Element `i` of `s` among `r`'s arms.
fn variant_shape(ast: &Ast, r: &Reflected, s: Id<Struct>, i: usize) -> Shape {
    let strukt = &ast.structs[s];
    if !strukt.is_enum() {
        let fields = (strukt.fields.iter().enumerate())
            .filter(|&(k, _)| !r.seen_only || field_seen(ast, r, s, k))
            .map(|(_, f)| f.name.name.to_string())
            .collect();
        return Shape {
            variant: None,
            fields,
        };
    }
    let variant = &strukt.variants()[i];
    let fields = match variant.kind {
        VariantKind::Tuple => (0..variant.fields.len()).map(|k| k.to_string()).collect(),
        _ => variant
            .fields
            .iter()
            .map(|f| f.name.name.to_string())
            .collect(),
    };
    Shape {
        variant: Some((variant.name.name.to_string(), variant.kind)),
        fields,
    }
}

/// The next token from `at` on that isn't whitespace or a comment.
fn significant(body: &[Token], mut at: usize) -> Option<usize> {
    while at < body.len() && body[at].kind.is_trivia() {
        at += 1;
    }
    (at < body.len()).then_some(at)
}

/// `(b)` from `at` on: `b`, and where the `)` is.
fn binder_after(body: &[Token], at: usize) -> Option<(Box<str>, usize)> {
    let open = significant(body, at).filter(|&k| body[k].kind == TokenKind::OpenParen)?;
    let name = significant(body, open + 1).filter(|&k| body[k].kind == TokenKind::Ident)?;
    let close = significant(body, name + 1).filter(|&k| body[k].kind == TokenKind::CloseParen)?;
    Some((body[name].text.clone(), close))
}

/// `@for f in v {` at `body[at]`: `f`, and where its braces are.
fn fields_for(body: &[Token], at: usize, element: &Ident) -> Option<(Box<str>, usize, usize)> {
    let start = &body[at];
    if start.kind != TokenKind::Builtin || *start.text != *Builtin::For.name() {
        return None;
    }
    let field = significant(body, at + 1).filter(|&k| body[k].kind == TokenKind::Ident)?;
    let in_ = significant(body, field + 1).filter(|&k| body[k].kind == TokenKind::In)?;
    let of = significant(body, in_ + 1).filter(|&k| *body[k].text == *element.name)?;
    let open = significant(body, of + 1).filter(|&k| body[k].kind == TokenKind::OpenBrace)?;
    let mut depth = 0;
    for (k, t) in body.iter().enumerate().skip(open) {
        match t.kind {
            TokenKind::OpenBrace => depth += 1,
            TokenKind::CloseBrace => {
                depth -= 1;
                if depth == 0 {
                    return Some((body[field].text.clone(), open, k));
                }
            }
            _ => {}
        }
    }
    None
}

/// `inner`, the body of `@for f in v`, for field `name`: `b.f` written as what `b` holds
/// there (`x.f` of anything else as `x.name`), and `@name(f)` as its name.
fn field_copy(
    inner: &[Token],
    field: &str,
    name: &str,
    shape: &Shape,
    binders: &[Box<str>],
) -> Vec<Token> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < inner.len() {
        let t = &inner[k];
        // `x.f`.
        if t.kind == TokenKind::Ident
            && let Some(dot) =
                significant(inner, k + 1).filter(|&d| inner[d].kind == TokenKind::Dot)
            && let Some(f) = significant(inner, dot + 1)
                .filter(|&f| inner[f].kind == TokenKind::Ident && *inner[f].text == *field)
        {
            let text = match binders.iter().any(|b| **b == *t.text) {
                true => shape.field_of(&t.text, name),
                false => member(&t.text, name),
            };
            out.extend(retokened(&text, &t.span));
            k = f + 1;
            continue;
        }
        // `@name(f)`.
        if t.kind == TokenKind::Builtin
            && *t.text == *Builtin::Name.name()
            && let Some(open) =
                significant(inner, k + 1).filter(|&o| inner[o].kind == TokenKind::OpenParen)
            && let Some(f) = significant(inner, open + 1).filter(|&f| *inner[f].text == *field)
            && let Some(close) =
                significant(inner, f + 1).filter(|&c| inner[c].kind == TokenKind::CloseParen)
        {
            out.push(Token {
                kind: TokenKind::Text,
                text: format!("\"{name}\"").into(),
                span: t.span.clone(),
                layout: t.layout.clone(),
                written: None,
            });
            k = close + 1;
            continue;
        }
        out.push(t.clone());
        k += 1;
    }
    out
}

/// `text` lexed, each token said to be at `span`.
fn retokened(text: &str, span: &som_base::Span) -> Vec<Token> {
    (lex(Arc::new(Source::from_raw(text))).into_iter())
        .filter(|t| t.kind != TokenKind::Eof)
        .map(|t| Token {
            span: span.clone(),
            ..t
        })
        .collect()
}

/// The tokens of `r`'s copies for enum or struct `s`: its body once for each variant or
/// field, the element written as it (and its index, if it's named), then an `Eof`.
/// The tokens of `r`'s body, lexed once for all its copies.
fn body_tokens(r: &Reflected) -> Vec<Token> {
    (lex(r.body.source.clone()).into_iter())
        .filter(|t| {
            t.kind != TokenKind::Eof
                && t.span.start_offset >= r.body.start_offset
                && t.span.start_offset < r.body.start_offset + r.body.length
        })
        .collect()
}

fn write_copies(
    ast: &Ast,
    r: &Reflected,
    body: &[Token],
    s: Id<Struct>,
) -> Result<Vec<Token>, ParseError> {
    let (elements, names) = match r.walk {
        Walk::Leaves if !ast.structs[s].is_enum() => {
            let mut paths = Vec::new();
            leaves(ast, s, "", &mut paths, 0);
            (paths.clone(), paths)
        }
        // The type alone: one copy, called by its name.
        Walk::Itself => {
            let name = ast.structs[s].name.name.to_string();
            (vec![name.clone()], vec![name])
        }
        _ => (
            element_texts(&ast.structs[s]),
            element_names(&ast.structs[s]),
        ),
    };
    // Among a `match`'s arms, a struct is one variant, matching all of it.
    let arms = matches!(r.into, ReflectedInto::Arms { .. });
    let one_shape = arms && !ast.structs[s].is_enum();
    let (elements, names) = match one_shape {
        true => (
            vec!["_".to_string()],
            vec![ast.structs[s].name.name.to_string()],
        ),
        false => (elements, names),
    };
    // In a `@pub_fields` implementation: only the fields seen from it.
    let (elements, names) = match r.seen_only && !ast.structs[s].is_enum() && !one_shape && r.walk != Walk::Itself {
        true => {
            let seen: Vec<bool> = (0..ast.structs[s].fields.len())
                .map(|i| field_seen(ast, r, s, i))
                .collect();
            let keep = |all: Vec<String>| {
                all.into_iter()
                    .zip(&seen)
                    .filter(|(_, s)| **s)
                    .map(|(e, _)| e)
                    .collect()
            };
            (keep(elements), keep(names))
        }
        false => (elements, names),
    };
    let (index, element) = match &r.names[..] {
        [element] => (None, element),
        [index, element] => (Some(index), element),
        _ => {
            return Err(ParseError::new(
                r.names[0].span.clone(),
                msg!["an ", code("@for"), " over a type names one or two things"],
                msg![code("v"), ", or its index and it: ", code("(i, v)")],
            ));
        }
    };
    let mut written = Vec::new();
    for (i, pattern) in elements.iter().enumerate() {
        let shape = arms.then(|| variant_shape(ast, r, s, i));
        // The names what the variant holds is bound to, by a `v(b) =>`, or that a `v(b)` makes it
        // of: known from the start, as `let b.f = …` comes before the `v(b)` made of it.
        let binders: Vec<Box<str>> = (0..body.len())
            .filter(|&k| shape.is_some() && body[k].kind == TokenKind::Ident && *body[k].text == *element.name)
            .filter_map(|k| Some(binder_after(body, k + 1)?.0))
            .collect();
        // Where the variant is: its name alone is nothing, or another's, in a module that isn't the enum's.
        let itself = ast.structs[s].is_enum().then(|| WrittenAt::Variant { unit: s.unit(), strukt: s.index() as u32, index: i as u32 });
        let mut at = 0;
        while at < body.len() {
            let token = &body[at];
            at += 1;
            // `@for f in v { … }`: once for each field of this variant.
            if let Some(shape) = &shape
                && let Some((field, open, close)) = fields_for(&body, at - 1, element)
            {
                for name in &shape.fields {
                    written.extend(field_copy(
                        &body[open + 1..close],
                        &field,
                        name,
                        shape,
                        &binders,
                    ));
                }
                at = close + 1;
                continue;
            }
            // `v(b)`: the variant, what it holds bound to `b.f` for each field `f`, or after a
            // `=>`, made of them.
            if let Some(shape) = &shape
                && token.kind == TokenKind::Ident
                && *token.text == *element.name
                && let Some((binder, close)) = binder_after(&body, at)
            {
                let mut bound: Vec<Token> = retokened(&shape.bound(&binder), &token.span).into_iter().collect();
                if let Some(name) = bound.first_mut() {
                    name.written = itself;
                }
                written.extend(bound);
                at = close + 1;
                continue;
            }
            // `@name(f)`: the field's name, as text.
            if let Some(close) = name_of(&body, at - 1, element) {
                written.push(Token {
                    kind: TokenKind::Text,
                    text: format!("\"{}\"", names[i]).into(),
                    span: token.span.clone(),
                    layout: token.layout.clone(),
                    written: None,
                });
                at = close + 1;
                continue;
            }
            // `@attribute(f, Range)`: the field's `@Range(…)` (or, over `@itself(T)`, the type's), or `none`.
            if let Some((close, wanted)) = attribute_read(&body, at - 1, element) {
                let found = attributes_of(ast, r, s, &names[i]).iter().find(|a| *a.name.name == *wanted);
                let mut read = match found {
                    Some(Attribute { value: Some(_), .. }) => retokened(&format!("{wanted}()"), &token.span),
                    // Nothing to give it: each of its fields has a default.
                    Some(_) => retokened(&format!("{wanted}::new()"), &token.span),
                    None => retokened("none", &token.span),
                };
                match found.map(|a| a.value) {
                    Some(Some(value)) => {
                        read[0].written = Some(WrittenAt::Attribute { unit: value.unit(), func: value.index() as u32 });
                    }
                    Some(None) => read[2].text = som_lang::ATTRIBUTE_NEW.into(),
                    None => {}
                }
                written.extend(read);
                at = close + 1;
                continue;
            }
            // Text: `{@name(f)}` and `{p.f}` in it are written out too.
            if token.kind == TokenKind::Text
                && let Some(text) =
                    text_copy(token, element, &names[i], pattern, index.map(|n| (n, i)))
            {
                written.push(text);
                continue;
            }
            let is = |name: &Ident| token.kind == TokenKind::Ident && *token.text == *name.name;
            if index.is_some_and(is) {
                written.push(Token {
                    kind: TokenKind::Int,
                    text: i.to_string().into(),
                    span: token.span.clone(),
                    layout: token.layout.clone(),
                    written: None,
                });
            } else if is(element) {
                // Said to be where `v` is: for an enum's variant, as a pattern where one is (an arm's, before its `=>`), and as an expression elsewhere (after it, or in a body), the variant itself by its name, and
                // where it is, since the name alone is nothing in another module than the enum's, and a pattern (`Circle(_)`, `Rect { .. }`) is no expression, which the copy for every enum has to be.
                let next = (at..body.len()).find(|&k| !body[k].kind.is_trivia()).map(|k| body[k].kind);
                // Among a `match`'s arms it's an expression after the `=>`, `k => v`: the variant made, where before it, it matches.
                let after_arrow = written.iter().rev().find(|t| !t.kind.is_trivia()).is_some_and(|t| t.kind == TokenKind::FatArrow);
                let in_pattern = if arms { !after_arrow } else { matches!(next, Some(TokenKind::FatArrow | TokenKind::Pipe)) };
                let variant = ast.structs[s].variants().get(i).filter(|_| !in_pattern && r.walk == Walk::Fields);
                if let Some(variant) = variant {
                    written.push(Token {
                        kind: TokenKind::Ident,
                        text: variant.name.name.to_string().into(),
                        span: token.span.clone(),
                        layout: token.layout.clone(),
                        written: itself,
                    });
                    continue;
                }
                let pattern = lex(Arc::new(Source::from_raw(pattern.as_str())));
                written.extend(
                    (pattern.into_iter())
                        .filter(|t| t.kind != TokenKind::Eof)
                        .map(|t| Token {
                            span: token.span.clone(),
                            layout: token.layout.clone(),
                            ..t
                        }),
                );
            } else {
                written.push(token.clone());
            }
        }
    }
    written.push(Token {
        kind: TokenKind::Eof,
        text: "".into(),
        span: r.body.clone(),
        layout: None,
        written: None,
    });
    Ok(written)
}

/// `object.field`, or for a tuple's value, numbered, `object[0]`: `object.0` would be read as
/// a number.
fn member(object: &str, field: &str) -> String {
    match field.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("{object}[{field}]"),
        false => format!("{object}.{field}"),
    }
}
