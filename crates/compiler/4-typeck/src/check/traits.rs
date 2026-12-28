use som_ast::{Expr, Func, Id, Item, Span};
use som_base::PerId;
use som_lang::{LangStruct, LangTrait};
use som_resolve::{DefId, DefKind, ImplId};

use super::Checker;
use crate::Start;
use crate::error::{ArgCount, TypeError};
use crate::impls::{self, ImplInfo, find_impl};
use crate::contents::{vouched_for, Captured, Search, Unfit, Why};
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;

impl Checker<'_> {
    /// `@Eq` above a struct: each field has what the attribute's impls ask of fields, those
    /// inside an `@if` aside. A field written in terms of the type's parameters is only known
    /// where the type is used, and checked there.
    pub(super) fn check_derives(&mut self) {
        for (id, s) in self.own_structs() {
            for &attribute in self.names.attributes(id) {
                let attribute_name = &self.names.def(attribute).name;
                let Some(name) = s.attributes.iter().map(|a| &a.name).find(|a| a.name == *attribute_name) else {
                    continue;
                };
                let required: Vec<ImplInfo> = (self.impls.iter())
                    .filter(|info| info.attribute == Some(attribute) && !info.optional)
                    .cloned()
                    .collect();
                for derive in required {
                    if self.check_derive(id, s, name, &derive) {
                        break;
                    }
                }
            }
        }
    }

    /// Whether a field of struct `id` lacks what `derive` asks of fields, said at the mark.
    fn check_derive(
        &mut self,
        id: Id<som_ast::Struct>,
        s: &som_ast::Struct,
        name: &som_ast::Ident,
        derive: &ImplInfo,
    ) -> bool {
        let seen = (self.impls.fields.get(&self.names.strukt(id)))
            .map(|f| f.seen.clone())
            .unwrap_or_default();
        let fields = s.fields.iter().chain(s.payload());
        for (i, (field, &field_ty)) in fields.zip(&self.records.structs[id]).enumerate() {
            // With `@pub_fields`, a field it doesn't see doesn't count.
            let unseen = (derive.seen_from.as_ref())
                .is_some_and(|seer| seen.get(i).is_some_and(|s| !s.by(seer)));
            if unseen || self.mentions_param(field_ty) {
                continue;
            }
            let lacking = (derive.fields.iter())
                .find(|&&t| match derive.trait_ == Some(t) && self.is_by_contents(t) {
                    true => !vouched_for(&self.impls, &self.u.table, t, field_ty),
                    false => !impls::field_has_trait(&self.impls, &self.u.table, t, field_ty),
                });
            if let Some(&lacking) = lacking {
                let trait_ = derive.trait_.map(|t| self.names.def(t).name.to_string());
                self.errors.push(TypeError::DeriveUnmet {
                    attribute: name.name.to_string(),
                    trait_: trait_.unwrap_or_default(),
                    needs: self.names.def(lacking).name.to_string(),
                    field: field.name.name.to_string(),
                    field_ty: self.describe(field_ty),
                    span: name.span.clone(),
                    field_span: self.ast.types.span(field.ty).clone(),
                });
                return true;
            }
        }
        false
    }

    /// Whether `ty` is written in terms of a type parameter anywhere inside it.
    fn mentions_param(&self, ty: TypeId) -> bool {
        match self.u.table.get(ty) {
            Ty::Param(_) => true,
            other => other.children().into_iter().any(|c| self.mentions_param(c)),
        }
    }

    /// Lowers every impl block's target and associated types, before any signature uses
    /// `Self` or `Item`.
    pub(super) fn build_impls(&mut self) {
        // What `@fields` bounds look at: each struct's fields, and the language's traits.
        for (id, s) in self.own_structs() {
            if s.handle {
                self.impls.handles.insert(self.names.strukt(id));
                continue;
            }
            let module = self.names.def(self.names.strukt(id)).module;
            let seen = (s.fields.iter())
                .map(|f| match f.visibility {
                    som_ast::Visibility::Public => impls::Seen::Everywhere,
                    som_ast::Visibility::Package => {
                        impls::Seen::InLibrary(self.ast.modules[module].unit.to_string())
                    }
                    som_ast::Visibility::Module => impls::Seen::InModule(module),
                    som_ast::Visibility::Private => {
                        impls::Seen::InFile(f.name.span.source.identifier().to_string())
                    }
                })
                // An enum's variants' fields are its own: as the enum is seen.
                .chain(s.payload().map(|_| impls::Seen::Everywhere))
                .collect();
            let fields = impls::Fields {
                params: self.names.struct_params(id).to_vec(),
                types: self.records.structs[id].clone(),
                names: (s.fields.iter().chain(s.payload()))
                    .map(|f| f.name.name.to_string())
                    .collect(),
                seen,
                is_enum: s.is_enum(),
                attributes: self.names.attributes(id).to_vec(),
            };
            self.impls.fields.insert(self.names.strukt(id), fields);
        }
        for &lang in LangTrait::ALL {
            if let Some(def) = self.names.lang(lang) {
                self.impls.lang.insert(def, lang);
            }
        }
        for (s, strukt) in self.own_structs() {
            if strukt.copy {
                self.impls.copy_structs.insert(self.names.strukt(s));
            }
        }
        // A `@fields` bound is only for the type an `@for` over an attribute's impls are for.
        let blanket: Vec<DefId> = (self.names.impls.iter())
            .filter(|i| i.attribute.is_some())
            .filter_map(|i| i.blanket)
            .collect();
        // Each method's copy of it too: its own first parameters are its impl block's.
        let names = self.names;
        let copy_of_blanket = |param: DefId| match names.def(param).kind {
            DefKind::TypeParam { func, .. } => names
                .impl_of(func)
                .filter(|&i| names.impls[i].attribute.is_some())
                .and_then(|i| names.impls[i].blanket)
                .is_some_and(|b| names.def(b).name == names.def(param).name),
            _ => false,
        };
        let mut misplaced: Vec<DefId> = (self.names.all_field_bounds())
            .filter(|&p| self.is_own(p) && !blanket.contains(&p) && !copy_of_blanket(p))
            .collect();
        misplaced.sort();
        for param in misplaced {
            let def = self.names.def(param);
            self.errors.push(TypeError::FieldsBoundMisplaced {
                name: def.name.to_string(),
                span: def.span.clone(),
            });
        }
        let params: Vec<DefId> = (self.names.all_bounds().map(|(p, _)| p))
            .filter(|&p| self.is_own(p))
            .collect();
        for param in params {
            let traits = self.bound_traits(param);
            self.impls.param_bounds.insert(param, traits);
        }
        for (index, block) in self.own_impls() {
            let def = &self.names.impls[index];
            let params = def.params.clone();
            let trait_ = def.trait_;
            let blanket = def.blanket;
            let target = match (block.target_ty, blanket) {
                // `impl IterRef for C where C is Index`: for its parameter, whatever it turns out to be.
                (_, Some(param)) => Some(self.u.intern(Ty::Param(param))),
                (Some(ty), None) => Some(self.lower(ty)),
                (None, None) => def
                    .owner
                    .and_then(|owner| match self.names.def(owner).kind {
                        DefKind::Struct(s) => {
                            // `impl Pair<T> where T` written as `impl Pair`: its parameters, in order.
                            let expected = self.names.struct_params(s).len();
                            // `impl Quat` of a `Quat<T = f32>` is of a `Quat<f32>`, its default.
                            let by_defaults = params.is_empty()
                                && (self.ast.structs[s].generics.iter())
                                    .all(|g| g.default.is_some());
                            let args = if block.target_args.is_empty()
                                && block.trait_.is_none()
                                && !by_defaults
                            {
                                (0..expected)
                                    .map(|i| match params.get(i) {
                                        Some(&p) => self.u.intern(Ty::Param(p)),
                                        None => self.u.table.error,
                                    })
                                    .collect()
                            } else {
                                self.lower_args(owner, s, &block.target_args, block.target.span())
                            };
                            Some(self.u.intern(Ty::Struct(owner, args)))
                        }
                        // A distinct type: itself, with its arguments; `impl Color<N> where N: usize`
                        // written as `impl Color` takes the block's parameters in order.
                        DefKind::Distinct { .. } => {
                            let expected =
                                self.distinct_params.get(&owner).map_or(0, |(p, _)| p.len());
                            let args = if block.target_args.is_empty()
                                && block.trait_.is_none()
                                && params.len() == expected
                            {
                                params
                                    .iter()
                                    .map(|&p| self.u.intern(Ty::Param(p)))
                                    .collect()
                            } else {
                                self.distinct_args(owner, &block.target_args, block.target.span())
                            };
                            Some(self.u.intern(Ty::Struct(owner, args)))
                        }
                        _ => None,
                    }),
            };
            let mut trait_args: Vec<TypeId> = (block.trait_.iter())
                .flat_map(|(_, args)| args)
                .map(|&ty| self.lower(ty))
                .collect();
            // `impl Add for Money` is `impl Add<Money, Money> for Money`: what's left out is
            // the trait's default, with `Self` the target.
            if let (Some(trait_), Some((path, _))) = (trait_, &block.trait_)
                && let DefKind::Trait(t) = self.names.def(trait_).kind
            {
                let this = target.unwrap_or(self.u.table.error);
                trait_args = self.trait_args(trait_, t, this, trait_args, path.span());
            }
            let written: Vec<TypeId> = block.types.iter().map(|&(_, ty)| self.lower(ty)).collect();
            let mut types = Vec::new();
            if let Some(trait_) = trait_
                && let DefKind::Trait(t) = self.names.def(trait_).kind
            {
                let trait_name = self.names.def(trait_).name.to_string();
                // Missing ones are reported with the methods, in `check_impls`.
                for &assoc in self.names.trait_types(t) {
                    let name = &self.names.def(assoc).name;
                    let found = block.types.iter().position(|(n, _)| n.name == *name);
                    types.push(found.map(|i| written[i]));
                }
                for (name, _) in &block.types {
                    let known = (self.names.trait_types(t).iter())
                        .any(|&d| self.names.def(d).name == name.name);
                    if !known {
                        self.errors.push(TypeError::NotInTrait {
                            what: "type",
                            name: name.name.to_string(),
                            trait_: trait_name.clone(),
                            span: name.span.clone(),
                        });
                    }
                }
            }
            let bounds = match blanket {
                Some(_) => Vec::new(),
                None => (params.iter())
                    .map(|&param| (self.names.bounds(param).iter()).map(|&b| (b, Vec::new())).collect())
                    .collect(),
            };
            self.impls[index] = ImplInfo {
                trait_,
                params,
                target,
                trait_args,
                types,
                written_types: written,
                methods: block.methods.clone(),
                blanket: blanket.map(|param| self.names.bounds(param).to_vec()),
                bounds,
                fields: blanket.map_or_else(Vec::new, |param| {
                    (self.names.field_bounds(param).iter())
                        .map(|&(t, _)| t)
                        .collect()
                }),
                seen_from: blanket
                    .filter(|&param| self.names.field_bounds(param).iter().any(|&(_, seen)| seen))
                    .map(|_| impls::Seer {
                        unit: self.ast.modules[self.names.impls[index].module].unit.to_string(),
                        module: self.names.impls[index].module,
                        file: block.close.source.identifier().to_string(),
                    }),
                attribute: self.names.impls[index].attribute,
                optional: self.names.impls[index].optional,
            };
        }
        // A default written in terms of another parameter, `S = T::Storage`, of a type written
        // without it, a field's `Texture` or `impl Cells for Texture`: worked out once every
        // impl is known, as the impl it names may come after.
        for (id, _) in self.own_structs() {
            let types: Vec<TypeId> = self.records.structs[id].clone();
            let types: Vec<TypeId> = types.into_iter().map(|t| self.normalize_assoc(t)).collect();
            if let Some(fields) = self.impls.fields.get_mut(&self.names.strukt(id)) {
                fields.types = types.clone();
            }
            self.records.structs[id] = types;
        }
        for (index, _) in self.own_impls() {
            let info = &self.impls[index];
            let (target, trait_args, types) =
                (info.target, info.trait_args.clone(), info.types.clone());
            let target = target.map(|t| self.normalize_assoc(t));
            let trait_args = trait_args.into_iter().map(|t| self.normalize_assoc(t)).collect();
            let types = (types.into_iter())
                .map(|t| t.map(|t| self.normalize_assoc(t)))
                .collect();
            let info = &mut self.impls[index];
            info.target = target;
            info.trait_args = trait_args;
            info.types = types;
        }
    }

    pub(super) fn trait_args(
        &mut self,
        trait_: DefId,
        t: som_ast::Id<som_ast::Trait>,
        this: TypeId,
        given: Vec<TypeId>,
        span: Span,
    ) -> Vec<TypeId> {
        let generics = &self.ast.traits[t].generics;
        let defaults: Vec<_> = generics.iter().map(|g| g.default).collect();
        let required = defaults.iter().take_while(|d| d.is_none()).count();
        if given.len() < required || given.len() > generics.len() {
            self.wrong_arg_count(trait_, required, generics.len(), given.len(), span);
            return vec![self.u.table.error; generics.len()];
        }
        // In terms of `Self` first: what the defaults are written in.
        let params = self.names.trait_params(t).to_vec();
        let defaults: Vec<_> = std::iter::once(None).chain(defaults).collect();
        let given = std::iter::once(this).chain(given).collect();
        let mut args = self.with_defaults(&params, &defaults, given);
        args.remove(0);
        args
    }

    pub(super) fn check_impls(&mut self) {
        for (index, _) in self.own_impls() {
            let Some(trait_) = self.impls[index].trait_ else {
                continue;
            };
            let DefKind::Trait(t) = self.names.def(trait_).kind else {
                continue;
            };
            let trait_name = self.names.def(trait_).name.to_string();
            // `trait Index: Sized`: whatever implements `Index` implements `Sized` too, which
            // `Index`'s methods can use.
            if let Some(target) = self.impls[index].target {
                for &missing in self.names.supers(t) {
                    if self.implements(target, missing) {
                        continue;
                    }
                    let block = impl_block(self.ast, &self.names.impls[index]);
                    let span = match &block.trait_ {
                        Some((path, _)) => path.span(),
                        None => block.target.span(),
                    };
                    // Said by what's in it: an `impl` would only hide what's wrong.
                    if self.is_by_contents(missing)
                        && let Some(found) = self.unfit(target, missing)
                    {
                        self.report_unfit(target, missing, found, span);
                        continue;
                    }
                    self.errors.push(TypeError::MissingSuperImpl {
                        ty: self.describe(target),
                        trait_: trait_name.clone(),
                        missing: self.names.def(missing).name.to_string(),
                        span,
                    });
                }
            }
            // Copying a struct copies its fields: they have to be copied too.
            if self.names.lang_of(trait_) == Some(LangTrait::Copy)
                && let Some(target) = self.impls[index].target
                && let Ty::Struct(def, args) = self.u.get(target).clone()
                && let DefKind::Struct(s) = self.names.def(def).kind
            {
                let subst = self.struct_subst(s, &args);
                let types = self.records.structs[s].clone();
                for (field, &ty) in self.ast.structs[s].fields.iter().zip(&types) {
                    let ty = impls::substitute(&mut self.u.table, ty, &subst);
                    if !self.is_copy(ty) && !matches!(self.u.get(ty), Ty::Param(_)) {
                        self.errors.push(TypeError::CopyWithMovedField {
                            ty: self.describe(target),
                            field: field.name.name.to_string(),
                            field_ty: self.describe(ty),
                            span: field.name.span.clone(),
                        });
                    }
                }
            }
            // A copied value would be dropped once for each copy.
            if self.names.lang_of(trait_) == Some(LangTrait::Drop)
                && let Some(target) = self.impls[index].target
                && self.is_copy(target)
            {
                self.errors.push(TypeError::DropOnCopy {
                    ty: self.describe(target),
                    span: self.impl_target_span(index),
                });
            }
            // A copied value is copied bit for bit: its `share` would never be called.
            if self.names.lang_of(trait_) == Some(LangTrait::Share)
                && let Some(target) = self.impls[index].target
                && self.is_copy(target)
            {
                self.errors.push(TypeError::ShareOnCopy {
                    ty: self.describe(target),
                    span: self.impl_target_span(index),
                });
            }
            // `impl Add for i32` would change what `1 + 2` means. With something not built in
            // on the right, `impl Multiply<Vector> for f32`, it means something new: `0.5 * v`.
            let other = self.impls[index].trait_args.first().copied();
            if let Some(lang) = self.names.lang_of(trait_)
                && let Some(target) = self.impls[index].target
                && self.has_builtin(target, lang)
                && other.is_none_or(|other| self.has_builtin(other, lang))
            {
                self.errors.push(TypeError::BuiltinImpl {
                    ty: self.describe(target),
                    trait_: trait_name.clone(),
                    span: self.impl_target_span(index),
                });
            }
            let wanted = self.ast.traits[t].methods.clone();
            let written = self.impls[index].methods.clone();
            for &method in &wanted {
                let found = written.iter().find(|&&m| self.ast.same_method(method, m));
                if let Some(&m) = found {
                    self.check_impl_method(index, method, m);
                }
            }
            self.report_missing(index, &trait_name);
            for &m in &written {
                let name = &self.ast.funcs[m].name;
                if !wanted.iter().any(|&w| self.ast.same_method(w, m)) {
                    self.errors.push(TypeError::NotInTrait {
                        what: "method",
                        name: name.name.to_string(),
                        trait_: trait_name.clone(),
                        span: name.span.clone(),
                    });
                }
            }
        }
    }

    /// Reports what impl block `index` leaves out, with a fix writing it in.
    fn report_missing(&mut self, index: ImplId, trait_name: &str) {
        let block = impl_block(self.ast, &self.names.impls[index]);
        let missing = crate::stubs::missing(self.ast, self.names, index, block);
        if missing.is_empty() {
            return;
        }
        let span = (block.trait_.as_ref()).map_or(block.target.span(), |(path, _)| path.span());
        // Each on lines of its own, before the closing brace, in place of the spaces there.
        let close = &block.close;
        let before = &close.source.content()[..close.start_offset];
        let kept = before.trim_end_matches([' ', '\t']);
        let opener = if kept.ends_with('\n') { "" } else { "\n" };
        let text: String = missing.iter().map(|m| m.text.as_str()).collect();
        let at = Span::from_range(kept.len()..close.start_offset, close.source.clone());
        self.errors.push(TypeError::MissingTraitItem {
            missing: missing.iter().map(|m| m.signature.clone()).collect(),
            trait_: trait_name.to_string(),
            span,
            fix: (at, format!("{opener}{text}")),
        });
    }

    pub(super) fn impl_target_span(&self, index: ImplId) -> Span {
        let block = impl_block(self.ast, &self.names.impls[index]);
        let target = block.target.span();
        // With its arguments: `Vector<T, 1>`.
        let Some(&last) = block.target_args.last() else {
            return target;
        };
        let last = self.ast.types.span(last);
        let end = last.start_offset + last.length;
        let text = &target.source.content()[end..];
        let close = end + text.find('>').map_or(0, |i| i + 1);
        Span::from_range(target.start_offset..close, target.source.clone())
    }

    fn check_impl_method(&mut self, index: ImplId, wanted: Id<Func>, written: Id<Func>) {
        let outer = self.current_func.replace(written);
        let (sig, type_args) = self.instantiate(wanted);
        let mut own_target = None;
        if let (Some(&this), Some(target)) = (type_args.first(), self.impls[index].target) {
            let target = self.in_method_terms(index, target);
            let _ = self.u.unify(this, target);
            own_target = Some(target);
        }
        // The trait's own parameters come after `Self`: what the implementation says they are.
        let trait_args = self.impls[index].trait_args.clone();
        for (&param, &arg) in type_args.iter().skip(1).zip(&trait_args) {
            let arg = self.in_method_terms(index, arg);
            let _ = self.u.unify(param, arg);
        }
        let normalize = |c: &mut Self, ty: TypeId| {
            let ty = c.normalize_assoc(ty);
            match (own_target, c.impls[index].blanket.is_some()) {
                (Some(target), true) => c.own_assoc(index, target, ty),
                _ => ty,
            }
        };
        let params: Vec<TypeId> = sig.params.iter().map(|&p| normalize(self, p)).collect();
        let ret = normalize(self, sig.ret);
        let actual = self.sigs[written].clone();
        let fits = params.len() == actual.params.len()
            && (params.iter().zip(&actual.params)).all(|(&p, &a)| self.u.unify(p, a).is_ok())
            && self.u.unify(ret, actual.ret).is_ok();
        if !fits {
            let shown: Vec<String> = (params.iter())
                .map(|&p| self.u.display(p, self.names))
                .collect();
            let name = self.ast.funcs[written].name.clone();
            let ret = match self.u.shallow_ty(ret) {
                Ty::Unit => String::new(),
                _ => format!(" -> {}", self.u.display(ret, self.names)),
            };
            self.errors.push(TypeError::ImplSignatureMismatch {
                name: name.name.to_string(),
                expected: format!("fn {}({}){ret}", name.name, shown.join(", ")),
                span: name.span.clone(),
                declared_at: self.ast.funcs[wanted].name.span.clone(),
            });
        }
        self.current_func = outer;
    }

    /// `ty`, in terms of impl block `index`'s parameters, in terms of the checked method's own
    /// copies of them, if it's one of that block's.
    fn in_method_terms(&mut self, index: ImplId, ty: TypeId) -> TypeId {
        let Some(func) = self.current_func else {
            return ty;
        };
        if self.names.impl_of(func) != Some(index) {
            return ty;
        }
        let params = self.impls[index].params.clone();
        // Checking one instance: what they stand for in it.
        let args: Vec<TypeId> = (self.names.type_params(func).iter().take(params.len()))
            .map(|&p| match self.bound.get(&p) {
                Some(&ty) => ty,
                None => self.u.intern(Ty::Param(p)),
            })
            .collect();
        if args.len() != params.len() {
            return ty;
        }
        let subst: Vec<(DefId, TypeId)> = params.into_iter().zip(args).collect();
        impls::substitute(&mut self.u.table, ty, &subst)
    }

    pub(super) fn self_type(&mut self, index: ImplId) -> TypeId {
        match self.impls.list.get(index).and_then(|i| i.target) {
            Some(target) => self.in_method_terms(index, target),
            None => self.u.table.error,
        }
    }

    pub(super) fn impl_type(&mut self, index: ImplId, written: usize) -> TypeId {
        match self
            .impls
            .get(index)
            .and_then(|i| i.written_types.get(written))
            .copied()
        {
            Some(ty) => self.in_method_terms(index, ty),
            None => self.u.table.error,
        }
    }

    /// An associated type named in a type: `Item` inside its trait (of `Self`), or `T::Item`
    /// (of `base`).
    pub(super) fn assoc_type(
        &mut self,
        base: Option<DefId>,
        trait_: som_ast::Id<som_ast::Trait>,
        index: usize,
    ) -> TypeId {
        let base = match base.map(|b| (b, &self.names.def(b).kind)) {
            Some((_, &DefKind::SelfType { impl_ })) => self.self_type(impl_),
            Some((b, _)) => self.u.intern(Ty::Param(b)),
            // Inside the trait: of `Self`, its methods' first generic parameter.
            None => match self
                .current_func
                .and_then(|f| self.names.type_params(f).first())
            {
                Some(&this) => self.u.intern(Ty::Param(this)),
                None => return self.u.table.error,
            },
        };
        let trait_ = self.names.trait_def(trait_);
        let assoc = self.u.intern(Ty::Assoc {
            base,
            trait_,
            index,
        });
        self.normalize_assoc(assoc)
    }

    /// `ty` with every associated type of a type that's known worked out through its
    /// implementation: `ListIntoIter<i32>::Item` is `i32`. One of a type parameter, or of a type
    /// not known yet, stays as it is.
    /// `ty` with the associated types of blanket impl `index`'s own trait, of its parameter
    /// `target`, as it says them: `C::Iter` in `impl IterRef for C where C is Index`'s methods is
    /// its `type Iter`. Nothing else knows them: `C` could be any type.
    fn own_assoc(&mut self, index: ImplId, target: TypeId, ty: TypeId) -> TypeId {
        let ty = self.u.shallow(ty);
        let t = self.u.get(ty).clone();
        if let Ty::Assoc {
            base,
            trait_,
            index: at,
        } = t
            && Some(trait_) == self.impls[index].trait_
            && self.u.shallow(base) == target
            && let Some(written) = self.impls[index].types.get(at).copied().flatten()
        {
            return self.in_method_terms(index, written);
        }
        if t.children().is_empty() {
            return ty;
        }
        let mapped = t.map_children(|child| self.own_assoc(index, target, child));
        self.u.intern(mapped)
    }

    pub(super) fn normalize_assoc(&mut self, ty: TypeId) -> TypeId {
        let ty = self.u.shallow(ty);
        let t = self.u.get(ty).clone();
        if t.children().is_empty() {
            return ty;
        }
        let inner = t.map_children(|child| self.normalize_assoc(child));
        let inner = self.u.intern(inner);
        let Ty::Assoc {
            base,
            trait_,
            index,
        } = *self.u.get(inner)
        else {
            return inner;
        };
        // `J::Item` of `J is Iterator<Item = T>`: the `T` the bound says.
        if let Ty::Param(param) = *self.u.shallow_ty(base)
            && let Some(said) = self.assoc_bounds.get(&(param, trait_))
            && let Some(&(_, ty)) = said.iter().find(|&&(i, _)| i == index)
        {
            return self.normalize_assoc(ty);
        }
        // `numbers.zip([10, 20])`, asking what `[10, 20]`'s `into_iter` makes: a collection
        // nothing else decides is an array.
        let mut base = base;
        if let Some(VarKind::Collection { element, len }) = self.u.var_kind(base) {
            let array = self.u.intern(Ty::Array { element, len });
            let _ = self.u.unify(base, array);
            base = self.u.shallow(base);
        }
        let found = {
            let u = &self.u;
            find_impl(&self.impls, &u.table, trait_, base, &[], &|t| u.shallow(t))
        };
        let Some((i, args)) = found else {
            return inner;
        };
        let Some(written) = self.impls[i].types.get(index).copied().flatten() else {
            return self.u.table.error;
        };
        let subst = self.impls[i].subst(&args);
        let found = impls::substitute(&mut self.u.table, written, &subst);
        self.normalize_assoc(found)
    }

    pub(super) fn implements(&self, ty: TypeId, trait_: DefId) -> bool {
        self.implements_given(ty, trait_, &[])
    }

    /// Whether `ty` implements `trait_` given `args`: `Test<i32>`, not just any `Test`. None
    /// given is any.
    pub(super) fn implements_given(&self, ty: TypeId, trait_: DefId, args: &[TypeId]) -> bool {
        let ty = self.u.shallow(ty);
        if let Some(lang) = self.names.lang_of(trait_)
            && self.has_builtin(ty, lang)
        {
            return true;
        }
        // `T?` compares as `T` does, the language seeing to `none`; `&T` as what it refers
        // to, as `==` on references does.
        if self.names.lang_of(trait_) == Some(LangTrait::Eq)
            && let Ty::Optional(inner) | Ty::Ref { to: inner, .. } = *self.u.get(ty)
        {
            return self.implements(inner, trait_);
        }
        // Whatever's copied is `Copy`; a type parameter only if it's required to be.
        if self.names.lang_of(trait_) == Some(LangTrait::Copy)
            && !matches!(self.u.get(ty), Ty::Param(_))
        {
            return self.is_copy(ty);
        }
        if self.is_by_contents(trait_) && !matches!(self.u.get(ty), Ty::Param(_)) {
            return self.unfit(ty, trait_).is_none();
        }
        // `T is enum`: every enum is one, and nothing else.
        if self.names.lang_of(trait_) == Some(LangTrait::Enum)
            && !matches!(self.u.get(ty), Ty::Param(_) | Ty::Error)
        {
            return impls::is_enum(&self.impls, self.u.get(ty));
        }
        match self.u.get(ty) {
            Ty::Error => true,
            Ty::Param(def) => {
                self.bound_has(*def, trait_) || self.blanket_traits_of(*def).contains(&trait_)
            }
            // An `any Display` is `Display`, through the methods it holds.
            Ty::Any(def, given) => {
                *def == trait_
                    && (given.iter().zip(args))
                        .all(|(&g, &a)| self.u.shallow(g) == self.u.shallow(a))
            }
            _ => {
                let u = &self.u;
                find_impl(&self.impls, &u.table, trait_, ty, args, &|t| u.shallow(t)).is_some()
            }
        }
    }

    /// Whether type parameter `param`'s bounds give it `trait_`: one of them is it, or has it
    /// as a supertrait, as `IndexMut` has `Index`.
    /// Every trait `param`'s bounds give it, the ones they require included.
    fn bound_traits(&self, param: DefId) -> Vec<DefId> {
        let mut traits = self.names.bounds(param).to_vec();
        let mut found = Vec::new();
        while let Some(t) = traits.pop() {
            if found.contains(&t) {
                continue;
            }
            found.push(t);
            if let DefKind::Trait(id) = self.names.def(t).kind {
                traits.extend(self.names.supers(id));
            }
        }
        found
    }

    /// The traits blanket implementations give type parameter `param`, its bounds meeting
    /// theirs: `Adapters` for `I is Iterator`, through `impl Adapters for I where I is Iterator`.
    fn blanket_traits_of(&self, param: DefId) -> Vec<DefId> {
        (self.impls.iter())
            .filter(|info| info.attribute.is_none())
            .filter_map(|info| {
                let bounds = info.blanket.as_ref()?;
                let trait_ = info.trait_?;
                bounds
                    .iter()
                    .all(|&b| self.bound_has(param, b))
                    .then_some(trait_)
            })
            .collect()
    }

    pub(super) fn bound_has(&self, param: DefId, trait_: DefId) -> bool {
        self.names.bound_has(param, trait_)
    }

    /// What a bound written without arguments gives its trait, for `this`: its defaults, when
    /// it has parameters and each has one. `T is Multiply` is `T is Multiply<T, T>`, not any
    /// `Multiply`, which `string`'s `Multiply<usize>` would be. Otherwise none, any will do.
    fn default_bound_args(&mut self, trait_: DefId, this: TypeId, span: Span) -> Vec<TypeId> {
        let DefKind::Trait(t) = self.names.def(trait_).kind else {
            return Vec::new();
        };
        let generics = &self.ast.traits[t].generics;
        if generics.is_empty() || generics.iter().any(|g| g.default.is_none()) {
            return Vec::new();
        }
        self.trait_args(trait_, t, this, Vec::new(), span)
    }

    /// Struct `s`'s type arguments `args` have to meet their bounds: `Parser<L is Enum>` isn't
    /// made of a `string`. Checked once they're known.
    pub(super) fn require_struct_bounds(&mut self, s: Id<som_ast::Struct>, args: &[TypeId], span: Span) {
        let names = self.names;
        let params = names.struct_params(s);
        let subst: Vec<(DefId, TypeId)> =
            params.iter().copied().zip(args.iter().copied()).collect();
        for (&param, &arg) in params.iter().zip(args) {
            for &trait_ in names.bounds(param) {
                let given: Vec<TypeId> = match self.bound_args.get(&(param, trait_)).cloned() {
                    Some(given) => (given.into_iter())
                        .map(|ty| self.substitute(ty, &subst))
                        .collect(),
                    None => self.default_bound_args(trait_, arg, span.clone()),
                };
                self.deferred
                    .struct_obligations
                    .push((arg, trait_, given, span.clone()));
            }
        }
    }

    /// `func`'s type arguments `args` have to meet their bounds: checked once they're known.
    pub(super) fn require_bounds(&mut self, func: Id<Func>, args: &[TypeId], span: Span) {
        let names = self.names;
        let params = names.type_params(func);
        let subst: Vec<(DefId, TypeId)> =
            params.iter().copied().zip(args.iter().copied()).collect();
        for (&param, &arg) in params.iter().zip(args) {
            for &trait_ in names.bounds(param) {
                let given: Vec<TypeId> = match self.bound_args.get(&(param, trait_)).cloned() {
                    Some(given) => (given.into_iter())
                        .map(|ty| self.substitute(ty, &subst))
                        .collect(),
                    None => self.default_bound_args(trait_, arg, span.clone()),
                };
                // Decided now, if it can be, for the rest of the body to use: `list.sum() as i32`.
                // Only what the result alone decides: the arguments, not checked yet, decide the
                // others.
                let in_params = self.sigs[func]
                    .params
                    .iter()
                    .any(|&p| self.mentions(p, param));
                let known = !in_params
                    && given.iter().all(|&g| {
                        let g = self.normalize_assoc(g);
                        !self.has_unknowns(g)
                    });
                if known && self.u.var_kind(self.u.shallow(arg)) == Some(VarKind::Any) {
                    match self.implementers(trait_, &given) {
                        Implementers::One(only) => {
                            let _ = self.u.unify(arg, only);
                        }
                        Implementers::None(near) => {
                            self.nothing_implements(trait_, &given, near, Some(func), span.clone());
                            self.u.poison(arg);
                            continue;
                        }
                        Implementers::Many => {}
                    }
                }
                self.deferred
                    .obligations
                    .push((arg, trait_, given, span.clone(), Some(func)));
                // `J is Iterator<Item = A::Item>`: what's given for `J` gives those.
                for (index, said) in self
                    .assoc_bounds
                    .get(&(param, trait_))
                    .cloned()
                    .unwrap_or_default()
                {
                    let said = self.substitute(said, &subst);
                    let found = self.u.intern(Ty::Assoc {
                        base: arg,
                        trait_,
                        index,
                    });
                    self.deferred.assoc_equal.push((found, said, span.clone()));
                }
            }
            if let Some(&signature) = self.signatures.get(&param) {
                let signature = self.substitute(signature, &subst);
                let var = self.u.shallow(arg);
                self.expected_calls.insert(var, signature);
                self.deferred.called.push((arg, signature, span.clone()));
            }
        }
    }

    /// `ty`, a bound of `param`, in terms of the parameters of the method `param` is of. Each
    /// method of an impl has its own copies of the impl's parameters, but a bound written on
    /// the impl, `impl  where T, F is fn(usize) -> T`, is one type for all of them, resolved to one
    /// method's `T`: each other method's copy of a parameter of the impl is its own.
    fn in_own_method(&mut self, param: DefId, ty: TypeId) -> TypeId {
        let names = self.names;
        let DefKind::TypeParam { func, .. } = names.def(param).kind else {
            return ty;
        };
        let Some(block) = names.impl_of(func) else {
            return ty;
        };
        let block = &names.impls[block];
        let shared = block.params.len();
        let own = names.type_params(func);
        let mut subst = Vec::new();
        let others = (block.methods.iter())
            .filter(|&&other| other != func)
            .map(|&other| &names.type_params(other)[..shared.min(names.type_params(other).len())]);
        for theirs in std::iter::once(&block.params[..]).chain(others) {
            for (&theirs, &mine) in theirs.iter().zip(own) {
                subst.push((theirs, self.u.intern(Ty::Param(mine))));
            }
        }
        if subst.is_empty() {
            ty
        } else {
            self.substitute(ty, &subst)
        }
    }

    /// `ty`, a bound written on impl `block`, in terms of the impl's own parameters: resolved as
    /// it is in each of its methods, it may name one method's copy of them (see `in_own_method`).
    fn in_impl(&mut self, block: ImplId, ty: TypeId) -> TypeId {
        let names = self.names;
        let block = &names.impls[block];
        let shared = block.params.len();
        let mut subst = Vec::new();
        for &method in &block.methods {
            let theirs = names.type_params(method);
            for (&copy, &own) in theirs[..shared.min(theirs.len())].iter().zip(&block.params) {
                subst.push((copy, self.u.intern(Ty::Param(own))));
            }
        }
        if subst.is_empty() {
            ty
        } else {
            self.substitute(ty, &subst)
        }
    }

    /// `ty`, written in a trait in terms of its own `Self` and parameters, `fn(&Self::Item) ->
    /// bool` of a `type Predicate`, in terms of those of its method that `param` is of.
    fn of_trait_in_method(&mut self, param: DefId, ty: TypeId) -> TypeId {
        let names = self.names;
        let DefKind::TypeParam { func, .. } = names.def(param).kind else {
            return ty;
        };
        let Some((t, _)) = (self.ast.traits.iter()).find(|(_, t)| t.methods.contains(&func)) else {
            return ty;
        };
        let subst: Vec<(DefId, TypeId)> = (names.trait_params(t).iter().copied())
            .zip(
                names
                    .type_params(func)
                    .iter()
                    .map(|&p| self.u.intern(Ty::Param(p))),
            )
            .collect();
        self.substitute(ty, &subst)
    }

    /// The trait method `func` is declared in, if it's one.
    pub(super) fn trait_of(&self, func: Id<Func>) -> Option<DefId> {
        let (t, _) = (self.ast.traits.iter()).find(|(_, t)| t.methods.contains(&func))?;
        Some(self.names.trait_def(t))
    }

    /// The trait arguments of each call by a trait's name, `Collect::start()`, now that
    /// what `Self` is is known: from its implementation, or a type parameter's bound.
    pub(super) fn settle_trait_calls(&mut self) {
        for (trait_, type_args) in std::mem::take(&mut self.deferred.trait_calls) {
            if let Some(&this) = type_args.first() {
                self.settle_trait_args(trait_, this, &type_args);
            }
        }
    }

    /// What each function given for an `F is fn(&T) -> O` gives, for `O`: told before
    /// `check_called` does, as a closure's is, so `let text: string = numbers.map(to_char)`
    /// knows what it collects. Left to `check_called` to report what doesn't fit.
    pub(super) fn infer_from_called(&mut self) {
        for (ty, signature, _) in self.deferred.called.clone() {
            let ty = self.u.shallow(ty);
            if !matches!(self.u.get(ty), Ty::FnItem(..)) {
                continue;
            }
            if let Some(found) = self.signature_of(ty) {
                let (signature, found) =
                    (self.normalize_assoc(signature), self.normalize_assoc(found));
                let _ = self.u.unify(signature, found);
            }
        }
    }

    /// What's given for `F is fn(&T) -> bool` has to be called so: a function that is, its
    /// address, or a parameter called so too. Working that out can decide a generic
    /// function's type arguments: `to_text` given for an `F is fn(i32) -> string`.
    pub(super) fn check_called(&mut self) {
        for (ty, signature, span) in std::mem::take(&mut self.deferred.called) {
            let ty = self.normalize_assoc(ty);
            let signature = self.normalize_assoc(signature);
            if self.u.var_kind(ty) == Some(VarKind::Any) {
                continue;
            }
            let fits = match self.signature_of(ty) {
                Some(found) => {
                    let found = self.normalize_assoc(found);
                    self.u.unify(signature, found).is_ok()
                }
                None => matches!(self.u.shallow_ty(ty), Ty::Error),
            };
            if !fits {
                self.errors.push(TypeError::NotCalledSo {
                    ty: self.describe(ty),
                    signature: self.u.display(signature, self.names),
                    span,
                });
            }
        }
    }

    /// Lowers what every bound gives its trait, `[&I::Item, bool]` for `P: Call<&I::Item,
    /// bool>`, with the trait's defaults for what it leaves out.
    /// Each impl's bounds on its parameters with their arguments, `S is Holds<T>`, which
    /// `lower_bound_args` has lowered, for an impl to be taken only where they're met.
    pub(super) fn note_impl_bound_args(&mut self) {
        for (index, _) in self.own_impls() {
            let params = self.impls[index].params.clone();
            let mut bounds = std::mem::take(&mut self.impls[index].bounds);
            for (traits, param) in bounds.iter_mut().zip(&params) {
                for (trait_, args) in traits.iter_mut() {
                    if let Some(given) = self.bound_args.get(&(*param, *trait_)).cloned() {
                        *args = given.into_iter().map(|g| self.in_impl(index, g)).collect();
                    }
                }
            }
            self.impls[index].bounds = bounds;
        }
    }

    pub(super) fn lower_bound_args(&mut self) {
        let names = self.names;
        // In a trait's own methods, `Self` is bound by the trait with the trait's own parameters:
        // `self.name()` in a default of `trait Named<F>` is `Named<F>`'s, not some other `Named`'s, so
        // what `F` is there isn't left to be worked out. Each method has a `Self` and the trait's
        // parameters of its own, first among its type parameters.
        let from = self.from.unit;
        let own: Vec<_> = (self.ast.traits.iter())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, t)| (id, t.methods.clone()))
            .collect();
        for (t, methods) in own {
            let count = self.ast.traits[t].generics.len();
            if count == 0 {
                continue;
            }
            for m in methods {
                let params = names.type_params(m);
                let Some((&this, rest)) = params.split_first() else {
                    continue;
                };
                if rest.len() < count {
                    continue;
                }
                let args = rest[..count].iter().map(|&g| self.u.intern(Ty::Param(g))).collect();
                self.bound_args.insert((this, names.trait_def(t)), args);
            }
        }
        for (param, trait_) in names.bounds_given() {
            let DefKind::Trait(t) = names.def(trait_).kind else {
                continue;
            };
            if !self.is_own(param) {
                continue;
            }
            let written = names.bound_args(param, trait_);
            let (Some(&first), Some(&last)) = (written.first(), written.last()) else {
                continue;
            };
            let span = self.ast.types.span(first).merge(self.ast.types.span(last));
            let given = written.iter().map(|&ty| self.lower(ty)).collect();
            let this = self.u.intern(Ty::Param(param));
            let args = self.trait_args(trait_, t, this, given, span);
            let args = args.into_iter().map(|ty| self.in_own_method(param, ty)).collect();
            self.bound_args.insert((param, trait_), args);
        }
        for (param, trait_) in names.assoc_bounds_given() {
            if !self.is_own(param) {
                continue;
            }
            let mut said = Vec::new();
            for &(index, written) in names.assoc_bounds(param, trait_) {
                let ty = self.lower(written);
                let ty = self.of_trait_in_method(param, ty);
                said.push((index, self.in_own_method(param, ty)));
            }
            self.assoc_bounds.insert((param, trait_), said);
        }
        for param in names.called_params() {
            let written = names.signature(param).expect("listed as called");
            let signature = self.lower(written);
            let signature = self.of_trait_in_method(param, signature);
            let signature = self.in_own_method(param, signature);
            self.signatures.insert(param, signature);
        }
    }

    /// What bounds say associated types are, now that the types given are known: `J::Item`
    /// has to be the `A::Item` of `J is Iterator<Item = A::Item>`.
    pub(super) fn check_assoc_equal(&mut self) {
        for (found, said, span) in std::mem::take(&mut self.deferred.assoc_equal) {
            let found = self.normalize_assoc(found);
            let said = self.normalize_assoc(said);
            if self.u.unify(said, found).is_err() {
                self.mismatch(said, found, span, None);
            }
        }
    }

    pub(super) fn check_obligations(&mut self) {
        for (ty, trait_, given, span) in std::mem::take(&mut self.deferred.struct_obligations) {
            let ty = self.normalize_assoc(ty);
            // Asked in generic code too, where nothing else would.
            if self.is_by_contents(trait_) {
                self.deferred.by_contents.push((ty, trait_, span, None));
                continue;
            }
            if !self.as_decided(ty).is_some_and(|ty| self.has_params(ty)) {
                self.deferred.obligations.push((ty, trait_, given, span, None));
            }
        }
        for (ty, trait_, given, span, needed_by) in std::mem::take(&mut self.deferred.obligations) {
            if self.is_by_contents(trait_) {
                let given = (self.deferred.given_for.iter())
                    .find(|(as_, call, _)| *as_ == ty && *call == span)
                    .map(|&(.., given)| given);
                let ty = self.normalize_assoc(ty);
                self.deferred.by_contents.push((ty, trait_, span, given));
                continue;
            }
            let ty = self.normalize_assoc(ty);
            if self.u.var_kind(ty) == Some(VarKind::Any) {
                match self.implementers(trait_, &given) {
                    Implementers::One(only) => {
                        let _ = self.u.unify(ty, only);
                    }
                    Implementers::None(near) => {
                        self.nothing_implements(trait_, &given, near, needed_by, span);
                        // Already reported: not also that its type can't be inferred.
                        self.u.poison(ty);
                        continue;
                    }
                    Implementers::Many => {}
                }
            }
            let Some(ty) = self.as_decided(ty) else {
                continue;
            };
            // With one still unknown, any implementation does.
            let mut args = Vec::new();
            for arg in given {
                let arg = self.normalize_assoc(arg);
                match self.as_decided(arg) {
                    Some(arg) => args.push(arg),
                    None => {
                        args.clear();
                        break;
                    }
                }
            }
            if self.implements_given(ty, trait_, &args) {
                continue;
            }
            let mut trait_name = self.names.def(trait_).name.to_string();
            if !args.is_empty() {
                let args: Vec<String> = (args.iter())
                    .map(|&a| self.u.display(a, self.names))
                    .collect();
                trait_name = format!("{trait_name}<{}>", args.join(", "));
            }
            self.errors.push(TypeError::DoesNotImplement {
                ty: self.describe(ty),
                trait_: trait_name,
                span,
            });
        }
    }

    /// What has to be `Parallel` or `Owned` is checked last, of types nothing can decide any
    /// further: one taken to be fine while still unknown could turn out to hold an `Rc`.
    pub(super) fn check_contents(&mut self, exprs: &PerId<Expr, TypeId>) {
        for (ty, trait_, span, given) in std::mem::take(&mut self.deferred.by_contents) {
            let ty = self.u.finish(ty, &mut None);
            let Some(found) = self.unfit(ty, trait_) else {
                continue;
            };
            if !given.is_some_and(|given| self.report_unfit_given(given, trait_, exprs)) {
                self.report_unfit(ty, trait_, found, span);
            }
        }
    }

    /// Reports `given`, an argument that has to have `trait_`, where it's written: of a tuple,
    /// `(ground, x)`, each value that doesn't have it. Whether there was anything to report.
    fn report_unfit_given(
        &mut self,
        given: Id<Expr>,
        trait_: DefId,
        exprs: &PerId<Expr, TypeId>,
    ) -> bool {
        if let Expr::Construct { ty, fields, .. } = &self.ast.exprs[given]
            && (ty.segments.last()).is_some_and(|name| {
                LangStruct::TUPLES.iter().any(|tuple| tuple.name() == &*name.name)
            })
        {
            let values: Vec<Id<Expr>> = fields.iter().map(|&(_, value)| value).collect();
            let mut any = false;
            for value in values {
                any |= self.report_unfit_given(value, trait_, exprs);
            }
            return any;
        }
        let ty = exprs[given];
        let Some(found) = self.unfit(ty, trait_) else {
            return false;
        };
        self.report_unfit(ty, trait_, found, self.span(given));
        true
    }

    fn report_unfit(&mut self, ty: TypeId, trait_: DefId, found: Unfit, span: Span) {
        let closure = matches!(self.u.shallow_ty(ty), Ty::Closure(..));
        let ty = self.describe(ty);
        self.errors.push(match self.names.lang_of(trait_) {
            Some(LangTrait::Owned) => TypeError::NotOwned { ty, found, span },
            // What it captures is what's written, more than the closure is.
            _ if closure && !found.path.is_empty() => TypeError::NotParallel {
                ty: som_base::message::code(found.path.clone()).into(),
                found,
                span,
            },
            _ => TypeError::NotParallel { ty, found, span },
        });
    }

    pub(super) fn is_by_contents(&self, trait_: DefId) -> bool {
        (self.names.lang_of(trait_)).is_some_and(LangTrait::is_by_contents)
    }

    /// What keeps `ty` from having `trait_`, one of those a type has by what's in it.
    fn unfit(&self, ty: TypeId, trait_: DefId) -> Option<Unfit> {
        let resolve = |t: TypeId| self.u.shallow(t);
        let captured = |def: DefId| self.captured_by(def);
        let mut search =
            Search::new(&self.impls, &self.u.table, trait_, &captured, &resolve);
        let found = search.obstacle(self.u.shallow(ty))?;
        let rc = self.names.lang_struct(LangStruct::Rc);
        let why = match search.table.get(found.ty) {
            Ty::Struct(def, _) if Some(*def) == rc && found.why == Why::RawPointer => Why::Rc,
            _ => found.why,
        };
        // Only as far as the program's own types go: `kids`, not `kids.mem`, of a `List`.
        let own = |def: DefId| self.is_own(def);
        let path: Vec<&str> = (found.path.iter())
            .take_while(|(of, name)| own(*of) && !name.is_empty())
            .map(|(_, name)| name.as_str())
            .collect();
        Some(Unfit {
            within: path.len() < found.path.len(),
            path: path.join("."),
            held: search.table.render(found.ty, self.names, &[], Some(&self.u)),
            why,
        })
    }

    fn captured_by(&self, closure: DefId) -> Option<Captured> {
        let DefKind::Closure(expr) = self.names.def(closure).kind else {
            return None;
        };
        let sig = (self.records.closures.get(&expr)).or_else(|| self.outer_closures.get(&expr))?;
        let named = |capture: &crate::Capture| {
            let variable = self.names.def(capture.def).name.to_string();
            let fields = capture.path.iter().map(|field| field.to_string());
            std::iter::once(variable).chain(fields).collect::<Vec<_>>().join(".")
        };
        Some(Captured {
            params: match sig.owner {
                Some(func) => self.names.type_params(func).to_vec(),
                None => Vec::new(),
            },
            values: sig.captures.iter().map(|c| (named(c), c.ty)).collect(),
        })
    }

    /// `let a = [1, 2, 3].product();`: the types implementing `trait_<given>`, for a type
    /// nothing else decides. `Product<&i32>` only `impl Product<&T> for T where T is Multiply + One`
    /// gives, for `i32`.
    fn implementers(&mut self, trait_: DefId, given: &[TypeId]) -> Implementers {
        // Without arguments nothing narrows it; a language trait numbers have built in, which
        // no implementation here shows.
        if given.is_empty() || self.names.lang_of(trait_).is_some() {
            return Implementers::Many;
        }
        let mut args = Vec::new();
        for &arg in given {
            let arg = self.normalize_assoc(arg);
            let Some(arg) = self.as_decided(arg) else {
                return Implementers::Many;
            };
            args.push(arg);
        }
        let mut found = None;
        let mut near: Option<(TypeId, Vec<String>)> = None;
        for index in self.impls.ids() {
            let info = &self.impls[index];
            let Some(target) = info.target.filter(|_| info.trait_ == Some(trait_)) else {
                continue;
            };
            if info.trait_args.len() != args.len() {
                continue;
            }
            let mut bound = vec![None; info.params.len()];
            let u = &self.u;
            let fits = (info.trait_args.iter().zip(&args)).all(|(&pattern, &arg)| {
                impls::match_type(&u.table, pattern, arg, &info.params, &mut bound, &|t| {
                    u.shallow(t)
                })
            });
            if !fits {
                continue;
            }
            // `impl Test<i32> for T where T`: any type is one.
            let Some(bound) = bound.into_iter().collect::<Option<Vec<TypeId>>>() else {
                return Implementers::Many;
            };
            let subst = self.impls[index].subst(&bound);
            let ty = impls::substitute(&mut self.u.table, target, &subst);
            if !self.implements_given(ty, trait_, &args) {
                let missing: Vec<String> = (self.impls[index]
                    .blanket
                    .clone()
                    .unwrap_or_default()
                    .into_iter())
                .filter(|&b| !self.implements(ty, b))
                .map(|b| self.names.def(b).name.to_string())
                .collect();
                // The nearest: the one lacking least; of two alike, a value over a reference.
                let is_ref = |c: &Self, t: TypeId| matches!(c.u.get(t), Ty::Ref { .. });
                let nearer = near.as_ref().is_none_or(|&(t, ref m)| {
                    missing.len() < m.len()
                        || (missing.len() == m.len() && is_ref(self, t) && !is_ref(self, ty))
                });
                if nearer {
                    near = Some((ty, missing));
                }
                continue;
            }
            if found.is_some_and(|f| f != ty) {
                return Implementers::Many;
            }
            found = Some(ty);
        }
        match found {
            Some(ty) => Implementers::One(ty),
            None => Implementers::None(near),
        }
    }

    fn nothing_implements(
        &mut self,
        trait_: DefId,
        given: &[TypeId],
        near: Option<(TypeId, Vec<String>)>,
        needed_by: Option<Id<Func>>,
        span: Span,
    ) {
        // The first sentence of the trait's documentation: what it's for.
        let about = match self.names.def(trait_).kind {
            DefKind::Trait(t) => self.ast.traits[t].doc.as_ref().map(|doc| {
                let doc = doc.split_whitespace().collect::<Vec<_>>().join(" ");
                let end = doc.find(". ").map_or(doc.len(), |i| i + 1);
                doc[..end].to_string()
            }),
            _ => None,
        };
        let args: Vec<String> = (given.iter())
            .map(|&a| self.u.display(a, self.names))
            .collect();
        let trait_ = format!("{}<{}>", self.names.def(trait_).name, args.join(", "));
        let near = near.map(|(ty, missing)| (self.describe(ty), missing));
        let needed_by = needed_by.map(|f| self.ast.funcs[f].name.name.to_string());
        self.errors.push(TypeError::NothingImplements {
            trait_,
            near,
            needed_by,
            about,
            span,
        });
    }

    /// `ty` as what nothing else decides makes it: a number an `i32` or `f64`, text a
    /// `string`, `[1, 2, 3]` an array, in an optional or behind a reference too. `None` while
    /// it could be anything.
    pub(super) fn as_decided(&mut self, ty: TypeId) -> Option<TypeId> {
        match self.u.var_kind(ty) {
            Some(VarKind::Int | VarKind::Integer) => return Some(self.u.table.i32),
            Some(VarKind::Float) => return Some(self.u.table.f32),
            Some(VarKind::Text) => return Some(self.u.table.text),
            Some(VarKind::Collection { element, len }) => {
                return Some(self.u.intern(Ty::Array { element, len }));
            }
            Some(_) => return None,
            None => {}
        }
        match *self.u.shallow_ty(ty) {
            Ty::Optional(inner) => {
                let inner = self.as_decided(inner)?;
                Some(self.u.intern(Ty::Optional(inner)))
            }
            Ty::Ref { mutable, to } => {
                let to = self.as_decided(to)?;
                Some(self.u.intern(Ty::Ref { mutable, to }))
            }
            // `Pair<{integer}>` as `Pair<i32>`, for a bound its fields decide; an argument
            // still unknown stays as it is.
            Ty::Struct(def, ref args) if !args.is_empty() => {
                let args: Vec<TypeId> = args.clone();
                let decided = args
                    .into_iter()
                    .map(|a| self.as_decided(a).unwrap_or(a))
                    .collect();
                Some(self.u.intern(Ty::Struct(def, decided)))
            }
            _ => Some(ty),
        }
    }

    /// The trait `func` is a method of, or implements one of, and that method as the trait
    /// declares it.
    pub(super) fn declared_in_trait(&self, func: Id<Func>) -> Option<(DefId, Id<Func>)> {
        crate::impls::declared_in_trait(self.ast, self.names, &self.impls, func)
    }

    /// Reports `receiver.method(args)` of a trait's method not marked `pub`, which is only
    /// called through the trait, `Collect::add(&mut all, value)`. The trait and its impls
    /// call it on values as they like: it's theirs.
    pub(super) fn check_on_values(
        &mut self,
        func: Id<Func>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: Option<&[Id<Expr>]>,
    ) {
        let Some((trait_, declared)) = self.declared_in_trait(func) else {
            return;
        };
        if self.ast.funcs[declared].on_values {
            return;
        }
        let inside = self.current_func.and_then(|f| self.declared_in_trait(f));
        if inside.is_some_and(|(t, _)| t == trait_) {
            return;
        }
        let trait_name = self.names.def(trait_).name.to_string();
        // `&mut list`: borrowed as the method takes `self`, unless it's a reference already.
        let instead = args.map(|args| {
            let receiver_ty = self.u.shallow(receiver_ty);
            let borrow = match self.ast.funcs[declared].params.first().and_then(|p| p.ty) {
                _ if matches!(self.u.get(receiver_ty), Ty::Ref { .. }) => "",
                Some(ty) => match self.ast.types[ty] {
                    som_ast::TypeExpr::Reference { mutable: true, .. } => "&mut ",
                    som_ast::TypeExpr::Reference { mutable: false, .. } => "&",
                    _ => "",
                },
                None => "",
            };
            let mut all = vec![format!("{borrow}{}", self.span(receiver).get_text())];
            all.extend(args.iter().map(|&a| self.span(a).get_text().to_string()));
            format!("{trait_name}::{}({})", method.name, all.join(", "))
        });
        self.errors.push(TypeError::TraitOnly {
            method: method.name.to_string(),
            prop: self.ast.funcs[declared].prop,
            trait_: trait_name,
            instead,
            span: method.span.clone(),
        });
    }

    pub(super) fn trait_method(&self, trait_: DefId, name: &str) -> Option<Id<Func>> {
        let DefKind::Trait(t) = self.names.def(trait_).kind else {
            return None;
        };
        (self.ast.traits[t].methods.iter().copied())
            .find(|&m| !self.ast.funcs[m].prop && &*self.ast.funcs[m].name.name == name)
    }

    /// Trait `trait_`'s method `name` taking `count` parameters, or with `defaults`, taking more
    /// with defaults for the rest: of its overloads, the one fitting a call.
    fn trait_method_taking(
        &self,
        trait_: DefId,
        name: &str,
        count: usize,
        defaults: bool,
    ) -> Option<Id<Func>> {
        let DefKind::Trait(t) = self.names.def(trait_).kind else {
            return None;
        };
        (self.ast.traits[t].methods.iter().copied()).find(|&m| {
            let f = &self.ast.funcs[m];
            !f.prop && &*f.name.name == name && self.count_fits(m, 0, count, defaults)
        })
    }

    pub(super) fn assoc_index(&self, trait_: DefId, name: &str) -> Option<usize> {
        let DefKind::Trait(t) = self.names.def(trait_).kind else {
            return None;
        };
        (self.names.trait_types(t).iter()).position(|&d| &*self.names.def(d).name == name)
    }

    pub(super) fn trait_method_call(
        &mut self,
        call: Id<Expr>,
        receiver: Id<Expr>,
        receiver_ty: TypeId,
        method: &som_ast::Ident,
        args: &[Id<Expr>],
    ) -> Option<TypeId> {
        let mut base = self.u.shallow(receiver_ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        // Only the traits with a method of this name: asking whether `base` implements each
        // of the others would be a search of every impl for each of them.
        let implemented = |c: &Self| -> Vec<DefId> {
            let mut traits: Vec<DefId> = Vec::new();
            for t in c.impls.iter().filter_map(|info| info.trait_) {
                if !traits.contains(&t)
                    && c.trait_method(t, &method.name).is_some()
                    && c.implements(base, t)
                {
                    traits.push(t);
                }
            }
            traits
        };
        let traits: Vec<DefId> = match self.u.get(base).clone() {
            // Its bounds, what they require, `IndexMut`'s `Index`, and what blanket
            // implementations give it.
            Ty::Param(def) => {
                let mut traits = self.bound_traits(def);
                traits.extend(self.blanket_traits_of(def));
                traits
            }
            Ty::Any(def, _) => vec![def],
            Ty::Struct(owner, _) if self.names.method(owner, &method.name).is_none() => {
                implemented(self)
            }
            Ty::Struct(..) | Ty::Error => return None,
            // A number not settled yet has the numbers' built-in traits.
            Ty::Var(_) => match self.u.var_kind(base) {
                Some(VarKind::Int | VarKind::Integer | VarKind::Float) => [
                    LangTrait::Add,
                    LangTrait::Subtract,
                    LangTrait::Multiply,
                    LangTrait::Divide,
                    LangTrait::Compare,
                    LangTrait::Eq,
                    // Every number type is shown as text: `42.to_string()`.
                    LangTrait::Display,
                ]
                .into_iter()
                .filter_map(|l| self.names.lang(l))
                .collect(),
                _ => return None,
            },
            _ => {
                let mut traits = implemented(self);
                traits.extend(
                    (LangTrait::ALL.iter().copied())
                        .filter(|&l| self.has_builtin(base, l))
                        .filter_map(|l| self.names.lang(l)),
                );
                traits
            }
        };
        // Of a trait's overloads, the one taking as many as are given, `self` among them.
        let given = args.len() + 1;
        let func = [false, true]
            .into_iter()
            .find_map(|defaults| {
                (traits.iter()).find_map(|&t| self.trait_method_taking(t, &method.name, given, defaults))
            })
            .or_else(|| {
                traits
                    .iter()
                    .find_map(|&t| self.trait_method(t, &method.name))
            })?;
        let (sig, type_args) = self.instantiate(func);
        let _ = self.u.unify(type_args[0], base);
        let params: Vec<TypeId> = sig
            .params
            .iter()
            .map(|&p| self.normalize_assoc(p))
            .collect();
        let ret = self.normalize_assoc(sig.ret);
        self.records.methods.insert(call, self.names.func(func));
        self.type_args.insert(call, type_args.clone());
        self.check_on_values(func, receiver, receiver_ty, method, Some(args));
        self.written_method_type_args(call, func, &type_args);
        self.require_bounds(func, &type_args, self.span(call));
        let name = format!("{}::{}", self.u.display(base, self.names), method.name);
        match params.split_first() {
            Some((&self_ty, rest)) => {
                if !self.receive(receiver, self_ty, receiver_ty) {
                    self.mismatch(self_ty, receiver_ty, self.span(receiver), None);
                }
                self.check_args_from(call, &name, func, 1, rest, args);
                if let Some(trait_) = traits.iter().copied().find(|&t| match self.names.def(t).kind {
                    DefKind::Trait(t) => self.ast.traits[t].methods.contains(&func),
                    _ => false,
                }) {
                    self.settle_trait_args(trait_, base, &type_args);
                }
            }
            None => {
                self.errors.push(TypeError::WrongArgCount {
                    name,
                    takes: ArgCount::exactly(0),
                    found: args.len() + 1,
                    span: self.span(call),
                });
            }
        }
        Some(ret)
    }

    /// `[1..n]`, written where `(1..n)` was meant: an array holding one range.
    fn array_of_one_range(&self, receiver: Id<Expr>) -> Option<TypeError> {
        let Expr::Array(items) = &self.ast.exprs[receiver] else {
            return None;
        };
        let [only] = items[..] else {
            return None;
        };
        let Expr::Range {
            start: Some(start),
            end: Some(end),
            inclusive,
        } = self.ast.exprs[only]
        else {
            return None;
        };
        let text = |e: Id<Expr>| self.ast.exprs.span(e).get_text().to_string();
        let (start, end) = (text(start), text(end));
        Some(TypeError::ArrayOfOneRange {
            span: self.span(receiver),
            range: self.span(only).get_text().to_string(),
            including: (!inclusive).then(|| format!("{start}..={end}")),
        })
    }

    /// `numbers.where(…)` of a `List`: a method taking an iterator by value, called on what
    /// isn't one but makes one with `iter`, is called on what `numbers.iter()` makes. Gives
    /// that iterator's type, or `ty` if it isn't such a call.
    pub(super) fn auto_iter(&mut self, receiver: Id<Expr>, ty: TypeId, name: &str) -> TypeId {
        let (Some(iterator), Some(iter_ref)) = (
            self.names.lang(LangTrait::Iterator),
            self.names.lang(LangTrait::IterRef),
        ) else {
            return ty;
        };
        let mut base = self.u.shallow(ty);
        if let Ty::Ref { to, .. } = *self.u.get(base) {
            base = self.u.shallow(to);
        }
        // `[1, 2, 3].map(…)` or `.iter()`: a collection nothing else decides is an array, its
        // methods not built in being an array's.
        if let Some(VarKind::Collection { element, len }) = self.u.var_kind(base)
            && crate::ArrayMethod::from_name(name).is_none()
        {
            let array = self.u.intern(Ty::Array { element, len });
            let _ = self.u.unify(base, array);
            base = self.u.shallow(base);
        }
        let own = match *self.u.get(base) {
            Ty::Struct(owner, _) => {
                self.names.method(owner, name).is_some()
                    || !self.names.props(owner, name).is_empty()
            }
            Ty::Array { .. } | Ty::Slice(_) | Ty::Str => {
                crate::ArrayMethod::from_name(name).is_some()
            }
            Ty::Var(_) | Ty::Error | Ty::Param(_) => true,
            _ => false,
        };
        if own
            || !self.consumes_iterator(iterator, name)
            || self.implements(base, iterator)
            || !self.implements(base, iter_ref)
        {
            return ty;
        }
        if let Some(error) = self.array_of_one_range(receiver) {
            self.errors.push(error);
            return self.u.intern(Ty::Error);
        }
        let Some(index) =
            self.assoc_index(iter_ref, LangTrait::IterRef.assoc_type().unwrap_or("Iter"))
        else {
            return ty;
        };
        let assoc = self.u.intern(Ty::Assoc {
            base,
            trait_: iter_ref,
            index,
        });
        self.records.auto_iter.insert(receiver);
        let made = self.normalize_assoc(assoc);
        match self.copies_of(made) {
            Some(copies) => {
                self.records.auto_copies.insert(receiver);
                copies
            }
            None => made,
        }
    }

    /// `numbers.iter()` wrapped to give copies, if what it lends copies: `Copies<…, i32>` for
    /// a list of `i32`s, as a `for` over `&numbers` gives copies.
    fn copies_of(&mut self, made: TypeId) -> Option<TypeId> {
        let iterator = self.names.lang(LangTrait::Iterator)?;
        let def = self.names.lang_func(som_lang::LangFunc::Copies)?;
        let DefKind::Func(copies) = self.names.def(def).kind else {
            return None;
        };
        let index = self.assoc_index(iterator, "Item")?;
        let item = self.u.intern(Ty::Assoc {
            base: made,
            trait_: iterator,
            index,
        });
        let item = self.normalize_assoc(item);
        let Ty::Ref { mutable: false, to } = *self.u.shallow_ty(item) else {
            return None;
        };
        // Text nothing else decides is a `string`, which doesn't copy; still unknown, it
        // might be anything: only what's known to copy.
        self.text_as_string(to);
        if self.u.var_kind(self.u.shallow(to)) == Some(VarKind::Any) || !self.is_copy(to) {
            return None;
        }
        let (sig, type_args) = self.instantiate(copies);
        let _ = self.u.unify(type_args[0], made);
        let _ = self.u.unify(type_args[1], to);
        Some(sig.ret)
    }

    /// Whether `name` is a method values call on any `Iterator`, taking it by value: `where`
    /// or `collect`, of `Iterator` or a trait every one has.
    fn consumes_iterator(&self, iterator: DefId, name: &str) -> bool {
        let blanket = (self.impls.iter())
            .filter(|i| i.blanket.as_ref().is_some_and(|b| b.contains(&iterator)))
            .filter_map(|i| i.trait_);
        std::iter::once(iterator).chain(blanket).any(|t| {
            self.trait_method(t, name).is_some_and(|m| {
                let f = &self.ast.funcs[m];
                let by_value = (f.params.first()).is_some_and(|p| {
                    &*p.name.name == som_lang::SELF_VALUE
                        && !p.ty.is_some_and(|t| {
                            matches!(self.ast.types[t], som_ast::TypeExpr::Reference { .. })
                        })
                });
                f.on_values && by_value
            })
        })
    }

    pub(super) fn iterator_loop(&mut self, stmt: Id<som_ast::Stmt>, ty: TypeId) -> Option<TypeId> {
        let iterator = self.names.lang(LangTrait::Iterator)?;
        let item = self.assoc_index(iterator, LangTrait::Iterator.assoc_type()?)?;
        let shallow = self.u.shallow(ty);
        let (viewed, lent) = match *self.u.get(shallow) {
            Ty::Ref { to, mutable } => (self.u.shallow(to), Some(mutable)),
            _ => (shallow, None),
        };
        // An iterator itself, by value: `for x in list.iter()`. Otherwise what makes one: a
        // value given up makes one with `into_iter`, `&value` with `iter`, `&mut value` with
        // `iter_mut`.
        let (iter_ty, start) = if lent.is_none() && self.implements(shallow, iterator) {
            (shallow, Start::Itself)
        } else {
            let (lang, start) = match lent {
                None => (LangTrait::IterOwned, Start::IntoIter),
                Some(false) => (LangTrait::IterRef, Start::Iter),
                Some(true) => (LangTrait::IterMut, Start::IterMut),
            };
            let trait_ = self.names.lang(lang)?;
            if !self.implements(viewed, trait_) {
                return None;
            }
            let index = self.assoc_index(trait_, lang.assoc_type()?)?;
            let assoc = self.u.intern(Ty::Assoc {
                base: viewed,
                trait_,
                index,
            });
            (self.normalize_assoc(assoc), start)
        };
        let assoc = self.u.intern(Ty::Assoc {
            base: iter_ty,
            trait_: iterator,
            index: item,
        });
        let mut element = self.normalize_assoc(assoc);
        // Lent values that copy are copied: `for n in &numbers` gives numbers. Text nothing
        // has decided yet is the `string` it would end up as, which doesn't copy: asked now,
        // it would look like it could.
        let mut copied = false;
        if start == Start::Iter
            && let Ty::Ref { mutable: false, to } = *self.u.shallow_ty(element)
        {
            self.text_as_string(to);
        }
        if start == Start::Iter
            && let Ty::Ref { mutable: false, to } = *self.u.shallow_ty(element)
            && self.is_copy(to)
        {
            element = to;
            copied = true;
        }
        self.records
            .loops
            .insert(stmt, crate::Loop::Iterator { start, copied });
        Some(element)
    }

    /// Whether `def` is the standard library's, which a program can't change.
    pub(super) fn in_std(&self, def: DefId) -> bool {
        som_lang::is_std_module(&self.ast.modules[self.names.def(def).module].name)
    }

    /// Whether struct type `ty` implements `Copy`: with an `impl Copy` whose bounds its type
    /// arguments meet. A type argument not known yet is taken to.
    pub(super) fn implements_copy(&self, ty: TypeId) -> bool {
        let u = &self.u;
        impls::impl_copies(&self.impls, &u.table, ty, &|t| u.shallow(t), &mut |arg| {
            self.is_copy(arg)
        })
    }

    pub(super) fn has_builtin(&self, ty: TypeId, lang: LangTrait) -> bool {
        impls::builtin_operator(self.impls.builtin_view(self.u.shallow_ty(ty)), lang)
    }
}

/// The impl block `def` is: an item of its module.
pub(super) fn impl_block<'a>(ast: &'a som_ast::Ast, def: &som_resolve::ImplDef) -> &'a som_ast::Impl {
    match &ast.modules[def.module].items[def.item] {
        Item::Impl(block) => block,
        _ => unreachable!("an impl block's item is one"),
    }
}

/// The types implementing a trait with given arguments, as far as its implementations tell.
#[derive(serde::Serialize, serde::Deserialize)]
enum Implementers {
    One(TypeId),
    /// None, with a type that would be one, and the bounds it doesn't meet.
    None(Option<(TypeId, Vec<String>)>),
    Many,
}
