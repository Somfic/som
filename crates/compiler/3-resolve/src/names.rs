use som_ast::{Ast, Expr, Func, Id, Pattern, Span, Stmt, Struct, Trait, TypeExpr, UnitId};
use som_ast::ModuleId;
use som_base::{Arena, PerId};
use som_lang::{BuiltinFunc, LangFunc, LangStruct, LangTrait};
use std::collections::{HashMap, HashSet};

/// A definition: anything a name can refer to.
pub type DefId = Id<Def>;

/// An `impl` block: which unit's, and which of its blocks it is.
pub type ImplId = Id<ImplDef>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum DefKind {
    Func(Id<Func>),
    /// A built-in type with methods of its own: `i32` in `impl i32 { … }`.
    Primitive(som_ast::Primitive),
    /// `*T`, whose methods are in the standard library: `impl *T where T { … }`.
    Ptr,
    /// `*[T]`, whose methods are in the standard library: `impl *[T] where T { … }`.
    PtrSlice,
    /// A struct, or an enum.
    Struct(Id<Struct>),
    /// The `index`th variant of enum `strukt`: `Shape::Circle`.
    Variant {
        strukt: Id<Struct>,
        index: usize,
    },
    /// A name a `match` arm's pattern binds: `r` in `Circle(r) => …`.
    Binding(Id<Pattern>),
    Trait(Id<Trait>),
    /// `type Vector3 = Vector<3, f32>;`: another name for the type `ty` describes.
    Alias {
        ty: Id<TypeExpr>,
    },
    /// `type Color = distinct Vec3;`: a type of its own, made the same way as `ty`.
    Distinct {
        ty: Id<TypeExpr>,
    },
    /// The `index`th generic parameter of a type alias: `T` in `type Vector3<T> = Vector<3, T>`.
    AliasParam {
        index: usize,
        value: bool,
    },
    /// The `index`th associated type of a trait: `Item` in `trait Iterator { type Item; }`.
    AssocType {
        trait_: Id<Trait>,
        index: usize,
    },
    /// The `index`th generic parameter of impl block `impl_` (see `Names::impls`), as its
    /// target and associated types are written: `T` in `impl Iterator for ListIntoIter`.
    ImplParam {
        impl_: ImplId,
        index: usize,
        value: bool,
    },
    /// A trait's own `Self` (`index` 0) or `index - 1`th generic parameter, as its
    /// parameters' defaults name them: `Self` in `trait Add<Other = Self>`.
    TraitParam {
        trait_: Id<Trait>,
        index: usize,
    },
    /// `Self` inside impl block `impl_`: its target type.
    SelfType {
        impl_: ImplId,
    },
    /// The `index`th associated type impl block `impl_` says: `Item` in `type Item = &T;`.
    ImplType {
        impl_: ImplId,
        index: usize,
    },
    Param {
        func: Id<Func>,
        index: usize,
    },
    Local(Id<Stmt>),
    /// `@const W = 60;`: a value known while compiling.
    Const(Id<som_ast::Const>),
    /// A variable declared by an `out name` argument.
    Out(Id<Expr>),
    /// `result` in function `func`'s `@contract`: what it gives.
    Result(Id<Func>),
    /// `i` in `@contract kernel(i) => i < items.len` above function `func`: the `index`th
    /// value a parameter of it that's a function is called with.
    CalledWith { func: Id<Func>, index: usize },
    /// The `index`th generic parameter of `func`, as in `fn id<T>(x: T) -> T`. A `value`
    /// parameter, `N` in `fn sum<N: usize>(xs: [i32; N])`, stands for a value, not a type.
    TypeParam {
        func: Id<Func>,
        index: usize,
        value: bool,
    },
    /// The `index`th generic parameter of a struct, as in `struct Pair<T>`, or a value
    /// parameter, as in `struct Buffer<N: usize>`.
    StructParam {
        strukt: Id<Struct>,
        index: usize,
        value: bool,
    },
    /// An anonymous function, `n => *n > limit`: its type is its own, holding its captures.
    Closure(Id<Expr>),
    /// The `index`th parameter of anonymous function `closure`: `n` in `n => *n > limit`.
    ClosureParam {
        closure: Id<Expr>,
        index: usize,
    },
}

impl DefKind {
    /// Whether this names a variable: a local, a parameter, or a binding.
    pub fn is_variable(&self) -> bool {
        matches!(
            self,
            DefKind::Local(_)
                | DefKind::Param { .. }
                | DefKind::Out(_)
                | DefKind::Result(_)
                | DefKind::CalledWith { .. }
                | DefKind::Binding(_)
                | DefKind::ClosureParam { .. }
        )
    }

    /// Whether this names a type rather than a value or a trait.
    pub(crate) fn is_type(&self) -> bool {
        matches!(
            self,
            DefKind::Struct(_)
                | DefKind::TypeParam { .. }
                | DefKind::TraitParam { .. }
                | DefKind::StructParam { .. }
                | DefKind::AssocType { .. }
                | DefKind::ImplParam { .. }
                | DefKind::SelfType { .. }
                | DefKind::ImplType { .. }
                | DefKind::Alias { .. }
                | DefKind::Distinct { .. }
                | DefKind::AliasParam { .. }
        )
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Def {
    pub name: Box<str>,
    pub kind: DefKind,
    pub span: Span,
    /// Index into `Ast::modules` of the module this is defined in.
    pub module: ModuleId,
}

/// An `impl` block, in `Names::impls`.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ImplDef {
    pub module: ModuleId,
    /// Which of its module's items it is.
    pub item: usize,
    pub trait_: Option<DefId>,
    pub owner: Option<DefId>,
    /// Its generic parameters, as its target and associated types use them: `ImplParam`s.
    /// Each method has its own copies, first among its generics.
    pub params: Vec<DefId>,
    pub methods: Vec<Id<Func>>,
    /// The associated types it says, `ImplType`s, in the order written.
    pub types: Vec<DefId>,
    /// `impl IterRef for C where C is Index`: the parameter it's for, any type meeting its bounds.
    /// A type's own implementation of the trait comes before it.
    pub blanket: Option<DefId>,
    /// In `@for T in @Eq`: the attribute; it's only for types marked with it.
    pub attribute: Option<DefId>,
    /// Inside an `@if` there: left out where its bounds aren't met, rather than an error.
    pub optional: bool,
    /// A distinct type's `pub use Vec3::{mix, clamp};`: the methods it has of the type it's
    /// made like.
    pub uses: Vec<som_ast::Ident>,
}

/// The traits, structs and functions the language uses, where the standard library defines them.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct LangItems {
    traits: HashMap<LangTrait, DefId>,
    structs: HashMap<LangStruct, DefId>,
    funcs: HashMap<LangFunc, DefId>,
    builtins: HashMap<DefId, BuiltinFunc>,
}

