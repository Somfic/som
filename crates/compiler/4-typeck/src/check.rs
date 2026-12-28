use som_ast::{Ast, BinOp, Expr, Func, Id, Settled, Span, Stmt};
use som_base::PerId;
use som_resolve::{DefId, ImplId, Names};
use std::collections::{HashMap, HashSet};

use crate::error::TypeError;
use crate::ty::{Ty, TypeId};
use crate::unify::{Unifier, VarKind};
use crate::{Records, Signature, Typed};

mod call;
mod closures;
mod coerce;
mod compile_time;
mod construct;
mod conversions;
mod diagnose;
mod distinct;
mod any;
mod expr;
mod failing;
mod field;
mod items;
mod lower_types;
mod matching;
mod method;
mod moves;
mod mutability;
mod narrow;
mod operator_traits;
mod ops;
mod privacy;
mod stmt;
mod traits;
mod tuples;

use call::PendingCall;
use narrow::Narrowing;

impl Settled for Checker<'_> {
    fn settled_if(&self, stmt: Id<Stmt>) -> Option<bool> {
        self.records.settled_ifs.get(&stmt).copied()
    }

    fn chosen_match(&self, expr: Id<Expr>) -> Option<Id<Expr>> {
        self.records.chosen_matches.get(&expr).copied()
    }

    fn never_returns(&self, expr: Id<Expr>) -> bool {
        self.records.never_returning.contains(&expr)
    }
}

pub(crate) struct Checker<'a> {
    ast: &'a Ast,
    names: &'a Names,
    u: Unifier,
    errors: Vec<TypeError>,
    exprs: PerId<Expr, Option<TypeId>>,
    locals: HashMap<DefId, TypeId>,
    sigs: PerId<Func, Signature>,
    type_args: HashMap<Id<Expr>, Vec<TypeId>>,
    sliced: HashMap<Id<Expr>, TypeId>,
    /// Values made an `any Trait` where used → that type.
    made_any: HashMap<Id<Expr>, TypeId>,
    /// Values that become a struct through its `From`: the trait's `from` and its type arguments.
    conversions: HashMap<Id<Expr>, (DefId, Vec<TypeId>)>,
    records: Records,
    /// Every `impl` block, indexed like `Names::impls`.
    impls: crate::impls::Impls,
    hints: Hints,
    /// The arguments of calls to C's functions, `extern`s: where a `string` is said to need
    /// `.c_str`.
    for_c: HashSet<Id<Expr>>,
    /// Arguments looked at before their call was checked (`number_by_args`), and what they are: not to be inferred twice.
    looked_at: HashMap<Id<Expr>, TypeId>,
    deferred: Deferred,
    value_params: HashMap<DefId, TypeId>,
    /// Optional places known to hold a value here, innermost last.
    narrowed: Vec<Narrowing>,
    next_narrowing: usize,
    pub(crate) known: crate::ConstValues,
    /// Checking one instance of a function: the program's anonymous functions, checked where
    /// they're written, so one passed in can be called.
    pub(crate) outer_closures: HashMap<Id<Expr>, crate::ClosureSig>,
    /// Checking one instance: each function's signature, as the program's check has it.
    pub(crate) outer_sigs: Option<PerId<Func, Signature>>,
    /// Constants needed before their values are known: worked out by running code.
    needed: Vec<Id<som_ast::Const>>,
    /// Checking one instance: what its generic parameters stand for.
    bound: HashMap<DefId, TypeId>,
    /// Checking one instance after the whole program's declarations: the function, which is
    /// the only one of its own to check.
    instance: Option<Id<Func>>,
    returns: Option<(TypeId, Option<Span>)>,
    current_func: Option<Id<Func>>,
    loop_depth: usize,
    /// Aliases being expanded, innermost last: one met again refers to itself.
    expanding: Vec<DefId>,
    /// Functions called in types whose signatures are being lowered, innermost last.
    calling: Vec<Id<Func>>,
    /// Aliases already reported as referring to themselves, so each is reported once.
    cyclic: HashSet<DefId>,
    /// What the generic parameters of aliases being expanded stand for; outside an expansion,
    /// a parameter stands for itself.
    alias_args: HashMap<DefId, TypeId>,
    /// Functions whose bodies have been checked, or are being.
    checked: HashSet<Id<Func>>,
    checked_consts: HashSet<Id<som_ast::Const>>,
    /// The constants without a written type whose value is a number written out, or made of
    /// them: each use is whatever number type it's used as, as the number written there would
    /// be. By what kind of number.
    untyped: HashMap<Id<som_ast::Const>, VarKind>,
    /// Each distinct type, `type Color = distinct Vec3;`, and the type it's made like.
    distinct: HashMap<DefId, TypeId>,
    /// Each distinct type's parameters, and each one's default: `N` and `3` of
    /// `type Color<N: usize = 3> = distinct Vector<N, f32>`.
    distinct_params: HashMap<DefId, (Vec<DefId>, Vec<Option<Id<som_ast::TypeExpr>>>)>,
    /// A distinct type's method of the type it's made like being called: that type, and the
    /// distinct one for it in what else the method takes and gives. Taken by the call.
    delegating: Option<(TypeId, TypeId)>,
    /// `P is Call<&I::Item, bool>` → `[&I::Item, bool]` for `P` and `Call`, the trait's
    /// defaults filled in. Lowered once, before any instance binds the parameters.
    bound_args: HashMap<(DefId, DefId), Vec<TypeId>>,
    /// `I is Iterator<Item = T>` → for `(I, Iterator)`, `[(0, T)]`: the trait's associated
    /// types the bound says, by place.
    assoc_bounds: HashMap<(DefId, DefId), Vec<(usize, TypeId)>>,
    /// `F is fn(&T) -> bool` → `fn(&T) -> bool`, for `F`. Lowered with `bound_args`.
    signatures: HashMap<DefId, TypeId>,
    /// A type parameter's variable in a call → how what's given for it is called, so an
    /// anonymous function given for it knows its parameters' types.
    expected_calls: HashMap<TypeId, TypeId>,
    /// The anonymous functions whose bodies are being checked, innermost last.
    open_closures: Vec<Id<Expr>>,
    /// Each `any Trait` written, and where: whether the trait can be one is checked once
    /// every signature is known.
    anys: Vec<(DefId, Span)>,
    /// Where what.s checked now starts: what.s before was checked with the units before, and
    /// is only read now.
    from: From,
}

