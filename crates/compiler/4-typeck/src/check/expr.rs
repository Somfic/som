use std::collections::HashSet;

use som_ast::{BinOp, Expr, Id, Stmt, VariantKind};
use som_resolve::{DefId, DefKind};

use super::Checker;
use super::matching::holds;
use super::narrow::Narrowing;
use crate::error::TypeError;
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;

impl Checker<'_> {
    pub(super) fn infer(&mut self, id: Id<Expr>) -> TypeId {
        if let Some(ty) = self.looked_at.remove(&id) {
            self.hints.in_place = false;
            self.hints.expected = None;
            return ty;
        }
        let in_place = std::mem::replace(&mut self.hints.in_place, false);
        self.hints.expected_here = self.hints.expected.take();
        let expected = self.hints.expected_here;
        let mut ty = self.infer_inner(id, in_place);
        // It never gets a value: it's whatever's expected here, as `@impossible` is.
        if self.calls_never_returning(id) {
            self.records.never_returning.insert(id);
            ty = expected.unwrap_or_else(|| self.u.fresh(VarKind::Any));
            self.deferred.impossibles.push(ty);
        }
        // `I::Item` of an `I` the expression's arguments decided: what its implementation says.
        ty = self.normalize_assoc(ty);
        if let Some(inner) = self.narrowed_type(id) {
            self.records.narrowed_reads.insert(id);
            ty = inner;
        }
        *self.exprs.get_mut(id) = Some(ty);
        ty
    }

    /// Whether `id`, inferred, is a call of a function that never returns, `-> @impossible`.
    fn calls_never_returning(&self, id: Id<Expr>) -> bool {
        let called = match &self.ast.exprs[id] {
            Expr::Call { .. } => (self.records.callees.get(&id).copied()).or_else(|| self.names.expr(id)),
            Expr::MethodCall { .. } => self.records.methods.get(&id).copied(),
            _ => None,
        };
        called.is_some_and(|def| {
            matches!(self.names.def(def).kind, DefKind::Func(f) if self.ast.funcs[f].never_returns)
        })
    }

    /// For `==` with an optional on either side, the types whose values are compared: what each
    /// optional holds. `None` if neither side is optional.
    /// `Range<int>`: what `a..b` of `int`s is, the standard library's. Without one, the
    /// error type.
    pub(super) fn range_of(&mut self, int: TypeId) -> TypeId {
        match self.names.lang_struct(som_lang::LangStruct::Range) {
            Some(range) => self.u.intern(Ty::Struct(range, vec![int])),
            None => self.u.intern(Ty::Error),
        }
    }

    /// The integer type of range type `ty`, if it's one.
    pub(super) fn range_int(&mut self, ty: TypeId) -> Option<TypeId> {
        let range = self.names.lang_struct(som_lang::LangStruct::Range)?;
        match self.u.get(self.u.shallow(ty)) {
            Ty::Struct(def, args) if *def == range => args.first().copied(),
            _ => None,
        }
    }

    pub(super) fn optional_operands(&self, lhs: TypeId, rhs: TypeId) -> Option<(TypeId, TypeId)> {
        let inner = |ty: TypeId| match *self.u.shallow_ty(ty) {
            Ty::Optional(inner) => Some(inner),
            _ => None,
        };
        match (inner(lhs), inner(rhs)) {
            (None, None) => None,
            (l, r) => Some((l.unwrap_or(lhs), r.unwrap_or(rhs))),
        }
    }

    /// Infers `exprs` for what they say about the types in them: they're arguments to a call
    /// that's wrong.
    pub(super) fn infer_all(&mut self, exprs: &[Id<Expr>]) {
        for &expr in exprs {
            self.infer(expr);
        }
    }

    /// Infers `expr` as the optional it is, even where it's narrowed: for `if x`, `x != none`
    /// and `x else …`, which ask about the optional itself.
    pub(super) fn infer_optional(&mut self, expr: Id<Expr>) -> TypeId {
        let Some(key) = self.key(expr) else {
            return self.infer(expr);
        };
        let (lifted, kept): (Vec<Narrowing>, Vec<Narrowing>) = std::mem::take(&mut self.narrowed)
            .into_iter()
            .partition(|n| n.key.same(&key));
        self.narrowed = kept;
        let ty = self.infer(expr);
        self.narrowed.extend(lifted);
        ty
    }

    /// Infers `object`, whose place is part of a larger one: the `p` in `p.x` or `*p`.
    pub(super) fn infer_object(&mut self, object: Id<Expr>) -> TypeId {
        self.hints.in_place = true;
        self.infer(object)
    }

    /// `n` in `n.len` of a `&&string`: a place reached through references to references is
    /// read through all but the last, as operators read through all of them. Gives the type
    /// it's then read as, `&string`.
    pub(super) fn through_references(&mut self, object: Id<Expr>, ty: TypeId) -> TypeId {
        self.settle_usual(ty);
        let is_place = matches!(
            self.ast.exprs[object],
            Expr::Var(_) | Expr::Field { .. } | Expr::Deref(_) | Expr::Index { .. }
        );
        let (mut ty, mut depth) = (self.u.shallow(ty), 0);
        while let Ty::Ref { to, .. } = *self.u.get(ty)
            && matches!(self.u.shallow_ty(to), Ty::Ref { .. })
            && is_place
        {
            (ty, depth) = (self.u.shallow(to), depth + 1);
        }
        if depth > 0 {
            self.records.derefs.insert(object, depth);
            *self.exprs.get_mut(object) = Some(ty);
        }
        ty
    }

    fn infer_inner(&mut self, id: Id<Expr>, in_place: bool) -> TypeId {
        let table = &self.u.table;
        let (error, bool) = (table.error, table.bool);

        match &self.ast.exprs[id] {
            Expr::Hole => error,
            Expr::Type(_) => {
                self.errors.push(TypeError::TypeNotCompared {
                    span: self.span(id),
                });
                error
            }
            // `@if T == f32`: a question about types, answered while compiling.
            Expr::Binary {
                op: BinOp::Equals | BinOp::NotEquals,
                lhs,
                rhs,
            } if self.is_type_operand(*lhs) || self.is_type_operand(*rhs) => {
                self.infer_type_comparison(*lhs, *rhs)
            }
            // `@const f(x)`: it names no locals, so it's checked here like anything else.
            Expr::InPlace(c) => {
                self.checked_consts.insert(*c);
                self.hints.expected = self.hints.expected_here.take();
                self.infer(self.ast.consts[*c].value)
            }
            // Never gets a value: it's whatever's expected here, or if nothing decides,
            // `()` once checking is done.
            Expr::Impossible | Expr::Builtin => {
                let ty =
                    (self.hints.expected_here.take()).unwrap_or_else(|| self.u.fresh(VarKind::Any));
                self.deferred.impossibles.push(ty);
                ty
            }
            Expr::Raise(value) => self.infer_raise(id, *value),
            Expr::Propagate(value) => self.infer_propagate(id, *value),
            Expr::Recover {
                failable,
                error,
                body,
            } => self.infer_recover(*failable, *error, *body),
            Expr::Int(_) => self.u.fresh(VarKind::Int),
            Expr::Char(c) => self.u.fresh(VarKind::Character {
                ascii: c.is_ascii(),
            }),
            Expr::Float(_) => self.u.fresh(VarKind::Float),
            Expr::Bool(_) => bool,
            // A `str`, or a `cstr` where C needs one.
            Expr::Str(_) => self.u.fresh(VarKind::Text),
            Expr::Interpolated(parts) => self.infer_interpolated(parts),
            Expr::None => {
                let inner = self.u.fresh(VarKind::Any);
                self.u.intern(Ty::Optional(inner))
            }
            // A collection: an array, or a slice where one is expected.
            Expr::Array(items) => self.infer_array(items),
            Expr::Cast { value, ty } => self.infer_cast(id, *value, *ty),
            Expr::TryCast { value, ty } => self.infer_try_cast(id, *value, *ty),
            Expr::Range { start, end, .. } => {
                let mut int = self.u.fresh(VarKind::Integer);
                // `0..=last` of a distinct integer `last`: a range of that type, the `0` one
                // too. A bound that isn't a number written out is checked first, to say so.
                let written = |c: &Self, e: Id<Expr>| match c.ast.exprs[e] {
                    Expr::Int(_) => true,
                    Expr::Neg(inner) => matches!(c.ast.exprs[inner], Expr::Int(_)),
                    _ => false,
                };
                let mut bounds: Vec<Id<Expr>> = start.iter().chain(end).copied().collect();
                bounds.sort_by_key(|&b| written(self, b));
                for (i, &bound) in bounds.iter().enumerate() {
                    if i > 0 {
                        self.expect(bound, int, None);
                        continue;
                    }
                    self.hints.expected = Some(int);
                    let found = self.infer(bound);
                    let distinct_integer = (self.distinct_of(found))
                        .is_some_and(|(_, _, inner)| matches!(self.u.shallow_ty(inner), Ty::Int(_)));
                    if distinct_integer {
                        int = found;
                    } else if !self.coerce_declared(bound, int, found) {
                        self.mismatch_at(bound, int, found, None);
                    }
                }
                // Only `slice` knows where an open range ends; it checks those itself.
                if start.is_none() || end.is_none() {
                    self.errors.push(TypeError::OpenRange {
                        span: self.span(id),
                    });
                }
                self.range_of(int)
            }
            Expr::ArrayRepeat { value, count } => {
                self.hints.expected = (self.hints.expected_here.take()).and_then(|e| self.element_of(e));
                let element = self.infer(*value);
                if !self.is_copy(element) {
                    self.errors.push(TypeError::NotCopyable {
                        ty: self.describe(element),
                        span: self.span(*value),
                        repeat: true,
                    });
                }
                let len = self.lower_value(*count, None);
                self.records.counts.insert(id, len);
                self.u.fresh(VarKind::Collection { element, len })
            }
            Expr::Fallback { optional, fallback } => {
                // What's expected of the whole, `&mut Pair`, is expected of the optional
                // wrapped: so `get(i) else …` picks the `get` giving a `&mut Pair?`.
                if let Some(expected) = self.hints.expected_here.take() {
                    self.hints.expected = Some(self.u.intern(Ty::Optional(expected)));
                }
                // Inside `if x { … }`: `x` holds a value, so the `else` never runs.
                let narrowed = self
                    .key(*optional)
                    .is_some_and(|key| self.narrowed.iter().any(|n| n.key.same(&key)));
                let ty = self.infer_optional(*optional);
                // Not of a `bool?`, which a condition won't take alone even then, nor of a
                // `T??`, whose `else` takes off both.
                if narrowed
                    && let Ty::Optional(inner) = *self.u.shallow_ty(ty)
                    && !matches!(self.u.shallow_ty(inner), Ty::Bool | Ty::Optional(_))
                {
                    self.records.narrowed_fallbacks.insert(id);
                }
                // `parse(text) else 0`: a `T!`'s `T`, or the fallback.
                if let Some(ok) = self.outcome_inner(ty) {
                    return self.infer_failable_fallback(*optional, ok, *fallback);
                }
                let inner = self.optional_inner(ty, *optional);
                let from = self.span(*optional);
                self.expect(*fallback, inner, Some(from));
                inner
            }

            Expr::Var(path) if let Some((primitive, _)) = path.int_limit() => {
                self.u.intern(Ty::from_primitive(primitive))
            }
            Expr::Var(_) => self.infer_var(id, in_place),

            Expr::Binary {
                op: BinOp::And | BinOp::Or,
                ..
            } => {
                self.check_condition(id);
                bool
            }

            Expr::Binary { op, lhs, rhs } => self.infer_binary(id, *op, *lhs, *rhs),

            // `!x` of an optional is `x == none`.
            Expr::Not(_) => {
                self.check_condition(id);
                bool
            }

            Expr::BitNot(inner) => self.infer_bit_not(id, *inner),

            Expr::Neg(inner) => self.infer_neg(id, *inner),

            Expr::Borrow { mutable, expr } => self.infer_borrow(*mutable, *expr),

            // The parameter it's passed to says what the variable is.
            Expr::Out(_) => {
                let to = self.u.fresh(VarKind::Any);
                if let Some(def) = self.names.expr(id) {
                    self.locals.insert(def, to);
                }
                self.u.intern(Ty::Ref { mutable: true, to })
            }

            Expr::Deref(inner) => self.infer_deref(id, *inner),

            Expr::Assign { target, value } => self.infer_assign(*target, *value),

            Expr::Call {
                callee,
                owner_args,
                type_args: written,
                args,
            } => self.infer_call(id, callee, owner_args, written, args),

            Expr::Closure { params, body } => self.infer_closure(id, params, *body),

            Expr::CallValue { callee, args } => {
                let ty = self.infer(*callee);
                let name = self.span(*callee).get_text().to_string();
                self.call_value(id, ty, &name, args)
            }

            Expr::MethodCall {
                receiver,
                method,
                args,
            } => match self.ast.collected.contains(&id) && self.gives_nothing(id, *receiver, args[0]) {
                true => self.u.table.unit,
                false => self.infer_method_call(id, *receiver, method, args),
            },

            Expr::Field { object, field } => self.infer_field(id, *object, field),

            Expr::Index { object, index } => self.index(id, *object, *index),

            Expr::Each(object) => self.each(*object),

            // `T { @for f in T { … } }` over a generic `T`: checked for each instance.
            Expr::Construct { .. }
                if let Some(per_type) = self.ast.per_type_constructs.get(&id) =>
            {
                self.infer_per_type_match(id, None, per_type)
            }
            Expr::Construct {
                ty: path,
                args: written,
                fields: given,
                base,
            } => self.infer_construct(id, path, written, given, *base),

            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => self.infer_conditional(*condition, *then, *otherwise),

            // `@for (i, k) in T` among its arms, over a generic enum: checked for each instance.
            Expr::Match { scrutinee, .. }
                if let Some(per_type) = self.ast.per_type_matches.get(&id) =>
            {
                self.infer_per_type_match(id, Some(*scrutinee), per_type)
            }
            Expr::Match { scrutinee, arms } => {
                let discarded = std::mem::take(&mut self.hints.discarding);
                self.check_match(id, *scrutinee, arms, discarded)
            }

            Expr::Block { stmts, value } => {
                self.expect_collected(stmts);
                self.infer_block(stmts, *value)
            }
        }
    }

    fn infer_var(&mut self, id: Id<Expr>, in_place: bool) -> TypeId {
        let error = self.u.table.error;
        let resolved = (self.names.expr(id)).or_else(|| self.pick_variant(id, self.hints.expected_here));
        match resolved.map(|def| (def, &self.names.def(def).kind)) {
            // An `out` parameter is a pointer, but it's used as what it points to.
            Some((def, &DefKind::Param { func, index }))
                if self.ast.funcs[func].params[index].out =>
            {
                let ty = self.locals.get(&def).copied().unwrap_or(error);
                match self.u.get(ty) {
                    Ty::Ref { to, .. } => *to,
                    _ => error,
                }
            }
            Some((
                def,
                DefKind::Param { .. }
                | DefKind::Local(_)
                | DefKind::Out(_)
                | DefKind::Result(_)
                | DefKind::CalledWith { .. }
                | DefKind::Binding(_)
                | DefKind::ClosureParam { .. },
            )) => {
                let ty = self.locals.get(&def).copied().unwrap_or(error);
                // Passed on, a `&mut` can change what's behind it.
                if !in_place && self.is_mut_ref(ty) {
                    self.forget(|key| key.root == def && !key.path.is_empty());
                }
                ty
            }
            Some((def, DefKind::Variant { .. })) => {
                let (ty, s, index, _) = self.variant_value(def);
                self.fit_alias(id, ty);
                let kind = self.ast.structs[s].variants()[index].kind;
                if kind != VariantKind::Unit {
                    self.errors.push(TypeError::WrongVariantForm {
                        name: self.variant_name(s, index),
                        holds: holds(kind),
                        form: self.variant_form(s, index),
                        span: self.span(id),
                    });
                }
                ty
            }
            Some((_, &DefKind::Const(c))) => {
                let ty = self.check_const(c);
                // `W` of `@const W = 640;`: whatever number it's used as, here.
                match self.untyped.get(&c) {
                    Some(&kind) => self.u.fresh(kind),
                    None => ty,
                }
            }
            // `N` in `struct Buffer<N: usize>`: the number it is in each copy.
            Some((def, _)) if let Some(&ty) = self.value_params.get(&def) => ty,
            Some((def, DefKind::Func(func))) => {
                let expected = self.hints.expected_here.take();
                let func = self.pick_function(id, def, expected).unwrap_or(*func);
                let (_, args) = self.instantiate(func);
                // `call<T>`: the type arguments written where the function is named.
                if let Some(written) = self.ast.value_type_args.get(&id).cloned() {
                    self.written_type_args(id, func, &written, &args);
                }
                self.require_bounds(func, &args, self.span(id));
                if !args.is_empty() {
                    self.type_args.insert(id, args.clone());
                }
                self.u.intern(Ty::FnItem(self.names.func(func), args))
            }
            _ => error,
        }
    }

    fn infer_interpolated(&mut self, parts: &[som_ast::Part]) -> TypeId {
        for &part in parts {
            match part {
                som_ast::Part::Text(text) => {
                    let ty = self.infer(text);
                    self.text_as_string(ty);
                }
                som_ast::Part::Value(value) => {
                    let ty = self.infer(value);
                    self.text_as_string(ty);
                    self.deferred.displayed.push((value, ty));
                }
            }
        }
        self.u.table.text
    }

    fn infer_borrow(&mut self, mutable: bool, expr: Id<Expr>) -> TypeId {
        // `&mut p` can change anything inside `p`, other than through what's narrowed:
        // `&mut x` of a narrowed `x` borrows the value it holds.
        if mutable && let Some(borrowed) = self.changed_key(expr) {
            self.forget(|key| key.within(&borrowed) && !key.same(&borrowed));
        }
        // `&[5, Bob { x: 1 }]` where a `&[any Name]` is expected: so are the literal's elements.
        // And `&Arm`'s variant is that of the enum lent.
        if matches!(self.ast.exprs[expr], Expr::Array(_)) || self.names.ambiguous_variants(expr).is_some() {
            self.hints.expected = self.hints.expected_here.take();
        }
        let to = self.infer(expr);
        if mutable {
            self.check_mutable(expr, true);
        }
        self.u.intern(Ty::Ref {
            mutable: mutable,
            to,
        })
    }

    fn infer_deref(&mut self, id: Id<Expr>, inner: Id<Expr>) -> TypeId {
        let error = self.u.table.error;
        let ty = self.infer_object(inner);
        let ty = self.u.shallow(ty);
        match self.u.get(ty).clone() {
            Ty::Ref { to, .. } if matches!(self.u.shallow_ty(to), Ty::Slice(_) | Ty::Str) => {
                self.errors.push(TypeError::DerefSlice {
                    span: self.span(id),
                });
                error
            }
            Ty::Ref { to, .. } => to,
            Ty::Error => error,
            Ty::Var(_) if self.u.var_kind(ty) == Some(VarKind::Any) => {
                self.errors.push(TypeError::CannotInfer {
                    span: self.span(inner),
                });
                error
            }
            _ => {
                self.errors.push(TypeError::CannotDeref {
                    ty: self.describe(ty),
                    span: self.span(inner),
                });
                error
            }
        }
    }

    fn infer_assign(&mut self, target: Id<Expr>, value: Id<Expr>) -> TypeId {
        let unit = self.u.table.unit;
        // The target is the optional itself, not the value it held: `x = none` is fine.
        let mut assigned = self.key(target);
        let (lifted, kept) = std::mem::take(&mut self.narrowed)
            .into_iter()
            .partition(|n| assigned.as_ref().is_some_and(|a| n.key.same(a)));
        self.narrowed = kept;
        let outer = std::mem::replace(&mut self.hints.assigning, true);
        let mut target_ty = self.infer(target);
        self.hints.assigning = outer;
        // A `prop mut`'s place is only known once inferred, `p.first` as `p.seen[0]`: its
        // narrowing wasn't lifted above, so it's undone here.
        if self.records.aliases.contains_key(&target) {
            assigned = self.key(target);
            if self.records.narrowed_reads.remove(&target) {
                target_ty = self.u.intern(Ty::Optional(target_ty));
                *self.exprs.get_mut(target) = Some(target_ty);
            }
        }
        // After inferring it: whether `p.x` is a field or a property depends on `p`.
        if let Expr::Field { object, field } = &self.ast.exprs[target]
            && self.is_prop(target)
        {
            let object_ty = self.exprs[*object].unwrap_or(self.u.table.error);
            self.errors.push(TypeError::AssignToProp {
                name: field.name.to_string(),
                span: self.span(target),
                field: self.hidden_field_named(object_ty, field),
            });
        } else if !self.is_place(target) {
            self.errors.push(TypeError::InvalidAssignTarget {
                span: self.span(target),
            });
        }
        self.check_mutable(target, false);
        // The value is worked out first, while the target still holds what it did:
        // `x = x + 1` reads the narrowed `x`.
        self.narrowed.extend::<Vec<Narrowing>>(lifted);
        let from = self.span(target);
        self.expect(value, target_ty, Some(from));
        if let Some(changed) = self.changed_key(target) {
            self.forget(|key| key.within(&changed));
        }
        self.narrow_if_assigned_a_value(assigned, target_ty, value);
        unit
    }

    /// What's expected of an `if` or a `match`, for each way through it. Not an integer: arithmetic
    /// would be worked out as one, `a * 4` as an `i64`, and no longer fit the way that gives an `a`.
    /// The whole is made that.
    pub(super) fn expected_of_each_way(&mut self) -> Option<TypeId> {
        (self.hints.expected_here.take()).filter(|&ty| !matches!(self.u.shallow_ty(ty), Ty::Int(_)))
    }

    fn infer_conditional(
        &mut self,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> TypeId {
        let wanted = self.expected_of_each_way();
        // Like an `if` statement's: an optional is narrowed in the branch it holds in.
        let facts = self.check_condition(condition);
        let mut branch = |facts, expr| {
            self.narrowed_during(facts, |c| {
                c.hints.expected = wanted;
                c.infer(expr)
            })
        };
        let (then_ty, _) = branch(facts.when_true, then);
        let (otherwise_ty, _) = branch(facts.when_false, otherwise);
        // A branch that never finishes (`return`) has no value: the other's is it.
        let (then_leaves, otherwise_leaves) = (self.expr_leaves(then), self.expr_leaves(otherwise));
        for (branch, leaves) in [(then, then_leaves), (otherwise, otherwise_leaves)] {
            if leaves {
                self.records.diverging.insert(branch);
            }
        }
        match (then_leaves, otherwise_leaves) {
            (true, true) => return self.u.fresh(VarKind::Any),
            (true, false) => return otherwise_ty,
            (false, true) => return then_ty,
            (false, false) => {}
        }
        let then_ty = self.one_way(then, wanted, then_ty);
        let otherwise_ty = self.one_way(otherwise, wanted, otherwise_ty);
        // `x if c else none`: either branch can be the optional the other is wrapped in.
        if self.coerce(otherwise, then_ty, otherwise_ty) {
            then_ty
        } else if self.coerce(then, otherwise_ty, then_ty) {
            otherwise_ty
        } else {
            let from = self.span(then);
            self.mismatch(then_ty, otherwise_ty, self.span(otherwise), Some(from));
            then_ty
        }
    }

    /// A `match` over generic `scrutinee` with `@for v in T` among its arms, or with none, a
    /// constructor `T { @for f in T { … } }`: `T`'s copy, or while `T` is a parameter, a
    /// region checked for each instance.
    fn infer_per_type_match(
        &mut self,
        id: Id<Expr>,
        scrutinee: Option<Id<Expr>>,
        per_type: &som_ast::PerType,
    ) -> TypeId {
        let error = self.u.table.error;
        let name = &per_type.of.name().name;
        let param = (self.current_func).and_then(|f| {
            (self.names.type_params(f).iter().copied())
                .find(|&p| &*self.names.def(p).name == &**name)
        });
        let Some(param) = param else {
            self.errors.push(TypeError::ReflectNotEnum {
                name: name.to_string(),
                span: per_type.of.span(),
            });
            return error;
        };
        let Some(&ty) = self.bound.get(&param) else {
            // What it gives is what it's expected to: it's checked to be, per instance.
            self.records.match_regions.insert(id);
            if let Some(func) = self.current_func {
                self.records.per_instance.insert(func);
            }
            let Some(scrutinee) = scrutinee else {
                // A constructor makes a `T`.
                return self.u.intern(Ty::Param(param));
            };
            self.infer(scrutinee);
            return match self.hints.expected_here.take() {
                Some(expected) => expected,
                None => self.u.fresh(VarKind::Any),
            };
        };
        // A struct is written out too, as the one variant it has.
        let enum_ = match self.u.get(ty) {
            Ty::Struct(def, _) => match self.names.def(*def).kind {
                DefKind::Struct(s) => Some(s),
                _ => None,
            },
            _ => None,
        };
        match enum_.and_then(|s| per_type.arms.iter().find(|(a, _)| *a == s)) {
            Some(&(_, copy)) => {
                self.records.chosen_matches.insert(id, copy);
                self.infer(copy)
            }
            None => {
                self.errors.push(TypeError::ReflectNotEnum {
                    name: self.describe(ty).plain().trim_matches('`').to_string(),
                    span: per_type.of.span(),
                });
                error
            }
        }
    }

    fn infer_block(&mut self, stmts: &[Id<Stmt>], value: Option<Id<Expr>>) -> TypeId {
        let unit = self.u.table.unit;
        // What the block is expected to be is what its final value is.
        let expected = self.hints.expected_here.take();
        // Like `check_stmts`, but what's narrowed in here lasts into the final value.
        let outer: HashSet<usize> = self.narrowed.iter().map(|n| n.id).collect();
        for &stmt in stmts {
            self.check_stmt(stmt);
        }
        let ty = match value {
            Some(value) => {
                self.hints.expected = expected;
                self.infer(value)
            }
            // `{ return x; }` never ends with a value: like `@impossible`, it fits
            // whatever's expected, as in `get(i) else { return none; }`.
            None if self.leaves(stmts) => {
                let ty = expected.unwrap_or_else(|| self.u.fresh(VarKind::Any));
                self.deferred.impossibles.push(ty);
                ty
            }
            None => unit,
        };
        self.narrowed.retain(|n| outer.contains(&n.id));
        ty
    }
}

