//! The first phase: every module's items and every impl block's members, defined before any
//! code is resolved, so items can be used before they're written.

use som_ast::{Alias, Func, Id, Ident, Impl, Item, ModuleId, Struct, Trait, TypeExpr};
use som_lang::{BuiltinFunc, LangFunc, LangStruct, LangTrait};
use std::collections::HashSet;

use crate::names::{DefId, DefKind, ImplDef};
use crate::{Expect, ResolveError, Resolver};

impl<'a> Resolver<'a> {
    pub(crate) fn collect_modules(&mut self) {
        let from = self.from.unit;
        for (index, module) in self.ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            self.modules.by_name.insert(module.name.clone(), index);
        }
        // A library imported with `extern` is also its own name, `raylib::init_window`, unless
        // that's the name of a library or a module of the program: they're named first.
        for (index, module) in self.ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            if let Some(plain) = module.name.strip_prefix(som_lang::EXTERN_MODULE_PREFIX) {
                self.modules.by_name.entry(plain.into()).or_insert(index);
            }
        }
        // A library checked as the program, `model/`: its root is unnamed, but its own
        // modules name it as the library, `model::Model`.
        for (index, module) in self.ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            if module.name.is_empty() && !module.unit.is_empty() && *module.unit != *som_ast::STD_UNIT {
                self.modules.by_name.entry(module.unit.clone()).or_insert(index);
            }
        }
        for (index, module) in self.ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            for item in &module.items {
                let Item::Use(u) = item else { continue };
                let Some(&used) = self.modules.by_name.get(&self.ast.module_called(index, &u.path.to_string())) else {
                    continue;
                };
                if !self.modules.imports[index].contains(&used) {
                    self.modules.imports[index].push(used);
                }
                if u.all.is_some() {
                    self.modules.all[index].insert(used);
                }
                if u.public && !self.modules.reexports[index].contains(&used) {
                    self.modules.reexports[index].push(used);
                }
                if let Some(alias) = &u.alias {
                    self.modules.aliases[index].insert(used, alias.name.clone());
                }
            }
        }
    }

    pub(crate) fn collect_items(&mut self) {
        let ast = self.ast;
        let from = self.from.unit;
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            for item in &module.items {
                match item {
                    Item::Func(id) => {
                        // Nothing names a parameter's default.
                        let named = !som_lang::is_default_name(&ast.funcs[*id].name.name);
                        self.define_func(*id, m, named);
                    }
                    // A library's functions belong to its module, wherever they're declared.
                    Item::Extern(block) => {
                        for &id in &block.funcs {
                            self.define_func(id, block.module.unwrap_or(m), true);
                        }
                    }
                    Item::Struct(id) => self.collect_struct(*id, m),
                    Item::Trait(id) => self.collect_trait(*id, m),
                    // Methods aren't visible by name in the module; they're attached in
                    // `collect_methods`.
                    Item::Impl(block) => {
                        for &id in &block.methods {
                            self.define_func(id, m, false);
                        }
                    }
                    Item::Alias(alias) => self.collect_alias(alias, m),
                    Item::Const(id) => self.collect_const(*id, m),
                    Item::Use(_) => {}
                }
            }
        }
        // The language's items are the standard library's, bound when it was resolved.
        if self.from.unit == 0 {
            self.bind_lang_items();
        }
        self.collect_tests();
    }

    fn collect_struct(&mut self, id: Id<Struct>, m: ModuleId) {
        let s = &self.ast.structs[id];
        let def = self.define_at(&s.name, DefKind::Struct(id), m);
        self.names.set_struct(id, def);
        self.add_item(m, &s.name, def);
        for (index, v) in s.variants().iter().enumerate() {
            let kind = DefKind::Variant { strukt: id, index };
            let variant = self.define_at(&v.name, kind, m);
            self.names.push_variant(id, variant);
            self.modules.variant_names[m].insert(v.name.name.clone());
        }
    }

    fn collect_trait(&mut self, id: Id<Trait>, m: ModuleId) {
        let t = &self.ast.traits[id];
        let def = self.define_at(&t.name, DefKind::Trait(id), m);
        let types = (t.types.iter().enumerate())
            .map(|(index, assoc)| {
                self.define_at(&assoc.name, DefKind::AssocType { trait_: id, index }, m)
            })
            .collect();
        self.names.set_trait(id, def, types);
        self.add_item(m, &t.name, def);
        // Its methods are only reached through types implementing it.
        for &method in t.methods.iter().chain(&t.defaults) {
            self.define_func(method, m, false);
        }
    }

    fn collect_alias(&mut self, alias: &'a Alias, m: ModuleId) {
        let kind = match alias.distinct {
            true => DefKind::Distinct { ty: alias.ty },
            false => DefKind::Alias { ty: alias.ty },
        };
        let def = self.define_at(&alias.name, kind, m);
        let params = (alias.generics.iter().enumerate())
            .map(|(index, g)| {
                let value = g.ty.is_some();
                let param = self.define_at(&g.name, DefKind::AliasParam { index, value }, m);
                if let Some(ty) = g.ty {
                    self.names.set_value_type(param, ty);
                }
                param
            })
            .collect();
        self.names.add_alias(def, params);
        self.add_item(m, &alias.name, def);
    }

    fn collect_const(&mut self, id: Id<som_ast::Const>, m: ModuleId) {
        let c = &self.ast.consts[id];
        let def = self.define_at(&c.name, DefKind::Const(id), m);
        self.names.set_const(id, def);
        // `@const assert(…);` is run for what it checks: nothing names it.
        if c.is_named() {
            self.add_item(m, &c.name, def);
        }
    }

    fn bind_lang_items(&mut self) {
        let Some(&root) = self.modules.by_name.get(som_lang::PRELUDE_MODULE) else {
            return;
        };
        // `som` and what it `pub use`s: `pub use som::iter` brings in `Iterator`. Then the
        // rest of the standard library: `som::mem::Rc` is known without a `use`.
        let mut scope = self.modules.with_reexports(std::iter::once(root));
        let rest: Vec<ModuleId> = (self.ast.modules.iter_with_ids())
            .filter(|(m, module)| som_lang::is_std_module(&module.name) && !scope.contains(m))
            .map(|(m, _)| m)
            .collect();
        scope.extend(rest);
        let find = |this: &Self, name: &str, fits: fn(&DefKind) -> bool| {
            (scope.iter())
                .filter_map(|&m| this.modules.items[m].get(name).copied())
                .find(|&def| fits(&this.names.def(def).kind))
        };
        for &lang in LangTrait::ALL {
            if let Some(def) = find(self, lang.name(), |k| matches!(k, DefKind::Trait(_))) {
                self.names.set_lang(lang, def);
            }
        }
        for &lang in LangStruct::ALL {
            if let Some(def) = find(self, lang.name(), |k| matches!(k, DefKind::Struct(_))) {
                self.names.set_lang_struct(lang, def);
            }
        }
        for &lang in LangFunc::ALL {
            if let Some(def) = find(self, lang.name(), |k| matches!(k, DefKind::Func(_))) {
                self.names.set_lang_func(lang, def);
            }
        }
    }

    /// The `@test` functions. A test is a function of its own: the runner calls it, nothing
    /// else does.
    fn collect_tests(&mut self) {
        let ast = self.ast;
        let methods: HashSet<Id<Func>> = (ast.modules.iter())
            .flat_map(|module| &module.items)
            .filter_map(|item| match item {
                Item::Impl(block) => Some(block.methods.iter().copied()),
                _ => None,
            })
            .flatten()
            .collect();
        let mut tests = self.names.tests().to_vec();
        let from = self.from.unit;
        for (id, func) in (ast.funcs.iter()).filter(|(id, func)| id.unit() >= from && func.test) {
            match methods.contains(&id) || func.in_trait {
                true => self.errors.push(ResolveError::TestIsMethod {
                    span: func.name.span.clone(),
                }),
                false => tests.push(id),
            }
        }
        self.names.set_tests(tests);
    }

    fn define_func(&mut self, id: Id<Func>, module: ModuleId, visible: bool) {
        let func = &self.ast.funcs[id];
        let is_extern = func.body.is_none();

        // Declaring the same extern function twice is fine: both name the same symbol.
        if visible
            && is_extern
            && let Some(&existing) = self.modules.items[module].get(&*func.name.name)
            && let DefKind::Func(other) = self.names.def(existing).kind
            && self.ast.funcs[other].body.is_none()
        {
            self.names.set_func(id, existing);
            return;
        }

        let def = self.define_at(&func.name, DefKind::Func(id), module);
        self.names.set_func(id, def);
        if visible {
            self.note_builtin(module, None, &func.name, def);
            self.add_item(module, &func.name, def);
        }
    }

    /// If `def`, called `name` in `module` or on its type `owner`, is one the compiler makes, which.
    fn note_builtin(&mut self, module: ModuleId, owner: Option<DefId>, name: &Ident, def: DefId) {
        let module = &self.ast.modules[module].name;
        if !som_lang::is_std_module(module) {
            return;
        }
        let path = match owner {
            Some(owner) => format!("{module}::{}::{}", self.names.def(owner).name, name.name),
            None => format!("{module}::{}", name.name),
        };
        if let Some(builtin) = BuiltinFunc::from_name(&path) {
            self.names.set_builtin(def, builtin);
        }
    }

    fn add_item(&mut self, module: ModuleId, name: &'a Ident, def: DefId) {
        let Some(&previous) = self.modules.items[module].get(&*name.name) else {
            self.modules.items[module].insert(name.name.clone(), def);
            return;
        };
        // Functions can share a name: a call picks the one whose types fit.
        if matches!(self.names.def(previous).kind, DefKind::Func(_))
            && matches!(self.names.def(def).kind, DefKind::Func(_))
        {
            self.names.add_overload(previous, def);
            return;
        }
        self.duplicate(name, previous);
    }

    pub(crate) fn collect_methods(&mut self) {
        let ast = self.ast;
        let from = self.from.unit;
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from) {
            self.cx.module = m;
            for (i, item) in module.items.iter().enumerate() {
                if let Item::Impl(block) = item {
                    self.collect_impl(block, i);
                }
            }
        }
    }

    /// Impl block `block`, item `item` of the module being collected.
    fn collect_impl(&mut self, block: &'a Impl, item: usize) {
        let index = self.names.impls.next_id();
        // `for C`, one of its own parameters: for whatever meets its bounds.
        let blanket_at = (block.trait_.is_some() && block.target_ty.is_none())
            .then(|| match &block.target.segments[..] {
                [only] if block.target_args.is_empty() => {
                    (block.generics.iter()).position(|g| g.name.name == only.name)
                }
                _ => None,
            })
            .flatten();
        let owner = match blanket_at {
            Some(_) => None,
            None => self.impl_owner(block),
        };
        let trait_ =
            (block.trait_.as_ref()).and_then(|(path, _)| self.resolve_path(path, Expect::Trait));
        let params = (block.generics.iter().enumerate())
            .map(|(i, g)| {
                let kind = DefKind::ImplParam {
                    impl_: index,
                    index: i,
                    value: g.ty.is_some(),
                };
                self.define(&g.name, kind)
            })
            .collect::<Vec<DefId>>();
        let types = (block.types.iter().enumerate())
            .map(|(i, (name, _))| {
                let kind = DefKind::ImplType {
                    impl_: index,
                    index: i,
                };
                self.define(name, kind)
            })
            .collect();
        let blanket = blanket_at.map(|at| params[at]);
        self.check_orphan(block, owner, trait_, blanket.is_some());
        let attribute = (block.attribute.as_ref()).and_then(|a| self.resolve_attribute(a, None));
        self.names.add_impl(ImplDef {
            module: self.cx.module,
            item,
            trait_,
            owner,
            params,
            methods: block.methods.clone(),
            types,
            blanket,
            attribute,
            optional: block.optional,
            uses: (block.uses.iter())
                .flat_map(|u| u.names.iter().cloned())
                .collect(),
        });
        self.collect_impl_consts(block, owner);
        if let Some(owner) = owner {
            self.collect_impl_methods(block, owner);
        }
    }

    /// The orphan rule: methods of its own only for a type from this unit, and a trait
    /// implemented only where the trait or the type is this unit's. So what a library's code
    /// calls is settled by the library alone, which can then be checked once for every program.
    fn check_orphan(&mut self, block: &Impl, owner: Option<DefId>, trait_: Option<DefId>, blanket: bool) {
        let ast = self.ast;
        let here = &*ast.modules[self.cx.module].unit;
        let unit_of = |def: DefId| &*ast.modules[self.names.def(def).module].unit;
        // A built-in type is the standard library's: `i32`, `[T; N]`, `fn(i32)`. A reference
        // is to whatever it refers to.
        // `impl Trait for T where T` is for any type, so never only this unit's.
        let target_unit = if blanket {
            None
        } else if let Some(mut ty) = block.target_ty {
            while let TypeExpr::Reference { to, .. } = ast.types[ty] {
                ty = to;
            }
            match &ast.types[ty] {
                TypeExpr::Named { .. } => match owner {
                    Some(owner) => Some(unit_of(owner)),
                    None => return,
                },
                _ => Some(som_ast::STD_UNIT),
            }
        } else {
            match owner {
                Some(owner) => Some(unit_of(owner)),
                None => return,
            }
        };
        let target_is_here = target_unit == Some(here);
        let span = block.target.span();
        match trait_ {
            None if !target_is_here => {
                self.errors.push(ResolveError::MethodsOnForeignType {
                    ty: block.target.to_string(),
                    unit: target_unit.unwrap_or_default().to_string(),
                    span,
                });
            }
            Some(t) if unit_of(t) != here && !target_is_here && !self.names_own_type(block) => {
                let (path, _) = block.trait_.as_ref().expect("a trait impl names its trait");
                self.errors.push(ResolveError::ForeignImpl {
                    trait_: path.to_string(),
                    ty: block.target.to_string(),
                    span,
                });
            }
            _ => {}
        }
    }

    /// Whether a trait's arguments name one of this unit's own types: `impl Multiply<Money>
    /// for i32`, which no other unit's code can call, as it can't name `Money`.
    fn names_own_type(&self, block: &Impl) -> bool {
        let ast = self.ast;
        let here = &*ast.modules[self.cx.module].unit;
        let Some((_, args)) = &block.trait_ else {
            return false;
        };
        args.iter().any(|&arg| {
            let mut ty = arg;
            while let TypeExpr::Reference { to, .. } = ast.types[ty] {
                ty = to;
            }
            let TypeExpr::Named { path, .. } = &ast.types[ty] else {
                return false;
            };
            let found = match path.segments.len() {
                1 => self.lookup(&path.segments[0], Expect::Struct),
                _ => self.lookup_qualified(path, Expect::Struct),
            };
            found.is_some_and(|def| {
                let def = self.names.def(def);
                matches!(def.kind, DefKind::Struct(_) | DefKind::Distinct { .. })
                    && *ast.modules[def.module].unit == *here
            })
        })
    }

    /// The type an impl block gives methods of its own. Only a struct or a built-in type has
    /// them; an implementation for `[i32; 3]` is found through its trait.
    fn impl_owner(&mut self, block: &Impl) -> Option<DefId> {
        let Some(ty) = block.target_ty else {
            return self.resolve_path(&block.target, Expect::Struct);
        };
        match self.ast.types[ty] {
            TypeExpr::Primitive(p) => Some(self.names.primitive_or_define(
                p,
                block.target.span(),
                self.cx.module,
            )),
            TypeExpr::PointerTo(to) if matches!(self.ast.types[to], TypeExpr::Elements(_)) => {
                Some(self.names.ptr_or_define(true, block.target.span(), self.cx.module))
            }
            _ if block.trait_.is_some() => None,
            TypeExpr::PointerTo(_) => {
                Some(self.names.ptr_or_define(false, block.target.span(), self.cx.module))
            }
            _ => {
                self.errors.push(ResolveError::MethodsOnType {
                    ty: block.target.to_string(),
                    span: block.target.span(),
                });
                None
            }
        }
    }

    /// `@const PI = 3.14;`: named through the type.
    fn collect_impl_consts(&mut self, block: &Impl, owner: Option<DefId>) {
        let ast = self.ast;
        for &c in &block.consts {
            let name = &ast.consts[c].name;
            let def = self.define(name, DefKind::Const(c));
            self.names.set_const(c, def);
            let Some(owner) = owner else { continue };
            let previous = (self.names.variant(owner, &name.name))
                .or_else(|| self.names.method(owner, &name.name))
                .or_else(|| self.names.add_assoc_const(owner, c, &name.name, def));
            if let Some(previous) = previous {
                self.duplicate(name, previous);
            }
        }
    }

    fn collect_impl_methods(&mut self, block: &Impl, owner: DefId) {
        let ast = self.ast;
        for &method in &block.methods {
            let name = &ast.funcs[method].name;
            let def = self.names.func(method);
            if som_lang::is_default_name(&name.name) {
                continue;
            }
            self.note_builtin(self.names.def(owner).module, Some(owner), name, def);
            if ast.funcs[method].prop {
                self.collect_prop(owner, block, method, def);
                continue;
            }
            if let Some(constant) = self.names.assoc_const(owner, &name.name) {
                self.duplicate(name, constant);
                continue;
            }
            // Methods can share a name, like functions: `get` taking `&self` and
            // `&mut self`. The type checker picks the one that fits.
            if let Some(previous) = self.names.add_method(owner, &name.name, def) {
                self.names.add_overload(previous, def);
            }
        }
    }

    /// Adds property `prop` to `owner`, checking it's one: no type parameters of its own, and
    /// no field named like it, unless the field is less visible.
    fn collect_prop(&mut self, owner: DefId, block: &Impl, prop: Id<Func>, def: DefId) {
        let ast = self.ast;
        let func = &ast.funcs[prop];
        let name = &func.name;
        if func.generics.len() > block.generics.len() {
            let own = &func.generics[block.generics.len()..];
            let span = own[0].name.span.merge(&own[own.len() - 1].name.span);
            self.errors.push(ResolveError::PropGenerics { span });
        }
        // A trait's is as visible as the trait.
        let visibility = match block.trait_ {
            Some(_) => som_ast::Visibility::Public,
            None => func.visibility,
        };
        if let DefKind::Struct(s) = self.names.def(owner).kind {
            let strukt = &ast.structs[s];
            // A private field and a `pub prop` of its name is a field only some code can
            // change: that code reads the field, the rest the property. As visible as the
            // field, the property could never be reached.
            let field = (strukt.fields.iter().chain(strukt.payload()))
                .find(|f| f.name.name == name.name)
                .filter(|f| strukt.is_enum() || f.visibility >= visibility);
            if let Some(field) = field {
                self.errors.push(ResolveError::PropNamedLikeField {
                    name: name.name.to_string(),
                    span: name.span.clone(),
                    field: field.name.span.clone(),
                });
            }
        }
        let block = self
            .names
            .impl_of(prop)
            .expect("properties are in impl blocks");
        let conditional = |kind: &DefKind| match *kind {
            DefKind::Func(f) => !ast.funcs[f].when.is_empty(),
            _ => false,
        };
        if let Some(previous) = self
            .names
            .add_prop(owner, &name.name, block, def, conditional)
        {
            self.duplicate(name, previous);
        }
    }
}
