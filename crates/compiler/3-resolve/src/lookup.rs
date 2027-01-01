//! Finding what a name or path refers to from where it's written.

use som_ast::{Attribute, AttributeTargets, Ident, ModuleId, Path, Written};
use som_base::message::code;
use som_base::{Fix, Span, msg, reason};

use crate::names::{DefId, DefKind};
use crate::error::AttributePlace;
use crate::{Expect, ResolveError, Resolver, own_name, visibility};

impl<'a> Resolver<'a> {
    /// Resolves `path`, reporting an error and returning `None` if it doesn't name an `expect`.
    pub(crate) fn resolve_path(&mut self, path: &Path, expect: Expect) -> Option<DefId> {
        // What an `@for` wrote is that one wherever it's written.
        match path.written {
            Some(Written::Variant { strukt, index }) => return self.names.variants(strukt).get(index).copied(),
            Some(Written::Attribute(value)) => return Some(self.names.func(value)),
            None => {}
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
            (self.lookup(only, expect))
                .or_else(|| {
                    matches!(expect, Expect::Value | Expect::Func | Expect::Struct)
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
        let through_module = self.through_module(&path.segments);
        self.note_import(self.names.def(def).module);
        if let Some((_, len)) = through_module {
            self.note_module_qualifier(path, len, def, expect);
        }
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

    /// The attribute `@name` names here, a struct or trait with `@attribute(…)` above it, and
    /// what it can be written above.
    pub(crate) fn find_attribute(&self, name: &str) -> Option<(DefId, AttributeTargets)> {
        (self.visible_modules()).find_map(|m| {
            let &def = self.modules.items[m].get(name)?;
            Some((def, self.names.attribute_on(self.ast, def)?))
        })
    }

    /// The attribute `@name` names here, reporting an error if there's none. `used` is the
    /// attribute, and what it's written above, where it isn't an `@for`'s.
    pub(crate) fn resolve_attribute(&mut self, name: &Ident, used: Option<(&Attribute, AttributePlace)>) -> Option<DefId> {
        let Some((def, on)) = self.find_attribute(&name.name) else {
            let other = (self.visible_modules()).find_map(|m| {
                let &def = self.modules.items[m].get(&name.name)?;
                matches!(self.names.def(def).kind, DefKind::Struct(_) | DefKind::Trait(_)).then_some(def)
            });
            let notes = match other {
                Some(_) => reason(msg![
                    code(name.name.to_string()),
                    " is one with ",
                    code("@attribute(Struct | Enum | Field)"),
                    " above it, naming what it's for"
                ]),
                None => reason(msg![
                    "an attribute is a struct or a trait: ",
                    code(format!("@attribute(Struct) struct {} {{}}", name.name))
                ]),
            };
            self.errors.push(ResolveError::UnknownAttribute {
                name: name.name.to_string(),
                span: name.span.clone(),
                notes,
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
        if let Some((attribute, place)) = used {
            self.check_attribute_use(def, on, attribute, place);
        }
        Some(def)
    }

    /// Whether `attribute` can be above a `place`, and is given what it needs, if anything.
    fn check_attribute_use(&mut self, def: DefId, on: AttributeTargets, attribute: &Attribute, place: AttributePlace) {
        let fits = match place {
            AttributePlace::Struct => on.structs,
            AttributePlace::Enum => on.enums,
            AttributePlace::Field => on.fields,
        };
        let name = attribute.name.name.to_string();
        let span = attribute.name.span.clone();
        if !fits {
            self.errors.push(ResolveError::AttributeMisplaced { name, place, on, span });
            return;
        }
        let needs: Vec<String> = match self.names.def(def).kind {
            DefKind::Struct(s) => (self.ast.structs[s].fields.iter())
                .filter(|f| f.default.is_none())
                .map(|f| f.name.name.to_string())
                .collect(),
            _ if attribute.value.is_some() => {
                self.errors.push(ResolveError::AttributeTakesNothing { name, span });
                return;
            }
            _ => Vec::new(),
        };
        // With parentheses, the call they're read as says what's missing.
        if attribute.value.is_none() && !needs.is_empty() {
            self.errors.push(ResolveError::AttributeNeeds { name, needs, span });
        }
    }

    /// The variable `name` names here, innermost first: a local, parameter or binding.
    pub(crate) fn local(&self, name: &str) -> Option<DefId> {
        (self.cx.scopes.iter().rev()).find_map(|scope| scope.get(name).copied())
    }

    pub(crate) fn lookup(&self, ident: &Ident, expect: Expect) -> Option<DefId> {
        let name = &*ident.name;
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
            // `io::println`: a function or constant of another module or file is written with its
            // module, so one that can't be seen isn't what's meant either.
            if self.needs_module(def, ident.span.source.identifier()) {
                continue;
            }
            if self.never_seen_from_here(def) {
                hidden.get_or_insert(def);
                continue;
            }
            return self.fitting(def, expect);
        }
        hidden.and_then(|def| self.fitting(def, expect))
    }

    /// Whether `def` is a function or constant that file `file` only names through its module:
    /// `io::println`, without a `use som::io::*`, or `io::errno` in another file of `som::io`.
    /// Types, traits and variants are named alone wherever their module is `use`d.
    pub(crate) fn needs_module(&self, def: DefId, file: &str) -> bool {
        let module = self.names.def(def).module;
        let in_block = || {
            let all = self.cx.block_imports.iter().filter(|b| b.all).map(|b| b.module);
            self.modules.with_reexports(all).contains(&module)
        };
        self.modules.needs_module(self.ast, &self.names, def, self.cx.module, file) && !in_block()
    }

    /// The name module `module` goes by, its last part: `io` of `som::io`. A package's root goes by the
    /// package's, and a program's has none.
    pub(crate) fn own_name(&self, module: ModuleId) -> Option<&'a str> {
        own_name(self.ast, module)
    }

    /// Whether `def`, an item of another module, is hidden from every file of this one: not `pub`, and
    /// not `pkg` of this package. What is only private to its file in the module being resolved is not
    /// asked, as that depends on the file.
    pub(crate) fn never_seen_from_here(&self, def: DefId) -> bool {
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
        let block_imports = self.cx.block_imports.iter().rev().map(|b| b.module);
        self.modules.visible(self.cx.module, block_imports).into_iter()
    }

    /// Notes the program's `use`s that `module`'s items are seen through here, as used. A module's
    /// `use` of itself gives nothing it doesn't have, but for a `use som::io::*`.
    pub(crate) fn note_import(&mut self, module: ModuleId) {
        if self.cx.module.unit() != self.ast.unit {
            return;
        }
        for i in self.modules.imports[self.cx.module].clone() {
            if i == self.cx.module && !self.modules.all[i].contains(&i) {
                continue;
            }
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
            let names_it = i != self.cx.module && (self.modules.with_reexports(std::iter::once(i)).into_iter())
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
        if path.written.is_some()
            || self.cx.settled_condition
            || !matches!(expect, Expect::Value | Expect::Func | Expect::Struct)
            || self.lookup(only, expect).is_some()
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
        // name of its own shadows the prelude's: `Half` of a `RenderScale`, not `shader::Stored`'s.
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
        let blocks = (self.cx.block_imports.iter().rev()).map(|b| (b.module, b.alias.as_deref()));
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

    /// The module `path` names in the one being resolved: by its whole name, or as a `use` of it is written.
    pub(crate) fn module_named(&self, path: &str) -> Option<ModuleId> {
        self.modules.by_name.get(&self.ast.module_called(self.cx.module, path)).copied()
    }

    /// The longest prefix of `segments` naming a module, with its length. Module names can
    /// contain `::`.
    fn module_prefix(&self, segments: &[Ident]) -> Option<(ModuleId, usize)> {
        (1..segments.len()).rev().find_map(|len| {
            let name: Vec<&str> = segments[..len].iter().map(|s| &*s.name).collect();
            self.module_named(&name.join("::")).map(|m| (m, len))
        })
    }

    /// The library `path` names something of, `c` in `c::puts`, if this module has no
    /// `extern` for it.
    fn undeclared_library(&self, path: &Path) -> Option<&str> {
        let (module, _) = self.module_prefix(&path.segments)?;
        let library = self.modules.libraries.get(&module)?;
        (!self.modules.declared[self.cx.module].contains(&module)).then_some(&**library)
    }

    /// Notes the first `len` segments of `path`, `io::` of `io::File`: needless if what's
    /// after them names the same `def`, as a type does after `use som::io`, and anything in `io` itself.
    fn note_module_qualifier(&mut self, path: &Path, len: usize, def: DefId, expect: Expect) {
        if self.cx.module.unit() != self.ast.unit {
            return;
        }
        let rest = Path { segments: path.segments[len..].to_vec(), written: None };
        let first = &*rest.segments[0].name;
        // A variable or type parameter of that name would be what's meant.
        let shadowed = self.local(first).is_some() || self.cx.type_params.iter().any(|(n, _)| *n == first);
        let alias = self.through_alias.get();
        let alone = match &rest.segments[..] {
            [only] => self.lookup(only, expect),
            _ => self.lookup_qualified(&rest, expect),
        };
        self.through_alias.set(alias);
        let start = path.span();
        let qualifier = Span::from_range(
            start.start_offset..rest.segments[0].span.start_offset,
            start.source.clone(),
        );
        // A name an `@for` made isn't written as a path.
        if qualifier.get_text().trim_end().ends_with("::") {
            self.names.module_qualifiers.push((qualifier, !shadowed && alone == Some(def)));
        }
    }

    /// The module `segments` start with, and how many of them name it: `io` of `io::println`.
    pub(crate) fn through_module(&self, segments: &[Ident]) -> Option<(ModuleId, usize)> {
        if segments.len() < 2 {
            return None;
        }
        // A module this one `use`s is named by its last part too: `io::println` after
        // `use som::io;`. That's what's meant even where another module has that name:
        // `c::printf` after `use som::c;`, in a program with a module `c` of its own.
        let first = &*segments[0].name;
        let imported = self.imported_as(first).map(|m| (m, 1));
        let (mut m, mut len) = match self.module_prefix(segments) {
            // A path of modules, `som::io::println`, says which it means.
            Some((m, len)) if len > 1 => (m, len),
            absolute => {
                // Its own name needs no `use`: `io::errno` in module `som::io`.
                let own = (self.own_name(self.cx.module) == Some(first)).then_some((self.cx.module, 1));
                // A module checked by itself has no name but its folder's.
                let folder = || {
                    let module = &self.ast.modules[self.cx.module];
                    (module.name.is_empty() && module.path.file_name()? == first).then_some((self.cx.module, 1))
                };
                imported.or(own).or(absolute).or_else(folder)?
            }
        };
        // `tria::scene::Model`: `scene` is a module that `tria` passes on, so the path goes on through it.
        while len + 1 < segments.len()
            && let Some(next) = self.reexported_module(m, &segments[len].name)
        {
            (m, len) = (next, len + 1);
        }
        Some((m, len))
    }

    /// `module::item`, `Struct::method`, or `module::Struct::method`.
    pub(crate) fn lookup_qualified(&self, path: &Path, expect: Expect) -> Option<DefId> {
        let segments = &path.segments;
        let (owner, rest) = match self.through_module(segments) {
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
                let first = &segments[0];
                let owner = (self.lookup(first, Expect::Struct))
                    .or_else(|| self.names.primitives_named(&first.name))
                    .or_else(|| self.lookup(first, Expect::Trait))
                    .or_else(|| self.lookup(first, Expect::Func))?;
                (owner, &segments[1..])
            }
        };

        // `Url::Scheme`, the enum written as a field's type in `Url`, or `Url::Scheme::Http` in it.
        let (owner, rest) = match self.nested_type(owner, &rest[0].name) {
            Some(nested) if rest.len() == 1 => return self.fitting(nested, expect),
            Some(nested) => (nested, &rest[1..]),
            None => (owner, rest),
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

    /// The type `name` declared inside struct `owner`, or the `Coroutine` of a function that is one.
    fn nested_type(&self, owner: DefId, name: &str) -> Option<DefId> {
        let def = self.names.def(owner);
        if !matches!(def.kind, DefKind::Struct(_) | DefKind::Func(_)) {
            return None;
        }
        let nested = som_ast::nested_name(&def.name, name);
        self.modules.items[def.module].get(nested.as_str()).copied()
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
