use som_ast::{Expr, Id, Pattern, Stmt};
use som_resolve::{DefId, DefKind};

use super::Checker;
use crate::error::TypeError;
use crate::ty::Ty;

/// Why a place can't be changed.
pub(super) enum Immutable {
    Variable(DefId),
    Const(DefId),
    BehindSharedReference,
    /// What an `Rc<T>` shares: every copy sees it, so nothing changes it.
    Shared,
}

impl Checker<'_> {
    /// Reports it if the place `expr` can't be changed: assigned to, or with `borrow`, borrowed
    /// as `&mut`.
    pub(super) fn check_mutable(&mut self, expr: Id<Expr>, borrow: bool) {
        // Inside a closure, what it captures only reads: through a reference it holds too.
        if let Some(def) = self.captured_root(expr) {
            self.errors.push(TypeError::CaptureChanged {
                name: self.names.def(def).name.to_string(),
                span: self.span(expr),
                moved: false,
                parallel: self.captured_by_loop(def),
            });
            return;
        }
        if let Some(def) = self.changed_variable(expr) {
            self.records.changed.insert(def);
        }
        // `xs[i].x = 1`: through `at_mut`, which checks `xs` can change.
        let mut place = expr;
        loop {
            match self.ast.exprs[place] {
                Expr::Field { object, .. }
                    if !self.is_prop(place) && self.reference(object).is_none() =>
                {
                    place = object
                }
                Expr::Propagate(optional) if self.is_optional(optional) => place = optional,
                Expr::Index { .. } if self.records.methods.contains_key(&place) => {
                    self.index_mut(place);
                    return;
                }
                _ => break,
            }
        }
        let error = match self.immutable(expr) {
            // What a call gives, held by the parser for a `+=`: a value of its own, in no place.
            Some(Immutable::Variable(def)) if self.names.def(def).name.starts_with(' ') => {
                TypeError::InvalidAssignTarget {
                    span: self.span(expr),
                }
            }
            Some(Immutable::Variable(def)) => {
                let def = self.names.def(def);
                TypeError::NotMutable {
                    name: def.name.to_string(),
                    span: self.span(expr),
                    declared_at: def.span.clone(),
                    borrow,
                }
            }
            Some(Immutable::Const(def)) => {
                let def = self.names.def(def);
                TypeError::ConstChanged {
                    name: def.name.to_string(),
                    span: self.span(expr),
                    defined_at: def.span.clone(),
                    borrow,
                }
            }
            Some(Immutable::BehindSharedReference) => TypeError::BehindSharedReference {
                span: self.span(expr),
                borrow,
            },
            Some(Immutable::Shared) => TypeError::SharedChanged {
                span: self.span(expr),
                borrow,
            },
            None => return,
        };
        self.errors.push(error);
    }

    /// Why place `expr` can't be changed, if it can't. `out` parameters can: being filled in is
    /// what they're for. What isn't a place, like a call's result, is a fresh value.
    fn immutable(&self, expr: Id<Expr>) -> Option<Immutable> {
        match &self.ast.exprs[expr] {
            Expr::Var(_) => {
                let def = self.names.expr(expr)?;
                let mutable = match self.names.def(def).kind {
                    DefKind::Const(_) => return Some(Immutable::Const(def)),
                    DefKind::Local(stmt) => matches!(
                        self.ast.stmts[stmt],
                        Stmt::Let { mutable: true, .. } | Stmt::For { mutable: true, .. }
                    ),
                    DefKind::Param { func, index } => {
                        let param = &self.ast.funcs[func].params[index];
                        param.mutable || param.out
                    }
                    DefKind::Binding(pattern) => matches!(
                        self.ast.patterns[pattern],
                        Pattern::Binding { mutable: true, .. }
                    ),
                    DefKind::ClosureParam { .. } => false,
                    _ => true,
                };
                (!mutable).then_some(Immutable::Variable(def))
            }
            Expr::Field { .. } if self.is_prop(expr) => None,
            // What an `Rc<T>` shares is lent by its `get`: shared, never changed.
            Expr::Field { object, .. } | Expr::Index { object, .. }
                if self.records.shared.contains(object) =>
            {
                Some(Immutable::Shared)
            }
            // Through a reference, what counts is the reference: `&mut` allows it, even in a
            // variable that isn't `mut`.
            Expr::Field { object, .. } | Expr::Index { object, .. } => {
                match self.reference(*object) {
                    Some(true) => None,
                    Some(false) => Some(Immutable::BehindSharedReference),
                    None => self.immutable(*object),
                }
            }
            Expr::Deref(inner) => match self.reference(*inner) {
                Some(false) => Some(Immutable::BehindSharedReference),
                _ => None,
            },
            // The value inside an optional changes with it.
            Expr::Propagate(optional) if self.is_optional(*optional) => self.immutable(*optional),
            _ => None,
        }
    }

    /// The variable changing place `expr` changes, if it's one: `xs` of `xs[i].x`, but none for
    /// what's changed through a reference, `r.x` of a `&mut Point`.
    fn changed_variable(&self, expr: Id<Expr>) -> Option<DefId> {
        match &self.ast.exprs[expr] {
            Expr::Var(_) => self.names.expr(expr),
            Expr::Field { .. } if self.is_prop(expr) => None,
            Expr::Field { object, .. } | Expr::Index { object, .. } => {
                match self.reference(*object) {
                    Some(_) => None,
                    None => self.changed_variable(*object),
                }
            }
            Expr::Propagate(optional) if self.is_optional(*optional) => {
                self.changed_variable(*optional)
            }
            _ => None,
        }
    }

    /// The variable place `expr` is in, if one of the closures being checked captures it:
    /// `total` for `total.count`.
    pub(super) fn captured_root(&self, expr: Id<Expr>) -> Option<DefId> {
        let mut place = expr;
        loop {
            match &self.ast.exprs[place] {
                Expr::Field { object, .. } if !self.is_prop(place) => place = *object,
                Expr::Index { object, .. } | Expr::Deref(object) => place = *object,
                Expr::Propagate(optional) if self.is_optional(*optional) => place = *optional,
                Expr::Var(_) => break,
                _ => return None,
            }
        }
        let def = self.names.expr(place)?;
        (self.open_closures.iter())
            .any(|&closure| self.names.captures(closure).contains(&def))
            .then_some(def)
    }

    /// Whether the body of a `@parallel for` being checked is what captures `def`.
    pub(super) fn captured_by_loop(&self, def: DefId) -> bool {
        self.open_closures.iter().any(|&closure| {
            self.ast.parallel_bodies.contains(&closure)
                && self.names.captures(closure).contains(&def)
        })
    }

    /// Whether `expr` is a `&mut` reference, a `&` one, or not a reference.
    fn reference(&self, expr: Id<Expr>) -> Option<bool> {
        let ty = self.exprs[expr]?;
        match self.u.shallow_ty(ty) {
            Ty::Ref { mutable, .. } => Some(*mutable),
            _ => None,
        }
    }

    pub(super) fn is_place(&self, expr: Id<Expr>) -> bool {
        match &self.ast.exprs[expr] {
            Expr::Var(_) => self.names.expr(expr).is_none_or(|def| {
                matches!(
                    self.names.def(def).kind,
                    DefKind::Local(_)
                        | DefKind::Out(_)
                        | DefKind::Param { .. }
                        | DefKind::Binding(_)
                        | DefKind::ClosureParam { .. }
                        // One that can't change, reported as that.
                        | DefKind::Const(_)
                )
            }),
            // Through a reference, whatever gave it: `get(&mut s).n`, `xs.as_slice_mut()[i]`.
            Expr::Field { object, .. } => {
                !self.is_prop(expr) && (self.is_place(*object) || self.reference(*object).is_some())
            }
            Expr::Index { object, .. } => {
                self.is_place(*object) || self.reference(*object).is_some()
            }
            Expr::Deref(_) => true,
            Expr::Propagate(optional) => self.is_optional(*optional) && self.is_place(*optional),
            _ => false,
        }
    }
}
