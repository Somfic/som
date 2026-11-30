//! The syntax tree, exactly as written. Later passes keep what they work out in their own
//! side tables, keyed by `Id`.

mod dump;
mod expr;
mod flow;
mod item;
mod nodes;
mod ops;
mod ty;
mod walk;
mod written;

pub use expr::*;
pub use flow::{Flow, Settled};
pub use item::*;
pub use nodes::Nodes;
pub use ty::*;
pub use walk::Child;

pub use som_base::{Id, Source, Span, UnitId};

use std::collections::HashSet;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::Arc;

/// See [`Ast::system`].
pub type SystemCondition = Arc<dyn Fn(&Ast, Id<Expr>) -> Option<bool> + Send + Sync>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct Ast {
    /// The unit being compiled: the nodes added now are its, numbered within it. The earlier
    /// units' are only read.
    pub unit: UnitId,
    pub modules: Vec<Module>,
    pub funcs: Nodes<Func>,
    pub structs: Nodes<Struct>,
    pub exprs: Nodes<Expr>,
    pub stmts: Nodes<Stmt>,
    pub types: Nodes<TypeExpr>,
    pub patterns: Nodes<Pattern>,
    pub traits: Nodes<Trait>,
    pub consts: Nodes<Const>,
    /// Statements that were a block's last line without a `;`, where the block's value isn't
    /// used: `end_drawing()` in `while … { begin_drawing(); end_drawing() }`.
    pub unterminated: std::collections::HashSet<Id<Stmt>>,
    /// The functions of `extern "wgsl"` blocks: WGSL's built-ins, which only the GPU has.
    pub gpu_builtins: std::collections::HashSet<Id<Func>>,
    /// The functions of `extern "….js"` blocks: JavaScript's, which only the web has.
    pub js_funcs: std::collections::HashSet<Id<Func>>,
    /// `@for` and `@if`: settled while compiling.
    pub settled: std::collections::HashSet<Id<Stmt>>,
    /// `@if`s on the target's system, decided while loading: whether the first branch is
    /// the one compiled. The other is never resolved, so it can name what only exists on
    /// other systems.
    pub decided: std::collections::HashMap<Id<Stmt>, bool>,
    /// `@if GPU`s: whether the first branch is the GPU's. Both branches are resolved and
    /// checked; a function compiled for the GPU (for a shader) takes the GPU's, and the
    /// program on the CPU the other.
    pub gpu_ifs: std::collections::HashMap<Id<Stmt>, bool>,
    /// Whether a top-level `@if`'s condition holds on the system the program is built for,
    /// or `None` if it asks anything else: set by whoever loads the program. The branch it
    /// leaves out is never parsed.
    /// Not written with the rest: made again for the system when it's read.
    #[serde(skip)]
    pub system: Option<SystemCondition>,
    /// How many of its first modules were checked as units of their own before the program
    /// was loaded after them: the standard library's and the libraries'. See
    /// [`Ast::is_precompiled`].
    pub precompiled: usize,
    /// Written out once every module is loaded (`som_parser::expand_reflected`).
    pub reflected: Vec<Reflected>,
    /// Those over a generic `T`, kept once written out: a unit loaded later adds its own
    /// structs' copies (`som_parser::expand_for_new_structs`).
    pub generic_reflected: Vec<Reflected>,
    /// The bodies of those written out: an arm in one, written for every type, may be one
    /// some types never reach.
    pub reflected_bodies: Vec<som_base::Span>,
    /// `@for f in T { … }` over a generic `T`, among statements: written out for every
    /// struct, each instance of the function picking its copy.
    pub per_type: std::collections::HashMap<Id<Stmt>, PerType>,
    /// `match v { @for (i, k) in T { k => i, } }` over a generic `T`: the whole `match`
    /// written out for every enum, each instance picking its copy.
    pub per_type_matches: std::collections::HashMap<Id<Expr>, PerType>,
    /// `T { @for f in T { f: …, } }` over a generic `T`: the constructor written out for every
    /// struct, each instance picking its copy.
    pub per_type_constructs: std::collections::HashMap<Id<Expr>, PerType>,
    /// Each of those copies, and the struct it makes: found by itself, not by its name, which
    /// where it's written may not see.
    pub constructs_of: std::collections::HashMap<Id<Expr>, Id<Struct>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct PerType {
    pub of: Path,
    pub arms: Vec<(Id<Struct>, Id<Expr>)>,
}

/// `@for (i, v) in Kind { v => i, }` over an enum's variants, or `@for f in Point { … }` over
/// a struct's fields.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Reflected {
    pub module: usize,
    /// `v`, or `(i, v)`.
    pub names: Vec<Ident>,
    pub of: Path,
    /// `@for f in @leaves(T)`: into the fields of the program's own structs too.
    pub leaves: bool,
    /// In an implementation for every `T` whose fields are bound with `@pub_fields`: only
    /// the fields seen from here.
    pub seen_only: bool,
    /// Between the braces.
    pub body: Span,
    pub into: ReflectedInto,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub enum ReflectedInto {
    Arms {
        expr: Id<Expr>,
        at: usize,
    },
    /// In place of `stmt`, which stands for it until it's written out.
    Stmts {
        stmt: Id<Stmt>,
    },
    /// Among constructor `expr`'s fields, before the one at `at`: `f: …,` for each field.
    Fields {
        expr: Id<Expr>,
        at: usize,
    },
}

/// The `.som` files in one directory, named by the `use` path that loaded it. A program
/// parsed from a single source has one module with an empty name.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Module {
    pub name: Box<str>,
    pub path: PathBuf,
    pub items: Vec<Item>,
    #[serde(with = "som_base::sources::list")]
    pub files: Vec<Arc<Source>>,
    /// Loaded like its own `use`s.
    pub block_uses: Vec<Path>,
    /// What it's compiled as part of: [`STD_UNIT`] for the standard library, a library's
    /// name for one of its modules, and empty for the program's own.
    pub unit: Box<str>,
    /// The unit it was loaded in, which its items are numbered in.
    pub loaded_in: UnitId,
}

