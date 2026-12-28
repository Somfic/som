use som_ast::{BinOp, Expr, Id, Ident, Span, Struct};
use som_mir::builtins::{Implementation, implementation};
use som_mir::*;
use som_lang::{BuiltinFunc, LangStruct};
use som_resolve::DefKind;
use som_typeck::Value;

use super::FnBuilder;

impl FnBuilder<'_, '_> {
    pub(super) fn rvalue_unwrapped(&mut self, expr: Id<Expr>) -> Rvalue {
        match self.typed.never_returns(expr) {
            true => self.never_returning(expr),
            false => self.rvalue_returning(expr),
        }
    }

    /// A call of a function `-> @impossible`. Nothing after runs, as after `@impossible`.
    fn never_returning(&mut self, expr: Id<Expr>) -> Rvalue {
        if let Expr::Call { args, .. } = &self.l.ast.exprs[expr]
            && let [message] = args[..]
            && (self.typed.callee(expr, self.l.names)).and_then(|def| self.l.names.builtin(def))
                == Some(BuiltinFunc::Panic)
        {
            return self.failing(expr, Some(message));
        }
        let span = self.span(expr);
        let call = self.rvalue_returning(expr);
        let unit = self.l.mir.types.unit;
        let called = self.temp(unit, span.clone());
        self.assign(Place::local(called), call, span.clone());
        self.terminate(TerminatorKind::Unreachable, span);
        self.current = self.new_block();
        let ty = self.expr_ty(expr);
        Rvalue::Use(self.constant(ConstKind::Zeroed, ty))
    }

