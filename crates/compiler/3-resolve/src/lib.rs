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
mod suggest;
pub mod visibility;

pub use consts::const_runs_code;
pub use error::ResolveError;
pub use names::{Def, DefId, DefKind, ImplDef, Names};

use som_ast::{Ast, Ident, Item, UnitId};
use som_base::message::{self, Part};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

pub fn resolve(ast: &Ast) -> (Names, Vec<ResolveError>) {
    let (resolved, errors) = resolve_unit(ast);
    (resolved.names, errors)
}

/// Name resolution kept, for a program loaded after it to continue from
/// ([`resolve_after`]): the standard library's, done once.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Resolved {
    pub names: Names,
    modules: Modules,
    /// What's after it: the next unit, and the next module.
    next: From,
}

/// What's resolved now: the units from `unit` on, and the modules from `modules` on. What's
/// before was resolved before, unit by unit.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default)]
struct From {
    unit: UnitId,
    modules: usize,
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
    module: usize,
    scopes: Vec<Vec<(Box<str>, DefId)>>,
    block_imports: Vec<(usize, usize)>,
    type_params: Vec<(Box<str>, DefId)>,
    block_types: Vec<(Box<str>, DefId)>,
    owner: Option<DefId>,
    const_depth: Option<usize>,
    closures: Vec<(som_ast::Id<som_ast::Expr>, usize)>,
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
        modules.grow(ast, from.modules);
        Resolver {
            ast,
            names,
            errors: Vec::new(),
            modules,
            cx: Context::default(),
            through_alias: Cell::new(None),
            from,
        }
    }

    fn run(mut self, base: Option<&'a Resolved>) -> (Resolved, Vec<ResolveError>) {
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
                modules: self.ast.modules.len(),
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

/// What's known about each module, by index into `ast.modules`. Owned, so it's kept with
/// [`Resolved`] for a program resolved after the standard library.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct Modules {
    by_name: HashMap<Box<str>, usize>,
    /// Its functions, structs, traits, aliases and constants, by name.
    items: Vec<HashMap<Box<str>, DefId>>,
    /// The modules it `use`s, in order.
    imports: Vec<Vec<usize>>,
    /// The modules it `pub use`s: seen, wherever it is, as if their items were its own.
    reexports: Vec<Vec<usize>>,
    /// Its enums' variant names. A bare name in a pattern that's one of those, here or in a
    /// module this one uses, is that variant rather than a new binding.
    variant_names: Vec<HashSet<Box<str>>>,
    /// Libraries' modules → the library: `c` for `c::puts`.
    libraries: HashMap<usize, Box<str>>,
    /// The libraries' modules it has an `extern` for, which it can name.
    declared: Vec<HashSet<usize>>,
}

impl Modules {
    /// `modules`, each followed by what it passes on through `pub use`, and what those pass
    /// on, each once: a module passing on one that passes it back stops there.
    fn with_reexports(&self, modules: impl Iterator<Item = usize>) -> Vec<usize> {
        let mut seen = Vec::new();
        let mut todo: Vec<usize> = modules.collect();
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

    /// Room for the modules from `from` on, which it now knows the libraries of.
    fn grow(&mut self, ast: &Ast, from: usize) {
        let count = ast.modules.len();
        self.items.resize(count, HashMap::new());
        self.imports.resize(count, Vec::new());
        self.reexports.resize(count, Vec::new());
        self.variant_names.resize(count, HashSet::new());
        self.declared.resize(count, HashSet::new());
        // A library's module, `c`, is named only where its `extern "c"` is written.
        for (m, module) in ast.modules.iter().enumerate().skip(from) {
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
    module: usize,
    /// Local scopes of the function being resolved, innermost last.
    scopes: Vec<HashMap<&'a str, DefId>>,
    /// The modules `use`d inside the blocks being resolved, with how many scopes deep each
    /// `use` is: gone when its block ends.
    block_imports: Vec<(usize, usize)>,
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
}

impl<'a> Resolver<'a> {
    fn define_at(&mut self, name: &Ident, kind: DefKind, module: usize) -> DefId {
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
        self.cx.block_imports.retain(|&(d, _)| d <= depth);
    }
}
