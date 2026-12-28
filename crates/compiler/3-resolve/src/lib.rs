//! Name resolution: binds every name in the syntax tree to the definition it refers to. This is
//! the only place in the compiler that looks names up by string; every later pass works with
//! `DefId`s.
//!
//! Lookup rules:
//! - An unqualified name is looked up in the enclosing local scopes, then in the current module,
//!   then in the modules it `use`s, in order.
//! - A qualified name starts with a module (`math::add`), a struct (`Point::new`), or both
//!   (`geo::Point::new`).
//! - Items can be used before they are defined; locals cannot.

mod bodies;
mod collect;
mod consts;
mod error;
mod lookup;
mod names;
mod parts;
pub use parts::written_type;
mod suggest;
pub mod visibility;

pub use consts::const_runs_code;
pub use error::ResolveError;
pub use names::{Def, DefId, DefKind, ImplDef, ImplId, Names};

use som_ast::{Ast, Ident, Item, Module, ModuleId, UnitId};
use som_base::PerId;
use som_base::message::{self, Part};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

pub fn resolve(ast: &Ast) -> (Names, Vec<ResolveError>) {
    let (resolved, errors) = resolve_unit(ast);
    (resolved.names, errors)
}

/// Name resolution kept, for a program loaded after it to continue from
/// ([`resolve_after`]): the standard library's, done once.
#[derive(serde::Serialize, serde::Deserialize, Clone, som_base::units::Units)]
pub struct Resolved {
    pub names: Names,
    modules: Modules,
    #[units(keep)]
    /// What's after it: the next unit.
    next: From,
}

impl Resolved {
    /// Resolves what's loaded after it from unit `unit` on: after units taken in.
    pub fn continue_at(&mut self, unit: UnitId) {
        self.next.unit = unit;
    }

    /// Its names, and what each module sees by name.
    pub fn into_parts(self) -> (Names, Scopes) {
        (self.names, Scopes { modules: self.modules })
    }
}

/// What each module names, as name resolution found it: for the editor to offer what a
/// name written there could be.
#[derive(Clone, Default)]
pub struct Scopes {
    modules: Modules,
}

impl Scopes {
    /// The modules whose items are named without a qualifier in `module`, nearest first,
    /// with `block_imports` the modules `use`d in the blocks around, innermost first.
    pub fn visible(&self, module: ModuleId, block_imports: &[ModuleId]) -> Vec<ModuleId> {
        self.modules.visible(module, block_imports.iter().copied())
    }

    /// Whether `def` is only named through its module in file `file` of module `here`: a function or
    /// constant of another module or file, `io::println`.
    pub fn needs_module(&self, ast: &Ast, names: &Names, def: DefId, here: ModuleId, file: &str) -> bool {
        self.modules.needs_module(ast, names, def, here, file)
    }

    /// What `module` declares by name, in the order it's declared: one of several functions
    /// sharing a name stands for them all (`Names::overloads`).
    pub fn items(&self, module: ModuleId) -> Vec<DefId> {
        let mut items: Vec<DefId> = self.modules.items[module].values().copied().collect();
        items.sort();
        items
    }
}

/// The name module `module` goes by: see [`Resolver::own_name`].
pub fn own_name(ast: &Ast, module: ModuleId) -> Option<&str> {
    let module = &ast.modules[module];
    match &*module.name {
        "" => Some(&*module.unit).filter(|unit| !unit.is_empty() && *unit != som_ast::STD_UNIT),
        name => name.rsplit("::").next(),
    }
}

/// What's resolved now: the units from `unit` on. What's before was resolved before, unit by
/// unit.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default)]
struct From {
    unit: UnitId,
}

/// Resolves every name in `ast`, keeping what's needed to resolve more after it.
pub fn resolve_unit(ast: &Ast) -> (Resolved, Vec<ResolveError>) {
    let from = From::default();
    let resolver = Resolver::new(ast, Names::new(ast, from.unit), Modules::default(), from);
    resolver.run(None)
}

/// Resolves what `ast` has past `base`'s nodes, which are `base`'s unit's: the same nodes,
/// numbered the same, resolved the same, so only the program's own are resolved now.
pub fn resolve_after(ast: &Ast, base: &Resolved) -> (Names, Vec<ResolveError>) {
    let (resolved, errors) = resolve_unit_after(ast, base);
    (resolved.names, errors)
}

