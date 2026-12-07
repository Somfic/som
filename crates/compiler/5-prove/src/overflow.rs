//! Which plain `+`, `-` and `*` never go past an end of their type, where they're worked
//! out: those need no check as the program runs. One is only said to fit if it does every
//! time it's gone through, a loop's body once for what holds each time round too.

use som_ast::{BinOp, Expr, Id, Overflow};
use som_lang::IntTy;
use som_typeck::Ty;

use crate::facts::{Compare, Cond, Term, Value};
use crate::values::arithmetic_range;
use crate::{Place, Prover};

impl Prover<'_> {
    /// Notes whether `expr`, `lhs op rhs`, fits its type with what's known now.
    pub(crate) fn note_fits(&mut self, expr: Id<Expr>, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) {
        if op.overflow() != Some(Overflow::Stop) || self.typed.operator_trait(expr).is_some() {
            return;
        }
        let Some(int) = self.int_ty(expr) else {
            return;
        };
        let fits = self.fits(int, op, lhs, rhs);
        *self.fits.entry(expr).or_insert(true) &= fits;
    }

    /// Whether `lhs op rhs` of type `int` stays within it.
    fn fits(&mut self, int: IntTy, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) -> bool {
        let (min, max) = everywhere(int);
        // How far each side can go: `x * 4 + 3` of an `x` below 16.
        if let (Some(a), Some(b)) = (self.range_of(lhs), self.range_of(rhs))
            && let Some((least, most)) = arithmetic_range(op.plain(), a, b)
            && min <= least
            && most <= max
        {
            return true;
        }
        let (Some(a), Some(b)) = (self.known_value(lhs), self.known_value(rhs)) else {
            return false;
        };
        match op {
            // `a - b` of a `usize` where `a >= b`: `len - 1` where `len > 0`.
            BinOp::Subtract if !int.is_signed() => {
                self.facts.holds(&Cond::compare(&a, Compare::GreaterOrEqual, &b))
            }
            // `i + 1` where `i < n`: at most `n`, which its type holds.
            BinOp::Add => {
                let Some(sum) = a.plus(&b) else {
                    return false;
                };
                let goes_down = sum.minus != Term::Zero || sum.offset < 0;
                !goes_down && self.below_a_place(&sum, int)
            }
            _ => false,
        }
    }

    /// Whether `value` is known to be at most a place of a type whose values `int` holds
    /// all of.
    fn below_a_place(&self, value: &Value<Place>, int: IntTy) -> bool {
        (self.place_ints.iter())
            .filter(|(_, of)| holds_all(int, *of))
            .any(|(place, _)| {
                self.facts.holds(&Cond::compare(value, Compare::LessOrEqual, &Value::place(place.clone())))
            })
    }

    /// The integer type `expr` is, read as a number.
    pub(crate) fn int_ty(&self, expr: Id<Expr>) -> Option<IntTy> {
        match *self.typed.ty(self.as_int(self.expr_ty(expr)?)) {
            Ty::Int(int) => Some(int),
            _ => None,
        }
    }

    /// Notes that `place` is of integer type `int`, for what it bounds.
    pub(crate) fn note_place_int(&mut self, place: &Place, int: IntTy) {
        if !self.place_ints.iter().any(|(known, _)| known == place) {
            self.place_ints.push((place.clone(), int));
        }
    }
}

/// The least and most `int` holds on every target: a `usize` may be 32 bits.
fn everywhere(int: IntTy) -> (i128, i128) {
    match int {
        IntTy::USize => (0, u32::MAX as i128),
        IntTy::ISize => (i32::MIN as i128, i32::MAX as i128),
        _ => (int.min(), int.max().min(i128::MAX as u128) as i128),
    }
}

/// Whether every value of `of` is one of `int` too, on every target: the same pointer-sized
/// type, or narrower however wide a pointer is.
fn holds_all(int: IntTy, of: IntTy) -> bool {
    if int == of {
        return true;
    }
    let most = |t: IntTy| match t {
        IntTy::USize => u64::MAX as i128,
        IntTy::ISize => i64::MAX as i128,
        _ => t.max().min(i128::MAX as u128) as i128,
    };
    let least = |t: IntTy| match t {
        IntTy::ISize => i64::MIN as i128,
        _ => t.min(),
    };
    let (min, max) = everywhere(int);
    min <= least(of) && most(of) <= max
}
