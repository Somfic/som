//! A loan lives as long as some local holds it that may still be read. It flows into anything
//! assigned from its holder whose type can hold a reference, and ends after the last holder's
//! last read, or where its storage dies: `let r = &x` lends `x` up to the last use of `r`.
//! Borrowing `r` itself, `&r`, hands on its loans too, as what it's lent to reads through it.
//! A `&mut` of something holding references, which a write through it can change, keeps both
//! sides' loans while it's held. Temporaries hand their loans on when read whole. What a branch finds
//! to be `none`, or a variant with no reference in it, holds none from there. States merge by union,
//! so "may have been moved" and "may still be borrowed" hold along every path.
//!
//! A call's `&mut` of its receiver, or a `&mut x` argument, is a two-phase borrow: until the
//! call uses it, it counts as shared, so `v.push(v.len())` and `f(&mut x, x.len())` can read
//! `x`. (Rust allows only the receiver.)

mod coroutines;
mod error;
mod liveness;
mod outs;
mod place_name;
mod recursion;
mod variants;

pub use coroutines::split as split_coroutines;
pub use error::BorrowError;

use som_base::Span;
use som_mir::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub fn check(mir: &Mir) -> Vec<BorrowError> {
    check_where(mir, |_| true)
}

/// Checks only the functions `wanted` says to: not the standard library's, checked on its
/// own before. Nor a base's ([`Mir::after`]), checked when it was made.
pub fn check_where(mir: &Mir, wanted: impl Fn(&Function) -> bool + Sync) -> Vec<BorrowError> {
    let functions: Vec<(FuncId, &Function)> =
        (mir.funcs.own_with_ids()).filter(|(_, func)| wanted(func)).collect();
    let of = functions.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    // Each function is checked by itself, so they're checked at once, and what's found is
    // in their order.
    let found = som_base::parallel::map(&functions, |&(id, func)| {
        let mut errors = Vec::new();
        if let Some(body) = &func.body {
            FnChecker::new(mir, body).run(&mut errors);
            coroutines::check(mir, body, &mut errors);
            outs::check(body, &mut errors);
            recursion::check(id, func, body, &mut errors);
        }
        som_base::progress::done(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, of);
        errors
    });
    let mut errors: Vec<BorrowError> = found.into_iter().flatten().collect();
    // A generic function's copies are the same code: once is enough.
    let mut reported = HashSet::new();
    errors.retain(|e| match e {
        BorrowError::EndlessRecursion { span, .. } => {
            reported.insert((span.source.identifier().to_string(), span.start_offset))
        }
        _ => true,
    });
    errors
}

/// Iterates to a fixpoint without reporting, then walks each reachable block once more with
/// its final state, reporting.
fn fixpoint_then_report<S: Clone>(
    body: &Body,
    start: S,
    join: impl FnMut(&mut S, &S) -> bool,
    mut block: impl FnMut(usize, &mut S, bool),
) {
    let entry = dataflow::forward(body, start, |b, state| block(b.index(), state, false), join);
    for (b, state) in entry.into_iter().enumerate() {
        if let Some(mut state) = state {
            block(b, &mut state, true);
        }
    }
}

type LoanId = usize;

struct Loan {
    place: Place,
    mutable: bool,
    span: Span,
    /// The temporary holding it, when it's a two-phase borrow.
    two_phase: Option<Local>,
    /// Made for a closure to hold: what it captures that doesn't copy.
    captured: bool,
}

/// The loans each local holds, kept for the locals that hold any: a function has thousands of
/// locals and most hold nothing, and this is copied and walked at every statement.
#[derive(Clone, PartialEq, Default)]
struct Holds(BTreeMap<usize, BTreeSet<LoanId>>);

static NO_LOANS: BTreeSet<LoanId> = BTreeSet::new();

impl std::ops::Index<usize> for Holds {
    type Output = BTreeSet<LoanId>;

    fn index(&self, local: usize) -> &BTreeSet<LoanId> {
        self.0.get(&local).unwrap_or(&NO_LOANS)
    }
}

impl std::ops::IndexMut<usize> for Holds {
    fn index_mut(&mut self, local: usize) -> &mut BTreeSet<LoanId> {
        self.0.entry(local).or_default()
    }
}

impl Holds {
    /// Each local that holds something, or did, by its number, in order.
    fn iter(&self) -> impl Iterator<Item = (usize, &BTreeSet<LoanId>)> {
        self.0.iter().map(|(&local, loans)| (local, loans))
    }
    fn forget_empty(&mut self) {
        self.0.retain(|_, loans| !loans.is_empty());
    }


