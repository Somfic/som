//! Expressions as what facts are made of: conditions, and integer values of places.

use som_ast::{BinOp, Expr, Id, Ident, Stmt};
use som_resolve::{DefId, DefKind};
use som_lang::BuiltinFunc;
use som_typeck::Ty;

use crate::facts::{Compare, Cond, Term, Value};
use crate::{Place, Prover, Subst, as_is};

impl Prover<'_> {
    /// What `expr` says when it's `truth`: `i < xs.len` when true, `i >= xs.len` when false.
    pub(crate) fn cond(&mut self, expr: Id<Expr>, truth: bool, subst: Subst) -> Cond<Place> {
        match self.ast.exprs[expr] {
            Expr::Bool(value) => match value == truth {
                true => Cond::always(),
                false => Cond::never(),
            },
            Expr::Not(inner) => self.cond(inner, !truth, subst),
            Expr::Binary { op, lhs, rhs } => self.binary_cond(op, lhs, rhs, truth, subst),
            // `list.is_full` of `prop is_full = .len == .capacity`: what its body says of it.
            Expr::Field { object, .. }
                if self.is_bool(expr)
                    && let Some(cond) = self.prop_cond(expr, object, truth, subst) =>
            {
                cond
            }
            Expr::Var(_) | Expr::Field { .. } if self.is_bool(expr) => {
                match self
                    .value_of(expr, subst)
                    .and_then(|(value, _)| into_place(value))
                {
                    Some(place) => Cond::Is(place, truth),
                    None => Cond::Unknown,
                }
            }
            _ => Cond::Unknown,
        }
    }

    fn binary_cond(
        &mut self,
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
        truth: bool,
        subst: Subst,
    ) -> Cond<Place> {
        let compare = match op {
            BinOp::And | BinOp::Or => {
                // `i < a.len && bump(&mut i)`: what the left said of `i` is gone by the end.
                let changed = self.changes_of(rhs);
                let left = self.cond(lhs, truth, subst);
                let left = match changed.is_empty() {
                    true => left,
                    false => left.without(&|p: &Place| {
                        changed.iter().any(|c| p.within(c) || c.within(p))
                    }),
                };
                let both = vec![left, self.cond(rhs, truth, subst)];
                // `a and b` being false is `!a or !b`.
                return match (op == BinOp::And) == truth {
                    true => Cond::All(both),
                    false => Cond::Any(both),
                };
            }
            BinOp::LessThan => Compare::Less,
            BinOp::LessThanOrEqual => Compare::LessOrEqual,
            BinOp::GreaterThan => Compare::Greater,
            BinOp::GreaterThanOrEqual => Compare::GreaterOrEqual,
            BinOp::Equals => Compare::Equal,
            BinOp::NotEquals => Compare::NotEqual,
            _ => return Cond::Unknown,
        };
        if !self.is_integer(lhs) {
            return Cond::Unknown;
        }
        let compare = if truth { compare } else { compare.opposite() };
        if let Some(cond) = self.product_cond(lhs, compare, rhs, subst) {
            return cond;
        }
        let (Some((x, x_needs)), Some((y, y_needs))) =
            (self.value_of(lhs, subst), self.value_of(rhs, subst))
        else {
            return Cond::Unknown;
        };
        let cond = Cond::compare(&x, compare, &y);
        // `xs.len - 1` is only one less than `xs.len` where it doesn't wrap.
        let needs: Vec<_> = x_needs.into_iter().chain(y_needs).collect();
        match needs.is_empty() {
            true => cond,
            false => Cond::All(needs.into_iter().chain([cond]).collect()),
        }
    }

    /// A product against 0, which no value followed is: `w * h != 0` says neither is 0, and so
    /// do `w * h > 0` and `w * h < 0`; `w * h == 0`, and `w * h <= 0` of unsigned numbers, that
    /// one of them is. None where it isn't that.
    fn product_cond(&mut self, lhs: Id<Expr>, compare: Compare, rhs: Id<Expr>, subst: Subst) -> Option<Cond<Place>> {
        let is_zero = |p: &mut Self, e: Id<Expr>| p.const_int(e) == Some(0) || matches!(p.ast.exprs[e], Expr::Int(0));
        let (product, compare) = match (is_zero(self, lhs), is_zero(self, rhs)) {
            (false, true) => (lhs, compare),
            (true, false) => (rhs, compare.flipped()),
            _ => return None,
        };
        let Expr::Binary { op: BinOp::Multiply, lhs: a, rhs: b } = self.ast.exprs[product] else {
            return None;
        };
        let unsigned = self.is_unsigned(product);
        let nonzero = match compare {
            Compare::NotEqual | Compare::Greater | Compare::Less => true,
            Compare::Equal => false,
            Compare::LessOrEqual if unsigned => false,
            _ => return None,
        };
        let factor = |p: &mut Self, e: Id<Expr>| match p.value_of(e, subst) {
            Some((value, needs)) if needs.is_empty() => {
                let c = if nonzero { Compare::NotEqual } else { Compare::Equal };
                Cond::compare(&value, c, &Value::number(0))
            }
            _ => Cond::Unknown,
        };
        let both = vec![factor(self, a), factor(self, b)];
        Some(match nonzero {
            true => Cond::All(both),
            false => Cond::Any(both),
        })
    }

    pub(crate) fn all_hold(&self, needs: &[Cond<Place>]) -> bool {
        needs.iter().all(|n| self.facts.holds(n))
    }

    /// `expr`'s value, where what it needs not to wrap around is known to hold.
    pub(crate) fn known_value(&mut self, expr: Id<Expr>) -> Option<Value<Place>> {
        let (value, needs) = self.value_of(expr, &as_is)?;
        self.all_hold(&needs).then_some(value)
    }

    /// `expr` as a value followed, if it's one: a number written out; a variable, field or
    /// property of one; an array's length; or one of those plus or minus a number. With
    /// what has to hold for it not to wrap around: `xs.len - 1` of a `usize` needs
    /// `xs.len >= 1`.
    pub(crate) fn value_of(
        &mut self,
        expr: Id<Expr>,
        subst: Subst,
    ) -> Option<(Value<Place>, Vec<Cond<Place>>)> {
        // Worked out while compiling: `3 * W + 5`.
        if let Some(n) = self.const_int(expr) {
            return Some((Value::number(n), Vec::new()));
        }
        let value = match self.ast.exprs[expr] {
            Expr::Int(n) => Value::number(n),
            Expr::Var(_) => {
                let def = self.names.expr(expr)?;
                if let Some(value) = subst(def) {
                    return Some((value, Vec::new()));
                }
                self.var_value(def)?
            }
            Expr::Field { .. } | Expr::Index { .. }
                if let Some((tuple, name)) = self.tuple_part(expr) =>
            {
                let (base, _) = self.value_of(tuple, subst)?;
                let (root, mut path) = base.into_path()?;
                path.push(name);
                Value::place(Place::Path { root, path })
            }
            Expr::Field { object, ref field } => self.field_value(expr, object, field, subst)?,
            Expr::Deref(inner) => return self.value_of(inner, subst),
            // `each .places`: the place standing for any one of them.
            Expr::Each(list) => {
                let (base, _) = self.value_of(list, subst)?;
                let (root, path) = base.into_path()?;
                Value::place(Place::Path { root, path }.elements()?)
            }
            // `&mut mem`, given to a function: what it refers to, as `mem` is read.
            Expr::Borrow { expr: inner, .. } => return self.value_of(inner, subst),
            // `width()` of `fn width() -> i32 = 60;`.
            Expr::Call { .. } if let Some(n) = self.constant_call(expr) => Value::number(n),
            // `shader::lane()` of `@contract result < GROUP`: what's said of what it gives.
            Expr::Call { .. } | Expr::MethodCall { .. } => self.call_result(expr, subst)?,
            Expr::Binary {
                op: op @ (BinOp::Add | BinOp::Subtract),
                lhs,
                rhs,
            } => return self.sum_value(expr, op, lhs, rhs, subst),
            // `n / 3` of a place `n` never below 0: a place of its own, which `3 * t` of a `t`
            // below it is below `n`.
            Expr::Binary {
                op: BinOp::Divide,
                lhs,
                rhs,
            } if self.is_unsigned(expr)
                && let Some(by) = self.const_int(rhs).filter(|&by| by >= 2)
                && let Some((Value { term: Term::Place(of), minus: Term::Zero, offset: 0 }, needs)) =
                    self.value_of(lhs, subst)
                && needs.is_empty() =>
            {
                let quotient = Place::Quotient(Box::new(of.clone()), by);
                let value = Value::place(quotient.clone());
                // Never above what it's of.
                self.facts.unsigned(quotient.clone());
                self.facts.assume(&Cond::compare(&value, Compare::LessOrEqual, &Value::place(of)));
                // And as far as what it's of goes: `height / 2` of a `height` of 64 is 32.
                if let Some((least, most)) = self.range_of(lhs)
                    && least >= 0
                {
                    let (least, most) = (Value::number(least / by), Value::number(most / by));
                    self.facts.assume(&Cond::compare(&value, Compare::GreaterOrEqual, &least));
                    self.facts.assume(&Cond::compare(&value, Compare::LessOrEqual, &most));
                }
                if let Some(int) = self.int_ty(expr) {
                    self.note_place_int(&quotient, int);
                }
                return Some((value, Vec::new()));
            }
            // `at * 2` of a place `at` never below 0: a place of its own, never below `at`, the
            // same wherever it is written again.
            Expr::Binary {
                op: BinOp::Multiply,
                lhs,
                rhs,
            } if self.is_unsigned(expr)
                && let Some((by, other)) = match (self.const_int(lhs), self.const_int(rhs)) {
                    (Some(by), None) => Some((by, rhs)),
                    (None, Some(by)) => Some((by, lhs)),
                    _ => None,
                }
                && by >= 2
                && let Some((Value { term: Term::Place(of), minus: Term::Zero, offset: 0 }, needs)) =
                    self.value_of(other, subst)
                && needs.is_empty() =>
            {
                let product = Place::Product(Box::new(of.clone()), by);
                let value = Value::place(product.clone());
                self.facts.unsigned(product.clone());
                self.facts.assume(&Cond::compare(&value, Compare::GreaterOrEqual, &Value::place(of)));
                // And as far as what it's of goes: `y * 64` of a `y` below 32 is at most 1984.
                if let Some((least, most)) = self.range_of(expr) {
                    let (least, most) = (Value::number(least), Value::number(most));
                    self.facts.assume(&Cond::compare(&value, Compare::GreaterOrEqual, &least));
                    self.facts.assume(&Cond::compare(&value, Compare::LessOrEqual, &most));
                }
                if let Some(int) = self.int_ty(expr) {
                    self.note_place_int(&product, int);
                }
                return Some((value, Vec::new()));
            }
            // `key as usize` of a `u32`: the same number, which every value of it fits.
            Expr::Cast { value, .. } if self.widens(value, expr) => {
                return self.value_of(value, subst);
            }
            _ => return None,
        };
        if value.minus == Term::Zero
            && let Term::Place(place) = &value.term
        {
            if let Some(int) = self.int_ty(expr) {
                self.note_place_int(&place.clone(), int);
            }
            if self.is_unsigned(expr) {
                self.facts.unsigned(place.clone());
            }
            // Narrow enough that knowing it says something: `u4`, `u8`, `i16`.
            if let Some((min, max)) = self.int_limits(expr)
                && max < u32::MAX as i128
            {
                self.facts.limits(place.clone(), min, max);
            }
        }
        Some((value, Vec::new()))
    }

    /// Whether casting `from` to `to`'s type keeps every value as it is: an integer to one
    /// at least as wide, of the same sign, or unsigned to a wider signed one. `usize` counts
    /// as 32 bits here, the least it can be.
    pub(crate) fn widens(&self, from: Id<Expr>, to: Id<Expr>) -> bool {
        let int = |expr| match self
            .expr_ty(expr)
            .map(|ty| self.typed.ty(self.as_int(ty)))
        {
            Some(&Ty::Int(int)) => Some(int),
            _ => None,
        };
        let (Some(from), Some(to)) = (int(from), int(to)) else {
            return false;
        };
        let least = |int: som_lang::IntTy| match int {
            som_lang::IntTy::USize | som_lang::IntTy::ISize => 32,
            _ => int.bits(),
        };
        match (from.is_signed(), to.is_signed()) {
            (a, b) if a == b => from.bits() <= least(to),
            (false, true) => from.bits() < least(to),
            _ => false,
        }
    }

    fn var_value(&mut self, def: DefId) -> Option<Value<Place>> {
        let value = match self.names.def(def).kind {
            DefKind::Local(_)
            | DefKind::Param { .. }
            | DefKind::Result(_)
            | DefKind::CalledWith { .. }
            | DefKind::ClosureParam { .. }
            | DefKind::Binding(_) => Value::place(Place::var(def)),
            // `W`, of `@const W = 60;`; or, for one whose value runs code, worked out after
            // this, a value nothing changes: what's checked of it holds.
            DefKind::Const(c) => match self.const_int(self.ast.consts[c].value) {
                Some(n) => Value::number(n),
                None => Value::place(Place::var(def)),
            },
            // `N`, proving one instance: the number it stands for there.
            DefKind::TypeParam { value: true, .. }
            | DefKind::StructParam { value: true, .. }
            | DefKind::ImplParam { value: true, .. }
                if let Some(&n) = self.bound.get(&def) =>
            {
                Value::number(n)
            }
            // `N`, of `[T; N]`.
            DefKind::TypeParam { value: true, .. }
            | DefKind::StructParam { value: true, .. }
            | DefKind::ImplParam { value: true, .. } => {
                self.facts.unsigned(Place::Len(def));
                Value::place(Place::Len(def))
            }
            _ => return None,
        };
        Some(value)
    }

    fn field_value(
        &mut self,
        expr: Id<Expr>,
        object: Id<Expr>,
        field: &Ident,
        subst: Subst,
    ) -> Option<Value<Place>> {
        let is_len = &*field.name == som_lang::LEN;
        if is_len && let Some(len) = self.array_len(object) {
            return Some(len);
        }
        if let Some(value) = self.prop_value(expr, object, subst) {
            return Some(value);
        }
        let (base, _) = self.value_of(object, subst)?;
        let (root, mut path) = base.into_path()?;
        path.push(field.name.clone());
        let place = Place::Path { root, path };
        self.learn_slots(expr, object, &place, subst);
        // A slice's length is never below 0, whatever integer type it's read as.
        if is_len {
            let mut ty = self.typed.expr(object);
            while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
                ty = to;
            }
            if matches!(self.typed.ty(ty), Ty::Slice(_) | Ty::Str) {
                self.facts.unsigned(place.clone());
            }
        }
        Some(Value::place(place))
    }

    /// `expr`, `object.slots` at `place`, of `prop slots: *[T] = p.many(n)`: it has `n` slots, each time
    /// it's read, whatever `n` was before.
    fn learn_slots(&mut self, expr: Id<Expr>, object: Id<Expr>, place: &Place, subst: Subst) {
        let Some(&DefKind::Func(prop)) = self.typed.method(expr).map(|def| &self.names.def(def).kind) else {
            return;
        };
        let (Some(body), Some(&this)) = (self.ast.funcs[prop].body, self.names.params(prop).first()) else {
            return;
        };
        if self.typed.builtin_method(body, self.names) != Some(BuiltinFunc::PointerMany) {
            return;
        }
        let Expr::MethodCall { ref args, .. } = self.ast.exprs[body] else {
            return;
        };
        let count = args[0];
        let value = match self.type_arg_number(count, this, object) {
            Some(value) => Some(value),
            None => self.value_of(object, subst).and_then(|(base, _)| {
                let through = move |def: DefId| (def == this).then(|| base.clone());
                self.value_of(count, &through).filter(|(_, needs)| needs.is_empty())
            }).map(|(value, _)| value),
        };
        let Place::Path { root, mut path } = place.clone() else {
            return;
        };
        path.push(som_lang::CAPACITY.into());
        let capacity = Place::Path { root, path };
        self.facts.forget(|p| *p == capacity);
        self.facts.unsigned(capacity.clone());
        if let Some(value) = value {
            self.facts.assume(&Cond::compare(&Value::place(capacity), Compare::Equal, &value));
        }
    }

    /// `object.name` of a property whose body is a value of what it's read on: `3` of `prop
    /// len: usize = 3`, `xs.mem.size` of `prop capacity = .mem.size`. A trait's, read in its
    /// `@require`s, is the implementation's, for the method being proven.
    fn prop_value(
        &mut self,
        expr: Id<Expr>,
        object: Id<Expr>,
        subst: Subst,
    ) -> Option<Value<Place>> {
        const DEEPEST: usize = 8;
        let DefKind::Func(mut prop) = self.names.def(self.typed.method(expr)?).kind else {
            return None;
        };
        if !self.ast.funcs[prop].prop || self.prop_depth >= DEEPEST {
            return None;
        }
        if self.ast.funcs[prop].in_trait {
            // Inside an implementation, its type's; at a call, `s.len` in `Index`'s
            // `@require`, the type of what it's read on.
            let owner = match self.impl_block {
                Some(block) => self.names.impls[block].owner?,
                None => match *self.typed.ty(self.through_ref(self.expr_ty(object)?)) {
                    Ty::Struct(owner, _) => owner,
                    _ => return None,
                },
            };
            let name = &self.ast.funcs[prop].name.name;
            let own = *self.names.props(owner, name).first()?;
            let DefKind::Func(own) = self.names.def(own).kind else {
                return None;
            };
            prop = own;
        }
        let body = self.ast.funcs[prop].body?;
        // `prop slots: *[T] = p.many(n)`: a place, whose capacity [`Self::learn_slots`] says.
        if self.typed.builtin_method(body, self.names) == Some(BuiltinFunc::PointerMany) {
            return None;
        }
        let this = *self.names.params(prop).first()?;
        // `prop len = N` of a `Synced<i32, 2048>`: the number it's made with.
        if let Some(value) = self.type_arg_number(body, this, object) {
            return Some(value);
        }
        let (base, _) = self.value_of(object, subst)?;
        let through = move |def: DefId| (def == this).then(|| base.clone());
        self.prop_depth += 1;
        let value = self.value_of(body, &through);
        self.prop_depth -= 1;
        Some(value?.0)
    }

    /// `N`, `body`, a value parameter of its `self`'s type, `this`'s: what `object`'s type has
    /// in its place, `2048` of a `Synced<i32, 2048>`, or the `N` it stands for, which a field
    /// `[T; N]` is as long as.
    fn type_arg_number(&mut self, body: Id<Expr>, this: DefId, object: Id<Expr>) -> Option<Value<Place>> {
        let Expr::Var(_) = self.ast.exprs[body] else {
            return None;
        };
        let param = self.names.expr(body)?;
        let declared = self.through_ref(self.typed.local(this));
        let Ty::Struct(owner, ref params) = *self.typed.ty(declared) else {
            return None;
        };
        let at = (params.iter()).position(|&p| matches!(*self.typed.ty(p), Ty::Param(d) if d == param))?;
        let mut given = self.through_ref(self.expr_ty(object)?);
        // `self.len` in a trait's `@require`, `self` a `Self`: the type at the call.
        if matches!(*self.typed.ty(given), Ty::Param(_))
            && let Some(receiver) = self.receiver_ty
        {
            given = self.through_ref(receiver);
        }
        // Or proving a method of the type: its own `self`'s, whose `N` its fields have too.
        if matches!(*self.typed.ty(given), Ty::Param(_))
            && let Some(func) = self.proving
            && let Some(&own) = self.names.params(func).first()
        {
            given = self.through_ref(self.typed.local(own));
        }
        let Ty::Struct(of, ref args) = *self.typed.ty(given) else {
            return None;
        };
        if of != owner {
            return None;
        }
        let arg = *args.get(at)?;
        self.generic_value(arg)
    }

    /// What a `bool` property's body says of what it's read on, if it says something:
    /// `.len == .capacity`, not a field it reads.
    fn prop_cond(
        &mut self,
        expr: Id<Expr>,
        object: Id<Expr>,
        truth: bool,
        subst: Subst,
    ) -> Option<Cond<Place>> {
        const DEEPEST: usize = 8;
        let DefKind::Func(prop) = self.names.def(self.typed.method(expr)?).kind else {
            return None;
        };
        if !self.ast.funcs[prop].prop || self.ast.funcs[prop].in_trait || self.prop_depth >= DEEPEST
        {
            return None;
        }
        let body = self.ast.funcs[prop].body?;
        if !matches!(self.ast.exprs[body], Expr::Binary { .. } | Expr::Not(_)) {
            return None;
        }
        let this = *self.names.params(prop).first()?;
        let (base, _) = self.value_of(object, subst)?;
        let through = move |def: DefId| (def == this).then(|| base.clone());
        self.prop_depth += 1;
        let cond = self.cond(body, truth, &through);
        self.prop_depth -= 1;
        Some(cond)
    }

    /// `a + b` or `a - b`, of a number and a value, or of two values.
    fn sum_value(
        &mut self,
        expr: Id<Expr>,
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
        subst: Subst,
    ) -> Option<(Value<Place>, Vec<Cond<Place>>)> {
        let (n, other) = match (&self.ast.exprs[lhs], &self.ast.exprs[rhs]) {
            (_, &Expr::Int(n)) => (n, lhs),
            (&Expr::Int(n), _) if op == BinOp::Add => (n, rhs),
            // `N - 1 - i`: one term less another.
            _ => {
                let (a, mut needs) = self.value_of(lhs, subst)?;
                let (b, more) = self.value_of(rhs, subst)?;
                needs.extend(more);
                let value = match op {
                    BinOp::Add => match a.plus(&b) {
                        Some(value) => value,
                        None => self.sum_place(expr, &a, &b)?,
                    },
                    _ => {
                        // `a - b` doesn't wrap where `a >= b`.
                        if self.is_unsigned(expr) {
                            needs.push(Cond::compare(&a, Compare::GreaterOrEqual, &b));
                        }
                        a.less(&b)?
                    }
                };
                return Some((value, needs));
            }
        };
        let (mut value, mut needs) = self.value_of(other, subst)?;
        if op == BinOp::Add {
            value.offset += n;
        } else {
            if self.is_unsigned(expr) {
                // `v - n` doesn't wrap where `v >= n`.
                needs.push(Cond::compare(
                    &value,
                    Compare::GreaterOrEqual,
                    &Value::number(n),
                ));
            }
            value.offset -= n;
        }
        Some((value, needs))
    }

    /// `a + b` of two places, plus a number: a place of its own, below and above each by
    /// what the other is known to be, and a sum sharing one of them by how the others differ.
    pub(crate) fn sum_place(&mut self, expr: Id<Expr>, a: &Value<Place>, b: &Value<Place>) -> Option<Value<Place>> {
        let (Term::Place(x), Term::Zero, Term::Place(y), Term::Zero) = (&a.term, &a.minus, &b.term, &b.minus) else {
            return None;
        };
        let sum = Place::sum(x.clone(), y.clone());
        let s = Term::Place(sum.clone());
        let mut known = Vec::new();
        for (one, other) in [(x, y), (y, x)] {
            let (one, other) = (Term::Place(one.clone()), Term::Place(other.clone()));
            // `s - one` is `other`.
            if let Some(most) = self.facts.bound(&other, &Term::Zero) {
                known.push(Cond::Le(s.clone(), one.clone(), most));
            }
            if let Some(least) = self.facts.bound(&Term::Zero, &other) {
                known.push(Cond::Le(one, s.clone(), least));
            }
        }
        // `start + i` against `start + count`: as `i` is against `count`.
        for place in self.facts.places() {
            let Some((p, q)) = place.added() else {
                continue;
            };
            let (mine, theirs) = match () {
                _ if p == x => (y, q),
                _ if p == y => (x, q),
                _ if q == x => (y, p),
                _ if q == y => (x, p),
                _ => continue,
            };
            if place == sum {
                continue;
            }
            let (mine, theirs) = (Term::Place(mine.clone()), Term::Place(theirs.clone()));
            let other = Term::Place(place.clone());
            if let Some(d) = self.facts.bound(&mine, &theirs) {
                known.push(Cond::Le(s.clone(), other.clone(), d));
            }
            if let Some(d) = self.facts.bound(&theirs, &mine) {
                known.push(Cond::Le(other, s.clone(), d));
            }
        }
        for cond in &known {
            self.facts.assume(cond);
        }
        if let Some(int) = self.int_ty(expr) {
            self.note_place_int(&sum, int);
        }
        if self.is_unsigned(expr) {
            self.facts.unsigned(sum.clone());
        }
        Some(Value { term: s, minus: Term::Zero, offset: a.offset.checked_add(b.offset)? })
    }

    /// The length of array `object`, if it is one: a number, or its length parameter.
    pub(crate) fn array_len(&mut self, object: Id<Expr>) -> Option<Value<Place>> {
        let mut ty = self.typed.expr(object);
        if let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Array { len, .. } = *self.typed.ty(ty) else {
            return None;
        };
        match *self.typed.ty(len) {
            Ty::Value(som_typeck::Value::Int(n)) => Some(Value::number(n as i128)),
            Ty::Param(def) => {
                self.facts.unsigned(Place::Len(def));
                self.note_place_int(&Place::Len(def), som_lang::IntTy::USize);
                Some(Value::place(Place::Len(def)))
            }
            _ => None,
        }
    }

    /// Property `prop` of a `ty` that's at `base`, as `@effect` names it: the place its body
    /// reads, `file.open` of `prop is_open = .open`, or else what's at that name.
    pub(crate) fn property_place(
        &mut self,
        base: Value<Place>,
        mut ty: som_typeck::TypeId,
        prop: &str,
    ) -> Option<Place> {
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let named = base.clone().into_path().map(|(root, mut path)| {
            path.push(prop.into());
            Place::Path { root, path }
        });
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return named;
        };
        let read =
            self.names
                .props(owner, prop)
                .first()
                .and_then(|&def| match self.names.def(def).kind {
                    DefKind::Func(func) => Some(func),
                    _ => None,
                });
        let Some(func) = read else {
            return named;
        };
        let (Some(body), Some(&this)) =
            (self.ast.funcs[func].body, self.names.params(func).first())
        else {
            return named;
        };
        let through = move |def: DefId| (def == this).then(|| base.clone());
        match self
            .value_of(body, &through)
            .and_then(|(value, _)| into_place(value))
        {
            Some(place) => Some(place),
            None => named,
        }
    }

    /// The length of what `object` is: an array's, or `.len` of the variable or field it is.
    pub(crate) fn len_of(&mut self, object: Id<Expr>) -> Option<Value<Place>> {
        if let Some(len) = self.array_len(object) {
            return Some(len);
        }
        let (base, _) = self.value_of(object, &as_is)?;
        let (root, mut path) = base.into_path()?;
        path.push(som_lang::LEN.into());
        Some(Value::place(Place::Path { root, path }))
    }

    /// The least and most integer `expr` can be: from what's known of each place in it
    /// (or as far as its type goes), through `+`, `-`, `*`, `/`, `%` and negation. What's compared
    /// with each other isn't followed here (that's [`Facts`](crate::facts::Facts)), only how
    /// far each can go: `y * 10 + x` of `x` from 0 to 9 and `y` from 0 to 19 is from 0 to 199.
    /// `None` where a step could wrap around, as its type has no room for it.
    pub(crate) fn range_of(&mut self, expr: Id<Expr>) -> Option<(i128, i128)> {
        if !self.is_integer(expr) {
            return None;
        }
        let (least, most) = match self.ast.exprs[expr] {
            Expr::Neg(inner) => {
                let (least, most) = self.range_of(inner)?;
                (most.checked_neg()?, least.checked_neg()?)
            }
            Expr::Binary { op, lhs, rhs }
                if matches!(
                    op,
                    BinOp::Add
                        | BinOp::Subtract
                        | BinOp::Multiply
                        | BinOp::Divide
                        | BinOp::Modulo
                        | BinOp::BitAnd
                        | BinOp::ShiftRight
                ) =>
            {
                // `index + n` of a `u12`: whatever the parts are, never past what a `u12` holds.
                let (Some(a), Some(b)) = (self.range_of(lhs), self.range_of(rhs)) else {
                    return self.int_limits(expr);
                };
                arithmetic_range(op, a, b).unwrap_or(self.int_limits(expr)?)
            }
            // `1 << k` of a `u32` under `k < 32`: the bits moved up, while none goes past the top
            // and the shift is below the width; past it, C's `0`.
            Expr::Binary {
                op: BinOp::ShiftLeft,
                lhs,
                rhs,
            } => {
                let limits = self.int_limits(expr)?;
                let (Some(a), Some(n)) = (self.range_of(lhs), self.range_of(rhs)) else {
                    return Some(limits);
                };
                shifted_left(a, n, limits).unwrap_or(limits)
            }
            // `if i >= 2 { 2 } else { 1 }`: from the least either branch can be to the most,
            // each from what's known where it runs.
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let mut ends: Option<(i128, i128)> = None;
                for (branch, truth) in [(then, true), (otherwise, false)] {
                    let mark = self.facts.mark();
                    let cond = self.cond(condition, truth, &as_is);
                    self.facts.assume(&cond);
                    let range = self.range_of(branch);
                    self.facts.forget_since(mark);
                    let (least, most) = range?;
                    ends = Some(match ends {
                        Some((l, m)) => (l.min(least), m.max(most)),
                        None => (least, most),
                    });
                }
                ends?
            }
            // `{ 2 }`, a branch's block of only a value.
            Expr::Block {
                ref stmts,
                value: Some(value),
            } if stmts.is_empty() => self.range_of(value)?,
            // `(h % 4) as usize`: the same number, where every value it can be fits.
            Expr::Cast { value, .. } if self.is_integer(value) => {
                let (min, max) = self.int_limits(expr)?;
                match self.range_of(value) {
                    Some((least, most)) if min <= least && most <= max => (least, most),
                    _ => (min, max),
                }
            }
            _ => {
                // Nothing known of it, `hash(x)`: as far as its type goes.
                let Some(value) = self.known_value(expr) else {
                    return self.int_limits(expr);
                };
                if value.is_number() {
                    (value.offset, value.offset)
                } else {
                    // `m - t <= d` is `t - m >= -d`; `t - m <= d` is `t - m <= d`. Where
                    // one isn't known, it's as far as the type goes.
                    let (term, minus) = (&value.term, &value.minus);
                    let (min, max) = self.int_limits(expr)?;
                    let least = match self.facts.bound(minus, term) {
                        Some(below) => value.offset.checked_sub(below)?,
                        None => min,
                    };
                    let most = match self.facts.bound(term, minus) {
                        Some(above) => value.offset.checked_add(above)?,
                        None => max,
                    };
                    (least, most)
                }
            }
        };
        let (min, max) = self.int_limits(expr)?;
        // Past what its type holds, it wrapped around: anything the type holds, but no more.
        match min <= least && most <= max {
            true => Some((least, most)),
            false => Some((min, max)),
        }
    }

    /// The least and most a value of `expr`'s integer type can be.
    pub(crate) fn int_limits(&self, expr: Id<Expr>) -> Option<(i128, i128)> {
        let ty = self.as_int(self.expr_ty(expr)?);
        let Ty::Int(int) = *self.typed.ty(ty) else {
            return None;
        };
        Some((int.min(), int.max().min(i128::MAX as u128) as i128))
    }

    /// The integer a constant's value is: `W * H` of `@const W = 60;` and `@const H = 20;`
    /// is 1200. `None` where it isn't one, or a step wraps around.
    pub(crate) fn const_int(&self, expr: Id<Expr>) -> Option<i128> {
        let n = match self.ast.exprs[expr] {
            Expr::Int(n) => n,
            Expr::Neg(inner) => self.const_int(inner)?.checked_neg()?,
            Expr::BitNot(inner) => !self.const_int(inner)?,
            Expr::Cast { value, .. } => self.const_int(value)?,
            Expr::Var(ref path) if let Some((_, n)) = path.int_limit() => n,
            Expr::Var(_) => {
                let def = self.names.expr(expr)?;
                let DefKind::Const(c) = self.names.def(def).kind else {
                    return None;
                };
                // Worked out by running it, before types were checked.
                match self.typed.const_value(c) {
                    Some(som_typeck::ConstValue::Int(n)) => n,
                    Some(_) => return None,
                    None => self.const_int(self.ast.consts[c].value)?,
                }
            }
            // `FONT.len` of `@const FONT: [u8; 80]`: an array's length is in its type.
            Expr::Field { object, ref field } if &*field.name == som_lang::LEN => {
                let mut ty = self.typed.expr(object);
                if let Ty::Ref { to, .. } = *self.typed.ty(ty) {
                    ty = to;
                }
                let Ty::Array { len, .. } = *self.typed.ty(ty) else {
                    return None;
                };
                let Ty::Value(som_typeck::Value::Int(n)) = *self.typed.ty(len) else {
                    return None;
                };
                n as i128
            }
            // `SIZE.width` or `SIZE[0]` of `@const SIZE = (width: 64, height: 32)`: the
            // field's value, where the constant is made with them written out.
            Expr::Field { object, .. } | Expr::Index { object, .. }
                if let Some(at) = self.typed.field(expr) =>
            {
                let def = self.names.expr(object)?;
                let DefKind::Const(c) = self.names.def(def).kind else {
                    return None;
                };
                let made = self.ast.consts[c].value;
                let Expr::Construct { ref fields, .. } = self.ast.exprs[made] else {
                    return None;
                };
                let Ty::Struct(owner, _) = *self.typed.ty(self.typed.expr(made)) else {
                    return None;
                };
                let DefKind::Struct(s) = self.names.def(owner).kind else {
                    return None;
                };
                let name = &self.ast.structs[s].fields.get(at)?.name.name;
                let &(_, value) = fields.iter().find(|(field, _)| field.name == *name)?;
                self.const_int(value)?
            }
            Expr::Binary { op, lhs, rhs } => {
                let (a, b) = (self.const_int(lhs)?, self.const_int(rhs)?);
                match op {
                    BinOp::Add => a.checked_add(b)?,
                    BinOp::Subtract => a.checked_sub(b)?,
                    BinOp::Multiply => a.checked_mul(b)?,
                    BinOp::Divide => a.checked_div(b)?,
                    BinOp::Modulo => a.checked_rem(b)?,
                    BinOp::BitAnd => a & b,
                    BinOp::BitOr => a | b,
                    BinOp::BitXor => a ^ b,
                    BinOp::ShiftLeft => a.checked_shl(u32::try_from(b).ok()?)?,
                    BinOp::ShiftRight => a.checked_shr(u32::try_from(b).ok()?)?,
                    _ => return None,
                }
            }
            _ => return None,
        };
        // Within its type, or it wrapped around on the way.
        let (min, max) = self.int_limits(expr)?;
        (min <= n && n <= max).then_some(n)
    }

    /// What a call of a function without parameters always gives, if its body is only a
    /// number: `fn width() -> i32 = 60;`, or `{ return 60; }`.
    fn constant_call(&self, expr: Id<Expr>) -> Option<i128> {
        let Expr::Call { ref args, .. } = self.ast.exprs[expr] else {
            return None;
        };
        if !args.is_empty() {
            return None;
        }
        let func = &self.ast.funcs[self.callee(expr)?];
        if !func.params.is_empty() || !func.generics.is_empty() {
            return None;
        }
        let mut body = func.body?;
        loop {
            body = match self.ast.exprs[body] {
                Expr::Int(n) => return Some(n),
                Expr::Neg(inner) => match self.ast.exprs[inner] {
                    Expr::Int(n) => return Some(-n),
                    _ => return None,
                },
                Expr::Block { ref stmts, value } => match (&stmts[..], value) {
                    ([], Some(value)) => value,
                    ([only], None) => match self.ast.stmts[*only] {
                        Stmt::Return(Some(value)) => value,
                        _ => return None,
                    },
                    _ => return None,
                },
                _ => return None,
            };
        }
    }
}

