//! The second phase: the names in every item's code and types.

use som_ast::{
    BinOp, Const, Expr, Func, Generic, Id, Ident, Impl, Item, Path, Pattern, PatternFields, Stmt,
    ModuleId, Trait, TypeExpr,
};
use som_base::message::code;
use som_base::{Fix, Span, msg};
use std::collections::HashMap;

use crate::error::AttributePlace;
use crate::names::{DefId, DefKind, ImplId};
use crate::{BlockImport, Expect, ResolveError, Resolver};

impl<'a> Resolver<'a> {
    pub(crate) fn resolve_bodies(&mut self) {
        let ast = self.ast;
        self.resolve_aliases();
        self.resolve_supers();
        // Impl blocks, numbered in the order `collect_methods` saw them.
        let from = self.from.unit;
        let mut impls = 0;
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            self.cx.module = m;
            for item in &module.items {
                let index = matches!(item, Item::Impl(_)).then(|| Id::in_unit(from, impls));
                self.resolve_item(item, index);
                impls += index.is_some() as usize;
            }
        }
        self.check_consts();
        self.check_test_calls();
    }

    fn resolve_item(&mut self, item: &'a Item, impl_index: Option<ImplId>) {
        let ast = self.ast;
        match item {
            // An attribute that isn't one, or takes nothing, is said where it's written.
            Item::Func(id)
                if (som_lang::attribute_of_value(&ast.funcs[*id].name.name)).is_some_and(|name| {
                    !(self.find_attribute(name))
                        .is_some_and(|(def, _)| matches!(self.names.def(def).kind, DefKind::Struct(_)))
                }) => {}
            Item::Func(id) => self.resolve_func(*id),
            Item::Extern(block) => block.funcs.iter().for_each(|&id| self.resolve_func(id)),
            Item::Impl(block) => {
                self.resolve_impl(impl_index.expect("an impl block's index"), block);
            }
            Item::Trait(id) => self.resolve_trait(*id),
            Item::Struct(id) => self.resolve_struct(*id),
            Item::Const(id) => {
                self.cx.type_params.clear();
                self.resolve_const(&ast.consts[*id]);
            }
            Item::Alias(_) | Item::Use(_) => {}
        }
    }

    /// The copies of the earlier units' `@for`s over a generic `T` for this unit's structs,
    /// each resolved where its `@for` is written, as it was seen there. What else is in a
    /// copy, the `match`'s own arms or the constructor's own fields, is the earlier unit's,
    /// resolved with it.
    pub(crate) fn resolve_new_copies(&mut self, base: &'a crate::Resolved) {
        let ast = self.ast;
        let from = self.from.unit;
        let new = move |e: Id<Expr>| e.unit() >= from;
        for site in &base.names.sites {
            let outer = std::mem::replace(&mut self.cx, crate::Context::at(site));
            // Every copy is the same text: what's wrong was said when the unit was resolved.
            let errors = self.errors.len();
            match site.of {
                crate::SiteOf::Stmts(stmt) => {
                    for &(_, copy) in ast.per_type[&stmt].arms.iter().filter(|(_, c)| new(*c)) {
                        self.resolve_expr(copy);
                    }
                }
                crate::SiteOf::Fields(expr) => {
                    for &(s, copy) in (ast.per_type_constructs[&expr].arms.iter())
                        .filter(|(_, c)| new(*c))
                    {
                        let def = self.names.strukt(s);
                        self.names.set_expr(copy, def);
                        let Expr::Construct { fields, .. } = &ast.exprs[copy] else {
                            continue;
                        };
                        for &(_, value) in fields.iter().filter(|(_, v)| new(*v)) {
                            self.resolve_expr(value);
                        }
                    }
                }
                crate::SiteOf::Arms(expr) => {
                    for &(_, copy) in (ast.per_type_matches[&expr].arms.iter())
                        .filter(|(_, c)| new(*c))
                    {
                        let Expr::Match { arms, .. } = &ast.exprs[copy] else {
                            continue;
                        };
                        for arm in arms.iter().filter(|arm| new(arm.body)) {
                            self.in_scope(|r| {
                                r.resolve_pattern(arm.pattern);
                                r.resolve_expr(arm.body);
                            });
                        }
                    }
                }
            }
            self.errors.truncate(errors);
            self.cx = outer;
        }
    }

    /// Nothing names a `@test`: the test runner is what calls it.
    fn check_test_calls(&mut self) {
        let ast = self.ast;
        let from = self.from.unit;
        for (id, _) in ast.exprs.iter().filter(|(id, _)| id.unit() >= from) {
            let Some(def) = self.names.expr(id) else {
                continue;
            };
            let DefKind::Func(f) = self.names.def(def).kind else {
                continue;
            };
            let func = &ast.funcs[f];
            if func.test {
                self.errors.push(ResolveError::TestCalled {
                    name: func.name.name.to_string(),
                    span: ast.exprs.span(id).clone(),
                    defined_at: func.name.span.clone(),
                });
            }
        }
    }

    /// Its fields can be written in terms of its type parameters.
    fn resolve_struct(&mut self, id: Id<som_ast::Struct>) {
        let strukt = &self.ast.structs[id];
        self.cx.type_params.clear();
        for (index, param) in strukt.generics.iter().enumerate() {
            let kind = DefKind::StructParam {
                strukt: id,
                index,
                value: param.ty.is_some(),
            };
            let def = self.define(&param.name, kind);
            if let Some(ty) = param.ty {
                self.names.set_value_type(def, ty);
            }
            self.names.push_struct_param(id, def);
            self.cx.type_params.push((&param.name.name, def));
        }
        let defs = self.names.struct_params(id).to_vec();
        self.resolve_generics(&strukt.generics, &defs);
        for field in strukt.fields.iter().chain(strukt.payload()) {
            self.resolve_type(field.ty);
        }
        self.cx.type_params.clear();
        let place = match strukt.is_enum() {
            true => AttributePlace::Enum,
            false => AttributePlace::Struct,
        };
        for attribute in &strukt.attributes {
            if let Some(def) = self.resolve_attribute(&attribute.name, Some((attribute, place))) {
                self.names.push_attribute(id, def);
            }
        }
        for attribute in strukt.fields.iter().flat_map(|f| &f.attributes) {
            if let Some(def) = self.resolve_attribute(&attribute.name, Some((attribute, AttributePlace::Field))) {
                self.names.push_field_attribute(id, def);
            }
        }
    }

    /// A constant outside a function: its type and its value.
    fn resolve_const(&mut self, c: &'a Const) {
        if let Some(ty) = c.ty {
            self.resolve_type(ty);
        }
        self.in_scope(|r| r.resolve_expr(c.value));
    }

    /// A constant inside a function: its value is worked out while compiling, so it can't
    /// name what's only there when the function runs.
    fn define_local_const(&mut self, c: Id<Const>) -> DefId {
        let constant = &self.ast.consts[c];
        let outer = self.cx.const_depth.replace(self.cx.scopes.len());
        self.resolve_expr(constant.value);
        self.cx.const_depth = outer;
        let def = self.define(&constant.name, DefKind::Const(c));
        self.names.set_const(c, def);
        def
    }

    /// What each type alias stands for, before any code, which can name a struct through one:
    /// `Vector3::zero()`.
    fn resolve_aliases(&mut self) {
        let ast = self.ast;
        // In the order `collect_items` saw them.
        let from = self.from.unit;
        let own: Vec<DefId> = (self.names.aliases().iter()).filter(|d| d.unit() >= from).copied().collect();
        let mut alias_index = 0;
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            self.cx.module = m;
            for item in &module.items {
                let Item::Alias(alias) = item else {
                    continue;
                };
                let def = own[alias_index];
                alias_index += 1;
                let params = self.names.alias_params(def).to_vec();
                self.cx.type_params.clear();
                for (g, &param) in alias.generics.iter().zip(&params) {
                    self.cx.type_params.push((&g.name.name, param));
                }
                self.resolve_generics(&alias.generics, &params);
                self.resolve_type(alias.ty);
                self.cx.type_params.clear();
            }
        }
    }

    /// An impl block's target, trait and associated types, in terms of its parameters; then
    /// its members, which can name `Self` and the associated types.
    fn resolve_impl(&mut self, index: ImplId, block: &'a Impl) {
        let params = self.names.impls[index].params.clone();
        self.cx.type_params = (block.generics.iter().zip(&params))
            .map(|(g, &def)| (&*g.name.name, def))
            .collect();
        self.resolve_generics(&block.generics, &params);
        let written = (block.target_args.iter())
            .chain(&block.target_ty)
            .chain(block.trait_.iter().flat_map(|(_, args)| args))
            .chain(block.types.iter().map(|(_, ty)| ty));
        for &ty in written {
            self.resolve_type(ty);
        }
        self.resolve_member_conditions(block);
        self.cx.type_params.clear();

        let self_type = self.names.define(
            som_lang::SELF_TYPE,
            DefKind::SelfType { impl_: index },
            block.target.span(),
            self.cx.module,
        );
        let types = self.names.impls[index].types.clone();
        self.cx.block_types = std::iter::once((som_lang::SELF_TYPE, self_type))
            .chain((block.types.iter().zip(types)).map(|((n, _), d)| (&*n.name, d)))
            .collect();
        let outer = std::mem::replace(&mut self.cx.owner, self.names.impls[index].owner);
        self.resolve_impl_members(block);
        self.cx.owner = outer;
        self.cx.block_types.clear();
    }

    /// `@if N >= 3 { … }` among the members: in terms of the block's parameters, once for
    /// all the members in it.
    fn resolve_member_conditions(&mut self, block: &Impl) {
        let mut conditions: Vec<Id<Expr>> = Vec::new();
        for &method in &block.methods {
            for &condition in &self.ast.funcs[method].when {
                if !conditions.contains(&condition) {
                    conditions.push(condition);
                }
            }
        }
        let outer = std::mem::replace(&mut self.cx.settled_condition, true);
        for condition in conditions {
            self.resolve_expr(condition);
        }
        self.cx.settled_condition = outer;
    }

    /// Its constants are named as they are inside it, `PI` as well as `Self::PI`: by each
    /// other, and by its methods, whose own names come first.
    fn resolve_impl_members(&mut self, block: &'a Impl) {
        let consts = (block.consts.iter())
            .map(|&c| (&*self.ast.consts[c].name.name, self.names.const_def(c)))
            .collect();
        self.cx.scopes.push(consts);
        for &c in &block.consts {
            self.resolve_const(&self.ast.consts[c]);
        }
        block.methods.iter().for_each(|&id| self.resolve_func(id));
        self.pop_scope();
    }

    /// Each trait's supertraits, before anything that could name a type through one:
    /// `C::Item` of a `C is IndexMut` is `Index`'s, wherever the two are written.
    fn resolve_supers(&mut self) {
        let ast = self.ast;
        let from = self.from.unit;
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            self.cx.module = m;
            for item in &module.items {
                if let Item::Trait(id) = item {
                    let supers = (ast.traits[*id].supers.iter())
                        .filter_map(|path| self.resolve_path(path, Expect::Trait))
                        .collect();
                    self.names.set_supers(*id, supers);
                }
            }
        }
    }

    /// A trait's methods, which can name its associated types; `Self` is a generic of each.
    fn resolve_trait(&mut self, id: Id<Trait>) {
        let t = &self.ast.traits[id];
        let types = self.names.trait_types(id).to_vec();
        // Its parameters' defaults, `Other = Self`: in terms of `Self` and its parameters.
        let this = Ident {
            name: som_lang::SELF_TYPE.into(),
            span: t.name.span.clone(),
        };
        let params: Vec<DefId> = (std::iter::once(&this).chain(t.generics.iter().map(|g| &g.name)))
            .enumerate()
            .map(|(index, name)| self.define(name, DefKind::TraitParam { trait_: id, index }))
            .collect();
        self.names.set_trait_params(id, params.clone());
        self.cx.type_params = std::iter::once(som_lang::SELF_TYPE)
            .chain(t.generics.iter().map(|g| &*g.name.name))
            .zip(params.iter().copied())
            .collect();
        for g in &t.generics {
            if let Some(default) = g.default {
                self.resolve_type(default);
            }
        }
        self.cx.block_types = (t.types.iter().zip(types))
            .map(|(assoc, def)| (&*assoc.name.name, def))
            .collect();
        // Its aliases, `type Predicate = fn(&Self::Item) -> bool;`: of its own `Self`, which
        // has the trait and those it builds on, so `Self::Item` is the `Item` of those.
        let this = params[0];
        let mut bounds = vec![self.names.trait_def(id)];
        bounds.extend(self.names.supers(id).iter().copied());
        self.names.set_bounds(this, bounds);
        for alias in &t.aliases {
            self.resolve_type(alias.ty);
            let def = self.define(&alias.name, DefKind::Alias { ty: alias.ty });
            self.cx.block_types.push((&alias.name.name, def));
        }
        self.cx.type_params.clear();
        (t.methods.iter().chain(&t.defaults)).for_each(|&m| self.resolve_func(m));
        self.cx.block_types.clear();
    }

    /// Generic parameters `generics`, defined as `defs`: their types, defaults and bounds.
    /// Every bound's trait comes before any bound's arguments, which can name what another
    /// parameter's trait has: `P is Call<&I::Item, bool>`.
    fn resolve_generics(&mut self, generics: &'a [Generic], defs: &[DefId]) {
        let mut given = Vec::new();
        let mut called = Vec::new();
        let mut aliased = Vec::new();
        let mut assoc_given = Vec::new();
        for (generic, &def) in generics.iter().zip(defs) {
            if let Some(signature) = generic.signature {
                called.push((def, signature, generic.from));
            }
            if let Some(ty) = generic.ty {
                if let Some(error) = self.trait_as_type(generic, ty) {
                    self.errors.push(error);
                    continue;
                }
                self.seen_from(generic.from, |r| r.resolve_type(ty));
            }
            if let Some(default) = generic.default {
                self.resolve_type(default);
            }
            let mut traits = Vec::new();
            let mut of_fields = Vec::new();
            for bound in &generic.bounds {
                // `P is Predicate`, an alias of a function's type: called that way.
                if let Some(signature) = self.seen_from(bound.from, |r| r.signature_alias(bound)) {
                    match bound.args.is_empty() {
                        true => aliased.push((def, signature)),
                        false => called.push((def, signature, bound.from)),
                    }
                    continue;
                }
                let Some(trait_) = self.seen_from(bound.from, |r| r.resolve_path(&bound.trait_, Expect::Trait)) else {
                    continue;
                };
                if bound.on != som_ast::BoundOn::Type {
                    of_fields.push((trait_, bound.on == som_ast::BoundOn::PubFields));
                    continue;
                }
                traits.push(trait_);
                if !bound.args.is_empty() {
                    given.push((def, trait_, bound));
                }
                if !bound.assoc.is_empty() {
                    assoc_given.push((def, trait_, bound));
                }
            }
            if !traits.is_empty() {
                self.names.set_bounds(def, traits);
            }
            if !of_fields.is_empty() {
                self.names.set_field_bounds(def, of_fields);
            }
        }
        for (def, trait_, bound) in given {
            self.seen_from(bound.from, |r| bound.args.iter().for_each(|&arg| r.resolve_type(arg)));
            self.names.set_bound_args(def, trait_, bound.args.clone());
        }
        for (def, trait_, bound) in assoc_given {
            let DefKind::Trait(t) = self.names.def(trait_).kind else {
                continue;
            };
            let mut found = Vec::new();
            for (name, ty) in &bound.assoc {
                self.seen_from(bound.from, |r| r.resolve_type(*ty));
                let index = (self.names.trait_types(t).iter())
                    .position(|&d| self.names.def(d).name == name.name);
                match index {
                    Some(index) => found.push((index, *ty)),
                    None => self.errors.push(ResolveError::UnknownType {
                        name: name.name.to_string(),
                        span: name.span.clone(),
                        help: Some(msg![
                            code(self.names.def(trait_).name.to_string()),
                            " has no associated type ",
                            code(name.name.to_string()),
                        ]),
                        fixes: Vec::new(),
                    }),
                }
            }
            self.names.set_assoc_bounds(def, trait_, found);
        }
        for (def, signature, from) in called {
            self.seen_from(from, |r| r.resolve_type(signature));
            self.names.set_signature(def, signature);
        }
        // Already resolved where the alias is: in a trait, of its own `Self`.
        for (def, signature) in aliased {
            self.names.set_signature(def, signature);
        }
    }

    /// `T: Hash`: a trait where the type of a value goes, which `is` says of a type.
    fn trait_as_type(&self, generic: &Generic, ty: Id<TypeExpr>) -> Option<ResolveError> {
        let TypeExpr::Named { path, .. } = &self.ast.types[ty] else {
            return None;
        };
        let [only] = &path.segments[..] else {
            return None;
        };
        if self.lookup(only, Expect::Type).is_some() {
            return None;
        }
        self.lookup(only, Expect::Trait)?;
        let name = &generic.name;
        let to = Span::from_range(
            name.span.start_offset + name.span.length..only.span.start_offset,
            name.span.source.clone(),
        );
        let written = format!("{} is {}", name.name, only.name);
        Some(ResolveError::UnknownType {
            name: only.name.to_string(),
            span: only.span.clone(),
            help: Some(msg![
                "it's a trait: ",
                code(":"),
                " gives the type of a value, ",
                code("N: usize"),
                ", and ",
                code(som_lang::IS_KEYWORD),
                " what a type is"
            ]),
            fixes: vec![Fix::replace(msg!["change to ", code(written)], to, " is ".to_string())],
        })
    }

    /// `look`, naming what's seen in module `from`, if it's not this one: what a struct says of its parameters,
    /// for an impl of it elsewhere.
    fn seen_from<T>(&mut self, from: Option<ModuleId>, look: impl FnOnce(&mut Self) -> T) -> T {
        let here = self.cx.module;
        self.cx.module = from.unwrap_or(here);
        let found = look(self);
        self.cx.module = here;
        found
    }

    /// For a bound naming an alias of a function's type, `P is Predicate`: that type; given
    /// arguments, `P is Predicate<&T>`, the bound itself read as a type, the alias expanded with
    /// them when lowered.
    fn signature_alias(&self, bound: &som_ast::Bound) -> Option<Id<TypeExpr>> {
        let [name] = &bound.trait_.segments[..] else {
            return None;
        };
        let def = self.lookup(name, Expect::Type)?;
        let DefKind::Alias { ty } = self.names.def(def).kind else {
            return None;
        };
        if !matches!(self.ast.types[ty], TypeExpr::Fn { .. }) {
            return None;
        }
        match bound.args.is_empty() {
            true => Some(ty),
            false => bound.as_type,
        }
    }

    fn resolve_func(&mut self, id: Id<Func>) {
        let func = &self.ast.funcs[id];

        self.cx.type_params.clear();
        for (index, param) in func.generics.iter().enumerate() {
            let kind = DefKind::TypeParam {
                func: id,
                index,
                value: param.ty.is_some(),
            };
            let def = self.define(&param.name, kind);
            self.names.push_type_param(id, def);
            self.cx.type_params.push((&param.name.name, def));
        }
        let defs = self.names.type_params(id).to_vec();
        self.resolve_generics(&func.generics, &defs);

        self.cx.scopes.push(HashMap::new());
        for (index, param) in func.params.iter().enumerate() {
            if let Some(ty) = param.ty {
                self.resolve_type(ty);
            }
            let def = self.define(&param.name, DefKind::Param { func: id, index });
            self.names.push_param(id, def);
            self.bind(&param.name, def);
        }
        if let Some(ty) = func.returns {
            self.resolve_type(ty);
        }
        for clause in &func.requires {
            self.resolve_expr(clause.condition);
        }
        // `@contract result < .capacity`: `result` is what it gives.
        if !func.ensures.is_empty() {
            let ident = Ident {
                name: som_lang::RESULT.into(),
                span: func.name.span.clone(),
            };
            let result = self.define(&ident, DefKind::Result(id));
            self.names.set_result(id, result);
            self.in_scope(|r| {
                (r.cx.scopes.last_mut())
                    .expect("inside a scope")
                    .insert(som_lang::RESULT, result);
                for clause in &func.ensures {
                    r.resolve_expr(clause.condition);
                }
            });
        }
        // `@contract kernel(i) => i < items.len`: `i` is what `kernel` is called with.
        for fact in &func.calls {
            let param = func.params.iter().position(|p| p.name.name == fact.callee.name);
            if param.is_none() {
                self.errors.push(ResolveError::UnboundVariable {
                    name: fact.callee.name.to_string(),
                    span: fact.callee.span.clone(),
                    help: Some(msg![
                        "a call's ",
                        code("@contract"),
                        " is said of a parameter of the function"
                    ]),
                    fixes: Vec::new(),
                });
            }
            self.in_scope(|r| {
                let mut defs = Vec::new();
                for (index, name) in fact.params.iter().enumerate() {
                    let def = r.define(name, DefKind::CalledWith { func: id, index });
                    r.bind(name, def);
                    defs.push(def);
                }
                r.names.push_call_fact(id, param, defs);
                r.resolve_expr(fact.fact.condition);
            });
        }
        for effect in &func.effects {
            if let som_ast::EffectChange::SetTo(value) | som_ast::EffectChange::AddBy(value) =
                effect.change
            {
                self.resolve_expr(value);
            }
        }
        if let Some(body) = func.body {
            self.cx.in_builtin = self.names.builtin(self.names.func(id)).is_some();
            self.resolve_expr(body);
            self.cx.in_builtin = false;
        }
        self.pop_scope();
    }

    fn resolve_stmts(&mut self, stmts: &[Id<Stmt>]) {
        self.in_scope(|r| stmts.iter().for_each(|&s| r.resolve_stmt(s)));
    }

    fn resolve_stmt(&mut self, id: Id<Stmt>) {
        match &self.ast.stmts[id] {
            // A module only the rest of the block sees. One that doesn't exist was reported
            // when modules were loaded.
            Stmt::Use(u) => {
                if let Some(&module) = self.modules.by_name.get(u.path.to_string().as_str()) {
                    let alias = u.alias.as_ref().map(|a| a.name.clone());
                    let (depth, all) = (self.cx.scopes.len(), u.all.is_some());
                    self.cx.block_imports.push(BlockImport { depth, module, alias, all });
                }
            }
            Stmt::Const(c) => {
                if let Some(ty) = self.ast.consts[*c].ty {
                    self.resolve_type(ty);
                }
                let def = self.define_local_const(*c);
                self.bind(&self.ast.consts[*c].name, def);
            }
            Stmt::Let {
                name, ty, value, ..
            } => {
                // The value can't see the binding it initialises.
                self.resolve_expr(*value);
                if let Some(ty) = ty {
                    self.resolve_type(*ty);
                }
                let def = self.define(name, DefKind::Local(id));
                self.names.set_let(id, def);
                self.bind(name, def);
            }
            // `@for f in T`, over a generic type: each struct's copy, where it's written.
            Stmt::Expr(_) if let Some(per_type) = self.ast.per_type.get(&id) => {
                self.resolve_copies(crate::SiteOf::Stmts(id), &per_type.arms);
            }
            Stmt::Expr(expr) => self.resolve_expr(*expr),
            Stmt::Loop { body } => self.resolve_stmts(body),
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.resolve_expr(*value);
                }
            }
            Stmt::Break(target) | Stmt::Continue(target) => {
                let keyword = match self.ast.stmts[id] {
                    Stmt::Break(_) => "break",
                    _ => "continue",
                };
                if let Some(name) = target {
                    self.resolve_loop_target(id, keyword, name);
                }
            }
            Stmt::For {
                name,
                iterable,
                body,
                ..
            } => self.resolve_for(id, name, *iterable, body),
            Stmt::While { condition, body } => {
                self.resolve_expr(*condition);
                self.resolve_stmts(body);
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let settled = self.ast.settled.contains(&id);
                let outer = std::mem::replace(&mut self.cx.settled_condition, settled);
                self.resolve_expr(*condition);
                self.cx.settled_condition = outer;
                let taken = self.ast.decided.get(&id).copied();
                if taken != Some(false) {
                    self.resolve_stmts(then);
                }
                if let Some(otherwise) = otherwise
                    && taken != Some(true)
                {
                    self.resolve_stmts(otherwise);
                }
            }
        }
    }

    /// The copies made for each type of a generic one are the same text: what's wrong is
    /// said for the first. What's seen here is kept, for a unit loaded later to resolve the
    /// copies for its own structs ([`Resolver::resolve_new_copies`]).
    fn resolve_copies(&mut self, of: crate::SiteOf, copies: &[(Id<som_ast::Struct>, Id<Expr>)]) {
        self.names.sites.push(self.cx.site(of));
        for (k, &(_, copy)) in copies.iter().enumerate() {
            let before = self.errors.len();
            self.resolve_expr(copy);
            if k > 0 {
                self.errors.truncate(before);
            }
        }
    }

    /// The loop's name is only bound in its body.
    fn resolve_for(
        &mut self,
        id: Id<Stmt>,
        name: &'a Ident,
        iterable: Id<Expr>,
        body: &[Id<Stmt>],
    ) {
        self.resolve_expr(iterable);
        let def = self.define(name, DefKind::Local(id));
        self.names.set_let(id, def);
        self.in_scope(|r| {
            r.bind(name, def);
            r.resolve_stmts(body);
        });
    }

    /// The `x` in `break x;` or `continue x;`: a variable in scope, which has to be an
    /// enclosing `for` loop's. An inner loop with the same name hides an outer one, as it does
    /// for reading it.
    fn resolve_loop_target(&mut self, stmt: Id<Stmt>, keyword: &'static str, name: &Ident) {
        let Some(def) = self.lookup(name, Expect::Value) else {
            self.errors.push(ResolveError::UnboundVariable {
                name: name.name.to_string(),
                span: name.span.clone(),
                help: None,
                fixes: Vec::new(),
            });
            return;
        };
        let defined = self.names.def(def);
        match defined.kind {
            DefKind::Local(loop_stmt) if matches!(self.ast.stmts[loop_stmt], Stmt::For { .. }) => {
                self.names.set_loop_target(stmt, def);
            }
            _ => self.errors.push(ResolveError::NotALoop {
                keyword,
                name: name.name.to_string(),
                span: name.span.clone(),
                defined_at: defined.span.clone(),
            }),
        }
    }

    pub(crate) fn resolve_expr(&mut self, id: Id<Expr>) {
        match &self.ast.exprs[id] {
            Expr::Raise(message) | Expr::Propagate(message) => {
                self.resolve_expr(*message)
            }
            Expr::InPlace(c) => {
                self.define_local_const(*c);
            }
            Expr::Builtin => {
                if !self.cx.in_builtin {
                    let span = self.ast.exprs.span(id).clone();
                    self.errors.push(ResolveError::NotBuiltin { span });
                }
            }
            Expr::Hole
            | Expr::Impossible
            | Expr::Int(_)
            | Expr::Char(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::Str(_)
            | Expr::None => {}
            Expr::Type(ty) => self.resolve_type(*ty),
            Expr::Binary {
                op: BinOp::Equals | BinOp::NotEquals,
                lhs,
                rhs,
            } if self.cx.settled_condition => self.resolve_type_comparison(*lhs, *rhs),
            // `usize::MAX`: an integer type's limit, which isn't defined anywhere.
            Expr::Var(path) if path.int_limit().is_some() => {}
            Expr::Var(path) => {
                self.bind_expr(id, path, Expect::Value);
                // `call<T>`: a generic function's type arguments, written where it is named.
                let written = self.ast.value_type_args.get(&id).cloned().unwrap_or_default();
                written.iter().for_each(|&ty| self.resolve_type(ty));
            }
            // Visible from here to the end of the block, like a `let` before the call.
            Expr::Out(name) => {
                let def = self.define(name, DefKind::Out(id));
                self.names.set_expr(id, def);
                self.bind(name, def);
            }
            Expr::Binary { lhs, rhs, .. }
            | Expr::Fallback {
                optional: lhs,
                fallback: rhs,
            }
            | Expr::Assign {
                target: lhs,
                value: rhs,
            }
            | Expr::Index {
                object: lhs,
                index: rhs,
            } => {
                self.resolve_expr(*lhs);
                self.resolve_expr(*rhs);
            }
            Expr::Not(inner)
            | Expr::Each(inner)
            | Expr::Neg(inner)
            | Expr::BitNot(inner)
            | Expr::Deref(inner)
            | Expr::Borrow { expr: inner, .. }
            | Expr::Field { object: inner, .. } => self.resolve_expr(*inner),
            Expr::ArrayRepeat { value, count } => {
                self.resolve_expr(*value);
                self.resolve_type(*count);
            }
            Expr::Array(items) => items.iter().for_each(|&item| self.resolve_expr(item)),
            Expr::Interpolated(parts) => {
                for part in parts {
                    if let som_ast::Part::Value(value) = part {
                        self.resolve_expr(*value);
                    }
                }
            }
            Expr::Range { start, end, .. } => {
                start.iter().chain(end).for_each(|&e| self.resolve_expr(e));
            }
            Expr::Cast { value, ty } | Expr::TryCast { value, ty } => {
                self.resolve_expr(*value);
                self.resolve_type(*ty);
            }
            Expr::Call {
                callee,
                owner_args,
                type_args,
                args,
            } => {
                if let Some((param, method)) = self.param_method(callee) {
                    self.names.set_expr(id, method);
                    self.names.set_called_through(id, param);
                    (owner_args.iter().chain(type_args)).for_each(|&t| self.resolve_type(t));
                } else if !self.foreign_call(id, callee, args) {
                    // `test(x)`, `test` a variable holding a function: called through it.
                    let local = match &callee.segments[..] {
                        [name] => self.local(&name.name),
                        _ => None,
                    };
                    let expect = if local.is_some() {
                        Expect::Value
                    } else {
                        Expect::Func
                    };
                    self.bind_expr(id, callee, expect);
                    (owner_args.iter().chain(type_args)).for_each(|&t| self.resolve_type(t));
                }
                args.iter().for_each(|&a| self.resolve_expr(a));
            }
            Expr::CallValue { callee, args } => {
                self.resolve_expr(*callee);
                args.iter().for_each(|&a| self.resolve_expr(a));
            }
            Expr::Closure { params, body } => self.resolve_closure(id, params, *body),
            // The method itself depends on the receiver's type, so the type checker finds it.
            Expr::MethodCall {
                receiver,
                method,
                args,
            } => {
                if !self.foreign_print(*receiver, method) {
                    self.resolve_expr(*receiver);
                }
                let written = self.ast.method_type_args.get(&id).cloned().unwrap_or_default();
                written.iter().for_each(|&ty| self.resolve_type(ty));
                args.iter().for_each(|&a| self.resolve_expr(a));
            }
            // `T { @for f in T { … } }` over a generic `T`: each struct's copy.
            Expr::Construct { args, .. }
                if let Some(per_type) = self.ast.per_type_constructs.get(&id) =>
            {
                args.iter().for_each(|&arg| self.resolve_type(arg));
                self.resolve_copies(crate::SiteOf::Fields(id), &per_type.arms);
            }
            // A copy of one: the struct it's written for, whatever its name says here.
            Expr::Construct {
                args, fields, base, ..
            } if let Some(&s) = self.ast.constructs_of.get(&id) => {
                let def = self.names.strukt(s);
                self.names.set_expr(id, def);
                args.iter().for_each(|&arg| self.resolve_type(arg));
                fields
                    .iter()
                    .for_each(|(_, value)| self.resolve_expr(*value));
                base.iter().for_each(|&base| self.resolve_expr(base));
            }
            Expr::Construct {
                ty,
                args,
                fields,
                base,
            } => {
                // `f(x: 1)`: a function, given its arguments by name as only a variant is.
                let func = match self.ast.named_calls.contains(&id) {
                    true if ty.segments.len() == 1 => self.lookup(ty.name(), Expect::Func),
                    true => self.lookup_qualified(ty, Expect::Func),
                    false => None,
                };
                if let Some(func) = func
                    && let DefKind::Func(_) = self.names.def(func).kind
                {
                    self.errors.push(ResolveError::NamedArguments {
                        name: ty.to_string(),
                        span: self.ast.exprs.span(id).clone(),
                    });
                } else {
                    self.bind_expr(id, ty, Expect::Struct);
                }
                args.iter().for_each(|&arg| self.resolve_type(arg));
                fields
                    .iter()
                    .for_each(|(_, value)| self.resolve_expr(*value));
                base.iter().for_each(|&base| self.resolve_expr(base));
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.resolve_expr(*condition);
                self.resolve_expr(*then);
                self.resolve_expr(*otherwise);
            }
            Expr::Block { stmts, value } => self.in_scope(|r| {
                stmts.iter().for_each(|&s| r.resolve_stmt(s));
                if let Some(value) = value {
                    r.resolve_expr(*value);
                }
            }),
            // `@for (i, k) in T` among its arms, over a generic enum: each enum's copy.
            Expr::Match { scrutinee, .. }
                if let Some(per_type) = self.ast.per_type_matches.get(&id) =>
            {
                self.resolve_expr(*scrutinee);
                self.resolve_copies(crate::SiteOf::Arms(id), &per_type.arms);
            }
            // `else e => …`: `e` is only seen in what comes after the `=>`.
            Expr::Recover {
                failable,
                error,
                body,
            } => {
                self.resolve_expr(*failable);
                self.in_scope(|r| {
                    r.resolve_pattern(*error);
                    r.resolve_expr(*body);
                });
            }
            // What an arm's pattern binds is only seen in that arm.
            Expr::Match { scrutinee, arms } => {
                self.resolve_expr(*scrutinee);
                for arm in arms {
                    self.in_scope(|r| {
                        r.resolve_pattern(arm.pattern);
                        r.resolve_expr(arm.body);
                    });
                }
            }
        }
    }

    /// `@if T == Point`: a type compared with another, where nothing else is named so.
    fn resolve_type_comparison(&mut self, lhs: Id<Expr>, rhs: Id<Expr>) {
        for operand in [lhs, rhs] {
            if let Expr::Var(path) = &self.ast.exprs[operand]
                && let [only] = &path.segments[..]
                && self.lookup(only, Expect::Value).is_none()
                && let Some(def) = self.lookup(only, Expect::Type)
            {
                self.names.set_expr(operand, def);
            } else {
                self.resolve_expr(operand);
            }
        }
    }

    fn resolve_pattern(&mut self, id: Id<Pattern>) {
        match &self.ast.patterns[id] {
            Pattern::Wildcard
            | Pattern::Int(_)
            | Pattern::Bool(_)
            | Pattern::Str(_)
            | Pattern::None => {}
            // `Empty`, if some enum in scope has a variant of that name: the type matched
            // decides whose.
            Pattern::Binding { name, mutable } => {
                if !*mutable && self.is_variant_name(&name.name) {
                    self.note_variant_import(&name.name);
                    return;
                }
                let def = self.define(name, DefKind::Binding(id));
                self.names.set_pattern(id, def);
                self.bind(name, def);
            }
            Pattern::Either(each) => each.iter().for_each(|&p| self.resolve_pattern(p)),
            // `fail NotFound { path }`: a struct's name, as nothing matched says whose it is.
            Pattern::Failed(inner) => {
                if let Pattern::Variant { path, .. } = &self.ast.patterns[*inner]
                    && path.segments.len() == 1
                    && let Some(def) = self.resolve_path(path, Expect::Type)
                {
                    self.names.set_pattern(*inner, def);
                }
                // What failed has no one type to find a bare variant from: its path is kept.
                let noted = self.names.qualifiers.len();
                self.resolve_pattern(*inner);
                if let Pattern::Variant { path, .. } = &self.ast.patterns[*inner]
                    && path.segments.len() > 1
                {
                    let start = path.span().start_offset;
                    (self.names.qualifiers[noted..].iter_mut())
                        .filter(|(span, _)| span.start_offset == start)
                        .for_each(|(_, needless)| *needless = false);
                }
            }
            Pattern::Variant { path, fields } => {
                let named = matches!(fields, PatternFields::Named { .. });
                let a_struct = |r: &Self, def: DefId| matches!(r.names.def(def).kind, DefKind::Struct(s) if !r.ast.structs[s].is_enum());
                // `geo::Point { x, y }`: a struct's fields, named through its module.
                if named
                    && path.segments.len() > 1
                    && let Some(def) = self.lookup_qualified(path, Expect::Type)
                    && a_struct(self, def)
                {
                    self.resolve_path(path, Expect::Type);
                    self.names.set_pattern(id, def);
                }
                // `Shape::Circle(r)`; a bare `Circle(r)` is found from the type matched.
                else if path.segments.len() > 1
                    && let Some(def) = self.resolve_path(path, Expect::Value)
                {
                    self.names.set_pattern(id, def);
                    // `io::LIMIT` as `LIMIT` alone would be a variable.
                    if !matches!(self.names.def(def).kind, DefKind::Variant { .. }) {
                        let start = path.span().start_offset;
                        self.names.module_qualifiers.retain(|(span, _)| {
                            span.start_offset != start || span.source.identifier() != path.span().source.identifier()
                        });
                    }
                    // `Circle(r)` alone is found from the type matched; `Circle { r }` alone
                    // is a struct of that name, if there is one.
                    let a_struct_too = named
                        && (self.lookup(path.name(), Expect::Type))
                            .is_some_and(|d| a_struct(self, d));
                    self.note_qualifier(id.unit(), path, def, !a_struct_too);
                }
                if let [only] = &path.segments[..]
                    && self.names.pattern(id).is_none()
                {
                    self.note_variant_import(&only.name);
                }
                // `Point { x, y }`: a struct's fields, if a struct in scope has that name.
                if let [only] = &path.segments[..]
                    && named
                    && self.names.pattern(id).is_none()
                    && let Some(def) = self.lookup(only, Expect::Type)
                    && a_struct(self, def)
                {
                    self.names.set_pattern(id, def);
                }
                match fields {
                    PatternFields::Unit => {}
                    PatternFields::Tuple(fields) => {
                        fields.iter().for_each(|&f| self.resolve_pattern(f));
                    }
                    PatternFields::Named { fields, .. } => {
                        fields.iter().for_each(|&(_, f)| self.resolve_pattern(f));
                    }
                }
            }
        }
    }

    /// `n => *n > limit`: a scope of its own for its parameters, and what it reads of the
    /// variables around it noted as its captures.
    fn resolve_closure(&mut self, id: Id<Expr>, params: &'a [som_ast::Param], body: Id<Expr>) {
        let span = self.ast.exprs.span(id).clone();
        let module = self.cx.module;
        let def = self
            .names
            .define("closure", DefKind::Closure(id), span, module);
        let depth = self.cx.scopes.len();
        self.cx.closures.push((id, depth));
        self.in_scope(|r| {
            let mut defs = Vec::new();
            for (index, param) in params.iter().enumerate() {
                if let Some(ty) = param.ty {
                    r.resolve_type(ty);
                }
                let kind = DefKind::ClosureParam { closure: id, index };
                let param_def = r.define(&param.name, kind);
                r.bind(&param.name, param_def);
                defs.push(param_def);
            }
            r.names.set_closure(id, def, defs);
            r.resolve_expr(body);
        });
        self.cx.closures.pop();
    }

    /// `def`, read here: a capture of each anonymous function being resolved that it's from
    /// outside of.
    fn note_capture(&mut self, def: DefId) {
        if self.cx.closures.is_empty() || !self.names.def(def).kind.is_variable() {
            return;
        }
        let Some(at) = (self.cx.scopes.iter()).rposition(|scope| scope.values().any(|&d| d == def))
        else {
            return;
        };
        for &(closure, depth) in &self.cx.closures {
            if at < depth {
                self.names.add_capture(closure, def);
            }
        }
    }

    /// `O::default`, `O` a type parameter: the method of that name its bounds, or the traits
    /// they require, declare.
    fn param_method(&self, callee: &Path) -> Option<(DefId, DefId)> {
        let [param, name] = &callee.segments[..] else {
            return None;
        };
        let param = self.lookup(param, Expect::Type)?;
        if !matches!(
            self.names.def(param).kind,
            DefKind::TypeParam { .. }
                | DefKind::ImplParam { .. }
                | DefKind::StructParam { .. }
                | DefKind::TraitParam { .. }
        ) {
            return None;
        }
        let mut traits = self.names.bounds(param).to_vec();
        let mut seen = Vec::new();
        while let Some(t) = traits.pop() {
            let DefKind::Trait(id) = self.names.def(t).kind else {
                continue;
            };
            if seen.contains(&t) {
                continue;
            }
            seen.push(t);
            let found = (self.ast.traits[id].methods.iter())
                .find(|&&m| self.ast.funcs[m].name.name == name.name);
            if let Some(&m) = found {
                return Some((param, self.names.func(m)));
            }
            traits.extend(self.names.supers(id));
        }
        None
    }

    fn bind_expr(&mut self, id: Id<Expr>, path: &Path, expect: Expect) {
        self.through_alias.set(None);
        // `Arm`, where several enums have one: the type expected there says whose.
        if let Some(variants) = self.ambiguous_variants(path, expect) {
            self.note_variant_import(&path.name().name);
            self.names.set_ambiguous_variants(id, variants);
            return;
        }
        let Some(def) = self.resolve_path(path, expect) else {
            return;
        };
        if matches!(expect, Expect::Value | Expect::Func) && self.through_alias.get().is_none() {
            let bare = (self.lookup(path.name(), expect))
                .or_else(|| self.only_variant(&path.name().name));
            self.note_qualifier(id.unit(), path, def, bare == Some(def));
        }
        self.note_capture(def);
        if self.local_outside_const(def) {
            self.errors.push(ResolveError::ConstNotKnown {
                span: self.ast.exprs.span(id).clone(),
            });
        }
        self.names.set_expr(id, def);
        if let Some(alias) = self.through_alias.take() {
            self.names.set_expr_alias(id, alias);
        }
    }

    /// Notes `path`'s qualifier, `Key::` of `Key::W`, if it names a variant in the program's own
    /// code: needless if `W` alone would name the same one. Never `Outcome::`: matching a `T!`,
    /// a bare `Ok(v)` is matched against the `T` it holds.
    fn note_qualifier(&mut self, unit: som_ast::UnitId, path: &Path, def: DefId, needless: bool) {
        let DefKind::Variant { strukt, .. } = self.names.def(def).kind else {
            return;
        };
        if path.segments.len() < 2 || unit != self.ast.unit {
            return;
        }
        let outcome = (self.names.lang_struct(som_lang::LangStruct::Outcome))
            .map(|outcome| &self.names.def(outcome).kind);
        let needless = needless && !matches!(outcome, Some(DefKind::Struct(s)) if *s == strukt);
        let start = path.span();
        let qualifier = som_base::Span::from_range(
            start.start_offset..path.name().span.start_offset,
            start.source.clone(),
        );
        // The `match` an enum's `Cast` is made of names a variant without it being written.
        if qualifier.get_text().trim_end().ends_with("::") {
            self.names.qualifiers.push((qualifier, needless));
        }
    }

    /// Whether `def` is a local from outside the constant being resolved. A generic
    /// parameter, `N`, is known: it's worked out once for each set of arguments the function
    /// is used with.
    fn local_outside_const(&self, def: DefId) -> bool {
        let Some(depth) = self.cx.const_depth else {
            return false;
        };
        let local = self.names.def(def).kind.is_variable();
        local
            && (self.cx.scopes.iter())
                .rposition(|scope| scope.values().any(|&d| d == def))
                .is_some_and(|at| at < depth)
    }

    /// The variant `path` names where a type is written, if it names no type.
    fn variant_arg(&self, path: &Path) -> Option<DefId> {
        let found = match &path.segments[..] {
            [name] => {
                if self.lookup(name, Expect::Type).is_some() {
                    return None;
                }
                // `Open` alone: of the enums in scope, the one variant of that name.
                self.only_variant(&name.name)
            }
            _ => {
                if self.lookup_qualified(path, Expect::Type).is_some() {
                    return None;
                }
                // `io::Write`: of the enums in module `io`, the one variant of that name.
                (self.lookup_qualified(path, Expect::Struct)).or_else(|| self.variant_in_module(path))
            }
        }?;
        matches!(self.names.def(found).kind, DefKind::Variant { .. }).then_some(found)
    }

    /// `io::Write`: the variant of that name of the one enum in the module the path starts
    /// with that has one.
    fn variant_in_module(&self, path: &Path) -> Option<DefId> {
        let (last, modules) = path.segments.split_last()?;
        let module = (self.modules.by_name.get(
            modules.iter().map(|s| &*s.name).collect::<Vec<_>>().join("::").as_str(),
        ))
        .copied()
        .or_else(|| {
            let [only] = modules else { return None };
            self.imported_as(&only.name)
        })?;
        let found: Vec<DefId> = (self.modules.with_reexports(std::iter::once(module)).into_iter())
            .flat_map(|m| self.modules.items[m].values().copied().collect::<Vec<_>>())
            .filter_map(|def| self.names.variant(def, &last.name))
            .collect();
        match found[..] {
            [variant] => Some(variant),
            _ => None,
        }
    }

    /// The generic parameters of what a type names, `def`: a struct's or a type's.
    fn params_of(&self, def: DefId) -> Vec<DefId> {
        match self.names.def(def).kind {
            DefKind::Struct(s) => self.names.struct_params(s).to_vec(),
            _ => self.names.alias_params(def).to_vec(),
        }
    }

    /// The variant `arg` names for `param`, a value of an enum, `S: ColorSpace`: written alone,
    /// `Linear` in `Color<Linear>`, it's that enum's, whatever other enum has one so named. As
    /// a bound, `S: Alpha` of a struct's type parameter, too.
    fn variant_for(&self, param: DefId, arg: Id<TypeExpr>) -> Option<DefId> {
        let TypeExpr::Named { path, args } = &self.ast.types[arg] else {
            return None;
        };
        let [name] = &path.segments[..] else {
            return None;
        };
        if !args.is_empty() || self.lookup(name, Expect::Type).is_some() {
            return None;
        }
        let of_type = (self.names.value_type(param)).and_then(|ty| self.names.ty(ty));
        (of_type.iter().chain(self.names.bounds(param))).find_map(|&owner| self.names.variant(owner, &name.name))
    }

    fn resolve_type(&mut self, id: Id<TypeExpr>) {
        match &self.ast.types[id] {
            // `T::Item`, `Self::Item`: an associated type of a type parameter's trait.
            TypeExpr::Named { path, args }
                if path.segments.len() == 2
                    && let Some(base) = self.lookup(&path.segments[0], Expect::Type)
                    && let Some(assoc) = self.associated(base, &path.segments[1].name) =>
            {
                self.names.set_type(id, assoc);
                if !matches!(self.names.def(assoc).kind, DefKind::ImplType { .. }) {
                    self.names.set_projection_base(id, base);
                }
                args.iter().for_each(|&arg| self.resolve_type(arg));
            }
            // `Open` in `File<Open>`: not a type, but one of an enum's variants, a value.
            TypeExpr::Named { path, args }
                if args.is_empty()
                    && let Some(variant) = self.variant_arg(path) =>
            {
                self.names.set_type(id, variant);
                self.note_import(self.names.def(variant).module);
            }
            // `test::return`, `test::a`, `Window::title`: the type that's written there.
            TypeExpr::Named { path, args }
                if path.segments.len() >= 2
                    && let Some(part) = self.part_of(path) =>
            {
                if let Some(def) = part {
                    self.names.set_type(id, def);
                }
                args.iter().for_each(|&arg| self.resolve_type(arg));
            }
            TypeExpr::Named { path, args } => {
                let def = self.resolve_path(path, Expect::Type);
                if let Some(def) = def {
                    self.names.set_type(id, def);
                }
                let params = def.map(|def| self.params_of(def)).unwrap_or_default();
                for (i, &arg) in args.iter().enumerate() {
                    // The parameter in its place first; else another, as an argument goes to
                    // the parameter it fits: `Color<Linear>` leaves `A` to its default.
                    let found = (params.get(i).into_iter().chain(&params))
                        .find_map(|&param| self.variant_for(param, arg));
                    match found {
                        Some(variant) => {
                            self.names.set_type(arg, variant);
                            self.note_import(self.names.def(variant).module);
                        }
                        None => self.resolve_type(arg),
                    }
                }
            }
            // `@channels(A)`: the function, by its name as a value's.
            TypeExpr::Call { callee, args } => {
                if let Some(def) = self.resolve_path(callee, Expect::Func) {
                    self.names.set_type(id, def);
                }
                args.iter().for_each(|&arg| self.resolve_type(arg));
            }
            TypeExpr::Any { path, args } => {
                if let Some(def) = self.resolve_path(path, Expect::Trait) {
                    self.names.set_type(id, def);
                }
                args.iter().for_each(|&arg| self.resolve_type(arg));
            }
            TypeExpr::Reference { to, .. }
            | TypeExpr::PointerTo(to)
            | TypeExpr::Optional(to)
            | TypeExpr::Elements(to)
            | TypeExpr::Slice { element: to, .. } => self.resolve_type(*to),
            TypeExpr::Array {
                element: lhs,
                len: rhs,
            }
            | TypeExpr::Binary { lhs, rhs, .. } => {
                self.resolve_type(*lhs);
                self.resolve_type(*rhs);
            }
            TypeExpr::Tuple { elements, .. } => elements.iter().for_each(|&e| self.resolve_type(e)),
            TypeExpr::ConstField { object, .. } => self.resolve_type(*object),
            TypeExpr::Fn { params, returns } => {
                params.iter().for_each(|&p| self.resolve_type(p));
                if let Some(returns) = returns {
                    self.resolve_type(*returns);
                }
            }
            TypeExpr::Failable { ok, errors } => {
                self.resolve_type(*ok);
                errors.iter().flatten().for_each(|&e| self.resolve_type(e));
            }
            TypeExpr::Unit
            | TypeExpr::Primitive(_)
            | TypeExpr::Pointer
            | TypeExpr::Infer
            | TypeExpr::Int(_)
            | TypeExpr::Bool(_) => {}
        }
    }

    /// The associated type `name` of what `base` names: of a trait a type parameter has to
    /// implement, or the one an impl block says, for its `Self`.
    fn associated(&self, base: DefId, name: &str) -> Option<DefId> {
        let named =
            |defs: &[DefId]| (defs.iter().copied()).find(|&d| &*self.names.def(d).name == name);
        match self.names.def(base).kind {
            DefKind::SelfType { impl_ } => named(&self.names.impls[impl_].types),
            DefKind::TypeParam { .. }
            | DefKind::StructParam { .. }
            | DefKind::ImplParam { .. }
            | DefKind::TraitParam { .. } => {
                // Its traits', then theirs' supertraits'.
                let mut traits = self.names.bounds(base).to_vec();
                let mut seen = Vec::new();
                while let Some(t) = traits.pop() {
                    let DefKind::Trait(t) = self.names.def(t).kind else {
                        continue;
                    };
                    if seen.contains(&t) {
                        continue;
                    }
                    seen.push(t);
                    if let Some(found) = named(self.names.trait_types(t)) {
                        return Some(found);
                    }
                    traits.extend(self.names.supers(t));
                }
                None
            }
            _ => None,
        }
    }
}
