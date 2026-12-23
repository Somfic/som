//! Checks what has to be known where it's needed, once every type is: that an index is
//! inside what it indexes, and that each `@require` of a function holds where it's called.
//! Nothing is checked as the program runs, so what can't be known here isn't allowed.
//!
//! Each function body is gone through in the order it runs, learning what holds as it
//! goes (see [`facts`]): an `if`'s condition inside it, and its opposite after it when it
//! returns; a `while`'s condition; a `for` loop's range; a `let`'s value; the function's
//! own `@require`s. What's learned about a place is forgotten when it may change: assigned,
//! lent as `&mut`, or given to a method taking `&mut self`.

mod called;
pub mod conditions;
mod calls;
mod bounds;
mod changes;
mod elements;
pub mod error;
pub mod facts;
pub mod findings;
mod index;
mod invariants;
pub mod knowledge;
mod overflow;
mod values;
mod walk;
mod writes;

use som_ast::{Ast, Expr, Func, Id, Stmt};
use som_resolve::{DefId, DefKind, Names};
use som_typeck::{Typed, Unproven};
use som_typeck::{Ty, TypeId};

pub use error::ProveError;
use facts::{Facts, Term, Value};
use som_base::Span;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub fn prove(ast: &Ast, names: &Names, typed: &Typed) -> Vec<ProveError> {
    prove_all(ast, names, typed, false).errors
}

/// What proving a program finds besides what's wrong.
pub struct Proven {
    pub errors: Vec<ProveError>,
    /// Where each `as` conversion is that converts nothing that wouldn't be without it:
    /// ` as u16` of `let wide: u16 = byte as u16`.
    pub needless_casts: Vec<Span>,
    /// The plain `+`, `-` and `*` that never go past an end of their type.
    pub fits: Vec<Id<Expr>>,
    /// What isn't proven in a `@draft`, no error there.
    pub unproven: Unproven,
    /// How many `@draft`s have something in `unproven`.
    pub drafts: usize,
    /// The conditions that are always true, or never.
    pub settled: Vec<conditions::Settled>,
    /// What else is found: an operation that always stops the program, a range with nothing
    /// in it, a `@require` that never holds or always does, an `else` that never runs.
    pub found: Vec<findings::Found>,
    /// What's known of each integer variable where it's used, when asked for.
    pub known: HashMap<Id<Expr>, knowledge::Knowledge>,
}

/// `prove`, with what else it finds. With `precompiled_too`, the standard library's
/// functions are gone through as well, for which of their `+`s fit: where it wasn't
/// precompiled with them worked out. What's wrong in them was said when it was checked.
pub fn prove_all(ast: &Ast, names: &Names, typed: &Typed, precompiled_too: bool) -> Proven {
    prove_all_knowing(ast, names, typed, precompiled_too, false)
}

/// `prove_all`, with `knowing`: also what's known of each integer variable where it's used.
pub fn prove_all_knowing(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    precompiled_too: bool,
    knowing: bool,
) -> Proven {
    let mut prover = Prover::new(ast, names, typed, HashMap::new());
    prover.knowing = knowing;
    // The standard library was proven when it was checked on its own.
    let own = |id: Id<Func>| !ast.is_precompiled(names.def(names.func(id)).module);
    for (id, _) in ast.funcs.iter() {
        if own(id) {
            prover.check_wheres(id);
        }
    }
    for (id, func) in ast.funcs.iter().filter(|&(id, _)| precompiled_too || own(id)) {
        let errors_before = prover.errors.len();
        // A member only some instances have is proven for each: what's in it depends on them.
        if typed.is_per_instance(id) && !func.when.is_empty() {
            continue;
        }
        if let Some(body) = func.body {
            prover.facts = Facts::default();
            prover.place_ints.clear();
            prover.impl_block = names.impl_of(id);
            prover.proving = Some(id);
            prover.quiet = typed.is_per_instance(id)
                || (names.impl_of(id)).is_some_and(|i| typed.impls[i].attribute.is_some());
            prover.assume_requires(id);
            prover.expr(body);
            // A body that's a value, not a block: `fn add(&mut self, v: T) = self.push(v);`.
            if !matches!(ast.exprs[body], Expr::Block { .. }) {
                prover.check_ensures(id, Some(body), &ast.funcs[id].name.span);
                prover.check_invariants_at_end(id, &ast.funcs[id].name.span);
            }
        }
        if !own(id) {
            prover.errors.truncate(errors_before);
        }
    }
    // Their `@require`s and `@contract`s, from their types and each other alone.
    for (id, _) in ast.funcs.iter().filter(|&(id, _)| own(id)) {
        let stand_ins = typed.is_per_instance(id)
            || (names.impl_of(id)).is_some_and(|i| typed.impls[i].attribute.is_some());
        if !stand_ins {
            prover.judge_func_attributes(id);
        }
    }
    for (s, _) in ast.structs.iter() {
        if !ast.is_precompiled(names.def(names.strukt(s)).module) {
            prover.judge_struct_contracts(s);
        }
    }
    prover.proving = None;
    prover.impl_block = None;
    // A constant's value, worked out while compiling: its calls' `@require`s too, `at(5)` of
    // `@require i < 3` an error here rather than whatever running it gives.
    for (c, constant) in ast.consts.iter() {
        if typed.is_checked_expr(constant.value)
            && !ast.is_precompiled(names.def(names.const_def(c)).module)
        {
            prover.facts = Facts::default();
            prover.expr(constant.value);
        }
    }
    let mut needless: Vec<Span> = (prover.needless_casts.iter())
        .filter(|&(_, &needless)| needless)
        .filter_map(|(&cast, _)| as_part(ast.exprs.span(cast)))
        .collect();
    needless.sort_by_key(|span| (span.source.identifier().to_string(), span.start_offset));
    let fits = (prover.fits.iter()).filter(|&(_, &fits)| fits).map(|(&expr, _)| expr).collect();
    Proven {
        settled: prover.settled(),
        found: prover.findings(),
        known: std::mem::take(&mut prover.known),
        unproven: std::mem::take(&mut prover.unproven),
        drafts: prover.drafts.len(),
        errors: prover.errors,
        needless_casts: needless,
        fits,
    }
}

