//! Lowers the typed syntax tree to MIR, evaluating left to right. Generic functions are
//! monomorphized, and a value parameter's argument is part of the instance: `sum<3>` and
//! `sum<4>` are different functions, with `N` a constant in each.

mod add_to;
mod base;
mod builder;
mod builtins;
mod cache;
mod call;
mod caller;
mod closures;
mod draft;
mod drops;
mod any;
mod elaborate;
mod expr;
mod failable;
mod failure;
mod instances;
mod interp;
mod loops;
mod matching;
mod memory;
mod optional;
mod place;
mod rvalue;
mod stmt;
mod testing;
mod traits;
mod uniforms;

pub use base::{Base, Kept, Roots};
pub use cache::Saved;
use instances::Subst;
use som_ast::{Ast, Func, Id, Item, Span, Stmt};
use som_lang::LangTrait;
use som_mir::*;
use som_resolve::{DefId, DefKind, ImplId, Names};
use som_typeck::{Typed, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub fn lower(ast: &Ast, names: &Names, typed: &Typed) -> Mir {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.run();
    lowerer.mir
}

/// Also checks each instance of a function checked per instance (`@if N >= 3`) as it's
/// reached; what's wrong in them, if anything, comes back instead of the MIR.
pub fn lower_checked(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
) -> Result<(Mir, Vec<CheckedInstance>), Vec<InstanceErrors>> {
    lower_checked_with(ast, names, typed, &[], false).map(|(mir, checked, _)| (mir, checked))
}

/// [`lower_checked`], taking what `saved` has lowered of what it reaches instead of lowering
/// it again: the libraries' it's checked after. With `save`, what it lowered itself is given
/// too, to be saved with it.
pub fn lower_checked_with(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    saved: &[std::sync::Arc<Saved>],
    save: bool,
) -> Result<(Mir, Vec<CheckedInstance>, Option<Saved>), Vec<InstanceErrors>> {
    let mut lowerer = Lowerer::new(ast, names, typed);
    // A package's check.
    lowerer.own_tests = save;
    lowerer.cache = cache::Cache::new(saved, ast.profiling, ast.check_proofs, save);
    lowerer.run();
    if !lowerer.instance_errors.is_empty() {
        return Err(lowerer.instance_errors);
    }
    let checked = lowerer.checked_instances();
    let saved = save.then(|| lowerer.saved());
    Ok((lowerer.mir, checked, saved))
}

/// What [`lower_apart`] gives.
pub struct Apart {
    pub mir: Mir,
    pub instances: Vec<CheckedInstance>,
    /// Of a program lowered whole, what its base is made from.
    pub roots: Roots,
    /// The functions of its `roots` that are run, and where a program goes on from, of a base.
    pub run: Vec<FuncId>,
    pub kept: Kept,
    /// Whether it can't go on from the base it was given, which has to be made again.
    pub stale: bool,
}

/// What to lower apart ([`base`]): a program, after its base if there's one, or a base.
#[derive(Clone, Copy)]
pub enum Part<'a> {
    /// The program's own functions alone, for what they ask of its packages: what its base is made of.
    Scout,
    Base(&'a Roots),
    After(Base<'a>),
}

/// [`lower_checked_with`] a program, or its base, apart.
pub fn lower_apart(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    saved: &[std::sync::Arc<Saved>],
    part: Part,
) -> Result<Apart, Vec<InstanceErrors>> {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.own_tests = true;
    lowerer.cache = cache::Cache::new(saved, ast.profiling, ast.check_proofs, false);
    let mut run = Vec::new();
    match part {
        Part::Scout => {
            lowerer.cache.asking = true;
            lowerer.scouting = Some(HashMap::new());
            lowerer.run();
        }
        Part::Base(from) => run = lowerer.run_roots(from),
        Part::After(base) => {
            lowerer.after(base);
            lowerer.run();
        }
    }
    if !lowerer.instance_errors.is_empty() {
        return Err(lowerer.instance_errors);
    }
    // The CPU's copies, as it began.
    lowerer.set_side(Side::Cpu);
    let instances = lowerer.checked_instances();
    let roots = match part {
        Part::Scout => lowerer.roots(),
        _ => Roots::default(),
    };
    let kept = match part {
        Part::Base(_) => lowerer.kept(),
        _ => Kept::default(),
    };
    Ok(Apart { instances, roots, run, kept, stale: lowerer.stale, mir: lowerer.mir })
}

impl Lowerer<'_> {
    /// Each function's instance checked as it was reached, for the prover: not a base's, proven with it.
    fn checked_instances(&mut self) -> Vec<CheckedInstance> {
        // Lowering's types, their own among them, as they were checked with.
        if !self.instance_typed.is_empty() {
            let table = Arc::new(self.mir.types.unerased());
            for typed in self.instance_typed.values_mut() {
                if let Some(typed) = Arc::get_mut(typed) {
                    typed.table = table.clone();
                }
            }
        }
        let mut checked = Vec::new();
        for ((func, args), typed) in &self.instance_typed {
            let Some(&id) = self.instances.get(&(*func, args.clone())) else {
                continue;
            };
            if id.unit() != self.mir.funcs.unit() {
                continue;
            }
            let values = (self.names.type_params(*func).iter().zip(args))
                .filter_map(|(&def, &arg)| match self.mir.types.get(arg) {
                    Ty::Value(Value::Int(n)) => Some((def, *n as i128)),
                    _ => None,
                })
                .collect();
            checked.push(CheckedInstance {
                name: self.mir.funcs[id].name.clone(),
                used_at: (self.requested_at.get(&id).cloned())
                    .unwrap_or_else(|| self.ast.funcs.span(*func).clone()),
                func: *func,
                typed: typed.clone(),
                values,
            });
        }
        checked
    }
}

/// For the prover to prove.
pub struct CheckedInstance {
    pub name: String,
    pub used_at: Span,
    pub func: Id<Func>,
    pub typed: Arc<Typed>,
    pub values: Vec<(DefId, i128)>,
}

/// What's wrong in one instance's `@if`s over its generic parameters.
pub struct InstanceErrors {
    pub name: String,
    pub used_at: Span,
    pub errors: Vec<som_typeck::TypeError>,
}

/// Only what working out `consts` runs: their initializers and what those call. Returns
/// each one's initializer, in order.
///
/// `base` is a base's MIR, if the program goes on from one: it has its packages' structs.
pub fn lower_inits(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    consts: &[Id<som_ast::Const>],
    base: Option<&Mir>,
) -> (Mir, Vec<FuncId>) {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.take_structs(base);
    lowerer.prepare();
    lowerer.proofs = false;
    let inits = consts.iter().map(|&c| lowerer.init(c, None)).collect();
    lowerer.finish();
    (lowerer.mir, inits)
}

/// [`lower_inits`] in a program with errors, at `broken`: `Err` if working `consts` out runs
/// a function with one in it, with which of them those are.
pub fn lower_inits_around(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    consts: &[Id<som_ast::Const>],
    broken: &[Span],
) -> Result<(Mir, Vec<FuncId>), Vec<usize>> {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.prepare();
    lowerer.proofs = false;
    lowerer.broken = broken;
    let inits = consts.iter().map(|&c| lowerer.init(c, None)).collect();
    lowerer.finish();
    match lowerer.met.is_empty() {
        true => Ok((lowerer.mir, inits)),
        false => Err(lowerer.met),
    }
}

/// [`lower_call`], as [`lower_inits_around`] is to [`lower_inits`].
pub fn lower_call_around(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    func: Id<Func>,
    broken: &[Span],
) -> Result<(Mir, FuncId), Vec<usize>> {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.prepare();
    lowerer.proofs = false;
    lowerer.broken = broken;
    let id = lowerer.instance(func, Vec::new());
    lowerer.finish();
    match lowerer.met.is_empty() {
        true => Ok((lowerer.mir, id)),
        false => Err(lowerer.met),
    }
}

/// Only what calling `func` while compiling runs, for a call in a type: it, and what it
/// calls. Returns its instance. `base` is as in [`lower_inits`].
pub fn lower_call(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    func: Id<Func>,
    base: Option<&Mir>,
) -> (Mir, FuncId) {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.take_structs(base);
    lowerer.prepare();
    lowerer.proofs = false;
    let id = lowerer.instance(func, Vec::new());
    lowerer.finish();
    (lowerer.mir, id)
}

/// For the borrow checker only, nothing is generated from it: each generic function once,
/// with stand-ins for its parameters, so a use after a move is found where it's written,
/// not only once someone uses it with a type that moves. `base` is as in [`lower_inits`].
pub fn lower_generic(ast: &Ast, names: &Names, typed: &Typed, base: Option<&Mir>) -> Mir {
    let mut lowerer = Lowerer::new(ast, names, typed);
    lowerer.take_structs(base);
    lowerer.proofs = false;
    lowerer.run_generic();
    lowerer.mir
}

/// Which copy of a function is lowered: each `@if GPU` and `@if GPU_SUPPORTS_RAY_QUERIES`
/// takes the branch for it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Side {
    Cpu,
    Gpu,
    /// For a GPU with ray queries, for `shader::fragment_with_ray_queries`.
    GpuRayQueries,
}

