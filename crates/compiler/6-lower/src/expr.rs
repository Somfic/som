use som_ast::{BinOp, Expr, Id, Span, Stmt};
use som_mir::*;
use som_resolve::{DefId, DefKind};
use som_typeck::Value;

use super::FnBuilder;

impl FnBuilder<'_, '_> {
    /// A constant or a read of a place. Where a slice is expected, a reference to an array
    /// becomes one; where an optional is expected, a value is wrapped in one.
    pub(super) fn operand(&mut self, expr: Id<Expr>) -> Operand {
        let typed = self.typed.clone();
        // Where a `T!` is expected: the `T` it's made first, then held.
        if typed.is_ok_wrapped(expr) {
            let rvalue = self.rvalue(expr);
            let ty = self.used_ty(expr);
            return self.temp_read(ty, rvalue, self.span(expr));
        }
        if let Some(to) = typed.int_conversion(expr) {
            let value = self.operand_unwrapped(expr);
            let from = self.expr_ty(expr);
            return self.int_converted(expr, value, from, to);
        }
        if let Some((method, type_args)) = typed.conversion(expr) {
            return self.convert(expr, method, type_args.to_vec());
        }
        if typed.is_fn_pointer(expr) {
            return self.address_of(expr);
        }
        if typed.is_lent_text(expr) {
            return self.lent_text(expr);
        }
        if typed.made_any(expr).is_some() {
            let value = self.operand_unwrapped(expr);
            return self.made_any(expr, value);
        }
        if !typed.is_wrapped(expr) && typed.sliced_to(expr).is_none() && !typed.is_downgraded(expr)
        {
            return self.operand_unwrapped(expr);
        }
        let rvalue = self.rvalue(expr);
        let ty = self.used_ty(expr);
        self.temp_read(ty, rvalue, self.span(expr))
    }

    /// `"/"` where a `&string` is expected: a reference to it.
    fn lent_text(&mut self, expr: Id<Expr>) -> Operand {
        let to = self.expr_ty(expr);
        let ty = self.l.mir.types.intern(Ty::Ref { mutable: false, to });
        let text = self.operand_unwrapped(expr);
        let span = self.span(expr);
        let place = self.fixed_place(text, to, span.clone());
        self.temp_read(ty, Rvalue::Ref { mutable: false, place }, span)
    }

    /// `is_even` where a `fn(&i32) -> bool` is expected: the address of the function its
    /// type names.
    pub(super) fn address_of(&mut self, expr: Id<Expr>) -> Operand {
        // Worked out for what doing so does; a function's own type holds nothing.
        self.operand_unwrapped(expr);
        let item = self.expr_ty(expr);
        // A closure that captures nothing: its body as a function of its own.
        let id = (self.l.fn_item_instance(item))
            .or_else(|| self.l.closure_function(item))
            .expect("only a function's own type, or a closure's, has an address");
        let function = &self.l.mir.funcs[id];
        let ty = Ty::Fn {
            params: function.params.clone(),
            ret: function.ret,
        };
        let ty = self.l.mir.types.intern(ty);
        self.constant(ConstKind::Func(id), ty)
    }

    /// `expr` passed to `From::from`, `method`.
    fn convert(&mut self, expr: Id<Expr>, method: DefId, type_args: Vec<TypeId>) -> Operand {
        let span = self.span(expr);
        let array = self.operand_unwrapped(expr);
        let id = self.converting(method, type_args);
        let ty = self.l.mir.funcs[id].ret;
        let call = Rvalue::Call {
            func: id,
            args: vec![array],
        };
        let converted = self.temp_read(ty, call, span.clone());
        if !self.typed.is_wrapped(expr) {
            return converted;
        }
        // Where a `List<i32>?` is expected: the list, then the optional holding it.
        let optional = self.l.mir.types.intern(Ty::Optional(ty));
        self.temp_read(optional, Rvalue::Some(converted), span)
    }

