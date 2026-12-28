use std::collections::HashSet;

use som_ast::{Ast, Child, Stmt, BinOp, Expr, Func, Id};
use som_base::PerId;
use som_lang::{IntTy, LangTrait};
use som_resolve::DefKind;

use super::Checker;
use crate::error::TypeError;
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;
use crate::{Signature, Typed};

impl Checker<'_> {
    pub(super) fn check_program(&mut self) {
        self.check_items(None);
    }

    /// Checks the program; or, for an instance, everything about it but its functions' and
    /// constants' bodies, then only function `only`'s body.
    pub(super) fn check_items(&mut self, only: Option<Id<Func>>) {
        self.check_declarations();
        self.check_bodies(only);
        self.check_after_bodies();
    }

    /// What's said of the program's items before any body is checked: what its structs hold,
    /// what its impl blocks are for, what its functions take and give.
    pub(super) fn check_declarations(&mut self) {
        self.lower_value_params();
        self.note_distinct_params();
        self.check_aliases();
        self.check_distinct_types();
        // Struct fields and function signatures first, so bodies can use them in any order.
        self.lower_structs();
        // Impl blocks' targets and associated types, which signatures can name.
        self.build_impls();
        // After the impls, so `I::Item` in a bound's arguments is known for any `I`.
        self.lower_bound_args();
        self.note_impl_bound_args();
        self.lower_signatures();
        self.check_impls();
        self.check_derives();
        self.check_requires();
    }

    /// What waits on the bodies: what they left to decide once the rest is known.
    pub(super) fn check_after_bodies(&mut self) {
        self.settle_trait_calls();
        // After the bodies, which decide unwritten return types and what results are used as.
        self.resolve_pending_calls();
        self.check_overloads();
        self.check_trait_overloads();
        self.check_called();
        self.check_anys();
        self.check_assoc_equal();
        self.check_obligations();
        self.check_deferred();
    }

    /// The types of value parameters, which the types of fields and parameters can use.
    fn lower_value_params(&mut self) {
        let aliases = (self.own_aliases().into_iter())
            .flat_map(|(alias, def)| alias.generics.iter().zip(self.names.alias_params(def)));
        let generics = (self.own_structs())
            .flat_map(|(id, s)| s.generics.iter().zip(self.names.struct_params(id)))
            .chain(
                (self.own_impls().into_iter())
                    .flat_map(|(id, block)| block.generics.iter().zip(&self.names.impls[id].params)),
            )
            .chain(
                (self.own_funcs())
                    .flat_map(|(id, f)| f.generics.iter().zip(self.names.type_params(id))),
            )
            .chain(aliases);
        for (generic, &def) in generics.collect::<Vec<_>>() {
            if let Some(ty) = generic.ty {
                let lowered = self.lower(ty);
                // `S is FileState`: an enum whose variants hold nothing, one of them as the value.
                let plain_enum = self.is_plain_enum(&self.u.get(lowered).clone());
                // `path: string`, named in a type: text known while compiling.
                let text = lowered == self.u.table.text;
                if !matches!(self.u.get(lowered), Ty::Int(_) | Ty::Bool | Ty::Error)
                    && !plain_enum
                    && !text
                {
                    self.errors.push(TypeError::InvalidValueParamType {
                        ty: self.describe(lowered),
                        span: self.ast.types.span(ty).clone(),
                    });
                }
                if plain_enum
                    && let Ty::Struct(e, _) = *self.u.get(lowered)
                    && let DefKind::Struct(s) = self.names.def(e).kind
                    && let Some(&first) = self.names.variants(s).first()
                {
                    self.records.first_variants.insert(def, first);
                }
                self.value_params.insert(def, lowered);
            }
        }
    }

    fn check_aliases(&mut self) {
        // Every type alias, used or not, so one that refers to itself is reported.
        // Its parameters stand for themselves.
        for (_, def) in self.own_aliases() {
            if let DefKind::Alias { ty } = self.names.def(def).kind {
                self.expanding.push(def);
                self.lower(ty);
                self.expanding.pop();
            }
        }
    }

    fn lower_structs(&mut self) {
        for (id, s) in self.own_structs() {
            // An enum's payload: every variant's fields, one variant after another.
            let fields = (s.fields.iter().chain(s.payload()))
                .map(|f| self.lower(f.ty))
                .collect();
            *self.records.structs.get_mut(id) = fields;
        }
        for (id, s) in self.own_structs() {
            let common = self.common_fields(id, s);
            *self.records.common.get_mut(id) = common;
        }
    }

    fn lower_signatures(&mut self) {
        for (id, func) in self.own_funcs() {
            self.lower_signature(id, func);
        }
        self.current_func = None;
    }

    /// What function `id` takes and gives, with its generic parameters as bound now.
    pub(super) fn lower_signature(&mut self, id: Id<Func>, func: &som_ast::Func) {
        self.current_func = Some(id);
        let params = func
            .params
            .iter()
            .map(|p| {
                let ty = match p.ty {
                    Some(ty) => self.lower(ty),
                    None => self.u.fresh(VarKind::Any),
                };
                // Passed as a pointer to the caller's variable.
                match p.out {
                    true => self.u.intern(Ty::Ref {
                        mutable: true,
                        to: ty,
                    }),
                    false => ty,
                }
            })
            .collect();
        let ret = match (func.returns, func.body) {
            _ if func.never_returns => self.u.table.unit,
            // `prop xy: Vector = …`: a property's type can leave its arguments to its value,
            // as a `let`'s can.
            (Some(ty), _) if func.prop => {
                self.hints.omitted_args_ok = true;
                let ret = self.lower(ty);
                self.hints.omitted_args_ok = false;
                ret
            }
            (Some(ty), _) => self.lower(ty),
            (None, None) => self.u.table.unit,
            // A `@test` gives a `!` without saying so: `?` in it fails it.
            (None, Some(body)) if func.test && matches!(self.ast.exprs[body], Expr::Block { .. }) => {
                let unit = self.u.table.unit;
                self.outcome_of(unit)
            }
            // `fn draw() { line(a, b) }`: a block gives nothing without a `->`, whatever its
            // last line gives. Only `= value` decides the type.
            (None, Some(body)) if !func.prop && matches!(self.ast.exprs[body], Expr::Block { .. }) => {
                self.u.table.unit
            }
            (None, Some(_)) => self.u.fresh(VarKind::Any),
        };
        *self.sigs.get_mut(id) = Signature { params, ret };
        for (i, &def) in self.names.params(id).iter().enumerate() {
            self.locals.insert(def, self.sigs[id].params[i]);
        }
    }

    fn check_requires(&mut self) {
        // `@require i < self.len`: conditions, in terms of the parameters.
        let bool = self.u.table.bool;
        for (id, func) in self.own_funcs() {
            self.current_func = Some(id);
            for clause in &func.requires {
                self.expect(clause.condition, bool, None);
            }
            // `@contract result < .capacity`: `result` is what it gives.
            if let Some(result) = self.names.result_of(id) {
                self.locals.insert(result, self.sigs[id].ret);
                for clause in &func.ensures {
                    self.expect(clause.condition, bool, None);
                }
            }
            // `@contract kernel(i) => i < items.len`: `i` is what `kernel` takes.
            for (fact, (param, called_with)) in func.calls.iter().zip(self.names.call_facts(id)) {
                let takes = param.and_then(|p| self.called_with(id, p, called_with.len(), fact));
                for (k, &def) in called_with.iter().enumerate() {
                    let ty = takes.as_ref().map_or(self.u.table.error, |t| t[k]);
                    self.locals.insert(def, ty);
                }
                self.expect(fact.fact.condition, bool, None);
            }
            // `@effect .len = N`: a whole number.
            for effect in &func.effects {
                if let som_ast::EffectChange::SetTo(value) | som_ast::EffectChange::AddBy(value) =
                    effect.change
                {
                    let number = self.u.fresh(VarKind::Integer);
                    self.expect(value, number, None);
                }
            }
        }
        self.current_func = None;
    }

    /// What parameter `param` of function `func`, a function, takes, said of in `fact` as
    /// taking `count`. `None` where it isn't one, or takes other than `count`, which is said.
    fn called_with(
        &mut self,
        func: Id<Func>,
        param: usize,
        count: usize,
        fact: &som_ast::CallFact,
    ) -> Option<Vec<TypeId>> {
        let ty = self.sigs[func].params[param];
        let span = fact.callee.span.clone();
        let Some(signature) = self.signature_of(ty) else {
            self.errors.push(TypeError::NotAFunction {
                name: fact.callee.name.to_string(),
                ty: self.describe(ty),
                span,
            });
            return None;
        };
        let Ty::Fn { params, .. } = self.u.get(signature).clone() else {
            return None;
        };
        if params.len() != count {
            let called = self.u.display(signature, self.names);
            self.errors.push(TypeError::ClosureParamCount {
                takes: count,
                given: params.len(),
                called,
                span,
            });
            return None;
        }
        Some(params)
    }

    /// `@if N == 4 { pub prop last = … }`: a member only some instances have, whose type its
    /// body couldn't decide here (it uses what only those instances have) has to say it:
    /// otherwise what uses it would decide it, perhaps not as the instance does.
    fn member_type_known(&mut self, id: Id<Func>) {
        let func = &self.ast.funcs[id];
        if func.when.is_empty() || func.returns.is_some() || !self.bound.is_empty() {
            return;
        }
        let ret = self.u.shallow(self.sigs[id].ret);
        if matches!(self.u.var_kind(ret), Some(VarKind::Any)) {
            self.errors.push(TypeError::MemberTypeUnwritten {
                name: func.name.name.to_string(),
                span: func.name.span.clone(),
            });
        }
    }

    pub(super) fn check_bodies(&mut self, only: Option<Id<Func>>) {
        // Each with a name: one written in place is checked there, with what's expected of it.
        // For an instance, as they're used.
        for (id, c) in self.own_consts() {
            // Not one in a branch left out for this system.
            if !c.in_place && only.is_none() && self.names.try_const_def(id).is_some() {
                self.check_const(id);
            }
        }
        // Members only some instances have first: what one gives, its type unwritten, is
        // what its body decides here, before anything using it does.
        let members_first = (self.own_funcs().filter(|(_, f)| !f.when.is_empty()))
            .chain(self.own_funcs().filter(|(_, f)| f.when.is_empty()));
        for (id, func) in members_first {
            if func.body.is_some() && only.is_none_or(|only| only == id) {
                self.check_func(id);
                self.settle(func.name.span.clone());
                self.member_type_known(id);
            }
        }
        // Once bodies are checked: what a function gives can be what its body is.
        if only.is_none() {
            self.check_tests();
        }
        self.current_func = None;
    }

    fn check_deferred(&mut self) {
        // Conversions chosen once what they convert is known. If it still isn't, that's
        // reported where it's made, not here.
        for (expr, expected, found, from) in std::mem::take(&mut self.deferred.conversions) {
            if self.from_conversion(expr, expected, found)
                || self.conversion_undecided(expected, found)
            {
                continue;
            }
            self.mismatch_at(expr, expected, found, from);
        }

        // `"total: {n}"`: what's written in has to be shown as text. Through references.
        if let Some(display) = self.names.lang(LangTrait::Display) {
            for (expr, ty) in std::mem::take(&mut self.deferred.displayed) {
                // `"{5}"`: a number nothing else decides is an `i32` or `f64`.
                self.default_numbers(ty);
                let mut shown = self.u.shallow(ty);
                while let Ty::Ref { to, .. } = *self.u.get(shown) {
                    shown = self.u.shallow(to);
                }
                // `"{[1, 2]}"`: a collection nothing else decides is an array.
                if let Some(VarKind::Collection { element, len }) = self.u.var_kind(shown) {
                    let array = self.u.intern(Ty::Array { element, len });
                    let _ = self.u.unify(shown, array);
                    self.default_numbers(element);
                }
                // `"{nibbles.map(char::from_hex)}"`: an iterator of what a string collects
                // is written as that string.
                let text = self.u.table.text;
                if !self.implements(shown, display) && self.collect_conversion(expr, text, shown) {
                    continue;
                }
                if !self.implements(shown, display) {
                    self.errors.push(TypeError::NotDisplay {
                        ty: self.describe(ty),
                        span: self.span(expr),
                    });
                }
            }
        }
        for (expr, op, lhs, rhs) in std::mem::take(&mut self.deferred.ops) {
            if self.trait_op(expr, op, lhs).is_some() {
                continue;
            }
            // `P { a: 1 } == P { a: 1 }`: with a number nothing else decides, as it ends up.
            if (self.default_numbers(lhs) | self.default_numbers(rhs))
                && self.trait_op(expr, op, lhs).is_some()
            {
                continue;
            }
            if self.operand_ok(op, lhs) == Some(false) || self.u.var_kind(lhs) == Some(VarKind::Any)
            {
                self.invalid_operands(expr, op, lhs, rhs);
            }
        }
    }

    /// Checks function `id`'s body, once: in order, or sooner, when a call needs the return
    /// type it decides because it isn't written. Whatever the body being checked had going
    /// is put back afterwards.
    pub(super) fn check_func(&mut self, id: Id<Func>) {
        let func = &self.ast.funcs[id];
        let Some(body) = func.body else { return };
        if !self.checked.insert(id) {
            return;
        }
        let returns = self.returns.take();
        let narrowed = std::mem::take(&mut self.narrowed);
        let outer = (
            self.current_func.replace(id),
            std::mem::take(&mut self.loop_depth),
            self.take_hints(),
        );
        // A member only some instances have (`@if N >= 3 { prop z … }`), checked generically:
        // for its type, which its body can decide. What's wrong in it is said per instance. One
        // whose conditions hold and say nothing of an instance (`@if !WEB { … }`) is checked as any other.
        let mut quiet = false;
        if !(self.names.type_params(id).iter()).any(|p| self.bound.contains_key(p)) {
            for &condition in &func.when {
                // Each once: a `bool` worked out while compiling, `N >= 3` or `T == f32`.
                if self.exprs[condition].is_none() {
                    let bool = self.u.table.bool;
                    self.expect(condition, bool, None);
                }
                let holds = self.settled_bool(condition);
                // Of a constant worked out by running code: checked again once it is.
                if holds.is_none() {
                    self.needs_unknown(condition);
                }
                quiet |= holds != Some(true) || self.over_params(condition);
            }
        }
        let before = self.errors.len();
        self.check_body(id, func, body);
        self.check_moves_out(body);
        self.check_main_params(id, func);
        self.check_main_returns(id, func, body);
        // After the body, which decides a return type that isn't written.
        if func.prop {
            self.check_prop(id, func);
        }
        if quiet {
            self.errors.truncate(before);
            self.records.per_instance.insert(id);
        }
        self.returns = returns;
        self.narrowed = narrowed;
        (self.current_func, self.loop_depth, self.hints) = outer;
    }

    /// Each `@test` takes nothing and gives nothing back, or a `!`: the runner calls it with
    /// nothing, and a failure is what fails it.
    fn check_tests(&mut self) {
        for &id in self.names.tests() {
            let sig = &self.sigs[id];
            let ret = self.u.shallow(sig.ret);
            // Still unknown: its body never gets to the end, like `@impossible;`.
            let given = self.outcome_inner(ret).map_or(ret, |ok| self.u.shallow(ok));
            let gives = matches!(self.u.table.get(given), Ty::Unit | Ty::Var(_));
            let func = &self.ast.funcs[id];
            if !sig.params.is_empty() || !gives || !func.generics.is_empty() {
                self.errors.push(TypeError::TestSignature {
                    span: func.name.span.clone(),
                });
            }
        }
    }

    /// Checks constant `id`'s value, once: in order, or sooner, when a value naming it needs
    /// its type. Without a written type, it's what its value would be with nothing else
    /// said: `60` is an `i32`, wherever it's used.
    pub(super) fn check_const(&mut self, id: Id<som_ast::Const>) -> TypeId {
        let def = self.names.const_def(id);
        if !self.checked_consts.insert(id) {
            // Made of itself, which is reported as that.
            return self.locals.get(&def).copied().unwrap_or(self.u.table.error);
        }
        let c = &self.ast.consts[id];
        let outer = (
            self.current_func.take(),
            self.returns.take(),
            std::mem::take(&mut self.narrowed),
            self.hints.expected.take(),
            self.hints.expected_here.take(),
        );
        let ty = match c.ty {
            Some(written) => {
                let ty = self.lower(written);
                // Known before the value is checked, for a use inside it.
                self.locals.insert(def, ty);
                let from = self.ast.types.span(written).clone();
                self.expect(c.value, ty, Some(from));
                ty
            }
            None => {
                let ty = self.infer(c.value);
                self.text_as_string(ty);
                if let Some(kind) = self.untyped_number(c.value) {
                    self.untyped.insert(id, kind);
                    // Its own type, as it's worked out: one that holds it.
                    if kind == VarKind::Int
                        && let Some(n) = self.const_number(c.value)
                        && i32::try_from(n).is_err()
                    {
                        let wide = if n < 0 || n <= i64::MAX as i128 {
                            Ty::Int(IntTy::I64)
                        } else {
                            Ty::Int(IntTy::U64)
                        };
                        let wide = self.u.intern(wide);
                        let _ = self.u.unify(ty, wide);
                    }
                }
                self.default_numbers(ty);
                ty
            }
        };
        self.locals.insert(def, ty);
        self.settle(c.name.span.clone());
        (
            self.current_func,
            self.returns,
            self.narrowed,
            self.hints.expected,
            self.hints.expected_here,
        ) = outer;
        ty
    }

    /// What `main` gives is the program's exit code: an integer, or nothing. A script ending
    /// in `"done"` gives a `string`, which can't be one.
    fn check_main_returns(&mut self, id: Id<Func>, func: &Func, body: Id<Expr>) {
        let def = self.names.func(id);
        let top_level = self.ast.modules[self.names.def(def).module].name.is_empty()
            && self.names.impl_of(id).is_none();
        if &*func.name.name != som_lang::ENTRY_POINT || !top_level {
            return;
        }
        // A literal it ends in: text is a `string`, a number what it would be anyway.
        let ret = self.sigs[id].ret;
        self.text_as_string(ret);
        if self.u.var_kind(ret) == Some(VarKind::Float) {
            self.default_numbers(ret);
        }
        let ret = self.u.shallow(ret);
        // `fn main() -> !`: failing, it says why and exits with 1.
        if let Some(ok) = self.outcome_inner(ret)
            && *self.u.shallow_ty(ok) == Ty::Unit
        {
            return;
        }
        let fine = match self.u.var_kind(ret) {
            // An integer nothing has decided; or what isn't known at all, reported elsewhere.
            Some(VarKind::Int | VarKind::Integer | VarKind::Any) => true,
            // A collection, `[1, 2]`.
            Some(_) => false,
            None => matches!(self.u.get(ret), Ty::Int(_) | Ty::Unit | Ty::Error),
        };
        if fine {
            return;
        }
        let value = match &self.ast.exprs[body] {
            Expr::Block {
                value: Some(value), ..
            } => *value,
            _ => body,
        };
        let span = match func.returns {
            Some(ty) => self.ast.types.span(ty).clone(),
            None => self.span(value),
        };
        self.errors.push(TypeError::MainReturns {
            ty: self.describe(ret),
            span,
            written: func.returns.is_some(),
        });
    }

    /// `fn main(args: &[cstr])`: the program's entry takes nothing; its arguments are read
    /// with `args()`, from anywhere.
    fn check_main_params(&mut self, id: Id<Func>, func: &Func) {
        let def = self.names.func(id);
        let top_level = self.ast.modules[self.names.def(def).module].name.is_empty()
            && self.names.impl_of(id).is_none();
        let (Some(first), Some(last)) = (func.params.first(), func.params.last()) else {
            return;
        };
        if &*func.name.name != som_lang::ENTRY_POINT || !top_level {
            return;
        }
        let end = match last.ty {
            Some(ty) => self.ast.types.span(ty).clone(),
            None => last.name.span.clone(),
        };
        self.errors.push(TypeError::MainParams {
            span: first.name.span.merge(&end),
        });
    }

    /// That `body`, of a function `-> @impossible`, doesn't return: neither by `return` nor at
    /// its end.
    fn check_never_returns(&mut self, id: Id<Func>, func: &Func, body: Id<Expr>) {
        let name = func.name.name.to_string();
        if let Some(stmt) = returned_from(self.ast, Child::Expr(body)) {
            let span = self.ast.stmts.span(stmt).clone();
            self.errors.push(TypeError::ReturnsImpossible { name, at_end: false, span });
            return;
        }
        // Whether each instance does is said checking it, where its `@if`s are worked out.
        let instance = (self.names.type_params(id).iter()).any(|p| self.bound.contains_key(p));
        if self.records.per_instance.contains(&id) && !instance {
            return;
        }
        if !self.expr_leaves(body) {
            let span = match self.ast.exprs[body] {
                Expr::Block { .. } => self.ast.exprs.span(body).last_char(),
                _ => self.ast.exprs.span(body).clone(),
            };
            self.errors.push(TypeError::ReturnsImpossible { name, at_end: true, span });
        }
    }

    fn check_body(&mut self, id: Id<Func>, func: &Func, body: Id<Expr>) {
        let ret = self.sigs[id].ret;
        let from = func.returns.map(|t| self.ast.types.span(t).clone());
        self.returns = Some((ret, from.clone()));
        if func.never_returns {
            self.infer(body);
            self.check_never_returns(id, func, body);
            return;
        }
        // Giving nothing, what the block ends with is dropped, as a statement of its own.
        if let Expr::Block { value: Some(value), .. } = self.ast.exprs[body]
            && matches!(self.u.shallow_ty(ret), Ty::Unit)
        {
            self.hints.expected = Some(ret);
            // A `match` or `if` whose type nothing else decides gives nothing too.
            let ty = self.infer(body);
            if self.u.unify(ty, ret).is_err() {
                self.check_unused(value);
            }
            return;
        }
        // What it returns is what its value is expected to be: it can choose an overload.
        self.hints.expected = Some(ret);
        let decided = !matches!(self.u.shallow_ty(ret), Ty::Var(_) | Ty::Error);
        let body_ty = self.infer(body);
        // A body without a final value is fine if no path gets to its end: every one returns.
        if let Expr::Block { stmts, value: None } = &self.ast.exprs[body] {
            if self.leaves(stmts) {
                return;
            }
            // `@if N >= 3 { return a; } else @if N < 3 { return b; }`: whether each instance
            // returns is said checking it, where they're worked out.
            let instance = (self.names.type_params(id).iter()).any(|p| self.bound.contains_key(p));
            if self.records.per_instance.contains(&id) && !instance {
                return;
            }
            // Some path gets to the end with nothing to return: fine for `()`, and `!`.
            let unit = self.u.table.unit;
            let fails_or_unit = self
                .outcome_inner(ret)
                .is_some_and(|ok| self.u.unify(ok, unit).is_ok());
            if !fails_or_unit && self.u.unify(ret, unit).is_err() {
                self.errors.push(TypeError::MissingReturn {
                    ty: self.describe(ret),
                    span: self.ast.exprs.span(body).last_char(),
                    returns: from,
                });
                return;
            }
        }
        if !self.coerce_declared(body, ret, body_ty) {
            // Point at the value the body produces, not the whole block.
            let at = match &self.ast.exprs[body] {
                Expr::Block {
                    value: Some(value), ..
                } => *value,
                _ => body,
            };
            let from = func.returns.map(|t| self.ast.types.span(t).clone());
            self.mismatch_at(at, ret, body_ty, from);
        } else if decided {
            let value = match &self.ast.exprs[body] {
                Expr::Block {
                    value: Some(value), ..
                } => *value,
                _ => body,
            };
            self.note_needless_from(value, ret);
        }
    }

    /// A property is read like a field, so it has to give a value.
    fn check_prop(&mut self, id: Id<Func>, func: &Func) {
        if func.writable && self.prop_path(id).is_none() {
            let span = match func.body {
                Some(body) => self.span(body),
                None => func.name.span.clone(),
            };
            self.errors.push(TypeError::PropMutNotPlace {
                name: func.name.name.to_string(),
                span,
            });
        }
        let ret = self.sigs[id].ret;
        if matches!(self.u.shallow_ty(ret), Ty::Unit) {
            let span = match func.returns {
                Some(ty) => self.ast.types.span(ty).clone(),
                None => func.name.span.clone(),
            };
            self.errors.push(TypeError::PropReturnsNothing {
                name: func.name.name.to_string(),
                span,
            });
        }
    }

    /// What kind of number `expr` is, if it's one written out: a whole number, `640`, or a
    /// float, `0.5`; or the other constants like it, and arithmetic of them. `None` for
    /// anything else, a call or a typed constant, which has its type.
    fn untyped_number(&mut self, expr: Id<Expr>) -> Option<VarKind> {
        match &self.ast.exprs[expr] {
            Expr::Int(_) => Some(VarKind::Int),
            Expr::Float(_) => Some(VarKind::Float),
            Expr::Neg(inner) => self.untyped_number(*inner),
            Expr::Binary { op, lhs, rhs }
                if matches!(
                    op,
                    BinOp::Add | BinOp::Subtract | BinOp::Multiply | BinOp::Divide | BinOp::Modulo
                ) =>
            {
                match (self.untyped_number(*lhs)?, self.untyped_number(*rhs)?) {
                    (VarKind::Int, VarKind::Int) => Some(VarKind::Int),
                    _ => Some(VarKind::Float),
                }
            }
            Expr::Var(_) => match self.names.def(self.names.expr(expr)?).kind {
                DefKind::Const(c) => self.untyped.get(&c).copied(),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether `expr` names an untyped constant that's a whole number.
    fn is_untyped_whole(&self, expr: Id<Expr>) -> bool {
        let Some(def) = self.names.expr(expr) else {
            return false;
        };
        matches!(self.names.def(def).kind, DefKind::Const(c) if self.untyped.get(&c) == Some(&VarKind::Int))
    }

    /// Reports integer literals too big for the type they ended up with: `let x: u8 = 300;`.
    /// Wrapping one silently is almost always a mistake; `as` asks for it.
    /// Whether each whole number written out fits the integer or float type it was given: of the
    /// expressions `only`, if it says, the ones it was checked for, in their order.
    fn check_literals_fit(&mut self, types: &PerId<Expr, TypeId>, only: Option<&[Id<Expr>]>) {
        let ast = self.ast;
        let literals: Box<dyn Iterator<Item = (Id<Expr>, &Expr)>> = match only {
            Some(ids) => Box::new(ids.iter().map(|&id| (id, &ast.exprs[id]))),
            None => Box::new(ast.exprs.iter()),
        };
        for (id, expr) in literals {
            // A whole number written out, or a use of an untyped constant that is one.
            let n = match expr {
                Expr::Int(n) => *n,
                Expr::Var(_) if self.is_untyped_whole(id) => match self.const_number(id) {
                    Some(n) => n,
                    None => continue,
                },
                _ => continue,
            };
            let n = &n;
            let int = match *self.u.table.get(types[id]) {
                Ty::Int(int) => int,
                // As a float: only one it's exactly.
                Ty::Float(float) => {
                    let (exact, nearest) = match float {
                        som_lang::FloatTy::F32 => {
                            ((*n as f32) as i128 == *n, format!("{}", *n as f32))
                        }
                        som_lang::FloatTy::F64 => {
                            ((*n as f64) as i128 == *n, format!("{}", *n as f64))
                        }
                    };
                    if !exact {
                        self.errors.push(TypeError::LiteralNotExact {
                            value: *n,
                            ty: float.name().to_string(),
                            nearest,
                            span: self.span(id),
                        });
                    }
                    continue;
                }
                _ => continue,
            };
            let (min, max) = (int.min(), int.max());
            let fits = match *n < 0 {
                true => *n >= min,
                false => *n as u128 <= max,
            };
            if !fits {
                self.errors.push(TypeError::LiteralOutOfRange {
                    value: *n,
                    ty: int.name().to_string(),
                    max,
                    min,
                    span: self.span(id),
                    type_arg: false,
                });
            }
        }
    }

    /// Replaces all inference variables, producing the final tables.
    pub(super) fn finish(self) -> (Typed, Vec<TypeError>) {
        let (typed, errors, _) = self.finish_keeping(false);
        (typed, errors)
    }

    /// With `keep`, also what's been checked, for a later unit to go on from.
    pub(super) fn finish_keeping(
        mut self,
        keep: bool,
    ) -> (Typed, Vec<TypeError>, Option<super::Base>) {
        let mut reported = HashSet::new();
        let error = self.u.table.error;
        // `(640, 480)` used as nothing with names: its values have none.
        for ty in std::mem::take(&mut self.deferred.tuple_names) {
            if self.u.var_kind(ty).is_some() {
                let unit = self.u.table.unit;
                let _ = self.u.unify(ty, unit);
            }
        }
        // `@impossible` where nothing decided a type: as a statement, it's `()`.
        for ty in std::mem::take(&mut self.deferred.impossibles) {
            if self.u.var_kind(ty) == Some(VarKind::Any) {
                let unit = self.u.table.unit;
                let _ = self.u.unify(ty, unit);
            }
        }
        let base = keep.then(|| {
            self.u.settle_defaults();
            self.to_base().finished()
        });

        let checked = std::mem::take(&mut self.exprs);
        let mut typed_ids = Vec::new();
        let exprs = checked.map_with_ids(|id, ty| {
            if ty.is_some() {
                typed_ids.push(id);
            }
            let mut unresolved = None;
            let ty = match ty {
                Some(ty) => self.u.finish(ty, &mut unresolved),
                None => error,
            };
            if let Some(var) = unresolved
                && reported.insert(var)
            {
                let span = self.ast.exprs.span(id).clone();
                self.errors.push(TypeError::CannotInfer { span });
            }
            ty
        });

        // Parameters that nothing constrains, like an unannotated, unused `x` in `fn f(x) {}`.
        // For an instance, only its own function's: what's said of the rest is said of the
        // program, and not asked for here.
        let own = self.instance;
        let funcs = (self.ast.funcs.iter()).filter(|(id, _)| own.is_none_or(|own| own == *id));
        for (id, func) in funcs {
            let params = self.sigs.get(id).map(|sig| sig.params.clone()).unwrap_or_default();
            for (param, &ty) in func.params.iter().zip(&params) {
                let mut unresolved = None;
                self.u.finish(ty, &mut unresolved);
                if let Some(var) = unresolved
                    && reported.insert(var)
                {
                    self.errors.push(TypeError::CannotInfer {
                        span: param.name.span.clone(),
                    });
                }
            }
        }

        // Anything else left unresolved was reported above.
        let mut ignore = None;
        // In place: a program has tens of thousands of these, and an instance changes few.
        let mut locals = std::mem::take(&mut self.locals);
        for ty in locals.values_mut() {
            *ty = self.u.finish(*ty, &mut ignore);
        }
        let mut finish_signature = |sig: Signature| Signature {
                params: sig
                    .params
                    .into_iter()
                    .map(|p| self.u.finish(p, &mut ignore))
                    .collect(),
                ret: self.u.finish(sig.ret, &mut ignore),
        };
        let mut sigs = std::mem::take(&mut self.sigs);
        let funcs = match (self.instance, self.outer_sigs.take()) {
            // The rest are as the program's check has them.
            (Some(own), Some(mut all)) => {
                *all.get_mut(own) = finish_signature(std::mem::take(sigs.get_mut(own)));
                all
            }
            _ => sigs.map(finish_signature),
        };
        let conversions = std::mem::take(&mut self.conversions)
            .into_iter()
            .map(|(expr, (def, args))| {
                let args = (args.into_iter())
                    .map(|a| self.u.finish(a, &mut ignore))
                    .collect();
                (expr, (def, args))
            })
            .collect();
        let type_args = std::mem::take(&mut self.type_args)
            .into_iter()
            .map(|(expr, args)| {
                (
                    expr,
                    args.into_iter()
                        .map(|a| self.u.finish(a, &mut ignore))
                        .collect(),
                )
            })
            .collect();

        let sliced = std::mem::take(&mut self.sliced)
            .into_iter()
            .map(|(expr, ty)| (expr, self.u.finish(ty, &mut ignore)))
            .collect();
        let made_any = std::mem::take(&mut self.made_any)
            .into_iter()
            .map(|(expr, ty)| (expr, self.u.finish(ty, &mut ignore)))
            .collect();
        let closures = std::mem::take(&mut self.records.closures);
        self.records.closures = (closures.into_iter())
            .map(|(expr, mut sig)| {
                for ty in sig.params.iter_mut().chain([&mut sig.ret]) {
                    *ty = self.u.finish(*ty, &mut ignore);
                }
                for capture in &mut sig.captures {
                    capture.ty = self.u.finish(capture.ty, &mut ignore);
                }
                (expr, sig)
            })
            .collect();
        self.check_contents(&exprs);
        // For an instance, only the expressions it checked have types to check.
        let only = self.instance.map(|_| typed_ids.as_slice());
        self.check_literals_fit(&exprs, only);
        let typed = Typed {
            table: std::sync::Arc::new(self.u.table),
            exprs,
            locals,
            funcs,
            conversions,
            type_args,
            sliced,
            made_any,
            impls: self.impls,
            const_values: self.known,
            untyped: self.untyped.keys().copied().collect(),
            distinct: self.distinct.clone(),
            distinct_params: (self.distinct_params.iter())
                .map(|(&d, (p, _))| (d, p.clone()))
                .collect(),
            records: self.records,
            failures: Default::default(),
        };
        (typed, self.errors, base)
    }
}

/// A `return` in `child`, but not one of a closure's own.
fn returned_from(ast: &Ast, child: Child) -> Option<Id<Stmt>> {
    let mut found = None;
    let mut look = |c| found = found.or_else(|| returned_from(ast, c));
    match child {
        Child::Expr(e) if matches!(ast.exprs[e], Expr::Closure { .. }) => {}
        Child::Expr(e) => ast.exprs[e].for_each_child(&mut look),
        Child::Stmt(s) if matches!(ast.stmts[s], Stmt::Return(_)) => return Some(s),
        Child::Stmt(s) => ast.stmts[s].for_each_child(&mut look),
    }
    found
}
