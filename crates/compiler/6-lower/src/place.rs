use som_ast::{Expr, Id};
use som_mir::*;
use som_resolve::{DefId, DefKind};

use super::FnBuilder;

impl FnBuilder<'_, '_> {
    pub(super) fn place_ty(&mut self, place: &Place) -> TypeId {
        let mut ty = self.locals[place.local].ty;
        for &projection in &place.projection {
            // A field of a generic struct's copy that may not have been made yet.
            if let Ty::Struct(def, args) = self.l.mir.types.get(ty).clone()
                && !args.is_empty()
                && !self.l.mir.has_struct(def, &args)
                && let DefKind::Struct(s) = self.l.names.def(def).kind
            {
                self.l.struct_instance(s, args);
            }
            ty = (self.l.mir.project(ty, projection)).expect("places are built well-typed");
        }
        ty
    }

    /// An `out` parameter is a pointer to the caller's variable, and its name means what it
    /// points to.
    pub(super) fn variable(&self, def: DefId) -> Option<Place> {
        if let Some(place) = self.captures.get(&def) {
            return Some(place.clone());
        }
        let place = Place::local(*self.bindings.get(&def)?);
        Some(match self.l.names.def(def).kind {
            DefKind::Param { func, index } if self.l.ast.funcs[func].params[index].out => {
                place.project(Projection::Deref)
            }
            _ => place,
        })
    }

    /// A narrowed optional's place is the value it holds.
    pub(super) fn place(&mut self, expr: Id<Expr>) -> Place {
        let mut place = self.place_of(expr);
        if self.typed.is_narrowed(expr) {
            place = place.project(Projection::Field(1));
        }
        // `n` in `n.len` of a `&&string`: read through to the `&string`.
        for _ in 0..self.typed.derefs(expr) {
            place = place.project(Projection::Deref);
        }
        place
    }

