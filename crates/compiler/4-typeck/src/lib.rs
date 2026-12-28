//! Type checking by unification. `Typed` is a set of side tables keyed by AST ids, holding
//! no inference variables.

mod check;
mod consts;
mod error;
mod exhaustive;
pub mod failures;
mod impls;
mod contents;
pub mod stubs;
mod ty;
mod unify;

/// `impls`, by the name other crates know it by.
pub mod traits {
    pub use crate::impls::*;
}

pub use consts::{ConstValue, ConstValues, const_number, const_number_with};
pub use error::{NotForC, TypeError, Unused};
pub use ty::{FloatTy, IntTy, Ty, TypeCall, TypeId, TypeTable, Value};

use som_ast::{Ast, Expr, Func, Id, Pattern, Stmt, Struct};
use som_base::PerId;
use som_resolve::{DefId, Names};
use std::collections::{HashMap, HashSet};

pub fn check(ast: &Ast, names: &Names) -> (Typed, Vec<TypeError>) {
    let checked = check_with(ast, names, &ConstValues::default());
    (checked.typed, checked.errors)
}

/// A constant computed by running code that's needed here (an array length, an `@if`) but
/// isn't in `known` goes in `needed`: errors it causes aren't reported, and the program is
/// checked again once it's known.
pub fn check_with(ast: &Ast, names: &Names, known: &ConstValues) -> Checked {
    check_from(ast, names, known, None, false).0
}

pub use check::Base;

/// Like [`check_with`], keeping what's been checked for a program checked after it
/// ([`check_after`]): the standard library's, checked once.
pub fn check_unit(ast: &Ast, names: &Names, known: &ConstValues) -> (Checked, Base) {
    let (checked, base) = check_from(ast, names, known, None, true);
    (checked, base.expect("kept"))
}

/// Like [`check_with`], for a program after the unit `base` is of: its nodes, which `ast`
/// begins with, aren't checked again. `known` is what the program's own constants are.
pub fn check_after(ast: &Ast, names: &Names, known: &ConstValues, base: &Base) -> Checked {
    check_from(ast, names, known, Some(base), false).0
}

/// [`check_after`], keeping what's been checked as [`check_unit`] does: a library's, after the
/// standard library and the libraries it uses.
pub fn check_unit_after(
    ast: &Ast,
    names: &Names,
    known: &ConstValues,
    base: &Base,
) -> (Checked, Base) {
    let (checked, kept) = check_from(ast, names, known, Some(base), true);
    (checked, kept.expect("kept"))
}

fn check_from(
    ast: &Ast,
    names: &Names,
    known: &ConstValues,
    base: Option<&Base>,
    keep: bool,
) -> (Checked, Option<Base>) {
    let mut checker = match base {
        Some(base) => check::Checker::from_base(ast, names, base.clone()),
        None => check::Checker::new(ast, names),
    };
    checker.known = checker.known.with(known);
    checker.know_calls(&known.calls);
    let (mut typed, mut errors, needed, kept) = checker.run_keeping(keep);
    let needed_calls = typed.table.unknown_calls().to_vec();
    // What met a value still to be worked out isn't known yet: said, if it still isn't, once
    // that value is.
    if !needed.is_empty() || !needed_calls.is_empty() {
        errors.retain(|e| !matches!(e, TypeError::CannotInfer { .. }));
    }
    // What each `T!` can fail with: only worked out of a program that checks.
    if errors.is_empty() {
        let (failures, failing) = failures::infer(ast, names, &typed);
        typed.failures = failures;
        errors.extend(failing);
    }
    let checked = Checked {
        typed,
        errors,
        needed,
        needed_calls,
    };
    (checked, kept)
}

pub use check::InstanceBase;

/// Checks one instance of generic `func`, its parameters bound to `args`. Types go into
/// `table` (lowering's), which is given back, so its ids stay valid. Only errors inside `regions` are kept: the rest
/// of the body was checked once, generically.
///
/// The declarations of the whole program, which an instance doesn't change but for its own
/// signature, are found once, by the first: `template` holds them for the rest.
/// `SOM_INSTANCES_FROM_SCRATCH` finds them again for each, as was done before.
pub fn check_instance(
    ast: &Ast,
    names: &Names,
    known: &ConstValues,
    table: TypeTable,
    func: Id<Func>,
    args: &[TypeId],
    regions: &[som_base::Span],
    outer: &Typed,
    template: &mut Option<InstanceBase>,
) -> (Typed, TypeTable, Vec<TypeError>) {
    let (mut typed, errors) = if std::env::var_os("SOM_INSTANCES_FROM_SCRATCH").is_some() {
        let mut checker = check::Checker::with_table(ast, names, table);
        checker.known = known.clone();
        checker.outer_closures = outer.records.closures.clone();
        checker.run_instance(func, args)
    } else {
        let table = match template {
            Some(_) => table,
            None => {
                let (base, left) = check::Checker::instance_base(ast, names, known, table);
                *template = Some(base);
                left
            }
        };
        let base = template.as_ref().expect("made above");
        let mut checker = check::Checker::after_declarations(ast, names, base, table);
        checker.known = known.clone();
        checker.outer_closures = outer.records.closures.clone();
        checker.outer_sigs = Some(outer.funcs.clone());
        checker.run_instance_after(func, args)
    };
    let inside = |error: &TypeError| {
        let diagnostic = error.to_diagnostic();
        let Some(label) = diagnostic.labels.iter().find(|l| l.is_primary) else {
            return false;
        };
        let at = &label.span;
        regions.iter().any(|region| {
            region.source.identifier() == at.source.identifier()
                && region.start_offset <= at.start_offset
                && at.start_offset < region.start_offset + region.length
        })
    };
    let errors = errors.into_iter().filter(|e| inside(e)).collect();
    let table = std::sync::Arc::unwrap_or_clone(std::mem::take(&mut typed.table));
    let table = typed.erased(table);
    (typed, table, errors)
}

