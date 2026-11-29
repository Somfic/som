//! `x += y`, and `x = x + y`, of a type implementing `AddTo`: `y` added to `x` where it is,
//! `add_to(&mut x, &y)`, rather than a new value made and `x`'s dropped. A `string` is then
//! appended to in place, not copied each time.

use som_ast::{BinOp, Expr, Id, Part, Span};
use som_lang::LangTrait;
use som_mir::*;
use som_resolve::DefId;
use som_typeck::traits::find_impl;

use super::FnBuilder;

impl FnBuilder<'_, '_> {
    /// Lowers `target = value` as calls to `add_to`, if `value` is `target + a + b …` of a
    /// type implementing `AddTo`, each step that type plus that type, and nothing added
    /// reads `target`'s variable. Whether it did.
    pub(super) fn add_in_place(&mut self, target: Id<Expr>, value: Id<Expr>, span: Span) -> bool {
        let ast = self.l.ast;
        // What's added, first first: `x + a + b` is `(x + a) + b`.
        let mut added = Vec::new();
        let mut at = value;
        while let Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } = ast.exprs[at]
        {
            if self.typed.operator_trait(at) != Some(LangTrait::Add) {
                return false;
            }
            added.push((at, rhs));
            at = lhs;
        }
        added.reverse();
        let Some(root) = self.root_var(target) else {
            return false;
        };
        if added.is_empty() || !self.same_place(at, target) {
            return false;
        }
        let ty = self.expr_ty(target);
        let typed = self.typed.clone();
        let plain = |s: &Self, side: Id<Expr>| {
            typed.conversion(side).is_none() && typed.read_through(side) == 0 && !s.is_prop(side)
        };
        for &(sum, rhs) in &added {
            if self.expr_ty(sum) != ty
                || self.expr_ty(rhs) != ty
                || !plain(self, rhs)
                || self.may_read(rhs, root)
            {
                return false;
            }
        }
        let Some(trait_) = self.l.names.lang(LangTrait::AddTo) else {
            return false;
        };
        if find_impl(&self.typed.impls, &self.l.mir.types, trait_, ty, &[], &|t| t).is_none() {
            return false;
        }
        let method = self.l.trait_method(trait_, LangTrait::AddTo.method().expect("a method"));
        let func = self.l.instance(method, vec![ty]);
        let unit = self.l.mir.types.unit;
        for (_, rhs) in added {
            // What's added first, as `x + y` works it out before adding.
            let other = self.place(rhs);
            let shared = self.l.mir.types.intern(Ty::Ref { mutable: false, to: ty });
            let other_ref = self.temp(shared, span.clone());
            let borrow = Rvalue::Ref { mutable: false, place: other };
            self.assign(Place::local(other_ref), borrow, span.clone());

            let place = self.place(target);
            let exclusive = self.l.mir.types.intern(Ty::Ref { mutable: true, to: ty });
            let target_ref = self.temp(exclusive, span.clone());
            let borrow = Rvalue::Ref { mutable: true, place };
            self.assign(Place::local(target_ref), borrow, span.clone());

            let args = vec![
                Operand::Copy(Place::local(target_ref)),
                Operand::Copy(Place::local(other_ref)),
            ];
            let done = self.temp(unit, span.clone());
            self.assign(Place::local(done), Rvalue::Call { func, args }, span.clone());
        }
        true
    }

    /// The variable `expr` is, or is a field of: `x` of `x` and `x.name.first`.
    fn root_var(&self, expr: Id<Expr>) -> Option<DefId> {
        if self.typed.is_narrowed(expr) || self.typed.derefs(expr) != 0 || self.is_prop(expr) {
            return None;
        }
        match &self.l.ast.exprs[expr] {
            Expr::Var(path) if path.int_limit().is_none() => self.l.names.expr(expr),
            Expr::Field { object, .. } => self.root_var(*object),
            _ => None,
        }
    }

    /// Whether `a` and `b` are the same variable, or the same field of it.
    fn same_place(&self, a: Id<Expr>, b: Id<Expr>) -> bool {
        if self.root_var(a).is_none() || self.root_var(a) != self.root_var(b) {
            return false;
        }
        let ast = self.l.ast;
        match (&ast.exprs[a], &ast.exprs[b]) {
            (Expr::Var(_), Expr::Var(_)) => true,
            (
                Expr::Field { object: x, field: f },
                Expr::Field { object: y, field: g },
            ) => f.name == g.name && self.same_place(*x, *y),
            _ => false,
        }
    }

    /// Whether working out `expr` may read variable `var`: anything it can't see through
    /// may, so `x += f(x)` and a closure using `x` are added as `x + …` is.
    fn may_read(&self, expr: Id<Expr>, var: DefId) -> bool {
        let ast = self.l.ast;
        let any = |exprs: &[Id<Expr>]| exprs.iter().any(|&e| self.may_read(e, var));
        match &ast.exprs[expr] {
            Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Char(_) | Expr::Str(_) => false,
            Expr::Var(_) => self.l.names.expr(expr).is_none_or(|def| def == var),
            Expr::Field { object, .. } => self.may_read(*object, var),
            Expr::Binary { lhs, rhs, .. } => any(&[*lhs, *rhs]),
            Expr::Not(e) | Expr::Neg(e) | Expr::BitNot(e) | Expr::Deref(e) => self.may_read(*e, var),
            Expr::Cast { value, .. } => self.may_read(*value, var),
            Expr::Borrow { expr, .. } => self.may_read(*expr, var),
            Expr::Index { object, index } => any(&[*object, *index]),
            Expr::Call { args, .. } => any(args),
            Expr::MethodCall { receiver, args, .. } => {
                self.may_read(*receiver, var) || any(args)
            }
            Expr::Interpolated(parts) => parts.iter().any(|part| match part {
                Part::Text(e) | Part::Value(e) => self.may_read(*e, var),
            }),
            _ => true,
        }
    }
}
