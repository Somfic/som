//! Moving out of a reference in generic code: `*item` of a `&T`. The borrow checker sees each
//! instance, so it would only catch this once someone uses a type that moves; here it's an
//! error where it's written.

use som_ast::{Expr, Id, Stmt};
use som_lang::LangTrait;

use super::Checker;
use crate::error::TypeError;
use crate::ty::{Ty, TypeId};

impl Checker<'_> {
    pub(super) fn check_moves_out(&mut self, body: Id<Expr>) {
        self.moves_in(body, true);
    }

    /// `by_value`: what `id` gives is taken, rather than borrowed or assigned to.
    fn moves_in(&mut self, id: Id<Expr>, by_value: bool) {
        match &self.ast.exprs[id] {
            // An optional's `x?` is the value inside `x`, as a field is.
            Expr::Propagate(optional) if self.is_optional(*optional) => {
                if by_value && self.behind_reference(id) {
                    self.check_move_out(id);
                }
                self.moves_in(*optional, false);
            }
            Expr::Raise(message) | Expr::Propagate(message) => {
                self.moves_in(*message, true)
            }
            Expr::Recover { failable, body, .. } => {
                self.moves_in(*failable, true);
                self.moves_in(*body, by_value);
            }
            // Worked out on its own: it moves nothing of the function's.
            Expr::InPlace(_)
            | Expr::Hole
            | Expr::Type(_)
            | Expr::Impossible
            | Expr::Builtin
            | Expr::Int(_)
            | Expr::Char(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::Str(_)
            | Expr::None
            | Expr::Out(_) => {}
            // Taken inside a closure, a capture would move out of what the closure only reads.
            Expr::Var(_) => {
                if by_value
                    && let Some(def) = self.captured_root(id)
                    && let Some(ty) = self.exprs[id]
                    && !self.is_copy(ty)
                {
                    self.errors.push(TypeError::CaptureChanged {
                        name: self.names.def(def).name.to_string(),
                        span: self.span(id),
                        moved: true,
                        parallel: self.captured_by_loop(def),
                    });
                }
            }
            // Its body runs later: what it takes is checked against its captures.
            Expr::Closure { body, .. } => {
                self.open_closures.push(id);
                self.moves_in(*body, true);
                self.open_closures.pop();
            }
            // What's written into text is only read.
            Expr::Interpolated(parts) => {
                for &part in parts {
                    if let som_ast::Part::Value(value) = part {
                        self.moves_in(value, false);
                    }
                }
            }
            Expr::Deref(inner) => {
                if by_value {
                    self.check_move_out(id);
                }
                self.moves_in(*inner, false);
            }
            Expr::Field { object, .. } => {
                // A property is a call, giving a value of its own; its object is borrowed.
                let place = (self.records.methods.get(&id).is_none()
                    || self.records.aliases.contains_key(&id))
                    && self.records.array_methods.get(&id).is_none();
                if by_value && place && self.behind_reference(id) {
                    self.check_move_out(id);
                }
                self.moves_in(*object, false);
            }
            Expr::Index { object, index } => {
                if by_value && self.behind_reference(id) {
                    self.check_move_out(id);
                }
                self.moves_in(*object, false);
                self.moves_in(*index, true);
            }
            Expr::Borrow { expr, .. } => self.moves_in(*expr, false),
            Expr::Assign { target, value } => {
                self.moves_in(*target, false);
                self.moves_in(*value, true);
            }
            Expr::Array(items) => {
                for &item in items {
                    self.moves_in(item, true);
                }
            }
            Expr::Cast { value, .. } | Expr::TryCast { value, .. } | Expr::ArrayRepeat { value, .. } => {
                self.moves_in(*value, true)
            }
            Expr::Not(inner) | Expr::Neg(inner) | Expr::BitNot(inner) => {
                self.moves_in(*inner, true)
            }
            // Only read: said of what's in it, not taken out.
            Expr::Each(inner) => self.moves_in(*inner, false),
            Expr::Range { start, end, .. } => {
                for &bound in start.iter().chain(end) {
                    self.moves_in(bound, true);
                }
            }
            // A trait's operator borrows both sides: `a == b` is `eq(&a, &b)`. Comparing with
            // `none` only looks at whether there's a value.
            Expr::Binary { lhs, rhs, .. } => {
                let with_none = [*lhs, *rhs].iter().any(|&e| matches!(self.ast.exprs[e], Expr::None));
                let by_value = !self.records.trait_ops.contains_key(&id) && !with_none;
                self.moves_in(*lhs, by_value);
                self.moves_in(*rhs, by_value);
            }
            Expr::Call { args, .. } => {
                for &arg in args {
                    self.moves_in(arg, true);
                }
            }
            // Calling what the callee holds doesn't take it.
            Expr::CallValue { callee, args } => {
                self.moves_in(*callee, false);
                for &arg in args {
                    self.moves_in(arg, true);
                }
            }
            // An array's item that gives nothing: it's only done.
            Expr::MethodCall { .. } if let Some(&value) = self.records.chosen_matches.get(&id) => {
                self.moves_in(value, by_value);
            }
            // The receiver is taken only by a method whose `self` isn't a reference.
            Expr::MethodCall { receiver, args, .. } => {
                let takes_self = (self.records.methods.get(&id).copied())
                    .and_then(|def| match self.names.def(def).kind {
                        som_resolve::DefKind::Func(func) => {
                            self.sigs[func].params.first().copied()
                        }
                        _ => None,
                    })
                    .is_some_and(|self_ty| !matches!(self.u.shallow_ty(self_ty), Ty::Ref { .. }))
                    // `numbers.where(…)`: `numbers` is only lent, to its `iter`.
                    && !self.records.auto_iter.contains(receiver);
                self.moves_in(*receiver, takes_self);
                for &arg in args {
                    self.moves_in(arg, true);
                }
            }
            Expr::Construct { fields, base, .. } => {
                for &(_, value) in fields {
                    self.moves_in(value, true);
                }
                if let Some(base) = *base {
                    self.moves_in(base, true);
                }
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.moves_in_condition(*condition);
                self.moves_in(*then, by_value);
                self.moves_in(*otherwise, by_value);
            }
            Expr::Fallback { optional, fallback } => {
                self.moves_in(*optional, by_value);
                self.moves_in(*fallback, by_value);
            }
            // The arms' patterns decide what's taken; the borrow checker sees to that.
            // Over a generic enum's variants, in one instance: its copy for `T`'s enum.
            Expr::Match { .. } if let Some(&copy) = self.records.chosen_matches.get(&id) => {
                self.moves_in(copy, by_value);
            }
            Expr::Match { scrutinee, arms } => {
                self.moves_in(*scrutinee, false);
                for arm in arms {
                    self.moves_in(arm.body, by_value);
                }
            }
            Expr::Block { stmts, value } => {
                for &stmt in stmts {
                    self.moves_in_stmt(stmt);
                }
                if let Some(value) = value {
                    self.moves_in(*value, by_value);
                }
            }
        }
    }

    fn moves_in_stmt(&mut self, id: Id<Stmt>) {
        match &self.ast.stmts[id] {
            // `@for f in T`, checking one instance: its copy for `T`'s struct.
            Stmt::Expr(_) if let Some(&arm) = self.records.chosen_arms.get(&id) => {
                self.moves_in(arm, true)
            }
            // A constant's value is worked out on its own, while compiling.
            Stmt::Use(_)
            | Stmt::Const(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::Return(None) => {}
            Stmt::Let { value, .. } | Stmt::Expr(value) | Stmt::Return(Some(value)) => {
                self.moves_in(*value, true)
            }
            Stmt::Loop { body } => body.iter().for_each(|&s| self.moves_in_stmt(s)),
            Stmt::While { condition, body } => {
                self.moves_in_condition(*condition);
                body.iter().for_each(|&s| self.moves_in_stmt(s));
            }
            Stmt::For { iterable, body, .. } => {
                self.moves_in(*iterable, true);
                body.iter().for_each(|&s| self.moves_in_stmt(s));
            }
            // An `@if` checked for each instance: nothing's known of it here.
            Stmt::If { .. } if self.records.regions.contains(&id) => {}
            // `@if`: only the branch it picks is there.
            Stmt::If {
                then, otherwise, ..
            } if let Some(&holds) = self.records.settled_ifs.get(&id) => {
                let branch = if holds {
                    Some(then)
                } else {
                    otherwise.as_ref()
                };
                branch
                    .into_iter()
                    .flatten()
                    .for_each(|&s| self.moves_in_stmt(s));
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.moves_in_condition(*condition);
                then.iter().for_each(|&s| self.moves_in_stmt(s));
                otherwise
                    .iter()
                    .flatten()
                    .for_each(|&s| self.moves_in_stmt(s));
            }
        }
    }

    /// An `if`'s or a `while`'s condition: a `bool`, which copies, or an optional, which is only
    /// asked whether it has a value, `if .grouped { … }`. Neither is taken.
    fn moves_in_condition(&mut self, condition: Id<Expr>) {
        let tested = self.is_optional(condition);
        self.moves_in(condition, !tested);
    }

    fn behind_reference(&self, id: Id<Expr>) -> bool {
        match &self.ast.exprs[id] {
            Expr::Deref(_) => true,
            Expr::Field { object, .. } | Expr::Index { object, .. } => {
                self.is_reference(*object) || self.behind_reference(*object)
            }
            Expr::Propagate(optional) if self.is_optional(*optional) => {
                self.behind_reference(*optional)
            }
            _ => false,
        }
    }

    pub(super) fn is_optional(&self, id: Id<Expr>) -> bool {
        self.exprs[id].is_some_and(|ty| matches!(self.u.shallow_ty(ty), Ty::Optional(_)))
    }

    fn is_reference(&self, id: Id<Expr>) -> bool {
        self.exprs[id].is_some_and(|ty| matches!(self.u.shallow_ty(ty), Ty::Ref { .. }))
    }

    /// Only for types that may move because of a type parameter: the borrow checker sees the
    /// rest as they are.
    fn check_move_out(&mut self, id: Id<Expr>) {
        let Some(ty) = self.exprs[id] else {
            return;
        };
        if self.is_copy(ty) || !self.has_type_param(ty) {
            return;
        }
        let span = self.ast.exprs.span(id).clone();
        let fix = self.operator_fix(ty, LangTrait::Copy, None);
        self.errors.push(TypeError::MoveOutOfReference {
            place: span.get_text().to_string(),
            ty: self.describe(ty),
            span,
            fix,
        });
    }

    fn has_type_param(&self, ty: TypeId) -> bool {
        let ty = self.u.shallow(ty);
        match self.u.get(ty) {
            Ty::Param(_) => true,
            t => t.children().into_iter().any(|c| self.has_type_param(c)),
        }
    }
}
