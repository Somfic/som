//! What an integer expression is at most and at least, where it's no value followed (no term
//! less another, plus a number): `(lo + hi) / 2` is at most `hi - 1` where `lo < hi`, and
//! `i - j` at most `i` of an unsigned `j`. Each bound is a value, so what's known of the
//! places in it says what the expression is below.

use som_ast::{BinOp, Expr, Id};

use crate::facts::{Compare, Cond, Term, Value};
use crate::{Place, Prover};

/// How many bounds are kept of one expression, and how deep its parts are followed.
const MOST: usize = 6;
const DEEPEST: usize = 6;

impl Prover<'_> {
    /// Values `expr` is known to be at most.
    pub(crate) fn upper_bounds(&mut self, expr: Id<Expr>) -> Vec<Value<Place>> {
        self.bounds(expr, true, 0)
    }

    /// Values `expr` is known to be at least.
    pub(crate) fn lower_bounds(&mut self, expr: Id<Expr>) -> Vec<Value<Place>> {
        self.bounds(expr, false, 0)
    }

    fn bounds(&mut self, expr: Id<Expr>, upper: bool, depth: usize) -> Vec<Value<Place>> {
        let mut found = Vec::new();
        if !self.is_integer(expr) {
            return found;
        }
        if let Some(value) = self.known_value(expr) {
            found.push(value);
        }
        if depth >= DEEPEST {
            return found;
        }
        let unsigned = self.is_unsigned(expr);
        if !upper && unsigned {
            found.push(Value::number(0));
        }
        let more = match self.ast.exprs[expr] {
            Expr::Binary { op, lhs, rhs } => self.binary_bounds(expr, op, lhs, rhs, upper, depth),
            Expr::Cast { value, .. } if self.widens(value, expr) => self.bounds(value, upper, depth + 1),
            Expr::Cast { value, .. } if self.keeps_number(value, expr, depth) => {
                self.bounds(value, upper, depth + 1)
            }
            Expr::Block {
                ref stmts,
                value: Some(value),
            } if stmts.is_empty() => self.bounds(value, upper, depth + 1),
            _ => Vec::new(),
        };
        for value in more {
            if !found.contains(&value) {
                found.push(value);
            }
        }
        // As far as what's known of its parts goes: `x * 4 + 3` of an `x` below 16.
        if let Some((least, most)) = self.range_of(expr)
            && Some((least, most)) != self.int_limits(expr)
        {
            found.push(Value::number(if upper { most } else { least }));
        }
        found.truncate(MOST);
        found
    }

    fn binary_bounds(
        &mut self,
        expr: Id<Expr>,
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
        upper: bool,
        depth: usize,
    ) -> Vec<Value<Place>> {
        let mut found = Vec::new();
        let next = depth + 1;
        match op {
            // Each bound of one side plus each of the other, where they're a value together:
            // `lo + (hi - lo - 1)` is `hi - 1`.
            BinOp::Add => {
                let (a, b) = (self.bounds(lhs, upper, next), self.bounds(rhs, upper, next));
                for x in &a {
                    found.extend(b.iter().filter_map(|y| x.plus(y)));
                }
            }
            // At most what's taken from at most less what's taken at least. Of unsigned
            // numbers, only where it's known not to go below 0: on the GPU a plain `-` wraps,
            // and nothing checks an index there.
            BinOp::Subtract => {
                if self.is_unsigned(expr) && !self.never_below(lhs, rhs, next) {
                    return found;
                }
                let (a, b) = (self.bounds(lhs, upper, next), self.bounds(rhs, !upper, next));
                for x in &a {
                    found.extend(b.iter().filter_map(|y| x.less(y)));
                }
            }
            // Of what's never below 0, by a number from 1: never above it, and below it where
            // it's at least 1, by 2 or more. `(x + y) / 2` is at most the larger, and below it
            // where the two differ.
            BinOp::Divide if upper && self.never_negative(lhs, next) => {
                let Some(by) = self.const_number(rhs).filter(|&by| by >= 1) else {
                    return found;
                };
                if by == 2
                    && let Expr::Binary {
                        op: BinOp::Add,
                        lhs: x,
                        rhs: y,
                    } = self.ast.exprs[lhs]
                {
                    found.extend(self.midpoint_bounds(x, y, next));
                }
                for x in self.bounds(lhs, true, next) {
                    if by >= 2 && self.facts.holds(&Cond::compare(&x, Compare::GreaterOrEqual, &Value::number(1))) {
                        found.extend(x.plus(&Value::number(-1)));
                    }
                    found.push(x);
                }
            }
            // At least 0, and at least 1 where what's divided is at least the divisor, itself at
            // least 1: `(n + 15) / 16` of an `n` from 1, and `(w + d - 1) / d` of a `w` from 1.
            BinOp::Divide if !upper && self.never_negative(lhs, next) => {
                found.push(Value::number(0));
                if self.at_least(rhs, 1, next) && self.covers(lhs, rhs, 0, next) {
                    found.push(Value::number(1));
                }
            }
            // What's left over is below the divisor: `q % a.len` is at most `a.len - 1`.
            BinOp::Modulo if upper && self.is_unsigned(expr) => {
                for m in self.bounds(rhs, true, next) {
                    found.extend(m.plus(&Value::number(-1)));
                }
            }
            // An `&` of unsigned numbers is at most either.
            BinOp::BitAnd if upper && self.is_unsigned(expr) => {
                found.extend(self.bounds(lhs, true, next));
                found.extend(self.bounds(rhs, true, next));
            }
            // `3 * t` where `t < n / 3`: below `n - 2`, as `3 * (n / 3)` is at most `n`.
            BinOp::Multiply if upper => {
                let (factor, other) = match (self.const_number(lhs), self.const_number(rhs)) {
                    (Some(k), _) => (k, rhs),
                    (_, Some(k)) => (k, lhs),
                    _ => return found,
                };
                if factor >= 1 && self.not_negative(other) {
                    found.extend(self.scaled_bounds(factor, other, next));
                }
            }
            _ => {}
        }
        found
    }

    /// `(x + y) / 2`, each never below 0: at most `y + d / 2` (rounded down) where `x` is at
    /// most `y + d`, and the other way round.
    fn midpoint_bounds(&mut self, x: Id<Expr>, y: Id<Expr>, depth: usize) -> Vec<Value<Place>> {
        let mut found = Vec::new();
        if !self.not_negative(x) || !self.not_negative(y) {
            return found;
        }
        let (xs, ys) = (self.bounds(x, true, depth), self.bounds(y, true, depth));
        for a in &xs {
            for b in &ys {
                for (small, large) in [(a, b), (b, a)] {
                    let Some(gap) = self.most_above(small, large) else {
                        continue;
                    };
                    found.extend(large.plus(&Value::number(gap.div_euclid(2))));
                }
            }
        }
        found
    }

    /// The most `a` is known to be above `b`, of two values without anything taken away.
    fn most_above(&self, a: &Value<Place>, b: &Value<Place>) -> Option<i128> {
        if a.minus != Term::Zero || b.minus != Term::Zero {
            return None;
        }
        let d = self.facts.bound(&a.term, &b.term)?;
        d.checked_add(a.offset)?.checked_sub(b.offset)
    }

    /// `factor * t`: at most `n + factor * d` where `t` is at most `n / factor + d`.
    fn scaled_bounds(&mut self, factor: i128, t: Id<Expr>, depth: usize) -> Vec<Value<Place>> {
        let mut found = Vec::new();
        let quotients: Vec<Place> = (self.place_ints.iter())
            .filter_map(|(place, _)| match place {
                Place::Quotient(_, by) if *by == factor => Some(place.clone()),
                _ => None,
            })
            .collect();
        for bound in self.bounds(t, true, depth) {
            if bound.minus != Term::Zero {
                continue;
            }
            if bound.is_number() {
                found.extend(bound.offset.checked_mul(factor).map(Value::number));
                continue;
            }
            for quotient in &quotients {
                let Place::Quotient(of, _) = quotient else {
                    continue;
                };
                let Some(d) = self.facts.bound(&bound.term, &Term::Place(quotient.clone())) else {
                    continue;
                };
                let Some(extra) = d.checked_add(bound.offset).and_then(|d| d.checked_mul(factor)) else {
                    continue;
                };
                found.extend(Value::place((**of).clone()).plus(&Value::number(extra)));
            }
        }
        found
    }

    /// Whether `lhs` is known to be at least `rhs`: some least it is, at least some most the
    /// other is.
    pub(crate) fn never_below(&mut self, lhs: Id<Expr>, rhs: Id<Expr>, depth: usize) -> bool {
        let (least, most) = (self.bounds(lhs, false, depth), self.bounds(rhs, true, depth));
        (least.iter()).any(|l| {
            (most.iter()).any(|m| self.facts.holds(&Cond::compare(l, Compare::GreaterOrEqual, m)))
        })
    }

    /// Whether `lhs` is known to be below `rhs`: some most it is, at most some least the other
    /// is.
    pub(crate) fn always_below(&mut self, lhs: Id<Expr>, rhs: Id<Expr>) -> bool {
        let (most, least) = (self.bounds(lhs, true, 0), self.bounds(rhs, false, 0));
        (least.iter()).any(|l| {
            (most.iter()).any(|m| self.facts.holds(&Cond::compare(m, Compare::Less, l)))
        })
    }

    /// Whether casting `value` to the type of `cast` keeps its number though the type is
    /// narrower: it's never below 0 and at most a place of a type `cast`'s holds all of.
    /// `(h % size as u64) as usize` of a `usize` `size`.
    fn keeps_number(&mut self, value: Id<Expr>, cast: Id<Expr>, depth: usize) -> bool {
        let Some(to) = self.int_ty(cast) else {
            return false;
        };
        self.is_integer(value)
            && self.not_negative(value)
            && (self.bounds(value, true, depth + 1).iter()).any(|most| self.below_a_place(most, to))
    }

    /// Whether `expr` is known to be at least `n`: from what's known of its parts, its value,
    /// or a value it's known to be at least.
    pub(crate) fn at_least(&mut self, expr: Id<Expr>, n: i128, depth: usize) -> bool {
        if self.range_of(expr).is_some_and(|(least, _)| least >= n) {
            return true;
        }
        // `a * b` of an `a` from 1 and a `b` from `n`: from `n`, as `across * down` of two `.max(1)`.
        if depth < DEEPEST
            && n >= 1
            && let Expr::Binary { op: BinOp::Multiply, lhs, rhs } = self.ast.exprs[expr]
            && ((self.at_least(lhs, 1, depth + 1) && self.at_least(rhs, n, depth + 1))
                || (self.at_least(rhs, 1, depth + 1) && self.at_least(lhs, n, depth + 1)))
        {
            return true;
        }
        let n = Value::number(n);
        if let Some(value) = self.known_value(expr)
            && self.facts.holds(&Cond::compare(&value, Compare::GreaterOrEqual, &n))
        {
            return true;
        }
        depth < DEEPEST
            && (self.bounds(expr, false, depth + 1).iter())
                .any(|least| self.facts.holds(&Cond::compare(least, Compare::GreaterOrEqual, &n)))
    }

    /// Whether `x` is known to be at least `d + k`, `d` an integer never below 0, followed
    /// through what `x` adds and takes away, as a value of two places isn't: `w + d - 1` is at
    /// least `d` where `w` is at least 1.
    fn covers(&mut self, x: Id<Expr>, d: Id<Expr>, k: i128, depth: usize) -> bool {
        if depth >= DEEPEST {
            return false;
        }
        if let Some(c) = self.const_number(d) {
            return self.at_least(x, c + k, depth);
        }
        let same = |p: &mut Self, a: Id<Expr>| {
            let (a, b) = (p.known_value(a), p.known_value(d));
            a.is_some() && a == b
        };
        if same(self, x) {
            return k <= 0;
        }
        let next = depth + 1;
        match self.ast.exprs[x] {
            Expr::Binary { op: BinOp::Add, lhs, rhs } => {
                (same(self, rhs) && self.at_least(lhs, k, next))
                    || (same(self, lhs) && self.at_least(rhs, k, next))
                    || self.const_number(rhs).is_some_and(|c| self.covers(lhs, d, k - c, next))
                    || self.const_number(lhs).is_some_and(|c| self.covers(rhs, d, k - c, next))
            }
            // Taking `c` away from what's at least `d + k + c` doesn't wrap, `d + k` being at
            // least 0.
            Expr::Binary {
                op: BinOp::Subtract,
                lhs,
                rhs,
            } if k >= 0 => self.const_number(rhs).is_some_and(|c| c >= 0 && self.covers(lhs, d, k + c, next)),
            _ => false,
        }
    }

    /// Whether `expr` is never below 0: unsigned, or known not to be.
    pub(crate) fn not_negative(&mut self, expr: Id<Expr>) -> bool {
        self.is_unsigned(expr) || self.range_of(expr).is_some_and(|(least, _)| least >= 0)
    }

    /// `not_negative`, or known by what holds to be at least 0: `width + 15` of a signed `width`
    /// from 1.
    fn never_negative(&mut self, expr: Id<Expr>, depth: usize) -> bool {
        self.not_negative(expr) || (depth < DEEPEST && self.at_least(expr, 0, depth))
    }

    /// The number `expr` is, written out or worked out while compiling.
    fn const_number(&mut self, expr: Id<Expr>) -> Option<i128> {
        self.known_value(expr).filter(Value::is_number).map(|value| value.offset)
    }
}
