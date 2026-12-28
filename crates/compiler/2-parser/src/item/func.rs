use som_ast::{Bound, BoundOn, Expr, Func, Generic, Id, Ident, Param, Path, Span, Stmt, TypeExpr};
use som_base::message::code;
use som_base::{Fix, msg};
use som_lang::{Builtin, IS_KEYWORD};
use som_lexer::TokenKind;

use super::signature;
use crate::Parser;
use crate::ty::primitive;

/// `= value` after a parameter's type: the value, and the type read again, as the type its
/// function gives, whose generics are its own.
pub(crate) struct ParamDefault {
    param: usize,
    value: Id<Expr>,
    ty: Id<TypeExpr>,
}

impl Parser<'_> {
    /// `fn name<T>(params) -> Ret { body }` or `fn name<T>(params) -> Ret = value;`, or in an
    /// impl block, `prop name: Ret { body }` or `prop name: Ret = value;`.
    pub(super) fn parse_function(&mut self) -> Option<Id<Func>> {
        let super::attrs::Attrs {
            doc,
            requires,
            ensures,
            calls,
            effects,
            test,
            draft,
            task,
        } = self.take_wheres();
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        let prop = self.eat(TokenKind::Prop);
        let writable = prop && self.eat(TokenKind::Mut);
        // `int sum()`: another language's function, its return type first.
        let c_return = if !prop && self.c_style_fn(0) {
            let ty_start = self.current_span();
            let ty = self.parse_type()?;
            Some((ty, self.span_from(&ty_start)))
        } else {
            None
        };
        if !prop && c_return.is_none() {
            self.expect_fn("a function declaration")?;
        }
        let name = self.parse_ident("a function name")?;
        let generics_at = self.pos;
        let mut generics = self.parse_generics(false)?;
        let (mut params, variadic) = match prop {
            true => (self.prop_params(&name)?, false),
            false => self.parse_params(false)?,
        };
        let never_returns = c_return.is_none() && !prop && self.eat_never_returns();
        let mut returns = match c_return {
            Some((ty, ty_span)) => {
                self.report_c_style_fn(&name, ty_span);
                Some(ty)
            }
            None if never_returns => None,
            None => self.parse_returns(prop, &name)?,
        };
        let defaults = std::mem::take(&mut self.param_defaults);
        let from_params = self.values_from_params(&mut generics, &params, returns);
        let wheres = self.parse_where_clause()?;
        if self.ident_ahead(0) == Some(som_lang::YIELDS_KEYWORD) {
            self.error_not_a_method();
        }
        self.ctx.coroutine = self.coroutines.remove(&name.name);
        self.ctx.in_coroutine = self.ctx.coroutine.is_some();
        let body = self.parse_body(if prop { "property" } else { "function" });
        self.ctx.coroutine = None;
        self.ctx.in_coroutine = false;
        let body = body?;
        if returns.is_some() {
            self.settled_tail_returns(body);
        } else if test {
            self.drop_tail(body);
        }
        let mut body = Some(body);
        if let Some(task) = task {
            let plain = requires.is_empty() && ensures.is_empty() && calls.is_empty() && effects.is_empty();
            self.check_task_function(&task, prop, test || !plain);
            self.make_task(&name, &mut params, &mut returns, &mut body);
        }
        let span = self.span_from(&start);
        self.default_funcs =
            self.param_default_funcs(defaults, &name, generics_at, &from_params, &mut params);
        let func = Func {
            generics,
            wheres,
            params,
            from_params,
            returns,
            never_returns,
            body,
            variadic,
            prop,
            writable,
            requires,
            ensures,
            calls,
            effects,
            test,
            draft,
            when: self.when.conditions.clone(),
            ..signature(doc, visibility, name)
        };
        Some(self.ast.funcs.alloc(func, span))
    }

    /// `width: i32 = 800` of `open`: each default as a function of its own, which nothing can
    /// name, with `open`'s generics, written from `generics_at`, returning the parameter's type.
    /// The parameter knows it.
    pub(super) fn param_default_funcs(
        &mut self,
        defaults: Vec<ParamDefault>,
        func: &Ident,
        generics_at: usize,
        from_params: &[(usize, usize)],
        params: &mut [Param],
    ) -> Vec<Id<Func>> {
        let mut made = Vec::new();
        for default in defaults {
            let param = params[default.param].name.clone();
            // `fn embed(path: string = "a") -> [u8; @file_size(path)]`.
            if from_params.iter().any(|&(_, p)| p == default.param) {
                self.error_at(
                    param.span.clone(),
                    msg![code(param.name.to_string()), " can't have a default"],
                    "the function's types name it, so each call has to give it",
                );
                continue;
            }
            let Some(mut generics) = self.again(generics_at, |p| p.parse_generics(false)) else {
                continue;
            };
            for &(_, from) in from_params {
                let (Some(ty), name) = (params[from].ty, params[from].name.clone()) else {
                    continue;
                };
                generics.push(self.value_generic(name, ty));
            }
            let name = Ident {
                name: som_lang::default_name(&format!("{}.{}", func.name, param.name)).into(),
                span: param.span,
            };
            let span = self.ast.exprs.span(default.value).clone();
            let func = Func {
                generics,
                returns: Some(default.ty),
                body: Some(default.value),
                when: self.when.conditions.clone(),
                ..signature(None, som_ast::Visibility::Private, name)
            };
            let id = self.ast.funcs.alloc(func, span);
            params[default.param].default = Some(id);
            made.push(id);
        }
        made
    }

    /// What `read` reads at token `at`, read again: a copy whose types are its own.
    pub(super) fn again<T>(&mut self, at: usize, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let end = std::mem::replace(&mut self.pos, at);
        self.skip_trivia();
        let errors = self.errors.len();
        let read = read(self);
        self.errors.truncate(errors);
        self.pos = end;
        read
    }

    /// Value parameter `name`, of its own copy of type `ty`, as each place a type is written has.
    fn value_generic(&mut self, name: Ident, ty: Id<TypeExpr>) -> Generic {
        let copy = self.ast.types[ty].clone();
        let span = self.ast.types.span(ty).clone();
        Generic {
            name,
            ty: Some(self.ast.types.alloc(copy, span)),
            bounds: Vec::new(),
            signature: None,
            default: None,
            from: None,
        }
    }

    /// `fn embed(path: string) -> [u8; @file_size(path)]`: each parameter its types name
    /// becomes a value parameter of the same name too, of its type, for the types to mean.
    /// The body still has the parameter. Which generic each became, and from which parameter.
    fn values_from_params(
        &mut self,
        generics: &mut Vec<Generic>,
        params: &[Param],
        returns: Option<Id<TypeExpr>>,
    ) -> Vec<(usize, usize)> {
        let mut named = Vec::new();
        for ty in params.iter().filter_map(|p| p.ty).chain(returns) {
            self.names_in_type(ty, &mut named);
        }
        let mut from = Vec::new();
        for (i, param) in params.iter().enumerate() {
            let name = &param.name.name;
            let Some(ty) = param.ty else { continue };
            if &**name == "self"
                || !named.contains(name)
                || generics.iter().any(|g| g.name.name == *name)
            {
                continue;
            }
            from.push((generics.len(), i));
            generics.push(self.value_generic(param.name.clone(), ty));
        }
        from
    }

    /// The plain names a type is made of: `path` in `[u8; @file_size(path)]`.
    fn names_in_type(&self, ty: Id<TypeExpr>, out: &mut Vec<Box<str>>) {
        let each = |types: &[Id<TypeExpr>], out: &mut Vec<Box<str>>| {
            for &t in types {
                self.names_in_type(t, out);
            }
        };
        match &self.ast.types[ty] {
            TypeExpr::Named { path, args } => {
                if path.segments.len() == 1 && args.is_empty() {
                    out.push(path.name().name.clone());
                }
                each(args, out);
            }
            TypeExpr::Call { args, .. } | TypeExpr::Any { args, .. } => each(args, out),
            TypeExpr::Tuple { elements, .. } => each(elements, out),
            TypeExpr::ConstField { object, .. } => each(&[*object], out),
            TypeExpr::Array { element, len } => each(&[*element, *len], out),
            TypeExpr::Binary { lhs, rhs, .. } => each(&[*lhs, *rhs], out),
            TypeExpr::PointerTo(to)
            | TypeExpr::Optional(to)
            | TypeExpr::Elements(to)
            | TypeExpr::Reference { to, .. }
            | TypeExpr::Slice { element: to, .. } => each(&[*to], out),
            TypeExpr::Failable { ok, errors } => {
                each(&[*ok], out);
                each(errors.as_deref().unwrap_or_default(), out);
            }
            TypeExpr::Fn { params, returns } => {
                each(params, out);
                each(returns.as_slice(), out);
            }
            TypeExpr::Unit
            | TypeExpr::Primitive(_)
            | TypeExpr::Pointer
            | TypeExpr::Infer
            | TypeExpr::Int(_)
            | TypeExpr::Bool(_) => {}
        }
    }

    /// `int sum(…)`, its return type at `ty_span`: reported, and read as the
    /// `fn sum(…) -> int` it means.
    fn report_c_style_fn(&mut self, name: &Ident, ty_span: Span) {
        let ty_text = ty_span.get_text();
        let before_name = Span {
            end: name.span.start,
            length: name.span.start_offset - ty_span.start_offset,
            ..ty_span.clone()
        };
        let returns = format!(" -> {ty_text}");
        let fix = Fix {
            title: msg!["change to ", code(format!("fn {}(…){returns}", name.name))],
            edits: vec![
                (before_name, "fn ".to_string()),
                (self.previous_span().after(), returns),
            ],
        };
        self.report(
            ty_span,
            msg![
                "som declares functions with ",
                code("fn"),
                ", with the return type after ",
                code("->")
            ],
            msg![
                "write it ",
                code(format!("fn {}(…) -> {ty_text}", name.name))
            ],
            Some(fix),
        );
    }

    /// `-> @impossible`, if it's there.
    pub(super) fn eat_never_returns(&mut self) -> bool {
        let never = self.at(TokenKind::Arrow) && self.builtin_ahead(1) == Some(Builtin::Impossible);
        if never {
            self.advance_by(2);
        }
        never
    }

    /// `-> Ret`, if it's there. A property's type goes after a `:`, as a field's does:
    /// `prop x: i32 = …`.
    fn parse_returns(&mut self, prop: bool, name: &Ident) -> Option<Option<Id<TypeExpr>>> {
        if prop && self.at(TokenKind::Arrow) {
            let span = self.current_span();
            self.advance();
            self.error_at(
                span,
                msg!["a property's type goes after a ", code(":")],
                msg![
                    "as a field's does: ",
                    code(format!("prop {}: …", name.name))
                ],
            );
            return Some(Some(self.parse_type()?));
        }
        if self.void_return() {
            return Some(None);
        }
        if self.eat(TokenKind::Arrow) || prop && self.eat(TokenKind::Colon) {
            return Some(Some(self.parse_type()?));
        }
        Some(None)
    }

    /// A block, or `= value;`, any expression, as in `fn double(x: i32) = x * 2;` and
    /// `prop x = self.values[0];`. `what` it's the body of, for errors.
    pub(super) fn parse_body(&mut self, what: &str) -> Option<Id<Expr>> {
        if !self.eat(TokenKind::Equals) {
            return self.parse_block();
        }
        let value = self.parse_expr()?;
        self.expect_terminator(format!("a semicolon after the {what}'s value"))?;
        Some(value)
    }

    /// The last line of a `@test` is a statement like those before it: it gives a `!` without
    /// saying so, and that isn't its last line's to give.
    fn drop_tail(&mut self, body: Id<Expr>) {
        let Expr::Block { value: Some(value), .. } = self.ast.exprs[body] else {
            return;
        };
        let span = self.ast.exprs.span(value).clone();
        let last = self.ast.stmts.alloc(Stmt::Expr(value), span);
        if let Expr::Block { stmts, value } = self.ast.exprs.get_mut(body) {
            stmts.push(last);
            *value = None;
        }
    }

    /// `fn f() -> bool { @if WEB { true } else { false } }`: a body ending in an `@if` with an
    /// `else`, each of whose branches ends in a value, gives that branch's value, as an `if`
    /// would. An `@if` is a statement, so each of those values is made its `return`.
    pub(super) fn settled_tail_returns(&mut self, body: Id<Expr>) {
        let Expr::Block { stmts, value: None } = &self.ast.exprs[body] else {
            return;
        };
        let Some(&last) = stmts.last() else {
            return;
        };
        let mut tails = Vec::new();
        if !self.settled_tails(last, &mut tails) {
            return;
        }
        for (stmt, value) in tails {
            *self.ast.stmts.get_mut(stmt) = Stmt::Return(Some(value));
        }
    }

    /// The statements ending each branch of `@if` `stmt`, each a value: `false` if one isn't,
    /// or it has no `else`.
    fn settled_tails(&self, stmt: Id<Stmt>, tails: &mut Vec<(Id<Stmt>, Id<Expr>)>) -> bool {
        if !self.ast.settled.contains(&stmt) {
            return false;
        }
        let Stmt::If {
            then,
            otherwise: Some(otherwise),
            ..
        } = &self.ast.stmts[stmt]
        else {
            return false;
        };
        [then, otherwise].into_iter().all(|branch| match branch.last() {
            Some(&tail) => match &self.ast.stmts[tail] {
                Stmt::Expr(value) => {
                    tails.push((tail, *value));
                    true
                }
                Stmt::If { .. } => self.settled_tails(tail, tails),
                _ => false,
            },
            None => false,
        })
    }

    /// A property's parameters, which aren't written: just `&self`. Ones written anyway are
    /// reported and skipped.
    pub(super) fn prop_params(&mut self, name: &Ident) -> Option<Vec<Param>> {
        if self.at(TokenKind::OpenParen) {
            let start = self.current_span();
            self.parse_params(false)?;
            let span = self.span_from(&start);
            self.error_at(
                span,
                "a property has no parameters",
                msg![
                    "its ",
                    code("self"),
                    " is always borrowed: ",
                    code(format!("prop {} -> …", name.name))
                ],
            );
        }
        let ty = self.self_type(Some(false), name.span.clone());
        Some(vec![Param {
            name: Ident {
                name: som_lang::SELF_VALUE.into(),
                span: name.span.clone(),
            },
            ty: Some(ty),
            out: false,
            mutable: false,
            default: None,
        }])
    }

    /// `Self`, or with `reference` saying whether it's mutable, `&Self` or `&mut Self`: the
    /// type of a `self`, `&self` or `&mut self` parameter, written at `span`.
    pub(super) fn self_type_in(&mut self, reference: Option<bool>, span: Span) -> Id<TypeExpr> {
        self.self_type(reference, span)
    }

    fn self_type(&mut self, reference: Option<bool>, span: Span) -> Id<TypeExpr> {
        let path = Path {
            segments: vec![Ident {
                name: som_lang::SELF_TYPE.into(),
                span: span.clone(),
            }],
            written: None,
        };
        let named = TypeExpr::Named {
            path,
            args: Vec::new(),
        };
        let to = self.ast.types.alloc(named, span.clone());
        match reference {
            Some(mutable) => {
                let reference = TypeExpr::Reference {
                    mutable,
                    lifetime: None,
                    to,
                };
                self.ast.types.alloc(reference, span)
            }
            None => to,
        }
    }

    /// `<T, N: usize, Other = Self>`, if it's there: a type parameter is a name, a value
    /// parameter a name and its type. Only a struct's or a trait's parameters can have a
    /// default, `with_defaults`.
    pub(super) fn parse_generics(&mut self, with_defaults: bool) -> Option<Vec<Generic>> {
        if !self.eat(TokenKind::LessThan) {
            return Some(Vec::new());
        }
        let mut defaulted = false;
        let params = self.parse_comma_list(TokenKind::GreaterThan, |p| {
            p.parse_generic(with_defaults, &mut defaulted)
        })?;
        self.expect(
            TokenKind::GreaterThan,
            "a closing angle bracket for type parameters",
        )?;
        Some(params)
    }

    /// `T`, `T is Hash + Eq` or `N: usize`: a type parameter, with what it has to be, or a value parameter and
    /// its type. `F is fn(&T) -> bool` is one that can be called so.
    pub(super) fn parse_param_said(&mut self, what: &str) -> Option<Generic> {
        let mut generic = Generic {
            name: self.parse_ident(what)?,
            ty: None,
            bounds: Vec::new(),
            signature: None,
            default: None,
            from: None,
        };
        if self.eat(TokenKind::Colon) {
            generic.ty = Some(self.parse_type()?);
        } else if self.ident_ahead(0) == Some(IS_KEYWORD) {
            self.advance();
            loop {
                if self.at(TokenKind::Fn) {
                    let at = self.current_span();
                    let written = self.parse_type()?;
                    if generic.signature.replace(written).is_some() {
                        self.error_at(
                            self.span_from(&at),
                            "a parameter is called one way",
                            "a second way to call it",
                        );
                    }
                } else if matches!(self.peek(), TokenKind::Primitive(_)) {
                    self.error_at(
                        self.current_span(),
                        msg![code(IS_KEYWORD), " names a trait, not one type"],
                        msg![
                            "an impl for this type alone names it: ",
                            code(format!("impl List<{}> {{ … }}", self.peek_token().text))
                        ],
                    );
                    self.advance();
                } else {
                    generic.bounds.push(self.parse_bound()?);
                }
                if !self.eat(TokenKind::Plus) {
                    break;
                }
            }
        }
        Some(generic)
    }

    fn parse_generic(&mut self, with_defaults: bool, defaulted: &mut bool) -> Option<Generic> {
        let generic = self.parse_param_said("a generic parameter name")?;
        let mut default = None;
        let at = self.current_span();
        if self.eat(TokenKind::Equals) {
            // A value parameter's is a value: `N: usize = 3`.
            default = Some(
                match generic.ty.is_some()
                    && matches!(
                        self.peek(),
                        TokenKind::Int | TokenKind::True | TokenKind::False
                    ) {
                    true => self.parse_value_expr("a default")?,
                    false => self.parse_type()?,
                },
            );
            if !with_defaults {
                self.error_at(
                    at.clone(),
                    "only a struct's or a trait's parameters have defaults",
                    "a default isn't allowed here",
                );
            }
            *defaulted = true;
        } else if *defaulted && with_defaults {
            // `<A = i32, B>`: which one does `<u8>` give?
            self.error_at(
                generic.name.span.clone(),
                "a parameter without a default can't come after one with a default",
                "give it a default, or move it before those that have one",
            );
        }
        Some(Generic { default, ..generic })
    }

    /// `Hash`, or a trait given arguments: `Call<&I::Item, bool>`.
    pub(super) fn parse_bound(&mut self) -> Option<Bound> {
        let start = self.current_span();
        // `@fields Eq`: a bound on each field.
        let on = match () {
            _ if self.at_builtin(Builtin::Fields) => BoundOn::Fields,
            _ if self.at_builtin(Builtin::PubFields) => BoundOn::PubFields,
            _ => BoundOn::Type,
        };
        if on != BoundOn::Type {
            self.advance();
        }
        // `T is enum`: the standard library's `Enum`, which every enum has, by its full name.
        let trait_ = if on == BoundOn::Type && self.at(TokenKind::Enum) {
            let span = self.current_span();
            self.advance();
            let segment = |name: &str| Ident {
                name: name.into(),
                span: span.clone(),
            };
            Path {
                segments: vec![
                    segment(som_lang::PRELUDE_MODULE),
                    segment(som_lang::LangTrait::Enum.name()),
                ],
                written: None,
            }
        } else {
            self.parse_path("a trait")?
        };
        let (args, assoc) = self.parse_bound_args()?;
        let span = self.span_from(&start);
        let as_type = (on == BoundOn::Type).then(|| {
            let named = som_ast::TypeExpr::Named {
                path: trait_.clone(),
                args: args.clone(),
            };
            self.ast.types.alloc(named, span.clone())
        });
        Some(Bound {
            trait_,
            args,
            assoc,
            span,
            on,
            as_type,
            from: None,
        })
    }

    /// A bound's `<…>`: its trait's arguments, then what it says its associated types are,
    /// `Iterator<Item = T>`.
    fn parse_bound_args(&mut self) -> Option<(Vec<Id<TypeExpr>>, Vec<(Ident, Id<TypeExpr>)>)> {
        let (mut args, mut assoc) = (Vec::new(), Vec::new());
        if !self.eat(TokenKind::LessThan) {
            return Some((args, assoc));
        }
        self.parse_comma_list(TokenKind::GreaterThan, |p| {
            if p.at(TokenKind::Ident) && p.peek_nth(1) == TokenKind::Equals {
                let name = p.parse_ident("an associated type")?;
                p.advance();
                assoc.push((name, p.parse_type()?));
            } else {
                args.push(p.parse_type_arg()?);
            }
            Some(())
        })?;
        self.expect(
            TokenKind::GreaterThan,
            "a closing angle bracket for the bound's arguments",
        )?;
        Some((args, assoc))
    }

    /// `(a: i32, b)`. Extern functions must annotate every parameter, and may end with
    /// `...` to take extra arguments, like C's `printf`; the `bool` says whether they do.
    pub(super) fn parse_params(&mut self, is_extern: bool) -> Option<(Vec<Param>, bool)> {
        self.with_flag(|c| &mut c.params, true, |p| p.parse_params_in(is_extern))
    }

    fn parse_params_in(&mut self, is_extern: bool) -> Option<(Vec<Param>, bool)> {
        self.expect(TokenKind::OpenParen, "a list of function parameters")?;
        let mut params: Vec<Param> = Vec::new();
        let mut defaults: Vec<ParamDefault> = Vec::new();
        let mut variadic = false;
        while !self.at(TokenKind::CloseParen) && !self.at_eof() {
            if self.at(TokenKind::Ellipsis) {
                variadic = self.parse_ellipsis(is_extern, params.is_empty())?;
                break;
            }
            params.push(match self.type_first_param() {
                true => self.parse_type_first_param()?,
                false => {
                    let (param, ty_at) = self.parse_param(is_extern)?;
                    let default = self.parse_param_default(&param, params.len(), ty_at, is_extern)?;
                    if default.is_none() && !defaults.is_empty() {
                        // `f(a = 1, b)`: which one does `f(2)` give?
                        self.error_at(
                            param.name.span.clone(),
                            "a parameter without a default can't come after one with a default",
                            "give it a default, or move it before those that have one",
                        );
                    }
                    defaults.extend(default);
                    param
                }
            });
            if !self.list_continues(TokenKind::CloseParen) {
                break;
            }
        }
        self.expect(
            TokenKind::CloseParen,
            "a closing parenthesis after function parameters",
        )?;
        self.param_defaults = defaults;
        Some((params, variadic))
    }

    /// `= 800` after `param`, the `index`th One that can't have a default is
    /// reported, and read as having none.
    fn parse_param_default(
        &mut self,
        param: &Param,
        index: usize,
        ty_at: usize,
        is_extern: bool,
    ) -> Option<Option<ParamDefault>> {
        let at = self.current_span();
        if !self.eat(TokenKind::Equals) {
            return Some(None);
        }
        let value = self.parse_expr()?;
        let name = &param.name.name;
        let wrong = match param.ty {
            _ if &**name == som_lang::SELF_VALUE => msg!["it's what the method is called on"],
            _ if param.out => msg!["it's a variable of the caller's, for the function to fill in"],
            _ if is_extern => msg!["an extern function is called as C declares it"],
            None => msg!["write its type: ", code(format!("{name}: … = …"))],
            Some(_) => {
                // The function's own copy of the type: its generics are its own.
                let ty = self.again(ty_at, |p| p.parse_type())?;
                return Some(Some(ParamDefault { param: index, value, ty }));
            }
        };
        self.error_at(at, msg![code(name), " can't have a default"], wrong);
        Some(None)
    }

    /// `...`, at it: whether the function takes extra arguments.
    fn parse_ellipsis(&mut self, is_extern: bool, first: bool) -> Option<bool> {
        let span = self.current_span();
        self.advance();
        let mut variadic = false;
        if !is_extern {
            self.error_at(
                span,
                "only extern functions can take extra arguments",
                "`...` isn't allowed here",
            );
        } else if first {
            self.error_at(
                span,
                msg!["a ", code("..."), " needs a parameter before it"],
                "C requires one",
            );
        } else {
            variadic = true;
        }
        if !self.at(TokenKind::CloseParen) {
            self.error_missing(
                msg![code("..."), " must come last"],
                "a closing parenthesis",
            );
            return None;
        }
        Some(variadic)
    }

    /// At `string name`: another language's order, the type first.
    fn type_first_param(&self) -> bool {
        (self.at(TokenKind::Ident) || primitive(self.peek()).is_some())
            && self.peek_nth(1) == TokenKind::Ident
            && matches!(self.peek_nth(2), TokenKind::Comma | TokenKind::CloseParen)
    }

    /// `string name`: reported, and read as the `name: string` it means.
    fn parse_type_first_param(&mut self) -> Option<Param> {
        let start = self.current_span();
        let ty = self.parse_type()?;
        let ty_text = self.span_from(&start).get_text();
        let name = self.parse_ident("a function parameter name")?;
        let span = self.span_from(&start);
        let fixed = format!("{}: {ty_text}", name.name);
        self.error(
            span.clone(),
            msg!["som writes a parameter's name first, then its type"],
            msg!["write it ", code(&fixed)],
            Some(Fix::change_to(span, fixed)),
        );
        Some(Param {
            name,
            ty: Some(ty),
            out: false,
            mutable: false,
            default: None,
        })
    }

    /// The parameter, and the token its type starts at, where it's written after a `:`.
    fn parse_param(&mut self, is_extern: bool) -> Option<(Param, usize)> {
        // `&self` and `&mut self`: short for `self: &Self` and `self: &mut Self`.
        let reference = (self.at(TokenKind::Ampersand)
            && (self.self_ahead(1) || self.peek_nth(1) == TokenKind::Mut && self.self_ahead(2)))
        .then(|| {
            let start = self.current_span();
            self.advance();
            (self.eat(TokenKind::Mut), start)
        });
        let out = reference.is_none() && self.eat(TokenKind::Out);
        let mutable = reference.is_none() && !out && self.eat(TokenKind::Mut);
        let name = match self.at(TokenKind::SelfValue) {
            true => self.parse_self(),
            false => self.parse_ident("a function parameter name")?,
        };
        let is_self = &*name.name == som_lang::SELF_VALUE;
        let shorthand = reference.is_some() || is_self && !self.at(TokenKind::Colon);
        if shorthand && !self.ctx.impl_block {
            let span = match &reference {
                Some((_, start)) => self.span_from(start),
                None => name.span.clone(),
            };
            self.error_self_outside_method(span);
        }
        let ty_at = self.pos + 1;
        let ty = if let Some((mutable, start)) = reference {
            Some(self.self_type(Some(mutable), self.span_from(&start)))
        } else if is_extern {
            self.expect(TokenKind::Colon, "a colon after function parameter name")?;
            Some(self.parse_type()?)
        } else if self.eat(TokenKind::Colon) {
            Some(self.parse_type()?)
        } else if is_self {
            // `self` and `mut self`: short for `self: Self`.
            Some(self.self_type(None, name.span.clone()))
        } else {
            None
        };
        let param = Param {
            name,
            ty,
            out,
            mutable,
            default: None,
        };
        Some((param, ty_at))
    }

    fn error_self_outside_method(&mut self, span: Span) {
        self.error_at(
            span,
            msg![code("self"), " only exists in methods"],
            msg![
                "a method is written in an ",
                code("impl"),
                " or ",
                code("trait"),
                " block"
            ],
        );
    }
}
