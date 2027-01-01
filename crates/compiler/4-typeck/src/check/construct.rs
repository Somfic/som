use som_ast::{Expr, Id, Stmt, TypeExpr};
use som_resolve::visibility;
use som_resolve::{DefId, DefKind};

use super::Checker;
use super::matching::holds;
use crate::error::TypeError;
use crate::ty::{Ty, TypeId, Value};
use crate::unify::VarKind;

impl Checker<'_> {
    pub(super) fn infer_array(&mut self, items: &[Id<Expr>]) -> TypeId {
        let element = self.u.fresh(VarKind::Any);
        // `[3, Bob { x: 1 }]` where a `List<any Name>` is expected: each is made an `any`;
        // `[add]` where `[fn(i32) -> i32; 1]` is, the function's address.
        // Not an integer, as in `expected_of_each_way`.
        let expected = (self.hints.expected_here.take())
            .and_then(|e| self.element_of(e))
            .filter(|&ty| !matches!(self.u.shallow_ty(ty), Ty::Int(_)));
        if let Some(wanted) = expected
            && matches!(self.u.shallow_ty(wanted), Ty::Any(..) | Ty::Fn { .. })
        {
            let _ = self.u.unify(element, wanted);
        }
        let found: Vec<TypeId> = (items.iter())
            .map(|&item| {
                self.hints.expected = expected;
                self.infer(item)
            })
            .collect();
        // `[1, none, 5]`: with an optional among them, they're all optionals, and the
        // plain values are wrapped, as in `x if c else none`.
        if let Some(&optional) = found
            .iter()
            .find(|&&ty| matches!(self.u.shallow_ty(ty), Ty::Optional(_)))
        {
            let _ = self.u.unify(element, optional);
        }
        // `[[1, 2, 3], [4]]` where a `List<List<i32>>` is expected: each is made a list, however many
        // it has.
        if let Some(wanted) = expected
            && matches!(self.u.shallow_ty(wanted), Ty::Struct(..))
            && (found.iter())
                .any(|&ty| matches!(self.u.var_kind(ty), Some(VarKind::Collection { .. })))
        {
            let _ = self.u.unify(element, wanted);
        }
        // `[double, negate]`: different functions, so all are their addresses, of the type
        // they share.
        let items_of = |c: &Self, ty: TypeId| match c.u.shallow_ty(ty) {
            Ty::FnItem(def, args) => Some((*def, args.clone())),
            _ => None,
        };
        let functions: Vec<_> = found.iter().filter_map(|&ty| items_of(self, ty)).collect();
        let pointer = found
            .iter()
            .copied()
            .find(|&ty| matches!(self.u.shallow_ty(ty), Ty::Fn { .. }));
        if let Some(pointer) = pointer.filter(|_| !functions.is_empty()) {
            let _ = self.u.unify(element, pointer);
        } else if let Some((def, args)) = functions.first().cloned()
            && functions.iter().any(|f| f.0 != def)
            && let Some(signature) = self.item_signature(def, &args)
        {
            let _ = self.u.unify(element, signature);
        }
        for (&item, &ty) in items.iter().zip(&found) {
            if !self.coerce(item, element, ty) {
                self.mismatch(element, ty, self.span(item), None);
            }
        }
        let len = self.u.intern(Ty::Value(Value::Int(items.len() as u128)));
        self.u.fresh(VarKind::Collection { element, len })
    }

    /// `[for x in xs { x }]`, whose `stmts` make a list and add to it: where a list is expected, it
    /// holds what that one does from the start, so each value is made an `any` if it's of those.
    pub(super) fn expect_collected(&mut self, stmts: &[Id<Stmt>]) {
        let Some(Stmt::Let { name, value, .. }) = stmts.first().map(|&s| &self.ast.stmts[s]) else {
            return;
        };
        let Some(expected) = (self.hints.expected_here).filter(|_| &*name.name == som_ast::COLLECTED) else {
            return;
        };
        let mut wanted = self.outcome_inner(expected).unwrap_or(expected);
        if let Ty::Optional(inner) = *self.u.shallow_ty(wanted) {
            wanted = inner;
        }
        let list = self.infer(*value);
        if let (Ty::Struct(made, holds), Ty::Struct(def, wanted)) =
            (self.u.shallow_ty(list).clone(), self.u.shallow_ty(wanted).clone())
            && made == def
        {
            let _ = self.u.unify(holds[0], wanted[0]);
        }
        self.looked_at.insert(*value, list);
        self.hints.expected_here = Some(expected);
    }

    /// Whether `value`, which `push` is to add to `list`, gives nothing: then it's only done.
    pub(super) fn gives_nothing(&mut self, push: Id<Expr>, list: Id<Expr>, value: Id<Expr>) -> bool {
        let list = self.infer(list);
        self.hints.expected = self.element_of(list);
        let ty = self.infer(value);
        self.hints.expected_here = None;
        if matches!(self.u.shallow_ty(ty), Ty::Unit) {
            self.records.chosen_matches.insert(push, value);
            return true;
        }
        self.looked_at.insert(value, ty);
        false
    }

    /// The type of `expr`, inferred as `ty`, one of the ways through an `if` or a `match` that's to
    /// give a `wanted`: `[1, 2]` is made the `List` wanted there, as another way may give one that's
    /// longer. Anything else is as it was inferred.
    pub(super) fn one_way(&mut self, expr: Id<Expr>, wanted: Option<TypeId>, ty: TypeId) -> TypeId {
        if !matches!(self.u.var_kind(ty), Some(VarKind::Collection { .. })) {
            return ty;
        }
        let Some(mut wanted) = wanted else {
            return ty;
        };
        // Of a `List<i32>!` or a `List<i32>?`, the list.
        if let Some(ok) = self.outcome_inner(wanted) {
            wanted = ok;
        }
        if let Ty::Optional(inner) = *self.u.shallow_ty(wanted) {
            wanted = inner;
        }
        match matches!(self.u.shallow_ty(wanted), Ty::Struct(..)) && self.coerce(expr, wanted, ty) {
            true => wanted,
            false => ty,
        }
    }

    /// What `expected`, a `List`, array or slice (or a reference to one), holds.
    pub(super) fn element_of(&self, expected: TypeId) -> Option<TypeId> {
        let mut ty = self.u.shallow_ty(expected).clone();
        if let Ty::Ref { to, .. } = ty {
            ty = self.u.shallow_ty(to).clone();
        }
        match ty {
            Ty::Array { element, .. } | Ty::Slice(element) => Some(element),
            Ty::Struct(_, args) if args.len() == 1 => Some(args[0]),
            _ => None,
        }
    }

    pub(super) fn infer_construct(
        &mut self,
        id: Id<Expr>,
        path: &som_ast::Path,
        written: &[Id<TypeExpr>],
        given: &[(som_ast::Ident, Id<Expr>)],
        base: Option<Id<Expr>>,
    ) -> TypeId {
        let error = self.u.table.error;
        let resolved = (self.names.expr(id)).or_else(|| self.pick_variant(id, self.hints.expected_here));
        let Some(def) = resolved else {
            self.infer_given(given);
            base.map(|b| self.infer(b));
            return error;
        };
        let (s, variant) = match self.names.def(def).kind {
            DefKind::Struct(s) => (s, None),
            DefKind::Variant { strukt, index } => (strukt, Some(index)),
            // `Color { r: 1.0 }`: it's made of what it's like, or by a function of its own.
            DefKind::Distinct { .. } => {
                self.infer_given(given);
                base.map(|b| self.infer(b));
                let made_by = (self.names.methods_of(def).into_iter())
                    .filter(|&(_, method)| match self.names.def(method).kind {
                        DefKind::Func(f) => {
                            let func = &self.ast.funcs[f];
                            let makes_it = matches!(self.u.shallow_ty(self.sigs[f].ret), Ty::Struct(made, _) if *made == def);
                            makes_it && (func.params.first()).is_none_or(|p| &*p.name.name != som_lang::SELF_VALUE)
                        }
                        _ => false,
                    })
                    .map(|(name, _)| format!("{path}::{name}"))
                    .collect();
                self.errors.push(TypeError::ConstructDistinct {
                    name: path.to_string(),
                    made_by,
                    span: path.span(),
                });
                return error;
            }
            _ => unreachable!("resolver only binds constructors to types and variants"),
        };
        let def = self.names.strukt(s);
        let wanted = self.hints.expected_here.take();
        let args = self.construct_args(id, path, s, def, written);
        self.require_struct_bounds(s, &args, self.span(id));
        if self.names.is_tuple(def) {
            self.name_tuple(id, &args[..args.len() / 2]);
            if let Some(wanted) = wanted {
                self.expect_tuple_values(def, &args, wanted);
            }
        }
        let subst = self.struct_subst(s, &args);
        let ty = self.u.intern(Ty::Struct(def, args.clone()));
        let ast_struct = &self.ast.structs[s];
        if self.wrong_construct_form(id, s, variant) {
            self.infer_given(given);
            base.map(|b| self.infer(b));
            return ty;
        }
        // `..base`: another of the same, which the fields not given come from.
        if let Some(base) = base {
            if let Some(index) = variant {
                self.errors.push(TypeError::BaseOfVariant {
                    variant: self.variant_name(s, index),
                    span: self.span(base),
                });
                self.infer(base);
            } else {
                self.expect(base, ty, None);
            }
        }
        let (struct_name, declared, field_tys) = match variant {
            Some(index) => (
                self.variant_name(s, index),
                &ast_struct.variants()[index].fields,
                self.variant_fields(s, index, &args),
            ),
            None => {
                let tys = (0..ast_struct.fields.len())
                    .map(|i| self.substitute(self.records.structs[s][i], &subst))
                    .collect();
                (
                    self.names.def(def).name.to_string(),
                    &ast_struct.fields,
                    tys,
                )
            }
        };
        // Only C can make one: som doesn't know what's inside.
        if self.ast.structs[s].handle {
            self.errors.push(TypeError::ConstructHandle {
                name: struct_name,
                span: self.span(id),
            });
            self.infer_given(given);
            return ty;
        }
        // Fields this code can't see: it can't set them, so it can't make one, unless they
        // have defaults and it leaves them to those.
        let at = self.span(id);
        let set = |i: usize| (given.iter()).any(|(name, _)| name.name == declared[i].name.name);
        let hidden: Vec<usize> = match variant {
            Some(_) => Vec::new(),
            None => (0..declared.len())
                .filter(|&i| declared[i].default.is_none() || set(i))
                .filter(|&i| {
                    let viewer = self.viewer(&at);
                    visibility::hidden_field(self.ast, self.names, s, i, viewer).is_some()
                })
                .collect(),
        };
        let seen = self.construct_fields(given, declared, &field_tys, &struct_name);
        if !hidden.is_empty() {
            self.errors.push(TypeError::ConstructHidden {
                defaulted: hidden.iter().all(|&i| declared[i].default.is_some()),
                ty: struct_name,
                fields: (hidden.iter())
                    .map(|&i| {
                        let name = &declared[i].name;
                        (name.name.to_string(), name.span.clone())
                    })
                    .collect(),
                span: path.span(),
                fixes: self.makers(def, &path.to_string(), given, &at),
            });
            return ty;
        }
        let from_base = base.is_some() && variant.is_none();
        for (field, _) in (declared.iter().zip(&seen))
            .filter(|(field, seen)| !**seen && !from_base && field.default.is_none())
        {
            self.errors.push(TypeError::MissingField {
                ty: struct_name.clone(),
                field: field.name.name.to_string(),
                span: self.span(id),
            });
        }
        ty
    }

    /// Of a tuple literal of type arguments `args`, where a `wanted` is expected: each value that's to be an
    /// optional, a `T!`, an `any` or a function's address is made one, as it would be on its own:
    /// `(name, 80)` where a `(string, u16?)` goes.
    fn expect_tuple_values(&mut self, def: DefId, args: &[TypeId], wanted: TypeId) {
        let mut wanted = wanted;
        // Of a `(A, B)?!`, the tuple.
        if let Some(ok) = self.outcome_inner(wanted) {
            wanted = ok;
        }
        while let Ty::Optional(inner) = *self.u.shallow_ty(wanted) {
            wanted = inner;
        }
        let Ty::Struct(tuple, theirs) = self.u.shallow_ty(wanted).clone() else {
            return;
        };
        if tuple != def {
            return;
        }
        let values = args.len() / 2;
        for (&value, &theirs) in args[values..].iter().zip(&theirs[values..]) {
            if self.converts_to(theirs) {
                let _ = self.u.unify(value, theirs);
            }
        }
    }

    /// Whether a value of another type can be made a `ty`, or, of a tuple, one of its values.
    fn converts_to(&self, ty: TypeId) -> bool {
        match self.u.shallow_ty(ty) {
            Ty::Optional(_) | Ty::Any(..) | Ty::Fn { .. } => true,
            Ty::Struct(def, args) if self.names.is_tuple(*def) => {
                args[args.len() / 2..].iter().any(|&value| self.converts_to(value))
            }
            _ => self.outcome_inner(ty).is_some(),
        }
    }

    /// The type arguments of the struct `Construct` `id` makes: those written, or unknowns for
    /// the fields' values to decide.
    fn construct_args(
        &mut self,
        id: Id<Expr>,
        path: &som_ast::Path,
        s: Id<som_ast::Struct>,
        def: DefId,
        written: &[Id<TypeExpr>],
    ) -> Vec<TypeId> {
        let expected = self.names.struct_params(s).len();
        // `Self { … }` is the impl block's type, arguments and all.
        let of_self = (path.segments.len() == 1 && &*path.segments[0].name == som_lang::SELF_TYPE)
            .then(|| self.current_func.and_then(|f| self.names.impl_of(f)))
            .flatten()
            .map(|index| self.self_type(index))
            // `Vector3 { … }`: the type the alias stands for.
            .or_else(|| {
                self.names
                    .expr_alias(id)
                    .map(|alias| self.alias_value(alias))
            })
            .and_then(|t| match self.u.shallow_ty(t) {
                Ty::Struct(d, args) if *d == def => Some(args.clone()),
                _ => None,
            });
        if let Some(args) = of_self {
            args
        } else if written.is_empty() {
            (0..expected).map(|_| self.u.fresh(VarKind::Any)).collect()
        } else {
            self.lower_args(def, s, written, self.span(id))
        }
    }

    /// Reports making an enum without a variant, or a variant without named fields, as if it
    /// had them. Whether it did.
    fn wrong_construct_form(
        &mut self,
        id: Id<Expr>,
        s: Id<som_ast::Struct>,
        variant: Option<usize>,
    ) -> bool {
        let ast_struct = &self.ast.structs[s];
        match variant {
            None if ast_struct.is_enum() => {
                let example = (!ast_struct.variants().is_empty()).then(|| self.variant_form(s, 0));
                self.errors.push(TypeError::ConstructEnum {
                    name: ast_struct.name.name.to_string(),
                    example,
                    span: self.span(id),
                });
                true
            }
            Some(index) if !ast_struct.variants()[index].has_names() => {
                self.errors.push(TypeError::WrongVariantForm {
                    name: self.variant_name(s, index),
                    holds: holds(ast_struct.variants()[index].kind),
                    form: self.variant_form(s, index),
                    span: self.span(id),
                });
                true
            }
            _ => false,
        }
    }

    /// Checks each field's value against its declaration; gives which fields were given.
    fn construct_fields(
        &mut self,
        given: &[(som_ast::Ident, Id<Expr>)],
        declared: &[som_ast::Field],
        field_tys: &[TypeId],
        struct_name: &str,
    ) -> Vec<bool> {
        let mut seen = vec![false; declared.len()];
        for (name, value) in given {
            match declared.iter().position(|f| f.name.name == name.name) {
                Some(index) if seen[index] => {
                    self.errors.push(TypeError::DuplicateField {
                        field: name.name.to_string(),
                        span: name.span.clone(),
                    });
                    self.infer(*value);
                }
                Some(index) => {
                    seen[index] = true;
                    let expected = field_tys[index];
                    let from = self.ast.types.span(declared[index].ty).clone();
                    self.expect(*value, expected, Some(from));
                }
                None => {
                    self.errors.push(TypeError::UnknownField {
                        ty: struct_name.to_string(),
                        field: name.name.to_string(),
                        available: declared.iter().map(|f| f.name.name.to_string()).collect(),
                        props: Vec::new(),
                        methods: Vec::new(),
                        span: name.span.clone(),
                    });
                    self.infer(*value);
                }
            }
        }
        seen
    }

    fn infer_given(&mut self, given: &[(som_ast::Ident, Id<Expr>)]) {
        for &(_, value) in given {
            self.infer(value);
        }
    }
}
