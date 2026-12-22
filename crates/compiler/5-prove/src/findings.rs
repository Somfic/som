//! What's found besides what's wrong: code that very likely doesn't do what it reads like (an
//! operation that always stops the program, a shift that moves every bit out, a range with
//! nothing in it, a `@require` or `@contract` that never holds), and code that could say the
//! same more simply (a `@require` or `@contract` that always holds, an `else` that never runs,
//! a `get` whose index is always inside). What's worked out with what's known is only found
//! if it's so every time it's gone through, and never from code that can't run.

use som_ast::{BinOp, Child, Expr, Func, Id, Overflow, Pattern, Stmt, Struct};
use som_base::message::code;
use som_base::{Fix, Span, msg};
use som_lang::{LangStruct, LangTrait};
use som_resolve::DefKind;
use som_typeck::{ArrayMethod, Ty};

use crate::facts::{Compare, Cond, Value};
use crate::values::arithmetic_range;
use crate::{Place, Prover, as_is};

/// Something found in a program that isn't wrong.
#[derive(Debug, Clone)]
pub enum Found {
    /// `x + 1` where `x` is always the most its type holds: wherever it's worked out, it
    /// goes past an end of its type, and the program stops.
    AlwaysStops {
        span: Span,
        /// The operator, `+`, and the type: `u8`.
        op: String,
        ty: String,
        /// The least and most it would be, if what's known says: past what `ty` holds.
        range: Option<(i128, i128)>,
    },
    /// `x << k` where `k` is always at least the type's width: every bit is moved out.
    ShiftedOut {
        span: Span,
        op: String,
        ty: String,
        bits: u32,
    },
    /// `x as u8` where `x` is always more than a `u8` holds, or less: only the low bits are kept.
    LossyCast {
        span: Span,
        from: String,
        to: String,
        /// The least and most `x` is.
        range: (i128, i128),
    },
    /// `for i in n..0` of an `n` never below 0: the loop never runs.
    EmptyRange {
        span: Span,
        start: String,
        end: String,
    },
    /// A `@require` or `@contract` that can never hold, from types or what's said before it.
    NeverHolds { span: Span, of: Attribute },
    /// A `@require` or `@contract` that always holds, from types or what's said before it:
    /// it says nothing. The fix removes its line.
    AlwaysHolds {
        span: Span,
        of: Attribute,
        fix: Option<Fix>,
    },
    /// `x else y` where `x` always holds a value, inside `if x { … }`; or a call of a function
    /// giving a `T!` that never fails. The span is ` else y`.
    NeedlessElse {
        span: Span,
        /// What's before the `else`, as written.
        value: String,
        /// The function that never fails, for a `T!`.
        never_fails: Option<String>,
        fix: Option<Fix>,
    },
    /// `xs.get(i) else …` where `i` is always inside `xs`: `xs[i]`.
    GetInRange { span: Span, get: String, fix: Fix },
    /// `x.max(1)` where `x` is always at least 1, `x.min(n)` where it's always at most `n`,
    /// `x.clamp(a, b)` where it's always from `a` to `b`: the call changes nothing. The span is
    /// `.max(1)`.
    NeedlessBound { span: Span, call: String, fix: Fix },
    /// `xs.clamped(i)` where `i` is always inside `xs`: `xs.get(i)`, which reads it without
    /// the clamp. The span is `clamped`.
    NeedlessClamp { span: Span, call: String, fix: Fix },
    /// A `match` arm for a number or `true` or `false` that what's known of the matched value
    /// rules out: `9 =>` where it's always below 4. The span is its pattern.
    NeverTaken {
        span: Span,
        pattern: String,
        fix: Option<Fix>,
    },
    /// `loop { … }`, or `while x < 3 { … }` of an `x` that's below 3 and that nothing in it
    /// changes: nothing in it leaves the loop, calls a function or changes what it's
    /// decided by. The span is `loop` or the `while` and its condition.
    NeverEnds {
        span: Span,
        /// The `while`'s condition.
        condition: Option<String>,
    },
    /// `f()?` where `f` never fails: there's nothing to pass on. The span is the `?`.
    NeedlessTry { span: Span, func: String },
    /// `a +% b` or `a -| b` where the plain `a + b` never goes past an end of its type: the
    /// same, with the stop for a mistake. The span is the operator.
    NeedlessWrap {
        span: Span,
        op: String,
        plain: String,
        saturates: bool,
        fix: Fix,
    },
}

/// What a `@require` or `@contract` is of.
#[derive(Debug, Clone, PartialEq)]
pub enum Attribute {
    /// A function's `@require`.
    Require { func: String },
    /// A function's `@contract`, of what it gives.
    Contract { func: String },
    /// A struct's `@contract`, of every one.
    StructContract { strukt: String },
}

impl Found {
    pub fn span(&self) -> &Span {
        match self {
            Found::AlwaysStops { span, .. }
            | Found::ShiftedOut { span, .. }
            | Found::LossyCast { span, .. }
            | Found::EmptyRange { span, .. }
            | Found::NeverHolds { span, .. }
            | Found::AlwaysHolds { span, .. }
            | Found::NeedlessElse { span, .. }
            | Found::GetInRange { span, .. }
            | Found::NeedlessBound { span, .. }
            | Found::NeedlessClamp { span, .. }
            | Found::NeverTaken { span, .. }
            | Found::NeverEnds { span, .. }
            | Found::NeedlessWrap { span, .. }
            | Found::NeedlessTry { span, .. } => span,
        }
    }
}

