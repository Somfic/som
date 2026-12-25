use som_ast::{Arm, Expr, Id, Ident, Path, Pattern, PatternFields, Reflected, ReflectedInto};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::Parser;

pub(crate) const WILDCARD: &str = "_";

impl Parser<'_> {
    /// `match scrutinee { pattern => value, … }`.
    pub(crate) fn parse_match(&mut self) -> Option<Id<Expr>> {
        let start = self.current_span();
        self.expect(TokenKind::Match, "a match")?;
        let variant = std::mem::take(&mut self.variant);
        let scrutinee = self.parse_condition()?;
        let scrutinee = match variant {
            true => self.picks_variant(scrutinee),
            false => scrutinee,
        };
        self.expect(TokenKind::OpenBrace, "the match arms")?;
        let mut arms = Vec::new();
        // `@for (i, v) in Kind { v => i, }`: written out once `Kind` is known, before the arm
        // at the index each has.
        let mut reflected = Vec::new();
        self.nested(|p| {
            while !p.at(TokenKind::CloseBrace) && !p.at_eof() {
                if p.at_reflected_for() {
                    let start = p.current_span();
                    match p.parse_reflected_for() {
                        Some(found) => reflected.push((arms.len(), found)),
                        // Reported: an arm matching anything stands in, so nothing else is
                        // said of a `match` it leaves without arms.
                        None => {
                            let span = p.span_from(&start);
                            let pattern = p.ast.patterns.alloc(Pattern::Wildcard, span.clone());
                            let body = p.ast.exprs.alloc(Expr::Hole, span);
                            arms.push(Arm { pattern, body });
                        }
                    }
                    p.eat(TokenKind::Comma);
                    continue;
                }
                if p.at_builtin(Builtin::For) {
                    p.expand_for();
                    continue;
                }
                let arm = p.parse_arm()?;
                let more = p.arm_continues(&arm);
                arms.push(arm);
                if !more {
                    break;
                }
            }
            Some(())
        })?;
        self.expect(
            TokenKind::CloseBrace,
            "a closing brace after the match arms",
        )?;
        let id = self.alloc_expr(Expr::Match { scrutinee, arms }, &start);
        for (at, (names, of, leaves, body)) in reflected {
            let seen_only = self.ctx.seen_fields_of.contains(&of.name().name);
            self.ast.reflected.push(Reflected {
                module: self.module,
                names,
                of,
                walk: leaves,
                seen_only,
                body,
                into: ReflectedInto::Arms { expr: id, at },
            });
        }
        Some(id)
    }

    /// `pattern => value`.
    pub(crate) fn parse_arm(&mut self) -> Option<Arm> {
        let pattern = self.parse_pattern()?;
        // `x if x > 0 => …`: Rust's guard, which som doesn't have. Said once, and read past.
        if self.at(TokenKind::If) {
            let start = self.current_span();
            // To the arm's `=>`: read as an expression, `x == y => …` would be a closure.
            while !self.at_any(&[TokenKind::FatArrow, TokenKind::CloseBrace, TokenKind::Eof]) {
                match self.peek() {
                    TokenKind::OpenParen => {
                        self.skip_balanced(TokenKind::OpenParen, TokenKind::CloseParen)
                    }
                    TokenKind::OpenBracket => {
                        self.skip_balanced(TokenKind::OpenBracket, TokenKind::CloseBracket)
                    }
                    TokenKind::OpenBrace => {
                        self.skip_balanced(TokenKind::OpenBrace, TokenKind::CloseBrace)
                    }
                    _ => self.advance(),
                }
            }
            let span = self.span_from(&start);
            self.report(
                span,
                msg!["a ", code("match"), " arm can't have a guard"],
                msg![
                    "match it, then test it in the arm, `x => if x > 0 { … } else { … }`; \
                     or put the test first, in an ",
                    code("if"),
                    " around the ",
                    code("match")
                ],
                None,
            );
        }
        self.expect(TokenKind::FatArrow, "`=>` and the arm's value")?;
        let body = self.parse_expr()?;
        Some(Arm { pattern, body })
    }

    /// Past the `,` after `arm`, if there is one: whether another arm can follow. An arm whose
    /// value is a block, or the next on a line of its own, needs no comma.
    pub(crate) fn arm_continues(&mut self, arm: &Arm) -> bool {
        let ends_in_block = matches!(self.ast.exprs[arm.body], Expr::Block { .. });
        self.eat_comma(TokenKind::CloseBrace) || ends_in_block || self.on_new_line()
    }

    /// A pattern, or several with `|` between them, `"yes" | "y"`: what any of them matches.
    pub(crate) fn parse_pattern(&mut self) -> Option<Id<Pattern>> {
        let start = self.current_span();
        let first = self.parse_one_pattern()?;
        if !self.at(TokenKind::Pipe) {
            return Some(first);
        }
        let mut each = vec![first];
        while self.eat(TokenKind::Pipe) {
            each.push(self.parse_one_pattern()?);
        }
        // `(a | b) | c` is `a | b | c`.
        let each = (each.into_iter())
            .flat_map(|p| match &self.ast.patterns[p] {
                Pattern::Either(inner) => inner.clone(),
                _ => vec![p],
            })
            .collect();
        let span = self.span_from(&start);
        Some(self.ast.patterns.alloc(Pattern::Either(each), span))
    }

    /// `_`, `name`, `3`, `true`, `"yes"`, `none`, `Circle(r)`, `Rect { w, h }`,
    /// `Shape::Empty` or `fail e`.
    fn parse_one_pattern(&mut self) -> Option<Id<Pattern>> {
        let start = self.current_span();
        let pattern = match self.peek() {
            TokenKind::Int | TokenKind::Minus => self.parse_int_pattern()?,
            TokenKind::True | TokenKind::False => {
                let value = self.at(TokenKind::True);
                self.advance();
                Pattern::Bool(value)
            }
            TokenKind::Text => self.parse_text_pattern(),
            TokenKind::None => {
                self.advance();
                Pattern::None
            }
            // `fail e`, `fail ParseError::Empty`: what a `T!` failed with.
            TokenKind::Fail => {
                self.advance();
                Pattern::Failed(self.parse_one_pattern()?)
            }
            TokenKind::Mut => {
                self.advance();
                let name = self.parse_ident("a name to bind")?;
                Pattern::Binding {
                    name,
                    mutable: true,
                }
            }
            TokenKind::Ident => {
                let path = self.parse_path("a pattern")?;
                self.parse_path_pattern(path)?
            }
            // `(0, b)`, `(w: 0, ..)`: a tuple's values. `(p)` is `p`.
            TokenKind::OpenParen => return self.parse_tuple_pattern(&start),
            _ => {
                self.error_missing("expected a pattern", "a pattern");
                return None;
            }
        };
        let span = self.span_from(&start);
        Some(self.ast.patterns.alloc(pattern, span))
    }

    fn parse_int_pattern(&mut self) -> Option<Pattern> {
        let negative = self.eat(TokenKind::Minus);
        let span = self.current_span();
        let count = self.parse_count("a number")?;
        match i128::try_from(count) {
            Ok(n) => Some(Pattern::Int(if negative { -n } else { n })),
            Err(_) => {
                self.error_at(
                    span,
                    "integer literal is too large",
                    "this does not fit in 128 bits",
                );
                Some(Pattern::Wildcard)
            }
        }
    }

    /// `"yes"`: plain text. A value in it, `"{x}"`, isn't known until the program runs.
    fn parse_text_pattern(&mut self) -> Pattern {
        let token = self.peek_token().clone();
        self.advance();
        match self.text_literal(&token) {
            Expr::Str(text) => Pattern::Str(text),
            _ => {
                self.error_at(
                    token.span.clone(),
                    "a pattern's text can't hold values",
                    msg!["for a brace itself, write ", code("{{"), " or ", code("}}")],
                );
                Pattern::Wildcard
            }
        }
    }

    /// After a pattern's `path`: a variant and what it holds, `_`, or a name to bind.
    fn parse_path_pattern(&mut self, path: Path) -> Option<Pattern> {
        // `Jump(address: a, ..)`: by the fields' names, as `Draw { x, .. }` is.
        if self.at(TokenKind::OpenParen)
            && self.peek_nth(1) == TokenKind::Ident
            && self.peek_nth(2) == TokenKind::Colon
        {
            self.advance();
            let fields = self.parse_named_field_patterns(TokenKind::CloseParen)?;
            return Some(Pattern::Variant { path, fields });
        }
        if self.eat(TokenKind::OpenParen) {
            let fields = self.parse_comma_list(TokenKind::CloseParen, |p| p.parse_pattern())?;
            self.expect(TokenKind::CloseParen, "a closing parenthesis")?;
            return Some(Pattern::Variant {
                path,
                fields: PatternFields::Tuple(fields),
            });
        }
        if self.eat(TokenKind::OpenBrace) {
            let fields = self.parse_named_field_patterns(TokenKind::CloseBrace)?;
            return Some(Pattern::Variant { path, fields });
        }
        if path.segments.len() > 1 {
            return Some(Pattern::Variant {
                path,
                fields: PatternFields::Unit,
            });
        }
        if &*path.segments[0].name == WILDCARD {
            return Some(Pattern::Wildcard);
        }
        let name = path
            .segments
            .into_iter()
            .next()
            .expect("paths aren't empty");
        Some(Pattern::Binding {
            name,
            mutable: false,
        })
    }

    /// `w, h: height, .. }` after the `{` of a variant pattern, or the `(` of one whose values
    /// have names, to `close`. `w` is short for `w: w`.
    fn parse_named_field_patterns(&mut self, close: TokenKind) -> Option<PatternFields> {
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.at(close) && !self.at_eof() {
            if self.eat(TokenKind::DotDot) {
                rest = true;
                break;
            }
            let name: Ident = self.parse_ident("a field name")?;
            let pattern = if self.eat(TokenKind::Colon) {
                self.parse_pattern()?
            } else {
                let binding = Pattern::Binding {
                    name: name.clone(),
                    mutable: false,
                };
                self.ast.patterns.alloc(binding, name.span.clone())
            };
            fields.push((name, pattern));
            if !self.list_continues(close) {
                break;
            }
        }
        let closing = match close {
            TokenKind::CloseParen => "a closing parenthesis after the fields",
            _ => "a closing brace after the fields",
        };
        self.expect(close, closing)?;
        Some(PatternFields::Named { fields, rest })
    }
}