/// The ` as T` of conversion `cast`.
fn as_part(cast: &Span) -> Option<Span> {
    let at = cast.get_text().rfind(" as ")?;
    let start = cast.start_offset + at;
    let end = cast.start_offset + cast.length;
    Some(Span::from_range(start..end, cast.source.clone()))
}

/// Proves one instance of function `func`, checked for that instance (`typed`), its generic
/// value parameters standing for `values` (`N` for 3): its body, where `@if N >= 3` is
/// known. Only what's wrong inside `regions` (its `@if`s on them) is said: the rest of it was
/// proven once, for every instance.
pub fn prove_instance(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    func: Id<som_ast::Func>,
    values: &[(DefId, i128)],
    regions: &[Span],
) -> Vec<ProveError> {
    let mut prover = Prover::new(ast, names, typed, values.iter().copied().collect());
    prover.impl_block = names.impl_of(func);
    prover.instance = true;
    if let Some(body) = ast.funcs[func].body {
        prover.proving = Some(func);
        prover.assume_requires(func);
        prover.expr(body);
    }
    (prover.errors.into_iter())
        .filter(|error| {
            regions
                .iter()
                .any(|region| starts_inside(error.span(), region))
        })
        .collect()
}

fn starts_inside(span: &Span, region: &Span) -> bool {
    region.source.identifier() == span.source.identifier()
        && region.start_offset <= span.start_offset
        && span.start_offset < region.start_offset + region.length
}

/// What facts are about: a variable or a field or property of one, `xs.len`; or an
/// array's length that isn't written out, `N` of `[T; N]`.
#[derive(Clone, PartialEq, Debug)]
pub enum Place {
    Path { root: DefId, path: Vec<Box<str>> },
    Len(DefId),
    /// What a place never below 0 divided by a number from 2 is: `n / 3`.
    Quotient(Box<Place>, i128),
    /// What a place never below 0 times a number from 2 is: `at * 2`.
    Product(Box<Place>, i128),
    /// What two places added together are: `start + count`. Made with `Place::sum`.
    Sum(Box<Place>, Box<Place>),
}

impl Place {
    fn var(root: DefId) -> Place {
        Place::Path {
            root,
            path: Vec::new(),
        }
    }

    /// Whether this is `other`, or inside it: `xs.len` is inside `xs`.
    pub(crate) fn within(&self, other: &Place) -> bool {
        match (self, other) {
            (
                Place::Path { root, path },
                Place::Path {
                    root: other_root,
                    path: other_path,
                },
            ) => root == other_root && path.starts_with(other_path),
            // Changes with what it's of.
            (Place::Quotient(of, _) | Place::Product(of, _), _) => of.within(other),
            (Place::Sum(a, b), _) => a.within(other) || b.within(other),
            _ => false,
        }
    }