    fn iter_mut(&mut self) -> impl Iterator<Item = (usize, &mut BTreeSet<LoanId>)> {
        self.0.iter_mut().map(|(&local, loans)| (local, loans))
    }
}

#[derive(Clone, PartialEq)]
struct State {
    moved: BTreeMap<Place, Span>,
    /// By local.
    holds: Holds,
    /// Two-phase loans not used yet, which count as shared.
    reserved: BTreeSet<LoanId>,
}

impl State {
    /// What `other` has, added to this. Whether that changed anything: it only ever adds, so
    /// whether it did.
    fn join(&mut self, other: &State) -> bool {
        let mut changed = false;
        for (place, span) in &other.moved {
            if !self.moved.contains_key(place) {
                self.moved.insert(place.clone(), span.clone());
                changed = true;
            }
        }
        for (local, theirs) in other.holds.iter() {
            if !theirs.is_empty() {
                let mine = &mut self.holds[local];
                let before = mine.len();
                mine.extend(theirs);
                changed |= mine.len() != before;
            }
        }
        let before = self.reserved.len();
        self.reserved.extend(&other.reserved);
        changed || self.reserved.len() != before
    }

    /// Every loan some local holds, each once, in order: a sorted list, which is made in a
    /// fraction of what a set is, and this is asked for at every statement.
    fn active(&self) -> Vec<LoanId> {
        let mut active: Vec<LoanId> = self.holds.iter().flat_map(|(_, loans)| loans.iter().copied()).collect();
        active.sort_unstable();
        active.dedup();
        active
    }

    fn release(&mut self, local: Local) {
        self.holds.0.remove(&local.index());
        self.moved.retain(|place, _| place.local != local);
    }

    fn held_by_other_than(&self, loan: LoanId, local: Local) -> bool {
        (self.holds.iter())
            .any(|(holder, loans)| holder != local.index() && loans.contains(&loan))
    }

    /// So it's reported once, not again at every later use.
    fn forget(&mut self, loan: LoanId) {
        for (_, holds) in self.holds.iter_mut() {
            holds.remove(&loan);
        }
    }
}

/// Any two elements of an array might be the same one, so indexes all count as equal.
fn overlaps(a: &Place, b: &Place) -> bool {
    let same = |x: &Projection, y: &Projection| match (x, y) {
        (Projection::Index(_), Projection::Index(_)) => true,
        _ => x == y,
    };
    a.local == b.local
        && a.projection
            .iter()
            .zip(&b.projection)
            .all(|(x, y)| same(x, y))
}

/// Whether `lent` is reached through the reference that `holder` is: `*x`, or `(*x).y`, of `x`.
fn lent_through(lent: &Place, holder: &Place) -> bool {
    let n = holder.projection.len();
    lent.local == holder.local
        && lent.projection.len() > n
        && lent.projection.starts_with(&holder.projection)
        && lent.projection[n] == Projection::Deref
}

struct FnChecker<'a> {
    mir: &'a Mir,
    body: &'a Body,
    loans: Vec<Loan>,
    /// By `(block, statement)` of the borrow.
    loan_at: BTreeMap<(usize, usize), LoanId>,
    report: bool,
    errors: Vec<BorrowError>,
    reported: HashSet<(String, usize)>,
    /// By block: the locals that may be read from its start.
    live_in: Vec<BTreeSet<Local>>,
    /// By block, then statement: the locals that may be read after it.
    live_after: Vec<Vec<BTreeSet<Local>>>,
    /// By loan: whether it's a `&mut` of something holding references, `&mut r` of `r: &T`,
    /// through which new loans can be put in `r` out of sight.
    rewires: Vec<bool>,
    /// By block: the optional or enum found to hold no reference on the way there.
    without_refs: Vec<Option<Local>>,
    /// The statement being checked, by block and index: the terminator's is past the last.
    at: (usize, usize),
}

