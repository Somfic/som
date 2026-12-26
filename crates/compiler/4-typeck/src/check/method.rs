use som_ast::{Expr, Func, Id, Span};
use som_lang::LangTrait;
use som_resolve::visibility;
use som_resolve::{DefId, DefKind};

use super::Checker;
use super::call::{ATTEMPTS, first_fitting};
use crate::error::{ArgCount, TypeError};
use crate::ty::{Ty, TypeId};
use crate::unify::{Unifier, VarKind};
use crate::{ArrayMethod, PointerMethod};

/// How much a method call's receiver changes to be the method's `self`: of the methods
/// sharing a name, the one changing it least is chosen.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ReceiverCost {
    AsItIs,
    /// Borrowed as a `&`, a `&mut` lent as one, or copied out of a reference.
    Changed,
    BorrowedMut,
}

impl Checker<'_> {
    pub(super) fn infer_method_call(
        &mut self,
        id: Id<Expr>,
        receiver: Id<Expr>,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> TypeId {
        let expected = self.hints.expected_here.take();
        let receiver_ty = self.infer(receiver);
        let receiver_ty = self.through_references(receiver, receiver_ty);
        // `colour.mix(other, 0.5)`: a method of the type a distinct type is made like, one
        // its impl blocks `use`, unless it has its own.
        // Through a reference too: `self.max(0.0)` in a method of the distinct type's own.
        let referent = match *self.u.shallow_ty(receiver_ty) {
            Ty::Ref { to, .. } => to,
            _ => receiver_ty,
        };
        if let Some((distinct, def, inner)) = self.distinct_of(referent)
            && self.names.method(def, &method.name).is_none()
            && self.uses_method(def, &method.name)
        {
            // Called on what it's made like, a reference to it where the receiver is one.
            let called_on = match *self.u.shallow_ty(receiver_ty) {
                Ty::Ref { mutable, .. } => self.u.intern(Ty::Ref { mutable, to: inner }),
                _ => inner,
            };
            return self.delegated_call(id, receiver, distinct, called_on, inner, method, args);
        }
        self.method_call_on(id, receiver, receiver_ty, method, args, expected)
    }

    /// A call of `method` on `receiver`, of type `receiver_ty`.
    pub(super) fn method_call_on(
        &mut self,
        id: Id<Expr>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
        expected: Option<TypeId>,
    ) -> TypeId {
        let error = self.u.table.error;
        // `1.0.mix(a, t)` where an `f32` is wanted: the literal is of the number type its
        // call is expected to give, rather than its default, and has that type's methods.
        let literal = matches!(
            self.u.var_kind(self.u.shallow(receiver_ty)),
            Some(VarKind::Float | VarKind::Int | VarKind::Integer)
        );
        if literal
            && let Some(wanted) = expected
            && matches!(self.u.shallow_ty(wanted), Ty::Float(_) | Ty::Int(_))
        {
            let _ = self.u.unify(receiver_ty, wanted);
        }
        self.number_by_args(receiver_ty, args);
        // `node.total()` of a `Rc<Node>`: what it shares.
        let receiver_ty = self.through_shared(receiver, receiver_ty, &method.name);
        // `"abc".len()`: text in quotes is a `string`, with its methods.
        self.text_as_string(receiver_ty);
        // `numbers.where(…)`: an iterator's, called on the one `numbers.iter()` makes.
        let receiver_ty = self.auto_iter(receiver, receiver_ty, &method.name);
        // A trait's method the type has, `x.compare(&y)`, before a pointer's own; an
        // array's or slice's own first, `get` giving a copy.
        let builtin = ArrayMethod::from_name(&method.name).is_some() && {
            let mut ty = self.u.shallow(receiver_ty);
            if let Ty::Ref { to, .. } = *self.u.get(ty) {
                ty = self.u.shallow(to);
            }
            matches!(self.u.get(ty), Ty::Array { .. } | Ty::Slice(_) | Ty::Str)
        };
        if !builtin
            && let Some(ty) = self.trait_method_call(id, receiver, receiver_ty, method, args)
        {
            return ty;
        }
        // A built-in type's own method, from `impl i32 { … }`.
        let primitive = self
            .primitive_owner(receiver_ty)
            .filter(|&owner| {
                self.names.method(owner, &method.name).is_some() || !self.names.props(owner, &method.name).is_empty()
            });
        if primitive.is_none() {
            if let Some(ty) = self.array_method(id, receiver, receiver_ty, method, args, false) {
                return ty;
            }
            if let Some(ty) = self.pointer_method(id, receiver_ty, method, args) {
                return ty;
            }
        }
        let Some(owner) = self.method_owner(id, receiver, receiver_ty, method, args, primitive)
        else {
            self.infer_all(args);
            return error;
        };
        let Some(def) = self.names.method(owner, &method.name) else {
            if let Some(ty) = self.field_call(id, receiver, receiver_ty, owner, method, args) {
                return ty;
            }
            self.report_missing_method(id, owner, receiver_ty, method, args);
            self.infer_all(args);
            return error;
        };
        let name = format!("{}::{}", self.names.def(owner).name, method.name);
        // `file.write(…)` is only ever a method: `File::write(path, text)`, which takes no
        // `self`, isn't one of its candidates.
        let methods: Vec<DefId> = (self.names.overloads(def).into_iter())
            .filter(|&d| self.takes_self(d))
            .collect();
        if methods.len() > 1 {
            let ty = self.overloaded_method(id, &name, def, receiver, receiver_ty, args, expected);
            self.casts_choose(args);
            return ty;
        }
        let def = methods.first().copied().unwrap_or(def);
        self.call_method(id, def, &name, receiver, receiver_ty, method, args)
    }

    /// What has the method `receiver` is called with, its own or a built-in type's
    /// (`primitive`): reported if there's nothing it could be.
    fn method_owner(
        &mut self,
        id: Id<Expr>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
        primitive: Option<DefId>,
    ) -> Option<DefId> {
        // Text written in quotes is a `string` here.
        if primitive.is_some() && self.u.var_kind(receiver_ty) == Some(VarKind::Text) {
            let _ = self.u.unify(receiver_ty, self.u.table.text);
        }
        if primitive.is_some() {
            return primitive;
        }
        // Any type can have methods now: one that isn't a struct just lacks this one.
        let viewed = {
            let shallow = self.u.shallow(receiver_ty);
            match self.u.get(shallow) {
                Ty::Ref { to, .. } => self.u.shallow(*to),
                _ => shallow,
            }
        };
        let lacks = !matches!(self.u.get(viewed), Ty::Struct(..) | Ty::Error)
            && !matches!(self.u.var_kind(viewed), Some(VarKind::Any));
        // `find(2).get()`: an optional may hold nothing, which is what to say.
        if matches!(self.u.get(viewed), Ty::Optional(_)) {
            let span = self.span(receiver);
            self.errors.push(TypeError::MemberOfOptional {
                object: span.get_text().to_string(),
                ty: self.describe(receiver_ty),
                variable: matches!(self.ast.exprs[receiver], Expr::Var(_)),
                span,
            });
            return None;
        }
        if lacks {
            // A number has those of its `impl f64 { … }`.
            let (fields, props, methods) = match self.primitive_owner(receiver_ty) {
                Some(owner) => self.members(owner, receiver_ty, &method.span),
                None => Default::default(),
            };
            self.errors.push(TypeError::UnknownMethod {
                ty: self.describe(receiver_ty),
                method: method.name.to_string(),
                span: method.span.clone(),
                methods,
                props,
                fields,
                bare_call: self.bare_call(id, method, args),
            });
            return None;
        }
        self.struct_of(receiver_ty, receiver)
            .map(|(owner, _)| owner)
    }

    /// `.on_click(event)`, of a struct with no such method: its field holding a function,
    /// called through it. `None` if there's no field by that name that can be called.
    fn field_call(
        &mut self,
        id: Id<Expr>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        owner: DefId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> Option<TypeId> {
        let DefKind::Struct(s) = self.names.def(owner).kind else {
            return None;
        };
        let strukt = &self.ast.structs[s];
        if strukt.is_enum() {
            return None;
        }
        let index = (strukt.fields.iter()).position(|f| f.name.name == method.name)?;
        let (_, struct_args) = self.struct_of(receiver_ty, receiver)?;
        let subst = self.struct_subst(s, &struct_args);
        let declared = self.records.structs[s][index];
        let ty = crate::impls::substitute(&mut self.u.table, declared, &subst);
        if !self.is_callable(ty) {
            return None;
        }
        self.check_field_visible(s, index, &method.span);
        self.records.field_calls.insert(id, index);
        Some(self.call_value(id, ty, &method.name, args))
    }

    /// Reports `method`, which `owner` doesn't have: a prop called, or what it has instead.
    fn report_missing_method(
        &mut self,
        id: Id<Expr>,
        owner: DefId,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) {
        let ty = self.describe(receiver_ty);
        if !self.names.props(owner, &method.name).is_empty() {
            let span = self.span(id);
            self.errors.push(TypeError::MethodIsProp {
                ty,
                name: method.name.to_string(),
                span: method.span.clone(),
                parens: args
                    .is_empty()
                    .then(|| method.span.after().merge(&span.after())),
            });
            return;
        }
        let (fields, props, methods) = self.members(owner, receiver_ty, &method.span);
        self.errors.push(TypeError::UnknownMethod {
            ty,
            method: method.name.to_string(),
            span: method.span.clone(),
            methods,
            props,
            fields,
            bare_call: self.bare_call(id, method, args),
        });
    }

    /// Checks a call of method `def`, the only one by its name, called `name`.
    #[allow(clippy::too_many_arguments)]
    fn call_method(
        &mut self,
        id: Id<Expr>,
        def: DefId,
        name: &str,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> TypeId {
        let DefKind::Func(func) = self.names.def(def).kind else {
            unreachable!("methods are functions")
        };
        let delegating = self.delegating.take();
        let (mut sig, type_args) = self.instantiate(func);
        if !self.on_impl_target(func, &type_args, receiver_ty, method, "method")
            || !self.check_member_there(func, receiver_ty, &method.name, method.span.clone())
        {
            self.infer_all(args);
            return self.u.table.error;
        }
        // A distinct type's, of the type it's made like: the distinct type for that type in
        // what it takes besides `self`, and what it gives.
        if let Some((inner, distinct)) = delegating {
            // Pinned to the type it's made like first, so `Self` in the rest is that.
            let self_ty = match self.u.shallow_ty(sig.params[0]) {
                Ty::Ref { to, .. } => *to,
                _ => sig.params[0],
            };
            let _ = self.u.unify(self_ty, inner);
            for i in 1..sig.params.len() {
                sig.params[i] = self.with_distinct(sig.params[i], inner, distinct);
            }
            sig.ret = self.with_distinct(sig.ret, inner, distinct);
        }
        self.records.methods.insert(id, def);
        self.check_visible(def, &method.span);
        self.check_on_values(func, receiver, receiver_ty, method, Some(args));
        self.written_method_type_args(id, func, &type_args);
        self.require_bounds(func, &type_args, self.span(id));
        if !type_args.is_empty() {
            self.type_args.insert(id, type_args);
        }
        match sig.params.split_first() {
            Some((&self_ty, rest)) => {
                if !self.receive(receiver, self_ty, receiver_ty) {
                    let from = self.ast.funcs[func].params[0]
                        .ty
                        .map(|t| self.ast.types.span(t).clone());
                    self.mismatch(self_ty, receiver_ty, self.span(receiver), from);
                }
                self.check_args_from(id, name, func, 1, rest, args);
            }
            None => {
                self.errors.push(TypeError::WrongArgCount {
                    name: name.to_string(),
                    takes: ArgCount::exactly(0),
                    found: args.len() + 1,
                    span: self.span(id),
                });
            }
        }
        sig.ret
    }

    /// A call of one of the methods every array has, if `receiver` is an array or a reference
    /// to one.
    pub(super) fn array_method(
        &mut self,
        call: Id<Expr>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
        as_prop: bool,
    ) -> Option<TypeId> {
        // `[1, 2, 3].len()`: a collection nothing else decides is an array, and a string a `str`.
        match self.u.var_kind(receiver_ty) {
            Some(VarKind::Collection { element, len }) => {
                let array = self.u.intern(Ty::Array { element, len });
                let _ = self.u.unify(receiver_ty, array);
            }
            Some(VarKind::Text) => {
                let text = self.u.table.text;
                let _ = self.u.unify(receiver_ty, text);
            }
            _ => {}
        }
        let shallow = self.u.shallow(receiver_ty);
        let (array, through) = match *self.u.get(shallow) {
            Ty::Ref { mutable, to } => (self.u.shallow(to), Some(mutable)),
            _ => (shallow, None),
        };
        let (element, is_slice) = match *self.u.get(array) {
            Ty::Array { element, .. } => (element, false),
            Ty::Slice(element) => (element, true),
            // Text is its bytes.
            Ty::Str => (self.u.table.u8, true),
            _ => return None,
        };
        let is_text = *self.u.get(array) == Ty::Str;
        let kind = match self.array_method_kind(call, array, is_text, method, args, as_prop) {
            Ok(kind) => kind,
            Err(ty) => return Some(ty),
        };
        self.records.array_methods.insert(call, kind);

        self.array_method_args(kind, args, element);
        self.check_array_changeable(kind, receiver, array, through, is_slice);
        if kind == ArrayMethod::Get && !self.is_copy(element) {
            self.errors.push(TypeError::NotCopyable {
                ty: self.describe(element),
                span: method.span.clone(),
                repeat: false,
            });
        }

        Some(self.array_method_type(kind, element, is_text))
    }

    /// Which of the array methods `method` calls, if it's one `array` has, called as it
    /// should be: reported if not, `Err` with the call's type.
    fn array_method_kind(
        &mut self,
        call: Id<Expr>,
        array: TypeId,
        is_text: bool,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
        as_prop: bool,
    ) -> Result<ArrayMethod, TypeId> {
        let error = self.u.table.error;
        // `bytes` is text's own.
        let kind = ArrayMethod::from_name(&method.name).filter(|kind| is_text || !kind.text_only());
        let Some(kind) = kind else {
            let methods = ArrayMethod::method_names(is_text);
            self.errors.push(TypeError::UnknownMethod {
                ty: self.describe(array),
                method: method.name.to_string(),
                span: method.span.clone(),
                methods,
                props: vec![ArrayMethod::Len.name().into()],
                fields: Vec::new(),
                bare_call: self.bare_call(call, method, args),
            });
            self.infer_all(args);
            return Err(error);
        };
        // `len` is read as a property, `items.len`.
        if kind.is_prop() && !as_prop {
            self.errors.push(TypeError::MethodIsProp {
                ty: self.describe(array),
                name: method.name.to_string(),
                span: method.span.clone(),
                parens: args
                    .is_empty()
                    .then(|| method.span.after().merge(&self.span(call).after())),
            });
            self.infer_all(args);
            return Err(error);
        }
        if args.len() != kind.arity() {
            self.errors.push(TypeError::WrongArgCount {
                name: method.name.to_string(),
                takes: ArgCount::exactly(kind.arity()),
                found: args.len(),
                span: self.span(call),
            });
            self.infer_all(args);
            return Err(error);
        }
        Ok(kind)
    }

    fn array_method_args(&mut self, kind: ArrayMethod, args: &[Id<Expr>], element: TypeId) {
        // A range of any integer type, or any integer, says which elements.
        if matches!(kind, ArrayMethod::Slice | ArrayMethod::SliceMut) {
            let int = self.u.fresh(VarKind::Integer);
            let range = self.range_of(int);
            match &self.ast.exprs[args[0]] {
                // `1..` and `..2`: the ends left out are the slice's own.
                Expr::Range { start, end, .. } if start.is_none() || end.is_none() => {
                    for &bound in start.iter().chain(end) {
                        self.expect(bound, int, None);
                    }
                    *self.exprs.get_mut(args[0]) = Some(range);
                }
                _ => self.expect(args[0], range, None),
            }
        } else if let Some(&index) = args.first() {
            let int = self.u.fresh(VarKind::Integer);
            self.expect(index, int, None);
        }
        if kind == ArrayMethod::Set {
            self.expect(args[1], element, None);
        }
    }

    /// Changing an element changes the array: it has to be changeable, or behind a `&mut`.
    fn check_array_changeable(
        &mut self,
        kind: ArrayMethod,
        receiver: Id<Expr>,
        array: TypeId,
        through: Option<bool>,
        is_slice: bool,
    ) {
        if !matches!(
            kind,
            ArrayMethod::Set | ArrayMethod::GetMut | ArrayMethod::SliceMut
        ) {
            return;
        }
        let borrow = kind != ArrayMethod::Set;
        match through {
            Some(true) => {}
            Some(false) if *self.u.get(array) == Ty::Str => {
                self.errors.push(TypeError::ReadOnlyStr {
                    span: self.span(receiver),
                })
            }
            Some(false) if is_slice => self.errors.push(TypeError::ReadOnlySlice {
                span: self.span(receiver),
            }),
            Some(false) => self.errors.push(TypeError::BehindSharedReference {
                span: self.span(receiver),
                borrow,
            }),
            None => self.check_mutable(receiver, borrow),
        }
    }

    fn array_method_type(&mut self, kind: ArrayMethod, element: TypeId, is_text: bool) -> TypeId {
        match kind {
            // The length is a constant, usable as any integer type.
            ArrayMethod::Len => self.u.fresh(VarKind::Integer),
            ArrayMethod::Get => self.u.intern(Ty::Optional(element)),
            ArrayMethod::GetRef | ArrayMethod::GetMut => {
                let reference = self.u.intern(Ty::Ref {
                    mutable: kind == ArrayMethod::GetMut,
                    to: element,
                });
                self.u.intern(Ty::Optional(reference))
            }
            ArrayMethod::Set => self.u.table.bool,
            ArrayMethod::Slice if is_text => {
                let str = self.u.table.str_ref;
                self.u.intern(Ty::Optional(str))
            }
            ArrayMethod::Slice | ArrayMethod::SliceMut => {
                let slice = self.u.intern(Ty::Slice(element));
                let view = self.u.intern(Ty::Ref {
                    mutable: kind == ArrayMethod::SliceMut,
                    to: slice,
                });
                self.u.intern(Ty::Optional(view))
            }
            ArrayMethod::Bytes => {
                let u8 = self.u.table.u8;
                let bytes = self.u.intern(Ty::Slice(u8));
                self.u.intern(Ty::Ref {
                    mutable: false,
                    to: bytes,
                })
            }
        }
    }

    /// Whether function `def` takes a `self`, written or, for a property, not: whether it can
    /// be called as `value.name(…)`.
    /// Whether `func` is a type's own method, in an `impl` block of its, not a trait's.
    fn is_own_method(&self, func: Id<Func>) -> bool {
        !self.ast.funcs[func].in_trait
            && (self.names.impl_of(func)).is_some_and(|block| self.names.impls[block].trait_.is_none())
    }

    /// The traits `funcs` implement, by name, if each is a trait's method: none if one isn't.
    fn traits_of(&self, funcs: impl Iterator<Item = Id<Func>>) -> Vec<String> {
        let mut traits = Vec::new();
        for f in funcs {
            let Some(t) = self.names.impl_of(f).and_then(|block| self.names.impls[block].trait_) else {
                return Vec::new();
            };
            let name = self.names.def(t).name.to_string();
            if !traits.contains(&name) {
                traits.push(name);
            }
        }
        traits
    }

    /// Whether `func` is a trait's method, in an implementation of the trait.
    pub(super) fn implements_trait(&self, func: Id<Func>) -> bool {
        (self.names.impl_of(func)).is_some_and(|block| self.names.impls[block].trait_.is_some())
    }

    fn takes_self(&self, def: DefId) -> bool {
        let DefKind::Func(f) = self.names.def(def).kind else {
            return false;
        };
        let func = &self.ast.funcs[f];
        func.prop || func.params.first().is_some_and(|p| &*p.name.name == "self")
    }

    /// A method call `receiver.name(args)` where several methods have that name: the one
    /// whose `self` takes the receiver, whose other parameters fit the arguments and whose
    /// result fits `expected`. Of several, the one taking the receiver as it is, then by `&`,
    /// then by `&mut`: `list.get(0)` is the `&self` one unless a `&mut` result is expected.
    #[allow(clippy::too_many_arguments)]
    fn overloaded_method(
        &mut self,
        call: Id<Expr>,
        name: &str,
        first: DefId,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        args: &[Id<Expr>],
        expected: Option<TypeId>,
    ) -> TypeId {
        // A closure whose parameters aren't written says nothing until it's known what it's
        // given: the other arguments choose, then it's checked as the chosen one wants.
        // A distinct type's, of the type it's made like: each candidate with the distinct type
        // for that type in what it takes besides `self`, and what it gives, as `call_method`.
        let delegating = self.delegating.take();
        let untyped: Vec<bool> = args.iter().map(|&a| self.untyped(a)).collect();
        let found: Vec<TypeId> = (args.iter().zip(&untyped))
            .map(|(&a, &untyped)| match untyped {
                true => self.u.fresh(VarKind::Any),
                false => self.infer(a),
            })
            .collect();
        let mut fitting = Vec::new();
        // One only some instances have, where this isn't one of them: not a candidate.
        let mut not_here = None;
        // If several fit numbers nothing has decided yet, `[1.0, 2.0].normalize()`, they're
        // settled to `f64` and `i32`, as they would be anyway, and it's chosen again.
        for defaulted in [false, true] {
            if defaulted {
                let mut settled = self.default_numbers(receiver_ty);
                for &ty in &found {
                    settled |= self.default_numbers(ty);
                }
                if !settled {
                    break;
                }
                fitting.clear();
            }
            // Ones the arguments fit but whose result isn't what's expected: chosen if nothing
            // else fits, so what's wrong is said of the result, not the arguments.
            let mut fit_args = Vec::new();
            for attempt in ATTEMPTS {
                for def in self.names.overloads(first) {
                    let DefKind::Func(func) = self.names.def(def).kind else {
                        continue;
                    };
                    if !self.takes_self(def) {
                        continue;
                    }
                    if self.member_holds(func, receiver_ty) == Some(false) {
                        not_here.get_or_insert(func);
                        continue;
                    }
                    if !self.count_fits(func, 1, found.len(), attempt.defaults) {
                        continue;
                    }
                    let (mut sig, type_args) = self.instantiate(func);
                    if let Some((inner, distinct)) = delegating
                        && let Some(&first_param) = sig.params.first()
                    {
                        let self_ty = self.referent(first_param);
                        let _ = self.u.unify(self_ty, inner);
                        for i in 1..sig.params.len() {
                            sig.params[i] = self.with_distinct(sig.params[i], inner, distinct);
                        }
                        sig.ret = self.with_distinct(sig.ret, inner, distinct);
                    }
                    let Some((&self_ty, rest)) = sig.params.split_first() else {
                        continue;
                    };
                    let Some(cost) = self.receiver_cost(self_ty, receiver_ty) else {
                        continue;
                    };
                    // The receiver decides the impl's parameters, so `.read()` of an `Alloc<T>`
                    // gives `T`s, not anything. Only a receiver without unknowns, so the only
                    // variables bound are this candidate's own.
                    let (wanted, given) = (self.referent(self_ty), self.referent(receiver_ty));
                    if !self.has_unknowns(given) {
                        let _ = self.u.unify(wanted, given);
                    }
                    // Each candidate's own unknown for each untyped closure.
                    let found: Vec<TypeId> = (found.iter().zip(&untyped))
                        .map(|(&ty, &untyped)| {
                            if untyped {
                                self.u.fresh(VarKind::Any)
                            } else {
                                ty
                            }
                        })
                        .collect();
                    let closures_fit =
                        (args.iter().zip(rest).zip(&found)).all(|((&arg, &param), &ty)| {
                            self.untyped_fits(arg, ty, param, func, &type_args)
                        });
                    let fits = closures_fit && self.args_fit(rest, &found, attempt.converting);
                    if fits && expected.is_none_or(|e| self.u.could_fit(e, sig.ret)) {
                        fitting.push((cost, def, func, sig, type_args));
                    } else if fits {
                        fit_args.push((attempt, (cost, def, func, sig, type_args)));
                    }
                }
                if !fitting.is_empty() {
                    break;
                }
            }
            if fitting.is_empty() {
                fitting = first_fitting(fit_args);
            }
            if let Some(cheapest) = fitting.iter().map(|f| f.0).min() {
                fitting.retain(|f| f.0 == cheapest);
            }
            // The type's own method before a trait's of the same name: implementing a trait,
            // or a trait gaining a method, never makes a call that worked ambiguous.
            if fitting.iter().any(|f| self.is_own_method(f.2)) {
                fitting.retain(|f| self.is_own_method(f.2));
            }
            if fitting.len() <= 1 {
                break;
            }
        }
        let candidates = |c: &Self, defs: Vec<DefId>| -> Vec<(String, Span)> {
            (defs.into_iter())
                .filter_map(|d| match c.names.def(d).kind {
                    DefKind::Func(f) => Some((c.signature_text(f), c.names.def(d).span.clone())),
                    _ => None,
                })
                .collect()
        };
        let method_span = match &self.ast.exprs[call] {
            Expr::MethodCall { method, .. } => method.span.clone(),
            _ => self.span(call),
        };
        // Only there for some instances: none of them here, or not known which.
        let unknown = (fitting.iter()).find(|f| self.member_holds(f.2, receiver_ty).is_none());
        let only_some = match (fitting.is_empty(), unknown) {
            (true, _) => not_here,
            (false, Some(f)) if fitting.len() > 1 => Some(f.2),
            _ => None,
        };
        if let Some(func) = only_some {
            self.check_member_there(func, receiver_ty, name, method_span);
            return self.u.table.error;
        }
        if fitting.len() != 1 {
            let error = match fitting.is_empty() {
                true => TypeError::NoMatchingOverload {
                    name: name.to_string(),
                    args: std::iter::once(receiver_ty)
                        .chain(found.iter().copied())
                        .map(|t| self.describe(t))
                        .collect(),
                    candidates: candidates(
                        self,
                        (self.names.overloads(first).into_iter())
                            .filter(|&d| self.takes_self(d))
                            .collect(),
                    ),
                    span: self.span(call),
                },
                false => TypeError::AmbiguousCall {
                    name: name.to_string(),
                    candidates: candidates(self, fitting.iter().map(|f| f.1).collect()),
                    traits: self.traits_of(fitting.iter().map(|f| f.2)),
                    span: self.span(call),
                },
            };
            self.errors.push(error);
            return self.u.table.error;
        }
        let (_, def, func, sig, type_args) = fitting.pop().expect("exactly one");
        if !self.check_member_there(func, receiver_ty, name, method_span) {
            return self.u.table.error;
        }
        self.records.methods.insert(call, def);
        if let Expr::MethodCall { method, .. } = &self.ast.exprs[call] {
            self.check_visible(def, &method.span);
            self.check_on_values(func, receiver, receiver_ty, method, Some(args));
        }
        self.written_method_type_args(call, func, &type_args);
        self.require_bounds(func, &type_args, self.span(call));
        if !type_args.is_empty() {
            self.type_args.insert(call, type_args);
        }
        let self_ty = sig.params[0];
        self.receive(receiver, self_ty, receiver_ty);
        for (i, ((&arg, &param), &ty)) in args.iter().zip(&sig.params[1..]).zip(&found).enumerate()
        {
            if untyped[i] {
                let declared = &self.ast.funcs[func].params[i + 1];
                let from = declared.ty.map(|t| self.ast.types.span(t).clone());
                self.expect(arg, param, from);
                continue;
            }
            if !self.coerce_declared(arg, param, ty) {
                let declared = &self.ast.funcs[func].params[i + 1];
                let from = declared.ty.map(|t| self.ast.types.span(t).clone());
                self.mismatch_at(arg, param, ty, from);
            }
        }
        sig.ret
    }

    /// Whether what argument `expr` is, is its parameter's to say: a closure with a parameter whose
    /// type isn't written, `(i) => …`, or a variant several enums have, `Arm`.
    pub(super) fn untyped(&self, expr: Id<Expr>) -> bool {
        self.names.ambiguous_variants(expr).is_some() || matches!(&self.ast.exprs[expr], Expr::Closure { params, .. } if params.iter().any(|p| p.ty.is_none()))
    }

    /// Whether `arg`, of type `found`, could be given for `param` of candidate `func`
    /// (instantiated with `type_args`), as far as can be said before it's checked. A variant
    /// several enums have: `param` is one of those, or not known. A closure: it takes as many parameters as `param`'s `fn(…)` type,
    /// or its type parameter's `fn(…)` bound, says, and those it writes the types of fit.
    /// Anything else is left to checking it.
    pub(super) fn untyped_fits(
        &mut self,
        arg: Id<Expr>,
        found: TypeId,
        param: TypeId,
        func: Id<Func>,
        type_args: &[TypeId],
    ) -> bool {
        if self.names.ambiguous_variants(arg).is_some() {
            return !matches!(self.u.shallow_ty(self.enum_in(param)), Ty::Struct(..))
                || self.variant_of(arg, param).is_some();
        }
        let Expr::Closure { params, .. } = &self.ast.exprs[arg] else {
            return true;
        };
        let arity = params.len();
        let written: Vec<bool> = params.iter().map(|p| p.ty.is_some()).collect();
        // What a closure with its types written takes, as it was inferred.
        let takes = match self.u.shallow_ty(found).clone() {
            Ty::Closure(def, args) => match self
                .closure_signature(def, &args)
                .map(|s| self.u.shallow_ty(s).clone())
            {
                Some(Ty::Fn { params, .. }) => Some(params),
                _ => None,
            },
            _ => None,
        };
        let param = self.u.shallow(param);
        let signature = match self.u.shallow_ty(param) {
            Ty::Fn { .. } => Some(param),
            // A type parameter called some way, `F: fn(A) -> A`: that way, with this
            // candidate's own unknowns for its parameters.
            _ => (type_args.iter().zip(self.names.type_params(func)))
                .find(|&(&arg, _)| self.u.shallow(arg) == param)
                .and_then(|(_, def)| self.signatures.get(def).copied())
                .map(|signature| {
                    let subst: Vec<(DefId, TypeId)> = self
                        .names
                        .type_params(func)
                        .iter()
                        .copied()
                        .zip(type_args.iter().copied())
                        .collect();
                    self.substitute(signature, &subst)
                }),
        };
        match signature.map(|s| self.u.shallow_ty(s).clone()) {
            Some(Ty::Fn { params, .. }) if params.len() != arity => false,
            Some(Ty::Fn { params, .. }) => match takes {
                Some(takes) => (params.iter().zip(&takes).zip(&written))
                    .filter(|(_, written)| **written)
                    .all(|((&wanted, &given), _)| self.u.could_fit(wanted, given)),
                None => true,
            },
            _ => true,
        }
    }

    fn referent(&self, ty: TypeId) -> TypeId {
        match self.u.shallow_ty(ty) {
            Ty::Ref { to, .. } => *to,
            _ => ty,
        }
    }

    /// How much a receiver of type `found` changes to be a `self` of type `expected`, without
    /// changing anything; `None` if it can't be.
    fn receiver_cost(&self, expected: TypeId, found: TypeId) -> Option<ReceiverCost> {
        let wanted = self.u.shallow_ty(expected).clone();
        let given = self.u.shallow_ty(found).clone();
        match (wanted, given) {
            (Ty::Ref { mutable, to }, given) if !matches!(given, Ty::Ref { .. } | Ty::Error) => {
                self.u.could_fit(to, found).then_some(if mutable {
                    ReceiverCost::BorrowedMut
                } else {
                    ReceiverCost::Changed
                })
            }
            (
                Ty::Ref { mutable: m, to },
                Ty::Ref {
                    mutable: n,
                    to: given,
                },
            ) if self.u.could_fit(to, given) => match (m, n) {
                (false, true) => Some(ReceiverCost::Changed),
                _ => (m == n).then_some(ReceiverCost::AsItIs),
            },
            (Ty::Ref { .. }, Ty::Ref { .. }) => None,
            (wanted, Ty::Ref { to, .. }) if !matches!(wanted, Ty::Var(_)) => {
                (self.u.could_fit(expected, to) && self.is_copy(to))
                    .then_some(ReceiverCost::Changed)
            }
            _ => (self.u.could_fit(expected, found)).then_some(ReceiverCost::AsItIs),
        }
    }

    /// A call of one of the methods every typed pointer has, if the receiver is one.
    fn pointer_method(
        &mut self,
        call: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> Option<TypeId> {
        let Ty::Ptr(element) = *self.u.shallow_ty(receiver_ty) else {
            return None;
        };
        let (error, unit, bool) = (self.u.table.error, self.u.table.unit, self.u.table.bool);
        let counts = self.u.shallow(element) == self.u.table.usize;
        let kind = PointerMethod::from_name(&method.name).filter(|m| !m.is_prop() && (counts || !m.counts()));
        let Some(kind) = kind else {
            let methods = (PointerMethod::ALL.iter())
                .filter(|m| !m.is_prop() && (counts || !m.counts()))
                .map(|m| m.name().to_string())
                .collect();
            self.errors.push(TypeError::UnknownMethod {
                ty: self.describe(receiver_ty),
                method: method.name.to_string(),
                span: method.span.clone(),
                methods,
                props: Vec::new(),
                fields: Vec::new(),
                bare_call: self.bare_call(call, method, args),
            });
            self.infer_all(args);
            return Some(error);
        };
        if args.len() != kind.arity() {
            self.errors.push(TypeError::WrongArgCount {
                name: method.name.to_string(),
                takes: ArgCount::exactly(kind.arity()),
                found: args.len(),
                span: self.span(call),
            });
            self.infer_all(args);
            return Some(error);
        }
        self.records.pointer_methods.insert(call, kind);
        // The first argument is a count or an index.
        let usize = self.u.table.usize;
        if let Some(&first) = args.first() {
            self.expect(first, usize, None);
        }
        Some(match kind {
            // It changes the pointer it's called on into the new one.
            PointerMethod::Resize => {
                if let Expr::MethodCall { receiver, .. } = self.ast.exprs[call] {
                    self.check_mutable(receiver, false);
                }
                unit
            }
            PointerMethod::Free => unit,
            PointerMethod::Take => element,
            PointerMethod::Put => {
                self.expect(args[1], element, None);
                unit
            }
            PointerMethod::At | PointerMethod::AtMut => self.u.intern(Ty::Ref {
                mutable: kind == PointerMethod::AtMut,
                to: element,
            }),
            PointerMethod::View | PointerMethod::ViewMut => {
                let slice = self.u.intern(Ty::Slice(element));
                self.u.intern(Ty::Ref {
                    mutable: kind == PointerMethod::ViewMut,
                    to: slice,
                })
            }
            PointerMethod::IsNull | PointerMethod::Release => bool,
            PointerMethod::Owners => element,
            PointerMethod::Capacity => unreachable!("a `*[T]`'s, read as a field"),
            PointerMethod::Many => self.u.intern(Ty::PtrSlice(element)),
            PointerMethod::Retain => unit,
        })
    }

    /// `most.max(d)` of a `let mut most = 0.0`: a number written with a point that nothing has
    /// said the type of yet is of the one its method is given, as `most + d` makes it.
    fn number_by_args(&mut self, receiver_ty: TypeId, args: &[Id<Expr>]) {
        for &arg in args {
            if self.u.var_kind(self.u.shallow(receiver_ty)) != Some(VarKind::Float) {
                return;
            }
            if self.untyped(arg) || matches!(self.ast.exprs[arg], Expr::Out(_)) {
                continue;
            }
            let ty = self.infer(arg);
            self.looked_at.insert(arg, ty);
            if matches!(self.u.shallow_ty(ty), Ty::Float(_)) {
                let _ = self.u.unify(receiver_ty, ty);
            }
        }
    }

    /// The definition built-in type `ty`'s own methods hang on, looking through a reference;
    /// an integer not settled yet is an `i32`'s, a float an `f32`'s.
    pub(super) fn primitive_owner(&self, ty: TypeId) -> Option<DefId> {
        let mut ty = self.u.shallow(ty);
        if let Ty::Ref { to, .. } = self.u.get(ty) {
            ty = self.u.shallow(*to);
        }
        if matches!(self.u.get(ty), Ty::PtrSlice(_)) {
            return self.names.ptr_slice();
        }
        let primitive = match self.u.var_kind(ty) {
            Some(VarKind::Int | VarKind::Integer) => som_ast::Primitive::I32,
            Some(VarKind::Float) => som_ast::Primitive::F32,
            Some(VarKind::Text) => som_ast::Primitive::Str,
            _ => crate::impls::primitive_of(self.u.get(ty))?,
        };
        self.names.primitive(primitive)
    }

    /// Whether `receiver_ty`, looking through a reference, could be what the impl block of
    /// method `func` is for, with `type_args` its instantiation. A `Vector<i32, 3>` isn't the
    /// `Vector<T, 1>` of `impl<T> Vector<T, 1>`: reported as that, before its `self` is
    /// compared and the difference gets lost in a mismatch about borrowing.
    fn on_impl_target(
        &mut self,
        func: Id<Func>,
        type_args: &[TypeId],
        receiver_ty: TypeId,
        name: &som_ast::Ident,
        what: &'static str,
    ) -> bool {
        if self.impl_target_fits(func, type_args, receiver_ty) {
            return true;
        }
        self.not_on_impl_target(&[func], receiver_ty, name, what);
        false
    }

    /// Reports that none of `funcs`, methods or properties called `name`, is in an impl block
    /// for `receiver_ty`, naming each block's target.
    pub(super) fn not_on_impl_target(
        &mut self,
        funcs: &[Id<Func>],
        receiver_ty: TypeId,
        name: &som_ast::Ident,
        what: &'static str,
    ) {
        let mut found = self.u.shallow(receiver_ty);
        if let Ty::Ref { to, .. } = *self.u.get(found) {
            found = self.u.shallow(to);
        }
        let targets = (funcs.iter())
            .filter_map(|&func| {
                let index = self.names.impl_of(func)?;
                let target = self.impls[index].target?;
                Some((
                    self.u.display(target, self.names),
                    self.impl_target_span(index),
                ))
            })
            .collect();
        self.errors.push(TypeError::NotOnImplTarget {
            ty: self.describe(found),
            what,
            name: name.name.to_string(),
            targets,
            span: name.span.clone(),
        });
    }

    /// What a value of `ty`, of struct or built-in type `owner`, has that's seen from `at`:
    /// its fields, properties and methods, by name.
    pub(super) fn members(
        &mut self,
        owner: DefId,
        ty: TypeId,
        at: &Span,
    ) -> (Vec<String>, Vec<String>, Vec<String>) {
        let viewer = self.viewer(at);
        let visible = |c: &Self, def: DefId| {
            visibility::hidden(c.ast, c.names, def, viewer.clone()).is_none()
        };
        let fields = match self.names.def(owner).kind {
            DefKind::Struct(s) => (self.ast.structs[s].fields.iter().enumerate())
                .filter(|&(i, _)| {
                    visibility::hidden_field(self.ast, self.names, s, i, viewer.clone()).is_none()
                })
                .map(|(_, f)| f.name.name.to_string())
                .collect(),
            _ => Vec::new(),
        };
        let props: Vec<String> = (self.props_for(owner, ty).into_iter())
            .filter(|name| (self.names.props(owner, name).iter()).any(|&d| visible(self, d)))
            .collect();
        // Only what takes `self` can be called on a value: not `string::from`. Nor what
        // the language calls itself: `drop`, `share`, and the operators' `add` and `eq`.
        let takes_self = |c: &Self, def: DefId| match c.names.def(def).kind {
            DefKind::Func(f) => {
                let implicit = (c.names.impl_of(f))
                    .and_then(|i| c.names.impls[i].trait_)
                    .and_then(|t| c.names.lang_of(t))
                    .is_some_and(LangTrait::called_implicitly);
                !implicit
                    && (c.ast.funcs[f].params.first())
                        .is_some_and(|p| &*p.name.name == som_lang::SELF_VALUE)
            }
            _ => false,
        };
        let mut methods: Vec<String> = (self.names.methods_of(owner).into_iter())
            .filter(|&(_, def)| visible(self, def) && takes_self(self, def))
            .map(|(name, _)| name.to_string())
            .collect();
        // A distinct type's, of the type it's made like.
        (self.names.impls.iter())
            .filter(|i| i.owner == Some(owner))
            .for_each(|i| methods.extend(i.uses.iter().map(|u| u.name.to_string())));
        methods.sort();
        methods.dedup();
        (fields, props, methods)
    }

    pub(super) fn impl_target_fits(
        &mut self,
        func: Id<Func>,
        type_args: &[TypeId],
        receiver_ty: TypeId,
    ) -> bool {
        let Some(index) = self.names.impl_of(func) else {
            return true;
        };
        let Some(target) = self.impls[index].target else {
            return true;
        };
        let Some(args) = type_args.get(..self.impls[index].params.len()) else {
            return true;
        };
        let subst = self.impls[index].subst(args);
        let wanted = crate::impls::substitute(&mut self.u.table, target, &subst);
        let wanted = self.u.normalize(wanted);
        // Through a reference on either side: a `str` is one already.
        let unref = |u: &Unifier, ty: TypeId| match *u.shallow_ty(ty) {
            Ty::Ref { to, .. } => u.shallow(to),
            _ => u.shallow(ty),
        };
        let found = unref(&self.u, receiver_ty);
        self.u.could_fit(unref(&self.u, wanted), found)
    }
}