/// One copy's instances: of functions, and of closures.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct Instances {
    funcs: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    closures: HashMap<(Id<som_ast::Expr>, Vec<TypeId>), FuncId>,
}

struct Lowerer<'a> {
    ast: &'a Ast,
    names: &'a Names,
    typed: &'a Typed,
    mir: Mir,
    instances: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    /// Which copy is lowered now: the CPU's, or the GPU's (a shader, or what one calls), or
    /// the GPU's for one with ray queries. Each function has a copy for each it's used on,
    /// which [`Lowerer::set_side`] swaps in.
    side: Side,
    /// The other copies' `instances` and `closure_instances`, while these are swapped in.
    parked: HashMap<Side, Instances>,
    queue: Vec<(FuncId, Job)>,
    /// By constant and the function instance it's in.
    inits: HashMap<(Id<som_ast::Const>, Owner), FuncId>,
    /// Constants of modules and impl blocks: none of them is in a function.
    item_consts: HashSet<Id<som_ast::Const>>,
    /// What checking each per-instance function's instance found.
    instance_typed: HashMap<(Id<Func>, Vec<TypeId>), Arc<Typed>>,
    /// Those of a base's that `instance_typed` may be missing (see `base::Kept`).
    unchecked: Arc<HashSet<(Id<Func>, Vec<TypeId>)>>,
    /// What each instance is checked after: found by the first (see `som_typeck::check_instance`).
    instance_template: Option<som_typeck::InstanceBase>,
    /// The `impl Copy` of each type that has one, found once: asked at every read of a value.
    copy_impls: RefCell<HashMap<TypeId, Option<(ImplId, Vec<TypeId>)>>>,
    instance_errors: Vec<InstanceErrors>,
    /// Where each instance was first asked for: `at` when it was.
    requested_at: HashMap<FuncId, Span>,
    at: Option<Span>,
    /// `Some(None)` if there's no standard library to say what a failure is.
    failed: Option<Option<FuncId>>,
    /// The same, for a plain `+`, `-` or `*` going past an end of its type: a function of its
    /// own, so it's said to fail where it is, never where it was called from.
    overflowed: Option<Option<FuncId>>,
    /// Method → its impl's type, as a name C can have.
    owners: HashMap<Id<Func>, String>,
    /// A trait's method → the trait, and how many generic parameters it has.
    trait_methods: HashMap<Id<Func>, (DefId, usize)>,
    /// `None` for a type with nothing to drop.
    drop_glues: HashMap<TypeId, Option<FuncId>>,
    /// An `any`'s method, by the method and its type arguments, `Self` the `any`: calls the
    /// function the `any` holds for it.
    any_calls: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    /// Each type's function an `any` holds for dropping it, by the type.
    any_drops: HashMap<TypeId, FuncId>,
    /// Each type's functions an `any` holds for the trait's methods, by the method and its
    /// type arguments, `Self` the type.
    any_methods_of: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    /// Each closure's body, by the closure and its function's type arguments.
    closure_instances: HashMap<(Id<som_ast::Expr>, Vec<TypeId>), FuncId>,
    /// The body of each closure used as a function (see `closure_function`), by the closure,
    /// its function's type arguments, and whether it's the GPU's.
    closure_functions: HashMap<(Id<som_ast::Expr>, Vec<TypeId>, Side), FuncId>,
    /// Lowering generic functions with stand-ins, for the borrow checker: a trait's method
    /// called on one has no implementation to be.
    stand_ins: bool,
    /// Only what the program asks of its packages is looked for: which types are theirs alone, and no
    /// function that is is lowered, as its base finds what it asks for.
    scouting: Option<HashMap<TypeId, bool>>,
    /// Whether the test runner has the tests of the unit being lowered alone, not its packages' too: it isn't run, and
    /// those are nothing to what's lowered.
    own_tests: bool,
    /// Whether to assert what the prover showed (`--check-proofs`): not in what runs while
    /// compiling, which has its own errors for them.
    proofs: bool,
    /// Where the program is wrong, when what it runs while compiling is lowered anyway
    /// ([`lower_inits_around`]): a function with one of these in it isn't lowered.
    broken: &'a [Span],
    /// Those in what was to be lowered.
    met: Vec<usize>,
    /// What libraries' checks lowered, and what this one records of its own to save.
    cache: cache::Cache,
    /// How many of the types, the first, are a base's, which has their structs.
    made: usize,
    /// Its functions given their caller's location, the base's among them.
    tracked: HashSet<FuncId>,
    /// What a program after this one takes as a value.
    as_values: HashSet<FuncId>,
    /// Whether it needs something the base it goes on from doesn't do: a function that takes its
    /// caller's location, as a value, or threads.
    stale: bool,
    /// Whether the body being lowered now made something no body holds (an `any`'s
    /// functions): then it isn't saved.
    uncacheable: bool,
}