    fn rvalue_returning(&mut self, expr: Id<Expr>) -> Rvalue {
        let ast = self.l.ast;
        match &ast.exprs[expr] {
            Expr::Interpolated(parts) => self.interpolated(expr, parts),
            Expr::Binary {
                op: BinOp::And | BinOp::Or,
                ..
            } => Rvalue::Use(self.operand_unwrapped(expr)),
            Expr::Binary { op, lhs, rhs }
                if matches!(op, BinOp::Equals | BinOp::NotEquals)
                    && (matches!(ast.exprs[*lhs], Expr::None)
                        || matches!(ast.exprs[*rhs], Expr::None)) =>
            {
                self.compare_to_none(*op, *lhs, *rhs)
            }
            Expr::Binary {
                op: op @ (BinOp::Equals | BinOp::NotEquals),
                lhs,
                rhs,
            } if self.is_optional(*lhs) || self.is_optional(*rhs) => {
                let equal = self.optional_equality(expr, *lhs, *rhs, self.span(expr));
                match op {
                    BinOp::Equals => Rvalue::Use(equal),
                    _ => Rvalue::Not(equal),
                }
            }
            // Values of a type implementing `Eq` compare with its `eq`.
            Expr::Binary { op, lhs, rhs }
                if let Some(lang) = self.typed.operator_trait(expr)
                    && let Some(call) =
                        self.operator_call(expr, lang, *op, *lhs, *rhs, self.span(expr)) =>
            {
                call
            }
            Expr::Binary { op, lhs, rhs: rhs_expr } => {
                let (lhs, rhs) = (self.number(*lhs), self.number(*rhs_expr));
                if matches!(op, BinOp::Divide | BinOp::Modulo) {
                    if self.checks_unproven() && self.l.typed.unproven().divisors.contains(rhs_expr) {
                        self.check_divisor(expr, *rhs_expr, &rhs);
                    } else if self.checking_proofs() {
                        self.assert_divisor(expr, &rhs);
                    }
                }
                if op.overflow() == Some(Overflow::Stop) {
                    self.fail_on_overflow(expr, *op, &lhs, &rhs, None);
                }
                // `MIN / -1`, and `MIN % -1`, which C leaves undefined.
                if matches!(op, BinOp::Divide | BinOp::Modulo) && self.is_signed_int(expr) {
                    let what = format!("`{}` of the smallest", op.symbol());
                    self.fail_on_overflow(expr, *op, &lhs, &rhs, Some((what, " by -1")));
                }
                Rvalue::Binary { op: *op, lhs, rhs }
            }
            Expr::Not(inner) => Rvalue::Not(self.condition(*inner)),
            // `~x`: `Not` of an integer flips its bits.
            Expr::BitNot(inner) => Rvalue::Not(self.number(*inner)),
            Expr::Impossible => self.failing(expr, None),
            Expr::Builtin => self.builtin(expr),
            // Only in a `@contract`, which the prover reads and nothing calls.
            Expr::Each(_) => self.failing(expr, None),
            Expr::Raise(value) => self.raise(expr, *value),
            Expr::Neg(inner) => self.negated(expr, *inner),
            Expr::Borrow {
                mutable,
                expr: inner,
            } => {
                // Makes sure the reference type exists in MIR's table, even after substitution.
                self.expr_ty(expr);
                let place = match mutable {
                    true => self.place(*inner),
                    false => self.lent_place(*inner),
                };
                Rvalue::Ref {
                    mutable: *mutable,
                    place,
                }
            }
            Expr::Out(name) => self.out_arg(expr, name),
            // `T { @for f in T { … } }`: this instance's copy.
            Expr::Construct { .. } if let Some(copy) = self.typed.chosen_match(expr) => {
                self.rvalue_unwrapped(copy)
            }
            Expr::Construct { fields, base, .. } => self.construct(expr, fields, *base),
            Expr::Call { args, .. } => self.call_expr(expr, args),
            Expr::Array(items) => {
                let items: Vec<Operand> = items.iter().map(|&item| self.operand(item)).collect();
                let len = Ty::Value(Value::Int(items.len() as u128));
                let len = self.l.mir.types.intern(len);
                self.collection(expr, len, |ty| Rvalue::Array { ty, items })
            }
            Expr::Cast { value, .. } => self.cast(expr, *value),
            Expr::TryCast { value, .. } => self.try_cast(expr, *value),
            Expr::Range {
                start: Some(start),
                end: Some(end),
                inclusive,
            } => {
                let ty = self.expr_ty(expr);
                let bool = self.l.mir.types.bool;
                let inclusive = self.constant(ConstKind::Bool(*inclusive), bool);
                let fields = vec![self.operand(*start), self.operand(*end), inclusive];
                Rvalue::Struct {
                    ty,
                    variant: None,
                    fields,
                }
            }
            Expr::ArrayRepeat { value, .. } => {
                let operand = self.operand(*value);
                let len = self.typed.count(expr);
                let len = self.value_of(len);
                self.collection(expr, len, |ty| Rvalue::Repeat { ty, operand })
            }
            Expr::CallValue { callee, args } => {
                let value = self.operand(*callee);
                let place = self.into_place(value, *callee);
                self.call_value(place, expr, args)
            }
            Expr::Closure { .. } => self.closure_value(expr),
            // `.on_click(event)`: what the field holds, called.
            Expr::MethodCall { receiver, args, .. }
                if let Some(field) = self.typed.field_call(expr) =>
            {
                let place = self.field_place_at(*receiver, field);
                self.call_value(place, expr, args)
            }
            Expr::MethodCall { receiver, args, .. }
                if let Some(method) = self.typed.pointer_method(expr) =>
            {
                self.pointer_method(expr, method, *receiver, args)
            }
            Expr::MethodCall { receiver, args, .. }
                if let Some(method) = self.typed.array_method(expr) =>
            {
                Rvalue::Use(self.array_method(expr, method, *receiver, args))
            }
            Expr::MethodCall { receiver, args, .. } => {
                let def = (self.typed.method(expr)).expect("checked method calls are resolved");
                let DefKind::Func(func) = self.l.names.def(def).kind else {
                    unreachable!("methods are functions")
                };
                self.call(expr, func, Some(*receiver), args)
            }
            Expr::Field { object, .. } if let Some(method) = self.typed.pointer_method(expr) => {
                self.pointer_method(expr, method, *object, &[])
            }
            Expr::Field { object, .. } if let Some(method) = self.typed.array_method(expr) => {
                Rvalue::Use(self.array_method(expr, method, *object, &[]))
            }
            // `list.len`: property `len`, called with `list` as its `self`.
            Expr::Field { object, .. }
                if let Some(def) = self.typed.method(expr)
                    && self.typed.alias(expr).is_none() =>
            {
                let DefKind::Func(func) = self.l.names.def(def).kind else {
                    unreachable!("properties are functions")
                };
                self.call(expr, func, Some(*object), &[])
            }
            _ => Rvalue::Use(self.operand_unwrapped(expr)),
        }
    }

