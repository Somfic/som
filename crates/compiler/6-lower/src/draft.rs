//! What a `@draft` hasn't proven, checked as the program runs: each stops it where it doesn't hold.
//! The prover says which (`som_typeck::Unproven`). On the GPU, which can't stop, each is noted
//! instead, to be an error (`Mir::unchecked_on_gpu`).

use som_ast::{BinOp, Expr, Func, Id, Span};
use som_mir::*;

use super::builtins::Length;
use super::{FnBuilder, Subst};

impl FnBuilder<'_, '_> {
    /// Whether to look for what's unproven here: not lowering generic code with stand-ins, which is
    /// only borrow-checked.
    pub(super) fn checks_unproven(&self) -> bool {
        !self.l.stand_ins
    }

    /// Goes on if `holds`, and otherwise stops the program, saying `message`.
    fn check(&mut self, holds: Operand, message: String, span: Span) {
        let (fine, broken) = (self.new_block(), self.new_block());
        let branch = TerminatorKind::Branch { condition: holds, then: fine, otherwise: broken };
        self.terminate(branch, span.clone());
        self.current = broken;
        let message = self.text_operand(message);
        self.fail(message, span);
        self.current = fine;
    }

    /// Whether what's lowered now is for the GPU, noting then that `needs` can't be checked there.
    fn unchecked_on_gpu(&mut self, needs: String, span: &Span) -> bool {
        let gpu = self.l.gpu();
        if gpu {
            self.l.mir.unchecked_on_gpu.push((span.clone(), needs));
        }
        gpu
    }

    /// `written`, `xs[i]`: that `index`, held in `position`, is inside the `len` elements there are.
    pub(super) fn check_index(
        &mut self,
        index: Operand,
        index_ty: TypeId,
        len: &Length,
        position: Local,
        written: String,
        span: Span,
    ) {
        if self.unchecked_on_gpu(format!("`{written}` is inside"), &span) {
            return;
        }
        let holds = self.in_bounds(index, index_ty, len, position, span.clone());
        self.check(holds, format!("`{written}` is out of bounds"), span);
    }

    /// `divisor` isn't 0.
    pub(super) fn not_zero(&mut self, divisor: &Operand, ty: TypeId, span: Span) -> Operand {
        let zero = self.constant(ConstKind::Int(0), ty);
        let compared = Rvalue::Binary { op: BinOp::NotEquals, lhs: divisor.clone(), rhs: zero };
        let bool = self.l.mir.types.bool;
        self.temp_copy(bool, compared, span)
    }

    /// Before the `/` or `%` `expr` by `divisor`, written `written`: that it isn't 0.
    pub(super) fn check_divisor(&mut self, expr: Id<Expr>, written: Id<Expr>, divisor: &Operand) {
        let (ty, span) = (self.expr_ty(expr), self.span(expr));
        let text = self.span(written).get_text().to_string();
        if self.unchecked_on_gpu(format!("`{text}` isn't 0"), &span) {
            return;
        }
        let holds = self.not_zero(divisor, ty, span.clone());
        self.check(holds, format!("dividing by `{text}`, which is 0"), span);
    }

    /// That integer `value` of `expr`, a `from`, is the same number `converted` to `to`: it is if
    /// converting it back gives it again, and both are below 0 or neither is.
    pub(super) fn check_conversion(
        &mut self,
        expr: Id<Expr>,
        value: Operand,
        from: TypeId,
        converted: &Operand,
        to: TypeId,
    ) {
        let span = self.span(expr);
        let (text, name) = (span.get_text().to_string(), self.l.mir.display_ty(to));
        let article = if name.starts_with('i') { "an" } else { "a" };
        if self.unchecked_on_gpu(format!("`{text}` fits in {article} `{name}`"), &span) {
            return;
        }
        let message = format!("`{text}` doesn't fit in {article} `{name}`");
        let bool = self.l.mir.types.bool;
        let back = Rvalue::Cast { operand: converted.clone(), ty: from };
        let back = self.temp_copy(from, back, span.clone());
        let same = Rvalue::Binary { op: BinOp::Equals, lhs: back, rhs: value.clone() };
        let same = self.temp_copy(bool, same, span.clone());
        self.check(same, message.clone(), span.clone());
        let signed = |b: &Self, ty| matches!(b.l.mir.types.get(ty), Ty::Int(int) if int.is_signed());
        let below = match (signed(self, from), signed(self, to)) {
            (true, false) => (value, from),
            (false, true) => (converted.clone(), to),
            _ => return,
        };
        let zero = self.constant(ConstKind::Int(0), below.1);
        let positive = Rvalue::Binary { op: BinOp::GreaterThanOrEqual, lhs: below.0, rhs: zero };
        let positive = self.temp_copy(bool, positive, span.clone());
        self.check(positive, message, span);
    }

    /// Before `call` of `func` with `args`, for each of its parameters: that `conditions`, of its
    /// `@require`s, hold of them. Each argument is worked out already, and only read here.
    pub(super) fn check_requires(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        type_args: Vec<TypeId>,
        args: Vec<&mut Operand>,
        conditions: &[Id<Expr>],
    ) {
        let ast = self.l.ast;
        let span = self.span(call);
        let name = &ast.funcs[func].name.name;
        let needs = |condition: Id<Expr>| format!("`{}`, which `{name}` requires", ast.exprs.span(condition).get_text());
        if self.l.gpu() {
            for &condition in conditions {
                self.unchecked_on_gpu(needs(condition), &span);
            }
            return;
        }
        // The conditions are read as in `func`'s own body: with its types, and its parameters.
        let owner = Some((func, type_args.clone()));
        let typed = self.l.typed_for(&owner);
        let subst = Subst::new(self.l.names.type_params(func), &type_args, &self.l.typed.impls);
        let params = typed.func(func).params.clone();
        let caller = (
            std::mem::replace(&mut self.owner, owner),
            std::mem::replace(&mut self.typed, typed),
            std::mem::replace(&mut self.subst, subst),
            std::mem::take(&mut self.bindings),
            std::mem::take(&mut self.captures),
            // Where the arguments are read is for the call.
            std::mem::take(&mut self.reads),
        );
        for ((&def, ty), arg) in self.l.names.params(func).to_vec().iter().zip(params).zip(args) {
            let ty = self.ty(ty);
            let local = match arg {
                Operand::Copy(place) | Operand::Move(place) if place.projection.is_empty() => place.local,
                // A field, or a number written out: held, to be read as a parameter is.
                arg => {
                    let held = self.temp(ty, span.clone());
                    self.assign(Place::local(held), Rvalue::Use(arg.clone()), span.clone());
                    *arg = self.read(Place::local(held), ty);
                    held
                }
            };
            self.bindings.insert(def, local);
        }
        self.bind_trait_params(func);
        for &condition in conditions {
            let holds = self.condition(condition);
            let reason = (self.requires_of(func).into_iter())
                .find(|clause| clause.condition == condition)
                .and_then(|clause| clause.reason.as_deref())
                .map_or(String::new(), |reason| format!(": {reason}"));
            let message = match ast.exprs[call] {
                Expr::Index { .. } => format!("`{}` is out of bounds", span.get_text()),
                _ => format!("`{name}` requires `{}`{reason}", ast.exprs.span(condition).get_text()),
            };
            self.check(holds, message, span.clone());
        }
        (self.owner, self.typed, self.subst, self.bindings, self.captures, self.reads) = caller;
    }
}