/// [`resolve_after`], keeping what's needed to resolve more after this unit too: a library's,
/// after the standard library and the libraries it uses.
pub fn resolve_unit_after<'a>(ast: &'a Ast, base: &'a Resolved) -> (Resolved, Vec<ResolveError>) {
    let mut names = base.names.clone();
    names.grow(ast, base.next.unit);
    let resolver = Resolver::new(ast, names, base.modules.clone(), base.next);
    resolver.run(Some(base))
}

/// A `@for` over a generic `T`, and what's seen where it's written, as names: what a unit
/// loaded later resolves the copies for its own structs in.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub(crate) struct Site {
    pub of: SiteOf,
    module: ModuleId,
    scopes: Vec<Vec<(Box<str>, DefId)>>,
    block_imports: Vec<BlockImport>,
    type_params: Vec<(Box<str>, DefId)>,
    block_types: Vec<(Box<str>, DefId)>,
    owner: Option<DefId>,
    const_depth: Option<usize>,
    closures: Vec<(som_ast::Id<som_ast::Expr>, usize)>,
}

/// A `use` inside a block.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct BlockImport {
    /// How many scopes deep it is.
    depth: usize,
    module: ModuleId,
    alias: Option<Box<str>>,
    /// `use som::io::*`.
    all: bool,
}

/// Where a `@for` over a generic `T` is written, which says where its copies are.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub(crate) enum SiteOf {
    /// Among statements: `Ast::per_type`.
    Stmts(som_ast::Id<som_ast::Stmt>),
    /// Among a constructor's fields: `Ast::per_type_constructs`.
    Fields(som_ast::Id<som_ast::Expr>),
    /// Among a `match`'s arms: `Ast::per_type_matches`.
    Arms(som_ast::Id<som_ast::Expr>),
}

impl<'a> Context<'a> {
    /// What's seen here, as a [`Site`] for `of`.
    fn site(&self, of: SiteOf) -> Site {
        let owned = |names: &[(&str, DefId)]| -> Vec<(Box<str>, DefId)> {
            names.iter().map(|&(n, d)| (n.into(), d)).collect()
        };
        Site {
            of,
            module: self.module,
            scopes: (self.scopes.iter())
                .map(|scope| scope.iter().map(|(&n, &d)| (n.into(), d)).collect())
                .collect(),
            block_imports: self.block_imports.clone(),
            type_params: owned(&self.type_params),
            block_types: owned(&self.block_types),
            owner: self.owner,
            const_depth: self.const_depth,
            closures: self.closures.clone(),
        }
    }

    /// Where `site` was written, as it was seen there.
    fn at(site: &'a Site) -> Context<'a> {
        let borrowed = |names: &'a [(Box<str>, DefId)]| -> Vec<(&'a str, DefId)> {
            names.iter().map(|(n, d)| (&**n, *d)).collect()
        };
        Context {
            module: site.module,
            scopes: (site.scopes.iter())
                .map(|scope| scope.iter().map(|(n, d)| (&**n, *d)).collect())
                .collect(),
            block_imports: site.block_imports.clone(),
            type_params: borrowed(&site.type_params),
            block_types: borrowed(&site.block_types),
            owner: site.owner,
            const_depth: site.const_depth,
            closures: site.closures.clone(),
            ..Context::default()
        }
    }
}

impl<'a> Resolver<'a> {
    fn new(ast: &'a Ast, names: Names, mut modules: Modules, from: From) -> Self {
        modules.grow(ast, from.unit);
        Resolver {
            ast,
            names,
            errors: Vec::new(),
            modules,
            cx: Context::default(),
            through_alias: Cell::new(None),
            parts: HashMap::new(),
            from,
        }
    }

    fn run(mut self, base: Option<&'a Resolved>) -> (Resolved, Vec<ResolveError>) {
        // A library resolved before this program had its own.
        self.names.qualifiers.clear();
        self.names.module_qualifiers.clear();
        self.collect_modules();
        self.collect_items();
        self.collect_methods();
        self.resolve_bodies();
        if let Some(base) = base {
            self.resolve_new_copies(base);
        }
        let resolved = Resolved {
            names: self.names,
            modules: self.modules,
            next: From {
                unit: self.ast.unit + 1,
            },
        };
        (resolved, self.errors)
    }
}

