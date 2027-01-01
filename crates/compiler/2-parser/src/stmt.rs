use som_ast::{Expr, Id, Stmt};
use som_base::message::code;
use som_base::{Fix, Span, advice, label, msg};
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::report::RecoveryLevel;
use crate::{Parser, StmtOrExpr};

/// Rust's optional with a value, as in `if let Some(x) = …`.
const RUST_SOME: &str = "Some";

impl Parser<'_> {
    /// A `///` above a statement documents nothing; above a `use` or `@const` in a block it
    /// says what that is.
    pub(crate) fn note_stray_doc_above_stmt(&mut self) {
        let declares = self.at(TokenKind::Use) || self.at(TokenKind::Builtin) && self.at_const(0);
        if !declares {
            self.note_stray_doc();
        }
    }

    pub(crate) fn parse_stmt_or_expr(&mut self) -> StmtOrExpr {
        // `pass`, `switch (x) { … }`: other languages' statements, reported and read past.
        let start = self.current_span();
        if self.foreign_statement().is_some() {
            let hole = self.ast.exprs.alloc(Expr::Hole, start.clone());
            return StmtOrExpr::Stmt(self.ast.stmts.alloc(Stmt::Expr(hole), start));
        }
        // `++x`: reported, and `x` read on.
        self.eat_foreign_prefix_step();
        let stmt = match self.peek() {
            TokenKind::Use => self.parse_block_use(),
            TokenKind::Let => self.parse_let(),
            TokenKind::Builtin if self.at_const(0) => self.parse_local_const(),
            TokenKind::Ident if self.foreign_let().is_some() || self.go_define() => {
                self.parse_let()
            }
            TokenKind::Loop => self.parse_loop(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            // `@for f in Point { … }`: written out once `Point` is known.
            TokenKind::Builtin if self.at_reflected_for() => self.parse_reflected_stmt(),
            _ if self.at_builtin(Builtin::For) => self.parse_settled_for(),
            _ if self.at_builtin(Builtin::If) => self.parse_settled_if(),
            _ if self.at_builtin(Builtin::Parallel) => self.parse_parallel_for(),
            _ if self.at_builtin(Builtin::Variant) => {
                self.eat_variant();
                return match self.peek() {
                    TokenKind::If => self.parse_if_stmt(),
                    TokenKind::Match => self.parse_braced_stmt(),
                    _ => self.parse_stmt_or_expr(),
                };
            }
            TokenKind::Break => self.parse_break(),
            TokenKind::Continue => self.parse_continue(),
            TokenKind::Return => self.parse_return(),
            TokenKind::If => return self.parse_if_stmt(),
            TokenKind::Match | TokenKind::OpenBrace => return self.parse_braced_stmt(),
            _ => return self.parse_expr_stmt(),
        };
        stmt.map_or(StmtOrExpr::Error, StmtOrExpr::Stmt)
    }

    fn ends_block(&self) -> bool {
        self.at(TokenKind::CloseBrace) || self.at_eof()
    }

    /// `use som::data;`, for the rest of the block.
    fn parse_block_use(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        let u = self.parse_use()?;
        self.ast.modules[self.module]
            .block_uses
            .push(u.path.clone());
        let span = self.span_from(&start);
        Some(self.ast.stmts.alloc(Stmt::Use(u), span))
    }

    /// An `if` ending a block, each branch ending in a value, gives that value.
    fn parse_if_stmt(&mut self) -> StmtOrExpr {
        let Some(parts) = self.parse_if_parts(false) else {
            return StmtOrExpr::Error;
        };
        if self.ends_block() && parts.gives_value() {
            return StmtOrExpr::Expr(self.if_expr(parts));
        }
        StmtOrExpr::Stmt(self.if_stmt(parts))
    }

    /// Like `if`, a `match` or block that starts a statement ends at its brace: no `;`
    /// needed.
    fn parse_braced_stmt(&mut self) -> StmtOrExpr {
        let expr = match self.peek() {
            TokenKind::Match => self.parse_match(),
            _ => self.parse_block(),
        };
        let Some(expr) = expr else {
            return StmtOrExpr::Error;
        };
        let ends_block = self.ends_block();
        if !self.eat_ending_semicolon(expr) && ends_block {
            return StmtOrExpr::Expr(expr);
        }
        StmtOrExpr::Stmt(self.expr_stmt(expr))
    }

    fn parse_expr_stmt(&mut self) -> StmtOrExpr {
        let start = self.pos;
        let Some(expr) = self.parse_expr() else {
            return StmtOrExpr::Error;
        };
        // A new line ends it only once something's been read: an expression that took nothing
        // (an error, `out`) is left to the block, which reads past it.
        let ended = self.pos > start && self.on_new_line() && !self.ends_block();
        if !self.eat_ending_semicolon(expr) && !ended {
            return StmtOrExpr::Expr(expr);
        }
        StmtOrExpr::Stmt(self.expr_stmt(expr))
    }

    /// An expression statement's `;`. Right before the block's `}` it's needed unless `expr`
    /// gives nothing anyway: without it, `{ hits.add(i, 1); }` gives what `add` does.
    fn eat_ending_semicolon(&mut self, expr: Id<Expr>) -> bool {
        let gives_nothing = matches!(self.ast.exprs[expr], Expr::Assign { .. });
        if self.at(TokenKind::Semicolon)
            && self.peek_nth(1) == TokenKind::CloseBrace
            && !gives_nothing
        {
            return self.eat(TokenKind::Semicolon);
        }
        self.eat_semicolon()
    }

    pub(crate) fn expr_stmt(&mut self, expr: Id<Expr>) -> Id<Stmt> {
        let span = self.ast.exprs.span(expr).clone();
        self.ast.stmts.alloc(Stmt::Expr(expr), span)
    }

    fn parse_local_const(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        let c = self.parse_const()?;
        Some(self.ast.stmts.alloc(Stmt::Const(c), self.span_from(&start)))
    }

    fn parse_let(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        // `name := value` (Go): reported, and read as the `let` it means.
        if self.go_define() {
            let name = self.eat_go_define()?;
            return self.parse_let_value(start, true, name, None);
        }
        // `const name`, `var name`: another language's `let`, reported and read as it.
        let mutable = match self.eat_foreign_let() {
            Some(mutable) => mutable || self.eat(TokenKind::Mut),
            None => {
                self.expect(TokenKind::Let, "a variable declaration")?;
                self.eat(TokenKind::Mut)
            }
        };
        // `let mutable total`: another language's `mut`.
        let mutable = self.eat_foreign_mut() || mutable;
        // `let Some(h) = hit() else { … };`: Rust's, reported.
        if self.ident_ahead(0) == Some(RUST_SOME) && self.peek_nth(1) == TokenKind::OpenParen {
            return self.let_else(start);
        }
        // `let (w, h) = (size.x, size.y);`: several at once.
        if self.at(TokenKind::OpenParen) || self.at(TokenKind::OpenBracket) {
            return self.parse_lets(start, mutable);
        }
        let name = self.parse_ident("a variable name")?;
        // `let add a b = a + b`: another language's function, not a variable.
        if self.at(TokenKind::Ident) {
            let mut params = Vec::new();
            let mut n = 0;
            while let Some(param) = self.ident_ahead(n) {
                params.push(param.to_string());
                n += 1;
            }
            if self.peek_nth(n) == TokenKind::Equals {
                self.advance_by(n + 1);
                let span = self.span_from(&start);
                let fixed = format!("fn {}({}) =", name.name, params.join(", "));
                self.error(
                    span.clone(),
                    msg!["som writes a function with ", code("fn")],
                    msg!["with parameters, this is a function, not a variable"],
                    Some(Fix::change_to(span, fixed)),
                );
                self.in_recovery = true;
                return None;
            }
        }
        let ty = if self.eat(TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Equals, "a variable value")?;
        self.parse_let_value(start, mutable, name, ty)
    }

    /// `let (a, mut b) = pair;`, at its `(`, or `let [x, y] = place`, at its `[`: a variable for each of a tuple's or
    /// an array's values, as many as it holds. `_` names none, and `(b, c)` takes one apart in turn. The tuple is worked
    /// out before any is named, so `let (a, b) = (b, a);` swaps them. The first `let` is given
    /// back; the rest follow it.
    fn parse_lets(&mut self, start: Span, all_mutable: bool) -> Option<Id<Stmt>> {
        let names = self.parse_let_names(all_mutable)?;
        self.expect(TokenKind::Equals, "what to take apart")?;
        let Some(value) = self.parse_expr() else {
            self.error_missing("missing a value", "an expression after `=`");
            return None;
        };
        if !self.eat_terminator() {
            self.error_expected(
                &[TokenKind::Semicolon],
                "a semicolon at the end of the variable declaration",
            );
        }
        let mut stmts = Vec::new();
        self.destructure(names, value, &self.span_from(&start), &mut stmts);
        let first = stmts.remove(0);
        self.following.extend(stmts);
        Some(first)
    }

    /// A `let`'s value and `;`, after its `=`.
    fn parse_let_value(
        &mut self,
        start: Span,
        mutable: bool,
        name: som_ast::Ident,
        ty: Option<Id<som_ast::TypeExpr>>,
    ) -> Option<Id<Stmt>> {
        let Some(value) = self.parse_expr() else {
            self.error_missing("missing a value", "an expression after `=`");
            return None;
        };
        // Without its `;` (still being typed), it's reported but kept: what's known about
        // it, like its type, stays available to an editor.
        if !self.eat_terminator() {
            self.error_expected(
                &[TokenKind::Semicolon],
                "a semicolon at the end of the variable declaration",
            );
        }

        let span = self.span_from(&start);
        Some(self.ast.stmts.alloc(
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
            },
            span,
        ))
    }

    fn parse_loop(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::Loop, "a loop statement")?;
        let body = self.parse_stmt_block("the loop body")?;
        let span = self.span_from(&start);
        Some(self.ast.stmts.alloc(Stmt::Loop { body }, span))
    }

    fn parse_break(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::Break, "a break statement")?;
        let target = self.parse_loop_target()?;
        let guard = self.parse_jump_guard()?;
        self.expect_terminator("a semicolon after break")?;
        Some(self.guarded_jump(Stmt::Break(target), guard, &start))
    }

    fn parse_return(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::Return, "a return statement")?;
        // `return if done;` guards a bare return; `return if a { 1 } else { 2 };` returns a value.
        let value = match self.at(TokenKind::Semicolon)
            || self.on_new_line()
            || self.ends_block()
            || self.at_bare_guard()
        {
            true => None,
            false => Some(self.parse_expr()?),
        };
        let guard = self.parse_jump_guard()?;
        // Without its `;` (still being typed), it's reported but kept, like a `let`: an editor
        // still knows what's returned, `self.` while typing a field.
        if !self.eat_terminator() {
            self.error_expected(&[TokenKind::Semicolon], "a semicolon after return");
        }
        Some(self.guarded_jump(Stmt::Return(value), guard, &start))
    }

    fn parse_continue(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::Continue, "a continue statement")?;
        let target = self.parse_loop_target()?;
        let guard = self.parse_jump_guard()?;
        self.expect_terminator("a semicolon after continue")?;
        Some(self.guarded_jump(Stmt::Continue(target), guard, &start))
    }

    /// The `if n < 3` in `return 0 if n < 3;`, on the jump's own line: an `if` starting the
    /// next line is a statement after a forgotten `;`.
    fn parse_jump_guard(&mut self) -> Option<Option<Id<Expr>>> {
        if !self.at(TokenKind::If) || self.on_new_line() {
            return Some(None);
        }
        self.advance();
        Some(Some(self.parse_condition()?))
    }

    /// Whether the `if` after a `return` is its guard, `return if done;`, rather than an `if`
    /// giving its value, `return if c 1 else 2;`: the guard reaches its `;` before any `{` of a
    /// body or `else`.
    fn at_bare_guard(&self) -> bool {
        if !self.at(TokenKind::If) || self.on_new_line() {
            return false;
        }
        let mut depth = 0usize;
        let line = self.current_span().start.line;
        for n in 1.. {
            if depth == 0 && self.span_ahead(n).start.line > line {
                return true;
            }
            match self.peek_nth(n) {
                TokenKind::OpenParen | TokenKind::OpenBracket => depth += 1,
                TokenKind::CloseParen | TokenKind::CloseBracket => {
                    depth = depth.saturating_sub(1)
                }
                TokenKind::OpenBrace | TokenKind::Else if depth == 0 => return false,
                TokenKind::Semicolon if depth == 0 => return true,
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// `jump`, run only when `guard` holds: `if guard { jump; }`.
    fn guarded_jump(&mut self, jump: Stmt, guard: Option<Id<Expr>>, start: &Span) -> Id<Stmt> {
        let span = self.span_from(start);
        let jump = self.ast.stmts.alloc(jump, span.clone());
        let Some(condition) = guard else {
            return jump;
        };
        self.ast.stmts.alloc(
            Stmt::If {
                condition,
                then: vec![jump],
                otherwise: None,
            },
            span,
        )
    }

    /// The `x` in `break x;` or `continue x;`: which `for` loop, by its variable.
    pub(crate) fn parse_loop_target(&mut self) -> Option<Option<som_ast::Ident>> {
        if !self.at(TokenKind::Ident) || self.on_new_line() {
            return Some(None);
        }
        Some(Some(self.parse_ident("which loop")?))
    }

    fn parse_while(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::While, "a while statement")?;
        let condition = self.parse_condition()?;
        let body = self.parse_stmt_block("the while body")?;
        let span = self.span_from(&start);
        Some(self.ast.stmts.alloc(Stmt::While { condition, body }, span))
    }

    pub(crate) fn parse_for(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.expect(TokenKind::For, "a for loop")?;
        // `for (a, b) in pairs`, `for (a, b), i in pairs`: each value a tuple, taken apart.
        if self.at(TokenKind::OpenBracket) || self.at(TokenKind::OpenParen) && self.in_after_parens() {
            return self.parse_tuple_for(start);
        }
        // `for (int i = 0; i < n; i++)`: C's loop, reported and read as the range it counts.
        if self.at(TokenKind::OpenParen) {
            let (name, iterable) = self.c_for()?;
            return self.parse_for_body(start, false, name, iterable);
        }
        let mutable = self.eat(TokenKind::Mut);
        let name = self.parse_ident("a name for each value")?;
        // `for x, i in xs`: each value and its place.
        if self.eat(TokenKind::Comma) {
            let index = self.parse_ident("a name for each value's place")?;
            self.expect(TokenKind::In, "`in` and what to loop over")?;
            let iterable = self.parse_condition()?;
            let looped = self.parse_for_body(start.clone(), mutable, name, iterable)?;
            return Some(self.with_places(start, looped, index));
        }
        // `for i = 1, n do`: Lua's, likewise.
        if self.at(TokenKind::Equals) {
            let iterable = self.lua_for(&name)?;
            return self.parse_for_body(start, mutable, name, iterable);
        }
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        let iterable = self.parse_condition()?;
        self.parse_for_body(start, mutable, name, iterable)
    }

    /// Whether the parentheses starting here are followed by `in`, or by a name for the place:
    /// `(a, b) in` or `(a, b), i in`, not C's `(int i = 0; …)`.
    fn in_after_parens(&self) -> bool {
        let mut depth = 0usize;
        for n in 0.. {
            match self.peek_nth(n) {
                TokenKind::OpenParen => depth += 1,
                TokenKind::CloseParen if depth == 1 => {
                    return matches!(self.peek_nth(n + 1), TokenKind::In | TokenKind::Comma);
                }
                TokenKind::CloseParen => depth -= 1,
                TokenKind::Eof | TokenKind::OpenBrace | TokenKind::Semicolon => return false,
                _ => {}
            }
        }
        false
    }

    /// `for (a, b) in pairs { … }`: the loop over `pairs` with each value in a variable no code
    /// can name, taken apart into `a` and `b` first thing in the body, as `let (a, b) = …` is.
    /// `for (a, b), i in pairs { … }`: with each value's place too.
    fn parse_tuple_for(&mut self, start: Span) -> Option<Id<Stmt>> {
        let names = self.parse_let_names(false)?;
        let at = self.span_from(&start);
        let index = match self.eat(TokenKind::Comma) {
            true => Some(self.parse_ident("a name for each value's place")?),
            false => None,
        };
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        let iterable = self.parse_condition()?;
        let hidden = som_ast::Ident {
            name: " each".into(),
            span: at.clone(),
        };
        let value = som_ast::Expr::Var(som_ast::Path {
            segments: vec![hidden.clone()],
            written: None,
        });
        let value = self.ast.exprs.alloc(value, at.clone());
        let mut lets = Vec::new();
        self.destructure(names, value, &at, &mut lets);
        let looped = self.parse_for_body_after(start.clone(), false, hidden, iterable, lets)?;
        match index {
            Some(index) => Some(self.with_places(start, looped, index)),
            None => Some(looped),
        }
    }

    /// `for x, i in xs { … }`, which started at `start`: the loop over `xs`, `looped`, with `i`
    /// each value's place, a `usize` from 0. Written as a count kept beside the loop, read and
    /// moved on first thing each time round, so a `continue` doesn't skip it:
    /// `{ let mut count: usize = 0; for x in xs { let i = count; count = count + 1; … } }`.
    fn with_places(&mut self, start: Span, looped: Id<Stmt>, index: som_ast::Ident) -> Id<Stmt> {
        let span = self.span_from(&start);
        // A keyword, which no program can write as a name, so it's never mistaken for one of its
        // own; and a name in C as it's written.
        let count = som_ast::Ident {
            name: "loop".into(),
            span: index.span.clone(),
        };
        let var = |p: &mut Self| {
            let path = som_ast::Path {
                segments: vec![count.clone()],
                written: None,
            };
            p.ast.exprs.alloc(Expr::Var(path), index.span.clone())
        };
        let usize = self.ast.types.alloc(
            som_ast::TypeExpr::Primitive(som_lang::Primitive::USize),
            index.span.clone(),
        );
        let zero = self.ast.exprs.alloc(Expr::Int(0), index.span.clone());
        let start_count = self.ast.stmts.alloc(
            Stmt::Let {
                name: count.clone(),
                mutable: true,
                ty: Some(usize),
                value: zero,
            },
            index.span.clone(),
        );
        let read = var(self);
        let take = self.ast.stmts.alloc(
            Stmt::Let {
                name: index.clone(),
                mutable: false,
                ty: None,
                value: read,
            },
            index.span.clone(),
        );
        let (target, before) = (var(self), var(self));
        let one = self.ast.exprs.alloc(Expr::Int(1), index.span.clone());
        let next = self.ast.exprs.alloc(
            Expr::Binary {
                op: som_ast::BinOp::Add,
                lhs: before,
                rhs: one,
            },
            index.span.clone(),
        );
        let assign = self.ast.exprs.alloc(
            Expr::Assign {
                target,
                value: next,
            },
            index.span.clone(),
        );
        let move_on = self.ast.stmts.alloc(Stmt::Expr(assign), index.span.clone());
        if let Stmt::For { body, .. } = self.ast.stmts.get_mut(looped) {
            body.splice(0..0, [take, move_on]);
        }
        let block = self.ast.exprs.alloc(
            Expr::Block {
                stmts: vec![start_count, looped],
                value: None,
            },
            span.clone(),
        );
        self.ast.stmts.alloc(Stmt::Expr(block), span)
    }

    /// `@for f in Point { … }` among statements: a statement standing for it, which the
    /// copies of its body replace once `Point` is known.
    fn parse_reflected_stmt(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        let found = self.parse_reflected_for();
        let span = self.span_from(&start);
        let hole = self.ast.exprs.alloc(Expr::Hole, span.clone());
        let stmt = self.ast.stmts.alloc(Stmt::Expr(hole), span);
        if let Some((names, of, leaves, body)) = found {
            let seen_only = self.ctx.seen_fields_of.contains(&of.name().name);
            self.ast.reflected.push(som_ast::Reflected {
                module: self.module,
                names,
                of,
                walk: leaves,
                seen_only,
                body,
                into: som_ast::ReflectedInto::Stmts { stmt },
            });
        }
        Some(stmt)
    }

    /// `@for i in 0..4 { … }`: a `for` copied once for each value, while compiling.
    fn parse_settled_for(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.advance();
        let mutable = self.eat(TokenKind::Mut);
        let name = self.parse_ident("a name for each value")?;
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        let iterable = self.parse_condition()?;
        let id = self.parse_for_body(start, mutable, name, iterable)?;
        self.ast.settled.insert(id);
        Some(id)
    }

    /// `@if DEBUG { … } else { … }`: only the branch the condition picks, chosen while
    /// compiling. `else @if` goes on choosing.
    fn parse_settled_if(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.advance();
        let condition = self.parse_settled_condition()?;
        let then = self.parse_stmt_block("the @if body")?;
        let otherwise = match self.eat(TokenKind::Else) {
            true if self.at_builtin(Builtin::If) => Some(vec![self.parse_settled_if()?]),
            true => Some(self.parse_stmt_block("the else body")?),
            false => None,
        };
        let span = self.span_from(&start);
        let id = self.ast.stmts.alloc(
            Stmt::If {
                condition,
                then,
                otherwise,
            },
            span,
        );
        self.ast.settled.insert(id);
        Some(id)
    }

    pub(crate) fn parse_for_body(
        &mut self,
        start: Span,
        mutable: bool,
        name: som_ast::Ident,
        iterable: Id<Expr>,
    ) -> Option<Id<Stmt>> {
        self.parse_for_body_after(start, mutable, name, iterable, Vec::new())
    }

    /// The body, with `first` before it and before its guard.
    fn parse_for_body_after(
        &mut self,
        start: Span,
        mutable: bool,
        name: som_ast::Ident,
        iterable: Id<Expr>,
        first: Vec<Id<Stmt>>,
    ) -> Option<Id<Stmt>> {
        let guard = match self.eat(TokenKind::If) {
            true => Some(self.parse_condition()?),
            false => None,
        };
        // `for line in file` with its body not written yet: reported, and kept as a loop with
        // none, so what it loops over is still checked and `file.` can be completed.
        let from = self.pos;
        let mut body = match self.parse_stmt_block("the for body") {
            Some(body) => body,
            None if self.pos == from => Vec::new(),
            None => return None,
        };
        if let Some(guard) = guard {
            self.reject_guarded_else();
            body.insert(0, self.skip_unless(guard));
        }
        body.splice(0..0, first);
        let span = self.span_from(&start);
        Some(self.ast.stmts.alloc(
            Stmt::For {
                name,
                mutable,
                iterable,
                body,
            },
            span,
        ))
    }

    /// `if guard {} else { continue; }`: a `for x in xs if guard` loop's first statement. Empty
    /// `then` rather than a negated guard, so an optional guard is checked as `if` checks it.
    fn skip_unless(&mut self, guard: Id<Expr>) -> Id<Stmt> {
        let span = self.ast.exprs.span(guard).clone();
        let skip = self.ast.stmts.alloc(Stmt::Continue(None), span.clone());
        self.ast.stmts.alloc(
            Stmt::If {
                condition: guard,
                then: Vec::new(),
                otherwise: Some(vec![skip]),
            },
            span,
        )
    }

    /// `for x in xs if c { … } else { … }`: whether the `else` runs for the skipped values or
    /// for an empty loop is a guess either way, so neither is read.
    fn reject_guarded_else(&mut self) {
        let start = self.current_span();
        if !self.eat(TokenKind::Else) {
            return;
        }
        let _ = self.parse_stmt_block("the else body");
        self.error_at(
            self.span_from(&start),
            msg!["a ", code("for … if"), " loop has no ", code("else")],
            advice(msg![
                "for the values it skips, put an ",
                code("if … else"),
                " inside the loop instead"
            ]),
        );
    }

    /// `if condition { … } else …`, before it's known whether it's a statement or gives a
    /// value. Where a value is expected (`value`), a branch without braces is one.
    pub(crate) fn parse_if_parts(&mut self, value: bool) -> Option<IfParts> {
        let start = self.current_span();
        self.expect(TokenKind::If, "an if")?;
        self.parse_if_rest(start, value)
    }

    /// An `if` after its `if` (or another language's `elif`), which started at `start`.
    fn parse_if_rest(&mut self, start: Span, value: bool) -> Option<IfParts> {
        let variant = std::mem::take(&mut self.variant);
        let condition = match self.at(TokenKind::Let) {
            true => self.if_let(&start)?,
            false => self.parse_condition()?,
        };
        let condition = match variant {
            true => self.picks_variant(condition),
            false => condition,
        };
        let errors = self.errors.len();
        let then = self.parse_branch("the if body", value, Some(condition))?;
        // No branch, the condition having read on through the `else`: said already.
        let taken = then.stmts.is_empty()
            && then.value.is_some_and(|v| matches!(self.ast.exprs[v], Expr::Hole))
            && self.errors.len() > errors;
        let otherwise = if taken && !self.at(TokenKind::Else) {
            let at = self.current_span();
            let hole = self.ast.exprs.alloc(Expr::Hole, at.clone());
            Some(Else::Block(BlockParts::value(hole, at)))
        // `elif c`, `elseif c`: another language's `else if`, reported and read as it.
        } else if self.eat_foreign_else_if() {
            Some(Else::If(Box::new(
                self.parse_if_rest(self.previous_span(), value)?,
            )))
        } else if !self.eat(TokenKind::Else) {
            None
        } else if self.at(TokenKind::If) {
            self.variant = variant;
            Some(Else::If(Box::new(self.parse_if_parts(value)?)))
        } else if self.eat_foreign_else_if() {
            Some(Else::If(Box::new(
                self.parse_if_rest(self.previous_span(), value)?,
            )))
        } else {
            Some(Else::Block(self.parse_branch("the else body", value, None)?))
        };
        Some(IfParts {
            condition,
            then,
            otherwise,
            span: self.span_from(&start),
        })
    }

    /// `if let t = f() { … }` or `if let Some(t) = f()`, at the `let`: Rust's, reported, with
    /// the fix of checking the optional itself, `let t = f();` then `if t { … }`. Read as
    /// `if f()`, to go on.
    fn if_let(&mut self, start: &Span) -> Option<Id<Expr>> {
        self.advance();
        let name = self.bound_name()?;
        self.expect(TokenKind::Equals, "`=` and the optional")?;
        let value = self.parse_condition()?;
        let span = start.merge(self.ast.exprs.span(value));
        let value_text = self.ast.exprs.span(value).get_text().to_string();
        let n = &name.name;
        let fix = line_indent(start).map(|indent| {
            let fixed = format!("let {n} = {value_text};\n{indent}if {n}");
            Fix::replace(
                msg!["check the optional itself: ", code(format!("if {n}"))],
                span.clone(),
                fixed,
            )
        });
        self.error(
            span,
            msg!["som has no ", code("if let")],
            msg![
                "an optional in a variable is its own check: inside ",
                code(format!("if {n} {{ … }}")),
                ", ",
                code(n.to_string()),
                " is the value it holds"
            ],
            fix,
        );
        Some(value)
    }

    /// `let Some(h) = hit() else { return; };`, at `Some`: Rust's, reported, with the fix of
    /// `let h = hit();` then `if !h { return; }`, after which `h` is the value.
    fn let_else(&mut self, start: Span) -> Option<Id<Stmt>> {
        let name = self.bound_name()?;
        self.expect(TokenKind::Equals, "`=` and the optional")?;
        // `hit() else { … }` reads as a fallback.
        let value = self.parse_expr()?;
        let end = self.current_span();
        self.expect_terminator("a semicolon after the `else` block")?;
        let span = self.span_from(&start);
        let n = &name.name;
        let fix = match &self.ast.exprs[value] {
            Expr::Fallback { optional, fallback } => line_indent(&start).map(|indent| {
                let optional = self.ast.exprs.span(*optional).get_text().to_string();
                let block = self.ast.exprs.span(*fallback);
                let before =
                    Span::from_range(start.start_offset..block.start_offset, start.source.clone());
                let mut fix = Fix::replace(
                    msg!["check the optional itself: ", code(format!("if !{n}"))],
                    before,
                    format!("let {n} = {optional};\n{indent}if !{n} "),
                );
                fix.edits.push((end.clone(), String::new()));
                fix
            }),
            _ => None,
        };
        self.error(
            span,
            msg!["som has no ", code("let … else")],
            msg![
                "an optional in a variable is its own check: after ",
                code(format!("if !{n} {{ return …; }}")),
                ", ",
                code(n.to_string()),
                " is the value it holds"
            ],
            fix,
        );
        None
    }

    /// `t` or `Some(t)`: the name Rust's `if let` and `let … else` bind.
    fn bound_name(&mut self) -> Option<som_ast::Ident> {
        if self.ident_ahead(0) == Some(RUST_SOME) && self.peek_nth(1) == TokenKind::OpenParen {
            self.advance_by(2);
            let name = self.parse_ident("a name for the value")?;
            self.expect(TokenKind::CloseParen, "`)` after the name")?;
            return Some(name);
        }
        self.parse_ident("a name for the value")
    }

    /// An `if` as a statement: values its branches end in are statements too.
    pub(crate) fn if_stmt(&mut self, parts: IfParts) -> Id<Stmt> {
        let then = self.block_stmts(parts.then);
        let otherwise = parts.otherwise.map(|o| match o {
            Else::Block(block) => self.block_stmts(block),
            Else::If(inner) => vec![self.if_stmt(*inner)],
        });
        self.ast.stmts.alloc(
            Stmt::If {
                condition: parts.condition,
                then,
                otherwise,
            },
            parts.span,
        )
    }

    /// An `if` that gives a value: `then if condition else otherwise`, with blocks.
    pub(crate) fn if_expr(&mut self, parts: IfParts) -> Id<Expr> {
        let then = self.branch_expr(parts.then);
        let otherwise = match parts.otherwise {
            Some(Else::Block(block)) => self.branch_expr(block),
            Some(Else::If(inner)) => self.if_expr(*inner),
            None => {
                let end = parts.span.after();
                self.error_at(
                    end.clone(),
                    "an `if` that gives a value needs an `else`",
                    "the value when the condition is false goes here",
                );
                self.ast.exprs.alloc(Expr::Hole, end)
            }
        };
        self.ast.exprs.alloc(
            Expr::Conditional {
                condition: parts.condition,
                then,
                otherwise,
            },
            parts.span,
        )
    }

    fn block_stmts(&mut self, block: BlockParts) -> Vec<Id<Stmt>> {
        let mut stmts = block.stmts;
        if let Some(value) = block.value {
            let stmt = self.expr_stmt(value);
            self.ast.unterminated.insert(stmt);
            stmts.push(stmt);
        }
        stmts
    }

    /// An `if`'s branch as its value: a bare one is the value itself.
    fn branch_expr(&mut self, block: BlockParts) -> Id<Expr> {
        match (block.bare, block.value) {
            (true, Some(value)) => value,
            _ => self.block_expr(block),
        }
    }

    pub(crate) fn block_expr(&mut self, block: BlockParts) -> Id<Expr> {
        let expr = Expr::Block {
            stmts: block.stmts,
            value: block.value,
        };
        self.ast.exprs.alloc(expr, block.span)
    }

    /// After an expression missing its `;` (reported already), whether to go on parsing the
    /// statements after it, keeping it as one: so `a.` while typing, with more below, is still
    /// there for an editor, and so is what follows. Only if the expression got somewhere since
    /// `before`, so parsing can't get stuck.
    pub(crate) fn keep_unterminated(
        &mut self,
        expr: Id<Expr>,
        before: usize,
        stmts: &mut Vec<Id<Stmt>>,
    ) -> bool {
        if self.pos == before {
            return false;
        }
        let stmt = self.expr_stmt(expr);
        stmts.push(stmt);
        true
    }

    /// A trailing expression becomes an expression statement.
    fn parse_stmt_block(&mut self, what: &str) -> Option<Vec<Id<Stmt>>> {
        let block = self.parse_block_parts(what)?;
        Some(self.block_stmts(block))
    }

    /// An `if`'s or `else`'s body: a block, or without braces one statement,
    /// `if n == 0 return 1;`, or a value, `if signed 1 else 0`. Where a value is expected
    /// (`value`), it's always a value; at the start of a statement, it's one when an `else` or
    /// the block's end follows it.
    fn parse_branch(
        &mut self,
        what: &str,
        value: bool,
        condition: Option<Id<Expr>>,
    ) -> Option<BlockParts> {
        if self.at(TokenKind::OpenBrace) {
            return self.parse_block_parts(what);
        }
        // `then … end`, Python's `:`: another language's body, reported.
        if let Some(parts) = self.foreign_body() {
            return Some(parts);
        }
        if !self.can_start_expr()
            && let Some(condition) = condition
        {
            // Reported once: the branch is a hole, so what follows reads on as it is.
            self.branch_taken_by_condition(condition);
            let at = self.current_span();
            let hole = self.ast.exprs.alloc(Expr::Hole, at.clone());
            return Some(match value {
                true => BlockParts::value(hole, at),
                false => BlockParts::new(Vec::new(), at),
            });
        }
        let start = self.current_span();
        if value {
            let expr = self.with_flag(|c| &mut c.branch, true, |p| p.parse_expr())?;
            return Some(BlockParts::value(expr, self.span_from(&start)));
        }
        match self.with_flag(|c| &mut c.branch, true, |p| p.parse_stmt_or_expr()) {
            StmtOrExpr::Stmt(stmt) => {
                let mut stmts = vec![stmt];
                stmts.append(&mut self.following);
                Some(BlockParts::new(stmts, self.span_from(&start)))
            }
            StmtOrExpr::Expr(expr) if self.at(TokenKind::Else) || self.ends_block() => {
                Some(BlockParts::value(expr, self.span_from(&start)))
            }
            StmtOrExpr::Expr(_) => {
                self.error_missing("missing `;` after the if's statement", "a semicolon");
                None
            }
            StmtOrExpr::Error => None,
        }
    }

    /// `if n - 1 else 2`: the condition read on into what was meant as the branch, and
    /// nothing is left for it.
    fn branch_taken_by_condition(&mut self, condition: Id<Expr>) {
        let read = self.ast.exprs.span(condition).clone();
        let text = read.get_text().to_string();
        self.error_at(
            read,
            msg!["this ", code("if"), " has no branch"],
            label(msg![
                "all of ",
                code(text),
                " is read as its condition"
            ]).advice(msg![
                "set the branch apart with a space, ",
                code("if c (x) else y"),
                " or ",
                code("if c -1 else 1"),
                ", or put it in braces, ",
                code("if c { x } else y")
            ]),
        );
    }

    /// `{ stmt; stmt; value }`: the statements, and the value it ends with if it does.
    pub(crate) fn parse_block_parts(&mut self, what: &str) -> Option<BlockParts> {
        self.nested(|p| p.parse_block_parts_inside(what))
    }

    fn parse_block_parts_inside(&mut self, what: &str) -> Option<BlockParts> {
        // `then … end`, Python's `:`: a body as another language writes it.
        if !self.at(TokenKind::OpenBrace)
            && let Some(parts) = self.foreign_body()
        {
            return Some(parts);
        }
        let start = self.current_span();
        self.expect(TokenKind::OpenBrace, format!("an opening brace for {what}"))?;

        let mut stmts = Vec::new();
        let mut value = None;
        while !self.at(TokenKind::CloseBrace) && !self.at_eof() {
            let before = self.pos;
            self.note_stray_doc_above_stmt();
            match self.parse_stmt_or_expr() {
                StmtOrExpr::Stmt(stmt) => {
                    stmts.push(stmt);
                    stmts.append(&mut self.following);
                }
                StmtOrExpr::Expr(expr) if self.at(TokenKind::CloseBrace) => value = Some(expr),
                StmtOrExpr::Expr(expr) => {
                    self.error_missing("missing `;` or `}`", "a semicolon or closing brace");
                    if !self.keep_unterminated(expr, before, &mut stmts) {
                        break;
                    }
                }
                StmtOrExpr::Error => self.recover(RecoveryLevel::Statement),
            }
        }
        // `/// …` with only the `}` after it.
        self.note_stray_doc();

        // Unclosed at the end of the file, as while it's being typed, the block keeps what's in
        // it: `fn main() {` with no `}` yet still declares its variables.
        if self
            .expect(TokenKind::CloseBrace, format!("a closing brace for {what}"))
            .is_none()
            && !self.at_eof()
        {
            return None;
        }
        Some(BlockParts {
            stmts,
            value,
            span: self.span_from(&start),
            bare: false,
        })
    }
}

pub(crate) struct BlockParts {
    stmts: Vec<Id<Stmt>>,
    value: Option<Id<Expr>>,
    span: Span,
    /// Written without braces, `1` in `if signed 1 else 0`: the value, with no block around it.
    bare: bool,
}

impl BlockParts {
    pub(crate) fn new(stmts: Vec<Id<Stmt>>, span: Span) -> Self {
        BlockParts {
            stmts,
            value: None,
            span,
            bare: false,
        }
    }

    /// A branch that's only a value, `1` in `if signed 1 else 0`.
    fn value(value: Id<Expr>, span: Span) -> Self {
        BlockParts {
            stmts: Vec::new(),
            value: Some(value),
            span,
            bare: true,
        }
    }
}

/// An `if`, parsed before it's known whether it's a statement or gives a value.
pub(crate) struct IfParts {
    condition: Id<Expr>,
    then: BlockParts,
    otherwise: Option<Else>,
    span: Span,
}

enum Else {
    Block(BlockParts),
    If(Box<IfParts>),
}

impl IfParts {
    /// Whether every branch ends in a value, and there's an `else`.
    pub(crate) fn gives_value(&self) -> bool {
        self.then.value.is_some()
            && match &self.otherwise {
                Some(Else::Block(block)) => block.value.is_some(),
                Some(Else::If(inner)) => inner.gives_value(),
                None => false,
            }
    }
}

/// The indentation of the line `at` starts, if nothing else is before it there.
fn line_indent(at: &Span) -> Option<String> {
    let source = at.source.content();
    let line_start = source[..at.start_offset].rfind('\n').map_or(0, |i| i + 1);
    let before = &source[line_start..at.start_offset];
    before
        .chars()
        .all(|c| c == ' ' || c == '\t')
        .then(|| before.to_string())
}
