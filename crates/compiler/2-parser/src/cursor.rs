use som_base::label;
use som_ast::{Ident, Path, Span, Visibility};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::{Token, TokenKind, WrittenAt};

use crate::Parser;

impl Parser<'_> {
    pub(crate) fn peek(&self) -> TokenKind {
        let fuel = self.fuel.get();
        if fuel == 0 {
            let at = self.current_span();
            let file = at.source.path().map(|p| p.display().to_string());
            panic!(
                "the parser is stuck: it keeps looking at `{}` at {}:{}:{} without taking it",
                at.get_text(),
                file.as_deref().unwrap_or("<source>"),
                at.start.line,
                at.start.col
            );
        }
        self.fuel.set(fuel - 1);
        self.tokens
            .get(self.pos)
            .map(|t| t.kind)
            .unwrap_or(TokenKind::Eof)
    }

    pub(crate) fn peek_token(&self) -> &Token {
        &self.tokens[self.pos]
    }

    /// The tokens from the current one on, without whitespace and comments.
    pub(crate) fn tokens_ahead(&self) -> impl Iterator<Item = &Token> {
        self.tokens[self.pos..]
            .iter()
            .filter(|t| !t.kind.is_trivia())
    }

    /// The nth token ahead (0 = current), whitespace and comments left out.
    pub(crate) fn ahead(&self, n: usize) -> Option<&Token> {
        self.tokens_ahead().nth(n)
    }

    pub(crate) fn peek_nth(&self, n: usize) -> TokenKind {
        self.ahead(n).map_or(TokenKind::Eof, |t| t.kind)
    }

    /// The name the nth token ahead is, if it's one: `Self` too.
    pub(crate) fn ident_ahead(&self, n: usize) -> Option<&str> {
        self.ahead(n)
            .filter(|t| matches!(t.kind, TokenKind::Ident | TokenKind::SelfType))
            .map(|t| &*t.text)
    }

    pub(crate) fn span_ahead(&self, n: usize) -> Span {
        self.ahead(n)
            .map_or_else(|| self.current_span(), |t| t.span.clone())
    }

    pub(crate) fn builtin_ahead(&self, n: usize) -> Option<Builtin> {
        self.ahead(n)
            .filter(|t| t.kind == TokenKind::Builtin)
            .and_then(|t| Builtin::from_name(&t.text))
    }

    pub(crate) fn self_ahead(&self, n: usize) -> bool {
        self.peek_nth(n) == TokenKind::SelfValue
    }

    /// Whether a `=` comes later in this statement, on this line.
    pub(crate) fn equals_ahead(&self) -> bool {
        let line = self.current_span().start.line;
        self.tokens_ahead()
            .take_while(|t| t.span.start.line == line && t.kind != TokenKind::Semicolon)
            .any(|t| t.kind == TokenKind::Equals)
    }

    pub(crate) fn at(&self, kind: TokenKind) -> bool {
        self.peek() == kind
    }

    pub(crate) fn at_any(&self, kinds: &[TokenKind]) -> bool {
        kinds.contains(&self.peek())
    }

    pub(crate) fn at_eof(&self) -> bool {
        self.at(TokenKind::Eof)
    }

    pub(crate) fn at_builtin(&self, builtin: Builtin) -> bool {
        self.at(TokenKind::Builtin) && Builtin::from_name(&self.peek_token().text) == Some(builtin)
    }

    /// Whether the current token starts a later line than the one before it ends on. One from
    /// earlier in the file does too: an `@for`'s body written out again, from its start.
    pub(crate) fn on_new_line(&self) -> bool {
        let (current, previous) = (self.peek_token().laid_out(), self.previous_token().laid_out());
        current.start.line > previous.end.line || current.start_offset < previous.start_offset
    }

    /// Whether the token `n` ahead starts a later line than the one before it ends on.
    pub(crate) fn starts_line(&self, n: usize) -> bool {
        let (Some(token), Some(before)) = (self.ahead(n), n.checked_sub(1).and_then(|m| self.ahead(m))) else {
            return false;
        };
        token.laid_out().start.line > before.laid_out().end.line
    }

    /// Whether there's whitespace before the current token: `10 (` rather than `f(`.
    pub(crate) fn spaced_before(&self) -> bool {
        let (previous, current) = (self.previous_span(), self.current_span());
        current.start_offset > previous.start_offset + previous.length
    }

    /// Whether there's whitespace after the current token: `- 1` rather than `-1`.
    pub(crate) fn spaced_after(&self) -> bool {
        let current = self.current_span();
        (self.ahead(1)).is_none_or(|t| t.span.start_offset > current.start_offset + current.length)
    }

    pub(crate) fn current_span(&self) -> Span {
        self.peek_token().span.clone()
    }

    pub(crate) fn previous_span(&self) -> Span {
        self.previous_token().span.clone()
    }

    fn previous_token(&self) -> &Token {
        let mut pos = self.pos.saturating_sub(1);
        while pos > 0 && self.tokens[pos].kind.is_trivia() {
            pos -= 1;
        }
        &self.tokens[pos]
    }

    /// From `start` up to the end of the last token taken.
    pub(crate) fn span_from(&self, start: &Span) -> Span {
        start.merge(&self.previous_span())
    }

    pub(crate) fn advance(&mut self) {
        if !self.at_eof() {
            self.pos += 1;
            self.fuel.set(crate::FUEL);
        }
        self.skip_trivia();
    }

    pub(crate) fn advance_by(&mut self, n: usize) {
        for _ in 0..n {
            self.advance();
        }
    }

    pub(crate) fn skip_trivia(&mut self) {
        while self.peek().is_trivia() {
            self.pos += 1;
            self.fuel.set(crate::FUEL);
        }
    }

    pub(crate) fn eat(&mut self, kind: TokenKind) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.advance();
        self.in_recovery = false;
        true
    }

    /// Whether a line starting with the current token goes on with the expression before it:
    /// it starts with what only goes on with one, `/`, `&&`, `else`; or with an operator set
    /// apart by a space, `* 3.0`, `- b`, where `*p`, `-b` and `&x` start statements.
    pub(crate) fn line_continues(&self) -> bool {
        crate::grammar::continues_expr(self.peek())
            || crate::grammar::infix_op(self.peek()).is_some() && self.spaced_after()
            || self.chain_continues()
    }

    /// Whether the line starting with the current `.name` goes on a chain of calls: the line
    /// before ends a value and is indented less, or is a line of the chain too, as far in. A
    /// `.name` at the indent of the line before is a field or method of `self`.
    fn chain_continues(&self) -> bool {
        if self.peek() != TokenKind::Dot
            || self.peek_nth(1) != TokenKind::Ident
            || self.spaced_after()
            || self.ctx.condition
        {
            return false;
        }
        self.chain_line_continues(self.pos)
    }

    /// Whether the line that has the `.` at `dot` goes on the line above it.
    fn chain_line_continues(&self, dot: usize) -> bool {
        let Some(last) = (0..dot).rev().find(|&i| !self.tokens[i].kind.is_trivia()) else {
            return false;
        };
        let kind = self.tokens[last].kind;
        if !kind.ends_value() && kind != TokenKind::CloseBrace {
            return false;
        }
        // The first token of the line `last` ends.
        let line = self.tokens[last].laid_out().end.line;
        let mut first = last;
        for i in (0..last).rev() {
            let token = &self.tokens[i];
            if token.kind.is_trivia() {
                continue;
            }
            if token.laid_out().end.line < line {
                break;
            }
            first = i;
        }
        let (above, col) = (&self.tokens[first], self.tokens[dot].laid_out().start.col);
        let indent = above.laid_out().start.col;
        match above.kind == TokenKind::Dot {
            true => col >= indent && self.chain_line_continues(first),
            false => col > indent,
        }
    }

    /// A statement's `;`, noted as needless if it's in the source and what's after it
    /// would end the statement anyway.
    pub(crate) fn eat_semicolon(&mut self) -> bool {
        let span = self.current_span();
        if !self.eat(TokenKind::Semicolon) {
            return false;
        }
        let ended = self.at(TokenKind::CloseBrace)
            || self.at_eof()
            || self.on_new_line() && !self.line_continues();
        if ended && !self.written_out && span.length > 0 {
            let unit = self.ast.unit;
            (self.ast.needless_semicolons).push(som_ast::Semicolon { unit, span });
        }
        true
    }

    /// A list's `,`, noted as needless if the next item starts on a new line, or `close` comes
    /// next.
    pub(crate) fn eat_comma(&mut self, close: TokenKind) -> bool {
        let span = self.current_span();
        if !self.eat(TokenKind::Comma) {
            return false;
        }
        if !self.written_out && span.length > 0 && (self.at(close) || self.at_eof() || self.on_new_line()) {
            let unit = self.ast.unit;
            (self.ast.needless_commas).push(som_ast::Semicolon { unit, span });
        }
        true
    }

    /// A statement's end: its `;`, or a new line, a `}` or the end of the file after it.
    pub(crate) fn eat_terminator(&mut self) -> bool {
        self.eat_semicolon()
            || self.on_new_line()
            || self.at(TokenKind::CloseBrace)
            || self.at_eof()
    }

    pub(crate) fn expect_terminator(&mut self, expected: impl Into<String>) -> Option<()> {
        if self.eat_terminator() {
            return Some(());
        }
        self.expect(TokenKind::Semicolon, expected).map(|_| ())
    }

    pub(crate) fn expect(&mut self, kind: TokenKind, expected: impl Into<String>) -> Option<Span> {
        let span = self.current_span();
        if self.eat(kind) {
            return Some(span);
        }
        self.error_missing_token(
            som_base::msg!["missing ", kind.part()],
            expected,
            Some(kind),
        );
        None
    }

    /// The `///` comment right above the current token: consecutive `///` lines, joined.
    /// A blank line or an ordinary comment in between ends it.
    pub(crate) fn doc_comment(&self) -> Option<String> {
        let mut lines = Vec::new();
        for token in self.tokens[..self.pos].iter().rev() {
            match token.kind {
                TokenKind::Whitespace if token.text.matches('\n').count() <= 1 => continue,
                // `/// …` above `pub fn`: the comment is the item's.
                TokenKind::Pub | TokenKind::Mod | TokenKind::Pkg => continue,
                TokenKind::Comment
                    if token.text.starts_with("///") && !token.text.starts_with("////") =>
                {
                    let text = &token.text[3..];
                    lines.push(
                        text.strip_prefix(' ')
                            .unwrap_or(text)
                            .trim_end()
                            .to_string(),
                    );
                }
                _ => break,
            }
        }
        lines.reverse();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Notes the `///` comment right above the current token as documenting nothing: it's
    /// above a statement, a block's `}` or the end of the file.
    pub(crate) fn note_stray_doc(&mut self) {
        if self.written_out {
            return;
        }
        let mut lines = (self.tokens[..self.pos].iter().rev())
            .take_while(|t| match t.kind {
                TokenKind::Whitespace => t.text.matches('\n').count() <= 1,
                TokenKind::Comment => t.text.starts_with("///") && !t.text.starts_with("////"),
                _ => false,
            })
            .filter(|t| t.kind == TokenKind::Comment && t.layout.is_none());
        let Some(last) = lines.next() else {
            return;
        };
        let first = lines.last().unwrap_or(last);
        if first.span.source.identifier() != last.span.source.identifier() {
            return;
        }
        let range = first.span.start_offset..last.span.start_offset + last.span.length;
        let span = Span::from_range(range, first.span.source.clone());
        let unit = self.ast.unit;
        (self.ast.stray_docs).push(som_ast::Semicolon { unit, span });
    }

    pub(crate) fn parse_visibility(&mut self) -> Visibility {
        // `public static void main`: reported, and `public` read as the `pub` it means.
        let public = self.eat_foreign_modifiers();
        if public {
            self.eat(TokenKind::Pub);
            Visibility::Public
        } else if self.eat(TokenKind::Pub) {
            Visibility::Public
        } else if self.eat(TokenKind::Mod) {
            Visibility::Module
        } else if self.eat(TokenKind::Pkg) {
            Visibility::Package
        } else {
            Visibility::Private
        }
    }

    pub(crate) fn parse_ident(&mut self, expected: impl Into<String>) -> Option<Ident> {
        if !self.at(TokenKind::Ident) {
            if self.keyword_as_name(expected.into()) {
                return Some(self.parse_keyword_name(&self.peek_token().text.clone()));
            }
            return None;
        }
        let token = self.peek_token();
        let ident = Ident {
            name: token.text.clone(),
            span: token.span.clone(),
        };
        self.advance();
        Some(ident)
    }

    /// At a token that isn't a name where one is `expected`: reports it, saying so when it's a
    /// keyword written as one, `fn none()`. Whether to read it as the name anyway, so what
    /// follows parses as it would with any other name: only where a name is followed by what
    /// it's followed by here, `(`, `:`, `=`, a `,`, so `{ fn f() }` isn't a field named `fn`.
    fn keyword_as_name(&mut self, expected: String) -> bool {
        let text = self.peek_token().text.clone();
        if !som_lexer::is_reserved(&text) {
            self.error_expected(&[TokenKind::Ident], expected);
            return false;
        }
        let span = self.current_span();
        self.report(
            span,
            msg![code(text.to_string()), " is a keyword, so it can't be a name"],
            label(format!("expected {expected}")).advice("give it another name"),
            None,
        );
        matches!(
            self.peek_nth(1),
            TokenKind::OpenParen
                | TokenKind::Colon
                | TokenKind::Equals
                | TokenKind::Comma
                | TokenKind::CloseParen
                | TokenKind::CloseBrace
                | TokenKind::LessThan
                | TokenKind::Semicolon
        )
    }

    /// A keyword taken as a name: `self` or `Self`.
    pub(crate) fn parse_keyword_name(&mut self, name: &str) -> Ident {
        let span = self.current_span();
        self.advance();
        Ident {
            name: name.into(),
            span,
        }
    }

    pub(crate) fn parse_self(&mut self) -> Ident {
        self.parse_keyword_name(som_lang::SELF_VALUE)
    }

    /// `name`, `a::b`, or one starting with `Self`: `Self::new`.
    pub(crate) fn parse_path(&mut self, expected: impl Into<String>) -> Option<Path> {
        let expected = expected.into();
        // A name an `@for` over an enum's variants wrote is the variant itself, wherever it is.
        let written = self.peek_token().written;
        let first = match self.at(TokenKind::SelfType) {
            true => self.parse_keyword_name(som_lang::SELF_TYPE),
            false => self.parse_ident(expected.clone())?,
        };
        let mut segments = vec![first];
        // Up to `::return`, which only a type's path has (`parse_type_path`), or a `use`'s `::*`.
        while self.at(TokenKind::DoubleColon) && !matches!(self.peek_nth(1), TokenKind::Return | TokenKind::Star) {
            self.advance();
            segments.push(self.parse_ident(expected.clone())?);
        }
        let written = written.filter(|_| segments.len() == 1).map(|at| match at {
            WrittenAt::Variant { unit, strukt, index } => som_ast::Written::Variant {
                strukt: som_base::Id::in_unit(unit, strukt as usize),
                index: index as usize,
            },
            WrittenAt::Attribute { unit, func } => {
                som_ast::Written::Attribute(som_base::Id::in_unit(unit, func as usize))
            }
        });
        Some(Path { segments, written })
    }

    /// The `*` of `::*` after what a `use` names, if it's there.
    pub(crate) fn parse_use_all(&mut self) -> Option<Span> {
        if !self.at(TokenKind::DoubleColon) || self.peek_nth(1) != TokenKind::Star {
            return None;
        }
        self.advance();
        let star = self.current_span();
        self.advance();
        Some(star)
    }

    /// A path where a type is written: as [`Parser::parse_path`], and its last part can be
    /// `return`, `test::return`, the type a function gives.
    pub(crate) fn parse_type_path(&mut self, expected: impl Into<String>) -> Option<Path> {
        let expected = expected.into();
        let mut path = self.parse_path(expected.clone())?;
        if self.at(TokenKind::DoubleColon) && self.peek_nth(1) == TokenKind::Return {
            self.advance();
            path.segments.push(self.parse_keyword_name(som_lang::RETURN_PART));
        }
        Some(path)
    }

    /// `item, item, item` up to (not including) `close`, allowing a trailing comma. Items on
    /// lines of their own need no comma.
    pub(crate) fn parse_comma_list<T>(
        &mut self,
        close: TokenKind,
        mut parse_item: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let mut items = Vec::new();
        while !self.at(close) && !self.at_eof() {
            let before = self.pos;
            items.push(self.list_item(&mut parse_item)?);
            // An item that took nothing (an error, reported) would be read again, forever:
            // `foo(i32)`, whose `i32` can start a list item but not an expression.
            if self.pos == before {
                return None;
            }
            if !self.list_continues(close) {
                break;
            }
        }
        Some(items)
    }

    /// A list's item, which a new line ends, as it does a statement: the next item can start
    /// there without a `,`, unless the line goes on with it (`line_continues`): `- b` does,
    /// where `-b` starts the next item.
    pub(crate) fn list_item<T>(&mut self, parse_item: impl FnOnce(&mut Self) -> T) -> T {
        self.with_flag(|c| &mut c.bracketed, false, parse_item)
    }

    /// Skips from an opening bracket `open` to its `close`, with what's nested in between.
    pub(crate) fn skip_balanced(&mut self, open: TokenKind, close: TokenKind) {
        let mut depth = 0;
        loop {
            if self.at(open) {
                depth += 1;
            } else if self.at(close) {
                depth -= 1;
                if depth == 0 {
                    self.advance();
                    return;
                }
            } else if self.at_eof() {
                return;
            }
            self.advance();
        }
    }

    /// Skips to the next `{`, and past the braces it opens.
    pub(crate) fn skip_to_braces(&mut self) {
        while !self.at_eof() && !self.at(TokenKind::OpenBrace) {
            self.advance();
        }
        if self.at(TokenKind::OpenBrace) {
            self.skip_balanced(TokenKind::OpenBrace, TokenKind::CloseBrace);
        }
    }
}

/// A text literal's text, without its quotes.
pub(crate) fn unquoted(text: &str) -> &str {
    &text[1..text.len() - 1]
}
