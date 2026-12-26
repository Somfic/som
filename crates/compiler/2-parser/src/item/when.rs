//! `@if WEB { use extern "page.js" { … } } else { … }`: items only some systems have.
//!
//! Decided while parsing, for the system the program is built for ([`som_ast::Ast::system`]):
//! the other branch is skipped unread, so it can name headers and libraries only other
//! systems have. Parsed without a system, to check the syntax, every branch is read.

use som_ast::{Expr, Id, ItemBranch};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::Parser;
use crate::expand::ITEM_START;

impl Parser<'_> {
    /// At an `@if` whose body is items, not statements.
    pub(crate) fn at_item_if(&self) -> bool {
        if !self.at_builtin(Builtin::If) {
            return false;
        }
        // Past the condition, to the body's `{`.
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
        match self.peek_nth(n + 1) {
            TokenKind::Builtin => {
                self.at_const(n + 1) || self.builtin_ahead(n + 1) == Some(Builtin::If)
            }
            next => ITEM_START.contains(&next),
        }
    }

    /// The `@if`, at it: the items of the branch for this system, with `else @if` and
    /// `else` going on choosing.
    pub(crate) fn parse_item_if(&mut self) {
        let mut chosen = false;
        let mut conditions = Vec::new();
        loop {
            let start = self.current_span();
            self.advance();
            let Some(condition) = self.parse_settled_condition() else {
                return;
            };
            // Without a system to build for, only reading the file, every branch is read.
            let Some(decide) = self.ast.system.clone() else {
                self.item_branch(true);
                if !self.eat(TokenKind::Else) {
                    return;
                }
                if !self.at_builtin(Builtin::If) {
                    self.item_branch(true);
                    return;
                }
                continue;
            };
            let holds = decide(self.ast, condition).unwrap_or_else(|| {
                let span = start.merge(self.ast.exprs.span(condition));
                self.error_at(
                    span,
                    msg![
                        "an ",
                        code("@if"),
                        " around items can only ask which system it is"
                    ],
                    msg![
                        "like ",
                        code("@if WEB"),
                        " or ",
                        code("@if OS == Os::Windows")
                    ],
                );
                false
            });
            conditions.push((condition, true));
            self.system_branch(!chosen && holds, &conditions);
            if let Some((_, holds)) = conditions.last_mut() {
                *holds = false;
            }
            chosen |= holds;
            if !self.eat(TokenKind::Else) {
                return;
            }
            if !self.at_builtin(Builtin::If) {
                self.system_branch(!chosen, &conditions);
                return;
            }
        }
    }

    /// An [`Self::item_branch`] for the systems `conditions` say.
    fn system_branch(&mut self, taken: bool, conditions: &[(Id<Expr>, bool)]) {
        let start = self.current_span();
        self.item_branch(taken);
        if taken {
            let branch = ItemBranch {
                unit: self.ast.unit,
                span: self.span_from(&start),
                conditions: conditions.to_vec(),
            };
            self.ast.item_branches.push(branch);
        }
    }

    /// `{ items }`: parsed if it's `taken`, skipped if not.
    fn item_branch(&mut self, taken: bool) {
        if !self.at(TokenKind::OpenBrace) {
            self.error_missing("expected {", "`{` and the items");
            return;
        }
        if !taken {
            let start = self.current_span();
            self.skip_balanced(TokenKind::OpenBrace, TokenKind::CloseBrace);
            let span = self.span_from(&start);
            let unit = self.ast.unit;
            (self.ast.skipped).push(som_ast::Semicolon { unit, span });
            return;
        }
        self.advance();
        while !self.at(TokenKind::CloseBrace) && !self.at_eof() {
            if self.at_item_for(false) {
                self.expand_for();
            } else if self.at_item_if() {
                self.parse_item_if();
            } else if self.at_item() {
                self.parse_item();
            } else {
                self.error_missing("expected an item", "an item: only items are in this `@if`");
                self.recover(crate::report::RecoveryLevel::Declaration);
            }
        }
        self.expect(TokenKind::CloseBrace, "`}` after the items");
    }
}