    /// The function `method` of these type arguments, which converts a value.
    fn converting(&mut self, method: DefId, type_args: Vec<TypeId>) -> FuncId {
        let DefKind::Func(func) = self.l.names.def(method).kind else {
            unreachable!("methods are functions")
        };
        let type_args = type_args.into_iter().map(|t| self.ty(t)).collect();
        self.l.instance(func, type_args)
    }

    /// Like `operand`, but an enum whose variants hold nothing is the number its tag is:
    /// what `==` compares and `as` converts.
    pub(super) fn number(&mut self, expr: Id<Expr>) -> Operand {
        let ty = self.expr_ty(expr);
        // `self * self` of a `&i32`: the numbers it refers to, through each reference.
        let depth = self.typed.read_through(expr);
        if depth > 0 {
            let (mut place, mut to) = (self.place(expr), ty);
            for _ in 0..depth {
                let Ty::Ref { to: inner, .. } = *self.l.mir.types.get(to) else {
                    unreachable!("checked: only references are read through")
                };
                (place, to) = (place.project(Projection::Deref), inner);
            }
            let value = self.read(place, to);
            return match self.typed.int_conversion(expr) {
                Some(int) => self.int_converted(expr, value, to, int),
                None => value,
            };
        }
        if !self.is_enum(ty) {
            return self.operand(expr);
        }
        let tag = self.place(expr).project(Projection::Field(0));
        // Makes sure the enum's copy, and so its tag, exists.
        self.place_ty(&tag);
        Operand::Copy(tag)
    }

    /// Integer `value` of `expr`, a `from`, as the wider or narrower integer type `to` it's used as.
    fn int_converted(
        &mut self,
        expr: Id<Expr>,
        value: Operand,
        from: TypeId,
        to: som_typeck::TypeId,
    ) -> Operand {
        let ty = self.ty(to);
        let unproven = self.checks_unproven() && self.l.typed.unproven().conversions.contains(&expr);
        let cast = Rvalue::Cast { operand: value.clone(), ty };
        let converted = self.temp_read(ty, cast, self.span(expr));
        if unproven {
            self.check_conversion(expr, value, from, &converted, ty);
        }
        converted
    }

    pub(super) fn is_enum(&self, ty: TypeId) -> bool {
        match self.l.mir.types.get(ty) {
            Ty::Struct(def, _) => matches!(
                self.l.names.def(*def).kind,
                DefKind::Struct(s) if self.l.ast.structs[s].is_enum()
            ),
            _ => false,
        }
    }

    /// Made a slice or wrapped in an optional where that's what's expected.
    pub(super) fn rvalue(&mut self, expr: Id<Expr>) -> Rvalue {
        let typed = self.typed.clone();
        if typed.is_ok_wrapped(expr) {
            let ok = self.used_ty_unwrapped(expr);
            let value = self.operand_not_ok_wrapped(expr);
            return self.ok_wrapped(value, ok);
        }
        self.rvalue_not_ok_wrapped(expr)
    }

    fn rvalue_not_ok_wrapped(&mut self, expr: Id<Expr>) -> Rvalue {
        let typed = self.typed.clone();
        if typed.int_conversion(expr).is_some()
            || typed.conversion(expr).is_some()
            || typed.is_fn_pointer(expr)
            || typed.is_lent_text(expr)
            || typed.made_any(expr).is_some()
        {
            return Rvalue::Use(self.operand_not_ok_wrapped(expr));
        }
        // A `&mut T` where a `&T` is expected: `&*r`, lending what it refers to.
        if typed.is_downgraded(expr) {
            let source = self.operand_unwrapped(expr);
            let place = self.into_place(source, expr);
            self.used_ty(expr);
            return Rvalue::Ref {
                mutable: false,
                place: place.project(Projection::Deref),
            };
        }
        let sliced = typed.sliced_to(expr).map(|ty| self.ty(ty));
        let value = match sliced {
            Some(slice) => {
                let span = self.span(expr);
                let source = self.operand_unwrapped(expr);
                // A `&mut` variable is lent, not moved: `&mut *r` becomes the slice.
                let source_ty = self.expr_ty(expr);
                let source = self.reborrow(source, source_ty, span);
                Rvalue::Cast {
                    operand: source,
                    ty: slice,
                }
            }
            None if typed.is_wrapped(expr) => {
                self.used_ty(expr);
                return Rvalue::Some(self.operand_unwrapped(expr));
            }
            None => return self.rvalue_unwrapped(expr),
        };
        if !typed.is_wrapped(expr) {
            return value;
        }
        let slice = sliced.expect("handled above");
        let temp = self.temp(slice, self.span(expr));
        self.assign(Place::local(temp), value, self.span(expr));
        self.used_ty(expr);
        Rvalue::Some(Operand::Move(Place::local(temp)))
    }

