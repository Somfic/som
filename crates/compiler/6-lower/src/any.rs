//! `any Trait`: in MIR, a struct holding the value, a number saying which type it is, and a
//! function for dropping it and for each of the trait's methods. A value that fits where a
//! pointer would is kept in the `any` itself; a bigger one on the heap, the `any` holding
//! where. Made from a value of a type implementing the trait, where an `any` is expected; a
//! call of one of its methods is a call through the function it holds, given where the
//! `any` keeps the value, which only that type's functions know how to read.

use som_ast::{Expr, Func, Id, Span};
use som_mir::*;
use som_resolve::{DefId, DefKind};

use super::instances::{Subst, internal_function};
use super::{FnBuilder, Lowerer};

/// Its fields: the value or where it is, which type it is, how it's dropped, then each method.
const VALUE: usize = 0;
const TYPE: usize = 1;
const DROP: usize = 2;
const METHODS: usize = 3;

impl Lowerer<'_> {
    /// For the type an `any` is in MIR: the trait, and the trait's arguments.
    pub(super) fn any_of(&self, ty: TypeId) -> Option<(DefId, Vec<TypeId>)> {
        match self.mir.types.get(ty) {
            Ty::Struct(def, args) if matches!(self.names.def(*def).kind, DefKind::Trait(_)) => {
                Some((*def, args.clone()))
            }
            _ => None,
        }
    }

    /// The trait's methods an `any` holds: those its implementations write, or may write
    /// over a default body. The others, with a body of their own, are called with `Self` the
    /// `any`.
    fn any_methods(&self, trait_: DefId) -> Vec<Id<Func>> {
        let DefKind::Trait(t) = self.names.def(trait_).kind else {
            unreachable!("an any's trait")
        };
        let trait_params = self.names.trait_params(t).len();
        (self.ast.traits[t].methods.iter().copied())
            .filter(|&m| self.typed.held_by_any(self.ast, self.names, m, trait_params))
            .collect()
    }

    /// `method`'s parameters and what it gives, with `Self` and the trait's parameters
    /// `type_args`.
    fn method_sig(&mut self, method: Id<Func>, type_args: &[TypeId]) -> (Vec<TypeId>, TypeId) {
        let subst = Subst::new(self.names.type_params(method), type_args, &self.typed.impls);
        let sig = self.typed.func(method);
        let params = (sig.params.iter())
            .map(|&p| subst.apply(&mut self.mir.types, p))
            .collect();
        let ret = subst.apply(&mut self.mir.types, sig.ret);
        (params, ret)
    }

    /// The struct `any trait_<args>` is.
    pub(super) fn any_struct(&mut self, trait_: DefId, args: Vec<TypeId>) {
        // What it adds to the program isn't in a body: one that makes it isn't saved.
        self.uncacheable = true;
        let pointer = self.mir.types.pointer;
        let unit = self.mir.types.unit;
        let number = self.mir.types.intern(Ty::Int(IntTy::U64));
        let drop = self.mir.types.intern(Ty::Fn {
            params: vec![pointer],
            ret: unit,
        });
        let mut fields = vec![
            ("value".to_string(), pointer),
            ("type".to_string(), number),
            ("drop".to_string(), drop),
        ];
        // Registered before its methods' types are worked out, which can name it.
        let ty = self.mir.types.intern(Ty::Struct(trait_, args.clone()));
        let this: Vec<TypeId> = std::iter::once(ty).chain(args.iter().copied()).collect();
        for method in self.any_methods(trait_) {
            let (params, ret) = self.method_sig(method, &this);
            let params = std::iter::once(pointer)
                .chain(params.into_iter().skip(1))
                .collect();
            let ty = self.mir.types.intern(Ty::Fn { params, ret });
            fields.push((self.ast.funcs[method].name.name.to_string(), ty));
        }
        let name = format!("any {}", self.names.def(trait_).name);
        self.mir.add_struct(StructDef {
            def: trait_,
            args,
            name,
            fields,
            variants: None,
            copy: false,
            handle: false,
        });
        self.mir.drop_types.insert(ty);
        self.mir.anys.insert(ty);
    }

    /// For trait method `func` with `Self` an `any`, `type_args[0]`: a function calling the
    /// one the `any` holds for it. `None` if `Self` isn't one, or the method has a body of
    /// its own, which is lowered as any other.
    pub(super) fn any_call(&mut self, func: Id<Func>, type_args: &[TypeId]) -> Option<FuncId> {
        let &this = type_args.first()?;
        let (trait_, _) = self.any_of(this)?;
        let index = self.any_methods(trait_).iter().position(|&m| m == func)?;
        let key = (func, type_args.to_vec());
        if let Some(&id) = self.any_calls.get(&key) {
            return Some(id);
        }
        self.make_structs_in(this);
        let (params, ret) = self.method_sig(func, type_args);
        let span = self.ast.funcs.span(func).clone();
        let mut b = Shim::new(span.clone(), ret, &params);
        // `self` is a reference to the `any`.
        let held = Place::local(Id::new(1)).project(Projection::Deref);
        let callee = Operand::Copy(held.clone().project(Projection::Field(METHODS + index)));
        let value = b.address(held.project(Projection::Field(VALUE)), &mut self.mir.types);
        let args = std::iter::once(value)
            .chain((2..=params.len()).map(|i| Operand::Move(Place::local(Id::new(i)))))
            .collect();
        b.assign(Place::local(RETURN), Rvalue::CallIndirect { callee, args });
        let name = format!(
            "any {}::{}",
            self.names.def(trait_).name,
            self.ast.funcs[func].name.name
        );
        let id = self.alloc_func(b.finish(name, params, ret));
        self.any_calls.insert(key, id);
        Some(id)
    }

    /// For a value of type `ty` made an `any` of type `any_ty`: the functions it holds, after
    /// its value and type. Each takes where the `any` keeps the value, as a `*`.
    fn any_functions(&mut self, ty: TypeId, any_ty: TypeId) -> Vec<Operand> {
        self.uncacheable = true;
        let (trait_, args) = self.any_of(any_ty).expect("an any");
        let mut functions = vec![self.any_drop(ty)];
        let this: Vec<TypeId> = std::iter::once(ty).chain(args.iter().copied()).collect();
        for method in self.any_methods(trait_) {
            functions.push(self.any_method(method, &this, any_ty));
        }
        let fields = self.mir.struct_def(trait_, &args).fields.clone();
        (functions.into_iter().zip(&fields[DROP..]))
            .map(|(f, &(_, ty))| {
                Operand::Const(Const {
                    kind: ConstKind::Func(f),
                    ty,
                })
            })
            .collect()
    }

    /// Drops the `ty` an `any` keeps, and gives back its memory if it's on the heap.
    fn any_drop(&mut self, ty: TypeId) -> FuncId {
        if let Some(&id) = self.any_drops.get(&ty) {
            return id;
        }
        let pointer = self.mir.types.pointer;
        let unit = self.mir.types.unit;
        let span = self.span_of(ty);
        let inline = self.any_inline(ty);
        let mut b = Shim::new(span, unit, &[pointer]);
        let at = b.value_at(ty, inline, &mut self.mir.types);
        let usize = self.mir.types.usize;
        let value = b.local(ty);
        b.assign(
            Place::local(value),
            Rvalue::Intrinsic {
                intrinsic: Intrinsic::Take,
                args: vec![Operand::Copy(Place::local(at)), int(0, usize)],
                ty,
            },
        );
        if let Some(glue) = self.drop_glue(ty) {
            b.drop(Place::local(value), glue);
        }
        if !inline {
            let done = b.local(unit);
            b.assign(
                Place::local(done),
                Rvalue::Intrinsic {
                    intrinsic: Intrinsic::Free,
                    args: vec![Operand::Copy(Place::local(at))],
                    ty: unit,
                },
            );
        }
        b.assign(Place::local(RETURN), Rvalue::Use(unit_value(unit)));
        let name = format!("any drop<{}>", self.mir.display_ty(ty));
        let id = self.alloc_func(b.finish(name, vec![pointer], unit));
        self.any_drops.insert(ty, id);
        id
    }

    /// Calls `method` of `this[0]`, given where the `any` keeps the value, as a `*`.
    fn any_method(&mut self, method: Id<Func>, this: &[TypeId], any_ty: TypeId) -> FuncId {
        let key = (method, this.to_vec());
        if let Some(&id) = self.any_methods_of.get(&key) {
            return id;
        }
        let ty = this[0];
        let pointer = self.mir.types.pointer;
        let (params, ret) = self.method_sig(method, this);
        let receiver = params[0];
        let shim_params: Vec<TypeId> = std::iter::once(pointer)
            .chain(params[1..].iter().copied())
            .collect();
        let span = self.ast.funcs.span(method).clone();
        let inline = self.any_inline(ty);
        let mut b = Shim::new(span, ret, &shim_params);
        let at = b.value_at(ty, inline, &mut self.mir.types);
        let usize = self.mir.types.usize;
        let lent = b.local(receiver);
        b.assign(
            Place::local(lent),
            Rvalue::Intrinsic {
                intrinsic: Intrinsic::Offset,
                args: vec![Operand::Copy(Place::local(at)), int(0, usize)],
                ty: receiver,
            },
        );
        let func = self.instance(method, this.to_vec());
        let args = std::iter::once(Operand::Move(Place::local(lent)))
            .chain((2..=shim_params.len()).map(|i| Operand::Move(Place::local(Id::new(i)))))
            .collect();
        b.assign(Place::local(RETURN), Rvalue::Call { func, args });
        let name = format!(
            "{} as {}::{}",
            self.mir.display_ty(ty),
            self.mir.display_ty(any_ty),
            self.ast.funcs[method].name.name
        );
        let id = self.alloc_func(b.finish(name, shim_params, ret));
        self.any_methods_of.insert(key, id);
        id
    }

    /// What an `any`'s drop glue does itself: calls the function it holds for it.
    pub(super) fn create_any_glue(&mut self, ty: TypeId) -> FuncId {
        let unit = self.mir.types.unit;
        let reference = self.mir.types.intern(Ty::Ref {
            mutable: true,
            to: ty,
        });
        let span = self.span_of(ty);
        let mut b = Shim::new(span, unit, &[reference]);
        let held = Place::local(Id::new(1)).project(Projection::Deref);
        let callee = Operand::Copy(held.clone().project(Projection::Field(DROP)));
        let value = b.address(held.project(Projection::Field(VALUE)), &mut self.mir.types);
        b.assign(
            Place::local(RETURN),
            Rvalue::CallIndirect {
                callee,
                args: vec![value],
            },
        );
        let name = format!("drop<{}>", self.mir.display_ty(ty));
        self.alloc_func(b.finish(name, vec![reference], unit))
    }

    /// Whether a `ty` made an `any` is kept in the `any` itself, where a pointer to it would
    /// otherwise be: it fits there, so making the `any` needs no memory of its own.
    pub(super) fn any_inline(&mut self, ty: TypeId) -> bool {
        self.make_structs_through(ty, &mut std::collections::HashSet::new());
        som_mir::kept_in_any(&self.mir, ty)
    }

    /// The number an `any` holds to say it's a `ty`: `mem::type_id<ty>()`, so an `any`'s can be
    /// compared with one, and is the same while compiling as in the program.
    fn type_number(&mut self, ty: TypeId) -> i128 {
        self.uncacheable = true;
        self.make_structs_in(ty);
        let n = self.mir.type_id(ty);
        self.mir.any_types.insert(n, ty);
        i128::from(n)
    }

    fn span_of(&self, ty: TypeId) -> Span {
        match self.mir.types.get(ty) {
            Ty::Struct(def, _) => self.names.def(*def).span.clone(),
            _ => self
                .at
                .clone()
                .unwrap_or_else(|| self.ast.funcs.span(Id::new(0)).clone()),
        }
    }
}