/// What's checked now: the units from `unit` on.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default)]
pub(crate) struct From {
    pub unit: som_ast::UnitId,
}

/// What checking a unit (the standard library) left, for a program checked after it to go on
/// from ([`Checker::from_base`]) rather than check it again.
#[derive(serde::Serialize, serde::Deserialize, Clone, som_base::units::Units)]
pub struct Base {
    /// The session's: a unit's types are interned in it as the unit's read.
    #[units(keep)]
    u: Unifier,
    exprs: PerId<Expr, Option<TypeId>>,
    locals: HashMap<DefId, TypeId>,
    sigs: PerId<Func, Signature>,
    type_args: HashMap<Id<Expr>, Vec<TypeId>>,
    sliced: HashMap<Id<Expr>, TypeId>,
    made_any: HashMap<Id<Expr>, TypeId>,
    conversions: HashMap<Id<Expr>, (DefId, Vec<TypeId>)>,
    records: Records,
    impls: crate::impls::Impls,
    value_params: HashMap<DefId, TypeId>,
    #[units(keep)]
    next_narrowing: usize,
    pub(crate) known: crate::ConstValues,
    cyclic: HashSet<DefId>,
    alias_args: HashMap<DefId, TypeId>,
    checked: HashSet<Id<Func>>,
    checked_consts: HashSet<Id<som_ast::Const>>,
    untyped: HashMap<Id<som_ast::Const>, VarKind>,
    distinct: HashMap<DefId, TypeId>,
    distinct_params: HashMap<DefId, (Vec<DefId>, Vec<Option<Id<som_ast::TypeExpr>>>)>,
    bound_args: HashMap<(DefId, DefId), Vec<TypeId>>,
    assoc_bounds: HashMap<(DefId, DefId), Vec<(usize, TypeId)>>,
    signatures: HashMap<DefId, TypeId>,
    expected_calls: HashMap<TypeId, TypeId>,
    #[units(keep)]
    from: From,
}