pub struct Checked {
    pub typed: Typed,
    pub errors: Vec<TypeError>,
    /// Constants that must be computed by running code first, in the order first needed.
    pub needed: Vec<Id<som_ast::Const>>,
    /// Likewise, calls in types: `@channels(Alpha::Translucent)`.
    pub needed_calls: Vec<TypeCall>,
}

/// Whether member `func`'s `@if`s hold for a `receiver` value, for the editor's completions.
/// `None` on a generic type's value.
pub fn member_holds(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    func: Id<Func>,
    receiver: TypeId,
) -> Option<bool> {
    if ast.funcs[func].when.is_empty() {
        return Some(true);
    }
    let mut checker = check::Checker::with_table(ast, names, TypeTable::clone(&typed.table));
    checker.known = typed.const_values.clone();
    checker.member_holds_in(typed.impls.clone(), func, receiver)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct Signature {
    pub params: Vec<TypeId>,
    pub ret: TypeId,
}

/// What an anonymous function takes and gives, and what it captures of the variables around
/// it: all in terms of the type parameters of `owner`, the function it's in.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ClosureSig {
    pub owner: Option<Id<som_ast::Func>>,
    pub params: Vec<TypeId>,
    pub ret: TypeId,
    pub captures: Vec<Capture>,
    /// The expressions in its body (nested closures' too) that read a capture: each is the
    /// capture's field of the closure, `(expression, capture)`.
    pub uses: Vec<(Id<Expr>, usize)>,
}

/// What a closure captures: a variable, or the part of one it reads, `g.camera`, when the
/// variable doesn't copy and the part does (or is all it reads). Copied if it copies, and
/// lent otherwise.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Capture {
    pub def: DefId,
    /// The fields from the variable to what's captured: none for the variable itself.
    pub path: Vec<Box<str>>,
    pub ty: TypeId,
    /// An expression in the closure reading it, `g.camera`: where the closure is made,
    /// what's captured is that expression's place. `None` for the variable itself.
    pub expr: Option<Id<Expr>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Typed {
    /// Of an instance: the default until lowering is done, whose table has its types.
    pub table: std::sync::Arc<TypeTable>,
    exprs: PerId<Expr, TypeId>,
    locals: HashMap<DefId, TypeId>,
    funcs: PerId<Func, Signature>,
    /// Values that become a struct → `From`'s `from` and its type arguments.
    conversions: HashMap<Id<Expr>, (DefId, Vec<TypeId>)>,
    /// Generic calls (`Call`, `MethodCall`, or a `Var` naming one) → their type arguments.
    type_args: HashMap<Id<Expr>, Vec<TypeId>>,
    /// References to arrays used where a slice is expected (`&numbers` for a `[i32]`), and
    /// `[mut T]`s used where a `[T]` is.
    sliced: HashMap<Id<Expr>, TypeId>,
    /// Values made an `any Trait` where used, `NotFound { .. }` passed for an `any Display` →
    /// that type. Made after whatever else they become but a `T!`.
    made_any: HashMap<Id<Expr>, TypeId>,
    /// Every `impl` block, indexed like `Names::impls`.
    pub impls: impls::Impls,
    /// The constant values it was checked with.
    const_values: ConstValues,
    /// The constants without a written type that are numbers written out: each use is the
    /// type it's used as, so it's made from the constant's value where it's used.
    untyped: HashSet<Id<som_ast::Const>>,
    /// Each distinct type and the type it's made like, which lowering makes it.
    distinct: HashMap<DefId, TypeId>,
    /// Each distinct type's parameters, which what it's made like is written in terms of.
    distinct_params: HashMap<DefId, Vec<DefId>>,
    records: Records,
    /// What each function giving a `T!` can fail with.
    pub failures: failures::Failures,
}

/// What the prover couldn't show in a `@draft`: each is checked as the program runs, and stops it
/// where it doesn't hold.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, Debug, som_base::units::Units)]
pub struct Unproven {
    /// The index of each `xs[i]` of an array or slice not known to be inside it.
    pub indexes: HashSet<Id<Expr>>,
    /// The divisor of each integer `/` and `%` not known not to be 0.
    pub divisors: HashSet<Id<Expr>>,
    /// Integers used as another integer type, not known to fit it.
    pub conversions: HashSet<Id<Expr>>,
    /// Calls → the conditions of the `@require`s not known to hold there.
    pub requires: HashMap<Id<Expr>, Vec<Id<Expr>>>,
}

