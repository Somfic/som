use som_ast::{BinOp, Expr, Func, Id, Primitive, Span, TypeExpr};
use som_base::message;
use som_resolve::{DefId, DefKind};

use super::Checker;
use crate::Signature;
use crate::error::{ArgCount, TypeError};
use crate::ty::{Ty, TypeCall, TypeId, Value};
use std::collections::HashMap;
use crate::unify::VarKind;

impl Checker<'_> {
    pub(super) fn lower(&mut self, id: Id<TypeExpr>) -> TypeId {
        let ty = match &self.ast.types[id] {
            TypeExpr::Unit => Ty::Unit,
            // Old spelling of `string`: reported, then read as one.
            TypeExpr::Primitive(Primitive::Str) => {
                self.errors.push(TypeError::StrIsString {
                    span: self.ast.types.span(id).clone(),
                });
                return self.u.table.text;
            }
            TypeExpr::Primitive(p) => Ty::from_primitive(*p),
            TypeExpr::Pointer => Ty::Pointer,
            TypeExpr::Infer => return self.u.fresh(VarKind::Any),
            TypeExpr::Any { path, args } => self.lower_any(id, path, args),
            TypeExpr::PointerTo(to) => match self.ast.types[*to] {
                TypeExpr::Elements(element) => Ty::PtrSlice(self.lower(element)),
                _ => Ty::Ptr(self.lower(*to)),
            },
            TypeExpr::Named { args, .. } => match self
                .names
                .ty(id)
                .map(|def| (def, self.names.def(def).kind.clone()))
            {
                Some((def, DefKind::Struct(s))) => {
                    let span = self.ast.types.span(id).clone();
                    Ty::Struct(def, self.lower_args(def, s, args, span))
                }
                // A type of its own, with no fields: what it's made like is in `distinct`, in
                // terms of its parameters, if it has any: `Color<4>`, or `Color` as `Color<3>`.
                Some((def, DefKind::Distinct { .. })) => {
                    let span = self.ast.types.span(id).clone();
                    Ty::Struct(def, self.distinct_args(def, args, span))
                }
                Some((def, _))
                    if self.names.is_value_param(def)
                        || matches!(self.names.def(def).kind, DefKind::Const(_)) =>
                {
                    self.errors.push(TypeError::ValueAsType {
                        what: message::var(&*self.names.def(def).name).into(),
                        span: self.ast.types.span(id).clone(),
                    });
                    Ty::Error
                }
                // Checking one instance: what it stands for there.
                Some((def, DefKind::TypeParam { .. } | DefKind::ImplParam { .. }))
                    if let Some(&ty) = self.bound.get(&def) =>
                {
                    return ty;
                }
                Some((
                    def,
                    DefKind::TypeParam { .. }
                    | DefKind::StructParam { .. }
                    | DefKind::TraitParam { .. },
                )) => Ty::Param(def),
                Some((def, DefKind::ImplParam { .. })) => Ty::Param(def),
                Some((def, DefKind::AliasParam { .. })) => match self.alias_args.get(&def) {
                    Some(&ty) => return ty,
                    None => Ty::Param(def),
                },
                Some((_, DefKind::SelfType { impl_ })) => return self.self_type(impl_),
                Some((_, DefKind::ImplType { impl_, index })) => {
                    return self.impl_type(impl_, index);
                }
                Some((_, DefKind::AssocType { trait_, index })) => {
                    let base = self.names.projection_base(id);
                    return self.assoc_type(base, trait_, index);
                }
                Some((def, DefKind::Alias { ty })) => return self.lower_alias(id, def, ty, args),
                _ => Ty::Error, // already reported by the resolver
            },
            // `&str` from before strings were slices.
            TypeExpr::Reference { to, .. }
                if matches!(self.ast.types[*to], TypeExpr::Primitive(Primitive::Str)) =>
            {
                self.errors.push(TypeError::StrIsString {
                    span: self.ast.types.span(id).clone(),
                });
                return self.u.table.text;
            }
            TypeExpr::Reference { mutable, to, .. } => {
                let to = self.lower(*to);
                Ty::Ref {
                    mutable: *mutable,
                    to,
                }
            }
            TypeExpr::Optional(inner) => Ty::Optional(self.lower(*inner)),
            // `T!` is the standard library's `Outcome<T>`. The types it says it fails with are
            // checked to be types; what's done with them is up to the function giving it.
            TypeExpr::Failable { ok, errors } => {
                let ok = self.lower(*ok);
                for &error in errors.iter().flatten() {
                    self.lower(error);
                }
                match self.names.lang_struct(som_lang::LangStruct::Outcome) {
                    Some(outcome) => Ty::Struct(outcome, vec![ok]),
                    None => Ty::Error,
                }
            }
            // `(w: A, h: B)` is the standard library's `Tuple2<"w", "h", A, B>`.
            TypeExpr::Tuple { elements, names } => {
                let elements: Vec<TypeId> = elements.iter().map(|&e| self.lower(e)).collect();
                let names = self.tuple_name_types(names, elements.len());
                let tuple = som_lang::LangStruct::tuple(elements.len())
                    .and_then(|lang| self.names.lang_struct(lang));
                match tuple {
                    Some(tuple) => Ty::Struct(tuple, names.into_iter().chain(elements).collect()),
                    None => Ty::Error,
                }
            }
            TypeExpr::Array { element, len } => Ty::Array {
                element: self.lower(*element),
                len: self.lower_value(*len, None),
            },
            TypeExpr::Int(_)
            | TypeExpr::Bool(_)
            | TypeExpr::Binary { .. }
            | TypeExpr::Call { .. }
            | TypeExpr::ConstField { .. } => {
                self.errors.push(TypeError::ValueAsType {
                    what: message::code(self.ast.type_text(id)).into(),
                    span: self.ast.types.span(id).clone(),
                });
                Ty::Error
            }
            TypeExpr::Elements(element) => Ty::Slice(self.lower(*element)),
            TypeExpr::Slice { element, mutable } => {
                let element = self.lower(*element);
                let slice = self.u.intern(Ty::Slice(element));
                Ty::Ref {
                    mutable: *mutable,
                    to: slice,
                }
            }
            TypeExpr::Fn { params, returns } => {
                let params = params.iter().map(|&p| self.lower(p)).collect();
                let ret = match returns {
                    Some(r) => self.lower(*r),
                    None => self.u.table.unit,
                };
                Ty::Fn { params, ret }
            }
        };
        self.u.intern(ty)
    }

    fn lower_alias(
        &mut self,
        id: Id<TypeExpr>,
        def: DefId,
        ty: Id<TypeExpr>,
        args: &[Id<TypeExpr>],
    ) -> TypeId {
        let params = self.names.alias_params(def).to_vec();
        let span = self.ast.types.span(id).clone();
        // `Vector3` in a `let` annotation: what its arguments are is worked out from the value.
        let args: Vec<TypeId> =
            if args.is_empty() && !params.is_empty() && self.hints.omitted_args_ok {
                (0..params.len())
                    .map(|_| self.u.fresh(VarKind::Any))
                    .collect()
            } else if args.len() != params.len() {
                args.iter().for_each(|&a| {
                    self.lower_arg(a, None);
                });
                self.errors.push(TypeError::WrongTypeArgCount {
                    name: self.names.def(def).name.to_string(),
                    expected: params.len(),
                    found: args.len(),
                    span,
                });
                return self.u.table.error;
            } else {
                (args.iter().zip(&params))
                    .map(|(&arg, &param)| self.lower_arg(arg, Some(param)))
                    .collect()
            };

        if self.expanding.contains(&def) {
            let start = self.expanding.iter().position(|&d| d == def).unwrap_or(0);
            // Report each alias in the cycle once, at its own definition.
            for &alias in &self.expanding[start..] {
                if self.cyclic.insert(alias) {
                    let alias = self.names.def(alias);
                    self.errors.push(TypeError::AliasCycle {
                        name: alias.name.to_string(),
                        span: alias.span.clone(),
                    });
                }
            }
            return self.u.table.error;
        }
        if self.cyclic.contains(&def) {
            return self.u.table.error;
        }
        let lowered = self.expand_alias(def, ty, &params, &args);
        if self.cyclic.contains(&def) {
            return self.u.table.error;
        }
        lowered
    }

    fn expand_alias(
        &mut self,
        def: DefId,
        ty: Id<TypeExpr>,
        params: &[DefId],
        args: &[TypeId],
    ) -> TypeId {
        let outer: Vec<_> = (params.iter().zip(args))
            .map(|(&param, &arg)| (param, self.alias_args.insert(param, arg)))
            .collect();
        // What it stands for is written out in full; nothing in it can be left out.
        let omitted = std::mem::take(&mut self.hints.omitted_args_ok);
        self.expanding.push(def);
        let lowered = self.lower(ty);
        self.expanding.pop();
        self.hints.omitted_args_ok = omitted;
        for (param, outer) in outer {
            match outer {
                Some(ty) => self.alias_args.insert(param, ty),
                None => self.alias_args.remove(&param),
            };
        }
        lowered
    }

    /// An alias naming a struct in an expression, `Vector3::zero()`: its parameters start
    /// unknown, for the value to decide.
    pub(super) fn alias_value(&mut self, def: DefId) -> TypeId {
        let DefKind::Alias { ty } = self.names.def(def).kind else {
            return self.u.table.error;
        };
        if self.cyclic.contains(&def) {
            return self.u.table.error;
        }
        let params = self.names.alias_params(def).to_vec();
        let args: Vec<TypeId> = params.iter().map(|_| self.u.fresh(VarKind::Any)).collect();
        self.expand_alias(def, ty, &params, &args)
    }

    /// The type `func`'s impl block is for; the block's parameters are the first of `type_args`.
    pub(super) fn owner_type(&mut self, func: Id<Func>, type_args: &[TypeId]) -> Option<TypeId> {
        let index = self.names.impl_of(func)?;
        let info = self.impls.list.get(index)?;
        let target = info.target?;
        let args = type_args.get(..info.params.len())?;
        let subst = info.subst(args);
        Some(crate::impls::substitute(&mut self.u.table, target, &subst))
    }

    /// `Alloc<i32>::with_capacity(10)`: the type `func` is a function of, with the arguments
    /// written for it, has to be the type its impl block is for.
    pub(super) fn fit_owner_args(
        &mut self,
        id: Id<Expr>,
        callee: &som_ast::Path,
        func: Id<Func>,
        type_args: &[TypeId],
        written: &[Id<TypeExpr>],
    ) {
        let def = self.names.func(func);
        if let Some(ty) = self.owner_written(id, callee, def, written)
            && let Some(target) = self.owner_type(func, type_args)
            && self.u.unify(target, ty).is_err()
        {
            self.mismatch(target, ty, self.span(id), None);
        }
    }

    /// `Alloc<i32>` in `Alloc<i32>::with_capacity(10)`. `None` if none is written, or, with an
    /// error, if `def` isn't a struct's function.
    pub(super) fn owner_written(
        &mut self,
        id: Id<Expr>,
        callee: &som_ast::Path,
        def: DefId,
        written: &[Id<TypeExpr>],
    ) -> Option<TypeId> {
        if written.is_empty() {
            return None;
        }
        let DefKind::Func(func) = self.names.def(def).kind else {
            return None;
        };
        let owner = (self.names.impl_of(func))
            .and_then(|i| self.names.impls[i].owner)
            .filter(|&def| matches!(self.names.def(def).kind, DefKind::Struct(_)));
        let Some(owner) = owner else {
            written.iter().for_each(|&t| {
                self.lower_arg(t, None);
            });
            let path = &callee.segments[..callee.segments.len() - 1];
            self.errors.push(TypeError::WrongTypeArgCount {
                name: path.iter().map(|s| &*s.name).collect::<Vec<_>>().join("::"),
                expected: 0,
                found: written.len(),
                span: self.span(id),
            });
            return None;
        };
        let DefKind::Struct(s) = self.names.def(owner).kind else {
            unreachable!("filtered to structs")
        };
        let args = self.lower_args(owner, s, written, self.span(id));
        Some(self.u.intern(Ty::Struct(owner, args)))
    }

    /// The struct function `def` is in an `impl` of, with its parameters' defaults, and unknowns
    /// for those without one: `Matrix<_, _, f32>` for a `Matrix<C, R, T = f32>`. `None` if none
    /// has a default.
    pub(super) fn owner_by_defaults(&mut self, def: DefId) -> Option<TypeId> {
        let DefKind::Func(func) = self.names.def(def).kind else {
            return None;
        };
        let owner = self.names.impls[self.names.impl_of(func)?].owner?;
        let DefKind::Struct(s) = self.names.def(owner).kind else {
            return None;
        };
        let defaults: Vec<Option<Id<TypeExpr>>> = (self.ast.structs[s].generics.iter())
            .map(|g| g.default)
            .collect();
        if defaults.iter().all(Option::is_none) {
            return None;
        }
        let params = self.names.struct_params(s).to_vec();
        let args = (params.into_iter().zip(defaults))
            .map(|(param, default)| {
                // One in terms of another parameter, `B = A`, says nothing on its own.
                (default.map(|d| self.lower_arg(d, Some(param))))
                    .filter(|&ty| !self.has_params(ty))
                    .unwrap_or_else(|| self.u.fresh(VarKind::Any))
            })
            .collect();
        Some(self.u.intern(Ty::Struct(owner, args)))
    }

    /// `ty`, of expression `id`, has to be the type of the alias its path names a struct
    /// through, if it does: `Vector3::zero()` is a `Vector<3, f32>`.
    pub(super) fn fit_alias(&mut self, id: Id<Expr>, ty: TypeId) {
        let Some(alias) = self.names.expr_alias(id) else {
            return;
        };
        let aliased = self.alias_value(alias);
        if self.u.unify(aliased, ty).is_err() {
            self.mismatch(aliased, ty, self.span(id), None);
        }
    }

    pub(super) fn lower_args(
        &mut self,
        def: DefId,
        s: som_ast::Id<som_ast::Struct>,
        args: &[Id<TypeExpr>],
        span: Span,
    ) -> Vec<TypeId> {
        let params = self.names.struct_params(s);
        let defaults: Vec<Option<Id<TypeExpr>>> = (self.ast.structs[s].generics.iter())
            .map(|g| g.default)
            .collect();
        // `List` in a `let` annotation: what they are is worked out from the value. One whose
        // every parameter has a default, `shader::Texture`, is that type, as it is anywhere.
        if args.is_empty()
            && !params.is_empty()
            && self.hints.omitted_args_ok
            && defaults.iter().any(Option::is_none)
        {
            return (0..params.len())
                .map(|_| self.u.fresh(VarKind::Any))
                .collect();
        }
        let params = params.to_vec();
        self.place_and_fill(def, &params, &defaults, args, span)
    }

    /// Distinct type `def`'s arguments as written, `args`, and its defaults for the rest.
    pub(super) fn distinct_args(
        &mut self,
        def: DefId,
        args: &[Id<TypeExpr>],
        span: Span,
    ) -> Vec<TypeId> {
        let Some((params, defaults)) = self.distinct_params.get(&def).cloned() else {
            return Vec::new();
        };
        self.place_and_fill(def, &params, &defaults, args, span)
    }

    /// `args` for `params`, each placed by [`Self::placed`], and the defaults for the rest.
    fn place_and_fill(
        &mut self,
        def: DefId,
        params: &[DefId],
        defaults: &[Option<Id<TypeExpr>>],
        args: &[Id<TypeExpr>],
        span: Span,
    ) -> Vec<TypeId> {
        let required = defaults.iter().take_while(|d| d.is_none()).count();
        let placed = match self.placed(params, args) {
            Some(placed)
                if (placed.iter().zip(defaults)).all(|(arg, default)| arg.is_some() || default.is_some()) =>
            {
                placed
            }
            Some(_) | None if args.len() < required || args.len() > params.len() => {
                args.iter().for_each(|&a| {
                    self.lower_arg(a, None);
                });
                self.wrong_arg_count(def, required, params.len(), args.len(), span);
                return vec![self.u.table.error; params.len()];
            }
            // Two for one parameter: said by `placed`.
            _ => return vec![self.u.table.error; params.len()],
        };
        self.filled(params, defaults, &placed)
    }

    /// Which parameter each of `args` is for. One naming an enum's variant is for the value
    /// parameter of that enum's type, wherever it's written, as long as only one parameter is
    /// of it: so `Color<Linear>` of `Color<A: Alpha = Opaque, S: ColorSpace = Screen>` is its
    /// `S`, its `A` left to the default. The rest go in order, to the parameters still free.
    /// `None` if two are for one parameter, said here, or there are more than parameters.
    fn placed(&mut self, params: &[DefId], args: &[Id<TypeExpr>]) -> Option<Vec<Option<Id<TypeExpr>>>> {
        let mut placed: Vec<Option<Id<TypeExpr>>> = vec![None; params.len()];
        let mut in_order = Vec::new();
        for &arg in args {
            let Some(index) = self.param_of_variant(params, arg) else {
                in_order.push(arg);
                continue;
            };
            if let Some(first) = placed[index] {
                self.errors.push(TypeError::TypeArgTwice {
                    param: self.names.def(params[index]).name.to_string(),
                    first: self.ast.types.span(first).clone(),
                    span: self.ast.types.span(arg).clone(),
                });
                return None;
            }
            placed[index] = Some(arg);
        }
        for arg in in_order {
            let free = placed.iter().position(Option::is_none)?;
            placed[free] = Some(arg);
        }
        Some(placed)
    }

    /// The one parameter of `params` whose type is the enum `arg` names a variant of.
    fn param_of_variant(&self, params: &[DefId], arg: Id<TypeExpr>) -> Option<usize> {
        let TypeExpr::Named { ref args, .. } = self.ast.types[arg] else {
            return None;
        };
        let def = self.names.ty(arg).filter(|_| args.is_empty())?;
        let DefKind::Variant { strukt, .. } = self.names.def(def).kind else {
            return None;
        };
        let enum_ = self.names.strukt(strukt);
        let mut of_it = (params.iter().enumerate()).filter(|&(_, p)| {
            (self.value_params.get(p)).is_some_and(|&ty| {
                matches!(self.u.table.get(ty), Ty::Struct(d, _) if *d == enum_)
            })
        });
        let (index, _) = of_it.next()?;
        // Two parameters of the enum: which one isn't said, so it goes in order.
        of_it.next().is_none().then_some(index)
    }

    /// Each parameter's argument, `placed`, or its default for one left out. A default can
    /// name the parameters before it: `B` in `struct Pair<A, B = A>` is `A`'s argument.
    fn filled(
        &mut self,
        params: &[DefId],
        defaults: &[Option<Id<TypeExpr>>],
        placed: &[Option<Id<TypeExpr>>],
    ) -> Vec<TypeId> {
        let mut given = Vec::with_capacity(params.len());
        for (index, &param) in params.iter().enumerate() {
            let ty = match placed[index].or(defaults[index]) {
                Some(arg) if placed[index].is_some() => self.lower_arg(arg, Some(param)),
                Some(default) => {
                    let ty = self.lower_arg(default, Some(param));
                    let subst: Vec<(DefId, TypeId)> =
                        params.iter().copied().zip(given.iter().copied()).collect();
                    self.substitute(ty, &subst)
                }
                None => self.u.table.error,
            };
            given.push(ty);
        }
        given
    }

    /// Defaults can name the parameters before them: `B` in `struct Pair<A, B = A>` is `A`'s
    /// argument if it's left out.
    pub(super) fn with_defaults(
        &mut self,
        params: &[DefId],
        defaults: &[Option<Id<TypeExpr>>],
        mut given: Vec<TypeId>,
    ) -> Vec<TypeId> {
        for index in given.len()..params.len() {
            let Some(default) = defaults.get(index).copied().flatten() else {
                given.push(self.u.table.error);
                continue;
            };
            // A value parameter's is a value, `3`.
            let ty = self.lower_arg(default, Some(params[index]));
            let subst: Vec<(DefId, TypeId)> =
                params.iter().copied().zip(given.iter().copied()).collect();
            let ty = self.substitute(ty, &subst);
            given.push(ty);
        }
        given
    }

    pub(super) fn wrong_arg_count(
        &mut self,
        def: DefId,
        required: usize,
        most: usize,
        found: usize,
        span: Span,
    ) {
        let name = self.names.def(def).name.to_string();
        self.errors.push(match required == most {
            true => TypeError::WrongTypeArgCount {
                name,
                expected: most,
                found,
                span,
            },
            false => TypeError::WrongTypeArgRange {
                name,
                required,
                most,
                found,
                span,
            },
        });
    }

    fn lower_arg(&mut self, arg: Id<TypeExpr>, param: Option<DefId>) -> TypeId {
        match param.and_then(|p| self.value_params.get(&p).copied()) {
            Some(ty) => self.lower_value(arg, Some(ty)),
            None => self.lower(arg),
        }
    }

    /// A value in a type argument's place; with no `expected`, an array length of any integer
    /// type.
    pub(super) fn lower_value(&mut self, id: Id<TypeExpr>, expected: Option<TypeId>) -> TypeId {
        let span = self.ast.types.span(id).clone();
        let error = self.u.table.error;
        let (value, found) = match self.ast.types[id] {
            TypeExpr::Int(n) => return self.lower_number(n, expected, span),
            TypeExpr::Named { ref args, .. }
                if args.is_empty()
                    && let Some(def) = self.names.ty(id)
                    && let DefKind::Const(c) = self.names.def(def).kind =>
            {
                let number = match self.known.get(c) {
                    Some(crate::ConstValue::Int(n)) => Some(n),
                    Some(_) => None,
                    None => self.const_number(self.ast.consts[c].value),
                };
                return match number {
                    Some(n) if n >= 0 => self.lower_number(n as u128, expected, span),
                    // Worked out by running code, not yet: checked again once it is.
                    None if self.need(c) => error,
                    _ => {
                        self.errors.push(TypeError::ConstNotCount {
                            name: self.names.def(def).name.to_string(),
                            span,
                            defined_at: self.names.def(def).span.clone(),
                        });
                        error
                    }
                };
            }
            TypeExpr::Bool(b) => (Ty::Value(Value::Bool(b)), self.u.table.bool),
            TypeExpr::Call { ref args, .. } => return self.lower_call(id, args, expected),
            TypeExpr::ConstField { object, ref field } => {
                return match self.const_field_number(object, field) {
                    Some(n) if n >= 0 => self.lower_number(n as u128, expected, span),
                    _ => {
                        self.errors.push(TypeError::ConstNotCount {
                            name: self.ast.type_text(id),
                            span,
                            defined_at: (self.names.ty(object))
                                .map(|def| self.names.def(def).span.clone())
                                .unwrap_or_else(|| self.ast.types.span(object).clone()),
                        });
                        error
                    }
                };
            }
            TypeExpr::Binary { op, lhs, rhs } => {
                if let Some(ty) = expected
                    && !matches!(self.u.get(ty), Ty::Int(_) | Ty::Error)
                {
                    let found = self.u.fresh(VarKind::Integer);
                    self.mismatch(ty, found, span, None);
                    return error;
                }
                let (lhs, rhs) = (
                    self.lower_value(lhs, expected),
                    self.lower_value(rhs, expected),
                );
                if lhs == error || rhs == error {
                    return error;
                }
                let ty = match op {
                    BinOp::Multiply => Ty::Mul(lhs, rhs),
                    _ => Ty::Add(lhs, rhs),
                };
                let ty = self.u.intern(ty);
                return self.u.normalize(ty);
            }
            TypeExpr::Named { ref args, .. }
                if args.is_empty()
                    && let Some(def) = self.names.ty(id)
                    && let Some(&value) = self.alias_args.get(&def) =>
            {
                return value;
            }
            // Checking one instance: the number it stands for there.
            TypeExpr::Named { ref args, .. }
                if args.is_empty()
                    && let Some(def) = self.names.ty(id)
                    && let Some(&ty) = self.bound.get(&def) =>
            {
                return ty;
            }
            TypeExpr::Named { ref args, .. }
                if args.is_empty()
                    && let Some(def) = self.names.ty(id)
                    && let Some(&ty) = self.value_params.get(&def) =>
            {
                (Ty::Param(def), ty)
            }
            // `File<Open>` of `S is FileState`: one of an enum's variants, which is of the enum.
            TypeExpr::Named { ref args, .. }
                if args.is_empty()
                    && let Some(def) = self.names.ty(id)
                    && let DefKind::Variant { strukt, .. } = self.names.def(def).kind =>
            {
                let enum_ = self
                    .u
                    .intern(Ty::Struct(self.names.strukt(strukt), Vec::new()));
                (Ty::Value(Value::Variant(def)), enum_)
            }
            // Already reported by the resolver.
            TypeExpr::Named { .. } if self.names.ty(id).is_none() => return error,
            _ => {
                let what = message::code(self.ast.type_text(id)).into();
                let ty = expected.map(|ty| self.describe(ty));
                self.errors.push(TypeError::TypeAsValue { what, ty, span });
                return error;
            }
        };
        // An array's length can be any integer.
        let fits = match expected {
            Some(expected) => self.u.unify(expected, found).is_ok(),
            None => {
                matches!(self.u.get(found), Ty::Int(_) | Ty::Error)
                    || matches!(
                        self.u.var_kind(found),
                        Some(VarKind::Int | VarKind::Integer)
                    )
            }
        };
        if !fits {
            let expected = expected.unwrap_or(self.u.table.usize);
            self.mismatch(expected, found, span, None);
            return error;
        }
        self.u.intern(value)
    }

    /// `@channels(A)`, with no `expected`, an array length. Once its arguments are all known,
    /// it's the value it gives, worked out by running it (see [`crate::TypeTable::normalize`]).
    fn lower_call(
        &mut self,
        id: Id<TypeExpr>,
        args: &[Id<TypeExpr>],
        expected: Option<TypeId>,
    ) -> TypeId {
        let span = self.ast.types.span(id).clone();
        let error = self.u.table.error;
        // Not found is already reported by the resolver.
        let signature = (self.names.ty(id)).and_then(|def| {
            let (params, ret) = self.type_call_signature(def, span.clone())?;
            Some((def, params, ret))
        });
        let Some((def, params, ret)) = signature else {
            args.iter().for_each(|&a| {
                self.lower_value(a, None);
            });
            return error;
        };
        if args.len() != params.len() {
            args.iter().for_each(|&a| {
                self.lower_value(a, None);
            });
            self.errors.push(TypeError::WrongArgCount {
                name: self.names.def(def).name.to_string(),
                takes: ArgCount::exactly(params.len()),
                found: args.len(),
                span,
            });
            return error;
        }
        let args: Vec<TypeId> = (args.iter().zip(&params))
            .map(|(&arg, &param)| self.lower_value(arg, Some(param)))
            .collect();
        let gives = self.u.get(ret).clone();
        if !matches!(gives, Ty::Int(_) | Ty::Bool | Ty::Error) && !self.is_plain_enum(&gives) {
            self.errors.push(TypeError::TypeCallNotValue {
                call: self.ast.type_text(id)[1..].to_string(),
                gives: self.describe(ret),
                span,
            });
            return error;
        }
        // An array's length can be any integer.
        let fits = match expected {
            Some(expected) => self.u.unify(expected, ret).is_ok(),
            None => matches!(gives, Ty::Int(_) | Ty::Error),
        };
        if !fits {
            let expected = expected.unwrap_or(self.u.table.usize);
            self.mismatch(expected, ret, span, None);
            return error;
        }
        if args.contains(&error) {
            return error;
        }
        let call = self.u.intern(Ty::Call(def, args));
        if let Some(known) = self.u.table.type_call(call) {
            self.u.table.note_call(known, span);
        }
        self.u.normalize(call)
    }

    /// What function `def` takes and gives, to be called in a type: one that isn't generic,
    /// with its parameters' types and what it gives written out. `None`, said, if it isn't.
    fn type_call_signature(&mut self, def: DefId, span: Span) -> Option<(Vec<TypeId>, TypeId)> {
        let name = self.names.def(def).name.to_string();
        let not = |why| TypeError::TypeCallNotFunction {
            name: name.clone(),
            why,
            span: span.clone(),
        };
        let DefKind::Func(func) = self.names.def(def).kind else {
            self.errors.push(not("not a function"));
            return None;
        };
        if !self.names.type_params(func).is_empty() {
            self.errors.push(not("a generic function"));
            return None;
        }
        let ast_func = &self.ast.funcs[func];
        let written: Option<Vec<Id<TypeExpr>>> = ast_func.params.iter().map(|p| p.ty).collect();
        let (Some(written), Some(returns)) = (written, ast_func.returns) else {
            self.errors.push(not("what it takes or returns isn't written out"));
            return None;
        };
        // Its own signature calling it: `fn f(cells: [u8; @f(1)])`.
        if self.calling.contains(&func) {
            self.errors.push(TypeError::TypeCallCycle { call: name, span });
            return None;
        }
        self.calling.push(func);
        let params = written.into_iter().map(|p| self.lower(p)).collect();
        let ret = self.lower(returns);
        self.calling.pop();
        Some((params, ret))
    }

    /// Says what the calls in types worked out so far give.
    pub(crate) fn know_calls(&mut self, calls: &HashMap<TypeCall, Value>) {
        for (call, value) in calls.iter().map(|(c, v)| (c, v.clone())) {
            self.u.table.know_call(call.clone(), value);
        }
    }

    pub(super) fn fresh_subst(&mut self, params: &[DefId]) -> Vec<(DefId, TypeId)> {
        (params.iter())
            .map(|&p| (p, self.u.fresh(VarKind::Any)))
            .collect()
    }

    pub(super) fn struct_subst(
        &self,
        s: som_ast::Id<som_ast::Struct>,
        args: &[TypeId],
    ) -> Vec<(DefId, TypeId)> {
        let params = self.names.struct_params(s);
        params.iter().copied().zip(args.iter().copied()).collect()
    }

    pub(super) fn instantiate(&mut self, func: Id<Func>) -> (Signature, Vec<TypeId>) {
        // A return type that isn't written, or a property's that leaves out arguments, is what
        // the body decides: check it first.
        let written = &self.ast.funcs[func];
        if written.returns.is_none() && !written.never_returns || written.prop {
            self.check_func(func);
        }
        let mut sig = self.sigs[func].clone();
        let type_params = self.names.type_params(func);
        if type_params.is_empty() {
            return (sig, Vec::new());
        }
        // Still undecided, called from inside its own checking: the call works its type out on
        // its own rather than deciding the body's for every instantiation.
        if matches!(self.u.shallow_ty(sig.ret), Ty::Var(_)) {
            sig.ret = self.u.fresh(VarKind::Any);
        }
        let args: Vec<TypeId> = type_params
            .iter()
            .map(|_| self.u.fresh(VarKind::Any))
            .collect();
        let subst: Vec<(DefId, TypeId)> = type_params
            .iter()
            .copied()
            .zip(args.iter().copied())
            .collect();
        let sig = Signature {
            params: sig
                .params
                .iter()
                .map(|&p| self.substitute(p, &subst))
                .collect(),
            ret: self.substitute(sig.ret, &subst),
        };
        (sig, args)
    }

    /// The generic parameters type arguments written for a call of `func` stand for: its own,
    /// after its impl block's; or if it has none, its impl block's, which are the type's.
    /// `Alloc::new<u8>()` is a `new` of `Alloc<u8>`.
    pub(super) fn own_type_params(&self, func: Id<Func>) -> Vec<DefId> {
        let all = self.names.type_params(func);
        let inherited = (self.names.impl_of(func))
            .map_or(0, |i| self.names.impls[i].params.len())
            .min(all.len());
        if inherited == all.len() {
            return all.to_vec();
        }
        all[inherited..].to_vec()
    }

    /// `null<i32>()`: written type arguments stand for `func`'s own parameters, whose
    /// variables are the last of `type_args`. Fewer may be written than it has, placed as
    /// `placed_type_args` says; the rest are worked out from the call.
    pub(super) fn written_type_args(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        written: &[Id<TypeExpr>],
        type_args: &[TypeId],
    ) {
        let own = self.own_type_params(func);
        let Some(placed) = self.placed_type_args(&own, written) else {
            written.iter().for_each(|&a| {
                self.lower_arg(a, None);
            });
            self.errors.push(TypeError::WrongTypeArgCount {
                name: self.ast.funcs[func].name.name.to_string(),
                expected: own.len(),
                found: written.len(),
                span: self.span(call),
            });
            return;
        };
        let inherited = type_args.len() - own.len();
        for ((arg, &param), &var) in placed.iter().zip(&own).zip(&type_args[inherited..]) {
            if let Some(arg) = *arg {
                let ty = self.lower_arg(arg, Some(param));
                let _ = self.u.unify(var, ty);
            }
        }
    }

    /// Which of a function's own parameters, `own`, each of `written` is for. As for a type's
    /// (`placed`), one naming an enum's variant is for the one parameter of that enum; then a
    /// value, `16`, is for the next value parameter, and a type for the next type parameter:
    /// `size<16>(x, f)` of `fn size<N: usize, T, F>` gives `N`, and `T` and `F` are worked out.
    /// `None` if one has no parameter left to be for.
    pub(super) fn placed_type_args(
        &self,
        own: &[DefId],
        written: &[Id<TypeExpr>],
    ) -> Option<Vec<Option<Id<TypeExpr>>>> {
        // All of them: in order, so one of the wrong kind is said to be.
        if written.len() == own.len() {
            return Some(written.iter().map(|&arg| Some(arg)).collect());
        }
        if written.len() > own.len() {
            return None;
        }
        let mut placed: Vec<Option<Id<TypeExpr>>> = vec![None; own.len()];
        let mut rest = Vec::new();
        for &arg in written {
            match self.param_of_variant(own, arg) {
                Some(index) if placed[index].is_none() => placed[index] = Some(arg),
                Some(_) => return None,
                None => rest.push(arg),
            }
        }
        for arg in rest {
            let value = self.is_value_arg(arg);
            let index = (0..own.len())
                .find(|&i| placed[i].is_none() && self.names.is_value_param(own[i]) == value)?;
            placed[index] = Some(arg);
        }
        Some(placed)
    }

    /// Whether type argument `arg` is written as a value, `16` or `N + 1`, not a type.
    pub(super) fn is_value_arg(&self, arg: Id<TypeExpr>) -> bool {
        match self.ast.types[arg] {
            TypeExpr::Int(_)
            | TypeExpr::Bool(_)
            | TypeExpr::Binary { .. }
            | TypeExpr::Call { .. }
            | TypeExpr::ConstField { .. } => true,
            TypeExpr::Named { .. } => self.names.ty(arg).is_some_and(|def| {
                self.names.is_value_param(def)
                    || matches!(
                        self.names.def(def).kind,
                        DefKind::Const(_) | DefKind::Variant { .. }
                    )
            }),
            _ => false,
        }
    }

    /// `s.make<i32>()`: the type arguments written for method call `call`, if any, given
    /// to `func`'s own parameters.
    pub(super) fn written_method_type_args(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        type_args: &[TypeId],
    ) {
        if let Some(written) = self.ast.method_type_args.get(&call) {
            self.written_type_args(call, func, written, type_args);
        }
    }

    pub(super) fn substitute(&mut self, ty: TypeId, subst: &[(DefId, TypeId)]) -> TypeId {
        // An unwritten return type is a variable its body decided: what it was decided to be.
        let ty = self.u.shallow(ty);
        match self.u.get(ty).clone() {
            Ty::Param(def) => crate::impls::substituted(subst, def).unwrap_or(ty),
            other if other.children().is_empty() => ty,
            other => {
                let substituted = other.map_children(|child| self.substitute(child, subst));
                let substituted = self.u.intern(substituted);
                // `N + 1` with `N` filled in may add up: `3 + 1` is `4`; and `I::Item` with
                // `I` filled in may be known.
                let substituted = self.u.normalize(substituted);
                self.normalize_assoc(substituted)
            }
        }
    }

    /// Reports arithmetic in types that turned out unequal once more was known, like a
    /// `[T; R * C]` that's `[T; 6]` with `R` and `C` both 2. Where's no longer known, so it's
    /// reported at `span`, the function it was found in.
    pub(super) fn settle(&mut self, span: Span) {
        for (expected, found) in self.u.settle() {
            self.mismatch(expected, found, span.clone(), None);
        }
    }
}
