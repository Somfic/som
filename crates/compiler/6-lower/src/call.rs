use som_ast::{Expr, Func, Id, Span};
use som_mir::builtins::{Implementation, implementation};
use som_mir::*;
use som_resolve::DefKind;
use som_typeck::Receiver;

use super::{FnBuilder, Subst};

/// The standard library's `Rc` method lending what it shares.
const RC_GET: &str = "get";

impl FnBuilder<'_, '_> {
    pub(super) fn call(
        &mut self,
        expr: Id<Expr>,
        func: Id<Func>,
        receiver: Option<Id<Expr>>,
        args: &[Id<Expr>],
    ) -> Rvalue {
        let type_args = self.type_args(expr);
        let unproven = match self.checks_unproven() {
            true => self.l.typed.unproven().requires.get(&expr).cloned(),
            false => None,
        };
        let callee = unproven.map(|conditions| (func, type_args.clone(), conditions));
        let given = args.len() + usize::from(receiver.is_some());
        let defaults = self.param_defaults(func, given, &type_args);
        // One that's a single operation is that, rather than a call of a function doing it.
        let made = self.l.names.builtin(self.l.names.func(func)).map(implementation);
        let operation = matches!(made, Some(Implementation::Intrinsic(_) | Implementation::Slots));
        let func = (!operation).then(|| self.l.instance(func, type_args));
        let receiver = receiver.map(|r| self.receiver(r));
        let mut args: Vec<(Operand, TypeId, Span)> = receiver
            .into_iter()
            .chain(args.iter().map(|&a| self.argument(a)))
            .collect();
        let mut defaults: Vec<Operand> = (defaults.into_iter())
            .map(|func| {
                let ty = self.l.mir.funcs[func].ret;
                self.temp_read(ty, Rvalue::Call { func, args: Vec::new() }, self.span(expr))
            })
            .collect();
        if let Some((callee, type_args, conditions)) = callee {
            let given = args.iter_mut().map(|(arg, ..)| arg).chain(&mut defaults).collect();
            self.check_requires(expr, callee, type_args, given, &conditions);
        }
        // Every argument is evaluated before any is reborrowed, so `x.f(x.g())` works.
        let args = args
            .into_iter()
            .map(|(arg, ty, span)| self.reborrow(arg, ty, span))
            .chain(defaults)
            .collect();
        match (func, made) {
            (Some(func), _) => Rvalue::Call { func, args },
            (None, Some(made)) => {
                let ty = self.expr_ty(expr);
                operation_of(made, args, ty)
            }
            (None, None) => unreachable!("only an operation has no function"),
        }
    }

    /// `width: i32 = 800`: the functions giving the parameters of `func` past the `given` a call
    /// with `type_args` gives.
    fn param_defaults(&mut self, func: Id<Func>, given: usize, type_args: &[TypeId]) -> Vec<FuncId> {
        let (names, ast) = (self.l.names, self.l.ast);
        let count = ast.funcs[func].params.len();
        if given >= count {
            return Vec::new();
        }
        // A trait's are generic over `Self`, the trait's parameters and the method's own.
        let type_args = match names.trait_declaration(ast, func) {
            Some((t, _)) => self.trait_type_args(func, names.trait_def(t), type_args),
            None => type_args.to_vec(),
        };
        (given..count)
            .map(|index| {
                let default = names.param_default(ast, func, index);
                self.l.instance(default.expect("checked: no missing arguments"), type_args.clone())
            })
            .collect()
    }

    /// For `func` in an implementation of `trait_`, or of one building on it, with `type_args`:
    /// the type arguments the trait's own method has there.
    fn trait_type_args(
        &mut self,
        func: Id<Func>,
        trait_: som_resolve::DefId,
        type_args: &[TypeId],
    ) -> Vec<TypeId> {
        let typed = self.l.typed;
        let block = &typed.impls[self.l.names.impl_of(func).expect("in an implementation")];
        let (of_block, own) = type_args.split_at(block.params.len());
        // A trait it builds on is named without arguments.
        let trait_args = match block.trait_ == Some(trait_) {
            true => &block.trait_args[..],
            false => &[],
        };
        let subst = Subst::new(&block.params, of_block, &typed.impls);
        let target = block.target.expect("checked: it's for a type");
        std::iter::once(target)
            .chain(trait_args.iter().copied())
            .map(|ty| subst.apply_kept(&mut self.l.mir.types, ty))
            .collect::<Vec<_>>()
            .into_iter()
            .chain(own.iter().copied())
            .collect()
    }