impl FnBuilder<'_, '_> {
    /// `value` of type `ty`, made a `any_ty`, with its type's functions: kept in the `any` if
    /// it fits, or else moved to the heap.
    pub(super) fn make_any(
        &mut self,
        value: Operand,
        ty: TypeId,
        any_ty: TypeId,
        span: Span,
    ) -> Operand {
        self.l.make_structs_in(any_ty);
        let at_ty = self.l.mir.types.intern(Ty::Ptr(ty));
        let usize = self.l.mir.types.usize;
        let unit = self.l.mir.types.unit;
        let pointer = self.l.mir.types.pointer;
        let number = self.l.mir.types.intern(Ty::Int(IntTy::U64));
        let which = int(self.l.type_number(ty), number);
        let inline = self.l.any_inline(ty);
        let on_heap = (!inline).then(|| {
            let at = self.temp(at_ty, span.clone());
            let null = self.constant(ConstKind::Zeroed, at_ty);
            self.assign(Place::local(at), Rvalue::Use(null), span.clone());
            let room = Rvalue::Intrinsic {
                intrinsic: Intrinsic::Resize,
                args: vec![Operand::Copy(Place::local(at)), int(1, usize)],
                ty: at_ty,
            };
            self.assign(Place::local(at), room, span.clone());
            Operand::Copy(Place::local(at))
        });
        let held = match &on_heap {
            Some(at) => {
                let untyped = Rvalue::Cast {
                    operand: at.clone(),
                    ty: pointer,
                };
                self.temp_read(pointer, untyped, span.clone())
            }
            None => self.constant(ConstKind::Zeroed, pointer),
        };
        let fields = [held, which]
            .into_iter()
            .chain(self.l.any_functions(ty, any_ty))
            .collect();
        let made = Rvalue::Struct {
            ty: any_ty,
            variant: None,
            fields,
        };
        let any_local = self.temp(any_ty, span.clone());
        self.assign(Place::local(any_local), made, span.clone());
        let at = match on_heap {
            Some(at) => at,
            None => self.value_address(Place::local(any_local), ty, span.clone()),
        };
        let put = Rvalue::Intrinsic {
            intrinsic: Intrinsic::Put,
            args: vec![at, int(0, usize), value],
            ty: unit,
        };
        let moved = self.temp(unit, span.clone());
        self.moved_into.push((moved, any_local));
        self.assign(Place::local(moved), put, span);
        self.l.mir.any_holds.entry(any_ty).or_default().insert(ty);
        self.read(Place::local(any_local), any_ty)
    }