/// What instances of generic functions are checked after: the declarations of the whole
/// program, with no body checked, so each is checked from what it would be after the same
/// work, without doing it again.
#[derive(Clone)]
pub struct InstanceBase {
    base: Base,
}

impl Base {
    /// Says `exprs`, plain `+`, `-` and `*`, never go past an end of their type, as the
    /// prover showed: kept with the library for the programs that use it.
    pub fn mark_fits(&mut self, exprs: impl IntoIterator<Item = Id<Expr>>) {
        self.records.fits.extend(exprs);
    }

    /// Says what isn't proven in the library's `@draft`s: kept for the programs that use it, which
    /// lower its generic functions.
    pub fn mark_unproven(&mut self, unproven: crate::Unproven) {
        self.records.unproven.extend(unproven);
    }

    /// Checks what's loaded after it from unit `unit` on: after units taken in.
    pub fn continue_at(&mut self, unit: som_ast::UnitId) {
        self.from.unit = unit;
    }

    /// The session's types, which each unit's are read as.
    pub fn table(&self) -> &crate::TypeTable {
        &self.u.table
    }

    pub fn table_mut(&mut self) -> &mut crate::TypeTable {
        &mut self.u.table
    }

    /// With every type holding an inference variable the type it's settled as: what a later
    /// unit checks against is finished, and holds no variable that unit could decide, nor one
    /// numbered like its own.
    fn finished(mut self) -> Base {
        let finished = self.u.finished();
        self.expected_calls.clear();
        // The table's own types stay as they are: only what's said of the unit's code is read
        // as what it's settled as.
        let table = std::mem::take(&mut self.u.table);
        let mut renumbering = som_base::renumbering::Renumbering::default();
        renumbering.ids_of(finished);
        let bytes = bincode::serialize(&self).expect("a checker's state is written");
        let mut base: Base = som_base::renumbering::reading(renumbering, || bincode::deserialize(&bytes))
            .expect("and read back");
        base.u.table = table;
        base
    }
}

/// What the expression about to be inferred is to its caller: set just before `infer`, which
/// takes them.
#[derive(Default)]
struct Hints {
    /// It's the object of a field access or dereference.
    in_place: bool,
    /// It's a statement's: its value isn't used.
    discarding: bool,
    /// It's an assignment's target: `s[i] = v`, which a slice can't do.
    assigning: bool,
    expected: Option<TypeId>,
    /// What the expression being inferred is expected to be: picks among same-named functions.
    expected_here: Option<TypeId>,
    /// Lowering a `let` annotation, where a generic struct's type arguments can be left out:
    /// `let list: List = [1, 2]`.
    omitted_args_ok: bool,
}

/// Checks that wait until the rest of the program says more about the types involved.
#[derive(Default)]
struct Deferred {
    /// Operators whose operand type wasn't known yet.
    ops: Vec<(Id<Expr>, BinOp, TypeId, TypeId)>,
    /// Values written into text, `n` in `"total: {n}"`: whether they implement `Display`.
    displayed: Vec<(Id<Expr>, TypeId)>,
    /// `From` conversions whose types weren't known well enough to choose one, with where what's
    /// expected came from.
    conversions: Vec<(Id<Expr>, TypeId, TypeId, Option<Span>)>,
    /// A type that has to implement a trait, with the trait's arguments if it has to for
    /// those, `IsEven` and `Test<i32>`, none given being any; and the function whose bound
    /// says so.
    obligations: Vec<(TypeId, DefId, Vec<TypeId>, Span, Option<Id<Func>>)>,
    /// A struct's type argument that has to implement its parameter's bound, as in
    /// `obligations`: only checked of concrete types, as generic code doesn't repeat a
    /// struct's bounds, and `type Iter;` promises nothing of `J::Iter`.
    struct_obligations: Vec<(TypeId, DefId, Vec<TypeId>, Span)>,
    /// A type that has to have a trait by what's in it, `Parallel` or `Owned`, and the argument
    /// whose type it is, if one is.
    by_contents: Vec<(TypeId, DefId, Span, Option<Id<Expr>>)>,
    /// The arguments given for a type parameter that has such a bound, with the type each was
    /// given as and the call.
    given_for: Vec<(TypeId, Span, Id<Expr>)>,
    /// A type that has to be called as a `fn(…) -> …`: what's given for `F is fn(&T) -> bool`.
    called: Vec<(TypeId, TypeId, Span)>,
    /// An associated type that has to be a type: `J::Item` the `i32` a bound
    /// `J is Iterator<Item = i32>` says.
    assoc_equal: Vec<(TypeId, TypeId, Span)>,
    /// `Collect::start()`: a trait's method called by the trait's name, with its type
    /// arguments, `Self` first. What `Self` is can be learned from what the call gives, after
    /// it's checked; the trait's own arguments are settled once it's known.
    trait_calls: Vec<(DefId, Vec<TypeId>)>,
    /// The types of the `@impossible`s, and of calls that never return: what they're used as, or `()`.
    impossibles: Vec<TypeId>,
    /// The names of the values of tuples made without, `(640, 480)`: those of the tuple
    /// it's used as, `(w: u32, h: u32)`, or none, `()`.
    tuple_names: Vec<TypeId>,
    /// Calls that more than one function fits.
    calls: Vec<PendingCall>,
}