impl<'a> FnChecker<'a> {
    fn new(mir: &'a Mir, body: &'a Body) -> Self {
        let mut loans = Vec::new();
        let mut loan_at = BTreeMap::new();
        // The references a closure is made holding: its captures that don't copy.
        let mut captures = HashSet::new();
        for block in body.blocks.iter() {
            for stmt in &block.stmts {
                if let StatementKind::Assign(_, Rvalue::Struct { ty, fields, .. }) = &stmt.kind
                    && let Ty::Struct(def, args) = mir.types.get(*ty)
                    && mir.struct_def(*def, args).name == "closure"
                {
                    for field in fields {
                        if let Operand::Copy(p) | Operand::Move(p) = field
                            && p.projection.is_empty()
                        {
                            captures.insert(p.local);
                        }
                    }
                }
            }
        }
        for (b, block) in body.blocks.iter().enumerate() {
            for (s, stmt) in block.stmts.iter().enumerate() {
                if let StatementKind::Assign(holder, Rvalue::Ref { mutable, place }) = &stmt.kind {
                    let two_phase = (*mutable
                        && holder.projection.is_empty()
                        && body.two_phase.contains(&holder.local))
                    .then_some(holder.local);
                    loan_at.insert((b, s), loans.len());
                    loans.push(Loan {
                        place: place.clone(),
                        mutable: *mutable,
                        span: stmt.span.clone(),
                        two_phase,
                        // Not `let r = &x` that a closure captures `r` of: a borrow of its own.
                        captured: holder.projection.is_empty()
                            && captures.contains(&holder.local)
                            && body.local(holder.local).name.is_none(),
                    });
                }
            }
        }
        let liveness = liveness::Liveness::new(body, |local| local != RETURN);
        let live_after = (0..body.blocks.len())
            .map(|b| liveness.after_each(body, b))
            .collect();
        FnChecker {
            mir,
            body,
            loans,
            loan_at,
            report: false,
            errors: Vec::new(),
            reported: HashSet::new(),
            live_in: liveness.live_in,
            live_after,
            rewires: Vec::new(),
            without_refs: Vec::new(),
            at: (0, 0),
        }
        .with_rewires()
    }

    fn with_rewires(mut self) -> Self {
        self.rewires = (self.loans.iter())
            .map(|l| l.mutable && self.has_ref(self.place_ty(&l.place)))
            .collect();
        self.without_refs = variants::without_refs(self.mir, self.body, |ty| self.has_ref(ty));
        self
    }

    fn run(mut self, errors: &mut Vec<BorrowError>) {
        let start = State {
            moved: BTreeMap::new(),
            holds: Holds::default(),
            reserved: BTreeSet::new(),
        };
        fixpoint_then_report(self.body, start, State::join, |b, state, report| {
            self.report = report;
            self.block(b, state);
        });
        errors.extend(self.errors);
    }

    fn block(&mut self, b: usize, state: &mut State) {
        let block = &self.body.blocks[Id::new(b)];
        if let Some(local) = self.without_refs[b] {
            state.holds[local.index()].clear();
        }
        // Come from a block where something is read later on another path, `s` in
        // `if s { *s = 1 } else { m.insert(k, 1) }`: what this one won't read is done with.
        self.release_dead(state, &self.live_in[b]);
        for (s, stmt) in block.stmts.iter().enumerate() {
            self.at = (b, s);
            match &stmt.kind {
                StatementKind::Assign(place, rvalue) => {
                    let through = self.written_through(state, place, rvalue);
                    let mut flows = self.rvalue(state, (b, s), rvalue, &stmt.reads, &stmt.span);
                    self.write(state, place, &stmt.span);
                    // `gpu = again(gpu)`: what was lent of the old `*gpu` isn't of what `gpu` is now, so `gpu`
                    // doesn't lend itself. What it was a reference to stays lent, by the loans that came with it.
                    flows.retain(|&id| !lent_through(&self.loans[id].place, place));
                    for (target, written) in through {
                        let given = (flows.iter().copied()).filter(|&id| {
                            self.loans[id].place.local != target
                                && self.can_store(written, self.place_ty(&self.loans[id].place))
                        });
                        state.holds[target.index()].extend(given);
                    }
                    if let Some(&(_, any)) = self.body.moved_into.iter().find(|(write, _)| *write == place.local) {
                        let of_the_value = flows.iter().copied().filter(|&id| self.loans[id].place.local != any);
                        state.holds[any.index()].extend(of_the_value);
                    }
                    let holds = &mut state.holds[place.local.index()];
                    if place.projection.is_empty() {
                        holds.clear();
                    }
                    if self.has_ref(self.place_ty(place)) {
                        let ty = self.place_ty(place);
                        if let Rvalue::Call { .. } | Rvalue::CallIndirect { .. } = rvalue {
                            // What a call gives back can only refer to what its type has a reference to:
                            // a `Step` of `&mut History` given `&mut Gpu` too doesn't keep the `Gpu` lent.
                            holds.extend(flows.into_iter().filter(|&id| {
                                self.can_store(ty, self.place_ty(&self.loans[id].place))
                            }));
                        } else {
                            holds.extend(flows);
                        }
                    }
                }
                StatementKind::StorageLive(local) => state.release(*local),
                StatementKind::StorageDead(local) => self.storage_dead(state, *local, &stmt.span),
                StatementKind::Drop { place, .. } => self.drop(state, place, &stmt.span),
            }
            self.release_dead(state, &self.live_after[b][s]);
        }
        if let TerminatorKind::Branch { condition, .. } = &block.terminator.kind {
            self.at = (b, block.stmts.len());
            self.operand(state, condition, &block.terminator.span);
        }
        if let TerminatorKind::Return = &block.terminator.kind {
            self.returned(state, &block.terminator.span);
        }
    }

