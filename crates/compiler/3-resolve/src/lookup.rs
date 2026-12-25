//! Finding what a name or path refers to from where it's written.

use som_ast::{Ident, ModuleId, Path};
use som_base::message::code;
use som_base::{Fix, msg};

use crate::names::{DefId, DefKind};
use crate::{Expect, ResolveError, Resolver, visibility};

impl<'a> Resolver<'a> {
    /// Resolves `path`, reporting an error and returning `None` if it doesn't name an `expect`.
    pub(crate) fn resolve_path(&mut self, path: &Path, expect: Expect) -> Option<DefId> {
        // The variant an `@for` over an enum wrote, which is that one wherever it's written.
        if let Some(variant) = path.variant {
            return self.names.variants(variant.strukt).get(variant.index).copied();
        }
        // `c::puts` without `extern "c"`: what a library has is there once it's declared.
        if let Some(library) = self.undeclared_library(path) {
            let span = path.span();
            let line = format!("extern \"{library}\";");
            self.errors.push(ResolveError::LibraryNotDeclared {
                library: library.to_string(),
                fix: Fix::add_line(msg!["add ", code(line.clone())], span.source.clone(), &line),
                span,
            });
            return None;
        }
        let found = if let [only] = &path.segments[..] {
            // `W` alone, for `Key::W`: of the enums in scope, the one variant of that name.
            (self.lookup(&only.name, expect))
                .or_else(|| {
                    matches!(expect, Expect::Value | Expect::Func)
                        .then(|| self.only_variant(&only.name))
                        .flatten()
                })
        } else {
            self.lookup_qualified(path, expect)
        };
        let Some(def) = found else {
            let error = self.not_found(path, expect);
            self.errors.push(error);
            return None;
        };
        self.note_import(self.names.def(def).module);
        // Found, but not to be seen from here: `pub` or `mod` would let it be.
        let span = path.span();
        let viewer = visibility::Viewer {
            module: Some(self.cx.module),
            file: span.source.identifier(),
            owner: self.cx.owner,
        };
        // Of functions sharing a name, only those seen from here are meant.
        let seen = visibility::seen_overloads(self.ast, &self.names, def, viewer);
        if let Some(hidden) = visibility::hidden(self.ast, &self.names, seen[0], viewer) {
            self.errors.push(ResolveError::NotVisible {
                name: path.to_string(),
                span,
                hidden,
            });
        }
        // The first of the name stands for them all, where the types choose.
        Some(if seen.len() == 1 { seen[0] } else { def })
    }

    /// The attribute `@name` names here, reporting an error if there's none.
    pub(crate) fn resolve_attribute(&mut self, name: &Ident) -> Option<DefId> {
        let key = som_lang::attribute_key(&name.name);
        let found = (self.visible_modules()).find_map(|m| self.modules.items[m].get(&key).copied());
        let Some(def) = found else {
            self.errors.push(ResolveError::UnknownAttribute {
                name: name.name.to_string(),
                span: name.span.clone(),
                help: Some(msg!["an attribute is declared ", code(format!("attribute {}", name.name))]),
                fixes: Vec::new(),
            });
            return None;
        };
        self.note_import(self.names.def(def).module);
        let viewer = visibility::Viewer {
            module: Some(self.cx.module),
            file: name.span.source.identifier(),
            owner: self.cx.owner,
        };
        if let Some(hidden) = visibility::hidden(self.ast, &self.names, def, viewer) {
            self.errors.push(ResolveError::NotVisible {
                name: format!("@{}", name.name),
                span: name.span.clone(),
                hidden,
            });
        }
        Some(def)
    }

    /// The variable `name` names here, innermost first: a local, parameter or binding.
    pub(crate) fn local(&self, name: &str) -> Option<DefId> {
        (self.cx.scopes.iter().rev()).find_map(|scope| scope.get(name).copied())
    }

