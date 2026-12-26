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
pub use walk::{Child, runs};

pub use som_base::{Arena, Id, Source, Span, UnitId};

use std::collections::HashSet;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::Arc;

/// See [`Ast::system`].
pub type SystemCondition = Arc<dyn Fn(&Ast, Id<Expr>) -> Option<bool> + Send + Sync>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Default, som_base::units::Units)]
pub struct Ast {
    /// The unit being compiled: the nodes added now are its, numbered within it. The earlier
    /// units' are only read.
    #[units(keep)]
    pub unit: UnitId,
    pub modules: Arena<Module>,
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
    /// The body of each `@parallel for`, a closure in the call it's read as.
    pub parallel_bodies: std::collections::HashSet<Id<Expr>>,
    /// `@if`s on the target's system, decided while loading: whether the first branch is
    /// the one compiled. The other is never resolved, so it can name what only exists on
    /// other systems.
    pub decided: std::collections::HashMap<Id<Stmt>, bool>,
    /// `@if GPU`s: whether the first branch is the GPU's. Both branches are resolved and
    /// checked; a function compiled for the GPU (for a shader) takes the GPU's, and the
    /// program on the CPU the other.
    pub gpu_ifs: std::collections::HashMap<Id<Stmt>, bool>,
    /// `@if PROFILING`s: whether the first branch is the one for `--profile`. Both are
    /// resolved and checked, so the standard library is checked once for both; lowering
    /// takes one, as [`Ast::profiling`] says.
    pub profiling_ifs: std::collections::HashMap<Id<Stmt>, bool>,
    /// `@if GPU_SUPPORTS_RAY_QUERIES`s: whether the first branch is the one for a GPU with
    /// ray queries. Both are resolved and checked; a shader's copy for such a GPU takes it,
    /// and every other copy, the CPU's too, the other.
    pub ray_query_ifs: std::collections::HashMap<Id<Stmt>, bool>,
    /// Whether the program is built with `--profile`: set by whoever loads it.
    #[serde(skip)]
    #[units(keep)]
    pub profiling: bool,
    /// `--profile=<pattern>`: only what's named with it is timed, and only those shaders count
    /// their loops. Set by whoever loads it.
    #[serde(skip)]
    #[units(keep)]
    pub profile_only: Option<String>,
    /// Whether the program is built with `--check-proofs`: set by whoever loads it.
    #[serde(skip)]
    #[units(keep)]
    pub check_proofs: bool,
    /// Whether its `@draft`s are proven as anything else is, `--strict`: set by whoever
    /// checks it.
    #[serde(skip)]
    #[units(keep)]
    pub strict: bool,
    /// Whether a top-level `@if`'s condition holds on the system the program is built for,
    /// or `None` if it asks anything else: set by whoever loads the program. The branch it
    /// leaves out is never parsed.
    /// Not written with the rest: made again for the system when it's read.
    #[serde(skip)]
    #[units(keep)]
    pub system: Option<SystemCondition>,
    /// The units before this one were checked on their own before the program was loaded after
    /// them: the standard library and the libraries. See [`Ast::is_precompiled`].
    #[units(keep)]
    pub precompiled: UnitId,
    /// Written out once every module is loaded (`som_parser::expand_reflected`).
    #[units(keep)]
    pub reflected: Vec<Reflected>,
    /// The `@for`s among items, fields, variants and members over something worked out while
    /// compiling, `@for c in @columns("a.csv") { … }`, in the order they're parsed.
    #[serde(skip)]
    #[units(keep)]
    pub loops: Vec<Loop>,
    /// What each of those goes through, once it's worked out: set by whoever loads the
    /// program, which is loaded again with it.
    #[serde(skip)]
    #[units(keep)]
    pub elements: std::collections::HashMap<LoopAt, Vec<Element>>,
    /// Those over a generic `T`, kept once written out: a unit loaded later adds its own
    /// structs' copies (`som_parser::expand_for_new_structs`).
    pub generic_reflected: Vec<Reflected>,
    /// The bodies of those written out, with the module each is written in: an arm in one,
    /// written for every type, may be one some types never reach.
    pub reflected_bodies: Vec<(ModuleId, som_base::Span)>,
    /// `@for f in T { … }` over a generic `T`, among statements: written out for every
    /// struct, each instance of the function picking its copy.
    #[units(elements)]
    pub per_type: std::collections::HashMap<Id<Stmt>, PerType>,
    /// `match v { @for (i, k) in T { k => i, } }` over a generic `T`: the whole `match`
    /// written out for every enum, each instance picking its copy.
    #[units(elements)]
    pub per_type_matches: std::collections::HashMap<Id<Expr>, PerType>,
    /// `T { @for f in T { f: …, } }` over a generic `T`: the constructor written out for every
    /// struct, each instance picking its copy.
    #[units(elements)]
    pub per_type_constructs: std::collections::HashMap<Id<Expr>, PerType>,
    /// Each of those copies, and the struct it makes: found by itself, not by its name, which
    /// where it's written may not see.
    pub constructs_of: std::collections::HashMap<Id<Expr>, Id<Struct>>,
    /// `Jump(address: 16)`: a variant made by its fields' names, written as a call is. Only a
    /// variant is, not a function.
    pub named_calls: std::collections::HashSet<Id<Expr>>,
    /// `0usize`, `1.5f32`: a number with its type right after it, a `Cast` of the number that
    /// is of that type rather than converted to it, so `300u8` doesn't fit.
    pub typed_numbers: std::collections::HashSet<Id<Expr>>,
    /// `(w: 640, h: 480)`: a tuple made with names for its values, those names.
    pub tuple_names: std::collections::HashMap<Id<Expr>, Vec<Ident>>,
    /// `s.make<i32>()`: a method call's type arguments, written out.
    pub method_type_args: std::collections::HashMap<Id<Expr>, Vec<Id<TypeExpr>>>,
    /// `call<T>` named as a value, not called: the type arguments of the function it is, written out.
    pub value_type_args: std::collections::HashMap<Id<Expr>, Vec<Id<TypeExpr>>>,
    /// `(a + b)`: the parentheses around an expression, which leave no node of their own.
    /// Innermost first: `((x))` has two.
    pub parens: std::collections::HashMap<Id<Expr>, Vec<Span>>,
    /// The `;`s that change nothing: what's after it starts a statement anyway, on a line of
    /// its own or as the `}`.
    pub needless_semicolons: Vec<Semicolon>,
    /// The `,`s in a list that change nothing: the next item starts on a line of its own, or
    /// the list's closing bracket comes next.
    pub needless_commas: Vec<Semicolon>,
    /// `///` comments nothing takes as its documentation: above a statement, or at the end
    /// of a block or the file.
    pub stray_docs: Vec<Semicolon>,
    /// The branches of a top-level `@if` left unread for the system the program is built
    /// for: what's named there isn't seen, but another system's build has it.
    pub skipped: Vec<Semicolon>,
    /// The branches of a top-level `@if` that were read, for the system the program is built
    /// for: what's in one exists only on the systems it's for.
    pub item_branches: Vec<ItemBranch>,
}

