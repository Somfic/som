use som_ast::{BinOp, Id, Ident, Path, Primitive, Span, TupleNames, TypeExpr};
use som_base::message::code;
use som_base::{Fix, msg};
use som_lexer::TokenKind;

use crate::Parser;

impl Parser<'_> {
    /// Parses a type annotation. A `?` after it makes the whole type optional: `&i32?` is
    /// an optional reference, and `&(i32?)` a reference to an optional. A `!` after that
    /// makes it failable: `User?!` fails, or gives a `User` or `none`. `!` alone is `()!`.
    pub(crate) fn parse_type(&mut self) -> Option<Id<TypeExpr>> {
        let start = self.current_span();
        let mut ty = match self.at(TokenKind::Bang) {
            true => self.ast.types.alloc(TypeExpr::Unit, start.clone()),
            false => self.parse_type_without_optional()?,
        };
        while self.eat(TokenKind::Question) {
            let span = self.span_from(&start);
            ty = self.ast.types.alloc(TypeExpr::Optional(ty), span);
        }
        if self.eat(TokenKind::Bang) {
            let errors = self.parse_errors()?;
            let span = self.span_from(&start);
            ty = self
                .ast
                .types
                .alloc(TypeExpr::Failable { ok: ty, errors }, span);
        }
        Some(ty)
    }

    /// What follows the `!` of `T!`: the type it fails with, `T!ParseError`, several,
    /// `T!(IoError, ParseError)`, or nothing, for them to be worked out.
    fn parse_errors(&mut self) -> Option<Option<Vec<Id<TypeExpr>>>> {
        match self.peek() {
            TokenKind::Ident => Some(Some(vec![self.parse_type_without_optional()?])),
            TokenKind::OpenParen => {
                self.advance();
                let errors = self
                    .parse_comma_list(TokenKind::CloseParen, |p| p.parse_type_without_optional())?;
                self.expect(TokenKind::CloseParen, "`)` after the types it fails with")?;
                Some(Some(errors))
            }
            _ => Some(None),
        }
    }

    pub(crate) fn at_primitive_type(&self) -> bool {
        matches!(self.peek(), TokenKind::Primitive(_))
    }

    /// `<A, B>` after a struct's name in a type, if it's there. An argument is a type, or a
    /// value: `Buffer<64>`, `Socket<true>`.
    pub(crate) fn parse_type_args(&mut self) -> Option<Vec<Id<TypeExpr>>> {
        if !self.eat(TokenKind::LessThan) {
            return Some(Vec::new());
        }
        let args = self.parse_comma_list(TokenKind::GreaterThan, |p| p.parse_type_arg())?;
        self.expect(
            TokenKind::GreaterThan,
            "a closing angle bracket for type arguments",
        )?;
        Some(args)
    }

    /// One of `<…>`'s: a type, or a value.
    pub(crate) fn parse_type_arg(&mut self) -> Option<Id<TypeExpr>> {
        match self.peek() {
            TokenKind::Int | TokenKind::True | TokenKind::False | TokenKind::Builtin => {
                self.parse_value_expr("a type argument")
            }
            // `f(3)`, missing its `@`: said as the value is read.
            TokenKind::Ident if self.call_ahead() => self.parse_value_expr("a type argument"),
            // `N`, a type or a value parameter, or the start of arithmetic on one: `N + 1`.
            TokenKind::Ident => {
                let start = self.current_span();
                let first = self.parse_type()?;
                self.parse_value_rest(first, &start)
            }
            _ => self.parse_type(),
        }
    }

    /// A length, as in `[T; N]` and `[value; N]`: a number, a value parameter, or `+` and `*`
    /// of those, `[T; R * C]`.
    pub(crate) fn parse_length(&mut self, what: &str) -> Option<Id<TypeExpr>> {
        self.parse_value_expr(what)
    }

    /// A value written where a type argument goes: `64`, `true`, `N`, a call worked out while
    /// compiling, `@channels(A)`, or a sum of products of those, `2 * N + 1`. `*` binds
    /// tighter than `+`, and parentheses group.
    pub(crate) fn parse_value_expr(&mut self, what: &str) -> Option<Id<TypeExpr>> {
        let start = self.current_span();
        let first = self.parse_value_atom(what)?;
        self.parse_value_rest(first, &start)
    }

    /// After `first`, which started at `start`: `+ 1` after `N`.
    fn parse_value_rest(&mut self, first: Id<TypeExpr>, start: &Span) -> Option<Id<TypeExpr>> {
        let mut sum = self.parse_value_product(first, start)?;
        while self.eat(TokenKind::Plus) {
            let term_start = self.current_span();
            let atom = self.parse_value_atom("a value to add")?;
            let term = self.parse_value_product(atom, &term_start)?;
            let span = self.span_from(start);
            let binary = TypeExpr::Binary {
                op: BinOp::Add,
                lhs: sum,
                rhs: term,
            };
            sum = self.ast.types.alloc(binary, span);
        }
        Some(sum)
    }

    fn parse_value_product(&mut self, first: Id<TypeExpr>, start: &Span) -> Option<Id<TypeExpr>> {
        let mut product = first;
        while self.eat(TokenKind::Star) {
            let factor = self.parse_value_atom("a value to multiply by")?;
            let span = self.span_from(start);
            let binary = TypeExpr::Binary {
                op: BinOp::Multiply,
                lhs: product,
                rhs: factor,
            };
            product = self.ast.types.alloc(binary, span);
        }
        Some(product)
    }

    fn parse_value_atom(&mut self, what: &str) -> Option<Id<TypeExpr>> {
        let start = self.current_span();
        let value = match self.peek() {
            TokenKind::True | TokenKind::False => {
                let value = self.at(TokenKind::True);
                self.advance();
                TypeExpr::Bool(value)
            }
            TokenKind::Builtin if self.at_comptime_call(0) => {
                let name = self.peek_token().text.clone();
                let first = Ident {
                    name: name[1..].into(),
                    span: self.current_span(),
                };
                self.advance();
                let mut segments = vec![first];
                while self.eat(TokenKind::DoubleColon) {
                    segments.push(self.parse_ident("a name after `::`")?);
                }
                let callee = Path { segments, written: None };
                let args = self.parse_type_call_args()?;
                TypeExpr::Call { callee, args }
            }
            TokenKind::Ident => {
                let path = self.parse_type_path(what)?;
                match self.at(TokenKind::OpenParen) {
                    true => {
                        self.plain_type_call(&path);
                        let args = self.parse_type_call_args()?;
                        TypeExpr::Call { callee: path, args }
                    }
                    // `SIZE.width`: a field of a constant.
                    false if self.at(TokenKind::Dot) && self.peek_nth(1) == TokenKind::Ident => {
                        let named = TypeExpr::Named {
                            path,
                            args: Vec::new(),
                        };
                        let object = self.ast.types.alloc(named, self.span_from(&start));
                        self.advance();
                        let field = self.parse_ident("a field name")?;
                        TypeExpr::ConstField { object, field }
                    }
                    false => TypeExpr::Named {
                        path,
                        args: Vec::new(),
                    },
                }
            }
            TokenKind::OpenParen => {
                self.advance();
                let inner = self.parse_value_expr(what)?;
                self.expect(TokenKind::CloseParen, "a closing parenthesis")?;
                return Some(inner);
            }
            _ => TypeExpr::Int(self.parse_count(what)?),
        };
        let span = self.span_from(&start);
        Some(self.ast.types.alloc(value, span))
    }

    /// `(A, 2)` of `@f(A, 2)`: values, as a type argument is.
    fn parse_type_call_args(&mut self) -> Option<Vec<Id<TypeExpr>>> {
        self.expect(TokenKind::OpenParen, "a list of arguments")?;
        let args = self.parse_comma_list(TokenKind::CloseParen, |p| {
            p.parse_value_expr("an argument")
        })?;
        self.expect(
            TokenKind::CloseParen,
            "a closing parenthesis after the arguments",
        )?;
        Some(args)
    }

    /// `f(3)` in a type: only a call worked out while compiling can be, `@f(3)`.
    fn plain_type_call(&mut self, callee: &Path) {
        let span = callee.span();
        let written = format!("@{callee}");
        let fix = Fix::change_to(span.clone(), &written);
        self.error(
            span,
            "a call in a type has to be worked out while compiling",
            msg!["write it ", code(format!("{written}(…)"))],
            Some(fix),
        );
    }

    /// Whether a call by name starts here, `f(` or `math::f(`. Only looks ahead.
    fn call_ahead(&self) -> bool {
        let mut n = 0;
        while self.peek_nth(n) == TokenKind::Ident {
            match self.peek_nth(n + 1) {
                TokenKind::DoubleColon => n += 2,
                next => return next == TokenKind::OpenParen,
            }
        }
        false
    }

    /// Whether the `[` here starts a slice type, `[T]`, rather than an array type, `[T; N]`:
    /// whether no `;` comes before its `]`. Only looks ahead.
    fn slice_ahead(&self) -> bool {
        let mut depth = 0;
        for n in 0.. {
            match self.peek_nth(n) {
                TokenKind::OpenBracket => depth += 1,
                TokenKind::CloseBracket => {
                    depth -= 1;
                    if depth == 0 {
                        return true;
                    }
                }
                TokenKind::Semicolon if depth == 1 => return false,
                TokenKind::Eof => return true,
                _ => {}
            }
        }
        unreachable!("the token stream ends in `Eof`")
    }

    fn parse_type_without_optional(&mut self) -> Option<Id<TypeExpr>> {
        let start = self.current_span();
        let ty = match self.peek() {
            TokenKind::Ampersand => self.parse_reference_type()?,
            // `&&T`: one token, which is `&&` in an expression; here, `& &T`.
            TokenKind::AndAnd => {
                let inner = self.parse_reference_type()?;
                let to = self.ast.types.alloc(inner, self.span_from(&start));
                TypeExpr::Reference {
                    mutable: false,
                    lifetime: None,
                    to,
                }
            }
            TokenKind::Fn => self.parse_fn_type()?,
            TokenKind::Star => self.parse_pointer_type()?,
            TokenKind::OpenBracket => self.parse_bracket_type(&start)?,
            // `any Display`: any type implementing it.
            TokenKind::Any => {
                self.advance();
                let path = self.parse_path("a trait's name")?;
                let args = self.parse_type_args()?;
                TypeExpr::Any { path, args }
            }
            // `dyn Display`, as Rust writes it: read as `any Display`.
            TokenKind::Ident
                if &*self.peek_token().text == "dyn" && self.peek_nth(1) == TokenKind::Ident =>
            {
                let span = self.current_span();
                self.report(
                    span.clone(),
                    msg![code("dyn"), " is written ", code("any")],
                    msg![code("any Display"), " is a value of any type implementing ", code("Display")],
                    Some(Fix::change_to(span, "any")),
                );
                self.advance();
                let path = self.parse_path("a trait's name")?;
                let args = self.parse_type_args()?;
                TypeExpr::Any { path, args }
            }
            // `u4`, `i12`: an integer that wide, the name read as a type only here. Nothing
            // after it is its arguments: `x as u4 << 2` shifts.
            TokenKind::Ident
                if self.peek_nth(1) != TokenKind::DoubleColon
                    && let Some(int) = som_lang::IntTy::from_name(&self.peek_token().text) =>
            {
                self.advance();
                TypeExpr::Primitive(som_lang::Primitive::Int(int))
            }
            TokenKind::Ident | TokenKind::SelfType => {
                let path = self.parse_type_path("a type name")?;
                let args = self.parse_type_args()?;
                TypeExpr::Named { path, args }
            }
            TokenKind::OpenParen => {
                self.advance();
                if self.eat(TokenKind::CloseParen) {
                    TypeExpr::Unit
                } else if self.at(TokenKind::Ident) && self.peek_nth(1) == TokenKind::Colon {
                    // `(w: A, h: B)`: a tuple whose values have names.
                    let fields = self.parse_comma_list(TokenKind::CloseParen, |p| {
                        let name = p.parse_ident("a value's name")?;
                        p.expect(TokenKind::Colon, "`:` and the value's type")?;
                        Some((name, p.parse_type()?))
                    })?;
                    self.expect(TokenKind::CloseParen, "a closing parenthesis for the tuple")?;
                    self.check_tuple_len(fields.len(), &start)?;
                    let (names, elements): (Vec<Ident>, Vec<_>) = fields.into_iter().unzip();
                    self.check_tuple_names(&names);
                    TypeExpr::Tuple {
                        elements,
                        names: TupleNames::Named(names),
                    }
                } else {
                    let inner = self.parse_type()?;
                    // `(A, B)`: a tuple. `(A)` is `A`.
                    if self.at(TokenKind::CloseParen) || !self.list_continues(TokenKind::CloseParen) {
                        self.expect(TokenKind::CloseParen, "a closing parenthesis for the type")?;
                        return Some(inner);
                    }
                    let rest = self.parse_comma_list(TokenKind::CloseParen, |p| p.parse_type())?;
                    self.expect(TokenKind::CloseParen, "a closing parenthesis for the tuple")?;
                    let elements: Vec<_> = std::iter::once(inner).chain(rest).collect();
                    self.check_tuple_len(elements.len(), &start)?;
                    TypeExpr::Tuple {
                        elements,
                        names: TupleNames::None,
                    }
                }
            }
            kind => match primitive(kind) {
                Some(primitive) => {
                    self.advance();
                    TypeExpr::Primitive(primitive)
                }
                None => {
                    self.error_expected(EXPECTED_TYPE, "a type");
                    return None;
                }
            },
        };
        let span = self.span_from(&start);
        Some(self.ast.types.alloc(ty, span))
    }

    /// `&T`, `&mut T`, `&'a T`, or a slice: `&[T]`, `&mut [T]`. `&[T; N]` is a reference to
    /// an array.
    fn parse_reference_type(&mut self) -> Option<TypeExpr> {
        self.advance();
        let lifetime = if self.eat(TokenKind::SingleQuote) {
            Some(self.parse_ident("a lifetime name")?)
        } else {
            None
        };
        let mutable = self.eat(TokenKind::Mut);
        if lifetime.is_some() || !self.at(TokenKind::OpenBracket) || !self.slice_ahead() {
            // A `?` after it is for the reference, not what it points to.
            let to = self.parse_type_without_optional()?;
            return Some(TypeExpr::Reference {
                mutable,
                lifetime,
                to,
            });
        }
        self.advance();
        let inner = self.current_span();
        if self.eat(TokenKind::Mut) {
            self.error_at(
                inner,
                "`mut` goes before the brackets",
                "a slice that can change its elements is `&mut [T]`",
            );
        }
        let element = self.parse_type()?;
        self.expect(
            TokenKind::CloseBracket,
            "a closing bracket after the slice type",
        )?;
        Some(TypeExpr::Slice { element, mutable })
    }

    fn parse_fn_type(&mut self) -> Option<TypeExpr> {
        self.advance();
        self.expect(TokenKind::OpenParen, "function parameter types")?;
        let params = self.parse_comma_list(TokenKind::CloseParen, |p| p.parse_type())?;
        self.expect(
            TokenKind::CloseParen,
            "a closing parenthesis after parameter types",
        )?;
        let returns = if self.eat(TokenKind::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        Some(TypeExpr::Fn { params, returns })
    }

    /// `*`, `*[T]`, or `*T` when a type follows on the same line: `x as *` at the end of one is the
    /// untyped `*`, not a pointer to what starts the next.
    fn parse_pointer_type(&mut self) -> Option<TypeExpr> {
        self.advance();
        let pointee = !self.on_new_line() && matches!(
            self.peek(),
            TokenKind::Ident
                | TokenKind::SelfType
                | TokenKind::Any
                | TokenKind::Star
                | TokenKind::Ampersand
                | TokenKind::AndAnd
                | TokenKind::OpenBracket
                | TokenKind::Primitive(_)
        );
        if pointee && self.at(TokenKind::OpenBracket) && self.slice_ahead() {
            let start = self.current_span();
            self.advance();
            let element = self.parse_type()?;
            self.expect(
                TokenKind::CloseBracket,
                "a closing bracket after what the pointer's slots hold",
            )?;
            let span = self.span_from(&start);
            let slots = self.ast.types.alloc(TypeExpr::Elements(element), span);
            return Some(TypeExpr::PointerTo(slots));
        }
        match pointee {
            true => Some(TypeExpr::PointerTo(self.parse_type_without_optional()?)),
            false => Some(TypeExpr::Pointer),
        }
    }

    /// `[T; N]`. A slice is borrowed, `&[T]`: without the `&` it's reported, and read as one.
    fn parse_bracket_type(&mut self, start: &Span) -> Option<TypeExpr> {
        self.advance();
        let mutable = self.eat(TokenKind::Mut);
        let element = self.parse_type()?;
        if !mutable && !self.at(TokenKind::CloseBracket) {
            self.expect(TokenKind::Semicolon, "a `;` before the array's length")?;
            let len = self.parse_length("the array's length")?;
            self.expect(
                TokenKind::CloseBracket,
                "a closing bracket after the array type",
            )?;
            return Some(TypeExpr::Array { element, len });
        }
        self.expect(
            TokenKind::CloseBracket,
            "a closing bracket after the slice type",
        )?;
        // `impl Index<usize> for [T]`: the elements, which `&self` lends.
        if self.ctx.impl_target && !mutable {
            return Some(TypeExpr::Elements(element));
        }
        let written = if mutable { "&mut [T]" } else { "&[T]" };
        self.error_at(
            self.span_from(start),
            "a slice is borrowed",
            &format!("write it `{written}`"),
        );
        Some(TypeExpr::Slice { element, mutable })
    }
}

const EXPECTED_TYPE: &[TokenKind] = &[
    TokenKind::Primitive(Primitive::I32),
    TokenKind::Primitive(Primitive::Bool),
    TokenKind::Primitive(Primitive::Str),
    TokenKind::Ident,
    TokenKind::Ampersand,
    TokenKind::Fn,
];

pub(crate) fn primitive(kind: TokenKind) -> Option<Primitive> {
    match kind {
        TokenKind::Primitive(primitive) => Some(primitive),
        _ => None,
    }
}