    /// The variables it's of.
    pub(crate) fn roots(&self) -> Vec<DefId> {
        match self {
            Place::Path { root, .. } | Place::Len(root) => vec![*root],
            Place::Quotient(of, _) | Place::Product(of, _) => of.roots(),
            Place::Sum(a, b) => [a.roots(), b.roots()].concat(),
        }
    }

    /// `a + b`, the same place whichever is written first.
    pub(crate) fn sum(a: Place, b: Place) -> Place {
        let (a, b) = if format!("{a:?}") <= format!("{b:?}") { (a, b) } else { (b, a) };
        Place::Sum(Box::new(a), Box::new(b))
    }

    /// The two places it adds, if it's a sum.
    pub(crate) fn added(&self) -> Option<(&Place, &Place)> {
        match self {
            Place::Sum(a, b) => Some((a, b)),
            _ => None,
        }
    }
}

impl Value<Place> {
    fn term_place(&self) -> &Place {
        match &self.term {
            Term::Place(place) => place,
            Term::Zero => unreachable!("made from a place"),
        }
    }

    /// The variable or field this is, as it is: not `xs.len - 1`.
    fn into_path(self) -> Option<(DefId, Vec<Box<str>>)> {
        match self {
            Value {
                term: Term::Place(Place::Path { root, path }),
                minus: Term::Zero,
                offset: 0,
            } => Some((root, path)),
            _ => None,
        }
    }
}

/// How a condition's parameters are read: at a call, as the arguments given for them.
type Subst<'s> = &'s dyn Fn(DefId) -> Option<Value<Place>>;

fn as_is(_: DefId) -> Option<Value<Place>> {
    None
}

struct Prover<'a> {
    ast: &'a Ast,
    names: &'a Names,
    typed: &'a Typed,
    facts: Facts<Place>,
    errors: Vec<ProveError>,
    /// What isn't proven in a `@draft`: checked as the program runs.
    unproven: Unproven,
    /// The `@draft`s with something in `unproven`.
    drafts: HashSet<Id<Func>>,
    /// One instance is being proven, after it's lowered: too late for a check.
    instance: bool,
    /// Each `as` conversion gone through → whether it converted nothing, every time it was.
    needless_casts: HashMap<Id<Expr>, bool>,
    /// Each plain `+`, `-` and `*` gone through → whether it fit its type, every time it was.
    fits: HashMap<Id<Expr>, bool>,
    /// The integer type of each place read: what a place bounds `i + 1` below says whether
    /// its type holds it.
    place_ints: Vec<(Place, som_lang::IntTy)>,
    /// The statements being gone through, innermost last: where a fix puts a check.
    within: Vec<Within>,
    /// Proving one instance: the numbers its generic value parameters stand for.
    bound: HashMap<DefId, i128>,
    /// The impl block of the method being proven: whose properties its trait's `@require`s
    /// read, `self.len` of `Index`'s being the block's own `len`.
    impl_block: Option<som_resolve::ImplId>,
    /// At a call whose `@require`s are being checked, what it's called on's type: the numbers
    /// in it, `2048` of a `Synced<i32, 2048>`, are what its `self`'s type's parameters stand for.
    receiver_ty: Option<TypeId>,
    /// How many properties' bodies are being read through, one inside another.
    prop_depth: usize,
    /// The function being proven: where it ends, its `self`'s `@contract`s are checked.
    proving: Option<Id<Func>>,
    /// For each loop being gone through, innermost last: what's known at each `continue`
    /// and each `break`.
    loops: Vec<LoopExits>,
    /// Going round a loop of a few times once for each: one inside isn't gone round so too.
    each_time: bool,
    /// Each `&mut self` method's fields of `self` it may change, as `writes` finds them.
    writes: RefCell<HashMap<Id<Func>, Option<Rc<[Box<str>]>>>>,
    /// Closures written at a call for a parameter with a `@contract kernel(i) => …`: what
    /// holds of their parameters in their bodies.
    closure_facts: HashMap<Id<Expr>, Vec<facts::Cond<Place>>>,
    /// Each condition judged → what it was every time it was, and where it is.
    conditions: HashMap<Id<Expr>, (Option<conditions::Seen>, conditions::At)>,
    /// How many comparisons, `&&`s and `||`s, or `assert`s, are being gone through, one
    /// inside another: only the outermost is judged, its sides with it, and nothing in an
    /// `assert`.
    judging: usize,
    /// Conditions of the function being proven aren't judged: one written for every type
    /// marked with an attribute, or proven for each instance, is proven here with stand-ins
    /// (an enum with no variants), which say nothing of what it does for a real one.
    quiet: bool,
    /// Whether to note what's known of each variable where it's used (`note_known`).
    knowing: bool,
    known: HashMap<Id<Expr>, knowledge::Knowledge>,
    /// Going through a loop's body only to try what holds each time round it: nothing's found.
    trying: usize,
    /// Each plain `+`, `-` and `*` gone through → whether it went past an end of its type, every
    /// time it was; and what it would have been, where that's known.
    stops: HashMap<Id<Expr>, bool>,
    stop_ranges: HashMap<Id<Expr>, Option<(i128, i128)>>,
    /// Each shift gone through → whether it moved every bit out, every time it was.
    shifted_out: HashMap<Id<Expr>, bool>,
    lossy_casts: HashMap<Id<Expr>, bool>,
    cast_ranges: HashMap<Id<Expr>, (i128, i128)>,
    /// Each `for` over a range → whether the range was empty, every time it was gone through.
    empty_ranges: HashMap<Id<Stmt>, bool>,
    /// Each `x else y` whose `else` never runs → the function that never fails, of a `T!`.
    needless_elses: HashMap<Id<Expr>, Option<Id<Func>>>,
    /// Each `xs.get(i) else …` → whether `i` was inside `xs`, every time it was gone through.
    gets: HashMap<Id<Expr>, bool>,
    /// Each `x.max(n)`, `x.min(n)` and `x.clamp(a, b)` of integers → whether it changed nothing,
    /// every time it was gone through.
    bounds_kept: HashMap<Id<Expr>, bool>,
    /// Each `xs.clamped(i)` → whether `i` was inside `xs`, every time it was gone through.
    clamps_kept: HashMap<Id<Expr>, bool>,
    /// Each arm of a `match`, by its place in it → whether what's known of the scrutinee ruled
    /// it out, every time it was gone through.
    arms_never: HashMap<(Id<Expr>, usize), bool>,
    /// Each loop nothing in leaves, from what's known where it's entered.
    endless: HashMap<Id<Stmt>, bool>,
    /// Each `f()?` of an `f` that never fails → that function.
    needless_tries: HashMap<Id<Expr>, Id<Func>>,
    /// Each `+%`, `-|` and the like → whether the plain operator would have fit, every time it
    /// was gone through.
    wraps_kept: HashMap<Id<Expr>, bool>,
    /// What's found of `@require`s and `@contract`s.
    found: Vec<findings::Found>,
}