    /// `x != none` is whether `x` holds a value.
    fn compare_to_none(&mut self, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) -> Rvalue {
        let optional = if matches!(self.l.ast.exprs[lhs], Expr::None) {
            rhs
        } else {
            lhs
        };
        let place = self.place(optional);
        let holds_value = Operand::Copy(place.project(Projection::Field(0)));
        match op {
            BinOp::NotEquals => Rvalue::Use(holds_value),
            _ => Rvalue::Not(holds_value),
        }
    }

    /// Before a plain `+`, `-` or `*` of integers: fails if it goes past an end of their
    /// type. Not where the prover showed it can't; nor on the GPU, which can't stop, and where
    /// it wraps; nor without the standard library, which says what failed.
    /// `said` says what went past: what's before the type, and after it, `-` of the smallest
    /// `i32`; by default, `+` went past what an `i32` holds.
    fn fail_on_overflow(
        &mut self,
        expr: Id<Expr>,
        op: BinOp,
        lhs: &Operand,
        rhs: &Operand,
        said: Option<(String, &str)>,
    ) {
        let ty = self.expr_ty(expr);
        // `--check-proofs` checks what the prover showed fits too.
        let proven = self.typed.fits(expr);
        if self.l.gpu()
            || !matches!(self.l.mir.types.get(ty), Ty::Int(_))
            || (proven && !self.l.proofs)
        {
            return;
        }
        // Without the standard library there's nothing to say it with.
        let Some(overflowed) = self.l.overflowed() else {
            return;
        };
        let span = self.span(expr);
        let bool = self.l.mir.types.bool;
        let overflows = Rvalue::Overflows {
            op,
            lhs: lhs.clone(),
            rhs: rhs.clone(),
        };
        let condition = self.temp_copy(bool, overflows, span.clone());
        let (past, fine) = (self.new_block(), self.new_block());
        let branch = TerminatorKind::Branch {
            condition,
            then: past,
            otherwise: fine,
        };
        self.terminate(branch, span.clone());
        self.current = past;
        let name = self.l.mir.display_ty(ty);
        let article = if name.starts_with('i') { "an" } else { "a" };
        let message = match said {
            Some((before, after)) => format!("{before} `{name}`{after} went past what one holds"),
            None => format!("`{}` went past what {article} `{name}` holds", op.symbol()),
        };
        let message = match proven {
            true => format!("--check-proofs: the prover showed it fits, but {message}"),
            false => message,
        };
        let message = (self.l.names.lang_struct(LangStruct::String)).map(|string| {
            let string = self.l.mir.types.intern(Ty::Struct(string, Vec::new()));
            Operand::Const(Const {
                kind: ConstKind::Str(message),
                ty: string,
            })
        });
        self.fail_with(Some(overflowed), message, span);
        self.current = fine;
    }