/// A branch of a top-level `@if`, and what chose it.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ItemBranch {
    pub unit: UnitId,
    /// From its `{` to its `}`.
    pub span: Span,
    /// Each condition up to it, and whether it holds there: those before an `else` don't.
    pub conditions: Vec<(Id<Expr>, bool)>,
}

impl som_base::units::InUnit for ItemBranch {
    fn in_unit(&self) -> UnitId {
        self.unit
    }
}

/// Which `@for` it is: where what it goes through is written, and which of those written there,
/// since an `@for` in another's body is one in each copy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LoopAt {
    pub file: String,
    pub offset: usize,
    pub copy: usize,
}

#[derive(Clone)]
pub struct Loop {
    pub at: LoopAt,
    /// What it goes through, as a constant without a name.
    pub list: Id<Const>,
    /// Whether it's written out: [`Ast::elements`] has what it goes through.
    pub written: bool,
}

/// One value an `@for` goes through, worked out while compiling.
#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    Text(String),
    /// A number, `true` or `false`, as it's written.
    Literal(String),
    /// A struct's or a tuple's fields.
    Fields(Vec<(String, Element)>),
}

/// A `;`, a `,`, a `///` comment or a skipped branch, and which unit's code it's in.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Semicolon {
    pub unit: UnitId,
    pub span: Span,
}

