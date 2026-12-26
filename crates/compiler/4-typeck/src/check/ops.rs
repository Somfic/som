use som_ast::{BinOp, Expr, Id, TypeExpr};
use som_resolve::DefKind;

use super::Checker;
use crate::error::TypeError;
use som_base::message::{Message, code};
use som_base::{Fix, msg};
use crate::ty::{IntTy, Ty, TypeId};
use crate::unify::VarKind;

impl Checker<'_> {
    pub(super) fn infer_type_comparison(&mut self, lhs: Id<Expr>, rhs: Id<Expr>) -> TypeId {
        let bool = self.u.table.bool;
        for operand in [lhs, rhs] {
            match self.type_operand(operand) {
                Some(ty) => {
                    *self.exprs.get_mut(operand) = Some(ty);
                }
                None => self.errors.push(TypeError::TypeNotCompared {
                    span: self.span(if self.is_type_operand(lhs) { lhs } else { rhs }),
                }),
            }
        }
        bool
    }

    pub(super) fn infer_cast(&mut self, id: Id<Expr>, value: Id<Expr>, ty: Id<TypeExpr>) -> TypeId {
        let target = self.lower(ty);
        let found = self.infer(value);
        // `300u8`, `1.5f32`: the number is of the type after it, and must fit it. An integer
        // with a float's type is converted, as `1 as f32` is.
        if self.ast.typed_numbers.contains(&id) {
            let float = matches!(self.ast.exprs[value], Expr::Float(_));
            if float || matches!(self.u.shallow_ty(target), Ty::Int(_)) {
                let _ = self.u.unify(found, target);
                return target;
            }
        }
        // `colour as Vec3`, `v as Color`: the same value, as the other.
        if self.distinct_cast(found, target) {
            return target;
        }
        // To what it already is: nothing to do. (A distinct type is what it's made like when
        // one instance of a function is checked, where `colour as Vec3` is this.)
        if !matches!(self.u.shallow_ty(found), Ty::Var(_))
            && self.u.normalize(found) == self.u.normalize(target)
        {
            return target;
        }
        // A literal converted to an integer type is read in full, as an `i128`, then
        // wrapped: `18446744073709551617 as u64` is 1, `-1 as u64` the largest. One that fits
        // is of the type it's converted to: `0 as u32` is a `u32`, where a shader has no `i128`.
        if let Expr::Int(n) = self.ast.exprs[value]
            && self.u.var_kind(found) == Some(VarKind::Int)
            && let Ty::Int(int) = *self.u.shallow_ty(target)
        {
            let fits = n >= int.min() && (n < 0 || n as u128 <= int.max());
            let read_as = match fits {
                true => target,
                false => self.u.intern(Ty::Int(IntTy::I128)),
            };
            let _ = self.u.unify(found, read_as);
        }
        // The value converts at run time: `300 as u8` is the `i32` 300, wrapped to 44.
        // `T is Integer`: whichever integer type it is.
        let integer_param = |c: &Self, ty: TypeId| match c.u.shallow_ty(ty) {
            Ty::Param(def) => (c.names.lang(som_lang::LangTrait::Integer)).is_some_and(|t| c.bound_has(*def, t)),
            _ => false,
        };
        let number = |c: &Self, ty: TypeId| {
            integer_param(c, ty)
                || matches!(c.u.shallow_ty(ty), Ty::Int(_) | Ty::Float(_) | Ty::Error)
                || matches!(
                    c.u.var_kind(ty),
                    Some(VarKind::Int | VarKind::Integer | VarKind::Float)
                )
        };
        // An enum converts to the number of its variant, whatever its variants hold: the values are left
        // behind. One whose values are of another type, `enum Header: string`, has no number.
        let enum_number = self.is_numbered_ty(self.u.shallow_ty(found))
            && matches!(self.u.shallow_ty(target), Ty::Int(_));
        // A C handle (an `extern struct`) is a pointer too, so it converts to one, and to another
        // handle, as C casts one: `sphere as Shape`.
        let pointer = |c: &Self, ty: TypeId| {
            matches!(c.u.shallow_ty(ty), Ty::Pointer | Ty::Ptr(_)) || c.is_handle_ty(c.u.shallow_ty(ty))
        };
        let reference = |c: &Self, ty: TypeId| matches!(c.u.shallow_ty(ty), Ty::Ref { .. });
        // A function's address, for C to call: `on_done as *`, a callback.
        let function =
            |c: &Self, ty: TypeId| matches!(c.u.shallow_ty(ty), Ty::Fn { .. } | Ty::FnItem(..));
        // Where its slots start, without how many there are.
        let slots = |c: &Self, ty: TypeId| matches!(c.u.shallow_ty(ty), Ty::PtrSlice(_));
        let pointers = (pointer(self, found) || slots(self, found) || reference(self, found) || function(self, found))
            && pointer(self, target);
        // An address C gave, as the function that's there: `dlsym(…) as fn(i32) -> i32`.
        let called = pointer(self, found) && matches!(self.u.shallow_ty(target), Ty::Fn { .. });
        // C's text is a pointer to its bytes: `bytes as cstr`, `text as *u8`.
        let cstr = |c: &Self, ty: TypeId| matches!(c.u.shallow_ty(ty), Ty::CStr);
        let c_text = (cstr(self, found) && pointer(self, target))
            || (pointer(self, found) && cstr(self, target));
        // A character is the number it's written with: `'é' as u32` is 233, `98 as char` `'b'`.
        let character = |c: &Self, ty: TypeId| {
            matches!(c.u.shallow_ty(ty), Ty::Char)
                || matches!(c.u.var_kind(ty), Some(VarKind::Character { .. }))
        };
        let integer = |c: &Self, ty: TypeId| {
            matches!(c.u.shallow_ty(ty), Ty::Int(_))
                || matches!(c.u.var_kind(ty), Some(VarKind::Int | VarKind::Integer))
        };
        let char_code = (character(self, found) && integer(self, target))
            || (integer(self, found) && character(self, target));
        // A number is the variant at that place of an enum whose variants hold nothing and have no numbers of their own: `2 as Mode`, the third. One with numbers, `Low = 3`, is
        // what those say, which is no place, so it's asked with a `match`.
        let number_enum = integer(self, found) && self.plain_enum_ty(self.u.shallow_ty(target));
        let built_in = enum_number
            || number_enum
            || pointers
            || called
            || c_text
            || char_code
            || self.restate(found, target)
            || (number(self, found) && number(self, target));
        // Anything else converts as its type's `Cast` says, or the target's `From`: `v as Vec2i`.
        if !built_in && !self.cast_conversion(id, found, target) && !self.from_conversion(value, target, found) {
            self.errors.push(TypeError::InvalidCast {
                from: self.describe(found),
                to: self.describe(target),
                span: self.span(id),
            });
        }
        target
    }

    /// Whether `found` has a `Cast` to `target`, which `as` then calls: records it if so.
    fn cast_conversion(&mut self, expr: Id<Expr>, found: TypeId, target: TypeId) -> bool {
        let Some(cast) = self.names.lang(som_lang::LangTrait::Cast) else {
            return false;
        };
        let known = |c: &Self, ty: TypeId| !matches!(c.u.shallow_ty(ty), Ty::Var(_) | Ty::Error);
        if !known(self, found) || !known(self, target) || !self.implements_given(found, cast, &[target]) {
            return false;
        }
        let Some(method) = self.trait_method(cast, som_lang::LangTrait::Cast.method().expect("Cast has a method")) else {
            return false;
        };
        let (found, target) = (self.u.shallow(found), self.u.shallow(target));
        self.records.casts.insert(expr, (self.names.func(method), vec![found, target]));
        true
    }

    /// `value as? Type`: a `Type?`. A reference to an `any` gives a reference to what it holds,
    /// if that's what's asked for; anything else, as its `Downcast` says.
    pub(super) fn infer_try_cast(&mut self, id: Id<Expr>, value: Id<Expr>, ty: Id<TypeExpr>) -> TypeId {
        let target = self.lower(ty);
        let found = self.infer(value);
        let optional = self.u.intern(Ty::Optional(target));
        if matches!(self.u.shallow_ty(found), Ty::Error) || matches!(self.u.shallow_ty(target), Ty::Error) {
            return optional;
        }
        let downcast = self.names.lang(som_lang::LangTrait::Downcast);
        let fits = self.holds_any(found, target)
            || downcast.is_some_and(|d| self.implements_given(found, d, &[target]));
        if !fits {
            let why = self.try_cast_why(found, target);
            self.errors.push(TypeError::InvalidTryCast {
                from: self.describe(found),
                to: self.describe(target),
                span: self.span(id),
                why,
            });
        }
        optional
    }

    /// What would make `found as? target` work, if it's an `any` being asked.
    fn try_cast_why(&self, found: TypeId, target: TypeId) -> Option<Message> {
        let found = self.u.shallow_ty(found).clone();
        let target = self.u.shallow_ty(target).clone();
        match (found, target) {
            // `animal as? Dog`: an `any` is asked by reference.
            (Ty::Any(..), _) => Some(msg!["ask it by reference: ", code("&value as? &T")]),
            (Ty::Ref { mutable, to }, Ty::Ref { mutable: asked, to: held }) => {
                let Ty::Any(trait_, _) = self.u.shallow_ty(to).clone() else {
                    return None;
                };
                let name = self.names.def(trait_).name.to_string();
                match (mutable == asked, self.u.shallow_ty(held)) {
                    (false, _) => Some(msg!["ask for the same kind of reference: ", code("&mut"), " for ", code("&mut")]),
                    (_, Ty::Any(..)) => Some(msg!["ask for the type it holds, not another ", code("any")]),
                    (true, _) => Some(msg![self.describe(held), " doesn't implement ", code(name), ", so it's never what one holds"]),
                }
            }
            _ => None,
        }
    }

    /// Whether `found` is a reference to an `any` and `target` a reference, as mutable, to a type
    /// that could be what it holds: one implementing its trait.
    pub(super) fn holds_any(&self, found: TypeId, target: TypeId) -> bool {
        let (Ty::Ref { mutable, to: held }, Ty::Ref { mutable: asked, to }) =
            (self.u.shallow_ty(found).clone(), self.u.shallow_ty(target).clone())
        else {
            return false;
        };
        let Ty::Any(trait_, args) = self.u.shallow_ty(held).clone() else {
            return false;
        };
        mutable == asked
            && !matches!(self.u.shallow_ty(to), Ty::Any(..) | Ty::Var(_) | Ty::Error)
            && self.implements_given(to, trait_, &args)
    }

    pub(super) fn infer_binary(
        &mut self,
        id: Id<Expr>,
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
    ) -> TypeId {
        let error = self.u.table.error;
        let bool = self.u.table.bool;
        let widen_to = self.hints.expected_here.filter(|&ty| {
            op.is_arithmetic() && matches!(self.u.shallow_ty(ty), Ty::Int(_))
        });
        // `x == none` and `x != none` ask whether `x` holds a value.
        let against_none = matches!(op, BinOp::Equals | BinOp::NotEquals)
            && (matches!(self.ast.exprs[lhs], Expr::None)
                || matches!(self.ast.exprs[rhs], Expr::None));
        let (lhs_ty, rhs_ty) = if against_none {
            (self.infer_optional(lhs), self.infer_optional(rhs))
        } else if self.names.ambiguous_variants(lhs).is_some() {
            // `Arm == kind`: a variant several enums have is the one of the other side's enum.
            let rhs_ty = self.infer(rhs);
            self.hints.expected = Some(rhs_ty);
            (self.infer(lhs), rhs_ty)
        } else if self.names.ambiguous_variants(rhs).is_some() {
            let lhs_ty = self.infer(lhs);
            self.hints.expected = Some(lhs_ty);
            (lhs_ty, self.infer(rhs))
        } else {
            let shift = matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight);
            let lhs_ty = self.infer_widened(lhs, widen_to);
            let rhs_ty = self.infer_widened(rhs, widen_to.filter(|_| !shift));
            (lhs_ty, rhs_ty)
        };
        // `name + "!"`: text in quotes is a `string`, with its operators.
        self.text_as_string(lhs_ty);
        self.text_as_string(rhs_ty);
        if against_none {
            // An overloaded call not decided yet: only one giving an optional can be
            // `none`; a plain value would only fit by being wrapped.
            for ty in [lhs_ty, rhs_ty] {
                if self.u.var_kind(ty) == Some(VarKind::Any) {
                    self.decide_pending_by(ty, &|c, ret| {
                        matches!(c.u.shallow_ty(ret), Ty::Optional(_))
                    });
                }
            }
            if self.u.unify(lhs_ty, rhs_ty).is_err() {
                let ((optional, ty), none) = if matches!(self.ast.exprs[lhs], Expr::None) {
                    ((rhs, rhs_ty), lhs)
                } else {
                    ((lhs, lhs_ty), rhs)
                };
                self.errors.push(TypeError::NotOptional {
                    ty: self.describe(ty),
                    span: self.span(optional),
                });
                // Already reported: don't also say the `none` can't be inferred.
                *self.exprs.get_mut(none) = Some(error);
            }
            return bool;
        }
        // `x == 5` on an optional: true only if it holds 5.
        if matches!(op, BinOp::Equals | BinOp::NotEquals)
            && let Some((lhs_inner, rhs_inner)) = self.optional_operands(lhs_ty, rhs_ty)
        {
            // The values are compared, but errors name the types as written.
            let comparable = self.u.unify(lhs_inner, rhs_inner).is_ok();
            match self.operand_ok(op, lhs_inner) {
                Some(true) if comparable => {}
                None if comparable => self.deferred.ops.push((id, op, lhs_inner, rhs_inner)),
                // `name == "x"` of a `string?`: the values compare with `Eq`'s `eq`.
                Some(false) if comparable && self.trait_op(id, op, lhs_inner).is_some() => {}
                _ => self.invalid_operands(id, op, lhs_ty, rhs_ty),
            }
            return bool;
        }
        let lhs_ty = self.through_reference(lhs, lhs_ty);
        let rhs_ty = self.through_reference(rhs, rhs_ty);
        let (lhs_ty, rhs_ty) = self.widen_operands(op, (lhs, lhs_ty), (rhs, rhs_ty), widen_to);
        self.binary(id, op, lhs_ty, rhs_ty)
    }

    /// Operand `expr` of arithmetic whose result is expected to be `widen_to`: arithmetic
    /// inside it is done at that width too, so `byte << 8 | low` of `u8`s, where a `u16` is
    /// expected, keeps the bits shifted out of a `u8`.
    fn infer_widened(&mut self, expr: Id<Expr>, widen_to: Option<TypeId>) -> TypeId {
        if let Expr::Binary { op, .. } = self.ast.exprs[expr]
            && op.is_arithmetic()
        {
            self.hints.expected = widen_to;
        }
        self.infer(expr)
    }

    /// `a + b as u16` of a `u16` `a`: a conversion of one operand to the other's type, which
    /// widening might make needless. Not of both: without both, neither would be widened.
    pub(super) fn note_operand_casts(
        &mut self,
        lhs: Id<Expr>,
        lhs_ty: TypeId,
        rhs: Id<Expr>,
        rhs_ty: TypeId,
    ) {
        let cast = |c: &Self, e: Id<Expr>| matches!(c.ast.exprs[e], Expr::Cast { .. });
        if cast(self, lhs) == cast(self, rhs) || self.u.shallow(lhs_ty) != self.u.shallow(rhs_ty) {
            return;
        }
        let side = if cast(self, lhs) { lhs } else { rhs };
        self.note_cast_site(side, crate::CastSite::Operand);
    }

    /// `address as u12 + i as u12` as an index: the conversion of the distinct `address` to
    /// what it's made like, needless there, as `address + i as u12` is worked out the same.
    pub(super) fn note_unwrapped_in_index(&mut self, index: Id<Expr>) {
        let Expr::Binary { op, lhs, rhs } = self.ast.exprs[index] else {
            return;
        };
        if !op.is_arithmetic() || matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight) {
            return;
        }
        let cast_of = |c: &Self, e: Id<Expr>| match c.ast.exprs[e] {
            Expr::Cast { value, .. } => c.exprs[e].zip(c.exprs[value]),
            _ => None,
        };
        let (Some((left, _)), Some((right, _))) = (cast_of(self, lhs), cast_of(self, rhs)) else {
            return;
        };
        if self.u.shallow(left) != self.u.shallow(right) {
            return;
        }
        for side in [lhs, rhs] {
            let Some((to, from)) = cast_of(self, side) else {
                continue;
            };
            if let Some((_, _, inner)) = self.distinct_of(from)
                && self.u.shallow(inner) == self.u.shallow(to)
            {
                self.note_cast_site(side, crate::CastSite::Unwrap);
                return;
            }
        }
    }

    /// Integer operands of other types made one: each made `widen_to`, what the result is
    /// expected to be, where it's wider; then the narrower of the two made the wider. The
    /// amount a value is shifted by stays as it is.
    fn widen_operands(
        &mut self,
        op: BinOp,
        (lhs, mut lhs_ty): (Id<Expr>, TypeId),
        (rhs, mut rhs_ty): (Id<Expr>, TypeId),
        widen_to: Option<TypeId>,
    ) -> (TypeId, TypeId) {
        let int = |c: &Self, ty: TypeId| match c.u.shallow_ty(ty) {
            Ty::Int(int) => Some(*int),
            _ => None,
        };
        let shift = matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight);
        let widen = |c: &mut Self, expr: Id<Expr>, ty: &mut TypeId, to: TypeId| {
            if let (Some(from), Some(wide)) = (int(c, *ty), int(c, to))
                && from != wide
                && from.widens_to(wide)
            {
                let to = c.u.shallow(to);
                c.records.int_conversions.insert(expr, to);
                *ty = to;
            }
        };
        if let Some(to) = widen_to {
            for (side, ty) in [(lhs, lhs_ty), (rhs, rhs_ty)].into_iter().take(if shift { 1 } else { 2 }) {
                if matches!(self.ast.exprs[side], Expr::Cast { .. })
                    && self.u.shallow(ty) == self.u.shallow(to)
                {
                    self.note_cast_site(side, crate::CastSite::Operand);
                }
            }
            widen(self, lhs, &mut lhs_ty, to);
            if !shift {
                widen(self, rhs, &mut rhs_ty, to);
            }
        }
        if !shift && !matches!(op, BinOp::And | BinOp::Or) {
            self.note_operand_casts(lhs, lhs_ty, rhs, rhs_ty);
            let (l, r) = (lhs_ty, rhs_ty);
            widen(self, lhs, &mut lhs_ty, r);
            widen(self, rhs, &mut rhs_ty, l);
        }
        (lhs_ty, rhs_ty)
    }

    pub(super) fn infer_bit_not(&mut self, id: Id<Expr>, inner: Id<Expr>) -> TypeId {
        let ty = self.infer(inner);
        // `~5`: the bits of an integer, not a float.
        self.u.require_integer(ty);
        let shallow = self.u.shallow(ty);
        let integer = matches!(self.u.get(shallow), Ty::Int(_) | Ty::Error)
            || self.u.var_kind(shallow) == Some(VarKind::Integer);
        if !integer {
            self.errors.push(TypeError::CannotFlipBits {
                ty: self.describe(ty),
                span: self.span(id),
            });
            return self.u.table.error;
        }
        ty
    }

    pub(super) fn infer_neg(&mut self, id: Id<Expr>, inner: Id<Expr>) -> TypeId {
        let ty = self.infer(inner);
        if let Some(negated) = self.distinct_negated(id, ty) {
            return negated;
        }
        let shallow = self.u.shallow(ty);
        let negatable = match (self.u.get(shallow), self.u.var_kind(shallow)) {
            (Ty::Int(int), _) => int.is_signed(),
            (Ty::Float(_) | Ty::Error, _) => true,
            (_, Some(VarKind::Int | VarKind::Integer | VarKind::Float)) => true,
            _ => false,
        };
        if !negatable {
            // `-v` through an implementation of `Negate`.
            if let Some(output) = self.negate_impl(id, shallow) {
                return output;
            }
            self.errors.push(TypeError::CannotNegate {
                ty: self.describe(ty),
                span: self.span(id),
            });
            return self.u.table.error;
        }
        ty
    }

    /// What `-x` of a `ty` gives through `Negate`, if `ty` has it: recorded for `id`, with the
    /// trait's type arguments.
    pub(super) fn negate_impl(&mut self, id: Id<Expr>, ty: TypeId) -> Option<TypeId> {
        let trait_ = self.names.lang(som_lang::LangTrait::Negate)?;
        let output = match self.u.get(ty).clone() {
            // `T is Negate` is `T is Negate<T>`.
            Ty::Param(def) => self.names.bounds(def).contains(&trait_).then_some(ty)?,
            _ => {
                let u = &self.u;
                let (index, args) =
                    crate::impls::find_impl(&self.impls, &u.table, trait_, ty, &[], &|t| {
                        u.shallow(t)
                    })?;
                match self.impls[index].trait_args.first().copied() {
                    Some(output) => {
                        let subst = self.impls[index].subst(&args);
                        crate::impls::substitute(&mut self.u.table, output, &subst)
                    }
                    None => ty,
                }
            }
        };
        self.records
            .trait_ops
            .insert(id, som_lang::LangTrait::Negate);
        self.type_args.insert(id, vec![ty, output]);
        Some(output)
    }

    pub(super) fn binary(&mut self, id: Id<Expr>, op: BinOp, lhs: TypeId, rhs: TypeId) -> TypeId {
        if let Some(result) = self.distinct_binary(id, op, lhs, rhs) {
            return result;
        }
        let table = &self.u.table;
        let (error, bool, pointer) = (table.error, table.bool, table.pointer);

        // `n & 3`, `1 << k`: whole numbers written out there are integers, not floats.
        if op.is_bitwise() || matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight) {
            self.u.require_integer(lhs);
            self.u.require_integer(rhs);
        }

        if op == BinOp::Add && self.u.shallow(lhs) == pointer {
            let int = self.u.fresh(VarKind::Integer);
            if self.u.unify(int, rhs).is_err() {
                self.invalid_operands(id, op, lhs, rhs);
            }
            return pointer;
        }

        if matches!(op, BinOp::And | BinOp::Or) {
            if self.u.unify(lhs, bool).is_err() || self.u.unify(rhs, bool).is_err() {
                self.invalid_operands(id, op, lhs, rhs);
            }
            return bool;
        }

        // The shift amount can be any integer type.
        if matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight) {
            let amount = self.u.fresh(VarKind::Integer);
            if self.u.unify(amount, rhs).is_err() {
                self.invalid_operands(id, op, lhs, rhs);
                return error;
            }
            self.check_shift_width(id, op, lhs);
            match self.operand_ok(op, lhs) {
                Some(true) => {}
                Some(false) => self.invalid_operands(id, op, lhs, rhs),
                None => self.deferred.ops.push((id, op, lhs, lhs)),
            }
            return lhs;
        }

        // `[1, 2] == [1, 2]`: a collection nothing else decides is an array, compared as one.
        if matches!(op, BinOp::Equals | BinOp::NotEquals) {
            for side in [lhs, rhs] {
                if matches!(self.u.var_kind(side), Some(VarKind::Collection { .. }))
                    && let Some(array) = self.as_decided(side)
                {
                    let _ = self.u.unify(side, array);
                }
            }
        }
        // `"ab" * 3`, `money + money`: the operator trait's impl says what comes out.
        if let Some(lang) = op.lang_trait()
            && let Some(output) = self.operator_impl(id, lang, lhs, rhs)
        {
            return output;
        }

        // `"score: " + n`: an operand of another type than one whose operator is a trait's
        // method becomes that type, through `From`, as an argument would.
        let (mut lhs, mut rhs) = (lhs, rhs);
        if let Expr::Binary {
            lhs: left,
            rhs: right,
            ..
        } = self.ast.exprs[id]
            && let Some(lang) = op.lang_trait()
            && !self.u.could_fit(lhs, rhs)
        {
            let has_op = |c: &mut Self, ty: TypeId| {
                let ty = c.u.shallow(ty);
                matches!(c.u.get(ty), Ty::Struct(..)) && c.self_operator(ty, lang).is_some()
            };
            // As the operand is, before being read through: `r` of a `&i32` as a `&i32`.
            let own = |c: &Self, side: Id<Expr>, ty: TypeId| c.exprs[side].unwrap_or(ty);
            let (left_own, right_own) = (own(self, left, lhs), own(self, right, rhs));
            if has_op(self, lhs) && self.from_conversion(right, lhs, right_own) {
                rhs = lhs;
            } else if has_op(self, rhs) && self.from_conversion(left, rhs, left_own) {
                lhs = rhs;
            }
        }
        let result = if op.is_arithmetic() { lhs } else { bool };
        if self.u.unify(lhs, rhs).is_err() {
            self.invalid_operands(id, op, lhs, rhs);
            return if op.is_arithmetic() { error } else { bool };
        }
        // Values of a type implementing `Eq` compare with its `eq`, `Add` add with its `add`.
        if let Some(output) = self.trait_op(id, op, lhs) {
            return if op.is_arithmetic() { output } else { bool };
        }
        match self.operand_ok(op, lhs) {
            Some(true) => {}
            // `P { a: 1 } == P { a: 1 }`: whether it's `Eq` waits for what `1` is.
            Some(false)
                if matches!(self.u.shallow_ty(lhs), Ty::Struct(..)) && self.u.has_var(lhs) =>
            {
                self.deferred.ops.push((id, op, lhs, rhs))
            }
            Some(false) => self.invalid_operands(id, op, lhs, rhs),
            None => self.deferred.ops.push((id, op, lhs, rhs)),
        }
        result
    }

    /// `n << 8` of a `u8`: by a number written out, as many bits as `n`'s type has or more,
    /// so none are left. For `<<`, the fix converts `n` to a type wide enough first.
    fn check_shift_width(&mut self, id: Id<Expr>, op: BinOp, lhs: TypeId) {
        let Expr::Binary {
            lhs: value,
            rhs: amount,
            ..
        } = self.ast.exprs[id]
        else {
            return;
        };
        let (Expr::Int(n), Ty::Int(int)) = (&self.ast.exprs[amount], self.u.shallow_ty(lhs)) else {
            return;
        };
        let (n, int) = (*n, *int);
        let bits = int.bits();
        if n < bits as i128 {
            return;
        }
        let left = op == BinOp::ShiftLeft;
        let span = self.span(id);
        // `x <<= 8` is `x = x << 8`: there's no `x` of its own to convert.
        let compound = span.get_text().contains("<<=") || span.get_text().contains(">>=");
        let wider = (IntTy::ALL.iter().copied())
            .filter(|w| w.is_signed() == int.is_signed() && !w.is_pointer_sized())
            .filter(|w| w.bits() as i128 > n)
            .min_by_key(|w| w.bits());
        let fix = wider.filter(|_| left && !compound).map(|wide| {
            let at = self.span(value);
            let converted = format!("({} as {})", at.get_text(), wide.name());
            Fix::replace(msg!["convert it to a ", code(wide.name()), " first"], at, converted)
        });
        self.errors.push(TypeError::ShiftPastWidth {
            ty: int.name().to_string(),
            bits,
            amount: n,
            left,
            span,
            fix,
        });
    }

    /// A reference to a number, `bool`, `char` or struct is read through, however many there are: so
    /// `self * self` works for a `&i32`, `"arg: " + arg` for a `&string`, and `x % 2` for the
    /// `&&i32` a `where` on lent values gives.
    fn through_reference(&mut self, operand: Id<Expr>, ty: TypeId) -> TypeId {
        let mut to = self.u.shallow(ty);
        let mut depth = 0;
        while let Ty::Ref { to: inner, .. } = *self.u.get(to) {
            to = self.u.shallow(inner);
            depth += 1;
        }
        let readable = matches!(self.u.get(to), Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char)
            || matches!(
                self.u.var_kind(to),
                Some(VarKind::Int | VarKind::Integer | VarKind::Float | VarKind::Character { .. })
            )
            || matches!(self.u.get(to), Ty::Struct(..));
        if depth == 0 || !readable {
            return ty;
        }
        self.records.read_through.insert(operand, depth);
        to
    }

    /// Variants holding nothing: a number, really, which can be compared and converted to one.
    /// `self as File<Closed>` of a `File<Open>`: the same struct, given other values only for
    /// parameters none of its fields use, so it's the same fields, moved.
    fn restate(&mut self, found: TypeId, target: TypeId) -> bool {
        let (Ty::Struct(a, from), Ty::Struct(b, to)) = (
            self.u.shallow_ty(found).clone(),
            self.u.shallow_ty(target).clone(),
        ) else {
            return false;
        };
        let DefKind::Struct(s) = self.names.def(a).kind else {
            return false;
        };
        if a != b || from.len() != to.len() || self.ast.structs[s].is_enum() {
            return false;
        }
        let params = self.names.struct_params(s).to_vec();
        let fields = self.records.structs[s].clone();
        for ((&f, &t), &param) in from.iter().zip(&to).zip(&params) {
            if self.u.normalize(f) == self.u.normalize(t) {
                continue;
            }
            if fields.iter().any(|&field| self.mentions(field, param)) {
                return false;
            }
        }
        true
    }

    /// Whether `ty` is an `extern struct`: a pointer to what only C sees inside.
    pub(super) fn is_handle_ty(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Struct(def, _) => match self.names.def(*def).kind {
                DefKind::Struct(s) => self.ast.structs[s].handle,
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether `ty` is an enum whose variants hold nothing and have no numbers written for them: one that a number can be made into the variant of.
    pub(super) fn plain_enum_ty(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Struct(def, _) => match self.names.def(*def).kind {
                DefKind::Struct(s) => {
                    let strukt = &self.ast.structs[s];
                    strukt.is_enum() && !strukt.has_values() && strukt.variants().iter().all(|v| matches!(v.kind, som_ast::VariantKind::Unit))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether `ty` is an enum whose variants are numbers: one that says no type, or an integer.
    fn is_numbered_ty(&self, ty: &Ty) -> bool {
        let Ty::Struct(def, _) = ty else { return false };
        let DefKind::Struct(s) = self.names.def(*def).kind else { return false };
        let strukt = &self.ast.structs[s];
        strukt.is_enum()
            && strukt.value_ty.is_none_or(|ty| {
                matches!(self.ast.types[ty], TypeExpr::Primitive(p) if p.int().is_some())
            })
    }

    pub(super) fn is_plain_enum(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Struct(def, _) => match self.names.def(*def).kind {
                DefKind::Struct(s) => {
                    let s = &self.ast.structs[s];
                    s.is_enum() && s.payload().next().is_none()
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether `op` is defined on operands of type `ty`, or `None` if `ty` isn't known yet.
    pub(super) fn operand_ok(&self, op: BinOp, ty: TypeId) -> Option<bool> {
        if let Some(kind) = self.u.var_kind(ty) {
            return match kind {
                VarKind::Any => None,
                VarKind::Int | VarKind::Integer => Some(true),
                VarKind::Float => Some(!op.is_bitwise() && !op.integers_only()),
                VarKind::Collection { .. } | VarKind::Text => Some(false),
                // Compared, as a `char` or a byte: `c == 'a'`, `c < 'z'`.
                VarKind::Character { .. } => Some(op.is_comparison()),
            };
        }
        let ty = self.u.shallow_ty(ty);
        Some(match op {
            _ if matches!(ty, Ty::Error) => true,
            BinOp::Add | BinOp::Subtract | BinOp::Multiply | BinOp::Divide | BinOp::Modulo => {
                matches!(ty, Ty::Int(_) | Ty::Float(_))
            }
            BinOp::LessThan
            | BinOp::GreaterThan
            | BinOp::LessThanOrEqual
            | BinOp::GreaterThanOrEqual => {
                matches!(ty, Ty::Int(_) | Ty::Float(_) | Ty::Char)
            }
            BinOp::Equals | BinOp::NotEquals => {
                matches!(ty, Ty::Int(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::Pointer)
            }
            BinOp::And | BinOp::Or => matches!(ty, Ty::Bool),
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::ShiftLeft | BinOp::ShiftRight => {
                matches!(ty, Ty::Int(_))
            }
            // `+%`, `+|`: what they do past an end is only an integer's.
            _ => matches!(ty, Ty::Int(_)),
        })
    }
}