    /// With `--check-proofs`, before an integer `/` or `%` by `divisor`: stops if it's 0, which
    /// the prover showed it isn't.
    fn assert_divisor(&mut self, expr: Id<Expr>, divisor: &Operand) {
        let ty = self.expr_ty(expr);
        if !matches!(self.l.mir.types.get(ty), Ty::Int(_)) {
            return;
        }
        let span = self.span(expr);
        let holds = self.not_zero(divisor, ty, span.clone());
        let what = format!("the divisor of `{}` isn't 0", self.span(expr).get_text());
        self.assert_proven(holds, what, span);
    }

    fn is_signed_int(&mut self, expr: Id<Expr>) -> bool {
        let ty = self.expr_ty(expr);
        matches!(self.l.mir.types.get(ty), Ty::Int(int) if int.is_signed())
    }

    /// `@impossible` and `panic(message)`. Nothing after runs, so the value is never read:
    /// zeroes stand in.
    fn failing(&mut self, expr: Id<Expr>, message: Option<Id<Expr>>) -> Rvalue {
        let span = self.span(expr);
        let message = message.map(|message| self.operand(message));
        self.fail(message, span);
        let ty = self.expr_ty(expr);
        Rvalue::Use(self.constant(ConstKind::Zeroed, ty))
    }

    /// `@builtin`, in the body of a function the compiler makes.
    fn builtin(&mut self, expr: Id<Expr>) -> Rvalue {
        let func = self.func.expect("checked: in a function");
        let made = (self.l.names.builtin(self.l.names.func(func))).expect("checked: one of them");
        let span = self.span(expr);
        match implementation(made) {
            // `panic` taken as a value: a call of it by name fails where it's written.
            Implementation::Panic => {
                let why = self.bindings[&self.l.names.params(func)[0]];
                self.fail(Some(Operand::Move(Place::local(why))), span);
            }
            // Run in the program, where there's no shader to be made any more.
            Implementation::Shader { .. } => {
                let why = self.text_operand(som_lang::SHADER_BY_NAME.into());
                self.fail(why, span);
            }
            Implementation::Gpu(_) if !self.l.gpu() => {
                let name = made.name().strip_prefix("som::").unwrap_or(made.name());
                let why = self.text_operand(format!("`{name}` is only on the GPU"));
                self.fail(why, span);
            }
            // Never run: compile-time code gives the function its body, or the shader compiler
            // has something in place of each call.
            Implementation::Measure(_) | Implementation::Gpu(_) => {
                self.terminate(TerminatorKind::Unreachable, span);
                self.current = self.new_block();
            }
            Implementation::Zeroed
            | Implementation::Forget
            | Implementation::Intrinsic(_)
            | Implementation::EachUniform => {
                unreachable!("made with its body")
            }
        }
        let ty = self.expr_ty(expr);
        Rvalue::Use(self.constant(ConstKind::Zeroed, ty))
    }

    /// `-x` is `0 - x`.
    fn negated(&mut self, expr: Id<Expr>, inner: Id<Expr>) -> Rvalue {
        let ty = self.expr_ty(inner);
        // `-v` of what implements `Negate`: its `negate`, given `&v`.
        if self.typed.operator_trait(expr) == Some(som_lang::LangTrait::Negate) {
            let trait_ = self
                .l
                .names
                .lang(som_lang::LangTrait::Negate)
                .expect("checked");
            let method = self.l.trait_method(trait_, "negate");
            let span = self.span(expr);
            let place = self.place(inner);
            let reference = self.l.mir.types.intern(Ty::Ref {
                mutable: false,
                to: ty,
            });
            let temp = self.temp(reference, span.clone());
            self.assign(
                Place::local(temp),
                Rvalue::Ref {
                    mutable: false,
                    place,
                },
                span,
            );
            let type_args = self.type_args(expr);
            let func = self.l.instance(method, type_args);
            return Rvalue::Call {
                func,
                args: vec![Operand::Copy(Place::local(temp))],
            };
        }
        let zero = match self.l.mir.types.get(ty) {
            Ty::Float(_) => ConstKind::Float(0.0),
            _ => ConstKind::Int(0),
        };
        let (zero, value) = (self.constant(zero, ty), self.operand(inner));
        // `-x` of the smallest signed number, which no number of its type is.
        if self.is_signed_int(expr) {
            let said = Some(("`-` of the smallest".to_string(), ""));
            self.fail_on_overflow(expr, BinOp::Subtract, &zero, &value, said);
        }
        Rvalue::Binary {
            op: BinOp::Subtract,
            lhs: zero,
            rhs: value,
        }
    }