/// What's seen of something each time it's gone through: `Some(true)` while it's been so
/// every time.
fn note<K: std::hash::Hash + Eq>(seen: &mut std::collections::HashMap<K, bool>, key: K, so: bool) {
    *seen.entry(key).or_insert(true) &= so;
}

impl Prover<'_> {
    /// Whether what's found here is noted: not in a function proven with stand-ins, nor
    /// while only trying what holds each time round a loop.
    fn noting(&self) -> bool {
        !self.quiet && self.trying == 0
    }

    /// `so`, what's found with what's known here, where it says anything: not in code that
    /// can't run, where anything holds. Only worked out for what would be found.
    fn telling(&self, so: bool) -> Option<bool> {
        match so && self.facts.contradictory() {
            true => None,
            false => Some(so),
        }
    }

    /// `lhs op rhs`, `expr`, of a `+`, `-` or `*` that stops the program where it goes past
    /// an end of its type: whether it always does. Of variables only: what's of constants
    /// alone is worked out while compiling.
    pub(crate) fn note_stops(&mut self, expr: Id<Expr>, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) {
        if op.overflow() != Some(Overflow::Stop) || self.typed.operator_trait(expr).is_some() {
            return;
        }
        let Some(int) = self.int_ty(expr) else {
            return;
        };
        if !self.reads_variable(expr) || !self.noting() {
            return;
        }
        let (min, max) = (int.min(), int.max().min(i128::MAX as u128) as i128);
        let range = match (self.range_of(lhs), self.range_of(rhs)) {
            (Some(a), Some(b)) => arithmetic_range(op.plain(), a, b),
            _ => None,
        };
        let past = range.is_some_and(|(least, most)| most < min || least > max);
        // `a - b` of unsigned numbers where `a` is always below `b`.
        let below = !past
            && op == BinOp::Subtract
            && !int.is_signed()
            && match (self.known_value(lhs), self.known_value(rhs)) {
                (Some(a), Some(b)) => self.facts.holds(&Cond::compare(&a, Compare::Less, &b)),
                _ => false,
            };
        let Some(stops) = self.telling(past || below) else {
            return;
        };
        note(&mut self.stops, expr, stops);
        if past {
            self.stop_ranges.insert(expr, range);
        }
    }

    /// `lhs << rhs` or `lhs >> rhs`, `expr`: whether it always moves every bit out, by at
    /// least its type's width.
    pub(crate) fn note_shift(&mut self, expr: Id<Expr>, op: BinOp, rhs: Id<Expr>) {
        if !matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight)
            || self.typed.operator_trait(expr).is_some()
        {
            return;
        }
        let Some(int) = self.int_ty(expr) else {
            return;
        };
        if !self.reads_variable(expr) || !self.noting() {
            return;
        }
        let out = self
            .range_of(rhs)
            .is_some_and(|(least, _)| least >= int.bits() as i128);
        if let Some(out) = self.telling(out) {
            note(&mut self.shifted_out, expr, out);
        }
    }

    /// `value as T`, `expr`, of integers: whether `value` is always more than `T` holds, or
    /// less, so that only its low bits are kept. Not below 0 into an unsigned type: `-1 as u32`
    /// is how all ones are written.
    pub(crate) fn note_cast(&mut self, expr: Id<Expr>, value: Id<Expr>) {
        if !self.noting() || !self.reads_variable(value) {
            return;
        }
        let (Some(to), Some(_)) = (self.int_ty(expr), self.int_ty(value)) else {
            return;
        };
        if self.typed.operator_trait(expr).is_some() {
            return;
        }
        let range = self.range_of(value);
        let lost = range.is_some_and(|(least, most)| {
            let above = i128::try_from(to.max()).is_ok_and(|max| least > max);
            above || (to.is_signed() && most < to.min())
        });
        if let Some(lost) = self.telling(lost) {
            note(&mut self.lossy_casts, expr, lost);
            if let Some((least, most)) = range {
                let hull = self.cast_ranges.entry(expr).or_insert((least, most));
                *hull = (hull.0.min(least), hull.1.max(most));
            }
        }
    }

    /// `for … in iterable`, `stmt`: whether its range is always empty. Of a variable, `n..0`;
    /// or numbers written out going down, `10..0`.
    pub(crate) fn note_empty_range(&mut self, stmt: Id<Stmt>, iterable: Id<Expr>) {
        let Expr::Range {
            start,
            end: Some(end),
            inclusive,
        } = self.ast.exprs[iterable]
        else {
            return;
        };
        let reads = start.is_some_and(|s| self.reads_variable(s)) || self.reads_variable(end);
        let written = start.is_some_and(|s| matches!(self.ast.exprs[s], Expr::Int(_)))
            && matches!(self.ast.exprs[end], Expr::Int(_));
        if !(reads || written) || !self.is_integer(end) || !self.noting() {
            return;
        }
        let from = match start {
            Some(start) => self.known_value(start),
            None => Some(Value::number(0)),
        };
        let below = if inclusive {
            Compare::LessOrEqual
        } else {
            Compare::Less
        };
        let empty = match (from, self.known_value(end)) {
            // `0..0` written out is empty on purpose.
            (Some(a), Some(b)) if written => {
                self.facts.holds(&Cond::compare(&a, Compare::Greater, &b))
            }
            (Some(a), Some(b)) => self.facts.refuted(&Cond::compare(&a, below, &b)),
            _ => false,
        };
        // From what each can be: `a..b` of an `a` at least 10 and a `b` at most 5.
        let empty = empty
            || (!written
                && match (
                    start.map_or(Some((0, 0)), |s| self.range_of(s)),
                    self.range_of(end),
                ) {
                    (Some((least, _)), Some((_, most))) => match inclusive {
                        true => least > most,
                        false => least >= most,
                    },
                    _ => false,
                });
        if let Some(empty) = self.telling(empty) {
            note(&mut self.empty_ranges, stmt, empty);
        }
    }

    /// `optional else fallback`, `id`: an `else` that never runs, and a `get` that always has
    /// a value.
    pub(crate) fn note_fallback(&mut self, id: Id<Expr>, optional: Id<Expr>) {
        if self.quiet || self.trying > 0 {
            return;
        }
        if self.typed.is_narrowed_fallback(id) {
            self.needless_elses.insert(id, None);
            return;
        }
        if let Some(func) = self.never_fails(optional) {
            self.needless_elses.insert(id, Some(func));
            return;
        }
        if let Some(inside) = self
            .get_inside(optional)
            .and_then(|inside| self.telling(inside))
        {
            note(&mut self.gets, id, inside);
        }
    }

    /// `lhs op rhs`, `expr`, of a wrapping or saturating `+`, `-` or `*`: whether the plain
    /// operator fits, so that going past an end of the type isn't something this does.
    pub(crate) fn note_wrapping(&mut self, expr: Id<Expr>, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) {
        if !matches!(op.overflow(), Some(Overflow::Wrap | Overflow::Saturate))
            || self.typed.operator_trait(expr).is_some()
            || !self.noting()
        {
            return;
        }
        let Some(int) = self.int_ty(expr) else {
            return;
        };
        let fits = self.fits(int, op.plain(), lhs, rhs);
        if let Some(fits) = self.telling(fits) {
            note(&mut self.wraps_kept, expr, fits);
        }
    }

    /// The loop `stmt`, `while condition { body }` or `loop { body }`: whether nothing in it
    /// can leave it, or change what its condition reads, or run anything else, and the
    /// condition holds as it's entered: it never ends.
    pub(crate) fn note_endless(
        &mut self,
        stmt: Id<Stmt>,
        condition: Option<Id<Expr>>,
        body: &[Id<Stmt>],
        runs: bool,
    ) {
        if !self.noting() {
            return;
        }
        let mut reads = Vec::new();
        let ends_never = runs
            && condition.is_none_or(|c| self.reads_locals(c, &mut reads))
            && body.iter().all(|&s| self.stays_in(Child::Stmt(s), &reads));
        if let Some(ends_never) = self.telling(ends_never) {
            note(&mut self.endless, stmt, ends_never);
        }
    }

    /// Whether `expr` is worked out from numbers and local variables alone, which are put in
    /// `reads`.
    fn reads_locals(&self, expr: Id<Expr>, reads: &mut Vec<som_resolve::DefId>) -> bool {
        match self.ast.exprs[expr] {
            Expr::Int(_) | Expr::Bool(_) | Expr::Float(_) => true,
            Expr::Var(_) => match self.names.expr(expr) {
                Some(def)
                    if matches!(
                        self.names.def(def).kind,
                        DefKind::Local(_) | DefKind::Param { .. }
                    ) =>
                {
                    reads.push(def);
                    true
                }
                _ => false,
            },
            Expr::Field { object, .. } => self.reads_locals(object, reads),
            Expr::Not(inner) | Expr::Neg(inner) => self.reads_locals(inner, reads),
            Expr::Cast { value, .. } => self.reads_locals(value, reads),
            Expr::Binary { lhs, rhs, .. } => {
                self.reads_locals(lhs, reads) && self.reads_locals(rhs, reads)
            }
            _ => false,
        }
    }

    /// Whether what's at `child` keeps the loop going and leaves it all as it is: no way
    /// out, no call, and no write to a variable in `reads`.
    fn stays_in(&self, child: Child, reads: &[som_resolve::DefId]) -> bool {
        let mut stays = true;
        match child {
            Child::Stmt(stmt) => match self.ast.stmts[stmt] {
                Stmt::Let { .. }
                | Stmt::Expr(_)
                | Stmt::If { .. }
                | Stmt::Loop { .. }
                | Stmt::While { .. }
                | Stmt::For { .. }
                | Stmt::Continue(_) => self.ast.stmts[stmt]
                    .for_each_child(|c| stays &= self.stays_in(c, reads)),
                _ => return false,
            },
            Child::Expr(expr) => match self.ast.exprs[expr] {
                Expr::Int(_)
                | Expr::Float(_)
                | Expr::Bool(_)
                | Expr::Char(_)
                | Expr::Str(_)
                | Expr::Var(_)
                | Expr::Binary { .. }
                | Expr::Not(_)
                | Expr::Neg(_)
                | Expr::BitNot(_)
                | Expr::Cast { .. }
                | Expr::Field { .. }
                | Expr::Index { .. }
                | Expr::Array(_)
                | Expr::Range { .. }
                | Expr::Conditional { .. }
                | Expr::Block { .. } => {
                    self.ast.exprs[expr].for_each_child(|c| stays &= self.stays_in(c, reads))
                }
                Expr::Assign { target, value } => {
                    stays = self.written_root(target, reads)
                        && self.stays_in(Child::Expr(value), reads)
                        && self.stays_in(Child::Expr(target), reads);
                }
                _ => return false,
            },
        }
        stays
    }

    /// Whether `target`, written, is a place of a variable other than those in `reads`.
    fn written_root(&self, target: Id<Expr>, reads: &[som_resolve::DefId]) -> bool {
        match self.ast.exprs[target] {
            Expr::Var(_) => self.names.expr(target).is_some_and(|d| !reads.contains(&d)),
            Expr::Field { object, .. } | Expr::Index { object, .. } => {
                self.written_root(object, reads)
            }
            _ => false,
        }
    }

    /// The arms of `match scrutinee { … }`, `id`, with a number or `true` or `false` for a
    /// pattern: whether what's known of the scrutinee rules each out.
    pub(crate) fn note_arms(&mut self, id: Id<Expr>, scrutinee: Id<Expr>, arms: &[som_ast::Arm]) {
        if !self.noting() {
            return;
        }
        for (at, arm) in arms.iter().enumerate() {
            let ruled_out = match self.ast.patterns[arm.pattern] {
                Pattern::Int(n) if self.is_integer(scrutinee) => {
                    match self.value_of(scrutinee, &as_is) {
                        Some((value, needs)) => {
                            self.facts.holds(&Cond::All(needs))
                                && self.facts.refuted(&Cond::compare(
                                    &value,
                                    Compare::Equal,
                                    &Value::number(n),
                                ))
                        }
                        None => false,
                    }
                }
                Pattern::Bool(truth)
                    if matches!(self.typed.ty(self.typed.expr(scrutinee)), Ty::Bool) =>
                {
                    let cond = self.cond(scrutinee, truth, &as_is);
                    self.facts.refuted(&cond)
                }
                _ => continue,
            };
            if let Some(ruled_out) = self.telling(ruled_out) {
                note(&mut self.arms_never, (id, at), ruled_out);
            }
        }
    }

    /// `xs.clamped(i)`, `call`: whether `i` is known to be inside `xs`, so that the `get` of
    /// the same `impl` has its `@require` met.
    pub(crate) fn note_clamped(&mut self, call: Id<Expr>) {
        if !self.noting() {
            return;
        }
        let Expr::MethodCall {
            receiver,
            ref method,
            ref args,
        } = self.ast.exprs[call]
        else {
            return;
        };
        let &[index] = &args[..] else { return };
        if &*method.name != "clamped" {
            return;
        }
        let Some(block) = self.method(call).and_then(|f| self.names.impl_of(f)) else {
            return;
        };
        let Some(get) = (self.names.impls[block].methods.iter().copied())
            .find(|&m| &*self.ast.funcs[m].name.name == "get")
        else {
            return;
        };
        let inside = self
            .unproven(call, get, 1, Some(receiver), &[index])
            .is_empty();
        if let Some(inside) = self.telling(inside) {
            note(&mut self.clamps_kept, call, inside);
        }
    }

    /// `x.max(n)`, `x.min(n)` or `x.clamp(a, b)`, `call`, of integers: whether it changes
    /// nothing, from what's known here. Only where what it's given has no effect of its own,
    /// since leaving the call out leaves that out.
    pub(crate) fn note_bound(&mut self, call: Id<Expr>) {
        if !self.noting() {
            return;
        }
        let Expr::MethodCall {
            receiver,
            ref method,
            ref args,
        } = self.ast.exprs[call]
        else {
            return;
        };
        if self.int_ty(receiver).is_none() || !args.iter().all(|&a| self.plain_number(a)) {
            return;
        }
        let args = args.clone();
        let unchanged = match (&*method.name, &args[..]) {
            ("abs", []) => !self.is_unsigned(receiver) && self.at_least(receiver, 0, 0),
            ("max", &[n]) => self.never_below(receiver, n, 0),
            ("min", &[n]) => self.never_below(n, receiver, 0),
            ("clamp", &[low, high]) => {
                self.never_below(receiver, low, 0) && self.never_below(high, receiver, 0)
            }
            _ => return,
        };
        if let Some(unchanged) = self.telling(unchanged) {
            note(&mut self.bounds_kept, call, unchanged);
        }
    }

    /// `x % n` of an unsigned `x` always below `n`, and `x & mask` of an unsigned `x` always
    /// inside a `mask` of ones from the lowest bit: either gives `x` itself.
    pub(crate) fn note_operator(&mut self, expr: Id<Expr>, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) {
        if !self.noting()
            || self.typed.operator_trait(expr).is_some()
            || !self.is_unsigned(lhs)
            || !self.plain_number(rhs)
        {
            return;
        }
        let unchanged = match op {
            BinOp::Modulo => self.always_below(lhs, rhs),
            BinOp::BitAnd => {
                let mask = self.range_of(rhs).filter(|&(a, b)| a == b && a >= 0 && a & (a + 1) == 0);
                match (mask, self.range_of(lhs)) {
                    (Some((mask, _)), Some((least, most))) => least >= 0 && most <= mask,
                    _ => false,
                }
            }
            _ => return,
        };
        if let Some(unchanged) = self.telling(unchanged) {
            note(&mut self.bounds_kept, expr, unchanged);
        }
    }

    /// Whether `expr` is a number worked out from variables and fields alone: nothing that
    /// runs a function or changes something.
    fn plain_number(&self, expr: Id<Expr>) -> bool {
        match self.ast.exprs[expr] {
            Expr::Int(_) | Expr::Var(_) => true,
            Expr::Field { object, .. } => self.plain_number(object),
            Expr::Cast { value, .. } => self.plain_number(value),
            Expr::Binary { lhs, rhs, .. } => self.plain_number(lhs) && self.plain_number(rhs),
            _ => false,
        }
    }

    /// `call?`, `id`: noted where `call` is of a function that never fails.
    pub(crate) fn note_propagate(&mut self, id: Id<Expr>, call: Id<Expr>) {
        if self.quiet || self.trying > 0 {
            return;
        }
        if let Some(func) = self.never_fails(call) {
            self.needless_tries.insert(id, func);
        }
    }

    /// The function `call` calls, if it gives a `T!` and never fails: one of the program's own,
    /// which says nothing of what it fails with, and implements no trait's method.
    fn never_fails(&self, call: Id<Expr>) -> Option<Id<Func>> {
        let func = match self.ast.exprs[call] {
            Expr::Call { .. } => self.callee(call)?,
            Expr::MethodCall { .. } => self.method(call)?,
            _ => return None,
        };
        let outcome = self.names.lang_struct(LangStruct::Outcome)?;
        if !matches!(*self.typed.ty(self.typed.expr(call)), Ty::Struct(def, _) if def == outcome) {
            return None;
        }
        let own = !self
            .ast
            .is_precompiled(self.names.def(self.names.func(func)).module);
        let declared = &self.ast.funcs[func];
        if !own
            || declared.in_trait
            || declared.body.is_none()
            || self.trait_declaration(func).is_some()
            || self.typed.failures.declared.contains_key(&func)
        {
            return None;
        }
        let set = self.typed.failures.sets.get(&func)?;
        (set.kinds.is_empty() && !set.anything).then_some(func)
    }

    /// Of `xs.get(i)`, `get` of an array, a slice or what implements `Index`: whether `i` is
    /// known to be inside `xs`. `None` for anything else.
    fn get_inside(&mut self, optional: Id<Expr>) -> Option<bool> {
        let Expr::MethodCall {
            receiver, ref args, ..
        } = self.ast.exprs[optional]
        else {
            return None;
        };
        let &[index] = &args[..] else {
            return None;
        };
        if let Some(method) = self.typed.array_method(optional) {
            if !matches!(
                method,
                ArrayMethod::Get | ArrayMethod::GetRef | ArrayMethod::GetMut
            ) {
                return None;
            }
            let len = self.len_of(receiver)?;
            return Some(self.inside_len(index, &len));
        }
        let at = self.index_at(optional)?;
        Some(
            self.unproven(optional, at, 1, Some(receiver), &[index])
                .is_empty(),
        )
    }

    /// Of a call of `Index`'s `get` or `IndexMut`'s `get_mut`: the trait's `at` or `at_mut`,
    /// whose `@require` `xs[i]` has to keep.
    fn index_at(&self, call: Id<Expr>) -> Option<Id<Func>> {
        let func = self.method(call)?;
        let declared = self.trait_declaration(func).unwrap_or(func);
        let name = &*self.ast.funcs[declared].name.name;
        let (lang, at) = match name {
            "get" => (LangTrait::Index, "at"),
            "get_mut" => (LangTrait::IndexMut, "at_mut"),
            _ => return None,
        };
        let DefKind::Trait(t) = self.names.def(self.names.lang(lang)?).kind else {
            return None;
        };
        let methods = &self.ast.traits[t].methods;
        if !methods.contains(&declared) {
            return None;
        }
        (methods.iter().copied()).find(|&m| &*self.ast.funcs[m].name.name == at)
    }

    /// Function `func`'s own `@require`s and `@contract`s, each with what its types and the ones
    /// before it say: one that always holds says nothing, and one that never does means it
    /// can't be called.
    pub(crate) fn judge_func_attributes(&mut self, func: Id<Func>) {
        let ast = self.ast;
        let declared = &ast.funcs[func];
        if (declared.requires.is_empty() && declared.ensures.is_empty())
            || self.trait_declaration(func).is_some()
        {
            return;
        }
        let name = declared.name.name.to_string();
        self.facts = crate::facts::Facts::default();
        self.place_ints.clear();
        self.impl_block = self.names.impl_of(func);
        self.proving = Some(func);
        self.assume_invariants(func);
        for clause in &declared.requires {
            let of = Attribute::Require { func: name.clone() };
            let cond = self.cond(clause.condition, true, &as_is);
            self.judge_attribute(clause.condition, &cond, of, true);
            self.facts.assume(&cond);
        }
        for clause in &declared.ensures {
            let of = Attribute::Contract { func: name.clone() };
            let cond = self.cond(clause.condition, true, &as_is);
            // One that never holds is wrong wherever it gives a value, which is said there.
            self.judge_attribute(clause.condition, &cond, of, false);
            self.facts.assume(&cond);
        }
    }

    /// Struct `strukt`'s `@contract`s, each with what its fields' types and the ones before it
    /// say.
    pub(crate) fn judge_struct_contracts(&mut self, strukt: Id<Struct>) {
        let owner = self.names.strukt(strukt);
        let name = self.ast.structs[strukt].name.name.to_string();
        let contracts = self.contracts_of(owner);
        let Some(&this) = contracts
            .first()
            .and_then(|&c| self.names.params(c).first())
        else {
            return;
        };
        self.facts = crate::facts::Facts::default();
        self.place_ints.clear();
        self.proving = None;
        for contract in contracts {
            self.impl_block = self.names.impl_of(contract);
            let Some(body) = self.ast.funcs[contract].body else {
                continue;
            };
            let base = Value::place(Place::var(this));
            let Some(cond) = self.invariant_at(contract, base) else {
                continue;
            };
            let of = Attribute::StructContract {
                strukt: name.clone(),
            };
            self.judge_attribute(body, &cond, of, true);
            self.facts.assume(&cond);
        }
    }

    /// Notes what `cond`, `condition` of a `@require` or `@contract`, is with what's known: if
    /// it never holds only where `never` is worth saying.
    fn judge_attribute(
        &mut self,
        condition: Id<Expr>,
        cond: &Cond<Place>,
        of: Attribute,
        never: bool,
    ) {
        if self.facts.contradictory() || !self.reads_variable(condition) {
            return;
        }
        let span = self.ast.exprs.span(condition).clone();
        if self.facts.holds(cond) && !self.facts.refuted(cond) {
            let fix = attribute_line(&span).map(|line| {
                let text = line.get_text().trim().to_string();
                Fix::replace(msg!["remove ", code(text)], line, "")
            });
            self.found.push(Found::AlwaysHolds { span, of, fix });
        } else if never && self.facts.refuted(cond) {
            self.found.push(Found::NeverHolds { span, of });
        }
    }

    /// What's found, once everything's been gone through.
    pub(crate) fn findings(&mut self) -> Vec<Found> {
        let mut found = std::mem::take(&mut self.found);
        let text = |p: &Self, e: Id<Expr>| p.ast.exprs.span(e).get_text().to_string();
        for (&expr, _) in self.stops.iter().filter(|&(_, &so)| so) {
            let Expr::Binary { op, .. } = self.ast.exprs[expr] else {
                continue;
            };
            found.push(Found::AlwaysStops {
                span: self.ast.exprs.span(expr).clone(),
                op: op.symbol().to_string(),
                ty: self
                    .int_ty(expr)
                    .map_or(String::new(), |int| int.name().to_string()),
                range: self.stop_ranges.get(&expr).copied().flatten(),
            });
        }
        for (&expr, _) in self.shifted_out.iter().filter(|&(_, &so)| so) {
            let (Expr::Binary { op, .. }, Some(int)) = (&self.ast.exprs[expr], self.int_ty(expr))
            else {
                continue;
            };
            found.push(Found::ShiftedOut {
                span: self.ast.exprs.span(expr).clone(),
                op: op.symbol().to_string(),
                ty: int.name().to_string(),
                bits: int.bits(),
            });
        }
        for (&expr, _) in self.lossy_casts.iter().filter(|&(_, &so)| so) {
            let (Expr::Cast { value, .. }, Some(to), Some(range)) = (
                &self.ast.exprs[expr],
                self.int_ty(expr),
                self.cast_ranges.get(&expr).copied(),
            ) else {
                continue;
            };
            found.push(Found::LossyCast {
                span: self.ast.exprs.span(expr).clone(),
                from: text(self, *value),
                to: to.name().to_string(),
                range,
            });
        }
        for (&stmt, _) in self.empty_ranges.iter().filter(|&(_, &so)| so) {
            let som_ast::Stmt::For { iterable, .. } = self.ast.stmts[stmt] else {
                continue;
            };
            let Expr::Range {
                start,
                end: Some(end),
                ..
            } = self.ast.exprs[iterable]
            else {
                continue;
            };
            found.push(Found::EmptyRange {
                span: self.ast.exprs.span(iterable).clone(),
                start: start.map_or("0".to_string(), |s| text(self, s)),
                end: text(self, end),
            });
        }
        for (&id, &never_fails) in &self.needless_elses {
            let Expr::Fallback { optional, .. } = self.ast.exprs[id] else {
                continue;
            };
            let (whole, value) = (self.ast.exprs.span(id), self.ast.exprs.span(optional));
            let after = value.start_offset + value.length;
            let removed = Span::from_range(
                after..whole.start_offset + whole.length,
                whole.source.clone(),
            );
            let shown = removed.get_text().trim_start().len();
            let span = Span::from_range(
                whole.start_offset + whole.length - shown..whole.start_offset + whole.length,
                whole.source.clone(),
            );
            // A `T!` without its `else` is still a `T!`: nothing to write instead.
            let fix = never_fails.is_none().then(|| {
                Fix::replace(
                    msg!["remove ", code(span.get_text().to_string())],
                    removed,
                    "",
                )
            });
            found.push(Found::NeedlessElse {
                span,
                value: value.get_text().to_string(),
                never_fails: never_fails.map(|f| self.ast.funcs[f].name.name.to_string()),
                fix,
            });
        }
        for (&id, _) in self.gets.iter().filter(|&(_, &so)| so) {
            let Expr::Fallback { optional, .. } = self.ast.exprs[id] else {
                continue;
            };
            let Expr::MethodCall {
                receiver, ref args, ..
            } = self.ast.exprs[optional]
            else {
                continue;
            };
            // `c.get(i)` of a `C: Index`: `c[i]` isn't read through a bound, only through an
            // `impl`, so there's nothing shorter to write.
            let mut of = self.typed.expr(receiver);
            if let Ty::Ref { to, .. } = *self.typed.ty(of) {
                of = to;
            }
            if matches!(self.typed.ty(of), Ty::Param(_)) {
                continue;
            }
            // What `get` gives: a copy, or `&` or `&mut` of the element.
            let lent = match *self.typed.ty(self.typed.expr(id)) {
                Ty::Ref { mutable: true, .. } => "&mut ",
                Ty::Ref { .. } => "&",
                _ => "",
            };
            // `.get(i)`'s `self` is nothing: `.[i]`.
            let object = match self.ast.receiver_text(receiver) {
                object if object.is_empty() => ".".to_string(),
                object => object,
            };
            let indexed = format!("{object}[{}]", text(self, args[0]));
            let span = self.ast.exprs.span(id).clone();
            // `*(xs.get(i) else …)`: `xs[i]`, rather than `*(&xs[i])`.
            let (replaced, index) = match deref_around(&span) {
                Some(around) if !lent.is_empty() => (around, indexed),
                _ => (span.clone(), format!("{lent}{indexed}")),
            };
            found.push(Found::GetInRange {
                get: text(self, optional),
                fix: Fix::replace(msg!["write ", code(index.clone())], replaced, index),
                span,
            });
        }
        for (&id, _) in self.bounds_kept.iter().filter(|&(_, &so)| so) {
            let whole = self.ast.exprs.span(id);
            let end = whole.start_offset + whole.length;
            let dot = match self.ast.exprs[id] {
                // From the `.` before the method's name: `.max(1)`.
                Expr::MethodCall { ref method, .. } => {
                    let before = &whole.source.content()[..method.span.start_offset];
                    let Some(dot) = before.trim_end().strip_suffix('.').map(str::len) else {
                        continue;
                    };
                    dot
                }
                // From the end of the left side, with its parentheses: ` % n`.
                Expr::Binary { lhs, .. } => {
                    let left = self.ast.exprs.span(lhs);
                    let grouped = (self.ast.parens.get(&lhs))
                        .and_then(|groups| groups.last())
                        .map_or(0, |g| g.start_offset + g.length);
                    (left.start_offset + left.length).max(grouped)
                }
                _ => continue,
            };
            let span = Span::from_range(dot..end, whole.source.clone());
            found.push(Found::NeedlessBound {
                call: span.get_text().to_string(),
                fix: Fix::replace(
                    msg!["remove ", code(span.get_text().to_string())],
                    span.clone(),
                    "",
                ),
                span,
            });
        }
        for (&id, &func) in &self.needless_tries {
            let Expr::Propagate(inner) = self.ast.exprs[id] else {
                continue;
            };
            let (whole, call) = (self.ast.exprs.span(id), self.ast.exprs.span(inner));
            let from = call.start_offset + call.length;
            let mark = whole.start_offset + whole.length;
            found.push(Found::NeedlessTry {
                span: Span::from_range(
                    from + (whole.source.content()[from..mark].len()
                        - whole.source.content()[from..mark].trim_start().len())..mark,
                    whole.source.clone(),
                ),
                func: self.ast.funcs[func].name.name.to_string(),
            });
        }
        for (&id, _) in self.wraps_kept.iter().filter(|&(_, &so)| so) {
            let Expr::Binary { op, lhs, rhs } = self.ast.exprs[id] else {
                continue;
            };
            // The operator is written between the two sides.
            let (left, right) = (self.ast.exprs.span(lhs), self.ast.exprs.span(rhs));
            let from = left.start_offset + left.length;
            let to = right.start_offset.max(from);
            let between = &left.source.content()[from..to];
            let Some(at) = between.find(op.symbol()) else {
                continue;
            };
            let span = Span::from_range(
                from + at..from + at + op.symbol().len(),
                left.source.clone(),
            );
            let plain = op.plain().symbol();
            found.push(Found::NeedlessWrap {
                op: op.symbol().to_string(),
                plain: plain.to_string(),
                fix: Fix::replace(msg!["write ", code(plain.to_string())], span.clone(), plain),
                saturates: op.overflow() == Some(Overflow::Saturate),
                span,
            });
        }
        for (&id, _) in self.endless.iter().filter(|&(_, &so)| so) {
            let whole = self.ast.stmts.span(id);
            let (span, condition) = match self.ast.stmts[id] {
                Stmt::While { condition, .. } => {
                    let end = self.ast.exprs.span(condition);
                    let span = Span::from_range(
                        whole.start_offset..end.start_offset + end.length,
                        whole.source.clone(),
                    );
                    (span, Some(end.get_text().to_string()))
                }
                _ => (
                    Span::from_range(
                        whole.start_offset..whole.start_offset + "loop".len(),
                        whole.source.clone(),
                    ),
                    None,
                ),
            };
            found.push(Found::NeverEnds { span, condition });
        }
        for (&(id, at), _) in self.arms_never.iter().filter(|&(_, &so)| so) {
            let Expr::Match { ref arms, .. } = self.ast.exprs[id] else {
                continue;
            };
            let arm = &arms[at];
            let pattern = self.ast.patterns.span(arm.pattern).clone();
            let fix = match self.ast.patterns[arm.pattern] {
                // Another arm takes everything else, so the match stays complete.
                Pattern::Int(_)
                    if arms.iter().any(|a| {
                        matches!(
                            self.ast.patterns[a.pattern],
                            Pattern::Wildcard | Pattern::Binding { .. }
                        )
                    }) =>
                {
                    let body = self.ast.exprs.span(arm.body);
                    arm_lines(&pattern, body).map(|lines| {
                        Fix::replace(msg!["remove the arm"], lines, "")
                    })
                }
                _ => None,
            };
            found.push(Found::NeverTaken {
                pattern: pattern.get_text().to_string(),
                span: pattern,
                fix,
            });
        }
        for (&id, _) in self.clamps_kept.iter().filter(|&(_, &so)| so) {
            let Expr::MethodCall {
                receiver,
                ref method,
                ..
            } = self.ast.exprs[id]
            else {
                continue;
            };
            found.push(Found::NeedlessClamp {
                call: format!("{}.clamped", self.ast.receiver_text(receiver)),
                fix: Fix::replace(msg!["write ", code("get")], method.span.clone(), "get"),
                span: method.span.clone(),
            });
        }
        found.sort_by_key(|f| {
            (
                f.span().source.identifier().to_string(),
                f.span().start_offset,
            )
        });
        found
    }
}