/// What kind of thing a path is expected to name. Decides where to look and which error to report.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Value,
    Func,
    Struct,
    Type,
    Trait,
}

impl Expect {
    /// `name` tagged as the kind of thing this expects, for messages.
    fn name(self, name: &str) -> Part {
        match self {
            Expect::Value => message::var(name),
            Expect::Func => message::func(name),
            Expect::Struct => message::struct_name(name),
            Expect::Type | Expect::Trait => message::ty(name),
        }
    }
}

/// What's known about each module, kept unit by unit. Owned, so it's kept with [`Resolved`] for
/// a unit resolved after it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, som_base::units::Units)]
struct Modules {
    #[units(by_value)]
    by_name: HashMap<Box<str>, ModuleId>,
    /// Its functions, structs, traits, aliases and constants, by name.
    items: PerId<Module, HashMap<Box<str>, DefId>>,
    /// The modules it `use`s, in order.
    imports: PerId<Module, Vec<ModuleId>>,
    /// The modules it `pub use`s: seen, wherever it is, as if their items were its own.
    reexports: PerId<Module, Vec<ModuleId>>,
    /// The modules it `use`s all of, `use som::io::*`: their functions and constants are named alone.
    all: PerId<Module, HashSet<ModuleId>>,
    /// The modules it `use`s by another name, `use wgpu as gpu3d`: the name, for each.
    aliases: PerId<Module, HashMap<ModuleId, Box<str>>>,
    /// Its enums' variant names. A bare name in a pattern that's one of those, here or in a
    /// module this one uses, is that variant rather than a new binding.
    variant_names: PerId<Module, HashSet<Box<str>>>,
    /// Libraries' modules → the library: `c` for `c::puts`.
    libraries: HashMap<ModuleId, Box<str>>,
    /// The libraries' modules it has an `extern` for, which it can name.
    declared: PerId<Module, HashSet<ModuleId>>,
}

impl Modules {
    /// The modules whose items `module` names without a qualifier, nearest first: itself,
    /// `block_imports` (innermost first), those it `use`s, and the standard library's root
    /// module; each with what it `pub use`s.
    fn visible(
        &self,
        module: ModuleId,
        block_imports: impl Iterator<Item = ModuleId>,
    ) -> Vec<ModuleId> {
        let prelude = self.by_name.get(som_lang::PRELUDE_MODULE).copied();
        let direct = std::iter::once(module)
            .chain(block_imports)
            .chain(self.imports[module].iter().copied())
            .chain(prelude);
        self.with_reexports(direct)
    }

    /// Whether function or constant `def` is only named through its module in file `file` of module
    /// `here`. Not one of the file's own, of what `here` `use`s all of (`use som::io::*`), or of the
    /// standard library's root module, each with what it passes on. Nor one of a program's root,
    /// which has no name to write.
    fn needs_module(&self, ast: &Ast, names: &Names, def: DefId, here: ModuleId, file: &str) -> bool {
        let module = names.def(def).module;
        if !matches!(names.def(def).kind, DefKind::Func(_) | DefKind::Const(_)) {
            return false;
        }
        let in_file = |def: DefId| names.def(def).span.source.identifier() == file;
        // A library's functions declared in the file are its own too, though they're of its module.
        if module == here && own_name(ast, here).is_none() || names.overloads(def).into_iter().any(in_file) {
            return false;
        }
        let prelude = self.by_name.get(som_lang::PRELUDE_MODULE).copied();
        !self.with_reexports(self.all[here].iter().copied().chain(prelude)).contains(&module)
    }

    /// `modules`, each followed by what it passes on through `pub use`, and what those pass
    /// on, each once: a module passing on one that passes it back stops there.
    fn with_reexports(&self, modules: impl Iterator<Item = ModuleId>) -> Vec<ModuleId> {
        let mut seen = Vec::new();
        let mut todo: Vec<ModuleId> = modules.collect();
        todo.reverse();
        while let Some(m) = todo.pop() {
            if seen.contains(&m) {
                continue;
            }
            seen.push(m);
            todo.extend(self.reexports[m].iter().rev());
        }
        seen
    }