    /// What's given back can't refer to a temporary, which ends with the function: a named variable's storage is
    /// checked where it dies, and one that's dropped, there.
    fn returned(&mut self, state: &mut State, span: &Span) {
        let gone: Vec<LoanId> = (state.holds[RETURN.index()].iter().copied())
            .filter(|&loan| {
                let place = &self.loans[loan].place;
                self.is_temp(place.local) && !place.projection.contains(&Projection::Deref)
            })
            .collect();
        for loan in gone {
            self.error(BorrowError::TemporaryDropped {
                borrowed_at: self.loans[loan].span.clone(),
                dropped_at: span.clone(),
                returned: true,
            });
            state.forget(loan);
        }
    }

    /// The loans that flow into its result. Operands not among `reads` are at `span`.
    fn rvalue(
        &mut self,
        state: &mut State,
        at: (usize, usize),
        rvalue: &Rvalue,
        reads: &[(Place, Span)],
        span: &Span,
    ) -> BTreeSet<LoanId> {
        if let Rvalue::Ref { place, .. } = rvalue {
            // Never written again nor gone: nothing to watch.
            if self.body.local(place.local).fixed {
                return BTreeSet::new();
            }
            let id = self.loan_at[&at];
            let flows = self.borrow(state, id, place, span);
            if self.loans[id].two_phase.is_some() {
                state.reserved.insert(id);
            }
            return flows;
        }
        // A call uses each reserved borrow while every argument still holds its loans: reading
        // `&b` in `absorb(&b, &mut b)` first would hand its loan on, out of sight.
        for op in rvalue.operands() {
            if let Operand::Copy(place) | Operand::Move(place) = op {
                self.activate(state, place.local);
            }
        }
        let mut reads = reads.iter().peekable();
        let mut flows = BTreeSet::new();
        for op in rvalue.operands() {
            let read = match op {
                Operand::Copy(place) | Operand::Move(place) => {
                    reads.next_if(|(read, _)| read == place)
                }
                Operand::Const(_) => None,
            };
            let span = read.map_or(span, |(_, at)| at);
            flows.extend(self.operand(state, op, span));
        }
        flows
    }

    fn operand(&mut self, state: &mut State, op: &Operand, span: &Span) -> BTreeSet<LoanId> {
        match op {
            Operand::Const(_) => BTreeSet::new(),
            Operand::Copy(place) => self.read(state, place, span, false),
            Operand::Move(place) => self.read(state, place, span, true),
        }
    }

    fn read(
        &mut self,
        state: &mut State,
        place: &Place,
        span: &Span,
        moving: bool,
    ) -> BTreeSet<LoanId> {
        self.activate(state, place.local);
        self.check_moved(state, place, span);
        for id in state.active() {
            let reserved = state.reserved.contains(&id);
            let loan = &self.loans[id];
            if !overlaps(&loan.place, place) {
                continue;
            }
            if moving {
                self.error(BorrowError::MoveWhileBorrowed {
                    name: self.name(place),
                    span: span.clone(),
                    borrowed_at: loan.span.clone(),
                    later: self.later_use(state, id),
                });
                break;
            } else if loan.mutable && !reserved {
                self.error(BorrowError::UseWhileMutBorrowed {
                    name: self.name(place),
                    span: span.clone(),
                    borrowed_at: loan.span.clone(),
                    later: self.later_use(state, id),
                });
                break;
            }
        }
        if moving {
            self.move_out(state, place, span);
        }
        let holds = &mut state.holds[place.local.index()];
        // A temporary is used once, so its loans move on with it. Not when only a part is read, as whether an
        // optional is there, `f(&mut x) else return`: the rest, still to be read, holds them too.
        if self.is_temp(place.local) && place.projection.is_empty() {
            std::mem::take(holds)
        } else {
            holds.clone()
        }
    }

    fn move_out(&mut self, state: &mut State, place: &Place, span: &Span) {
        // What a type that implements `Drop` holds stays for its `drop`.
        let in_drop_type = (0..place.projection.len()).find_map(|len| {
            let outer = Place {
                local: place.local,
                projection: place.projection[..len].to_vec(),
            };
            let ty = self.place_ty(&outer);
            self.mir.drop_types.contains(&ty).then_some(ty)
        });
        if place.projection.contains(&Projection::Deref) {
            self.error(BorrowError::MoveOutOfReference {
                name: self.name(place),
                span: span.clone(),
            });
        } else if let Some(ty) = in_drop_type {
            self.error(BorrowError::MoveOutOfDrop {
                name: self.name(place),
                ty: self.mir.display_ty(ty),
                span: span.clone(),
            });
        } else {
            state.moved.insert(place.clone(), span.clone());
        }
    }