impl Checker<'_> {
    /// `Arm` of `let limb: Limb = Arm`, or `Circle(2)`, where several enums have one: that of the
    /// enum `expected` of it, which for `kind != Arm` is what it's compared with.
    pub(super) fn pick_variant(&mut self, id: Id<Expr>, expected: Option<TypeId>) -> Option<DefId> {
        let candidates = self.names.ambiguous_variants(id)?;
        if let Some(variant) = expected.and_then(|ty| self.variant_of(id, ty)) {
            self.records.callees.insert(id, variant);
            return Some(variant);
        }
        let (Expr::Var(path) | Expr::Call { callee: path, .. } | Expr::Construct { ty: path, .. }) = &self.ast.exprs[id] else {
            unreachable!("only names, calls and constructors are bare variants")
        };
        let options = (candidates.iter())
            .filter_map(|&variant| match self.names.def(variant).kind {
                DefKind::Variant { strukt, index } => Some(self.variant_name(strukt, index)),
                _ => None,
            })
            .collect();
        let expected = (expected.map(|ty| self.enum_in(ty)))
            .filter(|&ty| !matches!(self.u.shallow_ty(ty), Ty::Var(_) | Ty::Error))
            .map(|ty| self.describe(ty));
        self.errors.push(TypeError::AmbiguousVariant {
            name: path.name().name.to_string(),
            options,
            expected,
            span: path.span(),
        });
        None
    }

    /// The one of the variants bare `expr` could be that the enum in `ty` has.
    pub(super) fn variant_of(&self, expr: Id<Expr>, ty: TypeId) -> Option<DefId> {
        let Ty::Struct(owner, _) = *self.u.shallow_ty(self.enum_in(ty)) else {
            return None;
        };
        (self.names.ambiguous_variants(expr)?.iter().copied()).find(|&variant| {
            matches!(self.names.def(variant).kind, DefKind::Variant { strukt, .. }
                if self.names.strukt(strukt) == owner)
        })
    }

    /// What a variant is given as where `ty` is expected: `Limb` of a `&Limb?` or a `Limb!`.
    pub(super) fn enum_in(&self, ty: TypeId) -> TypeId {
        let mut ty = self.u.shallow(ty);
        loop {
            let inner = match *self.u.get(ty) {
                Ty::Ref { to, .. } | Ty::Optional(to) => Some(to),
                _ => self.outcome_inner(ty),
            };
            match inner {
                Some(inner) => ty = self.u.shallow(inner),
                None => return ty,
            }
        }
    }
}