impl<'a> Lowerer<'a> {
    fn new(ast: &'a Ast, names: &'a Names, typed: &'a Typed) -> Self {
        let mut mir = Mir::new(typed.lowering_table());
        mir.profiling = ast.profiling;
        mir.profile_only = ast.profile_only.clone();
        Lowerer {
            ast,
            names,
            typed,
            mir,
            instances: HashMap::new(),
            side: Side::Cpu,
            parked: HashMap::new(),
            queue: Vec::new(),
            inits: HashMap::new(),
            item_consts: HashSet::new(),
            instance_typed: HashMap::new(),
            unchecked: Arc::default(),
            instance_template: None,
            copy_impls: RefCell::default(),
            instance_errors: Vec::new(),
            requested_at: HashMap::new(),
            at: None,
            failed: None,
            overflowed: None,
            owners: HashMap::new(),
            trait_methods: HashMap::new(),
            drop_glues: HashMap::new(),
            any_calls: HashMap::new(),
            any_drops: HashMap::new(),
            any_methods_of: HashMap::new(),
            closure_instances: HashMap::new(),
            closure_functions: HashMap::new(),
            stand_ins: false,
            scouting: None,
            own_tests: false,
            proofs: ast.check_proofs,
            broken: &[],
            met: Vec::new(),
            cache: cache::Cache::default(),
            made: 0,
            tracked: HashSet::new(),
            as_values: HashSet::new(),
            stale: false,
            uncacheable: false,
        }
    }

