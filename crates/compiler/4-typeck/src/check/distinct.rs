//! Distinct types, `type Color = distinct Vec3;`: a type of its own, made like another. It
//! has that type's operators, with itself in place of that type in what they take and give
//! (`colour * light` is a `Color`, `colour * 0.5` too, `colour * position` isn't anything); of
//! that type's methods, those its impl blocks `use` (`pub use Vec3::{mix, clamp};`), likewise;
//! and converts to and from it with `as`. It copies if that type does. Lowering makes it that
//! type: no other pass sees it.

use som_ast::{BinOp, Expr, Id};
use som_resolve::{DefId, DefKind};

use super::Checker;
use crate::error::TypeError;
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;

impl Checker<'_> {
    /// `ty` as a distinct type: which, and the type it's made like.
    pub(super) fn distinct_of(&mut self, ty: TypeId) -> Option<(TypeId, DefId, TypeId)> {
        let ty = self.u.shallow(ty);
        let Ty::Struct(def, args) = self.u.get(ty).clone() else {
            return None;
        };
        let inner = *self.distinct.get(&def)?;
        let inner = self.distinct_inner_of(def, &args, inner);
        Some((ty, def, inner))
    }

    /// Whether distinct type `def`'s impl blocks `use` the method `name` of the type it's
    /// made like.
    pub(super) fn uses_method(&self, def: DefId, name: &str) -> bool {
        (self.names.impls.iter())
            .filter(|i| i.owner == Some(def))
            .any(|i| i.uses.iter().any(|u| &*u.name == name))
    }

    /// `ty`, with distinct type `to` wherever the type it's made like, `from`, is.
    pub(super) fn with_distinct(&mut self, ty: TypeId, from: TypeId, to: TypeId) -> TypeId {
        let from = self.u.normalize(from);
        self.replaced(ty, from, to)
    }

    fn replaced(&mut self, ty: TypeId, from: TypeId, to: TypeId) -> TypeId {
        let ty = self.u.normalize(ty);
        // Alike rather than equal: what it's made like can have a call in a type not worked
        // out yet, `Vector<@channels(A), f32>`, so not be known in full this round.
        if ty == from || self.alike(ty, from) {
            return to;
        }
        let replaced = match self.u.get(ty).clone() {
            Ty::Ref { mutable, to: inner } => Ty::Ref {
                mutable,
                to: self.replaced(inner, from, to),
            },
            Ty::Optional(inner) => Ty::Optional(self.replaced(inner, from, to)),
            Ty::Array { element, len } => Ty::Array {
                element: self.replaced(element, from, to),
                len,
            },
            _ => return ty,
        };
        self.u.intern(replaced)
    }

    /// `a op b` where either is a distinct type: as the type it's made like, with the other
    /// the same distinct type or a number; what that gives, if it's the type it's made like,
    /// is the distinct type again. `None` if neither is.
    pub(super) fn distinct_binary(
        &mut self,
        id: Id<Expr>,
        op: BinOp,
        lhs: TypeId,
        rhs: TypeId,
    ) -> Option<TypeId> {
        let (left, right) = (self.distinct_of(lhs), self.distinct_of(rhs));
        let (ty, def, inner) = left.or(right)?;
        // Both of it: the same one, arguments and all, so a `Color<3, Linear>` doesn't add to a
        // `Color<3, Screen>` though both are made like a `Vec3`.
        if let (Some((l, ld, _)), Some((r, rd, _))) = (left, right)
            && ld == rd
            && self.u.unify(l, r).is_err()
        {
            self.invalid_operands(id, op, lhs, rhs);
            return Some(self.u.table.error);
        }
        let number = |c: &Self, t: TypeId| {
            matches!(c.u.shallow_ty(t), Ty::Int(_) | Ty::Float(_) | Ty::Error)
                || matches!(
                    c.u.var_kind(t),
                    Some(VarKind::Int | VarKind::Integer | VarKind::Float)
                )
        };
        let as_inner =
            |c: &mut Self, t: TypeId, other: Option<(TypeId, DefId, TypeId)>| -> Option<TypeId> {
                match other {
                    Some((_, d, i)) if d == def => Some(i),
                    Some(_) => None,
                    None if number(c, t) => Some(t),
                    // Not known yet: the same distinct type.
                    None if c.u.var_kind(t) == Some(VarKind::Any) => {
                        let _ = c.u.unify(t, ty);
                        Some(inner)
                    }
                    None => None,
                }
            };
        let (Some(mut l), Some(mut r)) = (as_inner(self, lhs, left), as_inner(self, rhs, right))
        else {
            self.invalid_operands(id, op, lhs, rhs);
            return Some(self.u.table.error);
        };
        // `address + offset` of a `u12` address and a `u8` offset: the offset widened.
        if let Expr::Binary {
            lhs: left_expr,
            rhs: right_expr,
            ..
        } = self.ast.exprs[id]
            && !matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight)
        {
            self.note_operand_casts(left_expr, lhs, right_expr, rhs);
            let int = |c: &Self, t: TypeId| match c.u.shallow_ty(t) {
                Ty::Int(int) => Some(*int),
                _ => None,
            };
            if let (Some(a), Some(b)) = (int(self, l), int(self, r))
                && a != b
            {
                if a.widens_to(b) {
                    let to = self.u.shallow(r);
                    self.records.int_conversions.insert(left_expr, to);
                    l = to;
                } else if b.widens_to(a) {
                    let to = self.u.shallow(l);
                    self.records.int_conversions.insert(right_expr, to);
                    r = to;
                }
            }
        }
        let result = self.binary(id, op, l, r);
        let inner_norm = self.u.normalize(inner);
        let result_norm = self.u.normalize(result);
        // Alike, as in `replaced`: the type it's made like may not be known in full this round.
        Some(if result_norm == inner_norm || self.alike(result_norm, inner_norm) {
            ty
        } else {
            result
        })
    }

    /// `-colour`: as the type it's made like, giving the distinct type again.
    pub(super) fn distinct_negated(&mut self, id: Id<Expr>, ty: TypeId) -> Option<TypeId> {
        let (distinct, _, inner) = self.distinct_of(ty)?;
        let negated = match self.u.shallow_ty(inner) {
            Ty::Int(_) | Ty::Float(_) => inner,
            _ => self.negate_impl(id, inner).unwrap_or(self.u.table.error),
        };
        let (a, b) = (self.u.normalize(negated), self.u.normalize(inner));
        Some(if a == b || self.alike(a, b) { distinct } else { negated })
    }

    /// Whether `from as to` converts between a distinct type and the type it's made like, or
    /// a number it's made like and another number.
    pub(super) fn distinct_cast(&mut self, from: TypeId, to: TypeId) -> bool {
        let inner_of = |c: &mut Self, t: TypeId| c.distinct_of(t).map(|(_, _, i)| i);
        let (f, t) = (inner_of(self, from), inner_of(self, to));
        if f.is_none() && t.is_none() {
            return false;
        }
        let f = f.unwrap_or(from);
        let t = t.unwrap_or(to);
        let (f, t) = (self.u.normalize(f), self.u.normalize(t));
        // A number written out, `27 as Format`, is one of the type it's made like.
        let literal = |c: &Self, ty: TypeId| {
            matches!(
                c.u.var_kind(ty),
                Some(VarKind::Int | VarKind::Integer | VarKind::Float)
            )
        };
        if literal(self, f) && matches!(self.u.shallow_ty(t), Ty::Int(_) | Ty::Float(_)) {
            let _ = self.u.unify(f, t);
        }
        let number = |c: &Self, ty: TypeId| {
            matches!(c.u.shallow_ty(ty), Ty::Int(_) | Ty::Float(_)) || literal(c, ty)
        };
        self.alike(f, t) || (number(self, f) && number(self, t))
    }

    /// Whether `a` and `b` are the same type, a part of either that isn't known yet matching
    /// anything: `Vector<{unknown}, f32>`, of a call in a type not worked out yet.
    fn alike(&self, a: TypeId, b: TypeId) -> bool {
        let (a, b) = (self.u.shallow(a), self.u.shallow(b));
        match (self.u.get(a), self.u.get(b)) {
            _ if a == b => true,
            (Ty::Error, _) | (_, Ty::Error) => true,
            (x, y) => (x.zip_children(y))
                .is_some_and(|pairs| pairs.into_iter().all(|(x, y)| self.alike(x, y))),
        }
    }

    /// `colour.mix(other, 0.5)` of `pub use Vec3::{mix};`: the method of the type it's made
    /// like, called on that, with the distinct type for that type in what else it takes and
    /// what it gives.
    pub(super) fn delegated_call(
        &mut self,
        id: Id<Expr>,
        receiver: Id<Expr>,
        distinct: TypeId,
        called_on: TypeId,
        inner: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> TypeId {
        let outer = self.delegating.replace((inner, distinct));
        let result = self.method_call_on(id, receiver, called_on, method, args, None);
        self.delegating = outer;
        result
    }

    /// Each distinct type's parameters and their defaults, before any type naming one is
    /// lowered.
    pub(super) fn note_distinct_params(&mut self) {
        for (alias, def) in self.own_aliases() {
            if alias.distinct && !alias.generics.is_empty() {
                let params = self.names.alias_params(def).to_vec();
                let defaults = alias.generics.iter().map(|g| g.default).collect();
                self.distinct_params.insert(def, (params, defaults));
            }
        }
    }

    /// `ty`'s distinct type `def` made like `inner`, with its arguments: `Vector<4, f32>` of
    /// `Color<4>`.
    pub(super) fn distinct_inner_of(
        &mut self,
        def: DefId,
        args: &[TypeId],
        inner: TypeId,
    ) -> TypeId {
        let Some((params, _)) = self.distinct_params.get(&def) else {
            return inner;
        };
        let subst: Vec<(DefId, TypeId)> =
            params.iter().copied().zip(args.iter().copied()).collect();
        self.substitute(inner, &subst)
    }

    /// Each distinct type's inner type, worked out before any use of it; and the methods its
    /// impl blocks `use`, each one the type it's made like has.
    pub(super) fn check_distinct_types(&mut self) {
        for (_, def) in self.own_aliases() {
            if let DefKind::Distinct { ty } = self.names.def(def).kind {
                self.expanding.push(def);
                let inner = self.lower(ty);
                self.expanding.pop();
                self.distinct.insert(def, inner);
                let params = self.names.alias_params(def).to_vec();
                self.impls.made_like.insert(def, (params, inner));
                let inner_ty = self.u.shallow_ty(inner).clone();
                if matches!(inner_ty, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char) {
                    self.impls.distinct_primitives.insert(def, inner_ty);
                }
            }
        }
        let impls: Vec<_> = (self.own_impls().into_iter())
            .map(|(id, _)| &self.names.impls[id])
            .filter_map(|i| Some((i.owner?, i.uses.clone())))
            .filter(|(_, uses)| !uses.is_empty())
            .collect();
        for (owner, uses) in impls {
            let Some(&inner) = self.distinct.get(&owner) else {
                for name in uses {
                    self.errors.push(TypeError::UsesWithoutDistinct {
                        ty: self.names.def(owner).name.to_string(),
                        span: name.span.clone(),
                    });
                }
                continue;
            };
            let inner_owner = match self.u.shallow_ty(inner) {
                Ty::Struct(d, _) => Some(*d),
                _ => self.primitive_owner(inner),
            };
            for name in uses {
                let has = inner_owner.is_some_and(|o| self.names.method(o, &name.name).is_some());
                if !has {
                    self.errors.push(TypeError::UnknownMethod {
                        ty: self.describe(inner),
                        method: name.name.to_string(),
                        span: name.span.clone(),
                        methods: Vec::new(),
                        props: Vec::new(),
                        fields: Vec::new(),
                        bare_call: None,
                    });
                }
            }
        }
    }
}