    fn borrow(
        &mut self,
        state: &mut State,
        id: LoanId,
        place: &Place,
        span: &Span,
    ) -> BTreeSet<LoanId> {
        self.check_moved(state, place, span);
        let loan = &self.loans[id];
        // A two-phase borrow is shared until it's used, and checked again then.
        let mutable = loan.mutable && loan.two_phase.is_none();
        for other in state.active() {
            let existing = &self.loans[other];
            let existing_mutable = existing.mutable && !state.reserved.contains(&other);
            // The same borrow still held is the one made going round a loop before, kept by
            // something still to be used: `refs.push(&mut x)` each time round.
            if overlaps(&existing.place, place) && (mutable || existing_mutable) {
                self.error(BorrowError::ConflictingBorrow {
                    name: self.name(place),
                    span: span.clone(),
                    mutable: loan.mutable,
                    existing_at: existing.span.clone(),
                    existing_mutable: existing.mutable,
                    existing_captured: existing.captured,
                    later: self.later_use(state, other),
                });
                break;
            }
        }

        let mut flows = BTreeSet::from([id]);
        // Reborrowing through a reference (`&*r`) keeps the original loan alive too. A
        // temporary is used once, as when it's read: its loans move to the reborrow.
        if place.projection.contains(&Projection::Deref) {
            let holds = &mut state.holds[place.local.index()];
            let held = match self.is_temp(place.local) {
                true => std::mem::take(holds),
                false => holds.clone(),
            };
            // `&**rb` of `rb = &ra`: through a shared reference what's reached is `*ra`, which
            // stays as it is while `rc` is held whatever happens to `ra`; so `ra` isn't kept lent.
            let through_shared = place.projection.iter().filter(|p| **p == Projection::Deref).count() > 1
                && matches!(self.mir.types.get(self.body.local(place.local).ty), Ty::Ref { mutable: false, .. });
            flows.extend(held.into_iter().filter(|&other| {
                let l = &self.loans[other];
                !(through_shared
                    && !l.mutable
                    && matches!(self.mir.types.get(self.place_ty(&l.place)), Ty::Ref { .. }))
            }));
        } else if self.has_ref(self.place_ty(place)) {
            // `&r` of `r = &x`: reading through it reads `x`.
            flows.extend(state.holds[place.local.index()].iter().copied());
        }
        flows
    }

    /// From here `holder`'s two-phase loans are mutable, so they can't overlap any loan still
    /// alive, like one the call's arguments still hold.
    fn activate(&mut self, state: &mut State, holder: Local) {
        let activated: Vec<LoanId> = (state.reserved.iter().copied())
            .filter(|&id| self.loans[id].two_phase == Some(holder))
            .collect();
        for id in activated {
            state.reserved.remove(&id);
            let loan = &self.loans[id];
            let conflict = state.active().into_iter().find(|&other| {
                other != id
                    && overlaps(&self.loans[other].place, &loan.place)
                    && !(state.holds[holder.index()].contains(&other))
            });
            if let Some(other) = conflict {
                let existing = &self.loans[other];
                self.error(BorrowError::ConflictingBorrow {
                    name: self.name(&loan.place),
                    span: loan.span.clone(),
                    mutable: true,
                    existing_at: existing.span.clone(),
                    existing_mutable: existing.mutable,
                    existing_captured: existing.captured,
                    later: self.later_use(state, other),
                });
            }
        }
    }

    fn write(&mut self, state: &mut State, place: &Place, span: &Span) {
        // `x = &mut q` changes what `x` points to, not what it pointed to: what's lent of `*x`
        // stays lent to whoever holds it, through the loans they hold of that, and no longer
        // has anything to do with `x`.
        // Not a two-phase borrow of `*x` waiting for its call, `x.push({ x = &mut b; 0 })`: the
        // call is still to use the old `*x`, so `x` can't change under it (rust-lang/rust#164163).
        for id in state.active() {
            if lent_through(&self.loans[id].place, place) && !state.reserved.contains(&id) {
                state.forget(id);
            }
        }
        for id in state.active() {
            let loan = &self.loans[id];
            if overlaps(&loan.place, place) {
                self.error(BorrowError::AssignWhileBorrowed {
                    name: self.name(place),
                    span: span.clone(),
                    borrowed_at: loan.span.clone(),
                    later: self.later_use(state, id),
                });
                break;
            }
        }
        // Assigning a place makes it, and everything inside it, usable again.
        state.moved.retain(|moved, _| {
            !(moved.local == place.local && moved.projection.starts_with(&place.projection))
        });
        // A temporary is used once: `*at_mut(&mut xs, i) = v` is done with its loan.
        if self.is_temp(place.local) && place.projection.contains(&Projection::Deref) {
            state.holds[place.local.index()].clear();
        }
    }