    fn run(&mut self) {
        self.prepare();
        // Every non-generic function, whether or not anything calls it. Generic ones are
        // added as they're called, and so is the standard library's, checked on its own.
        for (id, func) in self.ast.funcs.iter() {
            if func.generics.is_empty() && !self.is_alias(id) && !self.is_precompiled(id) {
                self.instance(id, Vec::new());
            }
        }
        self.make_test_runner();
        // `@assert(…);`: run while compiling for what it checks. And every `@const` of the
        // program's own, used or not, so what's wrong in one is said: one in a function is
        // worked out with the function. A number written out has nothing to work out.
        let top_level: HashSet<Id<som_ast::Const>> = (self.ast.modules.iter())
            .flat_map(|module| &module.items)
            .filter_map(|item| match item {
                Item::Const(c) => Some(*c),
                _ => None,
            })
            .collect();
        for (c, constant) in self.ast.consts.iter() {
            let Some(def) = self.names.try_const_def(c) else {
                continue;
            };
            let module = self.names.def(def).module;
            // What an `@for` goes through was worked out to write it out.
            let looped = self.ast.loops.iter().any(|l| l.list == c);
            if self.ast.is_precompiled(module) || constant.in_place || looped {
                continue;
            }
            let named = top_level.contains(&c) && !self.typed.is_untyped(c);
            if !constant.is_named() || named {
                self.init(c, None);
            }
        }
        self.finish();
    }

    /// Begins with `base`'s structs, if there is one, instead of making them again.
    fn take_structs(&mut self, base: Option<&Mir>) {
        if let Some(base) = base {
            self.made = base.types.count();
            let types = std::mem::take(&mut self.mir.types);
            let old = std::mem::replace(&mut self.mir, Mir::with_structs(base, types));
            self.mir.profiling = old.profiling;
            self.mir.profile_only = old.profile_only;
        }
    }