impl<'a> Checker<'a> {
    pub fn new(ast: &'a Ast, names: &'a Names) -> Self {
        Self::with_table(ast, names, crate::TypeTable::default())
    }

    /// One whose types are added to `table`, so the ids of the types it has stay theirs.
    pub fn with_table(ast: &'a Ast, names: &'a Names, table: crate::TypeTable) -> Self {
        let mut checker = Self::empty(ast, names, table);
        if let Some(def) = names.lang_struct(som_lang::LangStruct::String) {
            checker.u.table.text = checker.u.table.intern(Ty::Struct(def, Vec::new()));
        }
        checker.grow();
        checker
    }

    /// One with no room for what's checked yet.
    fn empty(ast: &'a Ast, names: &'a Names, table: crate::TypeTable) -> Self {
        Checker {
            ast,
            names,
            u: Unifier::with_table(table),
            errors: Vec::new(),
            exprs: PerId::default(),
            locals: HashMap::new(),
            sigs: PerId::default(),
            type_args: HashMap::new(),
            sliced: HashMap::new(),
            made_any: HashMap::new(),
            conversions: HashMap::new(),
            records: Records::default(),
            impls: crate::impls::Impls::default(),
            hints: Hints::default(),
            for_c: HashSet::new(),
            looked_at: HashMap::new(),
            deferred: Deferred::default(),
            value_params: HashMap::new(),
            narrowed: Vec::new(),
            next_narrowing: 0,
            known: crate::ConstValues::default(),
            outer_closures: HashMap::new(),
            outer_sigs: None,
            needed: Vec::new(),
            bound: HashMap::new(),
            instance: None,
            returns: None,
            current_func: None,
            loop_depth: 0,
            expanding: Vec::new(),
            calling: Vec::new(),
            cyclic: HashSet::new(),
            alias_args: HashMap::new(),
            checked: HashSet::new(),
            checked_consts: HashSet::new(),
            untyped: HashMap::new(),
            distinct: HashMap::new(),
            distinct_params: HashMap::new(),
            delegating: None,
            bound_args: HashMap::new(),
            assoc_bounds: HashMap::new(),
            signatures: HashMap::new(),
            expected_calls: HashMap::new(),
            open_closures: Vec::new(),
            anys: Vec::new(),
            from: From::default(),
        }
    }

    /// Also gives the constants it needed and didn't know, to work out by running code.
    /// What's been checked so far, to go on from: what's after `ast`'s nodes, its
    /// definitions, impl blocks and aliases is a later unit's.
    pub(crate) fn to_base(&self) -> Base {
        Base {
            u: self.u.clone(),
            exprs: self.exprs.clone(),
            locals: self.locals.clone(),
            sigs: self.sigs.clone(),
            type_args: self.type_args.clone(),
            sliced: self.sliced.clone(),
            made_any: self.made_any.clone(),
            conversions: self.conversions.clone(),
            records: self.records.clone(),
            impls: self.impls.clone(),
            value_params: self.value_params.clone(),
            next_narrowing: self.next_narrowing.clone(),
            known: self.known.clone(),
            cyclic: self.cyclic.clone(),
            alias_args: self.alias_args.clone(),
            checked: self.checked.clone(),
            checked_consts: self.checked_consts.clone(),
            untyped: self.untyped.clone(),
            distinct: self.distinct.clone(),
            distinct_params: self.distinct_params.clone(),
            bound_args: self.bound_args.clone(),
            assoc_bounds: self.assoc_bounds.clone(),
            signatures: self.signatures.clone(),
            expected_calls: self.expected_calls.clone(),
            from: From {
                unit: self.ast.unit + 1,
            },
        }
    }