/// What's known where a loop's time round ends early, `continue`, and where it's left, `break`.
#[derive(Default)]
pub(crate) struct LoopExits {
    pub continues: Vec<Facts<Place>>,
    pub breaks: Vec<Facts<Place>>,
}

/// What's being gone through, for where a check would go.
enum Within {
    /// A statement, with the rest of its block after it, and whether the block ends in a
    /// value.
    Stmt {
        stmt: Id<Stmt>,
        rest: Vec<Id<Stmt>>,
        tail: bool,
    },
    /// A value that's no block and no statement: a match arm's body, or a block's last value.
    /// What the arm binds, or the block's `let`s, are only known there, so a check goes
    /// around it, where it gives no value.
    Value { body: Id<Expr>, unit: bool },
}

impl<'a> Prover<'a> {
    fn new(ast: &'a Ast, names: &'a Names, typed: &'a Typed, bound: HashMap<DefId, i128>) -> Self {
        Prover {
            ast,
            names,
            typed,
            facts: Facts::default(),
            errors: Vec::new(),
            unproven: Unproven::default(),
            drafts: HashSet::new(),
            instance: false,
            needless_casts: HashMap::new(),
            fits: HashMap::new(),
            place_ints: Vec::new(),
            within: Vec::new(),
            bound,
            impl_block: None,
            receiver_ty: None,
            prop_depth: 0,
            proving: None,
            loops: Vec::new(),
            writes: RefCell::default(),
            closure_facts: HashMap::new(),
            conditions: HashMap::new(),
            judging: 0,
            quiet: false,
            knowing: false,
            known: HashMap::new(),
            each_time: false,
            trying: 0,
            stops: HashMap::new(),
            stop_ranges: HashMap::new(),
            shifted_out: HashMap::new(),
            lossy_casts: HashMap::new(),
            cast_ranges: HashMap::new(),
            empty_ranges: HashMap::new(),
            needless_elses: HashMap::new(),
            gets: HashMap::new(),
            bounds_kept: HashMap::new(),
            clamps_kept: HashMap::new(),
            arms_never: HashMap::new(),
            endless: HashMap::new(),
            needless_tries: HashMap::new(),
            wraps_kept: HashMap::new(),
            found: Vec::new(),
        }
    }
}