    /// Whether `func` is the standard library's, checked on its own before the program.
    fn is_precompiled(&self, func: Id<som_ast::Func>) -> bool {
        self.ast.is_precompiled(self.names.def(self.names.func(func)).module)
    }

    fn run_generic(&mut self) {
        self.stand_ins = true;
        self.prepare();
        for (id, func) in self.ast.funcs.iter() {
            let params = self.names.type_params(id).to_vec();
            // One checked per instance has nothing to check generically in its `@if`s.
            if params.is_empty()
                || func.body.is_none()
                || self.is_alias(id)
                || self.typed.is_per_instance(id)
                || self.is_precompiled(id)
            {
                continue;
            }
            let args = params.iter().map(|&param| self.stand_in(param)).collect();
            self.instance(id, args);
        }
        self.finish();
    }

    /// A struct of its own with nothing in it, copied only if `param` has to be `Copy`; for a
    /// value parameter, `1`, or of an enum's type its first variant, so a call in a type given
    /// it can be worked out, `@channels(A)`.
    fn stand_in(&mut self, param: DefId) -> TypeId {
        if self.names.is_value_param(param) {
            let value = match self.typed.first_variant(param) {
                Some(variant) => Value::Variant(variant),
                None => Value::Int(1),
            };
            return self.mir.types.intern(Ty::Value(value));
        }
        let ty = self.mir.types.intern(Ty::Struct(param, Vec::new()));
        if !self.mir.has_struct(param, &[]) {
            // Only functions and their addresses are called, and they copy.
            let copy = self.names.signature(param).is_some()
                || (self.names.lang(LangTrait::Copy))
                    .is_some_and(|copy| self.names.bound_has(param, copy));
            self.mir.add_struct(StructDef {
                def: param,
                args: Vec::new(),
                name: self.names.def(param).name.to_string(),
                fields: Vec::new(),
                variants: None,
                copy,
                handle: false,
            });
        }
        ty
    }

    /// A function only an alias names isn't lowered on its own.
    fn is_alias(&self, id: Id<Func>) -> bool {
        !matches!(self.names.def(self.names.func(id)).kind, DefKind::Func(f) if f == id)
    }

    fn prepare(&mut self) {
        let ast = self.ast;
        for &lang in som_lang::LangStruct::ALL {
            if let Some(def) = self.names.lang_struct(lang) {
                self.mir.lang_structs.insert(def, lang);
            }
        }

        for (id, t) in ast.traits.iter() {
            let def = self.names.trait_def(id);
            for &method in &t.methods {
                self.trait_methods.insert(method, (def, t.generics.len()));
            }
        }
        for module in &ast.modules {
            for item in &module.items {
                if let Item::Impl(block) = item {
                    for &method in &block.methods {
                        // A name C can have: `bool`, or `_i32__3_` for `[i32; 3]`.
                        let owner = (block.target.name().name.chars())
                            .map(|c| if c.is_alphanumeric() { c } else { '_' })
                            .collect();
                        self.owners.insert(method, owner);
                    }
                }
            }
        }

        for module in &ast.modules {
            for item in &module.items {
                match item {
                    Item::Const(c) => {
                        self.item_consts.insert(*c);
                    }
                    Item::Impl(block) => self.item_consts.extend(&block.consts),
                    _ => {}
                }
            }
        }

        // Generic structs get a copy for each set of type arguments used, once functions are
        // lowered.
        for (id, s) in ast.structs.iter() {
            if s.generics.is_empty() && !self.mir.has_struct(self.names.strukt(id), &[]) {
                self.struct_instance(id, Vec::new());
            }
        }
    }

    /// Lowers `side`'s copy from now on: what's called is that copy. Gives back what it was.
    fn set_side(&mut self, side: Side) -> Side {
        let was = self.side;
        if side != was {
            let next = self.parked.remove(&side).unwrap_or_default();
            let instances = std::mem::replace(&mut self.instances, next.funcs);
            let closures = std::mem::replace(&mut self.closure_instances, next.closures);
            (self.parked).insert(was, Instances { funcs: instances, closures });
            self.side = side;
        }
        was
    }

    /// Whether what's lowered now is for the GPU, with ray queries or without.
    fn gpu(&self) -> bool {
        self.side != Side::Cpu
    }