impl Unproven {
    /// How many checks it takes.
    pub fn count(&self) -> usize {
        let requires: usize = self.requires.values().map(Vec::len).sum();
        self.indexes.len() + self.divisors.len() + self.conversions.len() + requires
    }

    pub fn extend(&mut self, more: Unproven) {
        self.indexes.extend(more.indexes);
        self.divisors.extend(more.divisors);
        self.conversions.extend(more.conversions);
        for (call, conditions) in more.requires {
            let all = self.requires.entry(call).or_default();
            all.extend(conditions);
            all.sort();
            all.dedup();
        }
    }
}

/// Holds no inference variables, so it moves into `Typed` as is.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, som_base::units::Units)]
pub(crate) struct Records {
    /// Each value parameter of a plain enum's type → its first variant: what lowering stands
    /// in for it, generic code being lowered once with stand-ins for the borrow checker.
    pub(crate) first_variants: HashMap<DefId, DefId>,
    /// Field types of each struct; for an enum, every variant's fields, one after another.
    pub(crate) structs: PerId<Struct, Vec<TypeId>>,
    pub(crate) common: PerId<Struct, Vec<CommonField>>,
    pub(crate) patterns: HashMap<Id<Pattern>, PatternInfo>,
    pub(crate) receivers: HashMap<Id<Expr>, Receiver>,
    /// Calls and function values naming an overloaded function → the one they name.
    pub(crate) callees: HashMap<Id<Expr>, DefId>,
    pub(crate) trait_ops: HashMap<Id<Expr>, som_lang::LangTrait>,
    /// `match` arms that never finish, like `{ return 0; }`: they give no value.
    pub(crate) diverging: HashSet<Id<Expr>>,
    /// Calls of functions that never return, `-> @impossible`.
    pub(crate) never_returning: HashSet<Id<Expr>>,
    /// `[value; N]` → `N`, as an array type's length.
    pub(crate) counts: HashMap<Id<Expr>, TypeId>,
    pub(crate) methods: HashMap<Id<Expr>, DefId>,
    pub(crate) fields: HashMap<Id<Expr>, usize>,
    /// Variables something changes: assigned to, lent `&mut`, or changed in place. A `mut`
    /// on one not among them is needless.
    pub(crate) changed: HashSet<DefId>,
    /// Reads of a `prop mut`, `v.x` → the place inside the value it names, `.components[0]`.
    pub(crate) aliases: HashMap<Id<Expr>, Vec<AliasStep>>,
    /// Anonymous functions → what each takes, gives and captures.
    pub(crate) closures: HashMap<Id<Expr>, ClosureSig>,
    /// Functions used where a `fn(…)` is expected, `is_even` in `count(xs, is_even)`: each
    /// gives its address.
    pub(crate) fn_pointers: HashSet<Id<Expr>>,
    /// The traits that can be an `any Trait`: each method callable without knowing the type.
    pub(crate) any_traits: HashSet<DefId>,
    /// `.on_click(event)` → the field `on_click` is, holding the function called.
    pub(crate) field_calls: HashMap<Id<Expr>, usize>,
    /// Expressions that become an optional where used: `5` in `let x: i32? = 5`.
    pub(crate) wrapped: HashSet<Id<Expr>>,
    /// Expressions that become a `T!` holding them where used: `5` in `fn f() -> i32! { 5 }`.
    /// What else they become, `wrapped` or `sliced`, comes first.
    pub(crate) ok_wrapped: HashSet<Id<Expr>>,
    /// `match`es on a `T!` → their `fail …` arms.
    pub(crate) failure_arms: HashMap<Id<Expr>, FailureArms>,
    /// `&mut T`s used where a `&T` is expected: each lent as `&*r`.
    pub(crate) downgraded: HashSet<Id<Expr>>,
    /// Text in quotes used where a `&string` is expected: `"/"` of `path.split("/")`, lent.
    pub(crate) lent_text: HashSet<Id<Expr>>,
    /// `From::from` calls whose argument becomes what's expected there without them:
    /// `string::from("a")` where a `string` is expected.
    pub(crate) needless_froms: HashSet<Id<Expr>>,
    /// Reads of an optional place inside `if x { … }`: they read the value it holds.
    pub(crate) narrowed_reads: HashSet<Id<Expr>>,
    /// `x else y` where `x` is an optional place known to hold a value, inside `if x { … }`:
    /// the `else` never runs.
    pub(crate) narrowed_fallbacks: HashSet<Id<Expr>>,
    /// Operands read through the references they are, with how many: `self * self` of a
    /// `&i32` through one, `x % 2` of a `&&i32` through two.
    pub(crate) read_through: HashMap<Id<Expr>, usize>,
    /// Plain `+`, `-` and `*` the prover showed never go past an end of their type: they're
    /// worked out without a check.
    pub(crate) fits: HashSet<Id<Expr>>,
    /// What isn't proven in a `@draft`, which is checked as the program runs.
    pub(crate) unproven: Unproven,
    /// Integers used where another integer type is expected → that type: `a` in
    /// `let b: u16 = a` of a `u8`. One that may not fit is for the prover to show does.
    pub(crate) int_conversions: HashMap<Id<Expr>, TypeId>,
    /// `as` conversions where what they convert to is what's expected anyway → where. The
    /// prover says which convert nothing that wouldn't be without them.
    pub(crate) cast_sites: HashMap<Id<Expr>, CastSite>,
    /// `as` of a type with a `Cast` for what it's converted to → `Cast`'s `cast`, and its type
    /// arguments: the type converted, then the one it's converted to.
    pub(crate) casts: HashMap<Id<Expr>, (DefId, Vec<TypeId>)>,
    /// `Rc<T>`s read through to what they share: `node` in `node.value`, a `&T` from its `get`.
    pub(crate) shared: HashSet<Id<Expr>>,
    /// Places read through extra references for a field or method: `n` in `n.len` of a
    /// `&&string` → how many, for it to be a `&string`.
    pub(crate) derefs: HashMap<Id<Expr>, usize>,
    /// Receivers lent to their `iter` first: `numbers` in `numbers.where(…)`.
    pub(crate) auto_iter: HashSet<Id<Expr>>,
    /// Of those, the ones whose values copy, given as copies: `numbers.where(x => x > 2)`.
    pub(crate) auto_copies: HashSet<Id<Expr>>,
    pub(crate) loops: HashMap<Id<Stmt>, Loop>,
    /// `@if`s → whether the condition holds: which branch there is.
    pub(crate) settled_ifs: HashMap<Id<Stmt>, bool>,
    /// `@if`s whose condition is a function's generic parameters: checked for each instance.
    pub(crate) regions: HashSet<Id<Stmt>>,
    /// The functions with such an `@if`.
    pub(crate) per_instance: HashSet<Id<Func>>,
    /// `@for f in T` over a generic type, in one instance: the copy for `T`'s struct.
    pub(crate) chosen_arms: HashMap<Id<Stmt>, Id<Expr>>,
    /// `match`es over a generic enum's variants: checked for each instance.
    pub(crate) match_regions: HashSet<Id<Expr>>,
    /// Those, in one instance: the copy for `T`'s enum.
    pub(crate) chosen_matches: HashMap<Id<Expr>, Id<Expr>>,
    pub(crate) array_methods: HashMap<Id<Expr>, ArrayMethod>,
    pub(crate) pointer_methods: HashMap<Id<Expr>, PointerMethod>,
}