/// How far each of an [`Ast`]'s arenas reached at some point: what was there then has ids
/// below these. The standard library's nodes, loaded first, are those below its mark.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub modules: usize,
    pub funcs: usize,
    pub structs: usize,
    pub exprs: usize,
    pub stmts: usize,
    pub types: usize,
    pub patterns: usize,
    pub traits: usize,
    pub consts: usize,
}

/// The [`Module::unit`] of the standard library's modules, and of the built-in types.
pub const STD_UNIT: &str = "som";

impl Ast {
    /// `S: FileState` where `FileState` is an enum whose variants hold nothing, not a trait:
    /// a value parameter of that type, as `N: usize` is, whose value is one of its variants,
    /// `File<Open>`. Settled once, before names are resolved, by the names declared.
    pub fn settle_enum_value_params(&mut self, from: UnitId) {
        let plain_enums: HashSet<Box<str>> = (self.structs.iter())
            .filter(|(_, s)| s.is_enum() && s.payload().next().is_none())
            .map(|(_, s)| s.name.name.clone())
            .collect();
        let traits: HashSet<Box<str>> = self
            .traits
            .iter()
            .map(|(_, t)| t.name.name.clone())
            .collect();
        let settle = |generics: &mut Vec<Generic>| {
            for generic in generics {
                let [bound] = &generic.bounds[..] else {
                    continue;
                };
                let name = &bound
                    .trait_
                    .segments
                    .last()
                    .expect("a path has a name")
                    .name;
                let enum_named = bound.args.is_empty()
                    && bound.assoc.is_empty()
                    && bound.on == BoundOn::Type
                    && plain_enums.contains(name)
                    && !traits.contains(name);
                if generic.ty.is_none() && enum_named {
                    generic.ty = bound.as_type;
                    generic.bounds.clear();
                }
            }
        };
        // The units checked before are settled already, and only read.
        let structs: Vec<Id<Struct>> = (self.structs.iter())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, _)| id)
            .collect();
        for id in structs {
            settle(&mut self.structs.get_mut(id).generics);
        }
        let funcs: Vec<Id<Func>> = (self.funcs.iter())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, _)| id)
            .collect();
        for id in funcs {
            settle(&mut self.funcs.get_mut(id).generics);
        }
        let traits: Vec<Id<Trait>> = (self.traits.iter())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, _)| id)
            .collect();
        for id in traits {
            settle(&mut self.traits.get_mut(id).generics);
        }
        let modules = self.modules.iter_mut().filter(|m| m.loaded_in >= from);
        for item in modules.flat_map(|m| &mut m.items) {
            match item {
                Item::Impl(block) => settle(&mut block.generics),
                Item::Alias(alias) => settle(&mut alias.generics),
                _ => {}
            }
        }
    }

    /// Whether methods `a` and `b` are one a trait declares and one an implementation writes
    /// for it: named alike, both properties or neither, and taking as many parameters, which
    /// is what tells a trait's overloads apart.
    pub fn same_method(&self, a: Id<Func>, b: Id<Func>) -> bool {
        let (a, b) = (&self.funcs[a], &self.funcs[b]);
        a.name.name == b.name.name && a.prop == b.prop && a.params.len() == b.params.len()
    }

    pub fn add_module(&mut self, name: impl Into<Box<str>>, path: PathBuf) -> usize {
        self.modules.push(Module {
            name: name.into(),
            path,
            items: Vec::new(),
            files: Vec::new(),
            block_uses: Vec::new(),
            unit: "".into(),
            loaded_in: self.unit,
        });
        self.modules.len() - 1
    }

    /// Starts the next unit, after the ones it has: the nodes added from now on are its.
    pub fn start_unit(&mut self) -> UnitId {
        let unit = self.funcs_units() as UnitId;
        self.unit = unit;
        self.funcs.start_unit(unit);
        self.structs.start_unit(unit);
        self.exprs.start_unit(unit);
        self.stmts.start_unit(unit);
        self.types.start_unit(unit);
        self.patterns.start_unit(unit);
        self.traits.start_unit(unit);
        self.consts.start_unit(unit);
        unit
    }

    /// How many units it has nodes of, the one being compiled among them.
    fn funcs_units(&self) -> usize {
        self.unit as usize + 1
    }

    /// Where each arena reaches now.
    pub fn mark(&self) -> Mark {
        Mark {
            modules: self.modules.len(),
            funcs: self.funcs.len(),
            structs: self.structs.len(),
            exprs: self.exprs.len(),
            stmts: self.stmts.len(),
            types: self.types.len(),
            patterns: self.patterns.len(),
            traits: self.traits.len(),
            consts: self.consts.len(),
        }
    }

    /// The program's own top module: the one with no name. The standard library is loaded
    /// before it, so it isn't the first.
    pub fn root_module(&self) -> usize {
        (self.modules.iter())
            .position(|m| m.name.is_empty())
            .unwrap_or(0)
    }

    /// Whether `module` is part of a unit checked before the program, on its own: the
    /// standard library, unless it's the program, and the libraries the program was loaded
    /// after. Only what the program reaches of it is lowered, and none of it proven or
    /// borrow-checked again.
    pub fn is_precompiled(&self, module: usize) -> bool {
        module < self.precompiled
            || (*self.modules[module].unit == *STD_UNIT
                && *self.modules[self.root_module()].unit != *STD_UNIT)
    }

    /// And whether any block links libc.
    pub fn extern_libraries(&self) -> (Vec<String>, bool) {
        let mut libraries = Vec::new();
        let mut needs_libc = false;
        for item in self.modules.iter().flat_map(|m| &m.items) {
            if let Item::Extern(block) = item {
                match &block.library {
                    Some(lib) => libraries.push(lib.clone()),
                    None => needs_libc = true,
                }
            }
        }
        (libraries, needs_libc)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Ident {
    pub name: Box<str>,
    pub span: Span,
}

impl Display for Ident {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<Ident>,
}

impl Path {
    pub fn name(&self) -> &Ident {
        self.segments.last().expect("paths are never empty")
    }

    pub fn qualifier(&self) -> &[Ident] {
        &self.segments[..self.segments.len() - 1]
    }

    pub fn span(&self) -> Span {
        let first = &self.segments[0].span;
        first.merge(&self.name().span)
    }

    /// `usize::MAX`, `i32::MIN`, and its value: for `usize` and `isize`, as 64 bits (C writes
    /// theirs as the target's), and `u128::MAX` as the `i128` with the same bits, `-1`.
    pub fn int_limit(&self) -> Option<(Primitive, i128)> {
        let [ty, limit] = self.segments.as_slice() else {
            return None;
        };
        let primitive = Primitive::from_name(&ty.name)?;
        let int = primitive.int()?;
        match &*limit.name {
            "MIN" => Some((primitive, int.min())),
            "MAX" => Some((primitive, int.max() as i128)),
            _ => None,
        }
    }
}

impl Display for Path {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, segment) in self.segments.iter().enumerate() {
            if i > 0 {
                f.write_str("::")?;
            }
            f.write_str(&segment.name)?;
        }
        Ok(())
    }
}