    /// `callee(args)`, of what's at place `callee`: a call of the function its type names, if
    /// it's a function's own type; of a closure's body, given the closure; or else through
    /// the address it holds.
    pub(super) fn call_value(
        &mut self,
        callee: Place,
        call: Id<Expr>,
        args: &[Id<Expr>],
    ) -> Rvalue {
        let callee_ty = self.place_ty(&callee);
        let span = self.span(call);
        // Lent before the arguments are worked out, as a method's `self` is.
        let closure = match self.l.closure_instance(callee_ty) {
            Some(func) => {
                let lent = self.borrow_temp(callee.clone(), false, callee_ty, span);
                let lent_ty = self.body_local_ty(lent);
                Some((func, self.read(Place::local(lent), lent_ty)))
            }
            None => None,
        };
        let given: Vec<(Operand, TypeId, Span)> = args.iter().map(|&a| self.argument(a)).collect();
        let mut args: Vec<Operand> = (given.into_iter())
            .map(|(arg, ty, span)| self.reborrow(arg, ty, span))
            .collect();
        if let Some((func, closure)) = closure {
            args.insert(0, closure);
            return Rvalue::Call { func, args };
        }
        match self.l.fn_item_instance(callee_ty) {
            Some(func) => Rvalue::Call { func, args },
            None => Rvalue::CallIndirect {
                callee: Operand::Copy(callee),
                args,
            },
        }
    }

    /// An argument, worked out. A `&mut x` is a two-phase borrow, as a method's `self` is:
    /// `f(&mut x, x.len())` reads `x` before the call uses the borrow.
    fn argument(&mut self, arg: Id<Expr>) -> (Operand, TypeId, Span) {
        let operand = self.operand(arg);
        if let Expr::Borrow { mutable: true, .. } = self.l.ast.exprs[arg]
            && let Operand::Move(place) = &operand
            && place.projection.is_empty()
            && self.locals[place.local].name.is_none()
        {
            self.two_phase.push(place.local);
        }
        (operand, self.expr_ty(arg), self.span(arg))
    }

    /// As the method's `self`: as it is, borrowed (`a.len()` for `self: &List`), or copied
    /// out of the reference it is.
    pub(super) fn receiver(&mut self, receiver: Id<Expr>) -> (Operand, TypeId, Span) {
        let span = self.span(receiver);
        // `node.total()` of a `Rc<Node>`: called on the `&Node` its `get` lends.
        if self.typed.is_shared_read(receiver) {
            let lent = self.shared_get(receiver);
            let lent_ty = self.body_local_ty(lent);
            let Ty::Ref { to, .. } = *self.l.mir.types.get(lent_ty) else {
                unreachable!("`get` lends a reference")
            };
            return match self.typed.receiver(receiver) {
                // Taking `self` by value: a copy of what it shares.
                Some(Receiver::Deref) => {
                    let value = Place::local(lent).project(Projection::Deref);
                    (self.read(value, to), to, span)
                }
                _ => (Operand::Copy(Place::local(lent)), lent_ty, span),
            };
        }
        if self.typed.is_auto_iter(receiver) {
            return self.auto_iter(receiver);
        }
        let ty = self.expr_ty(receiver);
        match self.typed.receiver(receiver) {
            None => (self.operand(receiver), ty, span),
            Some(Receiver::Borrow { mutable }) => {
                let place = self.place(receiver);
                let temp = self.borrow_temp(place, mutable, ty, span.clone());
                // `v.push(v.len())`: the arguments are evaluated before the call uses it.
                if mutable {
                    self.two_phase.push(temp);
                }
                let reference = self.body_local_ty(temp);
                (self.read(Place::local(temp), reference), reference, span)
            }
            Some(Receiver::Share) => {
                let place = self.place(receiver).project(Projection::Deref);
                let Ty::Ref { to, .. } = *self.l.mir.types.get(ty) else {
                    unreachable!("checked: only references are lent on")
                };
                let temp = self.borrow_temp(place, false, to, span.clone());
                let reference = self.body_local_ty(temp);
                (self.read(Place::local(temp), reference), reference, span)
            }
            Some(Receiver::Deref) => {
                let place = self.place(receiver).project(Projection::Deref);
                let Ty::Ref { to, .. } = *self.l.mir.types.get(ty) else {
                    unreachable!("checked: only references are dereferenced")
                };
                (self.read(place, to), to, span)
            }
        }
    }