/// The place a value is, as it is: not `i + 1`.
fn into_place(value: Value<Place>) -> Option<Place> {
    match value {
        Value {
            term: Term::Place(place),
            minus: Term::Zero,
            offset: 0,
        } => Some(place),
        _ => None,
    }
}

/// The range of `a op b`, of `a` and `b` in ranges `a` and `b`. `None` where it could wrap.
pub(crate) fn arithmetic_range(op: BinOp, a: (i128, i128), b: (i128, i128)) -> Option<(i128, i128)> {
    // Of `*` and `/`, the extremes are among the ends' combinations.
    let corners = |f: fn(i128, i128) -> Option<i128>| {
        let all = [f(a.0, b.0)?, f(a.0, b.1)?, f(a.1, b.0)?, f(a.1, b.1)?];
        Some((*all.iter().min()?, *all.iter().max()?))
    };
    match op {
        BinOp::Add => Some((a.0.checked_add(b.0)?, a.1.checked_add(b.1)?)),
        BinOp::Subtract => Some((a.0.checked_sub(b.1)?, a.1.checked_sub(b.0)?)),
        BinOp::Multiply => corners(i128::checked_mul),
        // Rounding towards 0, as C does; never by something that can be 0.
        BinOp::Divide if b.0 > 0 || b.1 < 0 => corners(i128::checked_div),
        // What's left over is below the divisor, and of something not below 0, not below 0
        // either.
        BinOp::Modulo if a.0 >= 0 && b.0 > 0 => Some((0, a.1.min(b.1 - 1))),
        // Only bits both have: of a side not below 0, from 0 to at most it. `i & 3`.
        BinOp::BitAnd if a.0 >= 0 && b.0 >= 0 => Some((0, a.1.min(b.1))),
        BinOp::BitAnd if a.0 >= 0 => Some((0, a.1)),
        BinOp::BitAnd if b.0 >= 0 => Some((0, b.1)),
        // `h >> 28`: of something not below 0, from 0 to the most moved down the least; by the
        // width or more, or by less than 0, it's 0.
        BinOp::ShiftRight if a.0 >= 0 => Some((0, a.1 >> b.0.clamp(0, 127))),
        _ => None,
    }
}

/// What `a << n` can be, of a type holding `limits`: `None` where a bit can go past the top or
/// the shift can be the width or more.
fn shifted_left(a: (i128, i128), n: (i128, i128), limits: (i128, i128)) -> Option<(i128, i128)> {
    let width = i128::BITS - (limits.1 - limits.0).leading_zeros();
    if a.0 < 0 || n.0 < 0 || n.1 >= width as i128 {
        return None;
    }
    let most = a.1.checked_shl(n.1 as u32).filter(|most| *most <= limits.1 && most >> n.1 == a.1)?;
    Some((a.0 << n.0, most))
}