/// Where an `as` conversion is whose type is expected there anyway, which says what it
/// could be left out of.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum CastSite {
    /// Where a type is asked for: a `let`'s, a parameter's, what a function gives. An
    /// integer that fits would be converted.
    Expected,
    /// An index, which any integer that fits would do as, a distinct one too.
    Index,
    /// An operand of arithmetic, whose other operand is of its type: an integer of a type
    /// whose every value is one of it would be widened.
    Operand,
    /// A distinct integer converted to the type it's made like, in arithmetic with another
    /// of that type that's an index: `address as u12 + i as u12`. Without it the sum is the
    /// distinct type, worked out the same, which does as an index.
    Unwrap,
}

/// A field every variant of an enum has, by the same name and type. It's reached without a
/// `match` and stored outside the variants, in the same place for all.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct CommonField {
    pub name: Box<str>,
    /// Where it is in each variant's fields, as an index into the enum's payload.
    pub payload: Vec<usize>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// `a.len()` for `fn len(self: &List)` is `(&a).len()`.
    Borrow { mutable: bool },
    /// `r.area()` for `fn area(self: Point)`, with `r` a `&Point`, is `(*r).area()`.
    Deref,
    /// A `&mut self` lent to a `&self` method: `(&*self).get()`.
    Share,
}

/// A step from a value to the place a `prop mut` names inside it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub enum AliasStep {
    /// The struct's field at this index, with its name.
    Field(usize, Box<str>),
    /// The array's element at this index, written out.
    Index(u64),
}

/// The `fail …` arms of a `match` on a `T!`: what's covered, for checking once what it can
/// fail with is worked out.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct FailureArms {
    /// An arm matching any failure: `fail e`, `fail _`, `_`.
    pub catch_all: bool,
    /// For each struct or enum with arms of its own, in order: whether they match all of its
    /// values, and the first one's pattern.
    pub kinds: Vec<(DefId, bool, Id<Pattern>)>,
    /// For those that don't match all, arms that would: `fail Bad::Late`.
    pub missing: Vec<(DefId, Vec<String>)>,
}

