use som_ast::{Expr, Func, Id};
use som_lang::LangTrait;
use som_resolve::{DefId, DefKind};

use super::Checker;
use crate::{AliasStep, ArrayMethod, PointerMethod};
use crate::error::TypeError;
use crate::impls::find_impl;
use crate::ty::{Ty, TypeId, Value};
use crate::unify::VarKind;

impl Checker<'_> {
    pub(super) fn infer_field(
        &mut self,
        id: Id<Expr>,
        object: Id<Expr>,
        field: &som_ast::Ident,
    ) -> TypeId {
        let error = self.u.table.error;
        let object_ty = self.infer_object(object);
        let object_ty = self.through_references(object, object_ty);
        // `node.value` of a `Rc<Node>`: what it shares.
        let object_ty = self.through_shared(object, object_ty, &field.name);
        // `"abc".len`: text in quotes is a `string`, with its props, and a character a `char`.
        self.text_as_string(object_ty);
        self.character_as_char(object_ty);
        // Built in: `*[T]`'s declared prop is this one.
        let slots = match *self.u.shallow_ty(object_ty) {
            Ty::Ref { to, .. } => matches!(self.u.shallow_ty(to), Ty::PtrSlice(_)),
            ref ty => matches!(ty, Ty::PtrSlice(_)),
        };
        if slots && *field.name == *som_lang::CAPACITY {
            self.records.pointer_methods.insert(id, PointerMethod::Capacity);
            return self.u.table.usize;
        }
        // `list.len`, with a private field and a `pub prop` both called `len`: the
        // field where it's seen, so its own code can change it, the prop elsewhere.
        if !self.field_seen(object_ty, field)
            && let Some(ty) = self.prop_access(id, object, object_ty, field)
        {
            return ty;
        }
        if ArrayMethod::from_name(&field.name) == Some(ArrayMethod::Len)
            && let Some(ty) = self.array_method(id, object, object_ty, field, &[], true)
        {
            return ty;
        }
        if slots {
            let (available, props, methods) = match self.names.ptr_slice() {
                Some(owner) => self.members(owner, object_ty, &field.span),
                None => Default::default(),
            };
            self.errors.push(TypeError::UnknownField {
                ty: self.u.display(self.u.shallow(object_ty), self.names),
                field: field.name.to_string(),
                available,
                props,
                methods,
                span: field.span.clone(),
            });
            return error;
        }
        // `xs.length`: an array or slice has `len` and its methods, nothing else.
        if self.is_collection(object_ty) {
            let methods = ArrayMethod::method_names(false);
            self.errors.push(TypeError::UnknownField {
                ty: self.u.display(self.u.shallow(object_ty), self.names),
                field: field.name.to_string(),
                available: Vec::new(),
                props: vec![ArrayMethod::Len.name().into()],
                methods,
                span: field.span.clone(),
            });
            return error;
        }
        let mut viewed = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(viewed) {
            viewed = self.u.shallow(to);
        }
        // `items.len` of something with a method of that name, not a field.
        if matches!(
            self.u.get(viewed),
            Ty::Array { .. } | Ty::Slice(_) | Ty::Str
        ) && ArrayMethod::from_name(&field.name).is_some()
        {
            self.errors.push(TypeError::FieldIsMethod {
                ty: self.describe(object_ty),
                name: field.name.to_string(),
                span: field.span.clone(),
            });
            return error;
        }
        // `size.w`: the tuple's value named `w`.
        if let Some(parts) = self.tuple_parts(viewed) {
            if let Some(at) = self.tuple_field(&parts, field) {
                self.records.fields.insert(id, at);
                return parts.values[at];
            }
            let names: Vec<String> = (parts.names.iter())
                .filter_map(|&name| self.tuple_name(name))
                .map(|name| name.to_string())
                .collect();
            self.errors.push(TypeError::UnknownField {
                ty: self.u.display(viewed, self.names),
                field: field.name.to_string(),
                available: names,
                props: Vec::new(),
                methods: Vec::new(),
                span: field.span.clone(),
            });
            return error;
        }
        let Some((owner, args)) = self.struct_of(object_ty, object) else {
            return error;
        };
        let DefKind::Struct(s) = self.names.def(owner).kind else {
            // A distinct type: none of the fields of the type it's made like.
            let (available, props, methods) = self.members(owner, object_ty, &field.span);
            self.errors.push(TypeError::UnknownField {
                ty: self.names.def(owner).name.to_string(),
                field: field.name.to_string(),
                available,
                props,
                methods,
                span: field.span.clone(),
            });
            return error;
        };
        if self.ast.structs[s].is_enum() {
            return self.common_field(id, s, &args, field);
        }
        let fields = &self.ast.structs[s].fields;
        match fields.iter().position(|f| f.name.name == field.name) {
            Some(index) => {
                self.records.fields.insert(id, index);
                self.check_field_visible(s, index, &field.span);
                // Written in terms of the struct's type parameters: fill in its arguments.
                let subst = self.struct_subst(s, &args);
                self.substitute(self.records.structs[s][index], &subst)
            }
            None if self.names.method(owner, &field.name).is_some() => {
                self.errors.push(TypeError::FieldIsMethod {
                    ty: self.describe(object_ty),
                    name: field.name.to_string(),
                    span: field.span.clone(),
                });
                error
            }
            None => {
                let (available, props, methods) = self.members(owner, object_ty, &field.span);
                self.errors.push(TypeError::UnknownField {
                    ty: self.names.def(owner).name.to_string(),
                    field: field.name.to_string(),
                    available,
                    props,
                    methods,
                    span: field.span.clone(),
                });
                error
            }
        }
    }

    pub(super) fn struct_of(&mut self, ty: TypeId, expr: Id<Expr>) -> Option<(DefId, Vec<TypeId>)> {
        let outer = self.u.shallow(ty);
        let mut ty = outer;
        if let Ty::Ref { to, .. } = self.u.get(ty) {
            ty = self.u.shallow(*to);
        }
        // `&mut x` of an `x` that's already a reference: say so, not that it isn't a struct.
        if let Ty::Ref { to, .. } = *self.u.get(ty)
            && matches!(self.u.shallow_ty(to), Ty::Struct(..))
        {
            let span = self.span(expr);
            self.errors.push(TypeError::ReferenceToReference {
                object: span.get_text().to_string(),
                ty: self.describe(outer),
                span,
            });
            return None;
        }
        match self.u.get(ty) {
            Ty::Struct(def, args) => Some((*def, args.clone())),
            Ty::Error => None,
            Ty::Var(_) if self.u.var_kind(ty) == Some(VarKind::Any) => {
                self.errors.push(TypeError::CannotInfer {
                    span: self.span(expr),
                });
                None
            }
            // `get(i).value`: it may hold nothing, which is what to say.
            Ty::Optional(_) => {
                let span = self.span(expr);
                self.errors.push(TypeError::MemberOfOptional {
                    object: span.get_text().to_string(),
                    ty: self.describe(ty),
                    variable: matches!(self.ast.exprs[expr], Expr::Var(_)),
                    span,
                });
                None
            }
            _ => {
                self.errors.push(TypeError::NotAStruct {
                    ty: self.describe(ty),
                    span: self.span(expr),
                });
                None
            }
        }
    }

    /// `pair[0]` of a tuple holding `values`: the field it's in, recorded as `pair.0`'s would
    /// be. Which one has to be written out, as each can be of another type.
    fn tuple_index(&mut self, id: Id<Expr>, index: Id<Expr>, values: &[TypeId]) -> TypeId {
        let usize = self.u.table.usize;
        self.expect(index, usize, None);
        let at = match self.ast.exprs[index] {
            Expr::Int(at) => usize::try_from(at).ok().filter(|&at| at < values.len()),
            _ => None,
        };
        let Some(at) = at else {
            self.errors.push(TypeError::TupleIndex {
                index: match self.ast.exprs[index] {
                    Expr::Int(at) => Some(at),
                    _ => None,
                },
                len: values.len(),
                span: self.span(index),
            });
            return self.u.table.error;
        };
        self.records.fields.insert(id, at);
        values[at]
    }

    /// `values[i]`: a struct or slice through its `Index`; an array directly, a written-out
    /// index checked against its length here and any other left to the prover.
    pub(super) fn index(&mut self, id: Id<Expr>, object: Id<Expr>, index: Id<Expr>) -> TypeId {
        let error = self.u.table.error;
        let object_ty = self.infer_object(object);
        // `s[0]` of a `&&[i32]`: read through to the `&[i32]`, as `s.len` is.
        let object_ty = self.through_references(object, object_ty);
        // `" "[0]`: text in quotes is a `string`, indexed as one.
        self.text_as_string(object_ty);
        // What `Index::at` lends, as a place; `at_mut`'s where it's changed (see `index_mut`).
        // That `i` is below its `len` is the prover's to check.
        let mut base = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        // `pair[0]`: a tuple's value, read as a field is.
        if let Some(parts) = self.tuple_parts(base) {
            return self.tuple_index(id, index, &parts.values);
        }
        let is_slice = matches!(self.u.get(base), Ty::Slice(_));
        if is_slice || matches!(self.u.get(base), Ty::Struct(..)) {
            if let Some(ty) = self.index_call(id, object, object_ty, base, index, LangTrait::Index)
            {
                return ty;
            }
            self.errors.push(TypeError::IndexNotArray {
                ty: self.describe(object_ty),
                span: self.span(object),
                get: self.get_suggestion(object, index),
            });
            self.infer(index);
            return error;
        }
        // A number written out is a position; a variable can be any integer type, or a
        // distinct type made like one: `registers[address]`, an `Address` that's a `u4`.
        let written = matches!(self.ast.exprs[index], Expr::Int(_));
        if written {
            self.expect(index, self.u.table.usize, None);
        } else {
            let index_ty = self.u.fresh(VarKind::Integer);
            self.hints.expected = Some(index_ty);
            let found = self.infer(index);
            if matches!(self.ast.exprs[index], Expr::Cast { .. }) {
                self.note_cast_site(index, crate::CastSite::Index);
            }
            self.note_unwrapped_in_index(index);
            let distinct_integer = self
                .distinct_of(found)
                .is_some_and(|(_, _, inner)| matches!(self.u.shallow_ty(inner), Ty::Int(_)));
            if !distinct_integer && !self.coerce(index, index_ty, found) {
                self.mismatch_at(index, index_ty, found, None);
            }
        }
        // `[1, 2, 3][0]`: a collection nothing else decides is an array.
        if let Some(VarKind::Collection { element, len }) = self.u.var_kind(object_ty) {
            let array = self.u.intern(Ty::Array { element, len });
            let _ = self.u.unify(object_ty, array);
        }
        // Elements are reachable through one reference, as fields are.
        let mut viewed = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(viewed) {
            viewed = self.u.shallow(to);
        }
        let (element, len) = match *self.u.get(viewed) {
            Ty::Array { element, len } => (element, len),
            Ty::Error => return error,
            _ => {
                self.errors.push(TypeError::IndexNotArray {
                    ty: self.describe(object_ty),
                    span: self.span(object),
                    get: self.get_suggestion(object, index),
                });
                return error;
            }
        };
        let len_ty = self.u.normalize(len);
        // Anything but a number written out: the prover checks it's below the length.
        let Expr::Int(at) = self.ast.exprs[index] else {
            return element;
        };
        match *self.u.shallow_ty(len_ty) {
            Ty::Value(Value::Int(n)) if (at as u128) < n => {}
            Ty::Value(Value::Int(n)) => self.errors.push(TypeError::IndexOutOfBounds {
                index: at as u128,
                len: n,
                span: self.span(index),
            }),
            // `N`, a value parameter: the prover checks it against what's known of `N` there,
            // `if N >= 3` or `@require N >= 3`.
            Ty::Error | Ty::Param(_) => {}
            _ => self.errors.push(TypeError::IndexUnknownLength {
                len: self.u.display(len_ty, self.names),
                span: self.span(index),
                get: self.get_suggestion(object, index),
            }),
        }
        element
    }

    /// `object`, of type `ty`, read through to what it shares when it's an `Rc<T>` or an `Arc<T>` without a
    /// member called `name` of its own: `node.value` is `node.get().value`. Gives the type
    /// it's read as: the `&T` its `get` lends, which can't change what it refers to.
    pub(super) fn through_shared(&mut self, object: Id<Expr>, ty: TypeId, name: &str) -> TypeId {
        let Ty::Struct(def, ref args) = *self.u.shallow_ty(ty) else {
            return ty;
        };
        use som_lang::LangStruct::{Arc, Rc};
        if ![Rc, Arc].iter().any(|&shared| self.names.lang_struct(shared) == Some(def)) {
            return ty;
        }
        let [inner] = args[..] else {
            return ty;
        };
        let own = self.names.method(def, name).is_some() || !self.names.props(def, name).is_empty();
        if own {
            return ty;
        }
        let lent = self.u.intern(Ty::Ref {
            mutable: false,
            to: inner,
        });
        self.records.shared.insert(object);
        lent
    }

    /// `values[i]` of type `base`: a call of `method`, `at` from its `impl Index` or
    /// `at_mut` from its `impl IndexMut`, giving what it lends. `None` if it has none.
    /// `each .sparse`: any one of what's in it, as `[i]` would read it, unwrapped where
    /// it's an optional: a `usize` of a `List<usize?>`.
    pub(super) fn each(&mut self, object: Id<Expr>) -> TypeId {
        let error = self.u.table.error;
        let object_ty = self.infer_object(object);
        let mut base = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        let element = match *self.u.get(base) {
            Ty::Array { element, .. } | Ty::Slice(element) => Some(element),
            Ty::Error => return error,
            Ty::Struct(..) => self.index_item(base),
            _ => None,
        };
        let Some(element) = element else {
            self.errors.push(TypeError::EachNotList {
                ty: self.describe(object_ty),
                span: self.span(object),
            });
            return error;
        };
        match *self.u.shallow_ty(element) {
            Ty::Optional(inner) => inner,
            _ => element,
        }
    }

    /// What `Index::at` of the struct type `base` lends: its `Item`.
    fn index_item(&mut self, base: TypeId) -> Option<TypeId> {
        let method = LangTrait::Index.method()?;
        let index_trait = self.names.lang(LangTrait::Index)?;
        let (at, _) = {
            let u = &self.u;
            find_impl(&self.impls, &u.table, index_trait, base, &[], &|t| {
                u.shallow(t)
            })?
        };
        let func = (self.impls[at].methods.iter().copied())
            .find(|&m| &*self.ast.funcs[m].name.name == method)?;
        let (sig, _) = self.instantiate(func);
        let &self_ty = sig.params.first()?;
        let mut taken = self.u.shallow(self_ty);
        if let Ty::Ref { to, .. } = *self.u.get(taken) {
            taken = to;
        }
        self.u.unify(taken, base).ok()?;
        let ret = self.normalize_assoc(sig.ret);
        Some(match *self.u.shallow_ty(ret) {
            Ty::Ref { to, .. } => to,
            _ => ret,
        })
    }

    fn index_call(
        &mut self,
        id: Id<Expr>,
        object: Id<Expr>,
        object_ty: TypeId,
        base: TypeId,
        key: Id<Expr>,
        lang: LangTrait,
    ) -> Option<TypeId> {
        let method = lang.method()?;
        let index_trait = self.names.lang(lang)?;
        let (at, _) = {
            let u = &self.u;
            find_impl(&self.impls, &u.table, index_trait, base, &[], &|t| {
                u.shallow(t)
            })?
        };
        let func = (self.impls[at].methods.iter().copied())
            .find(|&m| &*self.ast.funcs[m].name.name == method)?;
        let (sig, type_args) = self.instantiate(func);
        self.records.methods.insert(id, self.names.func(func));
        self.require_bounds(func, &type_args, self.span(id));
        if !type_args.is_empty() {
            self.type_args.insert(id, type_args);
        }
        let (&self_ty, rest) = sig.params.split_first()?;
        if !self.receive(object, self_ty, object_ty) {
            self.mismatch(self_ty, object_ty, self.span(object), None);
        }
        let label = format!("{}::{method}", self.u.display(base, self.names));
        self.check_args_from(id, &label, func, 1, rest, &[key]);
        let ret = self.normalize_assoc(sig.ret);
        Some(match *self.u.shallow_ty(ret) {
            Ty::Ref { to, .. } => to,
            _ => ret,
        })
    }

    /// `xs[i]`, through `Index::at`, used where it's changed: `xs[i] = v`, `&mut xs[i]`,
    /// `xs[i].push(v)`. Becomes a call of `IndexMut::at_mut`, or, for a type without one,
    /// an error. False if `expr` isn't such an index.
    pub(super) fn index_mut(&mut self, expr: Id<Expr>) -> bool {
        let Expr::Index { object, index } = self.ast.exprs[expr] else {
            return false;
        };
        let Some(&def) = self.records.methods.get(&expr) else {
            return false;
        };
        let DefKind::Func(func) = self.names.def(def).kind else {
            return false;
        };
        if Some(&*self.ast.funcs[func].name.name) != LangTrait::Index.method() {
            return true;
        }
        let Some(object_ty) = self.exprs[object] else {
            return true;
        };
        let mut base = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        let read = self.exprs[expr];
        // How `at` took `xs` doesn't count: `at_mut` takes it its own way.
        self.records.receivers.remove(&object);
        let changed = self.index_call(expr, object, object_ty, base, index, LangTrait::IndexMut);
        match (changed, read) {
            (Some(changed), Some(read)) => {
                let _ = self.u.unify(changed, read);
            }
            _ => {
                let (object_text, index_text) =
                    (self.span(object).get_text(), self.span(index).get_text());
                self.errors.push(TypeError::SliceIndexWrite {
                    ty: self.describe(object_ty),
                    span: self.span(expr),
                    instead: format!("{object_text}.get_mut({index_text})"),
                });
            }
        }
        true
    }

    fn is_collection(&self, ty: TypeId) -> bool {
        let mut ty = self.u.shallow(ty);
        if let Ty::Ref { to, .. } = *self.u.get(ty) {
            ty = self.u.shallow(to);
        }
        matches!(self.u.get(ty), Ty::Array { .. } | Ty::Slice(_))
            || matches!(self.u.var_kind(ty), Some(VarKind::Collection { .. }))
    }

    pub(super) fn props_for(&mut self, owner: DefId, ty: TypeId) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (name, def) in self.names.props_of(owner) {
            let DefKind::Func(func) = self.names.def(def).kind else {
                continue;
            };
            if names.last().is_some_and(|last| last == name) {
                continue;
            }
            let (_, type_args) = self.instantiate(func);
            if self.impl_target_fits(func, &type_args, ty) {
                names.push(name.to_string());
            }
        }
        names
    }

    /// Whether `expr` reads a property, `list.len`, rather than a field; known once inferred.
    /// A `prop mut`'s is a place, as a field is.
    pub(super) fn is_prop(&self, expr: Id<Expr>) -> bool {
        matches!(self.ast.exprs[expr], Expr::Field { .. })
            && self.records.methods.contains_key(&expr)
            && !self.records.aliases.contains_key(&expr)
    }

    /// The fields and indexes a `prop mut`'s value is written as, from `self` on:
    /// `.components[0]` as `components`, `0`. `None` if it's anything else.
    pub(super) fn prop_path(&self, func: Id<Func>) -> Option<Vec<PathPart>> {
        let mut expr = self.ast.funcs[func].body?;
        let mut parts = Vec::new();
        loop {
            match &self.ast.exprs[expr] {
                Expr::Field { object, field } => {
                    parts.push(PathPart::Field(field.name.clone()));
                    expr = *object;
                }
                Expr::Index { object, index } => match self.ast.exprs[*index] {
                    Expr::Int(n) if n >= 0 => {
                        parts.push(PathPart::Index(n as u64));
                        expr = *object;
                    }
                    _ => return None,
                },
                Expr::Var(path)
                    if path.segments.len() == 1
                        && &*path.segments[0].name == som_lang::SELF_VALUE =>
                {
                    break;
                }
                _ => return None,
            }
        }
        parts.reverse();
        (!parts.is_empty()).then_some(parts)
    }

    /// The place `prop mut` `func` names inside a `owner`: each field found by its name.
    fn alias_steps(&self, func: Id<Func>, owner: DefId) -> Option<Vec<AliasStep>> {
        let mut at: Option<TypeId> = None;
        let mut steps = Vec::new();
        for part in self.prop_path(func)? {
            match part {
                PathPart::Field(name) => {
                    let def = match at {
                        None => owner,
                        Some(ty) => match *self.u.shallow_ty(ty) {
                            Ty::Struct(def, _) => def,
                            _ => return None,
                        },
                    };
                    let DefKind::Struct(s) = self.names.def(def).kind else {
                        return None;
                    };
                    if self.ast.structs[s].is_enum() {
                        return None;
                    }
                    let index = (self.ast.structs[s].fields.iter()).position(|f| f.name.name == name)?;
                    at = Some(self.records.structs[s][index]);
                    steps.push(AliasStep::Field(index, name));
                }
                PathPart::Index(n) => {
                    let Ty::Array { element, .. } = *self.u.shallow_ty(at?) else {
                        return None;
                    };
                    at = Some(element);
                    steps.push(AliasStep::Index(n));
                }
            }
        }
        Some(steps)
    }

    /// `list.len` of a property, `prop len: usize`: a call of it, without
    /// parentheses. `None` if `object` has no property `field`; fields are named apart.
    fn prop_access(
        &mut self,
        id: Id<Expr>,
        object: Id<Expr>,
        object_ty: TypeId,
        field: &som_ast::Ident,
    ) -> Option<TypeId> {
        if let Some(ty) = self.bound_prop(id, object, object_ty, field) {
            return Some(ty);
        }
        let owner = self.primitive_owner(object_ty).or_else(|| {
            let mut ty = self.u.shallow(object_ty);
            if let Ty::Ref { to, .. } = self.u.get(ty) {
                ty = self.u.shallow(*to);
            }
            match self.u.get(ty) {
                Ty::Struct(def, _) => Some(*def),
                _ => None,
            }
        })?;
        let candidates = self.names.props(owner, &field.name);
        if candidates.is_empty() {
            return None;
        }
        let func_of = |c: &Self, def: DefId| match c.names.def(def).kind {
            DefKind::Func(func) => func,
            _ => unreachable!("properties are functions"),
        };
        // Text written in quotes is a `string` here.
        if self.u.var_kind(object_ty) == Some(VarKind::Text) {
            let _ = self.u.unify(object_ty, self.u.table.text);
        }
        // Of the impl blocks with one, the one for the value's type: `x` of a `Vector<3, T>`.
        // If several fit a value with numbers nothing has decided, `[1.0, 2.0]`, they're
        // settled to `f64` and `i32` first, as they would be anyway.
        let fitting = |c: &mut Self| {
            let mut fitting = Vec::new();
            for &def in &candidates {
                let func = func_of(c, def);
                let (sig, type_args) = c.instantiate(func);
                // One only some instances have, where it isn't one of them, doesn't fit.
                if c.impl_target_fits(func, &type_args, object_ty)
                    && c.member_holds(func, object_ty) != Some(false)
                {
                    fitting.push((def, func, sig, type_args));
                }
            }
            fitting
        };
        let mut found = fitting(self);
        if found.len() > 1 && self.default_numbers(object_ty) {
            found = fitting(self);
        }
        let chosen = found.into_iter().next();
        let Some((def, func, sig, type_args)) = chosen else {
            let funcs: Vec<Id<Func>> = candidates.iter().map(|&d| func_of(self, d)).collect();
            // It's on the type, but only where an `@if` holds that doesn't here.
            if let Some(&only) = (funcs.iter()).find(|&&f| !self.ast.funcs[f].when.is_empty()) {
                let (_, type_args) = self.instantiate(only);
                if self.impl_target_fits(only, &type_args, object_ty) {
                    self.check_member_there(only, object_ty, &field.name, field.span.clone());
                    return Some(self.u.table.error);
                }
            }
            self.not_on_impl_target(&funcs, object_ty, field, "property");
            return Some(self.u.table.error);
        };
        if !self.check_member_there(func, object_ty, &field.name, field.span.clone()) {
            return Some(self.u.table.error);
        }
        self.records.methods.insert(id, def);
        if self.ast.funcs[func].writable
            && let Some(owner) = self.names.impl_of(func).and_then(|b| self.names.impls[b].owner)
            && let Some(steps) = self.alias_steps(func, owner)
        {
            self.records.aliases.insert(id, steps);
        }
        self.check_visible(def, &field.span);
        self.check_on_values(func, object, object_ty, field, None);
        self.require_bounds(func, &type_args, self.span(id));
        if !type_args.is_empty() {
            self.type_args.insert(id, type_args);
        }
        // `self` is its only parameter; the resolver reports it if that's not so.
        if let Some(&self_ty) = sig.params.first()
            && !self.receive(object, self_ty, object_ty)
        {
            let from = (self.ast.funcs[func].params[0].ty).map(|t| self.ast.types.span(t).clone());
            self.mismatch(self_ty, object_ty, self.span(object), from);
        }
        Some(sig.ret)
    }

    /// `x.len` of an `x` whose type is a type parameter, or `Self` in a trait: the property
    /// of a trait it has to implement, or one that trait builds on.
    fn bound_prop(
        &mut self,
        id: Id<Expr>,
        object: Id<Expr>,
        object_ty: TypeId,
        field: &som_ast::Ident,
    ) -> Option<TypeId> {
        let mut base = self.u.shallow(object_ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        let Ty::Param(param) = *self.u.get(base) else {
            return None;
        };
        let mut traits = self.names.bounds(param).to_vec();
        let mut i = 0;
        while i < traits.len() {
            if let DefKind::Trait(t) = self.names.def(traits[i]).kind {
                for &s in self.names.supers(t) {
                    if !traits.contains(&s) {
                        traits.push(s);
                    }
                }
            }
            i += 1;
        }
        let func = traits.iter().find_map(|&t| {
            let DefKind::Trait(t) = self.names.def(t).kind else {
                return None;
            };
            (self.ast.traits[t].methods.iter().copied())
                .find(|&m| self.ast.funcs[m].prop && self.ast.funcs[m].name.name == field.name)
        })?;
        let (sig, type_args) = self.instantiate(func);
        let _ = self.u.unify(type_args[0], base);
        self.records.methods.insert(id, self.names.func(func));
        self.type_args.insert(id, type_args);
        self.check_on_values(func, object, object_ty, field, None);
        if let Some(&self_ty) = sig.params.first()
            && !self.receive(object, self_ty, object_ty)
        {
            self.mismatch(self_ty, object_ty, self.span(object), None);
        }
        Some(self.normalize_assoc(sig.ret))
    }
}

/// A part of a `prop mut`'s value, as written: a field's name, or an index.
pub(super) enum PathPart {
    Field(Box<str>),
    Index(u64),
}
