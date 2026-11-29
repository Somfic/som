//! `@always .len <= .mem.capacity` above a struct: known of every one given, and checked
//! where one is made and at the end of each method that changes one.

use som_ast::{Expr, Func, Id};
use som_resolve::{DefId, DefKind};
use som_typeck::{Ty, TypeId};

use crate::facts::{Cond, Value};
use crate::{Place, ProveError, Prover};

impl Prover<'_> {
    /// The properties `@always` makes of the struct `ty` is, or refers to: `@always0`, … .
    fn invariants_of(&self, mut ty: TypeId) -> Vec<Id<Func>> {
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        loop {
            let name = format!("{}{}", som_lang::Builtin::Always.name(), found.len());
            let Some(&def) = self.names.props(owner, &name).first() else {
                return found;
            };
            let DefKind::Func(func) = self.names.def(def).kind else {
                return found;
            };
            found.push(func);
        }
    }

    /// What invariant `invariant` says of the one at `base`.
    fn invariant_at(&mut self, invariant: Id<Func>, base: Value<Place>) -> Option<Cond<Place>> {
        let body = self.ast.funcs[invariant].body?;
        let this = *self.names.params(invariant).first()?;
        let through = move |def: DefId| (def == this).then(|| base.clone());
        Some(self.cond(body, true, &through))
    }

    /// After a call that may have changed the `ty` at `base`: what's always so of it.
    pub(crate) fn reassume_invariants(&mut self, ty: TypeId, base: Value<Place>) {
        for invariant in self.invariants_of(ty) {
            if let Some(cond) = self.invariant_at(invariant, base.clone()) {
                self.facts.assume(&cond);
            }
        }
    }

    /// At the start of `func`: what's always so of each of its parameters.
    pub(crate) fn assume_invariants(&mut self, func: Id<Func>) {
        for &param in self.names.params(func) {
            let ty = self.typed.local(param);
            for invariant in self.invariants_of(ty) {
                if let Some(cond) = self.invariant_at(invariant, Value::place(Place::var(param))) {
                    self.facts.assume(&cond);
                }
            }
        }
    }

    /// Where `func`, a method changing its `self`, ends, at `span`: its `@always`s have to
    /// hold again.
    pub(crate) fn check_invariants_at_end(&mut self, func: Id<Func>, span: &som_base::Span) {
        if !self.takes_mut_self(func) {
            return;
        }
        let Some(&this) = self.names.params(func).first() else {
            return;
        };
        let ty = self.typed.local(this);
        for invariant in self.invariants_of(ty) {
            let Some(cond) = self.invariant_at(invariant, Value::place(Place::var(this))) else {
                continue;
            };
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.broken(invariant, span.clone(), never, false);
            }
        }
    }

    /// `List { mem, len: 0 }`: its `@always`s have to hold of what it's made with.
    pub(crate) fn check_invariants_made(&mut self, made: Id<Expr>, root: DefId) {
        let invariants = self.invariants_of(self.typed.expr(made));
        if invariants.is_empty() {
            return;
        }
        let mark = self.facts.mark();
        self.learn_made_fields(root, made);
        for invariant in invariants {
            let Some(cond) = self.invariant_at(invariant, Value::place(Place::var(root))) else {
                continue;
            };
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.broken(invariant, self.ast.exprs.span(made).clone(), never, true);
            }
        }
        self.facts.forget_since(mark);
    }

    fn broken(&mut self, invariant: Id<Func>, span: som_base::Span, never: bool, made: bool) {
        let Some(body) = self.ast.funcs[invariant].body else {
            return;
        };
        let declared = self.ast.exprs.span(body).clone();
        self.errors.push(ProveError::InvariantBroken {
            condition: declared.get_text().to_string(),
            never,
            made,
            span,
            declared,
        });
    }
}