    /// The type `expr` has where it's used: made a slice, or wrapped in an optional, and
    /// then perhaps in a `T!`.
    pub(super) fn used_ty(&mut self, expr: Id<Expr>) -> TypeId {
        let ty = self.used_ty_unwrapped(expr);
        match self.typed.is_ok_wrapped(expr) {
            true => self.outcome_of(ty),
            false => ty,
        }
    }

    /// `expr`'s operand as made where it's used, but not held in a `T!`.
    fn operand_not_ok_wrapped(&mut self, expr: Id<Expr>) -> Operand {
        let typed = self.typed.clone();
        if let Some(to) = typed.int_conversion(expr) {
            let value = self.operand_unwrapped(expr);
            let from = self.expr_ty(expr);
            return self.int_converted(expr, value, from, to);
        }
        if let Some((method, type_args)) = typed.conversion(expr) {
            return self.convert(expr, method, type_args.to_vec());
        }
        if typed.is_fn_pointer(expr) {
            return self.address_of(expr);
        }
        if typed.is_lent_text(expr) {
            return self.lent_text(expr);
        }
        if typed.made_any(expr).is_some() {
            let value = self.operand_unwrapped(expr);
            return self.made_any(expr, value);
        }
        if !typed.is_wrapped(expr) && typed.sliced_to(expr).is_none() && !typed.is_downgraded(expr)
        {
            return self.operand_unwrapped(expr);
        }
        let rvalue = self.rvalue_not_ok_wrapped(expr);
        let ty = self.used_ty_unwrapped(expr);
        self.temp_read(ty, rvalue, self.span(expr))
    }

    fn used_ty_unwrapped(&mut self, expr: Id<Expr>) -> TypeId {
        if self.typed.is_fn_pointer(expr) {
            let item = self.expr_ty(expr);
            let id = self
                .l
                .fn_item_instance(item)
                .expect("a function's own type");
            let function = &self.l.mir.funcs[id];
            let ty = Ty::Fn {
                params: function.params.clone(),
                ret: function.ret,
            };
            return self.l.mir.types.intern(ty);
        }
        if let Some(any_ty) = self.typed.made_any(expr) {
            return self.ty(any_ty);
        }
        if let Some(int) = self.typed.int_conversion(expr) {
            return self.ty(int);
        }
        let typed = self.typed.clone();
        let ty = match (typed.sliced_to(expr), typed.conversion(expr)) {
            (Some(slice), _) => self.ty(slice),
            (None, Some((method, type_args))) => {
                let id = self.converting(method, type_args.to_vec());
                self.l.mir.funcs[id].ret
            }
            (None, None) => self.expr_ty(expr),
        };
        // `&mut T` used as a `&T`.
        let ty = match *self.l.mir.types.get(ty) {
            Ty::Ref { mutable: true, to } if self.typed.is_downgraded(expr) => {
                self.l.mir.types.intern(Ty::Ref { mutable: false, to })
            }
            _ => ty,
        };
        if self.typed.is_wrapped(expr) {
            self.l.mir.types.intern(Ty::Optional(ty))
        } else {
            ty
        }
    }