    /// A variable living to the end of the surrounding scope, like a `let` before the call.
    /// It starts zeroed: C functions don't always fill in their out-parameters.
    fn out_arg(&mut self, expr: Id<Expr>, name: &Ident) -> Rvalue {
        let def = (self.l.names.expr(expr)).expect("checked programs are fully resolved");
        let ty = self.ty(self.typed.local(def));
        let local = self.let_local(def, name, ty, true, name.span.clone());
        let zero = self.constant(ConstKind::Zeroed, ty);
        self.assign(Place::local(local), Rvalue::Use(zero), name.span.clone());
        // Makes sure the reference type exists in MIR's table, even after substitution.
        self.expr_ty(expr);
        Rvalue::Ref {
            mutable: true,
            place: Place::local(local),
        }
    }

    /// `Point { x: 1, y: 2 }`, or a variant's, `Shape::Rect { w: 1.0, h: 2.0 }`.
    fn construct(
        &mut self,
        expr: Id<Expr>,
        fields: &[(Ident, Id<Expr>)],
        base: Option<Id<Expr>>,
    ) -> Rvalue {
        let ast = self.l.ast;
        let def = (self.l.names.expr(expr)).expect("checked programs are fully resolved");
        let (declared, variant) = match self.l.names.def(def).kind {
            DefKind::Struct(s) => (&ast.structs[s].fields, None),
            DefKind::Variant { strukt, index } => {
                (&ast.structs[strukt].variants()[index].fields, Some(index))
            }
            _ => unreachable!("constructors name structs and variants"),
        };
        // `..base`: `{ let mut made = base; made.x = …; made }`, base first. Each field given
        // replaces base's, which is dropped as an assignment drops what it replaces.
        if let Some(base) = base {
            let ty = self.expr_ty(expr);
            let span = self.span(expr);
            let made = self.new_local(ty, None, true, span.clone());
            let base = self.operand(base);
            self.assign(Place::local(made), Rvalue::Use(base), span.clone());
            for (name, value) in fields {
                let index = (declared.iter())
                    .position(|f| f.name.name == name.name)
                    .expect("checked field");
                let value = self.operand(*value);
                let field = Place::local(made).project(Projection::Field(index));
                self.assign(field, Rvalue::Use(value), span.clone());
            }
            return Rvalue::Use(self.read(Place::local(made), ty));
        }
        // Evaluated in source order, then put in declaration order.
        let mut values: Vec<Option<Operand>> = vec![None; declared.len()];
        for (name, value) in fields {
            let index = (declared.iter())
                .position(|f| f.name.name == name.name)
                .expect("checked field");
            values[index] = Some(self.operand(*value));
        }
        let ty = self.expr_ty(expr);
        // The fields left out: their defaults, made now, in declaration order.
        for (index, field) in declared.iter().enumerate() {
            if values[index].is_some() {
                continue;
            }
            let default = field.default.expect("checked: no missing fields");
            values[index] = Some(self.field_default(ty, variant, index, default, self.span(expr)));
        }
        Rvalue::Struct {
            ty,
            variant,
            fields: (values.into_iter())
                .map(|v| v.expect("checked: no missing fields"))
                .collect(),
        }
    }

