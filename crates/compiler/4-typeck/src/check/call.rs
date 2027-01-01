use std::collections::HashSet;

use som_ast::{Expr, Func, Id, Span, TypeExpr, VariantKind};
use som_base::{Fix, message, msg};
use som_resolve::visibility::never_seen_together;
use som_resolve::{DefId, DefKind};

use super::Checker;
use super::matching::holds;
use crate::Signature;
use crate::error::{ArgCount, NotForC, TypeError};
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;

/// One way arguments may fit an overload.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Attempt {
    /// With defaults for the parameters nothing's given for.
    pub defaults: bool,
    /// Through `From`, where they don't fit as they are.
    pub converting: bool,
}

/// The ways, each tried only if nothing fits by those before it. Defaults come last, so giving
/// a parameter one never changes which function a call already chose.
pub(super) const ATTEMPTS: [Attempt; 4] = [
    Attempt { defaults: false, converting: false },
    Attempt { defaults: false, converting: true },
    Attempt { defaults: true, converting: false },
    Attempt { defaults: true, converting: true },
];

/// Of what fits, in the order it was tried, those fitting by the first way any does.
pub(super) fn first_fitting<T>(fits: Vec<(Attempt, T)>) -> Vec<T> {
    let Some(&(first, _)) = fits.first() else {
        return Vec::new();
    };
    (fits.into_iter()).filter(|(attempt, _)| *attempt == first).map(|(_, fit)| fit).collect()
}

/// A call more than one function fitted when it was checked: see `resolve_pending_calls`.
pub(super) struct PendingCall {
    call: Id<Expr>,
    name: String,
    args: Vec<Id<Expr>>,
    found: Vec<TypeId>,
    /// The functions still fitting: each one's definition, function, signature with fresh
    /// variables for its type parameters, and those variables.
    fitting: Vec<(DefId, Id<Func>, Signature, Vec<TypeId>)>,
    /// The call's type, until it's decided.
    result: TypeId,
    /// The type it's on with its parameters' defaults, `Quat<f32>` of `Quat::identity()` for a
    /// `Quat<T = f32>`: the function of that one is called if nothing else decides.
    usual: Option<TypeId>,
}