    /// Goes on from `base`, an earlier unit checked: `ast` and `names` are its, with the
    /// program's after them. Only what's the program's is checked.
    pub(crate) fn from_base(ast: &'a Ast, names: &'a Names, base: Base) -> Self {
        let mut checker = Self::empty(ast, names, crate::TypeTable::default());
        let Base {
            u,
            exprs,
            locals,
            sigs,
            type_args,
            sliced,
            made_any,
            conversions,
            records,
            impls,
            value_params,
            next_narrowing,
            known,
            cyclic,
            alias_args,
            checked,
            checked_consts,
            untyped,
            distinct,
            distinct_params,
            bound_args,
            assoc_bounds,
            signatures,
            expected_calls,
            from,
        } = base;
        checker.u = u;
        checker.exprs = exprs;
        checker.locals = locals;
        checker.sigs = sigs;
        checker.type_args = type_args;
        checker.sliced = sliced;
        checker.made_any = made_any;
        checker.conversions = conversions;
        checker.records = records;
        checker.impls = impls;
        checker.value_params = value_params;
        checker.next_narrowing = next_narrowing;
        checker.known = known;
        checker.cyclic = cyclic;
        checker.alias_args = alias_args;
        checker.checked = checked;
        checker.checked_consts = checked_consts;
        checker.untyped = untyped;
        checker.distinct = distinct;
        checker.distinct_params = distinct_params;
        checker.bound_args = bound_args;
        checker.assoc_bounds = assoc_bounds;
        checker.signatures = signatures;
        checker.expected_calls = expected_calls;
        checker.from = from;
        checker.grow();
        checker
    }

    /// Room for what the units checked now have.
    fn grow(&mut self) {
        let ast = self.ast;
        for unit in self.from.unit..=ast.unit {
            self.exprs.grow(unit, ast.exprs.slots(unit));
            self.sigs.grow(unit, ast.funcs.slots(unit));
            self.records.structs.grow(unit, ast.structs.slots(unit));
            self.records.common.grow(unit, ast.structs.slots(unit));
        }
    }