    /// The place of `expr`, lent as `&expr`: a constant's is there for as long as the program runs, so that
    /// `words.get(1) else &""` can be kept.
    pub(super) fn lent_place(&mut self, expr: Id<Expr>) -> Place {
        let ast = self.l.ast;
        let constant = match &ast.exprs[expr] {
            Expr::Int(_) | Expr::Char(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Str(_) | Expr::Neg(_) | Expr::InPlace(_) => true,
            Expr::Var(_) => (self.typed.callee(expr, self.l.names))
                .is_some_and(|def| matches!(self.l.names.def(def).kind, DefKind::Const(_))),
            _ => false,
        };
        if !constant || self.typed.is_narrowed(expr) || self.typed.derefs(expr) > 0 {
            return self.place(expr);
        }
        let operand = self.operand(expr);
        let ty = self.expr_ty(expr);
        match operand {
            // What's dropped would be with each use of it. The text of a literal never is.
            Operand::Const(ref c) if self.l.is_copy(ty) || matches!(c.kind, ConstKind::Str(_)) => {
                let span = self.span(expr);
                self.fixed_place(operand, ty, span)
            }
            _ => self.into_place(operand, expr),
        }
    }

    /// Where `constant` is for as long as the program runs.
    pub(super) fn fixed_place(&mut self, constant: Operand, ty: TypeId, span: som_ast::Span) -> Place {
        let place = Place::local(self.new_fixed(ty, span.clone()));
        self.assign(place.clone(), Rvalue::Use(constant), span);
        place
    }

    /// Stored in a temporary if it isn't a place already.
    pub(super) fn place_of(&mut self, expr: Id<Expr>) -> Place {
        // A part of a variable the closure being built captures.
        if let Some(place) = self.capture_uses.get(&expr) {
            return place.clone();
        }
        let ast = self.l.ast;
        match &ast.exprs[expr] {
            Expr::Var(path) if path.int_limit().is_none() => {
                let def = (self.typed.callee(expr, self.l.names)).expect("checked programs are fully resolved");
                if let Some(place) = self.variable(def) {
                    return place;
                }
            }
            Expr::Field { object, .. } if !self.is_prop(expr) => {
                return self.field_place(expr, *object);
            }
            // `pair[0]` of a tuple: its field.
            Expr::Index { object, .. } if let Some(field) = self.typed.field(expr) => {
                return self.field_place_at(*object, field);
            }
            // `values[i]` of a slice or struct: what its `at` lends, or `at_mut` where it's
            // changed. The prover checked `i` is below its `len`.
            Expr::Index { object, index } if let Some(def) = self.typed.method(expr) => {
                let DefKind::Func(func) = self.l.names.def(def).kind else {
                    unreachable!("methods are functions")
                };
                let span = self.span(expr);
                let call = self.call(expr, func, Some(*object), &[*index]);
                let Rvalue::Call { func: instance, .. } = &call else {
                    unreachable!("a call")
                };
                let lent_ty = self.l.mir.funcs[*instance].ret;
                let lent = self.temp(lent_ty, span.clone());
                self.assign(Place::local(lent), call, span);
                return Place::local(lent).project(Projection::Deref);
            }
            Expr::Index { object, index } if self.typed.array_method(expr).is_none() => {
                return self.index_place(*object, *index);
            }
            Expr::Deref(inner) => return self.place(*inner).project(Projection::Deref),
            Expr::Propagate(optional) if self.is_optional(*optional) => {
                let span = self.span(expr);
                return self.propagated_place(*optional, span);
            }
            _ => {}
        }
        let operand = self.operand(expr);
        self.into_place(operand, expr)
    }

    fn field_place(&mut self, expr: Id<Expr>, object: Id<Expr>) -> Place {
        if let Some(steps) = self.typed.alias(expr) {
            return self.alias_place(object, steps.to_vec());
        }
        let index = self.typed.field(expr).expect("checked fields are resolved");
        self.field_place_at(object, index)
    }

    /// `v.x` of a `prop mut x = .components[0]`: `v.components[0]`.
    fn alias_place(&mut self, object: Id<Expr>, steps: Vec<som_typeck::AliasStep>) -> Place {
        use som_typeck::AliasStep;
        let mut steps = steps.into_iter();
        let Some(AliasStep::Field(first, _)) = steps.next() else {
            unreachable!("a `prop mut`'s place starts with a field of `self`")
        };
        let mut place = self.field_place_at(object, first);
        for step in steps {
            place = match step {
                AliasStep::Field(index, _) => place.project(Projection::Field(index)),
                // The prover showed it's in bounds where the property is defined.
                AliasStep::Index(n) => {
                    let usize = self.l.mir.types.usize;
                    let span = self.span(object);
                    let position = self.temp(usize, span.clone());
                    let at = Operand::Const(Const {
                        kind: ConstKind::Int(n as i128),
                        ty: usize,
                    });
                    self.assign(Place::local(position), Rvalue::Use(at), span);
                    place.project(Projection::Index(position))
                }
            };
        }
        place
    }

    /// Field `index` of `object`, through one reference or an `Rc<T>`.
    pub(super) fn field_place_at(&mut self, object: Id<Expr>, index: usize) -> Place {
        let mut object_ty = self.expr_ty(object);
        // `node.value` of a `Rc<Node>`: through the `&Node` its `get` lends.
        let mut place = if self.typed.is_shared_read(object) {
            let lent = self.shared_get(object);
            object_ty = self.body_local_ty(lent);
            Place::local(lent)
        } else {
            self.place(object)
        };
        // Fields are reachable through one reference.
        if let Ty::Ref { to, .. } = *self.l.mir.types.get(object_ty) {
            place = place.project(Projection::Deref);
            object_ty = to;
        }
        // An enum's common fields come right after its tag.
        let index = if self.is_enum(object_ty) {
            index + 1
        } else {
            index
        };
        place.project(Projection::Field(index))
    }

    /// `values[0]`, checked to be in bounds.
    fn index_place(&mut self, object: Id<Expr>, index: Id<Expr>) -> Place {
        let mut place = self.place(object);
        // Elements are reachable through one reference.
        let object_ty = self.expr_ty(object);
        let unproven = self.checks_unproven() && self.l.typed.unproven().indexes.contains(&index);
        let held = (unproven || self.checking_proofs()).then(|| self.proven_length(object_ty, &place)).flatten();
        if let Ty::Ref { .. } = *self.l.mir.types.get(object_ty) {
            place = place.project(Projection::Deref);
        }
        let span = self.span(index);
        let position = self.temp(self.l.mir.types.usize, span.clone());
        let at = self.operand(index);
        let index_ty = self.expr_ty(index);
        let written = at.clone();
        let at = self.usize_rvalue(at, index_ty);
        self.assign(Place::local(position), at, span.clone());
        if let Some(len) = held {
            let text = format!("{}[{}]", self.span(object).get_text(), span.get_text());
            match unproven {
                true => self.check_index(written, index_ty, &len, position, text, span),
                false => self.assert_index(written, index_ty, &len, position, text, span),
            }
        } else {
            assert!(!unproven, "checked: only an array or a slice is indexed by place");
        }
        place.project(Projection::Index(position))
    }
}