/// A built-in type that can have methods of its own.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, Hash)]
enum BuiltIn {
    Primitive(som_ast::Primitive),
    /// `*T`, whatever the `T`.
    Ptr,
    /// `*[T]`, whatever the `T`.
    PtrSlice,
}

/// The result of name resolution: what every name in the program refers to.
///
/// Side tables are indexed by the AST's own ids, so the AST itself stays untouched.
#[derive(serde::Serialize, serde::Deserialize, Clone, som_base::units::Units)]
pub struct Names {
    pub defs: Arena<Def>,
    /// `Expr::Var`, `Expr::Call` and `Expr::Construct` → what their path names.
    exprs: PerId<Expr, Option<DefId>>,
    /// A bare variant that several enums in scope have, `Arm` or `Circle(2)` → those variants:
    /// the type expected there says whose.
    ambiguous_variants: HashMap<Id<Expr>, Vec<DefId>>,
    /// `TypeExpr::Named` → the struct or type parameter it names; `TypeExpr::Call` → the
    /// function it calls.
    types: PerId<TypeExpr, Option<DefId>>,
    /// `Stmt::Let` → the local it introduces.
    lets: PerId<Stmt, Option<DefId>>,
    /// `break x;` and `continue x;` → the variable of the `for` loop they name.
    loop_targets: PerId<Stmt, Option<DefId>>,
    funcs: PerId<Func, Option<DefId>>,
    params: PerId<Func, Vec<DefId>>,
    type_params: PerId<Func, Vec<DefId>>,
    aliases: Vec<DefId>,
    consts: PerId<som_ast::Const, Option<DefId>>,
    /// Constants in impl blocks, by the type they're for and their name: `f32::PI`.
    #[units(by_value)]
    assoc_consts: HashMap<(DefId, Box<str>), DefId>,
    /// The type each constant in an impl block is for.
    const_owners: HashMap<Id<som_ast::Const>, DefId>,
    alias_params: HashMap<DefId, Vec<DefId>>,
    /// Each value parameter's type as written, `ColorSpace` of `S: ColorSpace`: a struct's or a type's.
    value_types: HashMap<DefId, Id<TypeExpr>>,
    /// `test::return`, `Window::title`: each part's alias → the function or struct it's of.
    part_owners: HashMap<DefId, DefId>,
    /// `Vector3::zero()`, `Vector3 { … }`: expressions whose path names a struct through an
    /// alias → the alias, whose type the struct's value has.
    expr_aliases: HashMap<Id<Expr>, DefId>,
    struct_params: PerId<Struct, Vec<DefId>>,
    /// `@Copy @Icon("heart")` above a struct or enum: the structs and traits they are.
    attributes: PerId<Struct, Vec<DefId>>,
    /// Those above its fields.
    field_attributes: PerId<Struct, Vec<DefId>>,
    structs: PerId<Struct, Option<DefId>>,
    /// `(struct, method name)` → the method, for `impl` blocks.
    #[units(by_value)]
    methods: HashMap<(DefId, Box<str>), DefId>,
    /// `(struct, property name)` → the properties, with the impl block each is in: methods
    /// read without parentheses, named apart from methods. Impl blocks for different types of
    /// a generic struct can each have one, `x` of `Vector<2, T>` and of `Vector<3, T>`; the
    /// type checker picks the one whose block the value's type is for.
    #[units(elements)]
    props: HashMap<(DefId, Box<str>), Vec<(ImplId, DefId)>>,
    variants: PerId<Struct, Vec<DefId>>,
    /// Functions sharing a name in a module: the first one's definition → all of them, in
    /// order. A call names the first; the type checker picks the one that fits.
    #[units(elements)]
    overloads: HashMap<DefId, Vec<DefId>>,
    traits: PerId<Trait, Option<DefId>>,
    trait_types: PerId<Trait, Vec<DefId>>,
    /// Each trait's `Self`, then its generic parameters: what its defaults are written in.
    trait_params: PerId<Trait, Vec<DefId>>,
    /// `trait IndexMut: Index` → the traits it builds on.
    supers: PerId<Trait, Vec<DefId>>,
    /// Every `impl` block, in the order they're written, module by module.
    pub impls: Arena<ImplDef>,
    impl_of: HashMap<Id<Func>, ImplId>,
    bounds: HashMap<DefId, Vec<DefId>>,
    field_bounds: HashMap<DefId, Vec<(DefId, bool)>>,
    /// `P is Call<&I::Item, bool>` → the arguments given trait `Call`, for `P`.
    bound_args: HashMap<(DefId, DefId), Vec<Id<TypeExpr>>>,
    /// Functions with `@contract` → their `result`.
    results: HashMap<Id<Func>, DefId>,
    /// Functions with `@contract kernel(i) => …` → for each, in order, the parameter it's
    /// said of, by its place among them, and what it names what it's called with.
    call_facts: HashMap<Id<Func>, Vec<(Option<usize>, Vec<DefId>)>>,
    /// `I is Iterator<Item = T>` → for `(I, Iterator)`, what its associated types are: their
    /// places among the trait's, and the types written.
    assoc_bounds: HashMap<(DefId, DefId), Vec<(usize, Id<TypeExpr>)>>,
    /// Anonymous functions → their definitions, parameters, and the variables around them
    /// they read, in the order first read.
    closures: HashMap<Id<Expr>, DefId>,
    closure_params: HashMap<Id<Expr>, Vec<DefId>>,
    #[units(elements)]
    captures: HashMap<Id<Expr>, Vec<DefId>>,
    /// `F is fn(&T) -> bool` → how an `F` is called, for `F`.
    signatures: HashMap<DefId, Id<TypeExpr>>,
    /// `T::Item`, `Self::Item` → the type parameter or `Self` it's of.
    projection_bases: HashMap<Id<TypeExpr>, DefId>,
    /// `O::default()` → `O`: a call of its bound's method, with `Self` the parameter.
    called_through: HashMap<Id<Expr>, DefId>,
    #[units(keep)]
    lang: LangItems,
    /// The `@test` functions, in the order they're written.
    tests: Vec<Id<Func>>,
    /// Patterns → the name they bind, or the variant a qualified one names. A bare variant
    /// name (`Circle(r)`, `Empty`) has none: the type matched decides which enum's it is.
    patterns: PerId<Pattern, Option<DefId>>,
    /// Built-in types with methods of their own, from `impl i32 { … }`.
    #[units(by_value)]
    built_in: HashMap<BuiltIn, DefId>,
    /// Each `@for` over a generic `T`, with what's seen where it's written: a unit loaded
    /// later resolves the copies for its structs there.
    pub(crate) sites: Vec<crate::Site>,
    /// The program's own `Key::` of `Key::W`, where `W` alone names the same variant, and
    /// whether it does in every copy the path is resolved in (an `@for`'s body is resolved
    /// once per copy). Only the program being resolved now has them.
    #[serde(skip)]
    #[units(keep)]
    pub(crate) qualifiers: Vec<(Span, bool)>,
    /// The program's own `io::` of `io::File`, and whether `File` alone names the same
    /// thing, as in `qualifiers`.
    #[serde(skip)]
    #[units(keep)]
    pub(crate) module_qualifiers: Vec<(Span, bool)>,
    /// The program's modules' `use`s something is named through: (the module, the one it
    /// uses).
    #[serde(skip)]
    #[units(keep)]
    pub(crate) used_imports: HashSet<(som_ast::ModuleId, som_ast::ModuleId)>,
}