    /// The structs, functions and constants this unit has of its own.
    fn own_structs(&self) -> impl Iterator<Item = (Id<som_ast::Struct>, &'a som_ast::Struct)> + 'a {
        let from = self.from.unit;
        self.ast.structs.iter().filter(move |(id, _)| id.unit() >= from)
    }

    fn own_funcs(&self) -> impl Iterator<Item = (Id<Func>, &'a Func)> + 'a {
        let (from, instance) = (self.from.unit, self.instance);
        (self.ast.funcs.iter()).filter(move |(id, _)| id.unit() >= from || Some(*id) == instance)
    }

    fn own_consts(&self) -> impl Iterator<Item = (Id<som_ast::Const>, &'a som_ast::Const)> + 'a {
        let from = self.from.unit;
        self.ast.consts.iter().filter(move |(id, _)| id.unit() >= from)
    }

    /// The impl blocks of the units checked now, with their ids.
    fn own_impls(&self) -> Vec<(ImplId, &'a som_ast::Impl)> {
        let (ast, from) = (self.ast, self.from.unit);
        (self.names.impls.iter_with_ids())
            .filter(|(id, _)| id.unit() >= from)
            .map(|(id, def)| (id, traits::impl_block(ast, def)))
            .collect()
    }

    /// The type aliases of the units checked now, with their definitions, in the order
    /// they're written.
    fn own_aliases(&self) -> Vec<(&'a som_ast::Alias, DefId)> {
        let from = self.from.unit;
        let items = (self.ast.modules.iter_with_ids())
            .filter(|(m, _)| m.unit() >= from)
            .flat_map(|(_, m)| &m.items)
            .filter_map(|item| match item {
                som_ast::Item::Alias(alias) => Some(alias),
                _ => None,
            });
        let defs = self.names.aliases().iter().filter(|d| d.unit() >= from).copied();
        items.zip(defs).collect()
    }

    /// Whether `def` is this unit's, not an earlier one's.
    fn is_own(&self, def: DefId) -> bool {
        def.unit() >= self.from.unit
    }

    /// With `keep`, also what's been checked, for a later unit to go on from.
    pub fn run_keeping(
        mut self,
        keep: bool,
    ) -> (Typed, Vec<TypeError>, Vec<Id<som_ast::Const>>, Option<Base>) {
        self.check_program();
        let needed = std::mem::take(&mut self.needed);
        let (typed, errors, base) = self.finish_keeping(keep);
        (typed, errors, needed, base)
    }

    /// Checks generic function `func` with its parameters standing for `args`.
    pub fn run_instance(mut self, func: Id<Func>, args: &[TypeId]) -> (Typed, Vec<TypeError>) {
        let params = self.names.type_params(func).to_vec();
        for (def, &arg) in params.into_iter().zip(args) {
            self.bound.insert(def, arg);
        }
        self.check_items(Some(func));
        self.finish()
    }

    /// The declarations of the whole program, in `table`, found once for every instance of a
    /// function to be checked after: and the table they left.
    pub(crate) fn instance_base(
        ast: &'a Ast,
        names: &'a Names,
        known: &crate::ConstValues,
        table: crate::TypeTable,
    ) -> (InstanceBase, crate::TypeTable) {
        let mut checker = Self::with_table(ast, names, table);
        checker.known = known.clone();
        checker.check_declarations();
        let mut base = checker.to_base();
        base.exprs.drop_unset();
        // Each instance has the types of lowering's table, not these.
        let table = std::mem::take(&mut base.u.table);
        (InstanceBase { base }, table)
    }

    /// A checker for an instance, going on from the declarations in `base`, with its types
    /// added to `table`: lowering's, which has the ones `base` has.
    pub(crate) fn after_declarations(
        ast: &'a Ast,
        names: &'a Names,
        base: &InstanceBase,
        table: crate::TypeTable,
    ) -> Self {
        let mut checker = Self::from_base(ast, names, base.base.clone());
        checker.u.move_to(table);
        if let Some(def) = names.lang_struct(som_lang::LangStruct::String) {
            checker.u.table.text = checker.u.table.intern(Ty::Struct(def, Vec::new()));
        }
        checker
    }

    /// Checks generic function `func` with its parameters standing for `args`, after the
    /// declarations of the whole program: only its own signature is made again, since that's
    /// what the arguments change.
    pub(crate) fn run_instance_after(mut self, func: Id<Func>, args: &[TypeId]) -> (Typed, Vec<TypeError>) {
        let params = self.names.type_params(func).to_vec();
        for (def, &arg) in params.into_iter().zip(args) {
            self.bound.insert(def, arg);
        }
        self.instance = Some(func);
        let ast = self.ast;
        self.lower_signature(func, &ast.funcs[func]);
        self.current_func = None;
        self.check_bodies(Some(func));
        self.check_after_bodies();
        self.finish()
    }

    /// `member_holds`, in a program already checked, whose impl blocks are `impls`.
    pub(crate) fn member_holds_in(
        mut self,
        impls: crate::impls::Impls,
        func: Id<Func>,
        receiver: TypeId,
    ) -> Option<bool> {
        self.impls = impls;
        self.member_holds(func, receiver)
    }

    /// Takes the hints, for checking a body elsewhere from inside an expression; `assigning`
    /// stays, since the target is still being inferred.
    fn take_hints(&mut self) -> Hints {
        let assigning = self.hints.assigning;
        std::mem::replace(
            &mut self.hints,
            Hints {
                assigning,
                ..Hints::default()
            },
        )
    }

    fn span(&self, expr: Id<Expr>) -> Span {
        self.ast.exprs.span(expr).clone()
    }
}