impl som_base::units::InUnit for Semicolon {
    fn in_unit(&self) -> UnitId {
        self.unit
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct PerType {
    pub of: Path,
    pub arms: Vec<(Id<Struct>, Id<Expr>)>,
}

/// `@for (i, v) in Kind { v => i, }` over an enum's variants, or `@for f in Point { … }` over
/// a struct's fields.
/// What an `@for` over a type goes through.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Walk {
    /// `@for f in T`: its fields, or an enum's variants.
    Fields,
    /// `@for f in @leaves(T)`: into the fields of the program's own structs too.
    Leaves,
    /// `@for t in @itself(T)`: one copy, for the type itself.
    Itself,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Reflected {
    pub module: ModuleId,
    /// `v`, or `(i, v)`.
    pub names: Vec<Ident>,
    pub of: Path,
    /// What it goes through: the fields, with `@leaves(T)` those of the program's own structs too, or with `@itself(T)` the type alone.
    pub walk: Walk,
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
}

/// A module: which unit loaded it, and which of its modules it is.
pub type ModuleId = Id<Module>;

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
        let modules: Vec<ModuleId> = (self.modules.iter_with_ids())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, _)| id)
            .collect();
        for id in modules {
            for item in &mut self.modules[id].items {
                match item {
                    Item::Impl(block) => settle(&mut block.generics),
                    Item::Alias(alias) => settle(&mut alias.generics),
                    _ => {}
                }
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

    /// `""` of `about: string = ""`: a field's or parameter's default, kept as `default`, as
    /// written, on one line.
    pub fn default_text(&self, default: Id<Func>) -> Option<String> {
        let text = self.exprs.span(self.funcs[default].body?).get_text();
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    pub fn add_module(&mut self, name: impl Into<Box<str>>, path: PathBuf) -> ModuleId {
        self.modules.alloc(Module {
            name: name.into(),
            path,
            items: Vec::new(),
            files: Vec::new(),
            block_uses: Vec::new(),
            unit: "".into(),
        })
    }

    /// Starts the next unit, after the ones it has: the nodes added from now on are its.
    pub fn start_unit(&mut self) -> UnitId {
        let unit = self.unit + 1;
        self.unit = unit;
        self.funcs.start_unit(unit);
        self.structs.start_unit(unit);
        self.exprs.start_unit(unit);
        self.stmts.start_unit(unit);
        self.types.start_unit(unit);
        self.patterns.start_unit(unit);
        self.traits.start_unit(unit);
        self.consts.start_unit(unit);
        self.modules.start_unit(unit);
        unit
    }

    /// The first module `which` holds for.
    pub fn module_where(&self, which: impl Fn(&Module) -> bool) -> Option<ModuleId> {
        (self.modules.iter_with_ids()).find_map(|(id, m)| which(m).then_some(id))
    }

    /// The program's own top module: the one with no name. The standard library is loaded
    /// before it, so it isn't the first.
    pub fn root_module(&self) -> ModuleId {
        (self.modules.iter_with_ids())
            .find(|(_, m)| m.name.is_empty())
            .map_or(Id::new(0), |(id, _)| id)
    }

    /// Whether `module` is part of a unit checked before the program, on its own: the
    /// standard library, unless it's the program, and the libraries the program was loaded
    /// after. Only what the program reaches of it is lowered, and none of it proven or
    /// borrow-checked again.
    pub fn is_precompiled(&self, module: ModuleId) -> bool {
        module.unit() < self.precompiled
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

/// What a path is when an `@for` wrote it, which means it wherever the `@for`'s body is, where its name may not be in scope.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// Variant `index` of the enum `strukt`.
    Variant { strukt: Id<Struct>, index: usize },
    /// An attribute's value, [`Attribute::value`].
    Attribute(Id<Func>),
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<Ident>,
    /// What it is, if an `@for` wrote it: a variant's segment is its name, which is all a pattern goes by.
    #[serde(default)]
    pub written: Option<Written>,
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

/// A copy is the unit's its expression is: a unit loaded later writes out an earlier unit's
/// `@for` for its own structs.
impl som_base::units::UnitList for PerType {
    fn part(&self, unit: UnitId) -> Option<Self> {
        let arms: Vec<_> = self.arms.iter().filter(|(_, e)| e.unit() == unit).copied().collect();
        (!arms.is_empty()).then(|| PerType {
            of: self.of.clone(),
            arms,
        })
    }

    fn append(&mut self, other: Self) {
        self.arms.extend(other.arms);
    }
}

/// Where it's written.
impl som_base::units::InUnit for Reflected {
    fn in_unit(&self) -> UnitId {
        self.module.unit()
    }
}