    /// `about: string = ""`, the field `index` of struct `ty` left out of a constructor, or of its
    /// `variant`: a call of the function its default is kept as, for the struct's type arguments.
    fn field_default(
        &mut self,
        ty: TypeId,
        variant: Option<usize>,
        index: usize,
        default: Id<som_ast::Func>,
        span: Span,
    ) -> Operand {
        let Ty::Struct(def, args) = self.l.mir.types.get(ty).clone() else {
            unreachable!("only a struct's fields have defaults")
        };
        let field_ty = match variant {
            Some(variant) => {
                let made = self.l.mir.struct_def(def, &args);
                made.fields[made.variant_fields(variant)[index]].1
            }
            None => (self.l.mir)
                .project(ty, Projection::Field(index))
                .expect("a field of the struct"),
        };
        let func = self.l.instance(default, args);
        let call = Rvalue::Call {
            func,
            args: Vec::new(),
        };
        self.temp_read(field_ty, call, span)
    }

    fn call_expr(&mut self, expr: Id<Expr>, args: &[Id<Expr>]) -> Rvalue {
        // An instance it asks for is first used here.
        self.l.at = Some(self.span(expr));
        let def = (self.typed)
            .callee(expr, self.l.names)
            .expect("checked programs are fully resolved");
        match self.l.names.def(def).kind {
            DefKind::Func(func) => self.call(expr, func, None, args),
            // `test(x)`, `test` a variable holding a function.
            ref kind if kind.is_variable() => {
                let place = self.variable(def).expect("variables have places");
                self.call_value(place, expr, args)
            }
            DefKind::Variant { index, .. } => {
                let fields = args.iter().map(|&a| self.operand(a)).collect();
                let ty = self.expr_ty(expr);
                Rvalue::Struct {
                    ty,
                    variant: Some(index),
                    fields,
                }
            }
            _ => unreachable!("calls name functions and variants"),
        }
    }

    /// `value as? T`: a reference to an `any` is asked what it holds; anything else, its `Downcast`.
    fn try_cast(&mut self, expr: Id<Expr>, value: Id<Expr>) -> Rvalue {
        let ty = self.expr_ty(expr);
        let from = self.expr_ty(value);
        let Ty::Optional(target) = *self.l.mir.types.get(ty) else {
            unreachable!("checked: `as?` gives an optional")
        };
        if let Ty::Ref { to, .. } = *self.l.mir.types.get(from)
            && self.l.any_of(to).is_some()
        {
            return Rvalue::Use(self.downcast_any(value, ty));
        }
        let method = self.l.lang_method(som_lang::LangTrait::Downcast);
        let func = self.l.instance(method, vec![from, target]);
        let operand = self.operand(value);
        Rvalue::Call { func, args: vec![operand] }
    }