/// What a `fail …` pattern matches.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// `fail e`: any failure, `e` the `Error`.
    Any,
    /// `fail NotFound { path }`, `fail ParseError::Empty`: a failure with a value of this
    /// struct or enum, which the pattern after `fail` matches through a reference.
    Of(DefId),
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct PatternInfo {
    /// Matched against a `T!`, it matches the `T` held: `5` against an `i32!`. Before
    /// `unwraps`, as a `T?!` holds an optional.
    pub unwraps_ok: bool,
    /// A `fail …` pattern, matched against a `T!`.
    pub failed: Option<Failed>,
    /// Matched against an optional, it matches the value held: `Circle(r)` against a `Shape?`.
    pub unwraps: bool,
    /// For a variant pattern or a bare name naming one.
    pub variant: Option<usize>,
    /// The enum `variant` is one of.
    pub strukt: Option<Id<Struct>>,
    /// For a variant pattern: the field each of its patterns matches, in the order written.
    pub fields: Vec<usize>,
    /// A binding matched through a reference borrows instead of copying or moving: whether
    /// as `&mut`.
    pub by_ref: Option<bool>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loop {
    Range,
    Elements {
        take: Take,
    },
    /// Until `next` gives `none`. With `copied`, the iterator gives references to values that
    /// copy, and the loop takes copies.
    Iterator {
        start: Start,
        copied: bool,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// Of an array it owns whose elements copy, or of one it borrows.
    Copy,
    /// From `&array` or a slice, to elements that move rather than copy.
    Ref,
    /// From `&mut array` or a `&mut [T]`.
    RefMut,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// `for x in list.iter()`.
    Itself,
    /// `for x in &value`: `IterRef::iter` makes it.
    Iter,
    /// `for x in &mut value`: `IterMut::iter_mut` makes it.
    IterMut,
    /// `for x in value`: `IterOwned::into_iter` makes it, from the value given up.
    IntoIter,
}

som_lang::named_enum! {
    pub enum ArrayMethod {
        Len = "len",
        /// A copy of the element, or `none` past the end.
        Get = "get",
        GetRef = "get_ref",
        GetMut = "get_mut",
        /// Returns whether `i` was in bounds.
        Set = "set",
        /// A `str`'s bytes, as a `[u8]`. Only text has it.
        Bytes = "bytes",
        /// `none` if the range isn't within the elements. Text gives text.
        Slice = "slice",
        SliceMut = "slice_mut",
    }
}

som_lang::named_enum! {
    /// Raw memory operations that nothing checks: a `*T`'s, on the one `T` it
    /// points to. The standard library's `impl *[T] where T`, whose `@require`s do, is built on them.
    pub enum PointerMethod {
        Free = "free",
        /// Copied or moved out.
        Take = "take",
        /// Without reading or freeing what was there.
        Put = "put",
        At = "at",
        AtMut = "at_mut",
        IsNull = "is_null",
        /// Of a `*T`, to the first of a number of `T`s: that many, as a `*[T]`.
        Many = "many",
        /// A `*[T]`'s own, how many slots it has: read as a property, `slots.capacity`.
        Capacity = "capacity",
        /// Of a `*usize`, a count of what owns something together, right on every thread.
        Owners = "owners",
        /// One more owner.
        Retain = "retain",
        /// One owner fewer. Gives whether that was the last.
        Release = "release",
    }
}

impl PointerMethod {
    /// Arguments after the pointer.
    pub fn arity(self) -> usize {
        match self {
            PointerMethod::Put | PointerMethod::Many => 1,
            _ => 0,
        }
    }

    /// Read as a property, `slots.capacity`, rather than called.
    pub fn is_prop(self) -> bool {
        self == PointerMethod::Capacity
    }

    /// Only a `*usize` has it.
    pub fn counts(self) -> bool {
        matches!(
            self,
            PointerMethod::Owners | PointerMethod::Retain | PointerMethod::Release
        )
    }
}

impl ArrayMethod {
    pub(crate) fn text_only(self) -> bool {
        self == ArrayMethod::Bytes
    }

    /// Read as a property, `items.len`, rather than called.
    pub(crate) fn is_prop(self) -> bool {
        self == ArrayMethod::Len
    }

    pub(crate) fn method_names(text: bool) -> Vec<String> {
        (ArrayMethod::ALL.iter())
            .filter(|m| !m.is_prop() && (text || !m.text_only()))
            .map(|m| m.name().to_string())
            .collect()
    }

    /// Arguments after the array.
    pub fn arity(self) -> usize {
        match self {
            ArrayMethod::Len | ArrayMethod::Bytes => 0,
            ArrayMethod::Get
            | ArrayMethod::GetRef
            | ArrayMethod::GetMut
            | ArrayMethod::Slice
            | ArrayMethod::SliceMut => 1,
            ArrayMethod::Set => 2,
        }
    }
}

impl som_ast::Settled for Typed {
    fn settled_if(&self, stmt: Id<Stmt>) -> Option<bool> {
        Typed::settled_if(self, stmt)
    }

    fn chosen_match(&self, expr: Id<Expr>) -> Option<Id<Expr>> {
        Typed::chosen_match(self, expr)
    }

    fn never_returns(&self, expr: Id<Expr>) -> bool {
        Typed::never_returns(self, expr)
    }
}

impl Typed {
    pub fn ty(&self, id: TypeId) -> &Ty {
        self.table.get(id)
    }

    pub fn expr(&self, expr: Id<Expr>) -> TypeId {
        // One an instance doesn't have.
        self.exprs.get(expr).copied().unwrap_or(self.table.error)
    }

    /// Whether plain `+`, `-` or `*` `expr` was shown never to go past an end of its type.
    pub fn fits(&self, expr: Id<Expr>) -> bool {
        self.records.fits.contains(&expr)
    }

    /// Says `exprs` never go past an end of their type, as the prover showed.
    pub fn mark_fits(&mut self, exprs: impl IntoIterator<Item = Id<Expr>>) {
        self.records.fits.extend(exprs);
    }

    /// What isn't proven in a `@draft`: what lowering checks.
    pub fn unproven(&self) -> &Unproven {
        &self.records.unproven
    }

    pub fn mark_unproven(&mut self, unproven: Unproven) {
        self.records.unproven.extend(unproven);
    }

    /// Every plain `+`, `-` and `*` shown never to go past an end of its type.
    pub fn all_fits(&self) -> impl Iterator<Item = Id<Expr>> + '_ {
        self.records.fits.iter().copied()
    }

    /// False in an `@if` checked for each instance, or where checking failed.
    pub fn is_checked_expr(&self, expr: Id<Expr>) -> bool {
        !matches!(self.ty(self.expr(expr)), Ty::Error)
    }

    pub fn local(&self, def: DefId) -> TypeId {
        self.locals[&def]
    }

    /// `None` for a definition never checked, as in code with errors.
    pub fn try_local(&self, def: DefId) -> Option<TypeId> {
        self.locals.get(&def).copied()
    }

    pub fn func(&self, func: Id<Func>) -> &Signature {
        &self.funcs[func]
    }

    /// Whether an `any` holds a function for trait method `m`, so the implementation's runs:
    /// one without a body always; one with a default body if it could be one without, lending
    /// `self` and neither taking nor giving a `Self`, so an implementation may write its own.
    /// Any other default body is called with `Self` the `any`.
    /// `trait_params` is how many parameters the trait has, `Self` among them.
    pub fn held_by_any(&self, ast: &Ast, names: &Names, m: Id<Func>, trait_params: usize) -> bool {
        let func = &ast.funcs[m];
        if func.body.is_none() {
            return true;
        }
        let params = names.type_params(m);
        let Some(&this) = params.first() else {
            return false;
        };
        if params.len() > trait_params {
            return false;
        }
        let sig = self.func(m);
        let lent = sig.params.first().is_some_and(|&p| {
            matches!(self.ty(p), Ty::Ref { to, .. } if *self.ty(*to) == Ty::Param(this))
        });
        let mentions = |ty: TypeId| self.mentions(ty, this);
        lent && !sig.params[1..].iter().any(|&p| mentions(p)) && !mentions(sig.ret)
    }

    fn mentions(&self, ty: TypeId, param: DefId) -> bool {
        let t = self.ty(ty);
        *t == Ty::Param(param) || t.children().into_iter().any(|c| self.mentions(c, param))
    }

    /// For an enum, its payload: every variant's fields, one after another.
    pub fn fields(&self, s: Id<Struct>) -> &[TypeId] {
        &self.records.structs[s]
    }

    /// In the order the first variant declares them. A `Field` on an enum reads the one at its
    /// `field` index.
    pub fn common_fields(&self, s: Id<Struct>) -> &[CommonField] {
        &self.records.common[s]
    }

    pub fn is_common(&self, s: Id<Struct>, index: usize) -> bool {
        self.records.common[s]
            .iter()
            .any(|c| c.payload.contains(&index))
    }

    /// For an overloaded name, the one whose types fit; otherwise what the resolver found.
    pub fn callee(&self, expr: Id<Expr>, names: &Names) -> Option<DefId> {
        self.records
            .callees
            .get(&expr)
            .copied()
            .or_else(|| names.expr(expr))
    }

    /// `Eq` for `==` on a struct implementing it, `Add` for `+`.
    pub fn operator_trait(&self, expr: Id<Expr>) -> Option<som_lang::LangTrait> {
        self.records.trait_ops.get(&expr).copied()
    }

    /// Whether `trait_` can be an `any Trait`.
    pub fn can_be_any(&self, trait_: DefId) -> bool {
        self.records.any_traits.contains(&trait_)
    }

    /// `From`'s `from`, which `expr` goes through to become the struct expected where it's
    /// used, with its type arguments: the struct, then `expr`'s type.
    pub fn conversion(&self, expr: Id<Expr>) -> Option<(DefId, &[TypeId])> {
        self.conversions
            .get(&expr)
            .map(|(d, args)| (*d, args.as_slice()))
    }

    /// `From::from` calls whose argument alone becomes what's expected where they are:
    /// `string::from("a")` where a `string` is expected.
    pub fn needless_froms(&self) -> impl Iterator<Item = Id<Expr>> + '_ {
        self.records.needless_froms.iter().copied()
    }

    /// `Cast`'s `cast`, which `expr`, an `as`, calls, with its type arguments: the type it
    /// converts, then the one it converts to.
    pub fn cast(&self, expr: Id<Expr>) -> Option<(DefId, &[TypeId])> {
        (self.records.casts.get(&expr)).map(|(d, args)| (*d, args.as_slice()))
    }

    pub fn receiver(&self, expr: Id<Expr>) -> Option<Receiver> {
        self.records.receivers.get(&expr).copied()
    }

    pub fn pattern(&self, pattern: Id<Pattern>) -> Option<&PatternInfo> {
        self.records.patterns.get(&pattern)
    }

    /// Whether `expr` calls a function that never returns, `-> @impossible`.
    pub fn never_returns(&self, expr: Id<Expr>) -> bool {
        self.records.never_returning.contains(&expr)
    }

    pub fn diverges(&self, expr: Id<Expr>) -> bool {
        self.records.diverging.contains(&expr)
    }

    /// `N` of `[value; N]`, in terms of the enclosing function's value parameters if any.
    pub fn count(&self, expr: Id<Expr>) -> TypeId {
        self.records.counts[&expr]
    }

    /// Whether something changes variable `def`: assigned to, lent `&mut`, or changed in place.
    pub fn changed(&self, def: DefId) -> bool {
        self.records.changed.contains(&def)
    }

    pub fn method(&self, expr: Id<Expr>) -> Option<DefId> {
        self.records.methods.get(&expr).copied()
    }

    pub fn field(&self, expr: Id<Expr>) -> Option<usize> {
        self.records.fields.get(&expr).copied()
    }

    /// For a read of a `prop mut`, `v.x`: the place inside `v` it names, `.components[0]`.
    pub fn alias(&self, expr: Id<Expr>) -> Option<&[AliasStep]> {
        self.records.aliases.get(&expr).map(Vec::as_slice)
    }

    /// For a method call that calls a field's function, `.on_click(event)`: the field.
    pub fn field_call(&self, expr: Id<Expr>) -> Option<usize> {
        self.records.field_calls.get(&expr).copied()
    }

    pub fn type_args(&self, expr: Id<Expr>) -> &[TypeId] {
        self.type_args.get(&expr).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The slice type `expr` becomes where it's used, if it does: a reference to an array, or
    /// a `[mut T]` where a `[T]` is expected.
    pub fn made_any(&self, expr: Id<Expr>) -> Option<TypeId> {
        self.made_any.get(&expr).copied()
    }

    pub fn sliced_to(&self, expr: Id<Expr>) -> Option<TypeId> {
        self.sliced.get(&expr).copied()
    }

    /// Whether `@if` `stmt` is checked for each instance of its function rather than here.
    pub fn is_region(&self, stmt: Id<Stmt>) -> bool {
        self.records.regions.contains(&stmt)
    }

    /// What's checked per instance: `@if`s on generic parameters and members only some
    /// instances have. Errors found checking an instance are kept only inside these.
    pub fn region_spans(&self, ast: &Ast) -> Vec<som_base::Span> {
        let regions = self
            .records
            .regions
            .iter()
            .map(|&stmt| ast.stmts.span(stmt).clone());
        let members = (self.records.per_instance.iter())
            .filter(|&&func| !ast.funcs[func].when.is_empty())
            .map(|&func| ast.funcs.span(func).clone());
        // A function's end, where one not returning on every path is said: whether it does
        // depends on which way its `@if`s go.
        let ends = (self.records.per_instance.iter())
            .filter_map(|&func| ast.funcs[func].body)
            .map(|body| ast.exprs.span(body).last_char());
        let matches = self
            .records
            .match_regions
            .iter()
            .map(|&m| ast.exprs.span(m).clone());
        regions.chain(members).chain(ends).chain(matches).collect()
    }

    /// A `match` over a generic enum with `@for (i, k) in T` arms, in one instance: the copy
    /// written out for `T`'s enum.
    pub fn chosen_match(&self, expr: Id<Expr>) -> Option<Id<Expr>> {
        self.records.chosen_matches.get(&expr).copied()
    }

    pub fn regions(&self) -> impl Iterator<Item = Id<Stmt>> + '_ {
        self.records.regions.iter().copied()
    }

    /// `@for f in T` over a generic type, in one instance: the copy written out for `T`'s
    /// struct, a block.
    pub fn chosen_arm(&self, stmt: Id<Stmt>) -> Option<Id<Expr>> {
        self.records.chosen_arms.get(&stmt).copied()
    }

    /// Value parameter `param`'s first variant, if its type is a plain enum: `Opaque` of
    /// `A: Alpha`.
    pub fn first_variant(&self, param: DefId) -> Option<DefId> {
        self.records.first_variants.get(&param).copied()
    }

    pub fn is_per_instance(&self, func: Id<Func>) -> bool {
        self.records.per_instance.contains(&func)
    }

    pub fn const_values(&self) -> &ConstValues {
        &self.const_values
    }

    /// The types as lowering has them: each distinct type the type it's made like, and so
    /// each type holding one, `&Color`, `[Color; 3]`, holding that.
    pub fn lowering_table(&self) -> TypeTable {
        self.erased(TypeTable::clone(&self.table))
    }

    /// `table`, which has the types it was checked with, as lowering has them.
    fn erased(&self, mut table: TypeTable) -> TypeTable {
        // One with parameters, `Color<4>`: what it's made like with its arguments, for each
        // there is now and each made later.
        for (&def, params) in &self.distinct_params {
            if let Some(&inner) = self.distinct.get(&def) {
                table.erase_distinct(def, params.clone(), inner);
            }
        }
        // A distinct type made like another: rounds until one changes nothing, of which there
        // are as many as there are at most.
        for _ in 0..=self.distinct.len() {
            let mut changed = false;
            for (&def, &inner) in &self.distinct {
                if let Some(id) = table.find(&Ty::Struct(def, Vec::new())) {
                    changed |= table.make_like(id, inner);
                }
            }
            if !changed {
                break;
            }
        }
        table
    }

    /// The type distinct type `def` is made like: `Vec3` of `type Color = distinct Vec3;`.
    pub fn distinct_inner(&self, def: DefId) -> Option<TypeId> {
        self.distinct.get(&def).copied()
    }

    /// Whether constant `c` is a number whose type each use decides: `@const W = 640;`.
    pub fn is_untyped(&self, c: Id<som_ast::Const>) -> bool {
        self.untyped.contains(&c)
    }

    pub fn const_value(&self, c: Id<som_ast::Const>) -> Option<ConstValue> {
        self.const_values.get(c)
    }

    pub fn const_number(&self, ast: &Ast, names: &Names, expr: Id<Expr>) -> Option<i128> {
        const_number_with(ast, names, &self.const_values, expr)
    }

    /// `true` for an `@if`'s first branch, `false` for its `else`; `None` for an `if` decided
    /// at run time.
    pub fn settled_if(&self, stmt: Id<Stmt>) -> Option<bool> {
        self.records.settled_ifs.get(&stmt).copied()
    }

    pub fn for_loop(&self, stmt: Id<Stmt>) -> Option<Loop> {
        self.records.loops.get(&stmt).copied()
    }

    pub fn array_method(&self, expr: Id<Expr>) -> Option<ArrayMethod> {
        self.records.array_methods.get(&expr).copied()
    }

    pub fn pointer_method(&self, expr: Id<Expr>) -> Option<PointerMethod> {
        self.records.pointer_methods.get(&expr).copied()
    }

    /// Reads the value a narrowed optional holds, rather than the optional.
    pub fn is_narrowed(&self, expr: Id<Expr>) -> bool {
        self.records.narrowed_reads.contains(&expr)
    }

    /// Whether `x else y`, `expr`, is of an optional place known to hold a value there: its
    /// `else` never runs, and `x` alone reads the value.
    pub fn is_narrowed_fallback(&self, expr: Id<Expr>) -> bool {
        self.records.narrowed_fallbacks.contains(&expr)
    }

    /// Operand `expr`, a reference to a number or `bool`, is read through: `self * self` of a
    /// `&i32` multiplies the numbers.
    /// How many references operand `expr` is read through: 0 if it's used as it is.
    pub fn read_through(&self, expr: Id<Expr>) -> usize {
        self.records.read_through.get(&expr).copied().unwrap_or(0)
    }

    /// Where `as` conversion `expr` is, if its type is expected there anyway.
    pub fn cast_site(&self, expr: Id<Expr>) -> Option<CastSite> {
        self.records.cast_sites.get(&expr).copied()
    }

    /// The integer type `expr` is converted to where it's used, if another than its own.
    pub fn int_conversion(&self, expr: Id<Expr>) -> Option<TypeId> {
        self.records.int_conversions.get(&expr).copied()
    }

    /// `expr`, an `Rc<T>`, is read through to what it shares (`node` in `node.value`), as the
    /// `&T` its `get` gives.
    pub fn is_shared_read(&self, expr: Id<Expr>) -> bool {
        self.records.shared.contains(&expr)
    }

    /// How many references more than one place `expr` is read through, for a field or method
    /// of what they refer to: 1 for `n` in `n.len` of a `&&string`.
    pub fn derefs(&self, expr: Id<Expr>) -> usize {
        self.records.derefs.get(&expr).copied().unwrap_or(0)
    }

    /// `numbers` in `numbers.where(…)`: an iterator's method called on what makes one,
    /// which is lent to its `iter` for it, `numbers.iter().where(…)`.
    pub fn is_auto_iter(&self, expr: Id<Expr>) -> bool {
        self.records.auto_iter.contains(&expr)
    }

    /// Whether `expr`'s iterator, made by `auto_iter`, is wrapped to give copies.
    pub fn is_auto_copies(&self, expr: Id<Expr>) -> bool {
        self.records.auto_copies.contains(&expr)
    }

    /// Text in quotes used where a `&string` is expected: lent as `&"…"` is.
    pub fn is_lent_text(&self, expr: Id<Expr>) -> bool {
        self.records.lent_text.contains(&expr)
    }

    /// A `&mut T` used where a `&T` is expected: lent as `&*expr`, so it's still usable after.
    pub fn is_downgraded(&self, expr: Id<Expr>) -> bool {
        self.records.downgraded.contains(&expr)
    }

    /// What anonymous function `closure` takes, gives and captures.
    pub fn closure(&self, closure: Id<Expr>) -> Option<&ClosureSig> {
        self.records.closures.get(&closure)
    }

    /// Whether `expr`, of a function's own type, gives the function's address.
    pub fn is_fn_pointer(&self, expr: Id<Expr>) -> bool {
        self.records.fn_pointers.contains(&expr)
    }

    pub fn is_wrapped(&self, expr: Id<Expr>) -> bool {
        self.records.wrapped.contains(&expr)
    }

    pub fn failure_arms(&self, expr: Id<Expr>) -> Option<&FailureArms> {
        self.records.failure_arms.get(&expr)
    }

    pub fn is_ok_wrapped(&self, expr: Id<Expr>) -> bool {
        self.records.ok_wrapped.contains(&expr)
    }

    pub fn display(&self, id: TypeId, names: &Names) -> String {
        self.table.display(id, names)
    }
}