    /// Adds `function`, the GPU's copy if that's what's lowered now.
    fn alloc_func(&mut self, function: Function) -> FuncId {
        let id = self.mir.funcs.alloc(function);
        if self.gpu() {
            self.mir.gpu.insert(id);
        }
        if self.side == Side::GpuRayQueries {
            self.mir.ray_queries.insert(id);
        }
        id
    }

    /// Whether what `job` lowers has an error in it, noting which.
    fn meets_broken(&mut self, job: &Job) -> bool {
        let span = match job {
            Job::Func(func, _) => self.ast.funcs.span(*func),
            Job::Init(c, _) => self.ast.consts.span(*c),
            // Inside a function that is lowered.
            Job::Closure(..) | Job::ClosureFunction(..) => return false,
        };
        let met: Vec<usize> = (self.broken.iter().enumerate())
            .filter(|(_, at)| {
                at.source.identifier() == span.source.identifier()
                    && at.start_offset >= span.start_offset
                    && at.start_offset < span.start_offset + span.length.max(1)
            })
            .map(|(i, _)| i)
            .collect();
        let any = !met.is_empty();
        self.met.extend(met);
        any
    }

    fn finish(&mut self) {
        while let Some((func_id, job)) = self.queue.pop() {
            // Of those found so far: what's lowered finds more.
            let found = self.mir.funcs.len();
            som_base::progress::done(found.saturating_sub(self.queue.len() + 1), found);
            // A `@const`'s initializer runs while compiling, on the CPU.
            let side = match job {
                Job::Init(..) => Side::Cpu,
                _ if self.mir.ray_queries.contains(&func_id) => Side::GpuRayQueries,
                _ if self.mir.gpu.contains(&func_id) => Side::Gpu,
                _ => Side::Cpu,
            };
            self.set_side(side);
            if self.is_scouted(func_id) {
                continue;
            }
            if !self.broken.is_empty() && self.meets_broken(&job) {
                continue;
            }
            // As a library's check lowered it: the same in every program (see `cache`).
            if let Some((func, args)) = cache::instance_of(&job)
                && let Some(body) = self.saved_body(func, args)
            {
                self.mir.funcs[func_id].body = Some(body);
                continue;
            }
            let saving = (self.cache.saving)
                .then(|| cache::instance_of(&job).map(|(func, args)| (func, args.to_vec())))
                .flatten();
            self.uncacheable = false;
            let body = match job {
                Job::Func(func, type_args)
                    if self.typed.is_per_instance(func)
                        && !type_args.is_empty()
                        && !self.check_instance(func_id, func, &type_args) =>
                {
                    unreachable_body(&self.mir.funcs[func_id], self.ast.funcs.span(func))
                }
                Job::Func(func, type_args) => FnBuilder::new(self, func, type_args).build(),
                Job::Init(c, owner) => FnBuilder::for_init(self, c, owner).build_init(c),
                Job::Closure(closure, args) => {
                    FnBuilder::for_closure(self, closure, args).build_closure(closure, true)
                }
                Job::ClosureFunction(closure, args) => {
                    FnBuilder::for_closure(self, closure, args).build_closure(closure, false)
                }
            };
            // As it's built: what's done to every body once they're all built (the callers'
            // locations passed) is done to it again in each program.
            if let Some((func, args)) = saving {
                let kept = (!self.uncacheable).then(|| body.clone());
                self.cache.built.push((func_id, side, func, args, kept));
            }
            self.mir.funcs[func_id].body = Some(body);
        }

        // A copy's fields can use more generic structs, so until there are no new ones. A
        // `any` too: a field's, of a struct whose functions nothing lowered names it (the
        // standard library's, lowered only where the program reaches it).
        loop {
            let types = &self.mir.types;
            let names = self.names;
            let wanted: Vec<(DefId, Vec<TypeId>)> = types
                .iter_from(self.made)
                .filter_map(|(id, ty)| match ty {
                    Ty::Struct(def, args)
                        if (!args.is_empty()
                            || matches!(names.def(*def).kind, DefKind::Trait(_)))
                            && concrete(types, id)
                            && !self.mir.has_struct(*def, args) =>
                    {
                        Some((*def, args.clone()))
                    }
                    _ => None,
                })
                .collect();
            if wanted.is_empty() {
                break;
            }
            for (def, args) in wanted {
                match self.names.def(def).kind {
                    DefKind::Struct(s) => self.struct_instance(s, args),
                    DefKind::Closure(_) => self.closure_struct(def, args),
                    DefKind::Trait(_) => self.any_struct(def, args),
                    _ => unreachable!("struct types name structs and closures"),
                }
            }
        }
        self.pass_caller_locations();
        let threaded = (self.mir.funcs.iter())
            .filter_map(|f| f.link_name.as_deref())
            .any(|name| name == som_mir::RUN_LOOP || name == som_mir::START_TASK);
        // How it counts owners, which its base's functions do too.
        self.stale |= threaded && !self.mir.threaded && self.mir.funcs.unit() > 0;
        self.mir.threaded |= threaded;
    }