/// The lines of a `match` arm, from its pattern to the end of its body, with the line break:
/// what removing it removes. `None` where something else shares a line.
fn arm_lines(pattern: &Span, body: &Span) -> Option<Span> {
    let text = pattern.source.content();
    let start = text[..pattern.start_offset].rfind('\n').map_or(0, |n| n + 1);
    if !text[start..pattern.start_offset].trim().is_empty() {
        return None;
    }
    let after = body.start_offset + body.length;
    let end = text[after..].find('\n').map_or(text.len(), |n| after + n + 1);
    if !text[after..end].trim().is_empty() {
        return None;
    }
    Some(Span::from_range(start..end, pattern.source.clone()))
}

/// `*(…)` around what's at `span`, written so: the whole of it. Not `a *(…)`, a product.
fn deref_around(span: &Span) -> Option<Span> {
    let text = span.source.content();
    let end = span.start_offset + span.length;
    let before = text[..span.start_offset]
        .trim_end()
        .strip_suffix('(')?
        .trim_end()
        .strip_suffix('*')?;
    let word = before
        .trim_end()
        .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .unwrap_or("");
    let keyword = ["return", "in", "else", "if", "while", "match"].contains(&word);
    let operand = !keyword
        && before
            .trim_end()
            .ends_with(|c: char| c.is_alphanumeric() || "_)]\"'".contains(c));
    let after = text[end..].len() - text[end..].trim_start().len();
    if operand || !text[end + after..].starts_with(')') {
        return None;
    }
    Some(Span::from_range(
        before.len()..end + after + 1,
        span.source.clone(),
    ))
}

/// The line of the `@require` or `@contract` whose condition is at `condition`, with its line
/// break: what removing it removes. `None` where something else shares the line.
fn attribute_line(condition: &Span) -> Option<Span> {
    let text = condition.source.content();
    let start = text[..condition.start_offset]
        .rfind('\n')
        .map_or(0, |n| n + 1);
    let before = text[start..condition.start_offset].trim();
    if before != "@require" && before != "@contract" {
        return None;
    }
    let after = condition.start_offset + condition.length;
    let end = text[after..]
        .find('\n')
        .map_or(text.len(), |n| after + n + 1);
    // Only what it means may follow: `, "a position in it"`.
    let rest = text[after..end].trim();
    if !rest.is_empty() && !rest.starts_with(',') {
        return None;
    }
    Some(Span::from_range(start..end, condition.source.clone()))
}