    /// Where the value an `any` keeps in itself is, as a `*ty`: its `value` field, which the
    /// value fills.
    fn value_address(&mut self, any_place: Place, ty: TypeId, span: Span) -> Operand {
        let pointer = self.l.mir.types.pointer;
        let slot_ref = self.l.mir.types.intern(Ty::Ref {
            mutable: true,
            to: pointer,
        });
        let slot = self.temp(slot_ref, span.clone());
        let borrow = Rvalue::Ref {
            mutable: true,
            place: any_place.project(Projection::Field(VALUE)),
        };
        self.assign(Place::local(slot), borrow, span.clone());
        let at_ty = self.l.mir.types.intern(Ty::Ptr(ty));
        let at = Rvalue::Cast {
            operand: Operand::Copy(Place::local(slot)),
            ty: at_ty,
        };
        self.temp_read(at_ty, at, span)
    }

    /// `expr`, which the checker said becomes an `any` where it's used.
    pub(super) fn made_any(&mut self, expr: Id<Expr>, value: Operand) -> Operand {
        let ty = self.expr_ty(expr);
        let any_ty = self.typed.made_any(expr).expect("made an any");
        let any_ty = self.ty(any_ty);
        self.make_any(value, ty, any_ty, self.span(expr))
    }

    /// Whether the `any` at `place`, of type `any_ty`, holds a `ty`, branching to `otherwise`
    /// if not; and a reference to it, if it does.
    pub(super) fn any_holds(
        &mut self,
        place: Place,
        ty: TypeId,
        otherwise: BlockId,
        span: Span,
    ) -> Place {
        let number = self.l.mir.types.intern(Ty::Int(IntTy::U64));
        let which = int(self.l.type_number(ty), number);
        let bool = self.l.mir.types.bool;
        let is = Rvalue::Binary {
            op: BinOp::Equals,
            lhs: Operand::Copy(place.clone().project(Projection::Field(TYPE))),
            rhs: which,
        };
        let is = self.temp_copy(bool, is, span.clone());
        self.test(is, otherwise, span.clone());
        let reference = self.held_reference(place, ty, false, span);
        Place::local(reference).project(Projection::Deref)
    }