    pub(crate) fn lookup(&self, name: &str, expect: Expect) -> Option<DefId> {
        if expect == Expect::Value
            && let Some(&def) = self
                .cx
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(name))
        {
            return Some(def);
        }
        // `Self` and associated types inside a trait or impl block.
        if expect == Expect::Type
            && let Some(&(_, def)) = self.cx.block_types.iter().find(|(n, _)| *n == name)
        {
            return Some(def);
        }
        // `Self { … }` and `Self::new()` in an impl block: the struct or built-in type it's for.
        if expect == Expect::Struct
            && name == som_lang::SELF_TYPE
            && let Some(&(_, def)) = self.cx.block_types.iter().find(|(n, _)| *n == name)
            && let DefKind::SelfType { impl_ } = self.names.def(def).kind
        {
            return self.names.impls[impl_].owner;
        }
        // A value parameter is a value too: `N` in `struct Buffer<N: usize>`.
        if let Some(&(_, def)) = self.cx.type_params.iter().find(|(n, _)| *n == name)
            && (expect == Expect::Type
                || (expect == Expect::Value && self.names.is_value_param(def)))
        {
            return Some(def);
        }
        // The nearest module that has the name, but one whose item can't be seen from here (another
        // package's private type, in its `tests.som`) gives way to a later module's that can, and is only
        // found, to be reported as hidden, if there is no other.
        let mut hidden = None;
        for m in self.visible_modules() {
            let Some(&def) = self.modules.items[m].get(name) else {
                continue;
            };
            if self.never_seen_from_here(def) {
                hidden.get_or_insert(def);
                continue;
            }
            return self.fitting(def, expect);
        }
        hidden.and_then(|def| self.fitting(def, expect))
    }

    /// Whether `def`, an item of another module, is hidden from every file of this one: not `pub`, and
    /// not `pkg` of this package. What is only private to its file in the module being resolved is not
    /// asked, as that depends on the file.
    fn never_seen_from_here(&self, def: DefId) -> bool {
        if self.names.def(def).module == self.cx.module {
            return false;
        }
        let viewer = visibility::Viewer {
            module: Some(self.cx.module),
            file: "",
            owner: self.cx.owner,
        };
        visibility::hidden(self.ast, &self.names, def, viewer).is_some()
    }

    /// The modules whose items are named without a qualifier here, nearest first: this one,
    /// those `use`d in enclosing blocks, those it `use`s, and the standard library's root
    /// module, `som`, where the traits the language uses are; each with what it `pub use`s.
    pub(crate) fn visible_modules(&self) -> impl Iterator<Item = ModuleId> + '_ {
        let block_imports = self.cx.block_imports.iter().rev().map(|&(_, m, _)| m);
        self.modules.visible(self.cx.module, block_imports).into_iter()
    }

    /// Notes the program's `use`s that `module`'s items are seen through here, as used.
    pub(crate) fn note_import(&mut self, module: ModuleId) {
        if self.cx.module.unit() != self.ast.unit {
            return;
        }
        for i in self.modules.imports[self.cx.module].clone() {
            if self.modules.with_reexports(std::iter::once(i)).contains(&module) {
                self.names.used_imports.insert((self.cx.module, i));
            }
        }
    }

    /// Notes the program's `use`s whose enums make `name` a variant here, as used: `Empty` in
    /// a pattern, found from the type matched.
    pub(crate) fn note_variant_import(&mut self, name: &str) {
        if self.cx.module.unit() != self.ast.unit {
            return;
        }
        for i in self.modules.imports[self.cx.module].clone() {
            let names_it = (self.modules.with_reexports(std::iter::once(i)).into_iter())
                .any(|m| self.modules.variant_names[m].contains(name));
            if names_it {
                self.names.used_imports.insert((self.cx.module, i));
            }
        }
    }

    /// The variant `name` is of the one enum in scope that has one of that name: `W` of
    /// `Key`. `None` if none has, or several do.
    pub(crate) fn only_variant(&self, name: &str) -> Option<DefId> {
        match self.variants_named(name)[..] {
            [variant] => Some(variant),
            _ => None,
        }
    }

    /// The variants a bare `path` could be, no local or item of that name, if more than one enum
    /// in scope has one: which is for the type expected there to say. `None` in an `@if`'s
    /// condition, settled before there are types.
    pub(crate) fn ambiguous_variants(&self, path: &Path, expect: Expect) -> Option<Vec<DefId>> {
        let [only] = &path.segments[..] else {
            return None;
        };
        if path.variant.is_some()
            || self.cx.settled_condition
            || !matches!(expect, Expect::Value | Expect::Func)
            || self.lookup(&only.name, expect).is_some()
        {
            return None;
        }
        let variants = self.variants_named(&only.name);
        (variants.len() > 1).then_some(variants)
    }

    /// Every variant called `name` of the enums in scope.
    pub(crate) fn variants_named(&self, name: &str) -> Vec<DefId> {
        if !self.is_variant_name(name) {
            return Vec::new();
        }
        let mut found = (self.visible_modules().collect::<Vec<_>>().into_iter())
            .flat_map(|m| self.modules.items[m].values().copied().collect::<Vec<_>>())
            .filter_map(|def| self.names.variant(def, name))
            .collect::<Vec<_>>();
        found.sort_unstable();
        found.dedup();
        // The standard library's gives way to one of the program's or a package's own, as a
        // name of its own shadows the prelude's: `Half` of a `RenderScale`, not `gpu::Stored`'s.
        if found.len() > 1 {
            let own: Vec<DefId> = (found.iter().copied())
                .filter(|&v| *self.ast.modules[self.names.def(v).module].unit != *som_ast::STD_UNIT)
                .collect();
            if !own.is_empty() {
                found = own;
            }
        }
        found
    }

    /// Whether `name` is a variant of an enum in a module visible here: `Less` of `Ordering`.
    pub(crate) fn is_variant_name(&self, name: &str) -> bool {
        self.visible_modules()
            .any(|m| self.modules.variant_names[m].contains(name))
    }

    /// The module a `use` here calls `name`: `io` after `use som::io`, `gpu3d` after
    /// `use wgpu as gpu3d`, innermost block first; or one a module used here passes on by
    /// another name, `pub use extern "stb" as image2d`.
    pub(crate) fn imported_as(&self, name: &str) -> Option<ModuleId> {
        let module = self.cx.module;
        let blocks = (self.cx.block_imports.iter().rev()).map(|(_, m, alias)| (*m, alias.as_deref()));
        let uses = (self.modules.imports[module].iter())
            .map(|m| (*m, self.modules.aliases[module].get(m).map(|a| &**a)));
        let called = |(m, alias): (ModuleId, Option<&str>)| {
            alias.unwrap_or_else(|| self.ast.modules[m].name.rsplit("::").next().unwrap_or("")) == name
        };
        if let Some((m, _)) = blocks.chain(uses).find(|&used| called(used)) {
            return Some(m);
        }
        (self.modules.imports[module].iter()).find_map(|&used| self.reexported_module(used, name))
    }

    /// The module `owner` passes on with `pub use` (or one it passes on passes on) that's called `name`: by
    /// the alias it's given, `pub use extern "stb" as image2d`, or else by its own last part, so `scene`
    /// is `rndr::scene` for whoever uses a module that has `pub use rndr::scene`.
    fn reexported_module(&self, owner: ModuleId, name: &str) -> Option<ModuleId> {
        let passed = self.modules.with_reexports(std::iter::once(owner));
        passed.iter().find_map(|&passer| {
            self.modules.reexports[passer].iter().copied().find(|m| {
                let called = (self.modules.aliases[passer].get(m).map(|a| &**a))
                    .unwrap_or_else(|| self.ast.modules[*m].name.rsplit("::").next().unwrap_or(""));
                called == name
            })
        })
    }

    /// The longest prefix of `segments` naming a module, with its length. Module names can
    /// contain `::`.
    fn module_prefix(&self, segments: &[Ident]) -> Option<(ModuleId, usize)> {
        (1..segments.len()).rev().find_map(|len| {
            let name: Vec<&str> = segments[..len].iter().map(|s| &*s.name).collect();
            (self.modules.by_name.get(name.join("::").as_str())).map(|&m| (m, len))
        })
    }

    /// The library `path` names something of, `c` in `c::puts`, if this module has no
    /// `extern` for it.
    fn undeclared_library(&self, path: &Path) -> Option<&str> {
        let (module, _) = self.module_prefix(&path.segments)?;
        let library = self.modules.libraries.get(&module)?;
        (!self.modules.declared[self.cx.module].contains(&module)).then_some(&**library)
    }

    /// `module::item`, `Struct::method`, or `module::Struct::method`.
    pub(crate) fn lookup_qualified(&self, path: &Path, expect: Expect) -> Option<DefId> {
        let segments = &path.segments;
        // A module this one `use`s is named by its last part too: `io::println` after
        // `use som::io;`. That's what's meant even where another module has that name:
        // `c::printf` after `use som::c;`, in a program with a module `c` of its own.
        let first = &*segments[0].name;
        let imported = self.imported_as(first).map(|m| (m, 1));
        let module_prefix = match self.module_prefix(segments) {
            // A path of modules, `som::io::println`, says which it means.
            Some((m, len)) if len > 1 => Some((m, len)),
            absolute => imported.or(absolute),
        };
        // `tria::scene::Model`: `scene` is a module that `tria` passes on, so the path goes on through it.
        let module_prefix = module_prefix.map(|(mut m, mut len)| {
            while len + 1 < segments.len()
                && let Some(next) = self.reexported_module(m, &segments[len].name)
            {
                (m, len) = (next, len + 1);
            }
            (m, len)
        });

        let (owner, rest) = match module_prefix {
            Some((m, len)) => {
                let rest = &segments[len..];
                // `som::Queue`, of `pub use som::collections;` in `som`: its own, or passed on.
                let item = (self.modules.with_reexports(std::iter::once(m)).into_iter())
                    .find_map(|m| self.modules.items[m].get(&*rest[0].name).copied());
                if rest.len() == 1 {
                    return item.and_then(|d| self.fitting(d, expect));
                }
                let owner = item?;
                (
                    self.fitting(owner, Expect::Struct).unwrap_or(owner),
                    &rest[1..],
                )
            }
            None => {
                let first = &segments[0].name;
                let owner = (self.lookup(first, Expect::Struct))
                    .or_else(|| self.names.primitives_named(first))
                    .or_else(|| self.lookup(first, Expect::Trait))?;
                (owner, &segments[1..])
            }
        };

        let [name] = rest else {
            return None;
        };
        let name = &*name.name;
        let member = match self.names.def(owner).kind {
            DefKind::Primitive(_) | DefKind::Distinct { .. } => {
                (self.names.method(owner, name)).or_else(|| self.names.assoc_const(owner, name))
            }
            DefKind::Struct(_) => (self.names.variant(owner, name))
                .or_else(|| self.names.method(owner, name))
                .or_else(|| self.names.assoc_const(owner, name)),
            // `Hash::hash(&value, &mut hasher)`: a trait's method, for whichever type `self`
            // turns out to be.
            DefKind::Trait(t) => (self.ast.traits[t].methods.iter())
                .find(|&&m| &*self.ast.funcs[m].name.name == name)
                .map(|&m| self.names.func(m)),
            _ => None,
        };
        member.filter(|&d| self.fits(d, expect))
    }

    /// Whether `def` is something `expect` accepts.
    pub(crate) fn fits(&self, def: DefId, expect: Expect) -> bool {
        let kind = &self.names.def(def).kind;
        match expect {
            Expect::Value => !kind.is_type() && !matches!(kind, DefKind::Trait(_)),
            // `Shape::Circle(1.0)` and `Shape::Rect { … }` make a variant.
            Expect::Func => matches!(kind, DefKind::Func(_) | DefKind::Variant { .. }),
            Expect::Struct => matches!(
                kind,
                DefKind::Struct(_) | DefKind::Variant { .. } | DefKind::Distinct { .. }
            ),
            // A constant can be an array's length: `[i32; W]`.
            Expect::Type => kind.is_type() || matches!(kind, DefKind::Const(_)),
            Expect::Trait => matches!(kind, DefKind::Trait(_)),
        }
    }

    /// `def` if it's something `expect` accepts; or, where a struct is expected, the struct
    /// alias `def` stands for, noting the alias in `through_alias`.
    fn fitting(&self, def: DefId, expect: Expect) -> Option<DefId> {
        if self.fits(def, expect) {
            return Some(def);
        }
        if expect != Expect::Struct {
            return None;
        }
        let strukt = self.aliased_struct(def)?;
        self.through_alias.set(Some(def));
        Some(strukt)
    }

    /// The struct alias `def` stands for, through any aliases it's written with.
    fn aliased_struct(&self, mut def: DefId) -> Option<DefId> {
        // An alias that refers to itself stands for nothing; the type checker says so.
        for _ in 0..=self.names.aliases().len() {
            match self.names.def(def).kind {
                DefKind::Alias { ty } => def = self.names.ty(ty)?,
                // A type of its own, with its own methods.
                DefKind::Struct(_) | DefKind::Distinct { .. } => return Some(def),
                _ => return None,
            }
        }
        None
    }
}
