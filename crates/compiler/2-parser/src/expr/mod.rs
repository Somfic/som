//! Expressions: a Pratt parser over the operators, with prefixes and atoms below it.

mod atom;
pub(crate) mod pattern;
mod prefix;
pub(crate) use prefix::closure_param;
mod text;

use som_ast::{BinOp, Expr, Id, Pattern, Span, Stmt};
use som_base::message::code;
use som_base::{Fix, advice, label, msg};
use som_lexer::TokenKind;

use crate::Parser;
use crate::grammar::{self, Bp};

/// What reading an operator after an expression came to.
enum Step {
    /// The expression it made, to read on after.
    Next(Id<Expr>),
    /// It binds too loosely, or isn't an operator: the expression ends.
    Stop,
}

impl Parser<'_> {
    pub(crate) fn parse_expr(&mut self) -> Option<Id<Expr>> {
        self.parse_expr_bp(0)
    }

    /// The condition of an `if` or `while`, or the optional of an `if let`: `x { … }` there
    /// is `x` followed by the body. Write `(Point { … })` for a constructor.
    pub(crate) fn parse_condition(&mut self) -> Option<Id<Expr>> {
        self.with_condition(true, |p| p.parse_expr())
    }

    /// An `@if`'s condition, which can compare types: `N >= 3`, `T == f32`.
    pub(crate) fn parse_settled_condition(&mut self) -> Option<Id<Expr>> {
        self.with_flag(|c| &mut c.settled, true, |p| p.parse_condition())
    }

    pub(crate) fn alloc_expr(&mut self, expr: Expr, start: &Span) -> Id<Expr> {
        let span = self.span_from(start);
        self.ast.exprs.alloc(expr, span)
    }

    /// An expression whose operators all bind at least `min_bp` tightly.
    pub(crate) fn parse_expr_bp(&mut self, min_bp: u8) -> Option<Id<Expr>> {
        let start = self.current_span();
        let lhs = self.parse_prefix_or_atom()?;
        self.parse_operators_after(lhs, &start, min_bp)
    }

    /// The expression that starts with `lhs`, read already, which started at `start`.
    pub(crate) fn parse_operators_after(
        &mut self,
        mut lhs: Id<Expr>,
        start: &Span,
        min_bp: u8,
    ) -> Option<Id<Expr>> {
        loop {
            // `x++`, ending a statement: reported, and read past.
            if self.eat_foreign_step(lhs) {
                continue;
            }
            // `a and b`, `a === b`: read as som's operators.
            self.rewrite_ellipsis_range();
            self.rewrite_foreign_binary_op();
            match self.parse_operator(lhs, start, min_bp)? {
                Step::Next(expr) => lhs = expr,
                Step::Stop => break,
            }
        }
        Some(lhs)
    }

    fn parse_operator(&mut self, lhs: Id<Expr>, start: &Span, min_bp: u8) -> Option<Step> {
        let binds = |left: u8| left >= min_bp;
        // A new line ends the expression, unless it starts with what only goes on with one, or
        // the expression is inside parentheses or brackets.
        if self.on_new_line() && !self.ctx.bracketed && !self.line_continues() {
            return Some(Step::Stop);
        }
        match self.peek() {
            TokenKind::Dot | TokenKind::OpenBracket | TokenKind::OpenParen
                if !binds(Bp::POSTFIX) =>
            {
                Some(Step::Stop)
            }
            // In a condition, what's set apart by a space starts the branch, not a call, an
            // index or a subtraction: `if n < 10 (n as char) else …`, `if negative -1 else 1`.
            TokenKind::OpenBracket | TokenKind::OpenParen
                if self.ctx.condition && self.spaced_before() =>
            {
                Some(Step::Stop)
            }
            TokenKind::Minus
                if self.ctx.condition && self.spaced_before() && !self.spaced_after() =>
            {
                Some(Step::Stop)
            }
            TokenKind::Dot => self.parse_member(lhs, start),
            // `pair.0`, read as the number `.0`: a tuple's values are `pair[0]`.
            TokenKind::Float
                if self.peek_token().text.strip_prefix('.').is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                }) && {
                    let before = self.previous_span();
                    before.start_offset + before.length == self.current_span().start_offset
                } =>
            {
                let token = self.peek_token().clone();
                let digits = token.text[1..].to_string();
                let object = self.ast.exprs.span(lhs).get_text().to_string();
                let fix = Fix::replace(
                    msg!["change to ", code(format!("{object}[{digits}]"))],
                    token.span.clone(),
                    format!("[{digits}]"),
                );
                self.error(
                    token.span.clone(),
                    msg!["a tuple's values are ", code(format!("{object}[{digits}]"))],
                    msg![code(format!(".{digits}")), " is read as a number here"],
                    Some(fix),
                );
                self.advance();
                let n = digits.parse().unwrap_or(0);
                let index = self.alloc_expr(Expr::Int(n), &token.span);
                Some(Step::Next(
                    self.alloc_expr(Expr::Index { object: lhs, index }, start),
                ))
            }
            TokenKind::OpenBracket => {
                self.advance();
                let index = self.bracketed(|p| p.parse_expr())?;
                self.expect(TokenKind::CloseBracket, "a closing bracket after the index")?;
                Some(Step::Next(
                    self.alloc_expr(Expr::Index { object: lhs, index }, start),
                ))
            }
            TokenKind::OpenParen => self.parse_call(lhs, start).map(Step::Next),
            // `value?`: what a `T!` holds, or the function fails with what it failed with.
            TokenKind::Question if !binds(Bp::POSTFIX) => Some(Step::Stop),
            TokenKind::Question => {
                self.advance();
                Some(Step::Next(self.alloc_expr(Expr::Propagate(lhs), start)))
            }
            // `if` ends an expression: a `for` loop's guard, `for x in xs if x > 0 { … }`, or a
            // jump's, `return 0 if n < 3;`.
            TokenKind::If => Some(Step::Stop),
            // In a body without braces, an `else` starting a line continues the `if`.
            TokenKind::Else if self.ctx.foreign_depth > 0 && self.on_new_line() => Some(Step::Stop),
            TokenKind::Else if !binds(Bp::FALLBACK.left) || self.ctx.branch => Some(Step::Stop),
            // `parse(text) else e => …`: what to do with why it failed.
            TokenKind::Else
                if self.peek_nth(1) == TokenKind::Ident
                    && self.peek_nth(2) == TokenKind::FatArrow =>
            {
                self.advance();
                let name = self.parse_ident("a name for why it failed")?;
                let span = name.span.clone();
                let error = (self.ast.patterns).alloc(
                    Pattern::Binding {
                        name,
                        mutable: false,
                    },
                    span,
                );
                self.advance();
                let body = self.parse_expr_bp(Bp::FALLBACK.right)?;
                let expr = Expr::Recover {
                    failable: lhs,
                    error,
                    body,
                };
                Some(Step::Next(self.alloc_expr(expr, start)))
            }
            TokenKind::Else => {
                self.advance();
                let fallback = self.parse_expr_bp(Bp::FALLBACK.right)?;
                let expr = Expr::Fallback {
                    optional: lhs,
                    fallback,
                };
                Some(Step::Next(self.alloc_expr(expr, start)))
            }
            TokenKind::Equals
            | TokenKind::PlusEquals
            | TokenKind::MinusEquals
            | TokenKind::StarEquals
            | TokenKind::SlashEquals
            | TokenKind::PercentageEquals
                if !binds(Bp::ASSIGN.left) =>
            {
                Some(Step::Stop)
            }
            TokenKind::Equals => self.parse_assignment(lhs, start),
            TokenKind::PlusEquals => self.parse_compound_assignment(BinOp::Add, lhs, start),
            TokenKind::MinusEquals => self.parse_compound_assignment(BinOp::Subtract, lhs, start),
            TokenKind::StarEquals => self.parse_compound_assignment(BinOp::Multiply, lhs, start),
            TokenKind::SlashEquals => self.parse_compound_assignment(BinOp::Divide, lhs, start),
            TokenKind::PercentageEquals => {
                self.parse_compound_assignment(BinOp::Modulo, lhs, start)
            }
            TokenKind::As if !binds(Bp::AS) => Some(Step::Stop),
            TokenKind::As => {
                self.advance();
                // `value as? Type`: `as` with a `?` after it, which no type starts with.
                let fallible = self.eat(TokenKind::Question);
                let ty = self.parse_type()?;
                let expr = match fallible {
                    true => Expr::TryCast { value: lhs, ty },
                    false => Expr::Cast { value: lhs, ty },
                };
                Some(Step::Next(self.alloc_expr(expr, start)))
            }
            TokenKind::DotDot | TokenKind::DotDotEquals if !binds(Bp::RANGE.left) => {
                Some(Step::Stop)
            }
            TokenKind::DotDot | TokenKind::DotDotEquals => {
                let (end, inclusive) = self.parse_range_end()?;
                let expr = Expr::Range {
                    start: Some(lhs),
                    end,
                    inclusive,
                };
                Some(Step::Next(self.alloc_expr(expr, start)))
            }
            _ => self.parse_binary(lhs, start, min_bp),
        }
    }

    /// `.field` or `.method(args)`.
    fn parse_member(&mut self, lhs: Id<Expr>, start: &Span) -> Option<Step> {
        self.advance();
        // `System.out`: after a `.`, the keyword `out` can only be a name.
        if self.at(TokenKind::Out) {
            self.tokens[self.pos].kind = TokenKind::Ident;
        }
        if self.at(TokenKind::Primitive(som_ast::Primitive::CStr)) {
            self.c_str_misspelt();
        }
        // `alloc(10).` while typing: report the missing name, but keep what's before the
        // dot, so an editor still knows its type and can list fields.
        let Some(name) = self.parse_ident("a field or method name") else {
            return Some(Step::Stop);
        };
        // `s.make<i32>()`: type arguments, then the call. Only when `(` follows the `>`, so
        // `a.b < c` stays a comparison.
        let type_args = match self.at(TokenKind::LessThan)
            && (self.past_type_args(0)).is_some_and(|n| self.peek_nth(n) == TokenKind::OpenParen)
        {
            true => self.parse_type_args()?,
            false => Vec::new(),
        };
        let expr = self.member(lhs, name)?;
        let id = self.alloc_expr(expr, start);
        if !type_args.is_empty() {
            self.ast.method_type_args.insert(id, type_args);
        }
        Some(Step::Next(id))
    }

    /// `receiver.name`, or with arguments after it, a method call. A `(` starting the next line
    /// starts a statement of its own, as after any other expression: `t.area⏎(a, b)` is a field
    /// and a tuple.
    fn member(&mut self, receiver: Id<Expr>, name: som_ast::Ident) -> Option<Expr> {
        let called = self.at(TokenKind::OpenParen) && (self.ctx.bracketed || !self.on_new_line());
        if !called {
            return Some(Expr::Field {
                object: receiver,
                field: name,
            });
        }
        let args = self.parse_args()?;
        Some(Expr::MethodCall {
            receiver,
            method: name,
            args,
        })
    }

    /// `then if condition else otherwise`, Python's: reported, with the fix of writing it as
    /// som's `if condition then else otherwise`, and read as that.
    fn parse_assignment(&mut self, target: Id<Expr>, start: &Span) -> Option<Step> {
        // `if n = 0`: a comparison, surely, not an assignment.
        if self.ctx.condition {
            let span = self.current_span();
            self.report(
                span.clone(),
                "a condition can't assign",
                label(msg![code("="), " assigns"]).advice(msg!["to compare, use ", code("==")]),
                Some(Fix::change_to(span, "==")),
            );
        }
        self.advance();
        let value = self.parse_expr_bp(Bp::ASSIGN.right)?;
        Some(Step::Next(
            self.alloc_expr(Expr::Assign { target, value }, start),
        ))
    }

    /// `target += value`: `target = target + value`.
    fn parse_compound_assignment(
        &mut self,
        op: BinOp,
        target: Id<Expr>,
        start: &Span,
    ) -> Option<Step> {
        self.parse_compound_assignment_of(op, 1, target, start)
    }

    /// `target op= value`, its operator `tokens` long: `|=` is `|` and `=`, `<<=` is `<` and `<=`.
    fn parse_compound_assignment_of(
        &mut self,
        op: BinOp,
        tokens: usize,
        target: Id<Expr>,
        start: &Span,
    ) -> Option<Step> {
        let at = self.current_span();
        self.advance_by(tokens);
        let value = self.parse_expr_bp(Bp::ASSIGN.right)?;
        let mut held = None;
        let Some(read) = (self.copy_place(target))
            .or_else(|| self.copy_held_place(target, &mut held, start))
        else {
            self.error_at(
                at,
                msg![
                    code(op.symbol().to_string() + "="),
                    " changes a variable, field or element"
                ],
                advice(msg![
                    "write it out: ",
                    code(format!("target = target {} value", op.symbol()))
                ]),
            );
            return Some(Step::Next(target));
        };
        let sum = Expr::Binary {
            op,
            lhs: read,
            rhs: value,
        };
        let sum = self.alloc_expr(sum, start);
        let Some(call) = held else {
            return Some(Step::Next(
                self.alloc_expr(Expr::Assign { target, value: sum }, start),
            ));
        };
        let mut again = None;
        let target = self.copy_held_place(target, &mut again, start)?;
        let assign = self.alloc_expr(Expr::Assign { target, value: sum }, start);
        let span = self.span_from(start);
        let hold = Stmt::Let {
            name: held_name(start),
            mutable: false,
            ty: None,
            value: call,
        };
        let stmts = vec![
            self.ast.stmts.alloc(hold, span.clone()),
            self.ast.stmts.alloc(Stmt::Expr(assign), span),
        ];
        Some(Step::Next(
            self.alloc_expr(Expr::Block { stmts, value: None }, start),
        ))
    }

    /// A copy of a place reached through what a call gives, `*slot(i)` or `at(i).x`, which is to be
    /// worked out once: the call is put in `held`, and the copy reads it from a variable named
    /// [`held_name`]. `*slot(i) += 1` is `{ let held = slot(i); *held = *held + 1 }`. `None` for a
    /// call's result itself, no place.
    fn copy_held_place(
        &mut self,
        expr: Id<Expr>,
        held: &mut Option<Id<Expr>>,
        start: &Span,
    ) -> Option<Id<Expr>> {
        let span = self.ast.exprs.span(expr).clone();
        let through = |p: &mut Self, object: Id<Expr>, held: &mut Option<Id<Expr>>| {
            if let Some(copy) = p.copy_place(object) {
                return Some(copy);
            }
            match p.ast.exprs[object] {
                Expr::Field { .. } | Expr::Deref(_) | Expr::Index { .. } => {
                    p.copy_held_place(object, held, start)
                }
                _ => {
                    *held = Some(object);
                    let path = som_ast::Path {
                        segments: vec![held_name(start)],
                        written: None,
                    };
                    let span = p.ast.exprs.span(object).clone();
                    Some(p.ast.exprs.alloc(Expr::Var(path), span))
                }
            }
        };
        let copy = match &self.ast.exprs[expr] {
            Expr::Field { object, field } => {
                let (object, field) = (*object, field.clone());
                Expr::Field {
                    object: through(self, object, held)?,
                    field,
                }
            }
            Expr::Deref(inner) => {
                let inner = *inner;
                Expr::Deref(through(self, inner, held)?)
            }
            Expr::Index { object, index } => {
                let (object, index) = (*object, *index);
                Expr::Index {
                    object: through(self, object, held)?,
                    index: self.copy_pure(index)?,
                }
            }
            _ => return None,
        };
        Some(self.ast.exprs.alloc(copy, span))
    }

    fn parse_binary(&mut self, lhs: Id<Expr>, start: &Span, min_bp: u8) -> Option<Step> {
        if let Some(op) = grammar::compound_assignment(self.peek()) {
            if Bp::ASSIGN.left < min_bp {
                return Some(Step::Stop);
            }
            return self.parse_compound_assignment_of(op, 1, lhs, start);
        }
        if let Some(op) = self.bitwise_assignment() {
            if Bp::ASSIGN.left < min_bp {
                return Some(Step::Stop);
            }
            return self.parse_compound_assignment_of(op, 2, lhs, start);
        }
        let shift = grammar::shift_op(self.peek())
            .filter(|_| self.tokens.get(self.pos + 1).map(|t| t.kind) == Some(self.peek()));
        let (op, bp) = match shift {
            Some(op) => (op, Bp::SHIFT),
            None => match grammar::infix_op(self.peek()) {
                Some(found) => found,
                None => return Some(Step::Stop),
            },
        };
        if bp.left < min_bp {
            return Some(Step::Stop);
        }
        self.advance_by(if shift.is_some() { 2 } else { 1 });
        let rhs = self.parse_expr_bp(bp.right)?;
        Some(Step::Next(
            self.alloc_expr(Expr::Binary { op, lhs, rhs }, start),
        ))
    }

    /// At `|=`, `&=`, `^=`, `<<=` or `>>=`, which are two tokens right next to each other (one
    /// token for `>>=` would end `List<List<i32>>` too soon): the operator applied.
    fn bitwise_assignment(&self) -> Option<BinOp> {
        let next = self.tokens.get(self.pos + 1).map(|t| t.kind)?;
        match (self.peek(), next) {
            (TokenKind::Pipe, TokenKind::Equals) => Some(BinOp::BitOr),
            (TokenKind::Ampersand, TokenKind::Equals) => Some(BinOp::BitAnd),
            (TokenKind::Caret, TokenKind::Equals) => Some(BinOp::BitXor),
            (TokenKind::LessThan, TokenKind::LessThanOrEqual) => Some(BinOp::ShiftLeft),
            (TokenKind::GreaterThan, TokenKind::GreaterThanOrEqual) => Some(BinOp::ShiftRight),
            _ => None,
        }
    }

    /// After `..` or `..=`, at it: the range's end, if it has one, and whether the range
    /// includes it.
    fn parse_range_end(&mut self) -> Option<(Option<Id<Expr>>, bool)> {
        let inclusive = self.at(TokenKind::DotDotEquals);
        self.advance();
        // `1..` ending a line has no end: the next line is a statement of its own.
        if inclusive || self.can_start_expr() && (self.ctx.bracketed || !self.on_new_line()) {
            return Some((Some(self.parse_expr_bp(Bp::RANGE.right)?), inclusive));
        }
        Some((None, false))
    }

    pub(crate) fn can_start_expr(&self) -> bool {
        !self.at_any(grammar::ENDS_EXPR)
    }

    /// A copy of place `expr`, to read it as well as assign it: the `x` in `x = x + 1` that
    /// `x += 1` is. `None` for what could do something twice: only a variable, a field, a
    /// dereference or an element whose index does nothing but compute ([`Self::copy_pure`]).
    fn copy_place(&mut self, expr: Id<Expr>) -> Option<Id<Expr>> {
        let span = self.ast.exprs.span(expr).clone();
        let copy = match &self.ast.exprs[expr] {
            Expr::Var(path) => Expr::Var(path.clone()),
            Expr::Int(n) => Expr::Int(*n),
            Expr::Field { object, field } => {
                let (object, field) = (*object, field.clone());
                Expr::Field {
                    object: self.copy_place(object)?,
                    field,
                }
            }
            Expr::Deref(inner) => {
                let inner = *inner;
                Expr::Deref(self.copy_place(inner)?)
            }
            Expr::Index { object, index } => {
                let (object, index) = (*object, *index);
                Expr::Index {
                    object: self.copy_place(object)?,
                    index: self.copy_pure(index)?,
                }
            }
            _ => return None,
        };
        Some(self.ast.exprs.alloc(copy, span))
    }

    /// A copy of `expr` if reading it twice is the same as reading it once: `i as usize`,
    /// `row * width + column`, `p.x`. `None` for anything with a call in it.
    fn copy_pure(&mut self, expr: Id<Expr>) -> Option<Id<Expr>> {
        let span = self.ast.exprs.span(expr).clone();
        let copy = match &self.ast.exprs[expr] {
            Expr::Var(path) => Expr::Var(path.clone()),
            Expr::Int(n) => Expr::Int(*n),
            Expr::Bool(b) => Expr::Bool(*b),
            Expr::Char(c) => Expr::Char(*c),
            Expr::Cast { value, ty } => {
                let (value, ty) = (*value, *ty);
                Expr::Cast {
                    value: self.copy_pure(value)?,
                    ty,
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let (op, lhs, rhs) = (*op, *lhs, *rhs);
                Expr::Binary {
                    op,
                    lhs: self.copy_pure(lhs)?,
                    rhs: self.copy_pure(rhs)?,
                }
            }
            Expr::Not(inner) => {
                let inner = *inner;
                Expr::Not(self.copy_pure(inner)?)
            }
            Expr::Neg(inner) => {
                let inner = *inner;
                Expr::Neg(self.copy_pure(inner)?)
            }
            Expr::BitNot(inner) => {
                let inner = *inner;
                Expr::BitNot(self.copy_pure(inner)?)
            }
            Expr::Deref(inner) => {
                let inner = *inner;
                Expr::Deref(self.copy_pure(inner)?)
            }
            Expr::Field { object, field } => {
                let (object, field) = (*object, field.clone());
                Expr::Field {
                    object: self.copy_pure(object)?,
                    field,
                }
            }
            Expr::Index { object, index } => {
                let (object, index) = (*object, *index);
                Expr::Index {
                    object: self.copy_pure(object)?,
                    index: self.copy_pure(index)?,
                }
            }
            _ => return None,
        };
        Some(self.ast.exprs.alloc(copy, span))
    }

    pub(crate) fn parse_block(&mut self) -> Option<Id<Expr>> {
        let block = self.parse_block_parts("the block")?;
        Some(self.block_expr(block))
    }
}

impl Parser<'_> {
    /// `0...n`: reported, and read as the range `0..n`. A name right after it may be a field of
    /// `self` written without its `self`: `0...cpu.len` is `0..self.cpu.len`.
    fn rewrite_ellipsis_range(&mut self) {
        if !self.at(TokenKind::Ellipsis) {
            return;
        }
        let span = self.current_span();
        let field = self.peek_nth(1) == TokenKind::Ident && !self.spaced_after();
        let hint = match field {
            true => msg![
                "a range is ",
                code("a..b"),
                "; for a field of ",
                code("self"),
                ", write ",
                code("..self.name")
            ],
            false => msg!["a range is ", code("a..b")],
        };
        let fix = Fix::replace(msg!["change to ", code("..")], span.clone(), "..");
        self.error(span, msg!["a range has two dots, not three"], hint, Some(fix));
        self.tokens[self.pos].kind = TokenKind::DotDot;
    }
}

/// The variable a compound assignment starting at `start` keeps in what a call gives. With a space
/// in it, so no program can write it.
fn held_name(start: &Span) -> som_ast::Ident {
    som_ast::Ident {
        name: " held".into(),
        span: start.clone(),
    }
}
