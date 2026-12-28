//! Going through a body in the order it runs, learning what holds as it goes.

use som_ast::{BinOp, Child, Expr, Func, Id, Stmt};
use som_base::{Fix, Message, Span};
use som_lang::LangTrait;
use som_resolve::DefId;
use som_typeck::{Loop, PointerMethod, Start, Ty};

use crate::facts::{Compare, Cond, Facts, Term, Value};
use crate::{Place, Prover, Within, as_is};

/// The ends of a `for`'s range where the loop begins, and what holds as they're worked out.
struct RangeEnds {
    start: Option<Value<Place>>,
    end: Option<Value<Place>>,
    inclusive: bool,
    needs: Vec<Cond<Place>>,
}

impl Prover<'_> {
    /// Statements, in the scope of whoever goes through them: what an early `return` in
    /// them teaches lasts as long as that scope.
    pub(crate) fn stmts(&mut self, stmts: &[Id<Stmt>], tail: bool) {
        for (i, &stmt) in stmts.iter().enumerate() {
            self.within.push(Within::Stmt {
                stmt,
                rest: stmts[i + 1..].to_vec(),
                tail,
            });
            self.stmt(stmt);
            self.within.pop();
            // `if i >= xs.len { return; }`: the rest only runs where it's false.
            if let Stmt::If {
                condition,
                then,
                otherwise,
            } = &self.ast.stmts[stmt]
            {
                let then_leaves = self.flow().leaves(then);
                let otherwise_leaves = otherwise.as_ref().is_some_and(|o| self.flow().leaves(o));
                if then_leaves != otherwise_leaves {
                    let cond = self.cond(*condition, otherwise_leaves, &as_is);
                    self.facts.assume(&cond);
                }
            }
        }
    }

    fn stmt(&mut self, id: Id<Stmt>) {
        match &self.ast.stmts[id] {
            // A constant's value isn't proven here, wherever it's written.
            Stmt::Use(_) | Stmt::Const(_) => {}
            // What's known where a time round ends early, for what holds each time round, and
            // where the loop's left, for after it. A labelled one may be any loop's around it.
            Stmt::Continue(label) => {
                let facts = self.facts.clone();
                let frames = match label {
                    None => self.loops.len().saturating_sub(1)..self.loops.len(),
                    Some(_) => 0..self.loops.len(),
                };
                self.loops[frames]
                    .iter_mut()
                    .for_each(|frame| frame.continues.push(facts.clone()));
            }
            Stmt::Break(label) => {
                let facts = self.facts.clone();
                let frames = match label {
                    None => self.loops.len().saturating_sub(1)..self.loops.len(),
                    Some(_) => 0..self.loops.len(),
                };
                self.loops[frames]
                    .iter_mut()
                    .for_each(|frame| frame.breaks.push(facts.clone()));
            }
            Stmt::Let { value, .. } => {
                self.expr(*value);
                if let Some(def) = self.names.local(id) {
                    self.learn_let(def, *value);
                    // `let c = make()`: what's always so of a `C` is so of `c`.
                    self.assume_invariants_of_local(def);
                }
            }
            // `@for f in T` over a generic type, proving one instance: its copy.
            Stmt::Expr(_) if let Some(arm) = self.typed.chosen_arm(id) => self.expr(arm),
            Stmt::Expr(expr) => self.expr(*expr),
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.expr(*value);
                }
                if let Some(func) = self.proving {
                    let span = self.ast.stmts.span(id).clone();
                    self.check_ensures(func, *value, &span);
                    self.check_invariants_at_end(func, &span);
                }
            }
            // An `@if` checked for each instance of its function: proven there, not here.
            Stmt::If { .. } if self.typed.is_region(id) => {}
            // `@if`: only the branch it picks is there, and nothing's checked of the condition
            // as the program runs.
            Stmt::If {
                then, otherwise, ..
            } if let Some(holds) = self.typed.settled_if(id) => {
                let branch = if holds {
                    Some(then)
                } else {
                    otherwise.as_ref()
                };
                if let Some(branch) = branch {
                    self.stmts(branch, false);
                }
            }
            // Each branch from what's known before it; after, what's known at the end of both,
            // or of the one that goes on if the other leaves.
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                // `if c @impossible;` says `c` never holds, which is its point.
                let stops = |s: &Id<Stmt>| {
                    matches!(&self.ast.stmts[*s], Stmt::Expr(e) if self.stops(*e))
                };
                let guard = matches!(&then[..], [only] if stops(only));
                self.judging += usize::from(guard);
                self.expr(*condition);
                self.judging -= usize::from(guard);
                let part = match otherwise {
                    None => crate::conditions::Part::If(id),
                    Some(_) => crate::conditions::Part::IfElse(id),
                };
                if !guard {
                    self.judge(*condition, part);
                }
                let before = self.facts.clone();
                let cond = self.cond(*condition, true, &as_is);
                self.facts.assume(&cond);
                self.stmts(then, false);
                let after_then = std::mem::replace(&mut self.facts, before);
                let cond = self.cond(*condition, false, &as_is);
                self.facts.assume(&cond);
                if let Some(otherwise) = otherwise {
                    self.stmts(otherwise, false);
                }
                let then_leaves = self.flow().leaves(then);
                let otherwise_leaves = otherwise.as_ref().is_some_and(|o| self.flow().leaves(o));
                match (then_leaves, otherwise_leaves) {
                    (false, true) => self.facts = after_then,
                    (false, false) => self.facts.join(&after_then),
                    _ => {}
                }
            }
            // What holds each time round holds in it; after it, only where it ends at the top of
            // a time round, without a `break` in the middle.
            Stmt::Loop { body } => {
                self.note_endless(id, None, body, true);
                let held = self.loop_invariants(body, &|_| {});
                let mark = self.facts.mark();
                held.iter().for_each(|cond| self.facts.assume(cond));
                let breaks = self.loop_body(body);
                self.facts.forget_since(mark);
                // Left only at a `break`: what holds at each.
                self.after_breaks(breaks, None);
            }
            Stmt::While { condition, body } => {
                let condition = *condition;
                // Known to go round at least once: after it, things are as the body leaves them.
                let entered = self.cond(condition, true, &as_is);
                let runs = self.facts.holds(&entered);
                self.note_endless(id, Some(condition), body, runs);
                let held = self.loop_invariants(body, &|p| {
                    let cond = p.cond(condition, true, &as_is);
                    p.facts.assume(&cond);
                });
                // What holds each time round holds where the condition is worked out too:
                // `while *slots.at(slot) != 0` with `slot < slots.capacity` kept by the body.
                held.iter().for_each(|cond| self.facts.assume(cond));
                self.expr(condition);
                self.judge(condition, crate::conditions::Part::While);
                // Going through the body changes what was known before it in place, `at >= 0`
                // made `at >= 1` by `at += 1`: so it is after going round at least once, but
                // one that may not go round at all is only what holds either way.
                let top = self.facts.clone();
                let mut breaks = Vec::new();
                self.branch(condition, true, |p| {
                    held.iter().for_each(|cond| p.facts.assume(cond));
                    breaks = p.loop_body(body);
                });
                if !runs {
                    self.facts.join(&top);
                }
                // `while i < n { … }` ends with `i >= n`, or where a `break` leaves it sooner.
                let cond = self.cond(condition, false, &as_is);
                let mut ended = self.facts.clone();
                ended.assume(&cond);
                held.iter().for_each(|cond| ended.assume(cond));
                self.after_breaks(breaks, Some(ended));
            }
            Stmt::For { iterable, body, .. } => {
                let iterable = *iterable;
                // Worked out once, before the body changes anything.
                self.expr(iterable);
                self.note_empty_range(id, iterable);
                let runs = self.goes_round(iterable);
                let ends = self.range_ends(id, iterable, body);
                let counters = self.counters(body);
                let held = self.loop_invariants(body, &|p| {
                    p.assume_range(id, &ends);
                    p.assume_counted(id, iterable, &counters);
                    p.assume_counters(id, iterable, body, &counters, Compare::Less);
                });
                let mark = self.facts.mark();
                self.assume_range(id, &ends);
                self.assume_counted(id, iterable, &counters);
                self.assume_counters(id, iterable, body, &counters, Compare::Less);
                held.iter().for_each(|cond| self.facts.assume(cond));
                let before = self.facts.clone();
                let breaks = self.loop_body(body);
                // As the body leaves it if it goes round at least once: see `while`'s.
                if !runs {
                    self.facts.join(&before);
                }
                self.facts.forget_since(mark);
                self.assume_counted_after(id, iterable, body, &counters);
                self.assume_counters(id, iterable, body, &counters, Compare::LessOrEqual);
                let mut ended = self.facts.clone();
                held.iter().for_each(|cond| ended.assume(cond));
                let unrolled = breaks.is_empty().then(|| self.each_time(id, iterable, body, before)).flatten();
                self.after_breaks(breaks, Some(ended));
                // `for i in 0..2 { v.push(i) }`: as it is after going round each time.
                if let Some(unrolled) = unrolled {
                    self.facts.join_known(&unrolled);
                }
            }
        }
    }

    /// What local `def` is from its `let`, until it changes: `let last = xs.len - 1`, `last`
    /// is that; `let p = Point { x: 1, y: 2 }`, `p.x` is 1; `let s: &[i32] = [1, 2, 3]`,
    /// `s.len` is 3.
    /// `let list = List::empty()` of `@effect .len = 0` on `empty`, a function without `self`,
    /// or `let list: List<i32> = [1, 2, 3]` through `From`'s `@effect .len = N`: what it says
    /// of what it makes is known of `list`.
    fn learn_made(&mut self, def: DefId, path: Vec<Box<str>>, value: Id<Expr>) {
        // `p.many(4)`: as many as it says.
        if self.typed.pointer_method(value) == Some(PointerMethod::Many)
            && let Expr::MethodCall { args, .. } = &self.ast.exprs[value]
        {
            let mut path = path;
            path.push(som_lang::CAPACITY.into());
            return self.learn_count(Place::Path { root: def, path }, args[0]);
        }
        let Some((func, given, type_args)) = self.maker(value) else {
            return;
        };
        let takes_self = (self.ast.funcs[func].params.first())
            .is_some_and(|p| &*p.name.name == som_lang::SELF_VALUE);
        if takes_self {
            return;
        }
        let binds = self.binds_with(func, given, &type_args);
        let ty = self.typed.expr(value);
        let base = Value::place(Place::Path { root: def, path });
        for effect in self.ast.funcs[func].effects.clone() {
            let Some(place) = self.property_place(base.clone(), ty, &effect.prop.name) else {
                continue;
            };
            let Some(change) = self.change(effect.change, &binds) else {
                continue;
            };
            if matches!(change, crate::changes::Change::Set(_)) {
                self.facts.unsigned(place.clone());
            }
            if matches!(
                change,
                crate::changes::Change::Set(_) | crate::changes::Change::Is(_)
            ) {
                self.apply(place, change);
            }
        }
    }

    /// `place`, how many there are of something, is what `count` is.
    fn learn_count(&mut self, place: Place, count: Id<Expr>) {
        // `slots = p.many(slots.capacity * 2)`: in terms of what it was, which nothing is known of after.
        let count = if self.reads_place(count, &place) { None } else { self.known_value(count) };
        self.forget_worked_out_of(&place);
        self.facts.forget(|p| *p == place);
        self.facts.unsigned(place.clone());
        if let Some(count) = count {
            self.facts.assume(&Cond::compare(&Value::place(place), Compare::Equal, &count));
        }
    }

    /// The function that makes `value`, with its arguments and type arguments: a call, or
    /// a conversion through `From`, to the implementation's `from`.
    fn maker(
        &mut self,
        value: Id<Expr>,
    ) -> Option<(Id<Func>, Vec<Option<Value<Place>>>, Vec<som_typeck::TypeId>)> {
        if let Some((_, &[target, source, ..])) = self.typed.conversion(value) {
            let from = self.names.lang(som_lang::LangTrait::From)?;
            let (index, impl_args) = som_typeck::traits::find_impl(
                &self.typed.impls,
                &self.typed.table,
                from,
                target,
                &[source],
                &|t| t,
            )?;
            let method = (self.typed.impls[index].methods.iter().copied()).find(|&m| {
                Some(&*self.ast.funcs[m].name.name) == som_lang::LangTrait::From.method()
            })?;
            let given = vec![self.value_of(value, &as_is).map(|(v, _)| v)];
            return Some((method, given, impl_args));
        }
        let Expr::Call { args, .. } = &self.ast.exprs[value] else {
            return None;
        };
        let som_resolve::DefKind::Func(func) = self.names.def(self.names.expr(value)?).kind else {
            return None;
        };
        let args = self.with_defaults(func, 0, args);
        let given = args
            .iter()
            .map(|&a| self.value_of(a, &as_is).map(|(v, _)| v))
            .collect();
        Some((func, given, self.typed.type_args(value).to_vec()))
    }

    fn learn_let(&mut self, def: DefId, value: Id<Expr>) {
        self.learn_value(def, self.typed.local(def), value);
        self.learn_element(Place::var(def), value);
        self.learn_ensured(def, value);
        self.learn_fields(def, Vec::new(), value);
        self.learn_made(def, Vec::new(), value);
        self.learn_moved(def, &[], value);
        if let Expr::Array(values) = &self.ast.exprs[value]
            && matches!(self.typed.ty(self.typed.local(def)), Ty::Ref { to, .. }
                if matches!(self.typed.ty(*to), Ty::Slice(_)))
        {
            let len = Place::Path {
                root: def,
                path: vec![som_lang::LEN.into()],
            };
            self.facts.unsigned(len.clone());
            let count = Value::number(values.len() as i128);
            self.facts
                .assume(&Cond::compare(&Value::place(len), Compare::Equal, &count));
        }
        // `let s = "abc"`: `s.len` is 3.
        if let Some(bytes) = self.literal_len(value)
            && matches!(self.typed.ty(self.typed.local(def)), Ty::Struct(s, _)
                if self.names.lang_struct(som_lang::LangStruct::String) == Some(*s))
        {
            let len = Place::Path {
                root: def,
                path: vec![som_lang::LEN.into()],
            };
            self.facts.unsigned(len.clone());
            let count = Value::number(bytes as i128);
            self.facts
                .assume(&Cond::compare(&Value::place(len), Compare::Equal, &count));
        }
    }

    /// How many bytes text written out, `"abc"`, takes. `None` for anything else, or text with
    /// a byte escape past ASCII, whose bytes depend on how it's stored.
    pub(crate) fn literal_len(&self, value: Id<Expr>) -> Option<usize> {
        let Expr::Str(text) = &self.ast.exprs[value] else {
            return None;
        };
        let latin = |c: &char| ('\u{80}'..='\u{ff}').contains(c);
        (!text.chars().any(|c| latin(&c))).then_some(text.len())
    }

    /// What's known of variable `def`, of type `ty`, given `value`: what it is, if that's a
    /// value followed; for `x % c`, below `c`.
    pub(crate) fn learn_value(&mut self, def: DefId, ty: som_typeck::TypeId, value: Id<Expr>) {
        if !self.is_integer(value) {
            return;
        }
        let local = Value::place(Place::var(def));
        if self.is_unsigned_ty(ty) {
            self.facts.unsigned(local.term_place().clone());
        }
        if let Some((known, needs)) = self.value_of(value, &as_is) {
            let is = Cond::compare(&local, Compare::Equal, &known);
            // `let b = BINS - k` is `b + k == BINS`, no difference: what it's at most and least.
            if !is.has_unknown() {
                if self.all_hold(&needs) {
                    self.facts.assume(&is);
                }
                // `let t = id as usize` of a `u32`: still no more than a `u32` holds.
                if matches!(self.ast.exprs[value], Expr::Cast { .. }) {
                    self.learn_range(&local, value);
                }
                return;
            }
        }
        // `let at = y * 64 + x`, no sum of what it's made of: from what's known of each.
        self.learn_range(&local, value);
        // `let mid = lo + (hi - lo) / 2`: at most `hi - 1`, and at least `lo`.
        for most in self.upper_bounds(value) {
            self.facts.assume(&Cond::compare(&local, Compare::LessOrEqual, &most));
        }
        for least in self.lower_bounds(value) {
            self.facts.assume(&Cond::compare(&local, Compare::GreaterOrEqual, &least));
        }
        self.learn_remainder(Place::var(def), value);
    }

    /// `place` is `value`: from the least that can be to the most, where that's less than all its
    /// type holds.
    fn learn_range(&mut self, place: &Value<Place>, value: Id<Expr>) {
        if let Some((least, most)) = self.range_of(value)
            && Some((least, most)) != self.int_limits(value)
        {
            let at_least = Cond::compare(place, Compare::GreaterOrEqual, &Value::number(least));
            let at_most = Cond::compare(place, Compare::LessOrEqual, &Value::number(most));
            self.facts.assume(&at_least);
            self.facts.assume(&at_most);
        }
    }

    /// `slot = hash % capacity`: below `capacity`, which the check of its divisor has said
    /// isn't 0. `slot = hash & mask`: at most `mask`, whose bits are all it can have.
    pub(crate) fn learn_remainder(&mut self, place: Place, value: Id<Expr>) {
        let Expr::Binary { op, lhs, rhs } = self.ast.exprs[value] else {
            return;
        };
        if !matches!(op, BinOp::Modulo | BinOp::BitAnd) || !self.is_unsigned(value) {
            return;
        }
        self.facts.unsigned(place.clone());
        let bound = match op {
            BinOp::Modulo => Compare::Less,
            _ => Compare::LessOrEqual,
        };
        // Either side of an `&` bounds it: `mask & hash` as well as `hash & mask`.
        let sides: &[Id<Expr>] = match op {
            BinOp::Modulo => &[rhs],
            _ => &[rhs, lhs],
        };
        for &side in sides {
            if let Some((limit, needs)) = self.value_of(side, &as_is)
                && needs.is_empty()
            {
                self.facts
                    .assume(&Cond::compare(&Value::place(place.clone()), bound, &limit));
            }
        }
    }

    /// `let slot = .find_slot(key)` of `@contract result < .keys.capacity`: what it ensures,
    /// of `slot`.
    fn learn_ensured(&mut self, def: DefId, value: Id<Expr>) {
        let (func, given) = match &self.ast.exprs[value] {
            Expr::Call { args, .. } => {
                let Some(made) = self.names.expr(value) else {
                    return;
                };
                let som_resolve::DefKind::Func(func) = self.names.def(made).kind else {
                    return;
                };
                let args = self.with_defaults(func, 0, args);
                (
                    func,
                    args.iter()
                        .map(|&a| self.value_of(a, &as_is).map(|(v, _)| v))
                        .collect::<Vec<_>>(),
                )
            }
            Expr::MethodCall { receiver, args, .. } => {
                let Some(func) = self.method(value) else {
                    return;
                };
                let (receiver, args) = (*receiver, self.with_defaults(func, 1, args));
                let mut given = vec![self.value_of(receiver, &as_is).map(|(v, _)| v)];
                given.extend(
                    args.iter()
                        .map(|&a| self.value_of(a, &as_is).map(|(v, _)| v)),
                );
                (func, given)
            }
            _ => return,
        };
        let Some(result) = self.names.result_of(func) else {
            return;
        };
        let mut binds = self.effect_binds(func, given, value);
        binds.push((result, Value::place(Place::var(def))));
        let subst = move |d: DefId| binds.iter().find(|(b, _)| *b == d).map(|(_, v)| v.clone());
        for clause in self.ast.funcs[func].ensures.clone() {
            let cond = self.cond(clause.condition, true, &subst);
            self.facts.assume(&cond);
        }
    }

    /// Where function `func` gives `value`, at `span`: what its `@contract` say of it has to
    /// hold. Learned of a place standing for it, named by the function's definition.
    /// Where a branch's value is: its block's last value, not the whole block.
    fn given_at(&self, value: Id<Expr>) -> Span {
        match &self.ast.exprs[value] {
            Expr::Block { stmts, value: Some(inner) } if stmts.is_empty() => self.given_at(*inner),
            _ => self.ast.exprs.span(value).clone(),
        }
    }

    /// Whether `expr` stops the program: `@impossible`, or a call that never returns, `panic("why")`. As with
    /// `@builtin`, there's no value here to prove anything of.
    fn stops(&self, expr: Id<Expr>) -> bool {
        matches!(self.ast.exprs[expr], Expr::Impossible | Expr::Builtin) || self.typed.never_returns(expr)
    }

    pub(crate) fn check_ensures(&mut self, func: Id<Func>, value: Option<Id<Expr>>, span: &Span) {
        let Some(result) = self.names.result_of(func) else {
            return;
        };
        // `if hires { 128 } else { 64 }`: each side gives it, where its condition is so.
        match value.map(|v| &self.ast.exprs[v]) {
            Some(&Expr::Conditional {
                condition,
                then,
                otherwise,
            }) => {
                // Each side pointed at where it's the one given.
                let (then_at, otherwise_at) = (self.given_at(then), self.given_at(otherwise));
                self.branch(condition, true, |p| p.check_ensures(func, Some(then), &then_at));
                self.branch(condition, false, |p| {
                    p.check_ensures(func, Some(otherwise), &otherwise_at)
                });
                return;
            }
            Some(Expr::Block { stmts, value: Some(inner) }) if stmts.is_empty() => {
                return self.check_ensures(func, Some(*inner), span);
            }
            // It stops the program here, so it gives nothing.
            Some(_) if value.is_some_and(|v| self.stops(v)) => return,
            // `match e { A => 0, B => 1 }`: each arm gives it, where its pattern matches.
            Some(Expr::Match { .. }) if let Some(copy) = value.and_then(|v| self.typed.chosen_match(v)) => {
                return self.check_ensures(func, Some(copy), span);
            }
            Some(Expr::Match { scrutinee, arms }) => {
                let scrutinee = *scrutinee;
                for arm in arms.clone() {
                    let mark = self.facts.mark();
                    self.assume_invariants_bound(arm.pattern);
                    self.assume_variant_facts(scrutinee, arm.pattern);
                    let at = self.given_at(arm.body);
                    self.check_ensures(func, Some(arm.body), &at);
                    self.facts.forget_since(mark);
                }
                return;
            }
            _ => {}
        }
        let stand_in = self.names.func(func);
        let mark = self.facts.mark();
        // `return mem`: what's known of `mem` is what's known of what's given. Otherwise a
        // place standing for it, with what's known of the value: its number, its fields.
        let given = value
            .and_then(|v| self.value_of(v, &as_is))
            .filter(|(v, needs)| {
                needs.is_empty() && v.minus == Term::Zero && v.offset == 0 && !v.is_number()
            })
            .map(|(v, _)| v);
        let given = match given {
            Some(given) => given,
            None => {
                if let Some(value) = value {
                    self.learn_value(stand_in, self.typed.expr(value), value);
                    self.learn_fields(stand_in, Vec::new(), value);
                    self.learn_made(stand_in, Vec::new(), value);
                }
                Value::place(Place::var(stand_in))
            }
        };
        let subst = move |d: DefId| (d == result).then(|| given.clone());
        for clause in self.ast.funcs[func].ensures.clone() {
            let cond = self.cond(clause.condition, true, &subst);
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.out.errors.push(crate::ProveError::EnsuresUnmet {
                    condition: self.ast.exprs.span(clause.condition).get_text().to_string(),
                    reason: clause.reason.as_deref().map(String::from),
                    never,
                    span: span.clone(),
                    declared: self.ast.exprs.span(clause.condition).clone(),
                });
            }
        }
        self.facts.forget_since(mark);
    }

    /// A loop's body, gone through for real: its `continue`s and `break`s are its own. Gives
    /// what's known at each `break`.
    fn loop_body(&mut self, body: &[Id<Stmt>]) -> Vec<Facts<Place>> {
        self.loops.push(crate::LoopExits::default());
        self.stmts(body, false);
        let exits = self.loops.pop().unwrap_or_default();
        // Left as a time round ends: at its end, if it gets there, or at a `continue`.
        let mut ends = exits.continues;
        if !self.flow().leaves(body) {
            ends.push(self.facts.clone());
        }
        if let Some(mut ended) = ends.pop() {
            for end in &ends {
                ended.join(end);
            }
            self.facts = ended;
        }
        exits.breaks
    }

    /// `for i in a..b` of numbers, a few times round: what's known after going round each
    /// time, from `before`, with `i` each number in turn; `None` where a time round can end
    /// early or leave. What's checked in it is checked by the walk of any time round.
    fn each_time(
        &mut self,
        stmt: Id<Stmt>,
        iterable: Id<Expr>,
        body: &[Id<Stmt>],
        before: Facts<Place>,
    ) -> Option<Facts<Place>> {
        const MOST_TIMES: i128 = 8;
        if self.each_time {
            return None;
        }
        let Expr::Range { start, end: Some(end), inclusive } = self.ast.exprs[iterable] else {
            return None;
        };
        let start = match start {
            Some(start) => self.const_int(start)?,
            None => 0,
        };
        let end = self.const_int(end)? + inclusive as i128;
        if end - start > MOST_TIMES {
            return None;
        }
        // Only where it changes something by an amount each time: a call with an `@effect`.
        if !body.iter().any(|&s| self.has_effect_call(Child::Stmt(s))) {
            return None;
        }
        let def = self.names.local(stmt)?;
        let (errors, around) = (self.out.errors.len(), std::mem::replace(&mut self.facts, before));
        let mut whole = true;
        self.each_time = true;
        for at in start..end {
            let var = Value::place(Place::var(def));
            self.facts.forget(|p| p.within(var.term_place()));
            self.facts.assume(&Cond::compare(&var, Compare::Equal, &Value::number(at)));
            self.loops.push(crate::LoopExits::default());
            self.stmts(body, false);
            let exits = self.loops.pop().unwrap_or_default();
            if !exits.breaks.is_empty() || !exits.continues.is_empty() || self.flow().leaves(body) {
                whole = false;
                break;
            }
        }
        self.each_time = false;
        // The loop's variable and its body's `let`s are gone after it.
        let own: Vec<DefId> = (body.iter())
            .filter(|&&s| matches!(self.ast.stmts[s], Stmt::Let { .. }))
            .filter_map(|&s| self.names.local(s))
            .chain([def])
            .collect();
        self.facts.forget(|p| p.roots().iter().any(|root| own.contains(root)));
        self.out.errors.truncate(errors);
        let after = std::mem::replace(&mut self.facts, around);
        whole.then_some(after)
    }

    /// Whether `child` calls a method with an `@effect`, `push`, anywhere in it.
    fn has_effect_call(&self, child: Child) -> bool {
        if let Child::Expr(e) = child
            && matches!(self.ast.exprs[e], Expr::MethodCall { .. })
            && self.method(e).is_some_and(|f| !self.ast.funcs[f].effects.is_empty())
        {
            return true;
        }
        let mut found = false;
        let mut look = |c: Child| found = found || self.has_effect_call(c);
        match child {
            Child::Expr(e) => self.ast.exprs[e].for_each_child(&mut look),
            Child::Stmt(s) => self.ast.stmts[s].for_each_child(&mut look),
        }
        found
    }

    /// After a loop: what holds wherever it's left, at each `break` and, for one that can end
    /// at the top of a time round, as it does then (`ended`).
    fn after_breaks(&mut self, breaks: Vec<Facts<Place>>, ended: Option<Facts<Place>>) {
        let mut exits = breaks.into_iter().chain(ended);
        let Some(mut after) = exits.next() else {
            return;
        };
        for exit in exits {
            after.join(&exit);
        }
        self.facts = after;
    }

    /// Whether a `for` over `iterable` is known to go round at least once: a range whose
    /// start is known to be below its end.
    fn goes_round(&mut self, iterable: Id<Expr>) -> bool {
        let Expr::Range {
            start,
            end: Some(end),
            inclusive,
        } = self.ast.exprs[iterable]
        else {
            return false;
        };
        let start = match start {
            Some(start) => self.known_value(start),
            None => Some(Value::number(0)),
        };
        let (Some(start), Some((end, _))) = (start, self.value_of(end, &as_is)) else {
            return false;
        };
        let below = if inclusive { Compare::LessOrEqual } else { Compare::Less };
        self.facts.holds(&Cond::compare(&start, below, &end))
    }

    /// Runs `f` where `condition` is `truth`.
    fn branch(&mut self, condition: Id<Expr>, truth: bool, f: impl FnOnce(&mut Self)) {
        let mark = self.facts.mark();
        let cond = self.cond(condition, truth, &as_is);
        self.facts.assume(&cond);
        f(self);
        self.facts.forget_since(mark);
    }

    /// What the integer fields of a struct written out, `value`, put at `path` in local
    /// `root` are. Fields of fields too.
    /// Where a struct literal's fields are learned to check what's always so of it: a place
    /// named by the struct's definition, which no variable is.
    pub(crate) fn made_root(&self, made: Id<Expr>) -> Option<DefId> {
        match *self.typed.ty(self.typed.expr(made)) {
            Ty::Struct(def, _) => Some(def),
            _ => None,
        }
    }

    pub(crate) fn learn_made_fields(&mut self, root: DefId, made: Id<Expr>) {
        self.learn_fields(root, Vec::new(), made);
    }

    fn learn_fields(&mut self, root: DefId, path: Vec<Box<str>>, value: Id<Expr>) {
        let Expr::Construct { fields, base, .. } = &self.ast.exprs[value] else {
            return;
        };
        // `count: i32 = 0` left out: what it's made with is its default.
        let defaults: Vec<(Box<str>, Id<Expr>)> = match self.names.expr(value).map(|d| &self.names.def(d).kind) {
            Some(&som_resolve::DefKind::Struct(s)) if base.is_none() => (self.ast.structs[s].fields.iter())
                .filter(|f| !fields.iter().any(|(given, _)| given.name == f.name.name))
                .filter_map(|f| Some((f.name.name.clone(), self.ast.funcs[f.default?].body?)))
                .collect(),
            _ => Vec::new(),
        };
        let given = fields.iter().map(|(name, field)| (name.name.clone(), *field));
        for (name, field) in given.chain(defaults).collect::<Vec<_>>() {
            let mut inner = path.clone();
            inner.push(name);
            // `mem: Alloc::empty()`: what `empty` says of what it makes.
            self.learn_made(root, inner.clone(), field);
            let place = Value::place(Place::Path {
                root,
                path: inner.clone(),
            });
            self.learn_field(place, field);
            self.learn_moved(root, &inner, field);
            self.learn_fields(root, inner, field);
        }
    }

    /// `C { items, at: 0 }`: what's known of `items`, `items.len`, is known of `c.items`. With no
    /// `path`, `let b = a`: of `b` what was known of `a`.
    fn learn_moved(&mut self, root: DefId, path: &[Box<str>], value: Id<Expr>) {
        if self.is_integer(value) {
            return;
        }
        let Some(Place::Path { root: from, path: from_path }) = self.place_of(value) else {
            return;
        };
        let source = Place::Path { root: from, path: from_path.clone() };
        for known in self.facts.places() {
            let Place::Path { root: at, path: at_path } = &known else {
                continue;
            };
            if *at != from || !known.within(&source) {
                continue;
            }
            let moved = Place::Path {
                root,
                path: [path, &at_path[from_path.len()..]].concat(),
            };
            let cond = Cond::compare(&Value::place(moved), Compare::Equal, &Value::place(known.clone()));
            self.facts.assume(&cond);
        }
    }

    /// The integer at `place` is made with `value`: what's known of it, exactly, or
    /// `byte & 0xF`, from 0 to 15, or `hash % size`, below `size`.
    pub(crate) fn learn_field(&mut self, place: Value<Place>, value: Id<Expr>) {
        if self.is_integer(value)
            && let Some(known) = self.known_value(value)
        {
            if self.is_unsigned(value) {
                self.facts.unsigned(place.term_place().clone());
            }
            self.facts
                .assume(&Cond::compare(&place, Compare::Equal, &known));
        }
        self.learn_range(&place, value);
        for most in self.upper_bounds(value) {
            self.facts.assume(&Cond::compare(&place, Compare::LessOrEqual, &most));
        }
        for least in self.lower_bounds(value) {
            self.facts.assume(&Cond::compare(&place, Compare::GreaterOrEqual, &least));
        }
        self.learn_remainder(place.term_place().clone(), value);
    }

    /// The ends of `for i in a..b`, as they are where the loop begins: `None` of any other
    /// loop, and of a `mut` variable, which the body can change. An end `body` may change is a
    /// place of its own, known to be what the end is now: `n` of `for i in 0..n { n = 2 }`
    /// says nothing of `i` once it's 2.
    fn range_ends(&mut self, stmt: Id<Stmt>, iterable: Id<Expr>, body: &[Id<Stmt>]) -> Option<RangeEnds> {
        let Stmt::For { mutable: false, .. } = self.ast.stmts[stmt] else {
            return None;
        };
        let Expr::Range { start, end, inclusive } = self.ast.exprs[iterable] else {
            return None;
        };
        let def = self.names.local(stmt)?;
        let start = match start {
            Some(start) => self.known_value(start),
            None => Some(Value::number(0)),
        };
        // The end is worked out before the loop, and a `-` that would wrap stops the program
        // there, so inside the loop what the end needs not to wrap held: `for i in 0..xs.len - 30`
        // is only gone round where `xs.len >= 30`, and then `i < xs.len - 30 < xs.len`.
        let (end, needs) = match end.and_then(|end| self.value_of(end, &as_is)) {
            Some((end, needs)) => (Some(end), needs),
            None => (None, Vec::new()),
        };
        let mut changed = Vec::new();
        for &s in body {
            self.stmt_exprs_of(s, &mut changed);
        }
        let mut as_entered = |value: Value<Place>, name: &str| {
            let changes = |term: &Term<Place>| match term {
                Term::Place(p) => changed.iter().any(|c| c.within(p) || p.within(c)),
                Term::Zero => false,
            };
            if !changes(&value.term) && !changes(&value.minus) {
                return (value, false);
            }
            let place = Place::Path { root: def, path: vec![name.into()] };
            // What was known of it where the loop was gone through before.
            self.facts.forget(|p| p.within(&place));
            if self.is_unsigned_ty(self.typed.local(def)) {
                self.facts.unsigned(place.clone());
            }
            let entered = Value::place(place);
            needs.iter().for_each(|need| self.facts.assume(need));
            self.facts.assume(&Cond::compare(&entered, Compare::Equal, &value));
            (entered, true)
        };
        let start = start.map(|start| as_entered(start, "start").0);
        let (end, moved) = match end.map(|end| as_entered(end, "end")) {
            Some((end, moved)) => (Some(end), moved),
            None => (None, false),
        };
        Some(RangeEnds {
            start,
            end,
            inclusive,
            // Of the end as it was, which its places no longer say.
            needs: if moved { Vec::new() } else { needs },
        })
    }

    /// `for i in a..b`: `a <= i` and `i < b`, each time round; `i <= b` for `a..=b`.
    fn assume_range(&mut self, stmt: Id<Stmt>, ends: &Option<RangeEnds>) {
        let (Some(ends), Some(def)) = (ends, self.names.local(stmt)) else {
            return;
        };
        let var = Value::place(Place::var(def));
        if self.is_unsigned_ty(self.typed.local(def)) {
            self.facts.unsigned(var.term_place().clone());
        }
        if let Some(start) = &ends.start {
            self.facts.assume(&Cond::compare(start, Compare::LessOrEqual, &var));
        }
        if let Some(end) = &ends.end {
            ends.needs.iter().for_each(|need| self.facts.assume(need));
            let below = match ends.inclusive {
                true => Compare::LessOrEqual,
                false => Compare::Less,
            };
            self.facts.assume(&Cond::compare(&var, below, end));
        }
    }

    /// `for i in a..b`, with each of `counters` going up by at most 1 each time round, from at
    /// most what it's paired with: it's at most that and how many times it's been round,
    /// `count - i <= most - a`. With `i < b`, a counter starting at 2 in `for i in 0..8` is
    /// below 10.
    fn assume_counted(&mut self, stmt: Id<Stmt>, iterable: Id<Expr>, counters: &[(Place, i128)]) {
        let Stmt::For { mutable: false, .. } = self.ast.stmts[stmt] else {
            return;
        };
        let Expr::Range { start, .. } = self.ast.exprs[iterable] else {
            return;
        };
        let (Some(def), false) = (self.names.local(stmt), counters.is_empty()) else {
            return;
        };
        let start = match start {
            Some(start) => self
                .known_value(start)
                .filter(Value::is_number)
                .map(|v| v.offset),
            None => Some(0),
        };
        let Some(start) = start else {
            return;
        };
        for (counter, most) in counters {
            let Some(d) = most.checked_sub(start) else {
                continue;
            };
            self.facts.assume(&Cond::Le(
                Term::Place(counter.clone()),
                Term::Place(Place::var(def)),
                d,
            ));
        }
    }

    /// After `for i in a..b`, each of `counters` is at most what it was and how many times
    /// it went round, `b - a` (`b - a + 1` for `a..=b`), whether it ran them all or left
    /// sooner.
    fn assume_counted_after(
        &mut self,
        stmt: Id<Stmt>,
        iterable: Id<Expr>,
        body: &[Id<Stmt>],
        counters: &[(Place, i128)],
    ) {
        let Stmt::For { mutable: false, .. } = self.ast.stmts[stmt] else {
            return;
        };
        let Expr::Range {
            start,
            end: Some(end),
            inclusive,
        } = self.ast.exprs[iterable]
        else {
            return;
        };
        if counters.is_empty() {
            return;
        }
        let start = match start {
            Some(start) => self
                .known_value(start)
                .filter(Value::is_number)
                .map(|v| v.offset),
            None => Some(0),
        };
        let (Some(start), Some(end)) = (start, self.known_value(end)) else {
            return;
        };
        // The end as it was when the loop started, if the body doesn't change it.
        let mut changed = Vec::new();
        for &s in body {
            self.stmt_exprs_of(s, &mut changed);
        }
        let places = [&end.term, &end.minus];
        let unchanged = places.iter().all(|t| match t {
            Term::Place(p) => !changed.iter().any(|c| c.within(p) || p.within(c)),
            Term::Zero => true,
        });
        if !unchanged {
            return;
        }
        for (counter, most) in counters {
            let Some(bound) = most
                .checked_sub(start)
                .and_then(|d| d.checked_add(inclusive as i128))
                .and_then(|d| end.plus(&Value::number(d)))
            else {
                continue;
            };
            let counter = Value::place(counter.clone());
            self.facts
                .assume(&Cond::compare(&counter, Compare::LessOrEqual, &bound));
        }
    }

    /// `for x in xs`, with each of `counters` going up by at most 1 each time round, from at
    /// most what it's paired with. Each time round it's below that and `xs.len` (`Less`), as
    /// the `i` of `for x, i in xs` is; after the loop, however it's left, at most
    /// (`LessOrEqual`).
    fn assume_counters(
        &mut self,
        stmt: Id<Stmt>,
        iterable: Id<Expr>,
        body: &[Id<Stmt>],
        counters: &[(Place, i128)],
        compare: Compare,
    ) {
        if counters.is_empty() {
            return;
        }
        let Some(times) = self.times_through(stmt, iterable, body) else {
            return;
        };
        for (counter, most) in counters {
            if let Some(bound) = times.plus(&Value::number(*most)) {
                let counter = Value::place(counter.clone());
                self.facts.assume(&Cond::compare(&counter, compare, &bound));
            }
        }
    }

    /// The most times `for … in iterable` goes round: the length of an array, a slice, or a
    /// collection lent to be gone through by index. `None` where `body` may change which one
    /// `iterable` names, as its length is then another's.
    fn times_through(
        &mut self,
        stmt: Id<Stmt>,
        iterable: Id<Expr>,
        body: &[Id<Stmt>],
    ) -> Option<Value<Place>> {
        if let Some(len) = self.array_len(iterable) {
            return Some(len);
        }
        let by_index = match self.typed.for_loop(stmt)? {
            Loop::Range => false,
            Loop::Elements { .. } => true,
            Loop::Iterator { start: Start::Iter | Start::IterMut, .. } => {
                self.goes_by_index(self.typed.expr(iterable))
            }
            Loop::Iterator { .. } => false,
        };
        if !by_index {
            return None;
        }
        let len = self.len_of(iterable)?;
        let mut changed = Vec::new();
        for &s in body {
            self.stmt_exprs_of(s, &mut changed);
        }
        let changes = |term: &Term<Place>| match term {
            Term::Place(p) => changed.iter().any(|c| c.within(p) || p.within(c)),
            Term::Zero => false,
        };
        (!changes(&len.term) && !changes(&len.minus)).then_some(len)
    }

    /// Whether `for x in &xs` of an `xs` of type `ty` goes through `xs[0]` to `xs[xs.len - 1]`,
    /// as every type with `Index` does that has no iterator of its own.
    fn goes_by_index(&self, mut ty: som_typeck::TypeId) -> bool {
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return false;
        };
        let own = |name: &str| self.names.method(owner, name);
        let indexed = own("at").is_some_and(|def| match self.names.def(def).kind {
            som_resolve::DefKind::Func(func) => (self.names.trait_declaration(self.ast, func))
                .is_some_and(|(t, _)| self.names.lang(LangTrait::Index) == Some(self.names.trait_def(t))),
            _ => false,
        });
        indexed && own("iter").is_none() && own("iter_mut").is_none()
    }

    pub(crate) fn expr(&mut self, id: Id<Expr>) {
        self.expr_unconverted(id);
        for lent in self.lent_on(id) {
            self.changed(lent);
            self.element_written(lent, None);
            // What's always so of it, the call left so.
            if let Some((base, _)) = self.value_of(lent, &as_is) {
                self.reassume_invariants(self.typed.expr(lent), base);
            }
        }
        self.check_int_conversion(id);
        self.note_needless_cast(id);
        self.note_known(id);
    }

    fn expr_unconverted(&mut self, id: Id<Expr>) {
        match &self.ast.exprs[id] {
            Expr::Propagate(message) => {
                self.expr(*message);
                self.note_propagate(id, *message);
            }
            Expr::Raise(message) => self.expr(*message),
            // Only when it failed.
            Expr::Recover { failable, body, .. } => {
                self.expr(*failable);
                let mark = self.facts.mark();
                self.expr(*body);
                self.facts.forget_since(mark);
            }
            // A constant's value isn't proven here, wherever it's written.
            Expr::InPlace(_)
            | Expr::Hole
            | Expr::Type(_)
            | Expr::Int(_)
            | Expr::Char(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::Str(_)
            | Expr::None
            | Expr::Var(_)
            | Expr::Impossible
            | Expr::Builtin
            | Expr::Out(_) => {}
            Expr::Array(values) => values.iter().for_each(|&v| self.expr(v)),
            Expr::Interpolated(parts) => {
                for &part in parts {
                    if let som_ast::Part::Value(value) = part {
                        self.expr(value);
                    }
                }
            }
            Expr::Range { start, end, .. } => {
                start.iter().chain(end).for_each(|&e| self.expr(e));
            }
            Expr::Cast { value, .. } => {
                self.expr(*value);
                self.note_cast(id, *value);
            }
            Expr::TryCast { value: inner, .. }
            | Expr::ArrayRepeat { value: inner, .. }
            | Expr::Not(inner)
            | Expr::Each(inner)
            | Expr::BitNot(inner)
            | Expr::Deref(inner) => self.expr(*inner),
            Expr::Binary { op, lhs, rhs } => {
                // A comparison, `&&` or `||` wherever it's worked out, the outermost: its
                // sides are judged with it.
                let judged = op.is_comparison() || matches!(op, BinOp::And | BinOp::Or);
                if judged && self.judging == 0 {
                    self.judge(id, crate::conditions::Part::Value);
                }
                self.judging += usize::from(judged);
                self.binary(*op, *lhs, *rhs);
                self.judging -= usize::from(judged);
                self.note_fits(id, *op, *lhs, *rhs);
                self.note_stops(id, *op, *lhs, *rhs);
                self.note_shift(id, *op, *rhs);
                self.note_operator(id, *op, *lhs, *rhs);
                self.note_wrapping(id, *op, *lhs, *rhs);
            }
            Expr::Neg(inner) => {
                self.expr(*inner);
                self.note_negation_fits(id, *inner);
            }
            Expr::Borrow { mutable, expr } => {
                self.expr(*expr);
                if *mutable {
                    self.changed(*expr);
                    self.element_written(*expr, None);
                }
            }
            Expr::Assign { target, value } => self.assign(*target, *value),
            // What's lent `&mut` changes in the call, after what it requires is checked.
            Expr::Call { args, .. } => {
                if let Some(func) = self.callee(id) {
                    self.note_closure_facts(id, func, 0, None, args);
                }
                let mut lent = Vec::new();
                // `assert(i < n)` says what's known, which is its point.
                let asserting = usize::from(self.is_assert(id));
                self.judging += asserting;
                for &arg in args {
                    match self.ast.exprs[arg] {
                        Expr::Borrow {
                            mutable: true,
                            expr,
                        } => {
                            self.expr(expr);
                            lent.push(expr);
                        }
                        _ => self.expr(arg),
                    }
                }
                self.judging -= asserting;
                if let Some(func) = self.callee(id) {
                    self.check_call(id, func, 0, None, args);
                } else if let Some(def) = self.names.expr(id) {
                    self.check_called_with(id, def, args);
                }
                self.check_variant_facts_made(id);
                for expr in lent {
                    self.changed(expr);
                    self.element_written(expr, None);
                }
                // `assert(v.len == 4)`: the program stops where it isn't so, so after, it is.
                if self.is_assert(id)
                    && let Some(&predicate) = args.first()
                {
                    let cond = self.cond(predicate, true, &as_is);
                    self.facts.assume(&cond);
                }
            }
            // Its body runs later, called with values nothing's known of. What's known around it
            // still holds there: it only reads what it captures, copied or lent. Written for a
            // parameter with a `@contract kernel(i) => …`, what that says of what it's called
            // with holds in it too.
            Expr::Closure { body, .. } => {
                let around = self.facts.clone();
                for cond in self.closure_facts.remove(&id).unwrap_or_default() {
                    self.facts.assume(&cond);
                }
                // A check of what's in it goes in it, where its parameters are.
                let block = matches!(self.ast.exprs[*body], Expr::Block { .. });
                if !block {
                    let unit = matches!(self.typed.ty(self.typed.expr(*body)), Ty::Unit);
                    self.within.push(Within::Value { body: *body, unit });
                }
                self.expr(*body);
                if !block {
                    self.within.pop();
                }
                self.facts = around;
            }
            // Nothing's known of the function, but what a parameter's `@contract` says it's
            // called with: `&mut` arguments are changed where they're lent.
            Expr::CallValue { callee, args } => {
                self.expr(*callee);
                args.iter().for_each(|&a| self.expr(a));
                if let Expr::Var(_) = self.ast.exprs[*callee]
                    && let Some(def) = self.names.expr(*callee)
                {
                    self.check_called_with(id, def, args);
                }
            }
            Expr::MethodCall { receiver, args, .. } => {
                if let Some(func) = self.method(id) {
                    self.note_closure_facts(id, func, 1, Some(*receiver), args);
                }
                self.expr(*receiver);
                args.iter().for_each(|&a| self.expr(a));
                self.note_bound(id);
                self.note_clamped(id);
                if let Some(func) = self.method(id) {
                    self.check_call(id, func, 1, Some(*receiver), args);
                    if self.takes_mut_self(func) {
                        self.call_changes(id, func, *receiver, args);
                    }
                }
            }
            Expr::Field { object, .. } => {
                self.expr(*object);
                // A property's `@require`.
                if let Some(func) = self.method(id) {
                    self.check_call(id, func, 1, Some(*object), &[]);
                }
            }
            Expr::Index { object, index } => {
                self.expr(*object);
                self.expr(*index);
                self.check_index(id, *object, *index, true);
            }
            Expr::Construct { .. } if let Some(copy) = self.typed.chosen_match(id) => {
                self.expr(copy)
            }
            Expr::Construct { fields, base, .. } => {
                fields.iter().for_each(|&(_, v)| self.expr(v));
                base.iter().for_each(|&b| self.expr(b));
                // What it's made with, on a place no variable is: the struct's own name's.
                if let Some(root) = self.made_root(id) {
                    self.check_invariants_made(id, root);
                }
                self.check_variant_facts_made(id);
            }
            // As an `if` statement: after it, what's known at the end of both branches. What
            // one changes, `out.push(x)`, it says again of what it changed, which holds after.
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition);
                self.judge(*condition, crate::conditions::Part::Conditional { whole: id, then: *then, otherwise: *otherwise });
                let before = self.facts.clone();
                let cond = self.cond(*condition, true, &as_is);
                self.facts.assume(&cond);
                self.expr(*then);
                let after_then = std::mem::replace(&mut self.facts, before);
                let cond = self.cond(*condition, false, &as_is);
                self.facts.assume(&cond);
                self.expr(*otherwise);
                self.facts.join(&after_then);
            }
            // The fallback only runs sometimes: what it learns isn't known after.
            Expr::Fallback { optional, fallback } => {
                self.expr(*optional);
                self.note_fallback(id, *optional);
                let mark = self.facts.mark();
                self.expr(*fallback);
                self.facts.forget_since(mark);
            }
            Expr::Match { .. } if let Some(copy) = self.typed.chosen_match(id) => self.expr(copy),
            Expr::Match { scrutinee, arms } => {
                self.expr(*scrutinee);
                self.note_arms(id, *scrutinee, arms);
                for arm in arms {
                    let mark = self.facts.mark();
                    self.assume_invariants_bound(arm.pattern);
                    self.assume_variant_facts(*scrutinee, arm.pattern);
                    let block = matches!(self.ast.exprs[arm.body], Expr::Block { .. });
                    if !block {
                        let unit = matches!(self.typed.ty(self.typed.expr(arm.body)), Ty::Unit);
                        self.within.push(Within::Value {
                            body: arm.body,
                            unit,
                        });
                    }
                    self.expr(arm.body);
                    if !block {
                        self.within.pop();
                    }
                    self.facts.forget_since(mark);
                }
            }
            Expr::Block { stmts, value } => {
                let mark = self.facts.mark();
                self.stmts(stmts, value.is_some());
                if let Some(value) = value {
                    let unit = matches!(self.typed.ty(self.typed.expr(*value)), Ty::Unit);
                    self.within.push(Within::Value { body: *value, unit });
                    self.expr(*value);
                    self.within.pop();
                }
                // The function's own body ends here: what's learned in it still known.
                if let Some(func) = self.proving
                    && self.ast.funcs[func].body == Some(id)
                    && !(value.is_none() && self.flow().leaves(stmts))
                {
                    let span = self.ast.funcs[func].name.span.clone();
                    self.check_ensures(func, *value, &span);
                    self.check_invariants_at_end(func, &span);
                }
                // What it learned of variables from before it still holds: `{ out.push(x) }`
                // says again what's always so of `out`.
                let own: Vec<DefId> = (stmts.iter())
                    .filter(|&&s| matches!(self.ast.stmts[s], Stmt::Let { .. }))
                    .filter_map(|&s| self.names.local(s))
                    .collect();
                let names = self.names;
                self.facts.forget_since_but(mark, |place| {
                    place.roots().into_iter().all(|root| {
                        !own.contains(&root)
                            && matches!(
                                names.def(root).kind,
                                som_resolve::DefKind::Local(_)
                                    | som_resolve::DefKind::Param { .. }
                                    | som_resolve::DefKind::Out(_)
                            )
                    })
                });
            }
        }
    }

    fn binary(&mut self, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) {
        self.expr(lhs);
        // `i < xs.len and xs[i] == 0`: the right side only runs where the left is true, or
        // for `||`, false.
        match op {
            BinOp::And => self.branch(lhs, true, |p| p.expr(rhs)),
            BinOp::Or => self.branch(lhs, false, |p| p.expr(rhs)),
            _ => self.expr(rhs),
        }
        if matches!(op, BinOp::Divide | BinOp::Modulo) && self.is_integer(lhs) {
            self.check_divisor(rhs);
        }
    }

    fn assign(&mut self, target: Id<Expr>, value: Id<Expr>) {
        self.assign_learning(target, value);
        self.check_invariants_written(target);
    }

    fn assign_learning(&mut self, target: Id<Expr>, value: Id<Expr>) {
        self.expr(value);
        self.target(target);
        self.element_written(target, Some(value));
        // `i = i + 1`, `.count = .count + 1`: what's known of it is moved by 1, rather than
        // forgotten.
        if let Some(place) = self.place_of(target)
            && self.is_integer(value)
            && let Some(n) = self.added(value, &place)
        {
            self.forget_worked_out_of(&place);
            self.facts.shift(&place, n);
            return;
        }
        // `.len = .len - 1`, where it's known not to wrap: moved down by 1.
        if let Some(place) = self.place_of(target)
            && self.is_integer(value)
            && let Some(n) = self.taken(value, &place)
            && self.facts.holds(&Cond::compare(
                &Value::place(place.clone()),
                Compare::GreaterOrEqual,
                &Value::number(n),
            ))
        {
            self.forget_worked_out_of(&place);
            self.facts.shift(&place, -n);
            return;
        }
        self.keep_through(target, value);
        self.changed(target);
        // `kept = Alloc::with_capacity(1)`: what `with_capacity` says of what it makes.
        if let Some(Place::Path { root, path }) = self.place_of(target) {
            self.learn_made(root, path, value);
        }
        // `slot = (slot + 1) % capacity`: below `capacity`. `slot = (slot + 1) & mask`: at
        // most `mask`.
        if let Some(place) = self.place_of(target)
            && let Expr::Binary {
                op: BinOp::Modulo | BinOp::BitAnd,
                rhs,
                ..
            } = self.ast.exprs[value]
            && !self.reads_place(rhs, &place)
        {
            self.learn_remainder(place, value);
        }
        // `i = n`, `.len = 0`: it's `n` from here, if `n` isn't it itself.
        if let Some(place) = self.place_of(target)
            && self.is_integer(value)
            && !self.reads_place(value, &place)
            && let Some(known) = self.known_value(value)
        {
            let at = Value::place(place);
            self.facts
                .assume(&Cond::compare(&at, Compare::Equal, &known));
        }
    }

    /// Before `target = value` forgets what's known of `target`: what `value`, a place, is
    /// known to be at most and least of every other place, said of it directly. `hi = mid`,
    /// with `mid <= hi - 1` and `hi <= xs.len`, keeps `mid < xs.len`.
    fn keep_through(&mut self, target: Id<Expr>, value: Id<Expr>) {
        let Some(changed) = self.place_of(target) else {
            return;
        };
        if !self.is_integer(value) {
            return;
        }
        let Some(Value { term: Term::Place(of), minus: Term::Zero, .. }) = self.known_value(value) else {
            return;
        };
        if of.within(&changed) || changed.within(&of) {
            return;
        }
        let at = Term::Place(of.clone());
        let mut kept = Vec::new();
        let others = (self.facts.places().into_iter())
            .filter(|place| *place != of && !place.within(&changed))
            .map(Term::Place)
            .chain([Term::Zero]);
        for other in others {
            if let Some(d) = self.facts.bound(&at, &other) {
                kept.push(Cond::Le(at.clone(), other.clone(), d));
            }
            if let Some(d) = self.facts.bound(&other, &at) {
                kept.push(Cond::Le(other, at.clone(), d));
            }
        }
        kept.iter().for_each(|cond| self.facts.assume(cond));
    }

    /// Whether `call` is of the standard library's `assert`, which stops the program where
    /// what it's given is false.
    fn is_assert(&self, call: Id<Expr>) -> bool {
        let Some(def) = self.typed.callee(call, self.names) else {
            return false;
        };
        let def = self.names.def(def);
        &*def.name == "assert"
            && matches!(def.kind, som_resolve::DefKind::Func(_))
            && som_lang::is_std_module(&self.ast.modules[def.module].name)
    }

    /// An assignment's target: what's evaluated to find where it goes, `i` in `xs[i] = v`.
    fn target(&mut self, target: Id<Expr>) {
        match &self.ast.exprs[target] {
            Expr::Var(_) => {}
            Expr::Field { object, .. } | Expr::Deref(object) => self.target(*object),
            Expr::Index { object, index } => {
                self.target(*object);
                self.expr(*index);
                self.check_index(target, *object, *index, false);
            }
            _ => self.expr(target),
        }
    }

    /// A fix putting the statement being gone through inside `if check { … }`: with the
    /// rest of its block, for a `let`, whose variable that uses. Not for a `return`, after
    /// which the function would need another, nor a `let` in a block ending in a value.
    pub(crate) fn check_fix(&self, check: &str, title: Message) -> Option<Fix> {
        let (stmt, rest, tail) = match self.within.last()? {
            Within::Stmt { stmt, rest, tail } => (*stmt, rest, *tail),
            // `Some(r) => xs[r] = 1,`: `Some(r) => { if r < xs.len { xs[r] = 1 } },`.
            Within::Value { body, unit: true } => {
                let span = self.ast.exprs.span(*body).clone();
                let wrapped = format!("{{ if {check} {{ {} }} }}", span.get_text());
                return Some(Fix::replace(title, span, wrapped));
            }
            Within::Value { unit: false, .. } => return None,
        };
        let last = match self.ast.stmts[stmt] {
            Stmt::Expr(_) => stmt,
            Stmt::Let { .. } if !tail => *rest.last().unwrap_or(&stmt),
            _ => return None,
        };
        let first = self.ast.stmts.span(stmt);
        let end = self.ast.stmts.span(last);
        let mut end_offset = end.start_offset + end.length;
        // With the last one's `;`, which goes inside.
        if first.source.content()[end_offset..].starts_with(';') {
            end_offset += 1;
        }
        let span = Span::from_range(first.start_offset..end_offset, first.source.clone());
        let indent = " ".repeat(span.start.col.saturating_sub(1));
        let text = span.get_text();
        let body: Vec<String> = (text.lines().enumerate())
            .map(|(i, line)| match i {
                0 => format!("{indent}    {line}"),
                _ if line.is_empty() => String::new(),
                _ => format!("    {line}"),
            })
            .collect();
        let wrapped = format!("if {check} {{\n{}\n{indent}}}", body.join("\n"));
        Some(Fix::replace(title, span, wrapped))
    }
}