    /// `numbers` in `numbers.where(…)`: what `numbers.iter()` makes, which the method takes.
    fn auto_iter(&mut self, receiver: Id<Expr>) -> (Operand, TypeId, Span) {
        let span = self.span(receiver);
        let ty = self.expr_ty(receiver);
        let (lent, viewed) = match *self.l.mir.types.get(ty) {
            Ty::Ref { mutable: false, to } => (self.operand(receiver), to),
            // A `&mut` lent on as a `&`: `&*numbers`.
            Ty::Ref { mutable: true, to } => {
                let place = self.place(receiver).project(Projection::Deref);
                let temp = self.borrow_temp(place, false, to, span.clone());
                (Operand::Move(Place::local(temp)), to)
            }
            _ => {
                let place = self.place(receiver);
                let temp = self.borrow_temp(place, false, ty, span.clone());
                (Operand::Move(Place::local(temp)), ty)
            }
        };
        let iter = self.l.lang_method(som_lang::LangTrait::IterRef);
        let func = self.l.instance(iter, vec![viewed]);
        let made = self.l.mir.funcs[func].ret;
        let call = Rvalue::Call {
            func,
            args: vec![lent],
        };
        let value = self.temp_read(made, call, span.clone());
        if !self.typed.is_auto_copies(receiver) {
            return (value, made, span);
        }
        // Wrapped to give copies: `copies(numbers.iter())`, of what its `next` lends.
        let next = self.l.lang_method(som_lang::LangTrait::Iterator);
        let next = self.l.instance(next, vec![made]);
        let Ty::Optional(lent) = *self.l.mir.types.get(self.l.mir.funcs[next].ret) else {
            unreachable!("checked: `next` gives an optional")
        };
        let Ty::Ref { to: element, .. } = *self.l.mir.types.get(lent) else {
            unreachable!("checked: what it lends is a reference")
        };
        let def =
            (self.l.names.lang_func(som_lang::LangFunc::Copies)).expect("checked: std has it");
        let DefKind::Func(copies) = self.l.names.def(def).kind else {
            unreachable!("a function")
        };
        let func = self.l.instance(copies, vec![made, element]);
        let wrapped = self.l.mir.funcs[func].ret;
        let call = Rvalue::Call {
            func,
            args: vec![value],
        };
        let value = self.temp_read(wrapped, call, span.clone());
        (value, wrapped, span)
    }

    /// Passes a `&mut` variable on as `&mut *x` rather than moving it, so it's usable again
    /// after the call. The new loan is what stops two arguments from being the same `&mut`:
    /// codegen marks `&mut` parameters `restrict`, which relies on that.
    pub(super) fn reborrow(&mut self, arg: Operand, ty: TypeId, span: Span) -> Operand {
        let Operand::Move(place) = arg else {
            return arg;
        };
        let fresh = place.projection.is_empty() && self.locals[place.local].name.is_none();
        if fresh || !matches!(self.l.mir.types.get(ty), Ty::Ref { mutable: true, .. }) {
            return Operand::Move(place);
        }
        let temp = self.temp(ty, span.clone());
        let place = place.project(Projection::Deref);
        let borrow = Rvalue::Ref {
            mutable: true,
            place,
        };
        self.assign(Place::local(temp), borrow, span);
        Operand::Move(Place::local(temp))
    }

    /// The `&T` that `Rc<T>` `expr`'s `get` lends, in a temporary.
    pub(super) fn shared_get(&mut self, expr: Id<Expr>) -> Local {
        let span = self.span(expr);
        let rc_ty = self.expr_ty(expr);
        let Ty::Struct(rc, ref args) = *self.l.mir.types.get(rc_ty) else {
            unreachable!("checked: only an `Rc<T>` is read through")
        };
        let inner = args[0];
        let get = (self.l.names.method(rc, RC_GET)).expect("the standard library's `Rc` has `get`");
        let DefKind::Func(get) = self.l.names.def(get).kind else {
            unreachable!("methods are functions")
        };
        let func = self.l.instance(get, vec![inner]);
        let place = self.place(expr);
        let borrowed = self.borrow_temp(place, false, rc_ty, span.clone());
        let lent_ty = self.l.mir.types.intern(Ty::Ref {
            mutable: false,
            to: inner,
        });
        let lent = self.temp(lent_ty, span.clone());
        let call = Rvalue::Call {
            func,
            args: vec![Operand::Move(Place::local(borrowed))],
        };
        self.assign(Place::local(lent), call, span);
        lent
    }
}

/// What a function made as `made` gives, `args` its arguments and `ty` what it gives, for one that's
/// a single operation on raw memory.
pub(super) fn operation_of(made: Implementation, args: Vec<Operand>, ty: TypeId) -> Rvalue {
    match made {
        Implementation::Intrinsic(intrinsic) => Rvalue::Intrinsic { intrinsic, args, ty },
        Implementation::Slots => {
            let [start, len] = <[Operand; 2]>::try_from(args)
                .unwrap_or_else(|_| unreachable!("takes a pointer and a count"));
            Rvalue::MakeSlice { ty, start, len }
        }
        _ => unreachable!("only those above are one operation"),
    }
}
