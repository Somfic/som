//! What going through one function finds. Each is gone through by itself, at once with the
//! others, and what's found of them all is what's found of the program ([`Outcome::absorb`]).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use som_ast::{Expr, Func, Id, Stmt};
use som_typeck::Unproven;

use crate::conditions::{At, Part, Seen};
use crate::findings::Found;
use crate::knowledge::Knowledge;
use crate::ProveError;

/// An expression of more than one function's is a property's, read through where it's used: so
/// what's noted of one is of every time it's gone through, whichever function that was in.
#[derive(Default)]
pub(crate) struct Outcome {
    pub errors: Vec<ProveError>,
    /// What isn't proven in a `@draft`: checked as the program runs.
    pub unproven: Unproven,
    /// The `@draft`s with something in `unproven`.
    pub drafts: HashSet<Id<Func>>,
    /// Each `as` conversion gone through → whether it converted nothing, every time it was.
    pub needless_casts: HashMap<Id<Expr>, bool>,
    /// Each plain `+`, `-` and `*` gone through → whether it fit its type, every time it was.
    pub fits: HashMap<Id<Expr>, bool>,
    /// Each condition judged → what it was every time it was, and where it is.
    pub conditions: HashMap<Id<Expr>, (Option<Seen>, At)>,
    pub known: HashMap<Id<Expr>, Knowledge>,
    /// Each plain `+`, `-` and `*` gone through → whether it went past an end of its type, every
    /// time it was; and what it would have been, where that's known.
    pub stops: HashMap<Id<Expr>, bool>,
    pub stop_ranges: HashMap<Id<Expr>, Option<(i128, i128)>>,
    /// Each shift gone through → whether it moved every bit out, every time it was.
    pub shifted_out: HashMap<Id<Expr>, bool>,
    pub lossy_casts: HashMap<Id<Expr>, bool>,
    pub cast_ranges: HashMap<Id<Expr>, (i128, i128)>,
    /// Each `for` over a range → whether the range was empty, every time it was gone through.
    pub empty_ranges: HashMap<Id<Stmt>, bool>,
    /// Each `x else y` whose `else` never runs → the function that never fails, of a `T!`.
    pub needless_elses: HashMap<Id<Expr>, Option<Id<Func>>>,
    /// Each `xs.get(i) else …` → whether `i` was inside `xs`, every time it was gone through.
    pub gets: HashMap<Id<Expr>, bool>,
    /// Each `x.max(n)`, `x.min(n)` and `x.clamp(a, b)` of integers → whether it changed nothing,
    /// every time it was gone through.
    pub bounds_kept: HashMap<Id<Expr>, bool>,
    /// Each `xs.clamped(i)` → whether `i` was inside `xs`, every time it was gone through.
    pub clamps_kept: HashMap<Id<Expr>, bool>,
    /// Each arm of a `match`, by its place in it → whether what's known of the scrutinee ruled
    /// it out, every time it was gone through.
    pub arms_never: HashMap<(Id<Expr>, usize), bool>,
    /// Each loop nothing in leaves, from what's known where it's entered.
    pub endless: HashMap<Id<Stmt>, bool>,
    /// Each `f()?` of an `f` that never fails → that function.
    pub needless_tries: HashMap<Id<Expr>, Id<Func>>,
    /// Each `+%`, `-|` and the like → whether the plain operator would have fit, every time it
    /// was gone through.
    pub wraps_kept: HashMap<Id<Expr>, bool>,
    /// What's found of `@require`s and `@contract`s.
    pub found: Vec<Found>,
}

impl Outcome {
    /// Takes in what a function gone through after these found.
    pub fn absorb(&mut self, other: Outcome) {
        let Outcome {
            errors,
            unproven,
            drafts,
            needless_casts,
            fits,
            conditions,
            known,
            stops,
            stop_ranges,
            shifted_out,
            lossy_casts,
            cast_ranges,
            empty_ranges,
            needless_elses,
            gets,
            bounds_kept,
            clamps_kept,
            arms_never,
            endless,
            needless_tries,
            wraps_kept,
            found,
        } = other;
        self.errors.extend(errors);
        self.unproven.extend(unproven);
        self.drafts.extend(drafts);
        every_time(&mut self.needless_casts, needless_casts);
        every_time(&mut self.fits, fits);
        every_time(&mut self.stops, stops);
        every_time(&mut self.shifted_out, shifted_out);
        every_time(&mut self.lossy_casts, lossy_casts);
        every_time(&mut self.empty_ranges, empty_ranges);
        every_time(&mut self.gets, gets);
        every_time(&mut self.bounds_kept, bounds_kept);
        every_time(&mut self.clamps_kept, clamps_kept);
        every_time(&mut self.arms_never, arms_never);
        every_time(&mut self.endless, endless);
        every_time(&mut self.wraps_kept, wraps_kept);
        self.stop_ranges.extend(stop_ranges);
        self.needless_elses.extend(needless_elses);
        self.needless_tries.extend(needless_tries);
        self.found.extend(found);
        for (expr, range) in cast_ranges {
            self.widen_cast(expr, range);
        }
        for (condition, (seen, At(part))) in conditions {
            self.see(condition, seen, part);
        }
        for (expr, knowledge) in known {
            self.know(expr, knowledge);
        }
    }

    /// `condition`, worked out as `part`, was `seen` one of the times it was gone through.
    pub fn see(&mut self, condition: Id<Expr>, seen: Option<Seen>, part: Part) {
        let entry = self.conditions.entry(condition).or_insert((seen, At(part)));
        entry.0 = match (entry.0, seen) {
            (now, None) => now,
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(_), Some(_)) => Some(Seen::Either),
            (None, now) => now,
        };
        if part != Part::Value {
            entry.1 = At(part);
        }
    }

    /// What `expr` converts was in `range` one of the times it was gone through.
    pub fn widen_cast(&mut self, expr: Id<Expr>, (least, most): (i128, i128)) {
        let hull = self.cast_ranges.entry(expr).or_insert((least, most));
        *hull = (hull.0.min(least), hull.1.max(most));
    }

    /// `knowledge` is what was known of `expr` one of the times it was gone through.
    pub fn know(&mut self, expr: Id<Expr>, knowledge: Knowledge) {
        match self.known.get_mut(&expr) {
            None => {
                self.known.insert(expr, knowledge);
            }
            Some(seen) => {
                seen.range = match (seen.range, knowledge.range) {
                    (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
                    _ => None,
                };
                seen.relations.retain(|r| knowledge.relations.contains(r));
            }
        }
    }
}

/// Notes `so` of `key`, one of the times it was gone through: what's kept is whether it was
/// every time.
pub(crate) fn note<K: Hash + Eq>(seen: &mut HashMap<K, bool>, key: K, so: bool) {
    *seen.entry(key).or_insert(true) &= so;
}

fn every_time<K: Hash + Eq>(seen: &mut HashMap<K, bool>, other: HashMap<K, bool>) {
    for (key, so) in other {
        note(seen, key, so);
    }
}