impl Checker<'_> {
    pub(super) fn infer_call(
        &mut self,
        id: Id<Expr>,
        callee: &som_ast::Path,
        owner_args: &[Id<TypeExpr>],
        written: &[Id<TypeExpr>],
        args: &[Id<Expr>],
    ) -> TypeId {
        let error = self.u.table.error;
        let expected = self.hints.expected_here.take();
        let resolved = (self.names.expr(id)).or_else(|| self.pick_variant(id, expected));
        if let Some(def) = resolved
            && self.seen_overloads(def, &self.span(id)).len() > 1
        {
            let ty = self.overloaded_call(id, callee, def, owner_args, written, args, expected);
            self.casts_choose(args);
            return ty;
        }
        match resolved.map(|def| &self.names.def(def).kind) {
            Some(DefKind::Func(func)) => {
                let func = *func;
                let (mut sig, type_args) = self.instantiate(func);
                if let Some(param) = self.names.called_through(id)
                    && let Some(&this) = type_args.first()
                {
                    let param = self.u.intern(Ty::Param(param));
                    let _ = self.u.unify(this, param);
                }
                if !written.is_empty() {
                    self.written_type_args(id, func, written, &type_args);
                }
                // `Vector3::new(…)`: a method of the type the alias stands for.
                if let Some(owner) = self.owner_type(func, &type_args) {
                    self.fit_alias(id, owner);
                }
                if !owner_args.is_empty() {
                    self.fit_owner_args(id, callee, func, &type_args, owner_args);
                }
                // What its types name now known, `[u8; @File::size("a.ch8")]` is worked out.
                let bound = self.bind_from_params(func, &type_args, args);
                if bound == Some(false) {
                    self.check_args(id, &callee.to_string(), func, &sig.params, args);
                    return error;
                }
                if bound == Some(true) {
                    let before = self.u.table.unknown_calls().len();
                    sig.ret = self.u.normalize(sig.ret);
                    // Needed here: a relative path in it is from this file.
                    let needed = self.u.table.unknown_calls()[before..].to_vec();
                    for call in needed {
                        self.u.table.note_call(call, self.span(id));
                    }
                }
                self.require_bounds(func, &type_args, self.span(id));
                if let Some(trait_) = self.trait_of(func) {
                    self.deferred.trait_calls.push((trait_, type_args.clone()));
                }
                if !type_args.is_empty() {
                    self.type_args.insert(id, type_args);
                }
                self.check_args(id, &callee.to_string(), func, &sig.params, args);
                sig.ret
            }
            Some(DefKind::Variant { .. }) => {
                let def = resolved.expect("matched above");
                let (ty, s, index, fields) = self.variant_value(def);
                self.fit_alias(id, ty);
                let variant = &self.ast.structs[s].variants()[index];
                if variant.kind != VariantKind::Tuple {
                    self.errors.push(TypeError::WrongVariantForm {
                        name: self.variant_name(s, index),
                        holds: holds(variant.kind),
                        form: self.variant_form(s, index),
                        span: self.span(id),
                    });
                    self.infer_all(args);
                } else if args.len() != fields.len() {
                    self.errors.push(TypeError::WrongArgCount {
                        name: callee.to_string(),
                        takes: ArgCount::exactly(fields.len()),
                        found: args.len(),
                        span: self.span(id),
                    });
                    self.infer_all(args);
                } else {
                    for ((&arg, &field), declared) in args.iter().zip(&fields).zip(&variant.fields)
                    {
                        let from = self.ast.types.span(declared.ty).clone();
                        self.expect(arg, field, Some(from));
                    }
                }
                ty
            }
            // `test(x)`, `test` a variable holding a function.
            Some(kind) if kind.is_variable() => {
                let def = resolved.expect("matched above");
                let ty = self.locals.get(&def).copied().unwrap_or(error);
                self.call_value(id, ty, &callee.to_string(), args)
            }
            _ => {
                self.infer_all(args);
                error
            }
        }
    }

    /// `name(args)` through a value of type `callee`: a function's address, `fn(&i32) ->
    /// bool`. Returns what the call gives.
    pub(super) fn call_value(
        &mut self,
        call: Id<Expr>,
        callee: TypeId,
        name: &str,
        args: &[Id<Expr>],
    ) -> TypeId {
        let error = self.u.table.error;
        let callee = self.u.shallow(callee);
        let signature = self.signature_of(callee).unwrap_or(callee);
        match self.u.get(signature).clone() {
            Ty::Fn { params, ret } => {
                if args.len() != params.len() {
                    self.errors.push(TypeError::WrongArgCount {
                        name: name.to_string(),
                        takes: ArgCount::exactly(params.len()),
                        found: args.len(),
                        span: self.span(call),
                    });
                    self.infer_all(args);
                    return ret;
                }
                for (&arg, &param) in args.iter().zip(&params) {
                    self.expect(arg, param, None);
                }
                ret
            }
            Ty::Error => {
                self.infer_all(args);
                error
            }
            _ => {
                self.errors.push(TypeError::NotAFunction {
                    name: name.to_string(),
                    ty: self.describe(callee),
                    span: self.span(call),
                });
                self.infer_all(args);
                error
            }
        }
    }

    /// What calling a value of type `ty` takes and gives, as a `fn(…) -> …`: a function's
    /// address, or a function's own type. `None` if it can't be called.
    pub(super) fn signature_of(&mut self, ty: TypeId) -> Option<TypeId> {
        let ty = self.u.shallow(ty);
        match self.u.get(ty).clone() {
            Ty::Fn { .. } => Some(ty),
            Ty::FnItem(def, args) => self.item_signature(def, &args),
            // `F is fn(&T) -> bool`.
            Ty::Param(param) => self.signatures.get(&param).copied(),
            Ty::Closure(def, args) => self.closure_signature(def, &args),
            // In an instance lowering asked for, a closure is already the struct it is in MIR.
            Ty::Struct(def, args) if matches!(self.names.def(def).kind, DefKind::Closure(_)) => {
                self.closure_signature(def, &args)
            }
            _ => None,
        }
    }

    /// Whether a value of type `ty` can be called: `.on_click(event)` of a field holding a
    /// function.
    pub(super) fn is_callable(&mut self, ty: TypeId) -> bool {
        self.signature_of(ty).is_some()
    }

    /// `hasher.write(n as u64)`, of several `write`s: what an argument is converted to chose
    /// the function, so the conversion is never needless.
    pub(super) fn casts_choose(&mut self, args: &[Id<Expr>]) {
        for arg in args {
            self.records.cast_sites.remove(arg);
        }
    }

    /// A call `callee(args)` naming function `first` and others with its name: the one whose
    /// parameters fit the arguments and whose result fits `expected`, where that's known; of
    /// several, one that isn't generic. Returns the call's type.
    fn overloaded_call(
        &mut self,
        call: Id<Expr>,
        callee: &som_ast::Path,
        first: DefId,
        owner_args: &[Id<TypeExpr>],
        written: &[Id<TypeExpr>],
        args: &[Id<Expr>],
        expected: Option<TypeId>,
    ) -> TypeId {
        // The arguments decide which, so they're worked out first, once; but a closure whose
        // parameters aren't written says nothing until it's known what it's given, nor does a
        // variant several enums have until it's known which is wanted, so it's
        // checked once one is chosen, as that one wants.
        let untyped: Vec<bool> = args.iter().map(|&a| self.untyped(a)).collect();
        let found: Vec<TypeId> = (args.iter().zip(&untyped))
            .map(|(&a, &untyped)| match untyped {
                true => self.u.fresh(VarKind::Any),
                false => self.infer(a),
            })
            .collect();
        // So are the type arguments written out: only one they can be placed in fits. A value,
        // `16`, is worked out as one, for a value parameter.
        let lowered: Vec<TypeId> = (written.iter())
            .map(|&t| match self.is_value_arg(t) {
                true => self.lower_value(t, None),
                false => self.lower(t),
            })
            .collect();
        // `Vector3::zero()`: one of the type the alias stands for.
        let aliased = (self.names.expr_alias(call)).map(|alias| self.alias_value(alias));
        // `Alloc<i32>::with_capacity(10)`: one of the type with the arguments written.
        let owner_written = self.owner_written(call, callee, first, owner_args);
        let aliased = aliased.or(owner_written);
        // Ones taking as many type arguments as are written are chosen among first: only if
        // there are none, ones taking more, the rest worked out.
        let named = self.seen_overloads(first, &self.span(call));
        let exactly =
            (named.iter()).any(|&def| match self.names.def(def).kind {
                DefKind::Func(func) => self.own_type_params(func).len() == written.len(),
                _ => false,
            });
        let mut fitting = Vec::new();
        // Ones the arguments fit but whose result isn't what's expected: chosen if nothing
        // else fits, so what's wrong is said of the result, not the arguments.
        let mut fit_args = Vec::new();
        for attempt in ATTEMPTS {
            for &def in &named {
                let DefKind::Func(func) = self.names.def(def).kind else {
                    continue;
                };
                if !self.count_fits(func, 0, found.len(), attempt.defaults) {
                    continue;
                }
                let (sig, type_args) = self.instantiate(func);
                if !written.is_empty() {
                    let own = self.own_type_params(func);
                    let inherited = type_args.len() - own.len();
                    if exactly && own.len() != written.len() {
                        continue;
                    }
                    let Some(placed) = self.placed_type_args(&own, written) else {
                        continue;
                    };
                    for (arg, &var) in placed.iter().zip(&type_args[inherited..]) {
                        let at = arg.and_then(|arg| written.iter().position(|&w| w == arg));
                        if let Some(at) = at {
                            let _ = self.u.unify(var, lowered[at]);
                        }
                    }
                }
                let owner_fits = match (aliased, self.owner_type(func, &type_args)) {
                    (Some(aliased), Some(owner)) => self.u.could_fit(aliased, owner),
                    _ => true,
                };
                // Each candidate's own unknown for each untyped closure.
                let found: Vec<TypeId> = (found.iter().zip(&untyped))
                    .map(|(&ty, &untyped)| {
                        if untyped {
                            self.u.fresh(VarKind::Any)
                        } else {
                            ty
                        }
                    })
                    .collect();
                let closures_fit =
                    (args.iter().zip(&sig.params).zip(&found)).all(|((&arg, &param), &ty)| {
                        self.untyped_fits(arg, ty, param, func, &type_args)
                    });
                let fits = owner_fits
                    && closures_fit
                    && self.args_fit(&sig.params, &found, attempt.converting);
                if fits && expected.is_none_or(|e| self.u.could_fit(e, sig.ret)) {
                    fitting.push((def, func, sig, type_args));
                } else if fits {
                    fit_args.push((attempt, (def, func, sig, type_args)));
                }
            }
            if !fitting.is_empty() {
                break;
            }
        }
        if fitting.is_empty() {
            fitting = first_fitting(fit_args);
        }
        // Of several, one that isn't generic fits most closely.
        if fitting.len() > 1 {
            let plain: Vec<_> = (fitting.iter())
                .filter(|(.., type_args)| type_args.is_empty())
                .cloned()
                .collect();
            if plain.len() == 1 {
                fitting = plain;
            }
        }
        // Of several, the ones taking each argument as it is, not wrapped in an optional;
        // then those taking each number nothing's decided as what it would be anyway, an
        // `i32` or `f64`: `string::from(100)` is the `From<i32>` one.
        for prefer_defaults in [false, true] {
            if fitting.len() < 2 {
                break;
            }
            let kept: Vec<_> = (fitting.iter())
                .filter(|(_, _, sig, _)| {
                    (sig.params.iter().zip(&found)).all(|(&param, &arg)| {
                        if prefer_defaults {
                            self.fits_as_default(param, arg)
                        } else {
                            matches!(self.u.shallow_ty(arg), Ty::Optional(_))
                                || !matches!(self.u.shallow_ty(param), Ty::Optional(_))
                        }
                    })
                })
                .cloned()
                .collect();
            if !kept.is_empty() {
                fitting = kept;
            }
        }
        let candidates = |c: &Self, defs: Vec<DefId>| -> Vec<(String, Span)> {
            (defs.into_iter())
                .filter_map(|d| match c.names.def(d).kind {
                    DefKind::Func(f) => Some((c.signature_text(f), c.names.def(d).span.clone())),
                    _ => None,
                })
                .collect()
        };
        if fitting.is_empty() {
            self.errors.push(TypeError::NoMatchingOverload {
                name: callee.to_string(),
                args: found.iter().map(|&t| self.describe(t)).collect(),
                candidates: candidates(self, named),
                span: self.span(call),
            });
            return self.u.table.error;
        }
        // Several fit, and an untyped closure can't wait to be checked until one is chosen.
        if fitting.len() > 1 && untyped.contains(&true) {
            self.errors.push(TypeError::AmbiguousCall {
                name: callee.to_string(),
                candidates: candidates(self, fitting.iter().map(|f| f.0).collect()),
                traits: Vec::new(),
                span: self.span(call),
            });
            return self.u.table.error;
        }
        // Several fit: what the result is used as later may decide.
        if fitting.len() > 1 {
            let result = self.u.fresh(VarKind::Any);
            let usual = match aliased {
                Some(_) => None,
                None => self.owner_by_defaults(first),
            };
            self.deferred.calls.push(PendingCall {
                call,
                name: callee.to_string(),
                args: args.to_vec(),
                found,
                fitting,
                result,
                usual,
            });
            return result;
        }
        let (def, func, sig, type_args) = fitting.pop().expect("exactly one");
        if let Some(owner) = self.owner_type(func, &type_args) {
            self.fit_alias(call, owner);
            if let Some(written) = owner_written
                && self.u.unify(owner, written).is_err()
            {
                self.mismatch(owner, written, self.span(call), None);
            }
        }
        self.finish_call(call, def, func, &sig, type_args, args, &found);
        sig.ret
    }

    /// Whether arguments of types `found` fit parameters `params` as they are, or with
    /// `converting`, also through `From`.
    pub(super) fn args_fit(
        &mut self,
        params: &[TypeId],
        found: &[TypeId],
        converting: bool,
    ) -> bool {
        (params.iter().zip(found))
            .all(|(&p, &a)| self.u.could_fit(p, a) || (converting && self.could_convert(p, a)))
    }

    pub(super) fn has_unknowns(&self, ty: TypeId) -> bool {
        let ty = self.u.shallow(ty);
        match self.u.get(ty) {
            Ty::Var(_) => true,
            t => t.children().into_iter().any(|c| self.has_unknowns(c)),
        }
    }

    /// Whether `ty` is of generic code: a type parameter or an associated type is in it.
    pub(super) fn has_params(&self, ty: TypeId) -> bool {
        let ty = self.u.shallow(ty);
        match self.u.get(ty) {
            Ty::Param(_) | Ty::Assoc { .. } => true,
            t => t.children().into_iter().any(|c| self.has_params(c)),
        }
    }

    /// For an overloaded call whose result is `result`, not decided yet: keeps the functions
    /// whose return type `keep` accepts, and if that leaves one, takes it now. A `match` on
    /// the call does this with what its arms can match.
    pub(super) fn decide_pending_by(
        &mut self,
        result: TypeId,
        keep: &dyn Fn(&Self, TypeId) -> bool,
    ) {
        let result = self.u.shallow(result);
        let Some(index) =
            (self.deferred.calls.iter()).position(|p| self.u.shallow(p.result) == result)
        else {
            return;
        };
        let mut p = self.deferred.calls.remove(index);
        let kept: Vec<_> = (p.fitting.iter())
            .filter(|(.., sig, _)| keep(self, sig.ret))
            .cloned()
            .collect();
        if kept.len() != 1 {
            self.deferred.calls.insert(index, p);
            return;
        }
        let (def, func, sig, type_args) = kept.into_iter().next().expect("exactly one");
        p.fitting.clear();
        let _ = self.u.unify(p.result, sig.ret);
        self.finish_call(p.call, def, func, &sig, type_args, &p.args, &p.found);
    }

    /// Reports `if which`, `which` a variable holding what one of several functions gives: a `bool`, or
    /// an optional. Either is a condition, and which it is changes what `which` is after it.
    pub(super) fn reject_undecided(&mut self, condition: Id<Expr>, ty: TypeId) {
        let ty = self.u.shallow(ty);
        if !matches!(self.ast.exprs[condition], Expr::Var(_)) || self.u.var_kind(ty).is_none() {
            return;
        }
        let Some(p) = (self.deferred.calls.iter()).find(|p| self.u.shallow(p.result) == ty) else {
            return;
        };
        let gives = |is: fn(&Ty) -> bool| {
            (p.fitting.iter()).any(|(.., sig, _)| is(self.u.shallow_ty(sig.ret)))
        };
        if !gives(|ty| matches!(ty, Ty::Bool)) || !gives(|ty| matches!(ty, Ty::Optional(_))) {
            return;
        }
        let candidates = (p.fitting.iter())
            .map(|&(def, func, ..)| (self.signature_text(func), self.names.def(def).span.clone()))
            .collect();
        self.errors.push(TypeError::AmbiguousCall {
            name: p.name.clone(),
            candidates,
            traits: Vec::new(),
            span: self.span(p.call),
        });
        // The optional, so what the condition guards is checked as if it had been said.
        self.decide_pending_by(ty, &|c, ret| matches!(c.u.shallow_ty(ret), Ty::Optional(_)));
    }

    /// `List::from([1, 2])`: a collection literal nothing else decides is an array, as it is
    /// everywhere, so of the overloads the one taking it as an array is meant.
    fn takes_literals_as_arrays(&self, sig: &Signature, found: &[TypeId]) -> bool {
        let mut any = false;
        for (&param, &arg) in sig.params.iter().zip(found) {
            if !matches!(
                self.u.var_kind(self.u.shallow(arg)),
                Some(VarKind::Collection { .. })
            ) {
                continue;
            }
            if !matches!(self.u.get(self.u.shallow(param)), Ty::Array { .. }) {
                return false;
            }
            any = true;
        }
        any
    }

    /// Keeps the functions of the type `p`'s call is on with its parameters' defaults, if any fit.
    fn keep_usual(&mut self, p: &mut PendingCall) {
        let Some(usual) = p.usual else { return };
        let kept: Vec<_> = (p.fitting.iter())
            .filter(|(_, func, _, type_args)| {
                (self.owner_type(*func, type_args))
                    .is_some_and(|owner| self.u.could_fit(usual, owner))
            })
            .cloned()
            .collect();
        if !kept.is_empty() {
            p.fitting = kept;
        }
    }

    /// `Quat::identity().w`: `ty`, of a call not decided yet, has to be known here, so it's
    /// the one the type's parameters' defaults say, if they say one.
    pub(super) fn settle_usual(&mut self, ty: TypeId) {
        let ty = self.u.shallow(ty);
        if self.u.var_kind(ty) != Some(VarKind::Any) {
            return;
        }
        let Some(index) = (self.deferred.calls.iter())
            .position(|p| p.usual.is_some() && self.u.shallow(p.result) == ty)
        else {
            return;
        };
        let mut p = self.deferred.calls.remove(index);
        self.keep_usual(&mut p);
        self.deferred.calls.insert(index, p);
        self.decide_pending_by(ty, &|_, _| true);
    }

    /// Decides the calls more than one function fitted, now that more is known about their
    /// results: `let a = make(); a + 1` takes the `make` giving a number. One decided can tell
    /// another's result, so until nothing changes; what's still undecided is reported.
    pub(super) fn resolve_pending_calls(&mut self) {
        let mut pending = std::mem::take(&mut self.deferred.calls);
        loop {
            let mut progress = false;
            let mut undecided = Vec::new();
            for mut p in pending {
                let fits = |c: &Self, sig: &Signature| {
                    c.u.could_fit(p.result, sig.ret)
                        && sig
                            .params
                            .iter()
                            .zip(&p.found)
                            .all(|(&x, &y)| c.u.could_fit(x, y))
                };
                p.fitting.retain(|(.., sig, _)| fits(self, sig));
                if p.fitting.len() > 1 {
                    let plain: Vec<_> = (p.fitting.iter())
                        .filter(|(.., type_args)| type_args.is_empty())
                        .cloned()
                        .collect();
                    if plain.len() == 1 {
                        p.fitting = plain;
                    }
                }
                if p.fitting.len() > 1 {
                    let arrays: Vec<_> = (p.fitting.iter())
                        .filter(|(.., sig, _)| self.takes_literals_as_arrays(sig, &p.found))
                        .cloned()
                        .collect();
                    if arrays.len() == 1 {
                        p.fitting = arrays;
                    }
                }
                if p.fitting.len() == 1 {
                    let (def, func, sig, type_args) = p.fitting.pop().expect("exactly one");
                    let _ = self.u.unify(p.result, sig.ret);
                    self.finish_call(p.call, def, func, &sig, type_args, &p.args, &p.found);
                    progress = true;
                } else {
                    undecided.push(p);
                }
            }
            pending = undecided;
            if pending.is_empty() {
                break;
            }
            if !progress {
                // One at a time: the first settled can tell the others'.
                let Some(p) = pending.iter_mut().find(|p| p.usual.is_some()) else {
                    break;
                };
                self.keep_usual(p);
                p.usual = None;
            }
        }
        for p in pending {
            let candidates = (p.fitting.iter())
                .map(|(def, func, ..)| {
                    (
                        self.signature_text(*func),
                        self.names.def(*def).span.clone(),
                    )
                })
                .collect();
            self.errors.push(TypeError::AmbiguousCall {
                name: p.name,
                candidates,
                traits: Vec::new(),
                span: self.span(p.call),
            });
            // Already reported: don't also say its result can't be inferred.
            self.u.poison(p.result);
        }
    }

    /// Records that `call` calls `func` (`def`) and checks its arguments, of types `found`.
    #[allow(clippy::too_many_arguments)]
    /// `embed("roms/a.ch8")` of `fn embed(path: string) -> [u8; @file_size(path)]`: the value
    /// parameter `path` its types name is the argument, which has to be known while compiling.
    /// `None` if it has none; else whether each was.
    fn bind_from_params(
        &mut self,
        func: Id<Func>,
        type_args: &[TypeId],
        args: &[Id<Expr>],
    ) -> Option<bool> {
        let from = self.ast.funcs[func].from_params.clone();
        if from.is_empty() {
            return None;
        }
        let mut known = true;
        let own = self.own_type_params(func);
        let inherited = type_args.len() - own.len();
        for (generic, param) in from {
            let (Some(&arg), Some(&var), Some(&def)) =
                (args.get(param), type_args.get(inherited + generic), own.get(generic))
            else {
                continue;
            };
            let expected = self.value_params.get(&def).copied();
            match self.known_value(arg, expected) {
                Some(value) => {
                    let _ = self.u.unify(var, value);
                }
                None => {
                    known = false;
                    let declared = &self.ast.funcs[func].params[param];
                    self.errors.push(TypeError::ArgNotKnown {
                        param: declared.name.name.to_string(),
                        func: self.ast.funcs[func].name.name.to_string(),
                        span: self.span(arg),
                        declared: declared.name.span.clone(),
                    });
                }
            }
        }
        Some(known)
    }

    /// `expr` as a value in a type, if it's known while compiling: text, a number or `true`
    /// written out, a constant of one, a value parameter, or an enum's variant.
    fn known_value(&mut self, expr: Id<Expr>, expected: Option<TypeId>) -> Option<TypeId> {
        use crate::ty::Value;
        let value = match &self.ast.exprs[expr] {
            Expr::Str(text) => Value::Text(text.clone()),
            Expr::Bool(b) => Value::Bool(*b),
            &Expr::Int(n) => return Some(self.lower_number(n as u128, expected, self.span(expr))),
            Expr::Var(_) => {
                let def = self.names.expr(expr)?;
                if let Some(&bound) = self.bound.get(&def) {
                    return Some(bound);
                }
                match self.names.def(def).kind {
                    DefKind::Const(c) => return self.known_value(self.ast.consts[c].value, expected),
                    DefKind::Variant { .. } => Value::Variant(def),
                    _ if self.value_params.contains_key(&def) => {
                        return Some(self.u.intern(Ty::Param(def)));
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(self.u.intern(Ty::Value(value)))
    }

    fn finish_call(
        &mut self,
        call: Id<Expr>,
        def: DefId,
        func: Id<Func>,
        sig: &Signature,
        type_args: Vec<TypeId>,
        args: &[Id<Expr>],
        found: &[TypeId],
    ) {
        self.records.callees.insert(call, def);
        let _ = self.bind_from_params(func, &type_args, args);
        self.require_bounds(func, &type_args, self.span(call));
        if !type_args.is_empty() {
            self.type_args.insert(call, type_args);
        }
        for (i, ((&arg, &param), &ty)) in args.iter().zip(&sig.params).zip(found).enumerate() {
            let declared = &self.ast.funcs[func].params[i];
            if declared.out && !matches!(self.ast.exprs[arg], Expr::Out(_)) {
                self.errors.push(TypeError::NeedsOut {
                    param: declared.name.name.to_string(),
                    span: self.span(arg),
                    declared_at: declared.name.span.clone(),
                });
                continue;
            }
            let from = declared.ty.map(|t| self.ast.types.span(t).clone());
            // One not checked while choosing: as the one chosen wants.
            if self.untyped(arg)
                && !self.records.closures.contains_key(&arg)
                && !self.records.callees.contains_key(&arg)
            {
                self.expect(arg, param, from);
                continue;
            }
            if !self.coerce_declared(arg, param, ty) {
                self.mismatch_at(arg, param, ty, from);
            }
        }
    }

    /// For a function value naming `first` and others with its name: the one whose type fits
    /// `expected`, or else the one that isn't generic. `None` if `first` is alone.
    pub(super) fn pick_function(
        &mut self,
        expr: Id<Expr>,
        first: DefId,
        expected: Option<TypeId>,
    ) -> Option<Id<Func>> {
        let all = self.seen_overloads(first, &self.span(expr));
        if all.len() < 2 {
            return None;
        }
        let funcs: Vec<(DefId, Id<Func>)> = (all.into_iter())
            .filter_map(|d| match self.names.def(d).kind {
                DefKind::Func(f) => Some((d, f)),
                _ => None,
            })
            .collect();
        let fits = |c: &mut Self, f: Id<Func>| {
            let (sig, _) = c.instantiate(f);
            let ty = c.u.intern(Ty::Fn {
                params: sig.params,
                ret: sig.ret,
            });
            expected.is_none_or(|e| c.u.could_fit(e, ty))
        };
        let mut chosen = None;
        for &(def, f) in &funcs {
            if fits(self, f) && (chosen.is_none() || self.names.type_params(f).is_empty()) {
                chosen = Some((def, f));
            }
        }
        let (def, f) = chosen.unwrap_or(funcs[0]);
        self.records.callees.insert(expr, def);
        Some(f)
    }

    /// Reports a trait's methods sharing a name and taking as many parameters: an
    /// implementation's is matched to the trait's by those alone.
    pub(super) fn check_trait_overloads(&mut self) {
        let from = self.from.unit;
        for (_, t) in self.ast.traits.iter().filter(|(id, _)| id.unit() >= from) {
            for (i, &m) in t.methods.iter().enumerate() {
                let name = &self.ast.funcs[m].name;
                let clash = (t.methods[..i].iter())
                    .filter(|&&p| self.ast.funcs[p].name.name == name.name)
                    .find_map(|&p| self.default_clash(p, m, &|_| true));
                if let Some(clash) = clash {
                    self.errors.push(clash);
                    continue;
                }
                let Some(&previous) = t.methods[..i].iter().find(|&&p| self.ast.same_method(p, m))
                else {
                    continue;
                };
                self.errors.push(TypeError::DuplicateOverload {
                    name: self.ast.funcs[m].name.name.to_string(),
                    span: self.ast.funcs[m].name.span.clone(),
                    previous: self.ast.funcs[previous].name.span.clone(),
                });
            }
        }
    }

    /// Reports functions sharing a name that can't be told apart: neither generic, and taking
    /// and giving the same types.
    pub(super) fn check_overloads(&mut self) {
        let firsts: Vec<DefId> = (self.own_funcs())
            .filter_map(|(id, _)| self.names.try_func(id))
            .filter(|&def| self.names.overloads(def).len() > 1)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        for first in firsts {
            let funcs: Vec<(Id<Func>, Span)> = (self.names.overloads(first).into_iter())
                .filter_map(|d| match self.names.def(d).kind {
                    DefKind::Func(f) => Some((f, self.names.def(d).span.clone())),
                    _ => None,
                })
                .collect();
            for (i, (f, span)) in funcs.iter().enumerate() {
                let earlier: Vec<(Id<Func>, Span)> = (funcs[..i].iter())
                    .filter(|(g, _)| !never_seen_together(self.ast, self.names, *f, *g))
                    .cloned()
                    .collect();
                // The same types, as far as they're known: an integer not yet decided counts as
                // the same as any integer.
                let alike =
                    |c: &Self, x: TypeId, y: TypeId| c.u.could_fit(x, y) && c.u.could_fit(y, x);
                // A trait's method, in an implementation of it, isn't another of the type's own
                // of the same name, or another trait's: the type's own is called, and a trait's
                // through the trait, `Show::show(&x)`.
                let same = earlier.iter().find(|(g, _)| {
                    let (fs, gs) = (&self.sigs[*f], &self.sigs[*g]);
                    !self.implements_trait(*f)
                        && !self.implements_trait(*g)
                        && self.names.type_params(*f).is_empty()
                        && self.names.type_params(*g).is_empty()
                        && fs.params.len() == gs.params.len()
                        && (fs.params.iter().zip(&gs.params)).all(|(&x, &y)| alike(self, x, y))
                        && alike(self, fs.ret, gs.ret)
                });
                if let Some((_, previous)) = same {
                    self.errors.push(TypeError::DuplicateOverload {
                        name: self.ast.funcs[*f].name.name.to_string(),
                        span: span.clone(),
                        previous: previous.clone(),
                    });
                    continue;
                }
                let clash = earlier.iter().find_map(|&(g, _)| {
                    let (fs, gs) = (&self.sigs[*f], &self.sigs[g]);
                    let comparable = !self.implements_trait(*f)
                        && !self.implements_trait(g)
                        && self.names.type_params(*f).is_empty()
                        && self.names.type_params(g).is_empty()
                        && alike(self, fs.ret, gs.ret);
                    let same = |given: usize| {
                        (fs.params.iter().zip(&gs.params).take(given)).all(|(&x, &y)| alike(self, x, y))
                    };
                    comparable.then(|| self.default_clash(g, *f, &same))?
                });
                if let Some(clash) = clash {
                    self.errors.push(clash);
                    continue;
                }
                // `view(&self)` and `view(&mut self)`: which is called would depend on whether
                // the caller has a `&mut`, so the one that changes is named apart.
                let only_mut_differs = earlier.iter().find_map(|&(g, ref previous)| {
                    let (fs, gs) = (&self.sigs[*f], &self.sigs[g]);
                    let comparable = self.names.type_params(*f).is_empty()
                        && self.names.type_params(g).is_empty()
                        && fs.params.len() == gs.params.len();
                    if !comparable {
                        return None;
                    }
                    let mut mutable = None;
                    for (&x, &y) in fs.params.iter().zip(&gs.params) {
                        if alike(self, x, y) {
                            continue;
                        }
                        let (
                            &Ty::Ref {
                                mutable: mx,
                                to: tx,
                            },
                            &Ty::Ref {
                                mutable: my,
                                to: ty,
                            },
                        ) = (self.u.shallow_ty(x), self.u.shallow_ty(y))
                        else {
                            return None;
                        };
                        if mx == my || !alike(self, tx, ty) {
                            return None;
                        }
                        mutable = Some(if mx { *f } else { g });
                    }
                    mutable.map(|m| (m, previous.clone()))
                });
                if let Some((mutable, previous)) = only_mut_differs {
                    let name = &self.ast.funcs[mutable].name;
                    let renamed = format!("{}_mut", name.name);
                    self.errors.push(TypeError::MutOverload {
                        name: name.name.to_string(),
                        span: name.span.clone(),
                        previous: if mutable == *f {
                            previous
                        } else {
                            span.clone()
                        },
                        fix: Fix::replace(
                            msg!["rename it ", message::code(&renamed)],
                            name.span.clone(),
                            renamed,
                        ),
                    });
                }
            }
        }
    }

    /// `f(x: i32)` and `f(x: i32, y: i32 = 0)`: a number of arguments both `previous` and
    /// `func` take, at least one of them with defaults for the rest, where `same` says those
    /// arguments don't tell them apart.
    fn default_clash(
        &self,
        previous: Id<Func>,
        func: Id<Func>,
        same: &dyn Fn(usize) -> bool,
    ) -> Option<TypeError> {
        let (f, p) = (&self.ast.funcs[func], &self.ast.funcs[previous]);
        let least = f.required().max(p.required());
        let most = f.params.len().min(p.params.len());
        let given = (least..=most).find(|&given| {
            (given < f.params.len() || given < p.params.len()) && same(given)
        })?;
        // Told where a default is left out.
        let (span, other) = match given < f.params.len() {
            true => (f, p),
            false => (p, f),
        };
        let on_self = f.params.first().is_some_and(|p| &*p.name.name == som_lang::SELF_VALUE);
        Some(TypeError::DefaultClash {
            name: f.name.name.to_string(),
            given: given - usize::from(on_self),
            both: given < other.params.len(),
            span: span.name.span.clone(),
            previous: other.name.span.clone(),
        })
    }

    /// How many arguments a call of `func` gives, for its parameters from the `first`th.
    pub(super) fn arg_count(&self, func: Id<Func>, first: usize) -> ArgCount {
        let takes = self.names.takes(self.ast, func);
        ArgCount {
            least: takes.start().saturating_sub(first),
            most: (!self.ast.funcs[func].variadic).then(|| takes.end() - first),
        }
    }

    /// Whether `found` arguments, for `func`'s parameters from the `first`th, are as many as it
    /// takes; `defaults` asks instead whether they are with defaults for the rest.
    pub(super) fn count_fits(&self, func: Id<Func>, first: usize, found: usize, defaults: bool) -> bool {
        let written = self.ast.funcs[func].params.len();
        let all = found + first >= written;
        all != defaults && self.arg_count(func, first).holds(found)
    }

    fn check_args(
        &mut self,
        call: Id<Expr>,
        name: &str,
        func: Id<Func>,
        params: &[TypeId],
        args: &[Id<Expr>],
    ) {
        self.check_args_from(call, name, func, 0, params, args);
    }

    /// Checks `args` against `params`, which are `func`'s parameters starting at `first`.
    pub(super) fn check_args_from(
        &mut self,
        call: Id<Expr>,
        name: &str,
        func: Id<Func>,
        first: usize,
        params: &[TypeId],
        args: &[Id<Expr>],
    ) {
        // A variadic extern takes any number of extra arguments after its parameters.
        let takes = self.arg_count(func, first);
        if !takes.holds(args.len()) {
            // `@Range(1)` is a call nothing can write: it's said as the attribute.
            let attribute = (name.strip_suffix(som_lang::ATTRIBUTE_NEW)).and_then(|n| n.strip_suffix("::"));
            self.errors.push(TypeError::WrongArgCount {
                name: attribute.map_or_else(|| name.to_string(), |n| format!("@{n}")),
                takes,
                found: args.len(),
                span: self.span(call),
            });
            self.infer_all(args);
            return;
        }
        for (i, (&arg, &param)) in args.iter().zip(params).enumerate() {
            let declared = &self.ast.funcs[func].params[first + i];
            if declared.out && !matches!(self.ast.exprs[arg], Expr::Out(_)) {
                self.errors.push(TypeError::NeedsOut {
                    param: declared.name.name.to_string(),
                    span: self.span(arg),
                    declared_at: declared.name.span.clone(),
                });
                self.infer(arg);
                continue;
            }
            // The `push` of a value in an array's `for` or `if` isn't written: there's no showing it.
            let from = (declared.ty.filter(|_| !self.ast.collected.contains(&call)))
                .map(|t| self.ast.types.span(t).clone());
            if self.ast.funcs[func].body.is_none() && !self.ast.funcs[func].in_trait {
                self.for_c.insert(arg);
            }
            if let Ty::Param(def) = *self.u.table.get(self.sigs[func].params[first + i])
                && (self.names.bounds(def).iter()).any(|&bound| self.is_by_contents(bound))
            {
                self.deferred.given_for.push((param, self.span(call), arg));
            }
            self.expect(arg, param, from);
        }
        // C reads a variadic function's extra arguments as C types: text has to be a `cstr`.
        for &extra in args.iter().skip(params.len()) {
            let ty = self.infer(extra);
            if self.u.var_kind(ty) == Some(VarKind::Text) {
                let cstr = self.u.table.cstr;
                let _ = self.u.unify(ty, cstr);
            } else if self.u.shallow(ty) == self.u.table.text {
                self.errors.push(TypeError::StrToC {
                    span: self.span(extra),
                    for_c: true,
                });
            } else {
                // C reads the bytes it's given as the type its format says: numbers, pointers
                // and `cstr`. An optional, a reference or a struct would be read as garbage.
                let shown = self.u.shallow(ty);
                let what = match self.u.get(shown) {
                    Ty::Optional(_) => Some(NotForC::Optional),
                    Ty::Ref { .. } => Some(NotForC::Reference),
                    Ty::Struct(..) | Ty::Array { .. } | Ty::Slice(_) | Ty::Unit | Ty::Fn { .. } => {
                        Some(NotForC::Other)
                    }
                    _ => None,
                };
                if let Some(what) = what {
                    self.errors.push(TypeError::NotForC {
                        ty: self.describe(ty),
                        what,
                        span: self.span(extra),
                    });
                }
            }
        }
    }

    /// The span from `method`'s name to the `)` of a call given nothing, which a property
    /// goes in place of. `None` when it's given something.
    pub(super) fn bare_call(
        &self,
        call: Id<Expr>,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> Option<Span> {
        if !args.is_empty() {
            return None;
        }
        let call = self.span(call);
        let end = call.start_offset + call.length;
        Some(Span {
            end: call.end,
            length: end - method.span.start_offset,
            ..method.span.clone()
        })
    }
}