impl Prover<'_> {
    /// Whether what isn't proven here is checked as the program runs: in a `@draft`. It takes the
    /// standard library to say what failed.
    fn drafting(&self) -> bool {
        !self.instance
            && !self.ast.strict
            && self.proving.is_some_and(|func| self.ast.funcs[func].draft)
            && self.names.lang_struct(som_lang::LangStruct::Failure).is_some()
    }

    /// Leaves what `add` adds to be checked as the program runs. Not while only trying a loop: what
    /// isn't proven is found when it's gone through for real, as errors are.
    fn leave_unproven(&mut self, add: impl FnOnce(&mut Unproven)) {
        if self.trying > 0 || self.each_time {
            return;
        }
        add(&mut self.unproven);
        self.drafts.extend(self.proving);
    }

    fn callee(&self, call: Id<Expr>) -> Option<Id<Func>> {
        match self.names.def(self.typed.callee(call, self.names)?).kind {
            DefKind::Func(func) => Some(func),
            _ => None,
        }
    }

    fn method(&self, expr: Id<Expr>) -> Option<Id<Func>> {
        match self.names.def(self.typed.method(expr)?).kind {
            DefKind::Func(func) => Some(func),
            _ => None,
        }
    }

    /// Whether method `func` takes its `self` as `&mut`, and so may change it.
    fn takes_mut_self(&self, func: Id<Func>) -> bool {
        (self.typed.func(func).params.first())
            .is_some_and(|&p| matches!(self.typed.ty(p), Ty::Ref { mutable: true, .. }))
    }

    fn expr_ty(&self, expr: Id<Expr>) -> Option<TypeId> {
        // `a.len` of an array or slice is typed as whatever integer it's used as, `i32` where
        // nothing says; what it is is a `usize`.
        if let Expr::Field { object, ref field } = self.ast.exprs[expr]
            && &*field.name == som_lang::LEN
            && matches!(
                self.typed.ty(self.through_ref(self.typed.expr(object))),
                Ty::Array { .. } | Ty::Slice(_)
            )
            && let Some(usize) = self.typed.table.lookup(&Ty::Int(som_lang::IntTy::USize))
        {
            return Some(usize);
        }
        Some(self.typed.expr(expr))
    }

    fn is_bool(&self, expr: Id<Expr>) -> bool {
        self.expr_ty(expr)
            .is_some_and(|ty| matches!(self.typed.ty(ty), Ty::Bool))
    }

    fn is_integer(&self, expr: Id<Expr>) -> bool {
        self.expr_ty(expr)
            .is_some_and(|ty| matches!(self.typed.ty(self.as_int(ty)), Ty::Int(_)))
    }

    fn is_unsigned(&self, expr: Id<Expr>) -> bool {
        self.expr_ty(expr).is_some_and(|ty| self.is_unsigned_ty(ty))
    }

    fn is_unsigned_ty(&self, ty: TypeId) -> bool {
        matches!(self.typed.ty(self.as_int(ty)), Ty::Int(int) if !int.is_signed())
    }

    /// `ty` read as a number: through a reference, and a distinct type as what it's made
    /// like, so an `Address` that's a `u4` is known to be below 16.
    fn as_int(&self, ty: TypeId) -> TypeId {
        let ty = self.through_ref(ty);
        match self.typed.ty(ty) {
            Ty::Struct(def, args) if args.is_empty() => self.typed.distinct_inner(*def).unwrap_or(ty),
            _ => ty,
        }
    }

    /// `pair[0]`, or `size.w` of a tuple with names: the tuple, and the name its value has in
    /// it, `0`, the same however it's read. `None` for anything else.
    pub(crate) fn tuple_part(&self, expr: Id<Expr>) -> Option<(Id<Expr>, Box<str>)> {
        let (Expr::Field { object, .. } | Expr::Index { object, .. }) = self.ast.exprs[expr] else {
            return None;
        };
        let at = self.typed.field(expr)?;
        let mut ty = self.typed.expr(object);
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(def, _) = *self.typed.ty(ty) else {
            return None;
        };
        (self.names.is_tuple(def)).then(|| (object, at.to_string().into()))
    }

    fn through_ref(&self, ty: TypeId) -> TypeId {
        match *self.typed.ty(ty) {
            Ty::Ref { to, .. } => to,
            _ => ty,
        }
    }
}
