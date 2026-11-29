//! `@require`, `@on`, `@test`, `@vertex` and `@fragment`, said of the function below them.

use som_ast::{Ident, Where};
use som_base::message::code;
use som_base::msg;
use som_lang::{Builtin, Stage};
use som_lexer::TokenKind;

use crate::Parser;
use crate::cursor::unquoted;
use crate::grammar::VISIBILITY;
use crate::report::RecoveryLevel;

impl Parser<'_> {
    pub(crate) fn at_where(&self) -> bool {
        self.at_builtin(Builtin::Requires)
            || self.at_builtin(Builtin::Effect)
            || self.at_builtin(Builtin::Fact)
            || self.at_builtin(Builtin::Unchanged)
            || self.at_builtin(Builtin::On)
            || self.at_builtin(Builtin::Test)
            || Stage::ALL.iter().any(|s| self.at_builtin(s.builtin()))
    }

    /// `@require i < self.len`, `@on fail`, `@test`, each line of them: kept for the function
    /// after them, with the `///` comment above them.
    pub(crate) fn parse_wheres(&mut self) {
        if self.wheres.is_empty() {
            self.wheres.doc = self.doc_comment();
            self.wheres.start = Some(self.current_span());
        }
        while self.at_where() {
            let read = if self.at_builtin(Builtin::On) {
                self.parse_on()
            } else if self.at_builtin(Builtin::Fact) {
                self.parse_fact()
            } else if self.at_builtin(Builtin::Effect) {
                self.parse_effect()
            } else if self.at_builtin(Builtin::Unchanged) {
                self.parse_unchanged()
            } else if self.at_builtin(Builtin::Test) {
                self.advance();
                self.wheres.test = true;
                Some(())
            } else if let Some(&stage) = Stage::ALL.iter().find(|s| self.at_builtin(s.builtin())) {
                self.advance();
                self.wheres.stage = Some(stage);
                Some(())
            } else {
                self.parse_where()
            };
            if read.is_none() {
                self.recover(RecoveryLevel::Member);
                return;
            }
        }
        // `@fact` above a struct: what's always so of each one.
        if self.at_struct() {
            let only_facts = self.wheres.conditions.is_empty()
                && self.wheres.effects.is_empty()
                && self.wheres.listens.is_empty()
                && !self.wheres.test
                && self.wheres.stage.is_none();
            if only_facts {
                let facts = std::mem::take(&mut self.wheres.ensures);
                self.wheres.always = facts.into_iter().map(|fact| fact.condition).collect();
                return;
            }
            let span = (self.wheres.start.take()).unwrap_or_else(|| self.current_span());
            self.wheres = Default::default();
            self.error_at(
                span,
                msg!["only ", code("@fact"), " is for a struct"],
                msg![
                    "the others are said of a function: put them above a ",
                    code("fn")
                ],
            );
            return;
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
                    code("@fact"),
                    ", ",
                    code("@unchanged"),
                    ", ",
                    code("@on"),
                    ", ",
                    code("@test"),
                    " and shader stages are for a function"
                ],
                msg!["put it on the line above a ", code("fn")],
            );
        }
    }

    /// `@on fail`: the event's name.
    fn parse_on(&mut self) -> Option<()> {
        self.advance();
        // `fail` is a keyword, and an event's name.
        let event = match self.at(TokenKind::Fail) {
            true => {
                let span = self.current_span();
                self.advance();
                Ident {
                    name: som_lang::FAIL_EVENT.into(),
                    span,
                }
            }
            false => self.parse_ident("an event, like `fail`")?,
        };
        self.wheres.listens.push(event);
        Some(())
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
    fn parse_unchanged(&mut self) -> Option<()> {
        self.advance();
        loop {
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

    /// `@fact result < .capacity` above a function, of what it gives; `@fact .len <=
    /// .mem.capacity` above a struct, of each one. After a `,`, what it means. Read as in a
    /// method: `.len` is `self.len`.
    fn parse_fact(&mut self) -> Option<()> {
        let at = self.wheres.conditions.len();
        let was = std::mem::replace(&mut self.ctx.impl_block, true);
        let read = self.parse_where();
        self.ctx.impl_block = was;
        read?;
        let clause = self.wheres.conditions.remove(at);
        self.wheres.ensures.push(clause);
        Some(())
    }

    /// `@require condition`, and after a `,`, what it means, for error messages.
    fn parse_where(&mut self) -> Option<()> {
        self.advance();
        let condition = self.parse_expr()?;
        let reason = match self.eat(TokenKind::Comma) && self.at(TokenKind::Text) {
            true => {
                let text = self.peek_token().text.clone();
                self.advance();
                Some(unquoted(&text).replace("\\\"", "\"").into())
            }
            false => None,
        };
        self.wheres.conditions.push(Where { condition, reason });
        Some(())
    }

    fn at_struct(&self) -> bool {
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) {
            at += 1;
        }
        self.peek_nth(at) == TokenKind::Struct
    }

    fn at_function(&self) -> bool {
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) {
            at += 1;
        }
        matches!(self.peek_nth(at), TokenKind::Fn | TokenKind::Prop)
    }

    /// The `///` comment, `@require` conditions, `@on` events and `@test` of the function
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
            effects: wheres.effects,
            listens: wheres.listens,
            test: wheres.test,
            stage: wheres.stage,
        }
    }
}

/// What's said above a function: see [`Parser::take_wheres`].
pub(crate) struct Attrs {
    pub doc: Option<String>,
    pub requires: Vec<Where>,
    pub ensures: Vec<Where>,
    pub effects: Vec<som_ast::Effect>,
    pub listens: Vec<Ident>,
    pub test: bool,
    pub stage: Option<Stage>,
}
