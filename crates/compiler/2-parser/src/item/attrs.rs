//! `@require`, `@contract`, `@test` and the rest, said of the function below them.

use som_ast::Where;
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::Parser;
use crate::cursor::unquoted;
use crate::grammar::VISIBILITY;
use crate::report::RecoveryLevel;

impl Parser<'_> {
    pub(crate) fn at_where(&self) -> bool {
        self.at_builtin(Builtin::Requires)
            || self.at_builtin(Builtin::Effect)
            || self.at_builtin(Builtin::Contract)
            || self.at_builtin(Builtin::Unchanged)
            || self.at_builtin(Builtin::Test)
            || self.at_builtin(Builtin::Draft)
            || self.at_task_function()
            || self.at_derive()
    }

    /// `@task` with a function below it, or more that's said of one: not `@task build(3)`.
    fn at_task_function(&self) -> bool {
        self.at_builtin(Builtin::Task)
            && (self.at_function_from(1)
                || matches!(self.peek_nth(1), TokenKind::Builtin | TokenKind::Struct | TokenKind::Enum))
    }

    /// `@Copy`: an attribute, capitalised as types are, marking the struct or enum below.
    pub(crate) fn at_derive(&self) -> bool {
        self.at(TokenKind::Builtin)
            && self.peek_nth(1) != TokenKind::DoubleColon
            && (self.peek_token().text.strip_prefix('@'))
                .is_some_and(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
    }

    /// `@Range(0..10)` or `@Hidden`, at the `@`: the name, and the text of the arguments if there are parentheses, which are read to the one that closes them.
    pub(crate) fn parse_annotation(&mut self) -> Option<som_ast::Annotation> {
        let token = self.peek_token().clone();
        let span = self.current_span();
        self.advance();
        let name = token.text.strip_prefix('@').unwrap_or(&token.text);
        let name = som_ast::Ident { name: name.into(), span };
        if !self.at(TokenKind::OpenParen) {
            return Some(som_ast::Annotation { name, args: None });
        }
        self.advance();
        let after_open = self.pos;
        let first = self.current_span();
        let mut depth = 0usize;
        while !self.at_eof() {
            match self.peek() {
                TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseBracket | TokenKind::CloseBrace => depth = depth.saturating_sub(1),
                TokenKind::CloseParen if depth == 0 => break,
                TokenKind::CloseParen => depth -= 1,
                _ => {}
            }
            self.advance();
        }
        // Nothing between the parentheses is nothing, and anything is what it spans.
        let empty = self.at(TokenKind::CloseParen) && self.pos == after_open;
        let inner = if empty { first.clone() } else { self.span_from(&first) };
        let text = if empty { String::new() } else { inner.get_text().to_string() };
        self.expect(TokenKind::CloseParen, "`)` after the annotation's arguments")?;
        Some(som_ast::Annotation { name, args: Some(som_ast::Arguments { text, span: inner }) })
    }

    /// `@require i < self.len`, `@test`, each line of them: kept for the function
    /// after them, with the `///` comment above them.
    pub(crate) fn parse_wheres(&mut self) {
        if self.wheres.is_empty() {
            self.wheres.doc = self.doc_comment();
            self.wheres.start = Some(self.current_span());
        }
        while self.at_where() {
            let read = if self.at_builtin(Builtin::Contract) {
                self.parse_fact()
            } else if self.at_builtin(Builtin::Effect) {
                self.parse_effect()
            } else if self.at_builtin(Builtin::Unchanged) {
                self.parse_unchanged()
            } else if self.at_builtin(Builtin::Test) {
                self.advance();
                self.wheres.test = true;
                Some(())
            } else if self.at_builtin(Builtin::Draft) {
                self.advance();
                self.wheres.draft = true;
                Some(())
            } else if self.at_task_function() {
                self.wheres.task = Some(self.current_span());
                self.advance();
                Some(())
            } else if self.at_derive() {
                // `@Copy` marks the type; `@Icon("heart")` annotates it.
                self.parse_annotation().map(|annotation| match annotation.args {
                    Some(_) => self.wheres.annotations.push(annotation),
                    None => self.wheres.attributes.push(annotation.name),
                })
            } else {
                self.parse_where()
            };
            if read.is_none() {
                self.recover(RecoveryLevel::Member);
                return;
            }
        }
        // `@Copy` above an enum: what it's marked with.
        if self.at_enum() {
            let only_attributes = self.wheres.conditions.is_empty()
                && self.wheres.calls.is_empty()
                && self.wheres.effects.is_empty()
                && self.wheres.ensures.is_empty()
                && !self.wheres.test
                && !self.wheres.draft
                && self.wheres.task.is_none();
            if only_attributes {
                return;
            }
            let span = (self.wheres.start.take()).unwrap_or_else(|| self.current_span());
            self.wheres = Default::default();
            self.error_at(
                span,
                msg!["only an attribute, like ", code("@Copy"), ", is for an enum"],
                msg!["the others are said of a function: put them above a ", code("fn")],
            );
            return;
        }
        // `@contract` above a struct: what's always so of each one.
        if self.at_struct() {
            let only_facts = self.wheres.conditions.is_empty()
                && self.wheres.calls.is_empty()
                && self.wheres.effects.is_empty()
                && !self.wheres.test
                && !self.wheres.draft
                && self.wheres.task.is_none();
            if only_facts {
                let facts = std::mem::take(&mut self.wheres.ensures);
                self.wheres.always = facts.into_iter().map(|fact| fact.condition).collect();
                return;
            }
            let span = (self.wheres.start.take()).unwrap_or_else(|| self.current_span());
            self.wheres = Default::default();
            self.error_at(
                span,
                msg!["only ", code("@contract"), " and an attribute, like ", code("@Copy"), ", are for a struct"],
                msg![
                    "the others are said of a function: put them above a ",
                    code("fn")
                ],
            );
            return;
        }
        if let Some(first) = self.wheres.annotations.first().map(|a| a.name.clone()) {
            self.wheres.annotations.clear();
            self.error_at(
                first.span,
                msg![code(format!("@{}", first.name)), " is for a field, a struct or an enum"],
                msg!["an annotation says something of a type or one of its fields, for a ", code("@for"), " that goes through them to read"],
            );
        }
        if let Some(first) = self.wheres.attributes.first().cloned() {
            self.wheres.attributes.clear();
            self.error_at(
                first.span,
                msg![code(format!("@{}", first.name)), " is for a struct or an enum"],
                msg!["an attribute marks a type, for the impls of an ", code("@for"), " over its types"],
            );
        }
        if !self.at_function() {
            let span = (self.wheres.start.take()).unwrap_or_else(|| self.current_span());
            self.wheres = Default::default();
            self.error_at(
                span,
                msg![
                    code("@require"),
                    ", ",
                    code("@effect"),
                    ", ",
                    code("@contract"),
                    ", ",
                    code("@unchanged"),
                    ", ",
                    code("@task"),
                    ", ",
                    code("@draft"),
                    " and ",
                    code("@test"),
                    " are for a function"
                ],
                msg!["put it on the line above a ", code("fn")],
            );
        }
    }

    /// `.len`: a property of `self`, as `@effect` and `@unchanged` name one.
    fn effect_prop(&mut self) -> Option<som_ast::Ident> {
        if !self.eat(TokenKind::Dot) {
            self.error_at(
                self.current_span(),
                msg![
                    "expected a property of ",
                    code("self"),
                    ", like ",
                    code(".len")
                ],
                msg!["as in the method: ", code(".len += 1")],
            );
            return None;
        }
        self.parse_ident("a property of `self`, like `.len`")
    }

    /// `@effect .len += 1`, `.len -= 1`, `.len = 0`, `.is_open = false`, `.capacity += 1 or
    /// more`: how a property of `self` changes when the method's called.
    fn parse_effect(&mut self) -> Option<()> {
        self.advance();
        let prop = self.effect_prop()?;
        let sign = match self.peek() {
            TokenKind::PlusEquals => 1,
            TokenKind::MinusEquals => -1,
            TokenKind::Equals => 0,
            _ => {
                self.error_at(
                    self.current_span(),
                    msg!["expected ", code("+="), ", ", code("-="), " or ", code("=")],
                    msg![
                        "like ",
                        code("@effect .len += 1"),
                        ", or for what stays as it was, ",
                        code("@unchanged .len")
                    ],
                );
                return None;
            }
        };
        self.advance();
        // `@effect .is_open = false`.
        if sign == 0 && (self.at(TokenKind::True) || self.at(TokenKind::False)) {
            let truth = self.at(TokenKind::True);
            self.advance();
            self.wheres.effects.push(som_ast::Effect {
                prop,
                change: som_ast::EffectChange::Is(truth),
            });
            return Some(());
        }
        // `.len = N`, `.len += other.len`: what an expression of the parameters is.
        if !self.at(TokenKind::Int) {
            let value = self.parse_expr()?;
            let change = match sign {
                0 => som_ast::EffectChange::SetTo(value),
                1 => som_ast::EffectChange::AddBy(value),
                _ => {
                    self.error_at(
                        self.ast.exprs.span(value).clone(),
                        msg![code("-="), " takes a number"],
                        msg!["like ", code("@effect .len -= 1")],
                    );
                    return None;
                }
            };
            self.wheres.effects.push(som_ast::Effect { prop, change });
            return Some(());
        }
        let at = self.current_span();
        self.expect(TokenKind::Int, "a number, or `true` or `false`")?;
        let n: i128 = at.get_text().replace('_', "").parse().ok()?;
        // `.capacity += 1 or more`: at least as much more.
        let or_more = sign == 1 && self.at(TokenKind::Or) && self.ident_ahead(1) == Some("more");
        if or_more {
            self.advance_by(2);
        }
        let change = match sign {
            0 => som_ast::EffectChange::Set(n),
            _ if or_more => som_ast::EffectChange::AtLeast(n),
            _ => som_ast::EffectChange::Add(sign * n),
        };
        self.wheres.effects.push(som_ast::Effect { prop, change });
        Some(())
    }

    /// `@unchanged .len, .capacity`: properties of `self` the method leaves as they were.
    /// `each` among them: its elements, but for what it's given of their type.
    fn parse_unchanged(&mut self) -> Option<()> {
        self.advance();
        loop {
            if self.ident_ahead(0) == Some(som_lang::EACH) {
                let span = self.current_span();
                self.advance();
                let prop = som_ast::Ident { name: som_lang::EACH.into(), span };
                let change = som_ast::EffectChange::Elements;
                self.wheres.effects.push(som_ast::Effect { prop, change });
                if !self.eat(TokenKind::Comma) {
                    return Some(());
                }
                continue;
            }
            let prop = self.effect_prop()?;
            self.wheres.effects.push(som_ast::Effect {
                prop,
                change: som_ast::EffectChange::Add(0),
            });
            if !self.eat(TokenKind::Comma) {
                return Some(());
            }
        }
    }

    /// `@contract result < .capacity` above a function, of what it gives; `@contract .len <=
    /// .mem.capacity` above a struct, of each one. After a `,`, what it means. Read as in a
    /// method: `.len` is `self.len`.
    fn parse_fact(&mut self) -> Option<()> {
        if self.at_call_fact() {
            return self.parse_call_fact();
        }
        let at = self.wheres.conditions.len();
        let was = std::mem::replace(&mut self.ctx.impl_block, true);
        let was_contract = std::mem::replace(&mut self.ctx.contract, true);
        let read = self.parse_where();
        self.ctx.impl_block = was;
        self.ctx.contract = was_contract;
        read?;
        let clause = self.wheres.conditions.remove(at);
        self.wheres.ensures.push(clause);
        Some(())
    }

    /// At `@contract kernel(i) =>`, or `kernel(i, item) =>`: a fact of what a parameter is
    /// called with, not of what the function gives.
    fn at_call_fact(&self) -> bool {
        if self.peek_nth(1) != TokenKind::Ident || self.peek_nth(2) != TokenKind::OpenParen {
            return false;
        }
        let mut at = 3;
        while self.peek_nth(at) == TokenKind::Ident {
            at += 1;
            match self.peek_nth(at) {
                TokenKind::Comma => at += 1,
                TokenKind::CloseParen => break,
                _ => return false,
            }
        }
        self.peek_nth(at) == TokenKind::CloseParen && self.peek_nth(at + 1) == TokenKind::FatArrow
    }

    /// `@contract kernel(i) => i < items.len`: what's so of each value `kernel`, a parameter
    /// that's a function, is called with. After a `,`, what it means.
    fn parse_call_fact(&mut self) -> Option<()> {
        self.advance();
        let callee = self.parse_ident("a parameter that's a function")?;
        self.expect(TokenKind::OpenParen, "`(`")?;
        let mut params = Vec::new();
        while !self.at(TokenKind::CloseParen) {
            params.push(self.parse_ident("a name for what it's called with")?);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.expect(TokenKind::CloseParen, "`)`")?;
        self.expect(TokenKind::FatArrow, "`=>`")?;
        let condition = self.parse_expr()?;
        let fact = Where { condition, reason: self.parse_reason() };
        self.wheres.calls.push(som_ast::CallFact { callee, params, fact });
        Some(())
    }

    /// `@require condition`, and after a `,`, what it means, for error messages.
    fn parse_where(&mut self) -> Option<()> {
        self.advance();
        let condition = self.parse_expr()?;
        let reason = self.parse_reason();
        self.wheres.conditions.push(Where { condition, reason });
        Some(())
    }

    /// `, "a position in it"` after a condition: what it means, for error messages.
    fn parse_reason(&mut self) -> Option<Box<str>> {
        if !(self.eat(TokenKind::Comma) && self.at(TokenKind::Text)) {
            return None;
        }
        let text = self.peek_token().text.clone();
        self.advance();
        Some(unquoted(&text).replace("\\\"", "\"").into())
    }

    fn at_struct(&self) -> bool {
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) {
            at += 1;
        }
        self.peek_nth(at) == TokenKind::Struct
    }

    fn at_enum(&self) -> bool {
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) {
            at += 1;
        }
        self.peek_nth(at) == TokenKind::Enum
    }

    fn at_function(&self) -> bool {
        self.at_function_from(0)
    }

    fn at_function_from(&self, mut at: usize) -> bool {
        while VISIBILITY.contains(&self.peek_nth(at)) {
            at += 1;
        }
        matches!(self.peek_nth(at), TokenKind::Fn | TokenKind::Prop)
    }

    /// The `///` comment, `@require` conditions and `@test` of the function
    /// starting here.
    pub(crate) fn take_wheres(&mut self) -> Attrs {
        let wheres = std::mem::take(&mut self.wheres);
        let doc = match wheres.doc {
            Some(doc) => Some(doc),
            None if !wheres.is_empty() => None,
            None => self.doc_comment(),
        };
        Attrs {
            doc,
            requires: wheres.conditions,
            ensures: wheres.ensures,
            calls: wheres.calls,
            effects: wheres.effects,
            test: wheres.test,
            draft: wheres.draft,
            task: wheres.task,
        }
    }
}

/// What's said above a function: see [`Parser::take_wheres`].
pub(crate) struct Attrs {
    pub doc: Option<String>,
    pub requires: Vec<Where>,
    pub ensures: Vec<Where>,
    pub calls: Vec<som_ast::CallFact>,
    pub effects: Vec<som_ast::Effect>,
    pub test: bool,
    pub draft: bool,
    pub task: Option<som_ast::Span>,
}