impl Names {
    /// The program's own `use som::io` lines nothing is named through, each from `use` to the
    /// end of what it names. Not a `pub use`, which passes it on.
    pub fn unused_imports(&self, ast: &Ast) -> Vec<Span> {
        // What nothing's named through: each `use`, with the folder of the module it loads.
        let mut candidates: Vec<(&som_ast::Use, &std::path::Path)> = Vec::new();
        for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() == ast.unit) {
            for item in &module.items {
                let som_ast::Item::Use(u) = item else { continue };
                let name = ast.module_called(m, &u.path.to_string());
                let Some((used, _)) = ast.modules.iter_with_ids().find(|(_, m)| *m.name == *name)
                else {
                    continue;
                };
                if !u.public && !self.used_imports.contains(&(m, used)) {
                    candidates.push((u, &ast.modules[used].path));
                }
            }
        }
        // A `use` also loads its module, and with it the module's tests: `use rndr::debug` in
        // rndr's root file says so that checking rndr checks every part. What the program's
        // root doesn't reach through the `use`s that stay, as every one of these would go at
        // once, keeps the ones loading it. By folder: a library's module can be loaded twice,
        // as the program and as a library.
        let at = |span: &Span| (span.source.identifier().to_string(), span.start_offset);
        let going: HashSet<_> = candidates.iter().map(|(u, _)| at(&u.path.span())).collect();
        let folder = |name: &str| {
            (ast.modules.iter_with_ids())
                .find(|(_, m)| *m.name == *name)
                .map(|(_, m)| m.path.as_path())
        };
        let mut loads: HashMap<&std::path::Path, Vec<&std::path::Path>> = HashMap::new();
        for (m, module) in ast.modules.iter_with_ids() {
            for item in &module.items {
                if let som_ast::Item::Use(u) = item
                    && !going.contains(&at(&u.path.span()))
                    && let Some(to) = folder(&ast.module_called(m, &u.path.to_string()))
                {
                    loads.entry(&module.path).or_default().push(to);
                }
            }
        }
        // From the program's root, and the standard library, which is always there whole.
        let reached: Option<HashSet<&std::path::Path>> = folder("").map(|root| {
            let mut seen: HashSet<&std::path::Path> = (ast.modules.iter())
                .filter(|m| *m.unit == *som_ast::STD_UNIT)
                .map(|m| m.path.as_path())
                .collect();
            seen.insert(root);
            let mut next: Vec<_> = seen.iter().copied().collect();
            while let Some(from) = next.pop() {
                for &to in loads.get(from).into_iter().flatten() {
                    if seen.insert(to) {
                        next.push(to);
                    }
                }
            }
            seen
        });
        let mut unused = Vec::new();
        for (u, loaded) in candidates {
            if reached.as_ref().is_some_and(|r| !r.contains(loaded)) {
                continue;
            }
            let path = u.path.span();
            let end = match &u.alias {
                Some(alias) => alias.span.start_offset + alias.span.length,
                None if let Some(all) = &u.all => all.start_offset + all.length,
                None => path.start_offset + path.length,
            };
            let text = path.source.content();
            let start = text[..path.start_offset].trim_end().strip_suffix("use");
            let Some(start) = start.map(str::len) else { continue };
            unused.push(Span::from_range(start..end, path.source.clone()));
        }
        unused
    }

    /// The `Key::`s of the program's own code that could be left out: `Key::W` where `W` alone
    /// names the same variant.
    pub fn needless_qualifiers(&self) -> Vec<Span> {
        Self::always_needless(&self.qualifiers)
    }

    /// The `io::`s of the program's own code that could be left out: `io::File` after
    /// `use som::io`, or `io::errno` in module `io` itself. Not where the enum after it could be too, which `needless_qualifiers` has whole.
    pub fn needless_modules(&self) -> Vec<Span> {
        let at = |s: &Span| (s.source.identifier().to_string(), s.start_offset);
        let whole: HashSet<_> = self.needless_qualifiers().iter().map(at).collect();
        let mut spans = Self::always_needless(&self.module_qualifiers);
        spans.retain(|s| !whole.contains(&at(s)));
        spans
    }

    /// Those of `noted` that are needless each time they're noted, in the order they're written.
    fn always_needless(noted: &[(Span, bool)]) -> Vec<Span> {
        let mut needed: HashMap<(Box<str>, usize), (Span, bool)> = HashMap::new();
        for (span, needless) in noted {
            let key = (span.source.identifier().into(), span.start_offset);
            needed.entry(key).or_insert((span.clone(), true)).1 &= needless;
        }
        let mut spans: Vec<Span> = (needed.into_values())
            .filter_map(|(span, needless)| needless.then_some(span))
            .collect();
        spans.sort_by_key(|s| (s.source.identifier().to_string(), s.start_offset));
        spans
    }

    pub(crate) fn new(ast: &Ast, from: UnitId) -> Names {
        let mut names = Names {
            defs: Arena::new(),
            exprs: PerId::default(),
            ambiguous_variants: HashMap::new(),
            types: PerId::default(),
            lets: PerId::default(),
            loop_targets: PerId::default(),
            funcs: PerId::default(),
            params: PerId::default(),
            type_params: PerId::default(),
            aliases: Vec::new(),
            consts: PerId::default(),
            assoc_consts: HashMap::new(),
            const_owners: HashMap::new(),
            alias_params: HashMap::new(),
            value_types: HashMap::new(),
            part_owners: HashMap::new(),
            expr_aliases: HashMap::new(),
            struct_params: PerId::default(),
            attributes: PerId::default(),
            field_attributes: PerId::default(),
            structs: PerId::default(),
            methods: HashMap::new(),
            props: HashMap::new(),
            variants: PerId::default(),
            overloads: HashMap::new(),
            traits: PerId::default(),
            trait_types: PerId::default(),
            trait_params: PerId::default(),
            supers: PerId::default(),
            impls: Arena::new(),
            impl_of: HashMap::new(),
            bounds: HashMap::new(),
            field_bounds: HashMap::new(),
            bound_args: HashMap::new(),
            assoc_bounds: HashMap::new(),
            results: HashMap::new(),
            call_facts: HashMap::new(),
            signatures: HashMap::new(),
            closures: HashMap::new(),
            closure_params: HashMap::new(),
            captures: HashMap::new(),
            projection_bases: HashMap::new(),
            called_through: HashMap::new(),
            lang: LangItems::default(),
            tests: Vec::new(),
            patterns: PerId::default(),
            built_in: HashMap::new(),
            sites: Vec::new(),
            qualifiers: Vec::new(),
            module_qualifiers: Vec::new(),
            used_imports: HashSet::new(),
        };
        names.grow(ast, from);
        names
    }

    /// Room for the nodes of the units `ast` has from `from` on, which are resolved now; the
    /// earlier units' are only read. Their definitions are unit `from`'s.
    pub(crate) fn grow(&mut self, ast: &Ast, from: UnitId) {
        self.defs.start_unit(from);
        self.impls.start_unit(from);
        for unit in from..=ast.unit {
            self.exprs.grow(unit, ast.exprs.slots(unit));
            self.types.grow(unit, ast.types.slots(unit));
            self.lets.grow(unit, ast.stmts.slots(unit));
            self.loop_targets.grow(unit, ast.stmts.slots(unit));
            self.funcs.grow(unit, ast.funcs.slots(unit));
            self.params.grow(unit, ast.funcs.slots(unit));
            self.type_params.grow(unit, ast.funcs.slots(unit));
            self.consts.grow(unit, ast.consts.slots(unit));
            self.struct_params.grow(unit, ast.structs.slots(unit));
            self.attributes.grow(unit, ast.structs.slots(unit));
            self.field_attributes.grow(unit, ast.structs.slots(unit));
            self.structs.grow(unit, ast.structs.slots(unit));
            self.variants.grow(unit, ast.structs.slots(unit));
            self.traits.grow(unit, ast.traits.slots(unit));
            self.trait_types.grow(unit, ast.traits.slots(unit));
            self.trait_params.grow(unit, ast.traits.slots(unit));
            self.supers.grow(unit, ast.traits.slots(unit));
            self.patterns.grow(unit, ast.patterns.slots(unit));
        }
    }

    pub(crate) fn set_trait(&mut self, t: Id<Trait>, def: DefId, types: Vec<DefId>) {
        *self.traits.get_mut(t) = Some(def);
        *self.trait_types.get_mut(t) = types;
    }

    pub(crate) fn add_impl(&mut self, def: ImplDef) -> ImplId {
        let id = self.impls.next_id();
        for &method in &def.methods {
            self.impl_of.insert(method, id);
        }
        self.impls.alloc(def)
    }

    pub(crate) fn set_bounds(&mut self, param: DefId, traits: Vec<DefId>) {
        self.bounds.insert(param, traits);
    }

    pub(crate) fn set_field_bounds(&mut self, param: DefId, traits: Vec<(DefId, bool)>) {
        self.field_bounds.insert(param, traits);
    }

    pub(crate) fn set_bound_args(&mut self, param: DefId, trait_: DefId, args: Vec<Id<TypeExpr>>) {
        self.bound_args.insert((param, trait_), args);
    }

    pub(crate) fn set_assoc_bounds(
        &mut self,
        param: DefId,
        trait_: DefId,
        assoc: Vec<(usize, Id<TypeExpr>)>,
    ) {
        self.assoc_bounds.insert((param, trait_), assoc);
    }

    pub(crate) fn set_closure(&mut self, closure: Id<Expr>, def: DefId, params: Vec<DefId>) {
        self.closures.insert(closure, def);
        self.closure_params.insert(closure, params);
        self.captures.entry(closure).or_default();
    }

    pub(crate) fn add_capture(&mut self, closure: Id<Expr>, def: DefId) {
        let captures = self.captures.entry(closure).or_default();
        if !captures.contains(&def) {
            captures.push(def);
        }
    }

    pub(crate) fn set_signature(&mut self, param: DefId, signature: Id<TypeExpr>) {
        self.signatures.insert(param, signature);
    }

    pub(crate) fn set_result(&mut self, func: Id<Func>, def: DefId) {
        self.results.insert(func, def);
    }

    /// `result` in `func`'s `@contract`, if it has any.
    pub fn result_of(&self, func: Id<Func>) -> Option<DefId> {
        self.results.get(&func).copied()
    }

    pub(crate) fn push_call_fact(
        &mut self,
        func: Id<Func>,
        param: Option<usize>,
        called_with: Vec<DefId>,
    ) {
        self.call_facts.entry(func).or_default().push((param, called_with));
    }

    /// For each `@contract kernel(i) => …` of `func`, in order: the parameter it's said of,
    /// by its place among them, and the definitions of the names, `i`, of what it's called
    /// with. `None` for one that names no parameter.
    pub fn call_facts(&self, func: Id<Func>) -> &[(Option<usize>, Vec<DefId>)] {
        self.call_facts.get(&func).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn set_called_through(&mut self, call: Id<Expr>, param: DefId) {
        self.called_through.insert(call, param);
    }

    /// For `O::default()`, `O`: the type parameter whose bound's method `call` calls.
    pub fn called_through(&self, call: Id<Expr>) -> Option<DefId> {
        self.called_through.get(&call).copied()
    }

    pub(crate) fn set_projection_base(&mut self, ty: Id<TypeExpr>, base: DefId) {
        self.projection_bases.insert(ty, base);
    }

    pub(crate) fn set_lang(&mut self, lang: LangTrait, def: DefId) {
        self.lang.traits.insert(lang, def);
    }

    pub(crate) fn set_lang_struct(&mut self, lang: LangStruct, def: DefId) {
        self.lang.structs.insert(lang, def);
    }

    pub(crate) fn set_lang_func(&mut self, lang: LangFunc, def: DefId) {
        self.lang.funcs.insert(lang, def);
    }

    pub(crate) fn set_builtin(&mut self, def: DefId, builtin: BuiltinFunc) {
        self.lang.builtins.insert(def, builtin);
    }

    pub(crate) fn set_tests(&mut self, tests: Vec<Id<Func>>) {
        self.tests = tests;
    }

    /// Adds `def` to the functions named like `first`.
    pub(crate) fn add_overload(&mut self, first: DefId, def: DefId) {
        self.overloads
            .entry(first)
            .or_insert_with(|| vec![first])
            .push(def);
    }

    pub(crate) fn push_variant(&mut self, s: Id<Struct>, def: DefId) {
        self.variants.get_mut(s).push(def);
    }

    pub(crate) fn set_pattern(&mut self, pattern: Id<Pattern>, def: DefId) {
        *self.patterns.get_mut(pattern) = Some(def);
    }

    pub(crate) fn define(&mut self, name: &str, kind: DefKind, span: Span, module: ModuleId) -> DefId {
        self.defs.alloc(Def {
            name: name.into(),
            kind,
            span,
            module,
        })
    }

    pub(crate) fn set_func(&mut self, func: Id<Func>, def: DefId) {
        *self.funcs.get_mut(func) = Some(def);
    }

    pub(crate) fn set_struct(&mut self, s: Id<Struct>, def: DefId) {
        *self.structs.get_mut(s) = Some(def);
    }

    pub(crate) fn set_ambiguous_variants(&mut self, expr: Id<Expr>, variants: Vec<DefId>) {
        self.ambiguous_variants.insert(expr, variants);
    }

    pub(crate) fn set_expr(&mut self, expr: Id<Expr>, def: DefId) {
        *self.exprs.get_mut(expr) = Some(def);
    }

    pub(crate) fn set_type(&mut self, ty: Id<TypeExpr>, def: DefId) {
        *self.types.get_mut(ty) = Some(def);
    }

    pub(crate) fn set_let(&mut self, stmt: Id<Stmt>, def: DefId) {
        *self.lets.get_mut(stmt) = Some(def);
    }

    pub(crate) fn push_param(&mut self, func: Id<Func>, def: DefId) {
        self.params.get_mut(func).push(def);
    }

    pub(crate) fn push_type_param(&mut self, func: Id<Func>, def: DefId) {
        self.type_params.get_mut(func).push(def);
    }

    /// Value parameter `param`'s type as written: `ColorSpace` of `S: ColorSpace`.
    pub(crate) fn set_value_type(&mut self, param: DefId, ty: Id<TypeExpr>) {
        self.value_types.insert(param, ty);
    }

    /// What value parameter `param` is, as written: `ColorSpace` of `S: ColorSpace`.
    pub fn value_type(&self, param: DefId) -> Option<Id<TypeExpr>> {
        self.value_types.get(&param).copied()
    }

    pub(crate) fn add_alias(&mut self, def: DefId, params: Vec<DefId>) {
        self.aliases.push(def);
        self.alias_params.insert(def, params);
    }

    pub(crate) fn set_const(&mut self, c: Id<som_ast::Const>, def: DefId) {
        *self.consts.get_mut(c) = Some(def);
    }

    /// Adds constant `c`, `def`, to the type `owner`; the one already called that, if there is.
    pub(crate) fn add_assoc_const(
        &mut self,
        owner: DefId,
        c: Id<som_ast::Const>,
        name: &str,
        def: DefId,
    ) -> Option<DefId> {
        self.const_owners.insert(c, owner);
        let key = (owner, name.into());
        if let Some(&previous) = self.assoc_consts.get(&key) {
            return Some(previous);
        }
        self.assoc_consts.insert(key, def);
        None
    }

    /// The constant `owner` has called `name`: `PI` of `f32`.
    pub fn assoc_const(&self, owner: DefId, name: &str) -> Option<DefId> {
        self.assoc_consts.get(&(owner, name.into())).copied()
    }

    pub fn assoc_consts_of(&self, owner: DefId) -> Vec<(&str, DefId)> {
        let mut consts: Vec<(&str, DefId)> = (self.assoc_consts.iter())
            .filter(|((o, _), _)| *o == owner)
            .map(|((_, name), &def)| (&**name, def))
            .collect();
        consts.sort();
        consts
    }

    /// The type constant `c` is in an impl block for, if it is.
    pub fn const_owner(&self, c: Id<som_ast::Const>) -> Option<DefId> {
        self.const_owners.get(&c).copied()
    }

    pub fn const_def(&self, c: Id<som_ast::Const>) -> DefId {
        self.try_const_def(c).expect("every constant that's compiled is defined")
    }

    /// `None` for one in a branch of an `@if` left out for this system, which isn't resolved.
    pub fn try_const_def(&self, c: Id<som_ast::Const>) -> Option<DefId> {
        self.consts[c]
    }

    pub fn aliases(&self) -> &[DefId] {
        &self.aliases
    }

    pub fn alias_params(&self, alias: DefId) -> &[DefId] {
        self.alias_params.get(&alias).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn set_part_owner(&mut self, part: DefId, owner: DefId) {
        self.part_owners.insert(part, owner);
    }

    /// The function or struct alias `def` is a part of, `test` of `test::return`; `None` for
    /// an alias written `type A = …`.
    pub fn part_owner(&self, def: DefId) -> Option<DefId> {
        self.part_owners.get(&def).copied()
    }

    pub(crate) fn set_expr_alias(&mut self, expr: Id<Expr>, alias: DefId) {
        self.expr_aliases.insert(expr, alias);
    }

    /// The alias an expression's path names its struct through: `Vector3` in
    /// `Vector3::zero()` or `Vector3 { … }`.
    pub fn expr_alias(&self, expr: Id<Expr>) -> Option<DefId> {
        self.expr_aliases.get(&expr).copied()
    }

    pub(crate) fn push_attribute(&mut self, s: Id<Struct>, def: DefId) {
        self.attributes.get_mut(s).push(def);
    }

    pub(crate) fn push_field_attribute(&mut self, s: Id<Struct>, def: DefId) {
        self.field_attributes.get_mut(s).push(def);
    }

    /// The attributes above the fields of a struct, `@Range(0, 10)`.
    pub fn field_attributes(&self, s: Id<Struct>) -> &[DefId] {
        &self.field_attributes[s]
    }

    /// What `def` can be written above as an attribute, `@Eq`; `None` if it isn't one.
    pub fn attribute_on(&self, ast: &Ast, def: DefId) -> Option<som_ast::AttributeTargets> {
        match self.def(def).kind {
            DefKind::Struct(s) => ast.structs[s].attribute_on,
            DefKind::Trait(t) => ast.traits[t].attribute_on,
            _ => None,
        }
    }

    /// The attributes a struct or enum is marked with, `@Copy @Eq`: the impls of an `@for`
    /// over each are its.
    pub fn attributes(&self, s: Id<Struct>) -> &[DefId] {
        &self.attributes[s]
    }

    pub(crate) fn push_struct_param(&mut self, s: Id<Struct>, def: DefId) {
        self.struct_params.get_mut(s).push(def);
    }

    /// Returns the existing method if one with this name is already defined.
    pub(crate) fn add_method(&mut self, owner: DefId, name: &str, method: DefId) -> Option<DefId> {
        match self.methods.entry((owner, name.into())) {
            std::collections::hash_map::Entry::Occupied(e) => Some(*e.get()),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(method);
                None
            }
        }
    }

    /// Adds property `prop`, in impl block `block`. Returns the existing one if that block
    /// already has one with this name.
    pub(crate) fn add_prop(
        &mut self,
        owner: DefId,
        name: &str,
        block: ImplId,
        prop: DefId,
        conditional: impl Fn(&DefKind) -> bool,
    ) -> Option<DefId> {
        let defs = &self.defs;
        let conditional = |def: DefId| conditional(&defs[def].kind);
        let props = self.props.entry((owner, name.into())).or_default();
        // Two in one block, unless each is only there for some of its types (`@if N >= 3 { … }
        // else { … }`): which is there is worked out where it's used.
        if let Some(&(_, previous)) = (props.iter())
            .find(|&&(b, other)| b == block && !(conditional(other) && conditional(prop)))
        {
            return Some(previous);
        }
        props.push((block, prop));
        None
    }

    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id]
    }

    /// Whether `def` is a value parameter, like `N` in `struct Buffer<N: usize>`.
    pub fn is_value_param(&self, def: DefId) -> bool {
        matches!(
            self.defs[def].kind,
            DefKind::TypeParam { value: true, .. }
                | DefKind::StructParam { value: true, .. }
                | DefKind::ImplParam { value: true, .. }
                | DefKind::AliasParam { value: true, .. }
        )
    }

    /// What a `Var`, `Call` or `Construct` expression refers to. `None` if it failed to resolve.
    pub fn expr(&self, expr: Id<Expr>) -> Option<DefId> {
        self.exprs[expr]
    }

    /// The variants a bare name could be, when more than one enum in scope has one of that name.
    pub fn ambiguous_variants(&self, expr: Id<Expr>) -> Option<&[DefId]> {
        self.ambiguous_variants.get(&expr).map(|v| &v[..])
    }

    /// What a `TypeExpr::Named` refers to, or the function a `TypeExpr::Call` calls. `None`
    /// if it failed to resolve.
    pub fn ty(&self, ty: Id<TypeExpr>) -> Option<DefId> {
        self.types[ty]
    }

    pub fn local(&self, stmt: Id<Stmt>) -> Option<DefId> {
        self.lets[stmt]
    }

    pub(crate) fn set_loop_target(&mut self, stmt: Id<Stmt>, def: DefId) {
        *self.loop_targets.get_mut(stmt) = Some(def);
    }

    /// The `for` loop variable `break x;` or `continue x;` names.
    pub fn loop_target(&self, stmt: Id<Stmt>) -> Option<DefId> {
        self.loop_targets[stmt]
    }

    /// The definition of a function. Every function in the AST has one.
    pub fn func(&self, func: Id<Func>) -> DefId {
        self.funcs[func].expect("every function is defined")
    }

    /// The definition of a function, if it got one: one the parser gave up on part way, like
    /// `fn n` while it's typed, didn't.
    pub fn try_func(&self, func: Id<Func>) -> Option<DefId> {
        self.funcs[func]
    }

    pub fn params(&self, func: Id<Func>) -> &[DefId] {
        &self.params[func]
    }

    /// The generic parameters of a function, types and values, in declaration order.
    pub fn type_params(&self, func: Id<Func>) -> &[DefId] {
        &self.type_params[func]
    }

    /// The generic parameters of a struct, types and values, in declaration order.
    pub fn struct_params(&self, s: Id<Struct>) -> &[DefId] {
        &self.struct_params[s]
    }

    /// The definition of a struct. Every struct in the AST has one.
    pub fn strukt(&self, s: Id<Struct>) -> DefId {
        self.structs[s].expect("every struct is defined")
    }

    /// The methods of `owner` a program can name: not those the compiler made of a struct,
    /// `@contract0` or `@default about`.
    pub fn methods_of(&self, owner: DefId) -> Vec<(&str, DefId)> {
        let mut methods: Vec<(&str, DefId)> = self
            .methods
            .iter()
            .filter(|((o, name), _)| *o == owner && !name.starts_with('@'))
            .map(|((_, name), &def)| (&**name, def))
            .collect();
        methods.sort();
        methods
    }

    /// Every function named like function `def` in its module, `def` first; just `def` if it's
    /// the only one.
    pub fn overloads(&self, def: DefId) -> Vec<DefId> {
        match self.overloads.get(&def) {
            Some(all) => all.clone(),
            None => vec![def],
        }
    }

    pub fn trait_def(&self, t: Id<Trait>) -> DefId {
        self.traits[t].expect("every trait is defined")
    }

    pub fn trait_types(&self, t: Id<Trait>) -> &[DefId] {
        &self.trait_types[t]
    }

    /// Trait `t`'s `Self`, then its generic parameters, as its parameters' defaults name
    /// them.
    pub fn trait_params(&self, t: Id<Trait>) -> &[DefId] {
        &self.trait_params[t]
    }

    pub(crate) fn set_trait_params(&mut self, t: Id<Trait>, params: Vec<DefId>) {
        *self.trait_params.get_mut(t) = params;
    }

    /// The traits trait `t` builds on: `Index` for `trait IndexMut: Index`.
    pub fn supers(&self, t: Id<Trait>) -> &[DefId] {
        &self.supers[t]
    }

    pub(crate) fn set_supers(&mut self, t: Id<Trait>, supers: Vec<DefId>) {
        *self.supers.get_mut(t) = supers;
    }

    pub fn impl_of(&self, func: Id<Func>) -> Option<ImplId> {
        self.impl_of.get(&func).copied()
    }

    /// For a method implementing a trait's: the trait that declares it, the block's or one it
    /// builds on, and the method there.
    pub fn trait_declaration(&self, ast: &Ast, func: Id<Func>) -> Option<(Id<Trait>, Id<Func>)> {
        let as_trait = |def: DefId| match self.def(def).kind {
            DefKind::Trait(t) => Some(t),
            _ => None,
        };
        let t = as_trait(self.impls[self.impl_of(func)?].trait_?)?;
        let supers = self.supers(t).iter().filter_map(|&s| as_trait(s));
        std::iter::once(t).chain(supers).find_map(|t| {
            let declared = ast.traits[t].methods.iter().find(|&&m| ast.same_method(m, func))?;
            Some((t, *declared))
        })
    }

    /// How many arguments a call of `func` can give, `self` among them: fewer than it has
    /// parameters where the rest have defaults, which are the trait's to say for a method
    /// implementing one of its.
    pub fn takes(&self, ast: &Ast, func: Id<Func>) -> std::ops::RangeInclusive<usize> {
        let declared = self.trait_declaration(ast, func).map_or(func, |(_, f)| f);
        ast.funcs[declared].required()..=ast.funcs[func].params.len()
    }

    /// The function giving parameter `index` of `func` where a call leaves it out.
    pub fn param_default(&self, ast: &Ast, func: Id<Func>, index: usize) -> Option<Id<Func>> {
        let declared = self.trait_declaration(ast, func).map_or(func, |(_, f)| f);
        ast.funcs[declared].params[index].default
    }

    pub fn bounds(&self, param: DefId) -> &[DefId] {
        self.bounds.get(&param).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Whether type parameter `param`'s bounds give it `trait_`: one of them is it, or has it
    /// as a supertrait, as `Integer` has `Copy`.
    pub fn bound_has(&self, param: DefId, trait_: DefId) -> bool {
        let mut traits = self.bounds(param).to_vec();
        let mut seen = Vec::new();
        while let Some(t) = traits.pop() {
            if t == trait_ {
                return true;
            }
            let DefKind::Trait(id) = self.def(t).kind else {
                continue;
            };
            if !seen.contains(&t) {
                seen.push(t);
                traits.extend(self.supers(id));
            }
        }
        false
    }

    /// Every type parameter given bounds, and those traits.
    pub fn all_bounds(&self) -> impl Iterator<Item = (DefId, &[DefId])> {
        self.bounds.iter().map(|(&p, b)| (p, b.as_slice()))
    }

    /// Every type parameter with a `@fields` bound.
    pub fn all_field_bounds(&self) -> impl Iterator<Item = DefId> + '_ {
        self.field_bounds.keys().copied()
    }

    /// `T is @fields Eq`: the traits each of `T`'s fields has to have, each with whether only
    /// the fields seen from the implementation count (`@pub_fields`).
    pub fn field_bounds(&self, param: DefId) -> &[(DefId, bool)] {
        self.field_bounds
            .get(&param)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// What type parameter `param`'s bound gives trait `trait_`: `&I::Item, bool` for `P:
    /// Call<&I::Item, bool>`. Empty if it gives nothing, leaving the trait's defaults.
    pub fn bound_args(&self, param: DefId, trait_: DefId) -> &[Id<TypeExpr>] {
        (self.bound_args.get(&(param, trait_))).map_or(&[], Vec::as_slice)
    }

    /// What `param`'s bound by `trait_` says the trait's associated types are, by their place:
    /// `[(0, T)]` for `I is Iterator<Item = T>`.
    pub fn assoc_bounds(&self, param: DefId, trait_: DefId) -> &[(usize, Id<TypeExpr>)] {
        (self.assoc_bounds.get(&(param, trait_))).map_or(&[], Vec::as_slice)
    }

    /// Every type parameter and trait whose associated types its bound says.
    pub fn assoc_bounds_given(&self) -> Vec<(DefId, DefId)> {
        let mut given: Vec<_> = self.assoc_bounds.keys().copied().collect();
        given.sort();
        given
    }

    /// Anonymous function `closure`'s definition.
    pub fn closure(&self, closure: Id<Expr>) -> Option<DefId> {
        self.closures.get(&closure).copied()
    }

    /// Anonymous function `closure`'s parameters, in order.
    pub fn closure_params(&self, closure: Id<Expr>) -> &[DefId] {
        self.closure_params.get(&closure).map_or(&[], Vec::as_slice)
    }

    /// The variables around anonymous function `closure` that its body reads, in the order
    /// first read.
    pub fn captures(&self, closure: Id<Expr>) -> &[DefId] {
        self.captures.get(&closure).map_or(&[], Vec::as_slice)
    }

    /// How a value of type parameter `param` is called: `fn(&T) -> bool` for `F: fn(&T) ->
    /// bool`.
    pub fn signature(&self, param: DefId) -> Option<Id<TypeExpr>> {
        self.signatures.get(&param).copied()
    }

    /// Every type parameter called some way, in the order defined.
    pub fn called_params(&self) -> Vec<DefId> {
        let mut params: Vec<_> = self.signatures.keys().copied().collect();
        params.sort();
        params
    }

    /// Every type parameter and trait its bound gives arguments, in the order defined.
    pub fn bounds_given(&self) -> Vec<(DefId, DefId)> {
        let mut given: Vec<_> = self.bound_args.keys().copied().collect();
        given.sort();
        given
    }

    /// For `T::Item` or `Self::Item`: the `T` or `Self`.
    pub fn projection_base(&self, ty: Id<TypeExpr>) -> Option<DefId> {
        self.projection_bases.get(&ty).copied()
    }

    /// The standard library's trait the language uses as `lang`, if it's loaded.
    pub fn lang(&self, lang: LangTrait) -> Option<DefId> {
        self.lang.traits.get(&lang).copied()
    }

    /// The standard library's struct the language uses as `lang`, if it's loaded.
    pub fn lang_struct(&self, lang: LangStruct) -> Option<DefId> {
        self.lang.structs.get(&lang).copied()
    }

    /// Whether `def` is one of the structs `(a, b)` makes: `Tuple2`, `Tuple3`, ….
    pub fn is_tuple(&self, def: DefId) -> bool {
        (LangStruct::TUPLES.iter()).any(|&lang| self.lang_struct(lang) == Some(def))
    }

    pub fn lang_func(&self, lang: LangFunc) -> Option<DefId> {
        self.lang.funcs.get(&lang).copied()
    }

    /// The standard library's function the compiler makes as `builtin`, if it's loaded: one of them,
    /// where several share the name.
    pub fn builtin_func(&self, builtin: BuiltinFunc) -> Option<DefId> {
        (self.lang.builtins.iter()).find(|&(_, &b)| b == builtin).map(|(&def, _)| def)
    }

    /// Which of the functions the compiler makes `def` is, if it's one.
    pub fn builtin(&self, def: DefId) -> Option<BuiltinFunc> {
        self.lang.builtins.get(&def).copied()
    }

    /// Every `@test` function, the standard library's too, in the order they're written.
    pub fn tests(&self) -> &[Id<Func>] {
        &self.tests
    }

    /// The tests `som test` runs: the program's own. The standard library's only when it's
    /// the program, which is loaded as an empty root module in its folder.
    pub fn program_tests(&self, ast: &Ast) -> Vec<Id<Func>> {
        let modules = &ast.modules;
        let std_is_program = (modules.iter())
            .find(|m| *m.name == *som_lang::PRELUDE_MODULE)
            .is_some_and(|std| std.path == modules[ast.root_module()].path);
        (self.tests.iter().copied())
            .filter(|&test| {
                let module = &modules[self.def(self.func(test)).module];
                std_is_program || !som_lang::is_std_module(&module.name)
            })
            .collect()
    }

    /// What the test runner calls `test`: its name, after its module's.
    pub fn test_name(&self, ast: &Ast, test: Id<Func>) -> String {
        let name = &ast.funcs[test].name.name;
        match &*ast.modules[self.def(self.func(test)).module].name {
            "" => name.to_string(),
            module => format!("{module}::{name}"),
        }
    }

    pub fn lang_of(&self, def: DefId) -> Option<LangTrait> {
        self.lang
            .traits
            .iter()
            .find(|&(_, &d)| d == def)
            .map(|(&l, _)| l)
    }

    /// An enum's variants, in order. Empty for a struct.
    pub fn variants(&self, s: Id<Struct>) -> &[DefId] {
        &self.variants[s]
    }

    /// Enum `owner`'s variant called `name`.
    pub fn variant(&self, owner: DefId, name: &str) -> Option<DefId> {
        let DefKind::Struct(s) = self.defs[owner].kind else {
            return None;
        };
        (self.variants[s].iter().copied()).find(|&v| &*self.defs[v].name == name)
    }

    /// What pattern `pattern` binds, or the variant it names if it's qualified: see `patterns`.
    pub fn pattern(&self, pattern: Id<Pattern>) -> Option<DefId> {
        self.patterns[pattern]
    }

    pub fn method(&self, owner: DefId, name: &str) -> Option<DefId> {
        self.methods.get(&(owner, name.into())).copied()
    }

    /// The properties called `name` defined on `owner` by `impl` blocks, one per block.
    pub fn props(&self, owner: DefId, name: &str) -> Vec<DefId> {
        (self.props.get(&(owner, name.into())).into_iter().flatten())
            .map(|&(_, def)| def)
            .collect()
    }

    pub fn props_of(&self, owner: DefId) -> Vec<(&str, DefId)> {
        let mut props: Vec<(&str, DefId)> = (self.props.iter())
            .filter(|((o, _), _)| *o == owner)
            .flat_map(|((_, name), all)| all.iter().map(|&(_, def)| (&**name, def)))
            .collect();
        props.sort();
        props
    }

    /// The definition built-in type `primitive`'s own methods are attached to, if an
    /// `impl` gives it any.
    pub fn primitive(&self, primitive: som_ast::Primitive) -> Option<DefId> {
        self.built_in.get(&BuiltIn::Primitive(primitive)).copied()
    }

    /// The definition of the built-in type called `name` (`i32`), if it has methods.
    pub fn primitives_named(&self, name: &str) -> Option<DefId> {
        self.primitive(som_ast::Primitive::from_name(name)?)
    }

    /// The definition `*T`'s own methods are attached to, if an `impl` gives it any.
    pub fn ptr(&self) -> Option<DefId> {
        self.built_in.get(&BuiltIn::Ptr).copied()
    }

    /// The definition `*[T]`'s own methods are attached to, if an `impl` gives it any.
    pub fn ptr_slice(&self) -> Option<DefId> {
        self.built_in.get(&BuiltIn::PtrSlice).copied()
    }

    /// The definition for `*T`'s methods, or with `slots` `*[T]`'s, made the first time.
    pub(crate) fn ptr_or_define(&mut self, slots: bool, span: som_base::Span, module: ModuleId) -> DefId {
        let (built_in, name, kind) = match slots {
            true => (BuiltIn::PtrSlice, "*[T]", DefKind::PtrSlice),
            false => (BuiltIn::Ptr, "*T", DefKind::Ptr),
        };
        if let Some(&def) = self.built_in.get(&built_in) {
            return def;
        }
        let def = self.define(name, kind, span, module);
        self.built_in.insert(built_in, def);
        def
    }

    /// The definition for built-in type `primitive`'s methods, made the first time.
    pub(crate) fn primitive_or_define(
        &mut self,
        primitive: som_ast::Primitive,
        span: som_base::Span,
        module: ModuleId,
    ) -> DefId {
        if let Some(def) = self.primitive(primitive) {
            return def;
        }
        let def = self.define(
            &primitive.name(),
            DefKind::Primitive(primitive),
            span,
            module,
        );
        self.built_in.insert(BuiltIn::Primitive(primitive), def);
        def
    }
}
