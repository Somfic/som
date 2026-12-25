//! What may change a place, so what's known about it is forgotten.

use som_ast::{BinOp, Child, Expr, Flow, Id, Stmt};
use som_resolve::DefId;
use som_typeck::{Ty, Typed};

use crate::facts::{Compare, Cond, Term, Value};
use crate::{Place, Prover};

impl Prover<'_> {
    /// `place` may have changed: what's known about it, and inside it, is forgotten. An
    /// element, `xs[i]`, changes on its own: `at_mut` lends it without changing `xs`.
    pub(crate) fn changed(&mut self, place: Id<Expr>) {
        if let Some(changed) = self.changed_place(place) {
            self.facts
                .forget(|p| p.within(&changed) || changed.within(p));
        }
    }

    /// What changing place `expr` may change: its own place, or for a `prop mut`, `v.x`, all
    /// of `v`, as what's known of `v`'s properties is in terms of `v`.
    pub(crate) fn changed_place(&self, expr: Id<Expr>) -> Option<Place> {
        match &self.ast.exprs[expr] {
            Expr::Field { object, .. } if self.typed.alias(expr).is_some() => {
                self.changed_place(*object)
            }
            Expr::Field { object, .. } | Expr::Deref(object)
                if self.place_of(expr).is_none() =>
            {
                self.changed_place(*object)
            }
            _ => self.place_of(expr),
        }
    }

    /// The variable, or field of one, expression `expr` is a place in: `xs` for `xs[i]`.
    pub(crate) fn place_of(&self, expr: Id<Expr>) -> Option<Place> {
        if let Some((tuple, name)) = self.tuple_part(expr) {
            return match self.place_of(tuple)? {
                Place::Path { root, mut path } => {
                    path.push(name);
                    Some(Place::Path { root, path })
                }
                _ => None,
            };
        }
        match &self.ast.exprs[expr] {
            Expr::Var(_) => Some(Place::var(self.names.expr(expr)?)),
            // A `prop mut`'s, `v.x`: nothing's learned of it; see `changed_place`.
            Expr::Field { .. } if self.typed.alias(expr).is_some() => None,
            Expr::Field { object, field } => match self.place_of(*object)? {
                Place::Path { root, mut path } => {
                    path.push(field.name.clone());
                    Some(Place::Path { root, path })
                }
                len => Some(len),
            },
            Expr::Deref(inner) => self.place_of(*inner),
            _ => None,
        }
    }

    /// After `receiver.method(…)` taking `&mut self`: what's known of `receiver` is forgotten,
    /// but the properties its `@effect`s and `@unchanged`s say: `@effect .len += 1` keeps
    /// what was known of `list.len`, one more.
    pub(crate) fn call_changes(
        &mut self,
        call: Id<Expr>,
        func: Id<som_ast::Func>,
        receiver: Id<Expr>,
        args: &[Id<Expr>],
    ) {
        let args = &self.with_defaults(func, 1, args)[..];
        let (owner, effects) = self.effects_of(func);
        let base = self.value_of(receiver, &crate::as_is).map(|(base, _)| base);
        let mut given = vec![base.clone()];
        given.extend(
            args.iter()
                .map(|&a| self.value_of(a, &crate::as_is).map(|(v, _)| v)),
        );
        let binds = self.effect_binds(owner, given, call);
        let ty = self.typed.expr(receiver);
        let kept: Vec<(Place, Change)> = match &base {
            Some(base) => (effects.iter())
                .filter_map(|effect| {
                    let place = self.property_place(base.clone(), ty, &effect.prop.name)?;
                    Some((place, self.change(effect.change, &binds)?))
                })
                .collect(),
            None => Vec::new(),
        };
        // `- 1` of what isn't known to be at least 1, `pop` of what may be empty: unknown.
        let kept: Vec<_> = (kept.into_iter())
            .filter(|(place, change)| match change {
                Change::Shift(n) if *n < 0 => {
                    let value = Value::place(place.clone());
                    self.facts.holds(&Cond::compare(
                        &value,
                        Compare::GreaterOrEqual,
                        &Value::number(-n),
                    ))
                }
                _ => true,
            })
            .collect();
        // A method marked `@unchanged each` keeps what's known of every element.
        let kept_elements = self.kept_elements(func, receiver);
        for changed in self.changed_by_call(func, receiver) {
            self.facts.forget(|p| {
                (p.within(&changed) || changed.within(p))
                    && !kept.iter().any(|(k, _)| k == p)
                    && !kept_elements.as_ref().is_some_and(|e| p.within(e))
            });
        }
        self.call_changes_elements(func, receiver, args);
        for (place, change) in kept {
            self.apply(place, change);
        }
        // What's always so of it holds again, after what it says changed: the method
        // changing it ends with it so, and nothing outside its own can change what it's about.
        if let Some(base) = base {
            self.reassume_invariants(self.typed.expr(receiver), base);
        }
    }

    /// `func`'s `@effect`s and `@unchanged`s, with the function whose parameters they name:
    /// its own, or for an implementation of a trait's method, the trait's.
    pub(crate) fn effects_of(
        &self,
        func: Id<som_ast::Func>,
    ) -> (Id<som_ast::Func>, Vec<som_ast::Effect>) {
        let own = &self.ast.funcs[func].effects;
        if !own.is_empty() {
            return (func, own.clone());
        }
        match self.trait_declaration(func) {
            Some(declared) => (declared, self.ast.funcs[declared].effects.clone()),
            None => (func, Vec::new()),
        }
    }

    /// What `owner`'s parameters are at a call, given in order, and its generic values, from
    /// `call`'s type arguments: what its `@effect .len = N` is in.
    pub(crate) fn effect_binds(
        &mut self,
        owner: Id<som_ast::Func>,
        given: Vec<Option<Value<Place>>>,
        call: Id<Expr>,
    ) -> Vec<(DefId, Value<Place>)> {
        let type_args = self.typed.type_args(call).to_vec();
        self.binds_with(owner, given, &type_args)
    }

    pub(crate) fn binds_with(
        &mut self,
        owner: Id<som_ast::Func>,
        given: Vec<Option<Value<Place>>>,
        type_args: &[som_typeck::TypeId],
    ) -> Vec<(DefId, Value<Place>)> {
        let mut binds: Vec<(DefId, Value<Place>)> = (self.names.params(owner).iter().copied())
            .zip(given)
            .filter_map(|(def, value)| Some((def, value?)))
            .collect();
        let params = self.names.type_params(owner).to_vec();
        for (param, &arg) in params.iter().zip(type_args) {
            if let Some(value) = self.generic_value(arg) {
                binds.push((*param, value));
            }
        }
        binds
    }

    /// What `change` does, with its expressions worked out from `binds`; `None` if one can't
    /// be, so the property is forgotten.
    pub(crate) fn change(
        &mut self,
        change: som_ast::EffectChange,
        binds: &[(DefId, Value<Place>)],
    ) -> Option<Change> {
        let binds = binds.to_vec();
        let subst = move |def: DefId| {
            binds
                .iter()
                .find(|(d, _)| *d == def)
                .map(|(_, v)| v.clone())
        };
        Some(match change {
            // Of its elements, not a property: see `call_changes`.
            som_ast::EffectChange::Elements => return None,
            som_ast::EffectChange::Add(n) => Change::Shift(n),
            som_ast::EffectChange::Set(n) => Change::Set(Value::number(n)),
            som_ast::EffectChange::Is(truth) => Change::Is(truth),
            som_ast::EffectChange::AtLeast(n) => Change::Raise(n),
            som_ast::EffectChange::SetTo(value) => Change::Set(self.value_of(value, &subst)?.0),
            som_ast::EffectChange::AddBy(value) => {
                let value = self.value_of(value, &subst)?.0;
                match value.is_number() {
                    true => Change::Shift(value.offset),
                    false => return None,
                }
            }
        })
    }

    /// Forgets what's known of what's worked out of `place`, as it changes: it divided by a
    /// number, it added to another.
    pub(crate) fn forget_worked_out_of(&mut self, place: &Place) {
        self.facts.forget(|p| matches!(p, Place::Quotient(..) | Place::Product(..) | Place::Sum(..)) && p.within(place));
    }

    /// Makes what's known of `place` what `change` says.
    pub(crate) fn apply(&mut self, place: Place, change: Change) {
        self.forget_worked_out_of(&place);
        match change {
            Change::Shift(n) => self.facts.shift(&place, n),
            Change::Set(value) => {
                self.facts.forget(|p| *p == place);
                self.facts
                    .assume(&Cond::compare(&Value::place(place), Compare::Equal, &value));
            }
            Change::Is(truth) => {
                self.facts.forget(|p| *p == place);
                self.facts.assume(&Cond::Is(place, truth));
            }
            Change::Raise(n) => self.facts.raise(&place, n),
        }
    }

    /// Before a loop: what holds each time round it. What its body may change is forgotten,
    /// but what's known of it that the body keeps: tried by going through the body once with
    /// all of it assumed, keeping what still holds where a time round ends, at its end and at
    /// each `continue`, until what's kept all holds. `enter` assumes what's known at the start
    /// of each time round, a `while`'s condition. `slot < cap` before a loop doing
    /// `slot = (slot + 1) % cap` holds in it.
    pub(crate) fn loop_invariants(
        &mut self,
        body: &[Id<Stmt>],
        enter: &dyn Fn(&mut Self),
    ) -> Vec<Cond<Place>> {
        let before = self.facts.clone();
        self.forget_changed_in(body);
        let base = self.facts.clone();
        let mut kept = before.missing_from(&base);
        while !kept.is_empty() {
            let errors = self.out.errors.len();
            for cond in &kept {
                self.facts.assume(cond);
            }
            enter(self);
            self.loops.push(crate::LoopExits::default());
            self.trying += 1;
            self.stmts(body, false);
            self.trying -= 1;
            let mut ends = self.loops.pop().unwrap_or_default().continues;
            if !self.flow().leaves(body) {
                ends.push(self.facts.clone());
            }
            // Only trying: what's wrong is found when it's gone through for real.
            self.out.errors.truncate(errors);
            self.facts = base.clone();
            let holding: Vec<_> = (kept.iter())
                .filter(|cond| ends.iter().all(|end| end.holds(cond)))
                .cloned()
                .collect();
            if holding.len() == kept.len() {
                break;
            }
            kept = holding;
        }
        kept
    }

    /// Before a loop: forgets what its body may change, since a later time round sees it.
    pub(crate) fn forget_changed_in(&mut self, body: &[Id<Stmt>]) {
        if self.facts.is_empty() {
            return;
        }
        let mut changed = Vec::new();
        for &stmt in body {
            self.stmt_exprs(stmt, &mut |e| self.changes_in(e, &mut changed));
        }
        // A counter only ever counted up, `i = i + 1`, is still at least what it was.
        let rising: Vec<Place> = (changed.iter())
            .filter(|place| matches!(place, Place::Path { path, .. } if path.is_empty()))
            .filter(|&place| self.only_rises(body, place))
            .cloned()
            .collect();
        let touches = |place: &Place, p: &Place| p.within(place) || place.within(p);
        for place in &changed {
            if rising.contains(place) {
                let others: Vec<&Place> = changed.iter().filter(|c| *c != place).collect();
                self.facts.forget_rising(place, |p| {
                    touches(place, p) || others.iter().any(|o| touches(o, p))
                });
            } else {
                self.facts.forget(|p| touches(place, p));
            }
        }
    }

    /// Whether every change to variable `place` in `body` adds a number not below 0 to it:
    /// `i = i + 1`, `i += 2`.
    fn only_rises(&self, body: &[Id<Stmt>], place: &Place) -> bool {
        let mut rises = true;
        for &stmt in body {
            self.stmt_exprs_deep(stmt, &mut |expr| match self.ast.exprs[expr] {
                Expr::Assign { target, value } if self.place_of(target).as_ref() == Some(place) => {
                    rises &= self.adds_to(value, place);
                }
                Expr::Assign { .. } => {}
                // Lent as `&mut`, or to a method that may change it: anything could happen.
                _ => {
                    let mut changed = Vec::new();
                    self.changes_here(expr, &mut changed);
                    rises &= !changed.iter().any(|c| c.within(place) || place.within(c));
                }
            });
        }
        rises
    }

    /// The most variable `place` can go up by in one run of `body`, if every change to it
    /// adds a number not below 0, and none is in a loop or closure inside it, which could run
    /// it any number of times: `count = count + 1` in one branch of an `if` is 1.
    pub(crate) fn most_added(&self, body: &[Id<Stmt>], place: &Place) -> Option<i128> {
        let mut total: i128 = 0;
        for &stmt in body {
            total = total.checked_add(self.most_added_stmt(stmt, place)?)?;
        }
        Some(total)
    }

    fn most_added_stmt(&self, stmt: Id<Stmt>, place: &Place) -> Option<i128> {
        match &self.ast.stmts[stmt] {
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let otherwise = match otherwise {
                    Some(otherwise) => self.most_added(otherwise, place)?,
                    None => 0,
                };
                let condition = self.most_added_expr(*condition, place)?;
                Some(condition + self.most_added(then, place)?.max(otherwise))
            }
            Stmt::Loop { .. } | Stmt::While { .. } | Stmt::For { .. } => {
                (!self.changes_any(stmt, place)).then_some(0)
            }
            _ => {
                let mut total: Option<i128> = Some(0);
                self.ast.stmts[stmt].for_each_child(|child| {
                    let added = match child {
                        Child::Expr(e) => self.most_added_expr(e, place),
                        Child::Stmt(s) => self.most_added_stmt(s, place),
                    };
                    total = total.zip(added).and_then(|(t, a)| t.checked_add(a));
                });
                total
            }
        }
    }

    /// What every change to `place` inside `expr` adds, as if each ran: at least what can.
    fn most_added_expr(&self, expr: Id<Expr>, place: &Place) -> Option<i128> {
        let touches = |c: &Place| c.within(place) || place.within(c);
        match &self.ast.exprs[expr] {
            Expr::Assign { target, value } if self.place_of(*target).as_ref() == Some(place) => {
                Some(self.added(*value, place)? + self.most_added_expr(*value, place)?)
            }
            Expr::Block { stmts, value } => {
                let value = match value {
                    Some(value) => self.most_added_expr(*value, place)?,
                    None => 0,
                };
                Some(self.most_added(stmts, place)? + value)
            }
            // Called any number of times.
            Expr::Closure { .. } => {
                let mut changed = Vec::new();
                self.changes_in(expr, &mut changed);
                (!changed.iter().any(touches)).then_some(0)
            }
            _ => {
                let mut changed = Vec::new();
                self.changes_here(expr, &mut changed);
                if changed.iter().any(touches) {
                    return None;
                }
                let mut total: Option<i128> = Some(0);
                self.each_child(expr, &mut |child| {
                    let added = self.most_added_expr(child, place);
                    total = total.zip(added).and_then(|(t, a)| t.checked_add(a));
                });
                total
            }
        }
    }

    /// The places `stmt`, or anything in it, may change, added to `changed`.
    pub(crate) fn stmt_exprs_of(&self, stmt: Id<Stmt>, changed: &mut Vec<Place>) {
        self.stmt_exprs(stmt, &mut |e| self.changes_in(e, changed));
    }

    /// Whether `stmt`, or anything in it, may change `place`.
    fn changes_any(&self, stmt: Id<Stmt>, place: &Place) -> bool {
        let mut changed = Vec::new();
        self.stmt_exprs(stmt, &mut |e| self.changes_in(e, &mut changed));
        changed.iter().any(|c| c.within(place) || place.within(c))
    }

    /// The number `value` adds to `place`, if it's `place` plus a number not below 0.
    /// `x - n` of place `x`, `n` a number above 0: `n`.
    pub(crate) fn taken(&self, value: Id<Expr>, place: &Place) -> Option<i128> {
        let Expr::Binary {
            op: BinOp::Subtract,
            lhs,
            rhs,
        } = self.ast.exprs[value]
        else {
            return None;
        };
        let &Expr::Int(n) = &self.ast.exprs[rhs] else {
            return None;
        };
        (self.place_of(lhs).as_ref() == Some(place))
            .then_some(n)
            .filter(|&n| n > 0)
    }

    /// Whether `value` reads `place`, or what it's in or holds.
    pub(crate) fn reads_place(&self, value: Id<Expr>, place: &Place) -> bool {
        if let Some(p) = self.place_of(value)
            && (p.within(place) || place.within(&p))
        {
            return true;
        }
        let mut reads = false;
        self.each_child(value, &mut |child| reads |= self.reads_place(child, place));
        reads
    }

    pub(crate) fn added(&self, value: Id<Expr>, place: &Place) -> Option<i128> {
        let Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } = self.ast.exprs[value]
        else {
            return None;
        };
        let n = match (&self.ast.exprs[lhs], &self.ast.exprs[rhs]) {
            (_, &Expr::Int(n)) if self.place_of(lhs).as_ref() == Some(place) => n,
            (&Expr::Int(n), _) if self.place_of(rhs).as_ref() == Some(place) => n,
            _ => return None,
        };
        i128::try_from(n).ok().filter(|&n| n >= 0)
    }

    /// The variables `body` changes that go up by at most 1 each time round it, each with
    /// the most it's known to be before it: a counter, `count = count + 1` where something's
    /// found.
    pub(crate) fn counters(&self, body: &[Id<Stmt>]) -> Vec<(Place, i128)> {
        let mut changed = Vec::new();
        for &stmt in body {
            self.stmt_exprs(stmt, &mut |e| self.changes_in(e, &mut changed));
        }
        changed.dedup();
        (changed.into_iter())
            .filter(|place| matches!(place, Place::Path { path, .. } if path.is_empty()))
            .filter(|place| self.most_added(body, place).is_some_and(|n| n <= 1))
            .filter_map(|place| {
                let most = self.facts.bound(&Term::Place(place.clone()), &Term::Zero)?;
                Some((place, most))
            })
            .collect()
    }

    /// Whether `value` is `place` plus a number not below 0.
    fn adds_to(&self, value: Id<Expr>, place: &Place) -> bool {
        let Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } = self.ast.exprs[value]
        else {
            return false;
        };
        match (&self.ast.exprs[lhs], &self.ast.exprs[rhs]) {
            (_, &Expr::Int(n)) => n >= 0 && self.place_of(lhs).as_ref() == Some(place),
            (&Expr::Int(n), _) => n >= 0 && self.place_of(rhs).as_ref() == Some(place),
            _ => false,
        }
    }

    /// The `&mut`s a call `expr` is given as they are, `made(w)` where `w` is a `&mut Writer`: it may
    /// change what they refer to, as with `&mut x`. Not those it takes as a `&`.
    pub(crate) fn lent_on(&self, expr: Id<Expr>) -> Vec<Id<Expr>> {
        let (Expr::Call { args, .. } | Expr::CallValue { args, .. } | Expr::MethodCall { args, .. }) =
            &self.ast.exprs[expr]
        else {
            return Vec::new();
        };
        (args.iter().copied())
            .filter(|&arg| {
                matches!(
                    self.ast.exprs[arg],
                    Expr::Var(_) | Expr::Field { .. } | Expr::Index { .. } | Expr::Deref(_)
                ) && matches!(self.typed.ty(self.typed.expr(arg)), Ty::Ref { mutable: true, .. })
                    && !self.typed.is_downgraded(arg)
            })
            .collect()
    }

    /// The places `expr` itself may change, not counting what's inside it: assigned, lent as
    /// `&mut`, or given to `&mut self`.
    fn changes_here(&self, expr: Id<Expr>, changed: &mut Vec<Place>) {
        let target = match &self.ast.exprs[expr] {
            Expr::Assign { target, .. } => Some(*target),
            Expr::Borrow {
                mutable: true,
                expr,
            } => Some(*expr),
            Expr::MethodCall { receiver, .. } => {
                if let Some(f) = self.method(expr).filter(|&f| self.takes_mut_self(f)) {
                    changed.extend(self.changed_by_call(f, *receiver));
                }
                None
            }
            _ => None,
        };
        let lent = self.lent_on(expr);
        changed.extend((target.into_iter().chain(lent)).filter_map(|t| self.changed_place(t)));
    }

    /// The places `expr`, or anything inside it, may change.
    pub(crate) fn changes_of(&self, expr: Id<Expr>) -> Vec<Place> {
        let mut changed = Vec::new();
        self.changes_in(expr, &mut changed);
        changed
    }

    /// The places `expr`, or anything inside it, may change.
    fn changes_in(&self, expr: Id<Expr>, changed: &mut Vec<Place>) {
        self.changes_here(expr, changed);
        self.elements_changed(expr, changed);
        self.each_child(expr, &mut |child| self.changes_in(child, changed));
    }

    /// Calls `f` with every expression in `stmt`, however deep.
    fn stmt_exprs_deep(&self, stmt: Id<Stmt>, f: &mut dyn FnMut(Id<Expr>)) {
        fn walk(p: &Prover, expr: Id<Expr>, f: &mut dyn FnMut(Id<Expr>)) {
            f(expr);
            p.each_child(expr, &mut |child| walk(p, child, f));
        }
        self.stmt_exprs(stmt, &mut |e| walk(self, e, f));
    }

    /// Calls `f` with each expression directly inside `expr`, and each statement's.
    pub(crate) fn each_child(&self, expr: Id<Expr>, f: &mut dyn FnMut(Id<Expr>)) {
        if let Some(copy) = self.typed.chosen_match(expr) {
            return f(copy);
        }
        self.ast.exprs[expr].for_each_child(|child| match child {
            Child::Expr(e) => f(e),
            Child::Stmt(s) => self.stmt_exprs(s, f),
        });
    }

    fn stmt_exprs(&self, stmt: Id<Stmt>, f: &mut dyn FnMut(Id<Expr>)) {
        self.ast.stmts[stmt].for_each_child(|child| match child {
            Child::Expr(e) => f(e),
            Child::Stmt(s) => self.stmt_exprs(s, f),
        });
    }

    pub(crate) fn flow(&self) -> Flow<'_, Typed> {
        Flow {
            ast: self.ast,
            settled: self.typed,
        }
    }
}

/// What an `@effect` does to what's known of a property, its expressions worked out.
pub(crate) enum Change {
    Shift(i128),
    Set(Value<Place>),
    Is(bool),
    Raise(i128),
}