    /// Like `Mir::is_copy`, but before the copies of generic structs exist: worked out from
    /// the struct and its type arguments.
    fn is_copy(&self, ty: TypeId) -> bool {
        match self.mir.types.get(ty) {
            Ty::Struct(def, args) => match self.names.def(*def).kind {
                DefKind::Struct(s) => self.ast.structs[s].copy || self.implements_copy(ty),
                // A type parameter's stand-in, in `lower_generic`.
                _ if self.mir.has_struct(*def, args) => self.mir.struct_def(*def, args).copy,
                _ => true,
            },
            Ty::Ref { mutable: true, .. } => false,
            Ty::Optional(inner) | Ty::Array { element: inner, .. } => self.is_copy(*inner),
            _ => true,
        }
    }

    fn share_impl(&mut self, ty: TypeId) -> Option<FuncId> {
        let trait_ = self.names.lang(LangTrait::Share)?;
        let (index, args) = som_typeck::traits::find_impl(
            &self.typed.impls,
            &self.mir.types,
            trait_,
            ty,
            &[],
            &|t| t,
        )?;
        let method = (self.typed.impls[index].methods.iter().copied())
            .find(|&m| Some(&*self.ast.funcs[m].name.name) == LangTrait::Share.method())?;
        Some(self.instance(method, args))
    }

    /// Whether struct type `ty` implements `Copy`: with an `impl Copy` whose bounds its type
    /// arguments meet.
    fn implements_copy(&self, ty: TypeId) -> bool {
        let found = (self.copy_impls.borrow_mut().entry(ty))
            .or_insert_with(|| som_typeck::traits::copy_impl(&self.typed.impls, &self.mir.types, ty, &|t| t))
            .clone();
        som_typeck::traits::impl_makes_copy(&self.typed.impls, found.as_ref(), &mut |arg| self.is_copy(arg))
    }

    /// `make_structs_in` for `ty`, and for the types of the fields of every struct in it, and theirs: what laying a
    /// type out needs, where nothing else may have asked for the copies of what's inside.
    fn make_structs_through(&mut self, ty: TypeId, seen: &mut HashSet<TypeId>) {
        if !seen.insert(ty) {
            return;
        }
        self.make_structs_in(ty);
        let t = self.mir.types.get(ty).clone();
        for child in t.children() {
            self.make_structs_through(child, seen);
        }
        if let Ty::Struct(def, args) = &t
            && self.mir.has_struct(*def, args)
        {
            let fields: Vec<TypeId> = (self.mir.struct_def(*def, args).fields.iter())
                .map(|(_, field)| *field)
                .collect();
            for field in fields {
                self.make_structs_through(field, seen);
            }
        }
    }

    /// Naming a type, `List<List<i32>>`, needs them.
    fn make_structs_in(&mut self, ty: TypeId) {
        let t = self.mir.types.get(ty).clone();
        for child in t.children() {
            self.make_structs_in(child);
        }
        if let Ty::Struct(def, args) = &t
            && let DefKind::Closure(_) = self.names.def(*def).kind
            && concrete(&self.mir.types, ty)
            && !self.mir.has_struct(*def, args)
        {
            self.closure_struct(*def, args.clone());
        }
        if let Ty::Struct(def, args) = &t
            && let DefKind::Trait(_) = self.names.def(*def).kind
            && concrete(&self.mir.types, ty)
            && !self.mir.has_struct(*def, args)
        {
            self.any_struct(*def, args.clone());
        }
        if let Ty::Struct(def, args) = t
            && !args.is_empty()
            && concrete(&self.mir.types, ty)
            && !self.mir.has_struct(def, &args)
            && let DefKind::Struct(s) = self.names.def(def).kind
        {
            self.struct_instance(s, args);
        }
    }
}