    /// The place `operand` reads, or a temporary holding the constant `expr` gave.
    pub(super) fn into_place(&mut self, operand: Operand, expr: Id<Expr>) -> Place {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => place,
            constant => {
                let ty = self.expr_ty(expr);
                let span = self.span(expr);
                let temp = self.temp(ty, span.clone());
                self.assign(Place::local(temp), Rvalue::Use(constant), span);
                Place::local(temp)
            }
        }
    }

    pub(super) fn operand_unwrapped(&mut self, expr: Id<Expr>) -> Operand {
        let ast = self.l.ast;
        let ty = self.expr_ty(expr);
        let span = self.span(expr);

        match &ast.exprs[expr] {
            Expr::Int(n) => self.constant(ConstKind::Int(*n), ty),
            // Its number: a `char`'s, or a byte's where it's an ASCII `u8`.
            Expr::Char(c) => self.constant(ConstKind::Int(*c as i128), ty),
            Expr::Float(x) => self.constant(ConstKind::Float(*x), ty),
            Expr::Bool(b) => self.constant(ConstKind::Bool(*b), ty),
            Expr::Str(s) => self.constant(ConstKind::Str(s.to_string()), ty),
            Expr::None => self.constant(ConstKind::Zeroed, ty),
            Expr::Hole => unreachable!("programs with parse errors are never lowered"),
            Expr::Type(_) => unreachable!("types are only compared in `@if`s, worked out"),
            // `@const f(x)`: like a constant's name, worked out while compiling if it runs code.
            Expr::InPlace(c) if som_resolve::const_runs_code(ast, self.l.names, *c) => {
                let init = self.l.init(*c, self.owner.clone());
                // `@panic("why")`: compiling stops there, so nothing after it runs.
                let flow = som_ast::Flow { ast, settled: &*self.typed };
                // Not in another constant's value, which running this one is part of.
                if self.func.is_some() && flow.expr_leaves(ast.consts[*c].value) {
                    self.terminate(TerminatorKind::Unreachable, span);
                    self.current = self.new_block();
                }
                self.constant(ConstKind::Pending(init), ty)
            }
            Expr::InPlace(c) => self.operand(ast.consts[*c].value),
            // `usize::MAX`: a number, which C writes as the target's own for `usize`.
            Expr::Var(path) if let Some((_, value)) = path.int_limit() => {
                self.constant(ConstKind::Int(value), ty)
            }
            Expr::Var(_) => self.var(expr, ty, span),
            Expr::Field { .. } | Expr::Deref(_) | Expr::Index { .. } if !self.is_prop(expr) => {
                let place = self.place(expr);
                self.read_at(place, ty, span)
            }
            Expr::Assign { target, value } => {
                if self.add_in_place(*target, *value, span.clone()) {
                    let unit = self.l.mir.types.unit;
                    return self.constant(ConstKind::Unit, unit);
                }
                let mut value = self.operand(*value);
                // `a[i] = a[j]`: what's read through a reference is read before the target is
                // borrowed to be written, as the value's worked out first.
                if let Operand::Copy(read) = &value
                    && read.projection.contains(&Projection::Deref)
                {
                    let ty = self.place_ty(&read.clone());
                    value = self.temp_copy(ty, Rvalue::Use(value), span.clone());
                }
                let place = self.place(*target);
                self.assign(place, Rvalue::Use(value), span);
                let unit = self.l.mir.types.unit;
                self.constant(ConstKind::Unit, unit)
            }
            Expr::Block { stmts, value } => self.block(stmts, *value, ty, span),
            Expr::Binary {
                op: op @ (BinOp::And | BinOp::Or),
                lhs,
                rhs,
            } => self.short_circuit(*op, *lhs, *rhs, ty, span),
            Expr::Fallback { optional, fallback } => {
                let given = self.expr_ty(*optional);
                match self.outcome_inner(given) {
                    Some(_) => self.failable_fallback(*optional, None, *fallback, ty, span),
                    None => self.fallback(*optional, *fallback, ty, span),
                }
            }
            Expr::Recover {
                failable,
                error,
                body,
            } => self.failable_fallback(*failable, Some(*error), *body, ty, span),
            Expr::Propagate(value) if self.is_optional(*value) => {
                let place = self.propagated_place(*value, span.clone());
                self.read_held(*value, place, ty, span)
            }
            Expr::Propagate(value) => self.propagate(*value, ty, span),
            // Over a generic enum's variants: the copy for this instance's `T`.
            // An array's item that gives nothing: only it, with nothing added.
            Expr::Match { .. } | Expr::Construct { .. } | Expr::MethodCall { .. }
                if let Some(copy) = self.typed.chosen_match(expr) =>
            {
                self.operand(copy)
            }
            Expr::Match { scrutinee, arms } => self.lower_match(expr, *scrutinee, arms),
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => self.conditional(*condition, *then, *otherwise, ty, span),
            _ => {
                let rvalue = self.rvalue_unwrapped(expr);
                self.temp_read(ty, rvalue, span)
            }
        }
    }

    fn var(&mut self, expr: Id<Expr>, ty: TypeId, span: Span) -> Operand {
        // Of functions sharing a name, the one the type checker picked.
        let def = (self.typed)
            .callee(expr, self.l.names)
            .expect("checked programs are fully resolved");
        match self.l.names.def(def).kind {
            // Of its own type, it holds nothing: the type says which function it is. Its address
            // is made where one is expected (`address_of`).
            DefKind::Func(_) if matches!(self.l.mir.types.get(ty), Ty::FnItem(..)) => {
                self.constant(ConstKind::Unit, ty)
            }
            DefKind::Func(func) => {
                let type_args = self.type_args(expr);
                let id = self.l.instance(func, type_args);
                self.constant(ConstKind::Func(id), ty)
            }
            // One that runs code is worked out while compiling, by its initializer; so is a
            // number without a written type, whose value is then whatever type it's used as.
            DefKind::Const(c)
                if som_resolve::const_runs_code(self.l.ast, self.l.names, c)
                    || self.typed.is_untyped(c) =>
            {
                let init = self.l.init(c, self.owner.clone());
                self.constant(ConstKind::Pending(init), ty)
            }
            // A plain constant stands for its value, made where it's used.
            DefKind::Const(c) => self.operand(self.l.ast.consts[c].value),
            DefKind::Variant { index, .. } => {
                let value = Rvalue::Struct {
                    ty,
                    variant: Some(index),
                    fields: Vec::new(),
                };
                self.temp_read(ty, value, span)
            }
            _ if self.l.names.is_value_param(def) => {
                let kind = match self.value_param(def) {
                    Value::Int(n) => ConstKind::Int(n as i128),
                    Value::Bool(b) => ConstKind::Bool(b),
                    // `path` of `fn embed(path: string)`, named in its type: the text.
                    Value::Text(text) => ConstKind::Str(text.into()),
                    // `S` of `File<S is FileState>`: the variant it is, made as a variant is.
                    Value::Variant(variant) => {
                        let DefKind::Variant { index, .. } = self.l.names.def(variant).kind else {
                            unreachable!("a variant's definition")
                        };
                        let value = Rvalue::Struct {
                            ty,
                            variant: Some(index),
                            fields: Vec::new(),
                        };
                        return self.temp_read(ty, value, span);
                    }
                };
                self.constant(kind, ty)
            }
            _ if self.typed.is_narrowed(expr) || self.typed.derefs(expr) > 0 => {
                let place = self.place(expr);
                self.read_at(place, ty, span)
            }
            _ => {
                let place = self.variable(def).expect("variables are bound");
                self.read_at(place, ty, span)
            }
        }
    }

    fn block(
        &mut self,
        stmts: &[Id<Stmt>],
        value: Option<Id<Expr>>,
        ty: TypeId,
        span: Span,
    ) -> Operand {
        self.in_scope(span.clone(), |b| {
            stmts.iter().for_each(|&s| b.stmt(s));
            let unit = b.l.mir.types.unit;
            let result = match value {
                Some(value) => b.operand(value),
                None if ty == unit => b.constant(ConstKind::Unit, ty),
                // Of another type, it never gets to its end: `else { return none; }`.
                // Nothing reads its value, so zeroes stand in.
                None => b.constant(ConstKind::Zeroed, ty),
            };
            // Locals die at the end of this scope, so take the value out of them first.
            let declares_locals = !b.scopes.last().expect("in scope").is_empty();
            match result {
                Operand::Copy(_) | Operand::Move(_) if declares_locals => {
                    b.temp_read(ty, Rvalue::Use(result), span.clone())
                }
                result => result,
            }
        })
    }

    /// `and` and `or`: the right side only runs when it decides the result.
    fn short_circuit(
        &mut self,
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
        ty: TypeId,
        span: Span,
    ) -> Operand {
        let result = self.temp(ty, span.clone());
        let left = self.condition(lhs);
        let (right_block, short_block, join) =
            (self.new_block(), self.new_block(), self.new_block());
        let (then, otherwise) = match op {
            BinOp::And => (right_block, short_block),
            _ => (short_block, right_block),
        };
        self.terminate(
            TerminatorKind::Branch {
                condition: left,
                then,
                otherwise,
            },
            span.clone(),
        );
        self.current = right_block;
        let right = self.condition(rhs);
        self.assign(Place::local(result), Rvalue::Use(right), span.clone());
        self.terminate(TerminatorKind::Goto(join), span.clone());
        // `false and …` is false, `true or …` is true.
        self.current = short_block;
        let known = self.constant(ConstKind::Bool(op == BinOp::Or), ty);
        self.assign(Place::local(result), Rvalue::Use(known), span.clone());
        self.terminate(TerminatorKind::Goto(join), span);
        self.current = join;
        self.read(Place::local(result), ty)
    }

    /// `optional else fallback`: the fallback is only evaluated when it's needed.
    fn fallback(
        &mut self,
        optional: Id<Expr>,
        fallback: Id<Expr>,
        ty: TypeId,
        span: Span,
    ) -> Operand {
        let result = self.temp(ty, span.clone());
        let (value, some_block, none_block) = self.branch_on_some(optional, ty, span.clone());
        let join = self.new_block();
        self.current = some_block;
        self.assign(Place::local(result), Rvalue::Use(value), span.clone());
        self.terminate(TerminatorKind::Goto(join), span.clone());
        self.current = none_block;
        let value = self.operand(fallback);
        self.assign(Place::local(result), Rvalue::Use(value), span.clone());
        self.terminate(TerminatorKind::Goto(join), span);
        self.current = join;
        self.read(Place::local(result), ty)
    }

    fn conditional(
        &mut self,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
        ty: TypeId,
        span: Span,
    ) -> Operand {
        let result = self.temp(ty, span.clone());
        let condition = self.condition(condition);
        let (then_block, else_block, join) = (self.new_block(), self.new_block(), self.new_block());
        self.terminate(
            TerminatorKind::Branch {
                condition,
                then: then_block,
                otherwise: else_block,
            },
            span.clone(),
        );
        for (block, branch) in [(then_block, then), (else_block, otherwise)] {
            self.current = block;
            let value = self.operand(branch);
            // A branch that never finishes (`{ return 0; }`) doesn't get to the end.
            if self.typed.diverges(branch) {
                self.terminate(TerminatorKind::Unreachable, span.clone());
                continue;
            }
            self.assign(Place::local(result), Rvalue::Use(value), span.clone());
            self.terminate(TerminatorKind::Goto(join), span.clone());
        }
        self.current = join;
        self.read(Place::local(result), ty)
    }
}