    /// A reference to the `ty` the `any` at `place` holds, wherever it keeps it. Only where it
    /// is known to hold one.
    fn held_reference(&mut self, place: Place, ty: TypeId, mutable: bool, span: Span) -> Local {
        let at = if self.l.any_inline(ty) {
            self.value_address(place, ty, span.clone())
        } else {
            let at_ty = self.l.mir.types.intern(Ty::Ptr(ty));
            let at = Rvalue::Cast {
                operand: Operand::Copy(place.project(Projection::Field(VALUE))),
                ty: at_ty,
            };
            self.temp_read(at_ty, at, span.clone())
        };
        let usize = self.l.mir.types.usize;
        let to = self.l.mir.types.intern(Ty::Ref { mutable, to: ty });
        let lent = Rvalue::Intrinsic {
            intrinsic: Intrinsic::Offset,
            args: vec![at, int(0, usize)],
            ty: to,
        };
        let reference = self.temp(to, span.clone());
        self.assign(Place::local(reference), lent, span);
        reference
    }

    /// `value as? &T`, of a reference to an `any`: a reference to the `T` it holds if it holds
    /// one, else `none`. `optional` is the type it gives, `&T?` or `&mut T?`.
    pub(super) fn downcast_any(&mut self, value: Id<Expr>, optional: TypeId) -> Operand {
        let Ty::Optional(reference) = *self.l.mir.types.get(optional) else {
            unreachable!("checked: `as?` gives an optional")
        };
        let Ty::Ref { mutable, to: held } = *self.l.mir.types.get(reference) else {
            unreachable!("checked: an `any` is downcast to a reference")
        };
        let span = self.span(value);
        let operand = self.operand(value);
        let place = self.into_place(operand, value).project(Projection::Deref);
        let number = self.l.mir.types.intern(Ty::Int(IntTy::U64));
        let which = int(self.l.type_number(held), number);
        let bool = self.l.mir.types.bool;
        let is = Rvalue::Binary {
            op: BinOp::Equals,
            lhs: Operand::Copy(place.clone().project(Projection::Field(TYPE))),
            rhs: which,
        };
        let is = self.temp_copy(bool, is, span.clone());
        self.checked(is, optional, ConstKind::Zeroed, span.clone(), |b| {
            let lent = b.held_reference(place, held, mutable, span);
            Rvalue::Some(Operand::Move(Place::local(lent)))
        })
    }
}