    fn cast(&mut self, expr: Id<Expr>, value: Id<Expr>) -> Rvalue {
        // Through its `Cast`: what the type says `as` makes.
        let typed = self.typed.clone();
        if let Some((method, type_args)) = typed.cast(expr) {
            let DefKind::Func(func) = self.l.names.def(method).kind else {
                unreachable!("methods are functions")
            };
            let type_args = type_args.iter().map(|&t| self.ty(t)).collect();
            let func = self.l.instance(func, type_args);
            let operand = self.operand(value);
            return Rvalue::Call { func, args: vec![operand] };
        }
        // Through the target's `From`: the value, converted.
        if self.typed.conversion(value).is_some() {
            return Rvalue::Use(self.operand(value));
        }
        let ty = self.expr_ty(expr);
        let from = self.expr_ty(value);
        // A number as the variant at that place of an enum of nothing but variants: `2 as Mode`.
        if let Ty::Struct(def, _) = *self.l.mir.types.get(ty)
            && let DefKind::Struct(s) = self.l.names.def(def).kind
            && self.l.ast.structs[s].is_enum()
            && matches!(self.l.mir.types.get(from), Ty::Int(_))
        {
            return self.variant_from_number(s, ty, value, self.span(expr));
        }
        // A slice, or a `*[T]`, as a pointer: where its elements start.
        if self.l.mir.types.has_len(from) {
            let start = self.place(value).project(Projection::Field(0));
            return Rvalue::Cast {
                operand: Operand::Copy(start),
                ty,
            };
        }
        // A function's address, for C: `on_done as *`.
        if matches!(self.l.mir.types.get(from), Ty::FnItem(..)) {
            let operand = self.address_of(value);
            return Rvalue::Cast { operand, ty };
        }
        // `self as File<Closed>`: the same fields, moved into the struct with the other values.
        if let (Ty::Struct(a, from_args), Ty::Struct(b, _)) = (
            self.l.mir.types.get(from).clone(),
            self.l.mir.types.get(ty).clone(),
        ) && a == b
            && from != ty
            && let DefKind::Struct(s) = self.l.names.def(a).kind
            && !self.l.ast.structs[s].is_enum()
        {
            let count = self.l.mir.struct_def(a, &from_args).fields.len();
            let operand = self.operand(value);
            let place = self.into_place(operand, value);
            let fields = (0..count)
                .map(|i| Operand::Copy(place.clone().project(Projection::Field(i))))
                .collect();
            let made = self.temp_read(ty, Rvalue::Struct { ty, variant: None, fields }, self.span(expr));
            // What it was is given up whole, its fields now the new one's: never dropped, even
            // where it has a `Drop`, as a file has.
            if let Some(forget) = self.l.names.builtin_func(BuiltinFunc::Forget)
                && let DefKind::Func(forget) = self.l.names.def(forget).kind
            {
                let func = self.l.instance(forget, vec![from]);
                let unit = self.l.mir.funcs[func].ret;
                self.temp_read(unit, Rvalue::Call { func, args: vec![Operand::Move(place)] }, self.span(expr));
            }
            return Rvalue::Use(made);
        }
        let operand = self.number(value);
        if let Ty::Struct(def, _) = *self.l.mir.types.get(from)
            && let DefKind::Struct(s) = self.l.names.def(def).kind
            && self.l.ast.structs[s].has_values()
        {
            return self.variant_number(s, operand, ty, self.span(expr));
        }
        if from == ty {
            Rvalue::Use(operand)
        } else {
            Rvalue::Cast { operand, ty }
        }
    }

    /// The variant of enum `s` at the place `value` says, from a table of them all, indexed by it: for an enum that holds nothing and has no numbers of its own (`plain_enum_ty`), `2 as Mode`.
    /// A number that is no place, past the last variant or below the first, stops the program.
    fn variant_from_number(&mut self, s: Id<Struct>, ty: TypeId, value: Id<Expr>, span: Span) -> Rvalue {
        let count = self.l.ast.structs[s].variants().len();
        let items: Vec<Operand> = (0..count)
            .map(|i| self.temp_read(ty, Rvalue::Struct { ty, variant: Some(i), fields: Vec::new() }, span.clone()))
            .collect();
        let len = self.l.mir.types.intern(Ty::Value(Value::Int(count as u128)));
        let table_ty = self.l.mir.types.intern(Ty::Array { element: ty, len });
        let table = self.temp(table_ty, span.clone());
        self.assign(Place::local(table), Rvalue::Array { ty: table_ty, items }, span.clone());
        let usize = self.l.mir.types.usize;
        let operand = self.number(value);
        let index = self.temp(usize, span.clone());
        self.assign(Place::local(index), Rvalue::Cast { operand, ty: usize }, span.clone());
        // Past the last (a number below the first wraps to a huge one): the program fails, saying so.
        let bool = self.l.mir.types.bool;
        let limit = self.constant(ConstKind::Int(count as i128), usize);
        let past = Rvalue::Binary { op: BinOp::GreaterThanOrEqual, lhs: Operand::Copy(Place::local(index)), rhs: limit };
        let condition = self.temp_copy(bool, past, span.clone());
        let (bad, fine) = (self.new_block(), self.new_block());
        self.terminate(TerminatorKind::Branch { condition, then: bad, otherwise: fine }, span.clone());
        self.current = bad;
        let name = self.l.mir.display_ty(ty);
        let message = (self.l.names.lang_struct(LangStruct::String)).map(|string| {
            let string = self.l.mir.types.intern(Ty::Struct(string, Vec::new()));
            Operand::Const(Const { kind: ConstKind::Str(format!("a number that is no variant of `{name}`, of which there are {count}")), ty: string })
        });
        self.fail(message, span);
        self.current = fine;
        Rvalue::Use(Operand::Copy(Place::local(table).project(Projection::Index(index))))
    }