/// The program's, or one instance's.
#[derive(Clone)]
enum TypedRef<'a> {
    Global(&'a Typed),
    Instance(Arc<Typed>),
}

impl std::ops::Deref for TypedRef<'_> {
    type Target = Typed;

    fn deref(&self) -> &Typed {
        match self {
            TypedRef::Global(typed) => typed,
            TypedRef::Instance(typed) => typed,
        }
    }
}

/// For an instance with errors, said instead of compiled.
fn unreachable_body(func: &Function, span: &Span) -> Body {
    let mut locals = Arena::new();
    for &ty in std::iter::once(&func.ret).chain(&func.params) {
        locals.alloc(LocalDecl {
            ty,
            name: None,
            mutable: false,
            span: span.clone(),
            fixed: false,
        });
    }
    let mut blocks = Arena::new();
    blocks.alloc(Block {
        stmts: Vec::new(),
        terminator: Terminator {
            kind: TerminatorKind::Unreachable,
            span: span.clone(),
        },
    });
    Body {
        locals,
        arg_count: func.params.len(),
        outs: Vec::new(),
        two_phase: Vec::new(),
        moved_into: Vec::new(),
        blocks,
    }
}

enum Job {
    Func(Id<Func>, Vec<TypeId>),
    /// A closure's body, with the type arguments of the function it's in.
    Closure(Id<som_ast::Expr>, Vec<TypeId>),
    /// The body of a closure that captures nothing, as a function of its own: without the
    /// closure to take first.
    ClosureFunction(Id<som_ast::Expr>, Vec<TypeId>),
    /// A `@const`'s initializer, in the function instance it's in.
    Init(Id<som_ast::Const>, Owner),
}

/// `None` outside any generic function instance, or in one with no parameters.
type Owner = Option<(Id<Func>, Vec<TypeId>)>;

#[derive(Clone, Copy)]
struct LoopTargets {
    exit: BlockId,
    /// The start of a `loop`, a `while`'s condition, a `for`'s step to the next value.
    next: BlockId,
    /// How many scopes were open where it started: those opened since end at either.
    depth: usize,
    /// The `for` loop, which `break x;` and `continue x;` name by its variable.
    stmt: Option<Id<Stmt>>,
}

fn concrete(types: &TypeTable, ty: TypeId) -> bool {
    match types.get(ty) {
        // A closure's type is the type checker's: in MIR, it's the struct it becomes. A call
        // in a type is the value it gives, once it's worked out.
        Ty::Param(_) | Ty::Var(_) | Ty::Error | Ty::Closure(..) | Ty::Any(..) | Ty::Call(..) => {
            false
        }
        t => t.children().into_iter().all(|child| concrete(types, child)),
    }
}

struct FnBuilder<'l, 'a> {
    l: &'l mut Lowerer<'a>,
    /// `None` for a `@const`'s initializer, and for a closure.
    func: Option<Id<Func>>,
    /// The closure whose body it is, if it's one.
    closure: Option<Id<som_ast::Expr>>,
    /// Whose generic parameters it has: its own, or for an initializer, its constant's.
    owner: Owner,
    typed: TypedRef<'a>,
    span: Span,
    subst: Subst<'a>,
    locals: Arena<LocalDecl>,
    /// Each starts out `Unreachable`, and stays that way if nothing terminates it.
    blocks: Arena<Block>,
    terminated: HashSet<BlockId>,
    current: BlockId,
    bindings: HashMap<DefId, Local>,
    /// Inside a closure's body: where each variable it captures is, through its first
    /// parameter, the closure.
    captures: HashMap<DefId, Place>,
    /// In a closure's body: the expressions reading a part of a variable it captures,
    /// `g.camera`, each that capture's place.
    capture_uses: HashMap<Id<som_ast::Expr>, Place>,
    /// The `let` locals of each enclosing scope.
    scopes: Vec<Vec<Local>>,
    loops: Vec<LoopTargets>,
    /// Places the source read, with where, not yet claimed by the statement using them.
    reads: Vec<(Place, Span)>,
    two_phase: Vec<Local>,
    moved_into: Vec<(Local, Local)>,
    /// In the `else` of a `T!` that failed, given no name, innermost last: the failure, which
    /// a `fail` there keeps.
    handling: Vec<Local>,
}