fn int(n: i128, ty: TypeId) -> Operand {
    Operand::Const(Const {
        kind: ConstKind::Int(n),
        ty,
    })
}

fn unit_value(unit: TypeId) -> Operand {
    Operand::Const(Const {
        kind: ConstKind::Unit,
        ty: unit,
    })
}

/// A function of the compiler's own being built, one block long: its parameters, then
/// what it does.
struct Shim {
    locals: Arena<LocalDecl>,
    block: Block,
    span: Span,
}

impl Shim {
    fn new(span: Span, ret: TypeId, params: &[TypeId]) -> Shim {
        let mut b = Shim {
            locals: Arena::new(),
            block: Block {
                stmts: Vec::new(),
                terminator: Terminator {
                    kind: TerminatorKind::Return,
                    span: span.clone(),
                },
            },
            span,
        };
        b.local(ret);
        for &param in params {
            b.local(param);
        }
        b
    }

    fn local(&mut self, ty: TypeId) -> Local {
        self.locals.alloc(LocalDecl {
            ty,
            name: None,
            mutable: true,
            span: self.span.clone(),
            fixed: false,
        })
    }

    fn assign(&mut self, place: Place, rvalue: Rvalue) {
        self.block.stmts.push(Statement {
            kind: StatementKind::Assign(place, rvalue),
            span: self.span.clone(),
            reads: Vec::new(),
        });
    }

    fn drop(&mut self, place: Place, glue: FuncId) {
        self.block.stmts.push(Statement {
            kind: StatementKind::Drop {
                place,
                glue,
                flag: None,
            },
            span: self.span.clone(),
            reads: Vec::new(),
        });
    }

    /// Where the `ty` is, given where an `any` keeps it as the first parameter: that same
    /// place if it's kept `inline`, or else the pointer to it kept there.
    fn value_at(&mut self, ty: TypeId, inline: bool, types: &mut TypeTable) -> Local {
        if inline {
            return self.typed_pointer(ty, types);
        }
        let at_ty = types.intern(Ty::Ptr(ty));
        let slot = self.typed_pointer(at_ty, types);
        let at = self.local(at_ty);
        let usize = types.usize;
        self.assign(
            Place::local(at),
            Rvalue::Intrinsic {
                intrinsic: Intrinsic::Take,
                args: vec![Operand::Copy(Place::local(slot)), int(0, usize)],
                ty: at_ty,
            },
        );
        at
    }

    /// Where `place` is, as a `*`.
    fn address(&mut self, place: Place, types: &mut TypeTable) -> Operand {
        let pointer = types.pointer;
        let reference = types.intern(Ty::Ref {
            mutable: true,
            to: pointer,
        });
        let lent = self.local(reference);
        self.assign(Place::local(lent), Rvalue::Ref { mutable: true, place });
        let at = self.local(pointer);
        self.assign(
            Place::local(at),
            Rvalue::Cast {
                operand: Operand::Copy(Place::local(lent)),
                ty: pointer,
            },
        );
        Operand::Copy(Place::local(at))
    }

    /// The first parameter, a `*`, as a `*ty`.
    fn typed_pointer(&mut self, ty: TypeId, types: &mut TypeTable) -> Local {
        let at_ty = types.intern(Ty::Ptr(ty));
        let at = self.local(at_ty);
        self.assign(
            Place::local(at),
            Rvalue::Cast {
                operand: Operand::Copy(Place::local(Id::new(1))),
                ty: at_ty,
            },
        );
        at
    }

    fn finish(self, name: String, params: Vec<TypeId>, ret: TypeId) -> Function {
        let mut blocks = Arena::new();
        blocks.alloc(self.block);
        let mut function = internal_function(name, params.clone(), ret, self.span);
        function.body = Some(Body {
            locals: self.locals,
            arg_count: params.len(),
            outs: Vec::new(),
            two_phase: Vec::new(),
            moved_into: Vec::new(),
            blocks,
        });
        function
    }
}