    /// Room for the modules of the units from `from` on, which it now knows the libraries of.
    fn grow(&mut self, ast: &Ast, from: UnitId) {
        for unit in from..=ast.unit {
            let count = ast.modules.slots_of(unit);
            self.items.grow(unit, count);
            self.imports.grow(unit, count);
            self.all.grow(unit, count);
            self.reexports.grow(unit, count);
            self.aliases.grow(unit, count);
            self.variant_names.grow(unit, count);
            self.declared.grow(unit, count);
        }
        // A library's module, `c`, is named only where its `extern "c"` is written.
        let modules = ast.modules.iter_with_ids().filter(|(m, _)| m.unit() >= from);
        for (m, module) in modules {
            for item in &module.items {
                if let Item::Extern(block) = item
                    && let (Some(library), Some(lib)) = (&block.library, block.module)
                {
                    self.libraries.insert(lib, library.as_str().into());
                    self.declared[m].insert(lib);
                }
            }
        }
    }
}

/// Where the code being resolved is: what's in scope there.
#[derive(Default)]
struct Context<'a> {
    module: ModuleId,
    /// Local scopes of the function being resolved, innermost last.
    scopes: Vec<HashMap<&'a str, DefId>>,
    /// The modules `use`d inside the blocks being resolved, with how many scopes deep each
    /// `use` is: gone when its block ends.
    block_imports: Vec<BlockImport>,
    type_params: Vec<(&'a str, DefId)>,
    /// Types named inside a trait or impl block besides its parameters: `Self`, and its
    /// associated types.
    block_types: Vec<(&'a str, DefId)>,
    /// The type whose impl block is being resolved: what its members' privacy is to.
    owner: Option<DefId>,
    /// Resolving a `@const` inside a function: how many scopes were open where it starts.
    /// Its value can't name the locals in those, only its own.
    const_depth: Option<usize>,
    /// Resolving an `@if`'s condition, where a type can be compared with another: `T == f32`.
    settled_condition: bool,
    /// Resolving the body of one of the functions the compiler makes, where `@builtin` can be.
    in_builtin: bool,
    /// The anonymous functions being resolved, innermost last, each with how many scopes were
    /// open where it starts: a variable from one of those, it captures.
    closures: Vec<(som_ast::Id<som_ast::Expr>, usize)>,
}

struct Resolver<'a> {
    ast: &'a Ast,
    names: Names,
    errors: Vec<ResolveError>,
    modules: Modules,
    cx: Context<'a>,
    from: From,
    /// The alias the last path looked up named its struct through, if it did.
    through_alias: Cell<Option<DefId>>,
    /// `test::return`: the alias made of the type each part is written with.
    parts: HashMap<som_ast::Id<som_ast::TypeExpr>, DefId>,
}

impl<'a> Resolver<'a> {
    fn define_at(&mut self, name: &Ident, kind: DefKind, module: ModuleId) -> DefId {
        self.names
            .define(&name.name, kind, name.span.clone(), module)
    }

    fn define(&mut self, name: &Ident, kind: DefKind) -> DefId {
        self.define_at(name, kind, self.cx.module)
    }

    fn duplicate(&mut self, name: &Ident, previous: DefId) {
        self.errors.push(ResolveError::DuplicateDefinition {
            name: name.name.to_string(),
            span: name.span.clone(),
            previous: self.names.def(previous).span.clone(),
        });
    }

    fn bind(&mut self, name: &'a Ident, def: DefId) {
        (self.cx.scopes.last_mut())
            .expect("inside a scope")
            .insert(&name.name, def);
    }

    fn in_scope(&mut self, f: impl FnOnce(&mut Self)) {
        self.cx.scopes.push(HashMap::new());
        f(self);
        self.pop_scope();
    }

    /// Ends the innermost scope, and what its `use`s brought in.
    fn pop_scope(&mut self) {
        self.cx.scopes.pop();
        let depth = self.cx.scopes.len();
        self.cx.block_imports.retain(|b| b.depth <= depth);
    }
}

/// Where it's written.
impl som_base::units::InUnit for Site {
    fn in_unit(&self) -> UnitId {
        match self.of {
            SiteOf::Stmts(id) => id.unit(),
            SiteOf::Fields(id) | SiteOf::Arms(id) => id.unit(),
        }
    }
}