    /// The number written for variant `tag` of enum `s`, `W = 87`, as a `ty`: read from a
    /// table of them all.
    fn variant_number(&mut self, s: Id<Struct>, tag: Operand, ty: TypeId, span: Span) -> Rvalue {
        let strukt = &self.l.ast.structs[s];
        let items: Vec<Operand> = (0..strukt.variants().len())
            .map(|i| self.constant(ConstKind::Int(strukt.variant_value(i)), ty))
            .collect();
        let len = Ty::Value(Value::Int(items.len() as u128));
        let len = self.l.mir.types.intern(len);
        let table_ty = self.l.mir.types.intern(Ty::Array { element: ty, len });
        let table = self.temp(table_ty, span.clone());
        let array = Rvalue::Array {
            ty: table_ty,
            items,
        };
        self.assign(Place::local(table), array, span.clone());
        let usize = self.l.mir.types.usize;
        let index = self.temp(usize, span.clone());
        let cast = Rvalue::Cast {
            operand: tag,
            ty: usize,
        };
        self.assign(Place::local(index), cast, span);
        let element = Place::local(table).project(Projection::Index(index));
        Rvalue::Use(Operand::Copy(element))
    }

    /// Whether `expr` reads a property, `list.len`, which is a call, rather than a field; or
    /// an array's length, `items.len`, or a `*[T]`'s `capacity`.
    pub(super) fn is_prop(&self, expr: Id<Expr>) -> bool {
        match self.l.ast.exprs[expr] {
            Expr::Field { .. } => {
                (self.typed.method(expr).is_some() && self.typed.alias(expr).is_none())
                    || self.typed.array_method(expr).is_some()
                    || self.typed.pointer_method(expr).is_some()
            }
            _ => false,
        }
    }

    /// A collection literal of `len` elements, made by `make` given its array type. Where a
    /// slice is expected, the array is kept in storage of its own until the end of the
    /// enclosing block, and the slice views it.
    fn collection(
        &mut self,
        expr: Id<Expr>,
        len: TypeId,
        make: impl FnOnce(TypeId) -> Rvalue,
    ) -> Rvalue {
        let ty = self.expr_ty(expr);
        let types = &mut self.l.mir.types;
        let Ty::Ref { mutable, to } = *types.get(ty) else {
            return make(ty);
        };
        let Ty::Slice(element) = *types.get(to) else {
            unreachable!("checked: collection literals are arrays or slices")
        };
        let array_ty = types.intern(Ty::Array { element, len });
        let reference_ty = types.intern(Ty::Ref {
            mutable,
            to: array_ty,
        });
        let span = self.span(expr);
        let storage = self.new_local(array_ty, None, mutable, span.clone());
        self.declare(storage, span.clone());
        self.assign(Place::local(storage), make(array_ty), span.clone());
        let reference = self.temp(reference_ty, span.clone());
        let borrow = Rvalue::Ref {
            mutable,
            place: Place::local(storage),
        };
        self.assign(Place::local(reference), borrow, span);
        Rvalue::Cast {
            operand: Operand::Move(Place::local(reference)),
            ty,
        }
    }
}