    /// A named variable's borrows are checked where its storage dies, right after; a
    /// temporary's, which has no such point, here.
    fn drop(&mut self, state: &mut State, place: &Place, span: &Span) {
        if !self.is_temp(place.local) {
            return;
        }
        let borrowed = state.active().into_iter().find(|&loan| {
            let l = &self.loans[loan].place;
            overlaps(l, place)
                && !l.projection.contains(&Projection::Deref)
                && state.held_by_other_than(loan, place.local)
        });
        if let Some(loan) = borrowed {
            let l = &self.loans[loan];
            self.error(BorrowError::TemporaryDropped {
                borrowed_at: l.span.clone(),
                dropped_at: span.clone(),
                returned: false,
            });
            state.forget(loan);
        }
    }

    /// The locals holding loans that won't be read again, after statement `s` of block `b`, let
    /// them go: `r` of `let r = &x` after its last use, or a receiver lent for a call an
    /// argument left early from.
    /// The locals what `rvalue` gives may be put in out of sight, through a `&mut` of something
    /// holding references: `r` of `let p = &mut r` for `*p = &y`, or of a call given `&mut r`,
    /// `set(&mut r, &y)`, which may store any of its arguments there. Not through an argument
    /// with no `&mut` in it: `find(&*c)` of `c = &mut *r` holds `r`'s `&mut` too, but can't
    /// write through what it's given.
    fn written_through(&self, state: &State, place: &Place, rvalue: &Rvalue) -> Vec<(Local, TypeId)> {
        let mut via: Vec<Local> = Vec::new();
        if place.projection.contains(&Projection::Deref) {
            via.push(place.local);
        }
        if let Rvalue::Call { args, .. } | Rvalue::CallIndirect { args, .. } = rvalue {
            via.extend(args.iter().filter_map(|arg| match arg {
                Operand::Copy(p) | Operand::Move(p) if self.has_mut_ref(self.place_ty(p)) => Some(p.local),
                _ => None,
            }));
        }
        (via.iter())
            .flat_map(|holder| state.holds[holder.index()].iter())
            .filter(|&&id| self.rewires[id])
            .map(|&id| (self.loans[id].place.local, self.place_ty(&self.loans[id].place)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Where loan `id` is next used after the statement being checked: the first read, on any
    /// path, of something holding it, `g()` of a closure that captured `r = &x`. What makes a
    /// conflict with it one, now that it ends after its last use.
    fn later_use(&self, state: &State, id: LoanId) -> Option<Span> {
        if !self.report {
            return None;
        }
        let holders: BTreeSet<Local> = state.holds.iter()
            .filter(|(local, loans)| *local != RETURN.index() && loans.contains(&id))
            .map(|(local, _)| Id::new(local))
            .collect();
        if holders.is_empty() {
            return None;
        }
        let (b, s) = self.at;
        let mut queue = std::collections::VecDeque::from([(b, s + 1)]);
        let mut seen = HashSet::new();
        while let Some((b, from)) = queue.pop_front() {
            let block = &self.body.blocks[Id::new(b)];
            for stmt in block.stmts.iter().skip(from) {
                if let Some(span) = self.reads_any(stmt, &holders) {
                    return Some(span);
                }
            }
            if let TerminatorKind::Branch { condition: Operand::Copy(p) | Operand::Move(p), .. } =
                &block.terminator.kind
                && holders.contains(&p.local)
            {
                return Some(block.terminator.span.clone());
            }
            for next in block.terminator.kind.successors() {
                if seen.insert(next.index()) {
                    queue.push_back((next.index(), 0));
                }
            }
        }
        None
    }

    /// Where `stmt` reads one of `locals`, if it does.
    fn reads_any(&self, stmt: &Statement, locals: &BTreeSet<Local>) -> Option<Span> {
        let read = match &stmt.kind {
            StatementKind::Assign(place, rvalue) => {
                let mut read: Vec<Local> = (rvalue.operands().into_iter())
                    .filter_map(|op| match op {
                        Operand::Copy(p) | Operand::Move(p) => Some(p.local),
                        Operand::Const(_) => None,
                    })
                    .collect();
                if let Rvalue::Ref { place, .. } = rvalue {
                    read.push(place.local);
                }
                if place.projection.contains(&Projection::Deref) {
                    read.push(place.local);
                }
                read
            }
            StatementKind::Drop { place, .. } => vec![place.local],
            StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => return None,
        };
        let local = read.into_iter().find(|l| locals.contains(l))?;
        let at = stmt.reads.iter().find(|(place, _)| place.local == local);
        Some(at.map_or(&stmt.span, |(_, span)| span).clone())
    }

    /// Lets go of the loans held by what won't be read again, `live` being what may be.
    fn release_dead(&self, state: &mut State, live: &BTreeSet<Local>) {
        // A local that holds nothing is as if it weren't there: what's walked is what's held.
        state.holds.forget_empty();
        // Each round may end a `&mut r` that kept `r`'s loans, freeing `r` in the next.
        loop {
            let rewired: HashSet<Local> = (state.active().iter())
                .filter(|&&id| self.rewires[id])
                .map(|&id| self.loans[id].place.local)
                .collect();
            let mut released = false;
            for (local, loans) in state.holds.iter_mut() {
                let local = Id::new(local);
                if !loans.is_empty()
                    && local != RETURN
                    && !live.contains(&local)
                    && !rewired.contains(&local)
                {
                    loans.clear();
                    released = true;
                }
            }
            state.holds.forget_empty();
            if !released {
                break;
            }
        }
    }

    fn storage_dead(&mut self, state: &mut State, local: Local, span: &Span) {
        // A reborrow through a reference (`&(*r).x`) points at what `r` refers to, which
        // outlives `r`; the reborrow also holds `r`'s own loans, which keep that borrowed.
        let dangling: Vec<LoanId> = state
            .active()
            .into_iter()
            .filter(|&loan| {
                let place = &self.loans[loan].place;
                place.local == local
                    && !place.projection.contains(&Projection::Deref)
                    && state.held_by_other_than(loan, local)
            })
            .collect();
        for loan in dangling {
            let l = &self.loans[loan];
            self.error(BorrowError::DanglingReference {
                name: self.place_name(&l.place).if_named(),
                borrowed_at: l.span.clone(),
                dies_at: span.clone(),
            });
            state.forget(loan);
        }
        state.release(local);
    }

    fn check_moved(&mut self, state: &State, place: &Place, span: &Span) {
        if let Some((moved, moved_at)) =
            state.moved.iter().find(|(moved, _)| overlaps(moved, place))
        {
            // Name what was consumed (`p`), not the part read afterwards (`p.age`).
            self.error(BorrowError::UseAfterMove {
                name: self.name(moved),
                ty: self.mir.display_ty(self.place_ty(moved)),
                span: span.clone(),
                moved_at: moved_at.clone(),
            });
        }
    }

    fn error(&mut self, error: BorrowError) {
        if !self.report {
            return;
        }
        let debug = format!("{error:?}");
        let kind = debug.split(' ').next().unwrap_or_default().to_string();
        let span = match &error {
            BorrowError::DanglingReference { borrowed_at, .. } => borrowed_at,
            BorrowError::HeldOverYield { yields_at, .. } => yields_at,
            BorrowError::CoroutineInItself { span } => span,
            BorrowError::UseAfterMove { span, .. }
            | BorrowError::MoveOutOfReference { span, .. }
            | BorrowError::MoveWhileBorrowed { span, .. }
            | BorrowError::ConflictingBorrow { span, .. }
            | BorrowError::UseWhileMutBorrowed { span, .. }
            | BorrowError::AssignWhileBorrowed { span, .. }
            | BorrowError::OutNotAssigned { span, .. }
            | BorrowError::OutReadBeforeAssigned { span, .. }
            | BorrowError::EndlessRecursion { span, .. }
            | BorrowError::MoveOutOfDrop { span, .. } => span,
            BorrowError::TemporaryDropped { borrowed_at, .. } => borrowed_at,
        };
        if self.reported.insert((kind, span.start_offset)) {
            self.errors.push(error);
        }
    }

    fn is_temp(&self, local: Local) -> bool {
        local != RETURN && self.body.local(local).name.is_none()
    }

    fn place_ty(&self, place: &Place) -> TypeId {
        self.mir.place_ty(&self.body.locals, place)
    }

    /// The types of what's in struct `ty`: its fields', and for an `any`, each type the program
    /// makes one from, which its own fields only point to.
    fn held_in(&self, ty: TypeId, def: DefId, args: &[TypeId]) -> impl Iterator<Item = TypeId> + '_ {
        let fields = self.mir.struct_def(def, args).fields.iter().map(|&(_, field)| field);
        fields.chain(self.mir.any_holds.get(&ty).into_iter().flatten().copied())
    }

    fn has_ref(&self, ty: TypeId) -> bool {
        self.has_ref_in(ty, &mut HashSet::new())
    }

    /// Whether a reference in a value of type `holder` could be to a place of type `lent`, or to something in
    /// one: what a call given `&mut` of the holder can put in it of what its other arguments lend. Of
    /// `set(&mut world, &mut cx)` for a `cx` of `&mut Window` and `&mut Gpu`, a `World` can't be in it.
    /// Where either may be anything (a type parameter, a trait object, text, a slice) it could.
    fn can_store(&self, holder: TypeId, lent: TypeId) -> bool {
        let mut pointees = Vec::new();
        self.pointees_in(holder, &mut HashSet::new(), &mut pointees);
        let mut inside = HashSet::new();
        if self.types_in(lent, &mut inside) {
            return true;
        }
        pointees
            .iter()
            .any(|&to| self.unknowable(to) || inside.contains(&to))
    }

    /// What each reference in `ty` is to, added to `into`.
    fn pointees_in(&self, ty: TypeId, seen: &mut HashSet<TypeId>, into: &mut Vec<TypeId>) {
        if !seen.insert(ty) {
            return;
        }
        match self.mir.types.get(ty) {
            Ty::Ref { to, .. } => {
                into.push(*to);
                self.pointees_in(*to, seen, into);
            }
            Ty::Struct(def, args) => {
                for field in self.held_in(ty, *def, args) {
                    self.pointees_in(field, seen, into);
                }
            }
            Ty::Fn { .. } | Ty::FnItem(..) => {}
            t => {
                for child in t.children() {
                    self.pointees_in(child, seen, into);
                }
            }
        }
    }

    /// `ty` and the types it is made of, added to `seen`. Whether one of them is of any type.
    fn types_in(&self, ty: TypeId, seen: &mut HashSet<TypeId>) -> bool {
        if !seen.insert(ty) {
            return false;
        }
        // Text, a slice, an array and an opaque handle (a raw pointer) are known to hold what they say they do: a
        // reference made from a lend of them isn't to a `History` that is nowhere in them.
        if matches!(
            self.mir.types.get(ty),
            Ty::Error | Ty::Var(_) | Ty::Param(_) | Ty::Assoc { .. } | Ty::Any(..)
        ) {
            return true;
        }
        match self.mir.types.get(ty) {
            Ty::Struct(def, args) => self.held_in(ty, *def, args)
                .fold(false, |any, field| self.types_in(field, seen) || any),
            Ty::Fn { .. } | Ty::FnItem(..) => false,
            t => (t.children().into_iter()).fold(false, |any, child| self.types_in(child, seen) || any),
        }
    }

    /// Whether a place or a reference of type `ty` could be of any other: it isn't known which, or it is a view of
    /// something (text, a slice) that is in others.
    fn unknowable(&self, ty: TypeId) -> bool {
        matches!(
            self.mir.types.get(ty),
            Ty::Error
                | Ty::Var(_)
                | Ty::Param(_)
                | Ty::Assoc { .. }
                | Ty::Any(..)
                | Ty::Pointer
                | Ty::Str
                | Ty::CStr
                | Ty::Slice(_)
                | Ty::Array { .. }
        )
    }

    /// Whether a value of `ty` can be written through to what it holds: it has a `&mut` in it
    /// that isn't behind a shared reference.
    fn has_mut_ref(&self, ty: TypeId) -> bool {
        self.has_mut_ref_in(ty, &mut HashSet::new())
    }

    fn has_mut_ref_in(&self, ty: TypeId, seen: &mut HashSet<TypeId>) -> bool {
        if !seen.insert(ty) {
            return false;
        }
        match self.mir.types.get(ty) {
            Ty::Ref { mutable: true, .. } => true,
            Ty::Ref { mutable: false, .. } => false,
            Ty::Struct(def, args) => self.held_in(ty, *def, args).any(|f| self.has_mut_ref_in(f, seen)),
            Ty::Fn { .. } | Ty::FnItem(..) => false,
            t => t
                .children()
                .into_iter()
                .any(|child| self.has_mut_ref_in(child, seen)),
        }
    }

    /// Skips the types in `seen`: a struct can reach itself through a pointer,
    /// `struct Node { next: *Node }`, and what's found there was already found.
    fn has_ref_in(&self, ty: TypeId, seen: &mut HashSet<TypeId>) -> bool {
        if !seen.insert(ty) {
            return false;
        }
        match self.mir.types.get(ty) {
            Ty::Ref { .. } => true,
            Ty::Struct(def, args) => self.held_in(ty, *def, args).any(|f| self.has_ref_in(f, seen)),
            // A function's parameters and result are only types: a function value holds no loan.
            Ty::Fn { .. } | Ty::FnItem(..) => false,
            t => t
                .children()
                .into_iter()
                .any(|child| self.has_ref_in(child, seen)),
        }
    }
}
