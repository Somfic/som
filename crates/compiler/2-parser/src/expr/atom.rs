use som_ast::{Expr, Id, Ident, Path, Span, Stmt, TypeExpr};
use som_base::message::code;
use som_base::{Fix, advice, msg, reason};
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::collected::Item;
use crate::Parser;
use crate::ty::primitive;

impl Parser<'_> {
    pub(super) fn parse_atom(&mut self) -> Option<Id<Expr>> {
        self.eat_foreign_f_string();
        let start = self.current_span();
        let expr = match self.peek() {
            TokenKind::Int => {
                let int = self.parse_int_literal();
                return Some(self.with_type_after(int, &start));
            }
            TokenKind::Float => {
                let value = self.peek_token().text.parse().unwrap_or(0.0);
                self.advance();
                return Some(self.with_type_after(Expr::Float(value), &start));
            }
            TokenKind::None => {
                self.advance();
                Expr::None
            }
            TokenKind::True | TokenKind::False => {
                let value = self.at(TokenKind::True);
                self.advance();
                Expr::Bool(value)
            }
            TokenKind::Text => {
                let token = self.peek_token().clone();
                self.advance();
                self.text_literal(&token)
            }
            TokenKind::CharLit => {
                let token = self.peek_token().clone();
                self.advance();
                self.char_literal(&token)
            }
            // `'ab'`: more than one character between single quotes, up to the next one on
            // the line, as a character literal is.
            TokenKind::SingleQuote => {
                let line = self.current_span().start.line;
                self.advance();
                while !self.at(TokenKind::Eof)
                    && !self.at(TokenKind::SingleQuote)
                    && self.current_span().start.line == line
                {
                    self.advance();
                }
                self.eat(TokenKind::SingleQuote);
                let span = self.span_from(&start);
                let written = span.get_text().to_string();
                let inner = written.trim_matches('\'');
                self.error_at(
                    span,
                    msg!["a character literal holds one character"],
                    advice(msg![
                        "for text, use double quotes: ",
                        code(format!("\"{inner}\""))
                    ]),
                );
                Expr::Char('\0')
            }
            TokenKind::OpenBracket => self.parse_array_literal()?,
            TokenKind::Return | TokenKind::Break | TokenKind::Continue => {
                self.parse_leave(&start)?
            }
            TokenKind::Builtin => self.parse_builtin_value(&start)?,
            // `fail value`: the function fails with `value`.
            TokenKind::Fail => {
                self.advance();
                Expr::Raise(self.parse_expr()?)
            }
            TokenKind::Dot => return self.parse_self_dot(),
            TokenKind::SelfValue => Expr::Var(Path {
                segments: vec![self.parse_self()],
                written: None,
            }),
            // `i32::parse(…)`: a built-in type's own function.
            kind if primitive(kind).is_some() && self.peek_nth(1) == TokenKind::DoubleColon => {
                self.parse_primitive_path()?
            }
            TokenKind::Ident | TokenKind::SelfType => return self.parse_name(&start),
            // `()`: the value of type `()`, as an empty block is.
            TokenKind::OpenParen if self.peek_nth(1) == TokenKind::CloseParen => {
                self.advance_by(2);
                Expr::Block {
                    stmts: Vec::new(),
                    value: None,
                }
            }
            // `(w: 640, h: 480)`: a tuple whose values have names.
            TokenKind::OpenParen
                if self.peek_nth(1) == TokenKind::Ident && self.peek_nth(2) == TokenKind::Colon =>
            {
                self.advance();
                let fields = self.bracketed(|p| {
                    p.parse_comma_list(TokenKind::CloseParen, |p| {
                        let name = p.parse_ident("a value's name")?;
                        p.expect(TokenKind::Colon, "`:` and the value")?;
                        Some((name, p.parse_expr()?))
                    })
                })?;
                self.expect(TokenKind::CloseParen, "a closing parenthesis for the tuple")?;
                self.check_tuple_len(fields.len(), &start)?;
                let (names, values): (Vec<_>, Vec<_>) = fields.into_iter().unzip();
                self.check_tuple_names(&names);
                let tuple = self.tuple_expr(values, &self.span_from(&start));
                let id = self.alloc_expr(tuple, &start);
                self.ast.tuple_names.insert(id, names);
                return Some(id);
            }
            TokenKind::OpenParen => {
                self.advance();
                let inner = self.bracketed(|p| p.list_item(|p| p.parse_expr()))?;
                // `(a, b)`: a tuple, as is `(a⏎ b)`. `(a)` is `a`.
                if self.at(TokenKind::CloseParen) || !self.list_continues(TokenKind::CloseParen) {
                    self.expect(TokenKind::CloseParen, "closing parenthesis")?;
                    let group = self.span_from(&start);
                    self.ast.parens.entry(inner).or_default().push(group);
                    return Some(inner);
                }
                let rest = self.bracketed(|p| p.parse_comma_list(TokenKind::CloseParen, |p| p.parse_expr()))?;
                self.expect(TokenKind::CloseParen, "a closing parenthesis for the tuple")?;
                let values: Vec<_> = std::iter::once(inner).chain(rest).collect();
                self.check_tuple_len(values.len(), &start)?;
                self.tuple_expr(values, &self.span_from(&start))
            }
            TokenKind::OpenBrace => return self.nested(|p| p.parse_block()),
            TokenKind::Match => return self.parse_match(),
            TokenKind::If => {
                let parts = self.parse_if_parts(true)?;
                return Some(self.if_expr(parts));
            }
            // `@if T == f32`: a type, compared with another.
            kind if self.ctx.settled && primitive(kind).is_some() => Expr::Type(self.parse_type()?),
            kind if primitive(kind).is_some() => return Some(self.type_for_value(kind, start)),
            _ => {
                self.error_missing("missing a value", "an expression");
                return Some(self.ast.exprs.alloc(Expr::Hole, start));
            }
        };
        Some(self.alloc_expr(expr, &start))
    }

    /// A number with the type it is right after it, `0usize`, `1.5f32`: the number converted
    /// to it, as `0 as usize` is. A hexadecimal number's digits take an `f32` as theirs.
    fn with_type_after(&mut self, number: Expr, start: &Span) -> Id<Expr> {
        let number = self.alloc_expr(number, start);
        let Some(suffix_ty) = primitive(self.peek()).filter(|p| p.int().is_some() || p.float().is_some())
        else {
            return number;
        };
        if self.spaced_before() {
            return number;
        }
        let suffix = self.current_span();
        self.advance();
        let ty = self.ast.types.alloc(TypeExpr::Primitive(suffix_ty), suffix.clone());
        if matches!(self.ast.exprs[number], Expr::Float(_)) && suffix_ty.int().is_some() {
            let written = self.ast.exprs.span(number).get_text().to_string();
            self.error_at(
                suffix,
                msg![code(written), " has a fraction: it can't be an integer"],
                advice("convert it with `as`, which drops the fraction"),
            );
        }
        let cast = self.alloc_expr(Expr::Cast { value: number, ty }, start);
        self.ast.typed_numbers.insert(cast);
        cast
    }

    fn parse_int_literal(&mut self) -> Expr {
        let start = self.current_span();
        let text = self.peek_token().text.clone();
        self.advance();
        // `0x` or `0b` alone: the digits are missing, not too many.
        if !text.chars().skip(2).any(|c| c.is_ascii_alphanumeric())
            && matches!(text.get(..2), Some("0x" | "0b"))
        {
            self.error_at(
                start,
                "missing the number's digits",
                msg![code(&text[..2]), " needs digits after it"],
            );
            return Expr::Hole;
        }
        match crate::int_value(&text).and_then(|n| i128::try_from(n).ok()) {
            Some(value) => Expr::Int(value),
            None => {
                self.error_at(
                    start,
                    "this number doesn't fit in 128 bits",
                    "",
                );
                Expr::Hole
            }
        }
    }

    /// A count written as an integer literal: an array's length, or how many copies.
    pub(crate) fn parse_count(&mut self, what: &str) -> Option<u128> {
        let span = self.current_span();
        if !self.at(TokenKind::Int) {
            self.error_expected(&[TokenKind::Int], what);
            return None;
        }
        let text = self.peek_token().text.clone();
        self.advance();
        let count = crate::int_value(&text);
        if count.is_none() {
            self.error_at(span, "this number doesn't fit in 128 bits", "");
        }
        count
    }

    /// `[a, b, c]` or `[value; count]`; `[a, for t in ts { b }, if c { d }]`, a list.
    fn parse_array_literal(&mut self) -> Option<Expr> {
        let open = self.current_span();
        self.advance();
        if self.eat(TokenKind::CloseBracket) {
            return Some(Expr::Array(Vec::new()));
        }
        let first = self.bracketed(|p| p.list_item(|p| p.parse_array_item()))?;
        if let Item::One(first) = first
            && self.at(TokenKind::Semicolon)
        {
            return self.parse_array_repeat(first);
        }
        let mut items = vec![first];
        while self.list_continues(TokenKind::CloseBracket) && !self.at(TokenKind::CloseBracket) {
            items.push(self.bracketed(|p| p.list_item(|p| p.parse_array_item()))?);
        }
        self.expect(
            TokenKind::CloseBracket,
            "a closing bracket after the elements",
        )?;
        Some(self.array_of(items, &open))
    }

    /// `[value; count]`, at the `;`.
    fn parse_array_repeat(&mut self, value: Id<Expr>) -> Option<Expr> {
        let mut separators = vec![self.current_span()];
        self.advance();
        let count = self.parse_length("how many copies")?;
        // `[1; 2; 3]`: elements separated as in another language.
        if self.at(TokenKind::Semicolon) {
            while self.at(TokenKind::Semicolon) {
                separators.push(self.current_span());
                self.advance();
                self.nested(|p| p.parse_expr())?;
            }
            let span = separators[0].clone();
            let fix = Fix {
                title: msg!["change each ", code(";"), " to ", code(",")],
                edits: (separators.into_iter()).map(|s| (s, ",".into())).collect(),
            };
            self.error(
                span,
                msg![
                    "items are separated with ",
                    code(","),
                    ", not ",
                    code(";")
                ],
                msg![
                    code("[value; count]"),
                    " is ",
                    code("count"),
                    " copies of one value"
                ],
                Some(fix),
            );
        }
        self.expect(TokenKind::CloseBracket, "a closing bracket")?;
        Some(Expr::ArrayRepeat { value, count })
    }

    /// `get(i) else return none`: leaving, where a value is expected. It's read as the block
    /// `{ return none; }`, which never ends with a value, so it fits anywhere.
    fn parse_leave(&mut self, start: &Span) -> Option<Expr> {
        let kind = self.peek();
        self.advance();
        let stmt = match kind {
            TokenKind::Return => Stmt::Return(match self.can_start_expr()
                && !self.at(TokenKind::If)
                && !self.on_new_line()
            {
                true => Some(self.parse_expr()?),
                false => None,
            }),
            TokenKind::Break => Stmt::Break(self.parse_loop_target()?),
            _ => Stmt::Continue(self.parse_loop_target()?),
        };
        self.reject_leave_guard(start);
        let stmt = self.ast.stmts.alloc(stmt, self.span_from(start));
        Some(Expr::Block {
            stmts: vec![stmt],
            value: None,
        })
    }

    /// `get(i) else return none if c`: already behind an `else`, a second condition on the
    /// way out reads badly, so it's reported and read past.
    fn reject_leave_guard(&mut self, start: &Span) {
        if !self.at(TokenKind::If) || self.on_new_line() {
            return;
        }
        self.advance();
        let _ = self.parse_condition();
        self.error_at(
            self.span_from(start),
            msg!["a jump after ", code("else"), " can't have its own ", code("if")],
            advice(msg![
                "write the condition out: ",
                code("if c { return x; }")
            ]),
        );
    }

    /// `@impossible` and `@builtin`, the built-ins that are values.
    fn parse_builtin_value(&mut self, start: &Span) -> Option<Expr> {
        let text = self.peek_token().text.clone();
        self.advance();
        match Builtin::from_name(&text) {
            Some(Builtin::Impossible) => Some(Expr::Impossible),
            Some(Builtin::Builtin) => Some(Expr::Builtin),
            // Written out by the `@for f in T` around it; anywhere else, there's no `f`.
            Some(Builtin::Name) => {
                self.error_at(
                    start.clone(),
                    msg![code("@name(f)"), " names a field of ", code("@for f in T")],
                    advice(msg!["use it inside ", code("@for f in T { … }")]),
                );
                if self.eat(TokenKind::OpenParen) {
                    self.parse_expr()?;
                    self.expect(TokenKind::CloseParen, "`)`")?;
                }
                Some(Expr::Hole)
            }
            _ => {
                self.error_unknown_builtin(start.clone(), &text);
                Some(Expr::Hole)
            }
        }
    }

    pub(crate) fn error_unknown_builtin(&mut self, span: Span, name: &str) {
        let known: Vec<&str> = (Builtin::ALL.iter())
            .filter(|b| b.doc().is_some())
            .map(|b| b.name())
            .collect();
        self.error_at(
            span,
            msg!["can't find built-in ", code(name.to_string())],
            reason(msg!["the built-ins are ", code(known.join(", "))]),
        );
    }

    /// `.x` and `.len()` are short for `self.x` and `self.len()`. The `self` they mean is at
    /// the dot, which is where an editor finds it while the name is typed.
    fn parse_self_dot(&mut self) -> Option<Id<Expr>> {
        let dot = self.current_span();
        // `@contract .register < 16` above `Set(register: u8, value: u8)`: the field, which the
        // fact's function takes.
        if self.ctx.variant_fact {
            self.advance();
            let name = self.parse_ident("a field name")?;
            let span = dot.merge(&name.span);
            let path = Path {
                segments: vec![name],
                written: None,
            };
            return Some(self.ast.exprs.alloc(Expr::Var(path), span));
        }
        if !self.ctx.impl_block {
            self.error_at(
                dot.clone(),
                msg![code(".name"), " is short for ", code("self.name")],
                msg![code("self"), " only exists in methods"],
            );
        }
        self.advance();
        let path = Path {
            segments: vec![Ident {
                name: som_lang::SELF_VALUE.into(),
                span: dot.clone(),
            }],
            written: None,
        };
        let receiver = self.ast.exprs.alloc(Expr::Var(path), dot.clone());
        // `.[i]` is short for `self[i]`: the index is read after it as after any value.
        if self.at(TokenKind::OpenBracket) {
            return Some(receiver);
        }
        let Some(name) = self.parse_ident("a field or method name") else {
            return Some(receiver);
        };
        // `.add<T>()`: type arguments, then the call, as after any receiver.
        let type_args = match self.at(TokenKind::LessThan)
            && (self.past_type_args(0)).is_some_and(|n| self.peek_nth(n) == TokenKind::OpenParen)
        {
            true => self.parse_type_args()?,
            false => Vec::new(),
        };
        let expr = self.member(receiver, name)?;
        let id = self.alloc_expr(expr, &dot);
        if !type_args.is_empty() {
            self.ast.method_type_args.insert(id, type_args);
        }
        Some(id)
    }

    fn parse_primitive_path(&mut self) -> Option<Expr> {
        let token = self.peek_token().clone();
        self.advance();
        let mut segments = vec![Ident {
            name: token.text.as_ref().into(),
            span: token.span.clone(),
        }];
        while self.eat(TokenKind::DoubleColon) {
            segments.push(self.parse_ident("a function name")?);
        }
        Some(Expr::Var(Path { segments, written: None }))
    }

    /// `foo(i32)`: a type where a value goes.
    fn type_for_value(&mut self, kind: TokenKind, start: Span) -> Id<Expr> {
        self.report(
            start.clone(),
            msg!["missing a value, found type ", code(kind.to_string())],
            "this is a type, where a value goes",
            None,
        );
        self.in_recovery = true;
        // Past it, so whatever reads a list of values goes on.
        self.advance();
        self.ast.exprs.alloc(Expr::Hole, start)
    }

    /// A name, or a path: a variable, a constructor, or a function called with its type
    /// arguments written out.
    fn parse_name(&mut self, start: &Span) -> Option<Id<Expr>> {
        if self.constructor_ahead() && !self.ctx.condition {
            return self.parse_constructor();
        }
        let mut path = self.parse_path("an identifier or constructor name")?;
        // `Alloc<i32>::with_capacity(10)`: the type's arguments, then its function's name.
        // Only when `::` follows the `>`, so a comparison stays one.
        let mut owner_args = Vec::new();
        if self.at(TokenKind::LessThan)
            && let Some(n) = self.past_type_args(0)
            && self.peek_nth(n) == TokenKind::DoubleColon
        {
            owner_args = self.parse_type_args()?;
            while self.eat(TokenKind::DoubleColon) {
                path.segments.push(self.parse_ident("a function name")?);
            }
        }
        // `null<i32>()`: type arguments, then the call. Only when `(` follows the `>`, so
        // `a < b` and `a < b > c` stay comparisons.
        let type_args = self.at(TokenKind::LessThan)
            && self
                .past_type_args(0)
                .is_some_and(|n| self.peek_nth(n) == TokenKind::OpenParen);
        let expr = if type_args || !owner_args.is_empty() {
            let type_args = match type_args {
                true => self.parse_type_args()?,
                false => Vec::new(),
            };
            // A type's arguments are only written to call one of its functions.
            let args = self.parse_args()?;
            Expr::Call {
                callee: path,
                owner_args,
                type_args,
                args,
            }
        } else {
            // `call<T>`, a generic function as a value: type arguments with nothing after them that
            // goes on an expression, so `a < b > c` stays a comparison.
            let value_args = self.at(TokenKind::LessThan)
                && self.past_type_args(0).is_some_and(|n| self.ends_value(n));
            let written = match value_args {
                true => self.parse_type_args()?,
                false => Vec::new(),
            };
            let id = self.alloc_expr(Expr::Var(path), start);
            if !written.is_empty() {
                self.ast.value_type_args.insert(id, written);
            }
            return Some(id);
        };
        Some(self.alloc_expr(expr, start))
    }

    /// Whether what's `n` tokens ahead ends a value: a `,`, a closing bracket, a `;` or the end of the
    /// file, or starts a line of its own.
    fn ends_value(&self, n: usize) -> bool {
        matches!(
            self.peek_nth(n),
            TokenKind::Comma
                | TokenKind::CloseParen
                | TokenKind::CloseBracket
                | TokenKind::CloseBrace
                | TokenKind::Semicolon
                | TokenKind::Eof
        ) || self.starts_line(n)
    }

    /// `Name { field: …`, `Name {}`, `module::Name { … }` or `Self { … }`; not `name { … }`.
    fn constructor_ahead(&self) -> bool {
        let mut n = 1;
        while self.peek_nth(n) == TokenKind::DoubleColon && self.peek_nth(n + 1) == TokenKind::Ident
        {
            n += 2;
        }
        // `Pair<i32> { … }`: type arguments before the brace.
        if self.peek_nth(n) == TokenKind::LessThan {
            n = self.past_type_args(n).unwrap_or(n);
        }
        // `Pair { a, b: 2 }`: `a` short for `a: a`. Only for a capitalised name, which a
        // struct's is: `for x in items { x }` is a loop.
        let capitalised = (n.checked_sub(1).and_then(|last| self.ident_ahead(last)))
            .is_some_and(|name| name.starts_with(|c: char| c.is_uppercase()));
        // Or on a line of its own, with the next field on the line below.
        let shorthand = capitalised
            && self.peek_nth(n + 1) == TokenKind::Ident
            && (matches!(
                self.peek_nth(n + 2),
                TokenKind::Comma | TokenKind::CloseBrace
            ) || (self.starts_line(n + 2)
                && (matches!(self.peek_nth(n + 2), TokenKind::Ident | TokenKind::DotDot)
                    || self.builtin_ahead(n + 2) == Some(som_lang::Builtin::For))));
        // `Point { ..origin }`: all of them from another.
        let all_from = capitalised && self.peek_nth(n + 1) == TokenKind::DotDot;
        // `T { @for f in T { f: …, } }`: each field, by going through the type it makes.
        // Or `(i, f) in T`, with each field's place.
        let within = match self.peek_nth(n + 2) {
            TokenKind::OpenParen => n + 7,
            _ => n + 3,
        };
        let reflected = self.builtin_ahead(n + 1) == Some(som_lang::Builtin::For)
            && self.peek_nth(within) == TokenKind::In
            && n.checked_sub(1)
                .and_then(|last| self.ident_ahead(last))
                .is_some_and(|name| self.ident_ahead(within + 1).is_some_and(|of| of == name));
        self.peek_nth(n) == TokenKind::OpenBrace
            && (self.peek_nth(n + 1) == TokenKind::CloseBrace
                || shorthand
                || all_from
                || reflected
                || (self.peek_nth(n + 1) == TokenKind::Ident
                    && self.peek_nth(n + 2) == TokenKind::Colon))
    }

    /// `Point { x: 1, y: 2 }`, `Pair<i32> { a: 1, b: 2 }`, or `Point { x, y }` of variables
    /// named like the fields. `Point { x: 1, ..origin }` takes the rest from `origin`.
    fn parse_constructor(&mut self) -> Option<Id<Expr>> {
        let start = self.current_span();
        let ty = self.parse_path("a constructor name")?;
        let args = self.parse_type_args()?;
        self.expect(TokenKind::OpenBrace, "constructor fields")?;
        let mut base = None;
        let mut reflected = Vec::new();
        let mut count = 0;
        let fields = self.parse_comma_list(TokenKind::CloseBrace, |p| {
            // `@for f in T { f: …, }`: written out once `T` is known, among the fields.
            if p.at_reflected_for() {
                reflected.push((count, p.parse_reflected_for()?));
                return Some(None);
            }
            count += 1;
            if base.is_some() {
                p.error_missing(
                    "missing `}`",
                    "`}`: `..` and what the rest is from come last",
                );
                return None;
            }
            if p.eat(TokenKind::DotDot) {
                base = Some(p.parse_expr()?);
                return Some(None);
            }
            let name = p.parse_ident("a constructor field name")?;
            let value = if p.eat(TokenKind::Colon) {
                p.parse_expr()?
            } else {
                let path = Path {
                    segments: vec![name.clone()],
                    written: None,
                };
                p.ast.exprs.alloc(Expr::Var(path), name.span.clone())
            };
            Some(Some((name, value)))
        })?;
        let fields = fields.into_iter().flatten().collect();
        self.expect(
            TokenKind::CloseBrace,
            "a closing brace after constructor fields",
        )?;
        let id = self.alloc_expr(
            Expr::Construct {
                ty,
                args,
                fields,
                base,
            },
            &start,
        );
        for (at, (names, of, leaves, body)) in reflected {
            let seen_only = self.ctx.seen_fields_of.contains(&of.name().name);
            self.ast.reflected.push(som_ast::Reflected {
                module: self.module,
                names,
                of,
                walk: leaves,
                seen_only,
                body,
                into: som_ast::ReflectedInto::Fields { expr: id, at },
            });
        }
        Some(id)
    }

    /// An argument: an expression, or `out name`.
    fn parse_arg(&mut self) -> Option<Id<Expr>> {
        if !self.at(TokenKind::Out) {
            return self.parse_expr();
        }
        let start = self.current_span();
        self.advance();
        let name = self.parse_ident("a name for the out variable")?;
        Some(self.alloc_expr(Expr::Out(name), &start))
    }

    /// `(a, b, c)`
    pub(crate) fn parse_args(&mut self) -> Option<Vec<Id<Expr>>> {
        self.expect(TokenKind::OpenParen, "a list of arguments")?;
        let args = self.bracketed(|p| p.parse_comma_list(TokenKind::CloseParen, |p| p.parse_arg()))?;
        // `free(alloc(10).` while typing: report the missing `)`, but keep the call and its
        // arguments, so an editor still knows them.
        if !self.eat(TokenKind::CloseParen) {
            self.error_expected(
                &[TokenKind::CloseParen],
                "a closing parenthesis after the arguments",
            );
        }
        Some(args)
    }

    /// `foo(..)` or `math::add(..)`, by name; or what an expression gives, `ops[0](..)`.
    pub(super) fn parse_call(&mut self, callee: Id<Expr>, start: &Span) -> Option<Id<Expr>> {
        // `Jump(address: 16)`: a variant made by its fields' names, as `Draw { x: 1 }` is.
        if let Expr::Var(path) = &self.ast.exprs[callee]
            && self.peek_nth(1) == TokenKind::Ident
            && self.peek_nth(2) == TokenKind::Colon
        {
            let path = path.clone();
            self.advance();
            let fields = self.parse_comma_list(TokenKind::CloseParen, |p| {
                let name = p.parse_ident("a field name")?;
                p.expect(TokenKind::Colon, "`:` and the field's value")?;
                Some((name, p.parse_expr()?))
            })?;
            self.expect(TokenKind::CloseParen, "a closing parenthesis after the fields")?;
            let expr = Expr::Construct {
                ty: path,
                args: Vec::new(),
                fields,
                base: None,
            };
            let span = self.span_from(start);
            self.ast.exprs.replace(callee, expr, span);
            self.ast.named_calls.insert(callee);
            return Some(callee);
        }
        let args = self.parse_args()?;
        let expr = match &self.ast.exprs[callee] {
            Expr::Var(path) => Expr::Call {
                callee: path.clone(),
                owner_args: Vec::new(),
                type_args: Vec::new(),
                args,
            },
            // `str(5)`: what isn't a value is already reported.
            Expr::Hole => Expr::Hole,
            _ => {
                let call = Expr::CallValue { callee, args };
                return Some(self.alloc_expr(call, start));
            }
        };
        // The callee node becomes the call, so no unreferenced node is left behind.
        let span = self.span_from(start);
        self.ast.exprs.replace(callee, expr, span);
        Some(callee)
    }

    /// How far ahead what's after the call at `n`, `@f(a, b)`, is.
    fn past_call(&self, mut n: usize) -> Option<usize> {
        let mut depth = 0usize;
        loop {
            match self.peek_nth(n) {
                TokenKind::OpenParen => depth += 1,
                TokenKind::CloseParen => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(n + 1);
                    }
                }
                TokenKind::Eof | TokenKind::OpenBrace | TokenKind::CloseBrace => return None,
                _ => {}
            }
            n += 1;
        }
    }

    /// How far ahead the `>` closing type arguments that open at `n` (a `<`) is, plus one;
    /// `None` if what's there can't be type arguments, as in `a < b`.
    pub(crate) fn past_type_args(&self, mut n: usize) -> Option<usize> {
        let mut depth = 0;
        // Inside an array type's brackets.
        let mut brackets = 0usize;
        loop {
            match self.peek_nth(n) {
                TokenKind::LessThan => depth += 1,
                TokenKind::OpenBracket => brackets += 1,
                TokenKind::CloseBracket => brackets = brackets.checked_sub(1)?,
                // `[T; @count(path)]`, or `f<@count(path)>`: a call that's all of an argument,
                // as it isn't in `a < @f(b) && c > (d)`.
                TokenKind::Builtin if self.at_comptime_call(n) => {
                    let first = matches!(
                        self.peek_nth(n.checked_sub(1)?),
                        TokenKind::LessThan | TokenKind::Comma
                    );
                    n = self.past_call(n)?;
                    let last = matches!(
                        self.peek_nth(n),
                        TokenKind::GreaterThan | TokenKind::Comma
                    );
                    if brackets == 0 && !(first && last) {
                        return None;
                    }
                    continue;
                }
                TokenKind::GreaterThan => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(n + 1);
                    }
                }
                // What a type can be made of.
                TokenKind::Ident
                | TokenKind::DoubleColon
                | TokenKind::Comma
                | TokenKind::Ampersand
                | TokenKind::AndAnd
                | TokenKind::Mut
                | TokenKind::Question
                | TokenKind::Semicolon
                | TokenKind::Int
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Plus
                | TokenKind::Star
                | TokenKind::SelfType
                | TokenKind::Primitive(_) => {}
                _ => return None,
            }
            n += 1;
        }
    }
}
