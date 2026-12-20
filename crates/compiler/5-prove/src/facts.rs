//! What's known to hold at a point in a program, and whether a condition follows from it.
//! It knows nothing of the language: what's compared is places of any type `P`, which the
//! pass makes from expressions (a variable, `xs.len`), and numbers.
//!
//! A comparison is kept as `a - b <= c`. `a < b` is `a - b <= -1`; `a == b` is two of them.
//! Whether `x - y <= d` follows is whether the shortest chain of what's known from `x` to `y`
//! adds up to at most `d`: `i - n <= -1` and `n - xs.len <= 0` give `i - xs.len <= -1`.
//!
//! Facts are learned in scopes: `mark` where one starts, `forget_since` where it ends. One
//! about a place that changes is forgotten with `forget`.

/// A value comparisons are about.
#[derive(Clone, PartialEq, Debug)]
pub enum Term<P> {
    /// The number 0, which numbers are offsets from: `3` is `Zero + 3`.
    Zero,
    /// A place whose value isn't known: `i`, `xs.len`.
    Place(P),
}

/// A term, less another, and a number added: `i + 1`, `xs.len - 1`, `3`, `N - 1 - i`.
#[derive(Clone, PartialEq, Debug)]
pub struct Value<P> {
    pub term: Term<P>,
    /// What's taken away: `i` of `N - 1 - i`. Mostly `Zero`.
    pub minus: Term<P>,
    pub offset: i128,
}

impl<P: Clone + PartialEq> Value<P> {
    pub fn number(n: i128) -> Self {
        Value {
            term: Term::Zero,
            minus: Term::Zero,
            offset: n,
        }
    }

    pub fn place(place: P) -> Self {
        Value {
            term: Term::Place(place),
            minus: Term::Zero,
            offset: 0,
        }
    }

    /// Whether it's a number: no term in it.
    pub fn is_number(&self) -> bool {
        self.term == Term::Zero && self.minus == Term::Zero
    }

    /// `self + other`, if it's still at most one term less another: `(N - 1) + i` isn't.
    pub fn plus(&self, other: &Value<P>) -> Option<Value<P>> {
        let (plus, minus) = cancel(
            vec![self.term.clone(), other.term.clone()],
            vec![self.minus.clone(), other.minus.clone()],
        )?;
        Some(Value {
            term: plus,
            minus,
            offset: self.offset.checked_add(other.offset)?,
        })
    }

    /// `self - other`, if it's still at most one term less another: `(N - 1) - i`.
    pub fn less(&self, other: &Value<P>) -> Option<Value<P>> {
        let (plus, minus) = cancel(
            vec![self.term.clone(), other.minus.clone()],
            vec![self.minus.clone(), other.term.clone()],
        )?;
        Some(Value {
            term: plus,
            minus,
            offset: self.offset.checked_sub(other.offset)?,
        })
    }
}

/// The terms added, `plus`, and taken away, `minus`, with those on both sides gone (and
/// zeros): one of each at most, else `None`.
fn cancel<P: PartialEq>(
    mut plus: Vec<Term<P>>,
    mut minus: Vec<Term<P>>,
) -> Option<(Term<P>, Term<P>)> {
    plus.retain(|t| *t != Term::Zero);
    minus.retain(|t| *t != Term::Zero);
    let mut i = 0;
    while i < plus.len() {
        match minus.iter().position(|m| *m == plus[i]) {
            Some(j) => {
                plus.remove(i);
                minus.remove(j);
            }
            None => i += 1,
        }
    }
    if plus.len() > 1 || minus.len() > 1 {
        return None;
    }
    Some((
        plus.pop().unwrap_or(Term::Zero),
        minus.pop().unwrap_or(Term::Zero),
    ))
}

/// A condition, as far as it's followed.
#[derive(Clone, Debug)]
pub enum Cond<P> {
    /// Each of them. With none, what's always true.
    All(Vec<Cond<P>>),
    /// One of them, not known which. With none, what's never true.
    Any(Vec<Cond<P>>),
    /// `a - b <= c`.
    Le(Term<P>, Term<P>, i128),
    /// `a - b != c`: one or the other side of it, not known which.
    Ne(Term<P>, Term<P>, i128),
    /// A `bool` place that's this.
    Is(P, bool),
    /// Something not followed: never known to hold.
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compare {
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Equal,
    NotEqual,
}

impl Compare {
    /// What holds when this doesn't: `>=` for `<`.
    pub fn opposite(self) -> Compare {
        match self {
            Compare::Less => Compare::GreaterOrEqual,
            Compare::LessOrEqual => Compare::Greater,
            Compare::Greater => Compare::LessOrEqual,
            Compare::GreaterOrEqual => Compare::Less,
            Compare::Equal => Compare::NotEqual,
            Compare::NotEqual => Compare::Equal,
        }
    }

    /// The same with its sides the other way round: `a < b` as `b > a`.
    pub fn flipped(self) -> Compare {
        match self {
            Compare::Less => Compare::Greater,
            Compare::LessOrEqual => Compare::GreaterOrEqual,
            Compare::Greater => Compare::Less,
            Compare::GreaterOrEqual => Compare::LessOrEqual,
            same => same,
        }
    }
}

impl<P: Clone + PartialEq> Cond<P> {
    /// `x op y`. Followed where `x - y` comes to one term less another: `N - 1 - i < N` is
    /// `0 - i <= 0`, but `a + b < c` isn't followed.
    pub fn compare(x: &Value<P>, op: Compare, y: &Value<P>) -> Cond<P> {
        // The terms of `a - b`, and how much `b`'s numbers are above `a`'s.
        let terms = |a: &Value<P>, b: &Value<P>| {
            cancel(
                vec![a.term.clone(), b.minus.clone()],
                vec![a.minus.clone(), b.term.clone()],
            )
            .and_then(|(plus, minus)| Some((plus, minus, b.offset.checked_sub(a.offset)?)))
        };
        // `a <= b` is `a.term - b.term <= b.offset - a.offset`; `<` one less.
        let le = |a: &Value<P>, b: &Value<P>, strict: bool| match terms(a, b) {
            // Past what an `i128` holds, at the ends of the widest types: nothing followed.
            Some((plus, minus, c)) => match c.checked_sub(strict as i128) {
                Some(c) => Cond::Le(plus, minus, c),
                None => Cond::Unknown,
            },
            None => Cond::Unknown,
        };
        match op {
            Compare::Less => le(x, y, true),
            Compare::LessOrEqual => le(x, y, false),
            Compare::Greater => le(y, x, true),
            Compare::GreaterOrEqual => le(y, x, false),
            Compare::Equal => Cond::All(vec![le(x, y, false), le(y, x, false)]),
            Compare::NotEqual => match terms(x, y) {
                Some((plus, minus, c)) => Cond::Ne(plus, minus, c),
                None => Cond::Unknown,
            },
        }
    }

    /// Whether some part of it isn't followed.
    pub fn has_unknown(&self) -> bool {
        match self {
            Cond::All(all) | Cond::Any(all) => all.iter().any(|c| c.has_unknown()),
            Cond::Unknown => true,
            Cond::Le(..) | Cond::Ne(..) | Cond::Is(..) => false,
        }
    }

    /// It, with each part about a place `stale` says has changed since not followed: what
    /// `i < n` said before `i` changed says nothing now.
    pub fn without(self, stale: &impl Fn(&P) -> bool) -> Cond<P> {
        let about = |t: &Term<P>| matches!(t, Term::Place(p) if stale(p));
        match self {
            Cond::All(all) => Cond::All(all.into_iter().map(|c| c.without(stale)).collect()),
            Cond::Any(any) => Cond::Any(any.into_iter().map(|c| c.without(stale)).collect()),
            Cond::Le(a, b, _) | Cond::Ne(a, b, _) if about(&a) || about(&b) => Cond::Unknown,
            Cond::Is(p, _) if stale(&p) => Cond::Unknown,
            cond => cond,
        }
    }

    pub fn always() -> Cond<P> {
        Cond::All(Vec::new())
    }

    pub fn never() -> Cond<P> {
        Cond::Any(Vec::new())
    }
}

#[derive(Clone, Debug)]
struct Fact<P> {
    /// When it was learned, for `forget_since`.
    id: usize,
    kind: FactKind<P>,
}

#[derive(Clone, Debug, PartialEq)]
enum FactKind<P> {
    Le(Term<P>, Term<P>, i128),
    Ne(Term<P>, Term<P>, i128),
    Is(P, bool),
}

impl<P> FactKind<P> {
    fn places(&self) -> Vec<&P> {
        let mut places = Vec::new();
        match self {
            FactKind::Le(a, b, _) | FactKind::Ne(a, b, _) => {
                for term in [a, b] {
                    if let Term::Place(p) = term {
                        places.push(p);
                    }
                }
            }
            FactKind::Is(p, _) => places.push(p),
        }
        places
    }
}

/// What's known, at the point being checked.
#[derive(Clone, Debug)]
pub struct Facts<P> {
    facts: Vec<Fact<P>>,
    learned: usize,
    /// Places never below 0: unsigned integers.
    unsigned: Vec<P>,
    /// Places never past the least and most their integer type holds: a `u4` is never above
    /// 15, whatever's learned or forgotten.
    limits: Vec<(P, i128, i128)>,
}

impl<P> Default for Facts<P> {
    fn default() -> Self {
        Facts {
            facts: Vec::new(),
            learned: 0,
            unsigned: Vec::new(),
            limits: Vec::new(),
        }
    }
}

impl<P: Clone + PartialEq> Facts<P> {
    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// Whether what's known contradicts itself, which only happens in code that can't run: a
    /// `bool` place known to be both, or a chain of `a - b <= c` that adds up to less than 0.
    pub fn contradictory(&self) -> bool {
        let both = (self.facts.iter()).any(|f| match &f.kind {
            FactKind::Is(p, v) => (self.facts.iter())
                .any(|g| matches!(&g.kind, FactKind::Is(q, w) if q == p && w != v)),
            _ => false,
        });
        if both {
            return true;
        }
        let zero = Term::Zero;
        let mut terms: Vec<&Term<P>> = vec![&zero];
        let index = |t: &Term<P>, terms: &Vec<&Term<P>>| -> usize {
            terms.iter().position(|n| *n == t).unwrap_or(terms.len())
        };
        let mut edges = Vec::new();
        for fact in &self.facts {
            if let FactKind::Le(x, y, c) = &fact.kind {
                let i = index(x, &terms);
                if i == terms.len() {
                    terms.push(x);
                }
                let j = index(y, &terms);
                if j == terms.len() {
                    terms.push(y);
                }
                edges.push((i, j, *c));
            }
        }
        for (i, t) in terms.iter().enumerate() {
            if let Term::Place(p) = t {
                if self.unsigned.contains(p) {
                    edges.push((0, i, 0));
                }
                if let Some(&(_, min, max)) = self.limits.iter().find(|(l, ..)| l == p) {
                    edges.push((i, 0, max));
                    edges.push((0, i, -min));
                }
            }
        }
        // Bellman-Ford from every term at once: still shortening after a round per term is
        // a chain that goes round and adds up to less than 0.
        let mut dist = vec![0i128; terms.len()];
        for _ in 0..=terms.len() {
            let mut shorter = false;
            for &(x, y, c) in &edges {
                if let Some(through) = dist[x].checked_add(c)
                    && through < dist[y]
                {
                    dist[y] = through;
                    shorter = true;
                }
            }
            if !shorter {
                return false;
            }
        }
        true
    }

    /// Each place something is known of, once.
    pub fn places(&self) -> Vec<P> {
        let mut found: Vec<P> = Vec::new();
        for place in self.facts.iter().flat_map(|f| f.kind.places()) {
            if !found.contains(place) {
                found.push(place.clone());
            }
        }
        found
    }

    /// What these facts say that `other` doesn't, each as a condition: what a loop's changes
    /// forgot, to try as what holds each time round it.
    pub fn missing_from(&self, other: &Facts<P>) -> Vec<Cond<P>> {
        (self.facts.iter())
            .filter(|f| !other.facts.iter().any(|g| g.kind == f.kind))
            .map(|f| match &f.kind {
                FactKind::Le(a, b, d) => Cond::Le(a.clone(), b.clone(), *d),
                FactKind::Ne(a, b, d) => Cond::Ne(a.clone(), b.clone(), *d),
                FactKind::Is(p, truth) => Cond::Is(p.clone(), *truth),
            })
            .collect()
    }

    /// After two branches, one ending with these facts and the other with `other`'s: what
    /// holds either way. A fact of one is kept where the other knows it too, as it is or
    /// more: `i <= 3` of one and `i <= 2` of the other is `i <= 3`. Either side's, so `hi <=
    /// len` of one and `hi == mid`, `mid <= len` of the other keeps `hi <= len`.
    pub fn join(&mut self, other: &Facts<P>) {
        let held = |of: &Facts<P>, by: &Facts<P>| -> Vec<Fact<P>> {
            (of.facts.iter())
                .filter(|f| {
                    // A fact the other has as it is holds there: working it out from all the rest
                    // (`holds` of a `<=` is a shortest path over them) is the cost of a join of two
                    // branches that mostly know the same.
                    if by.facts.iter().any(|g| g.kind == f.kind) {
                        return true;
                    }
                    let cond = match &f.kind {
                        FactKind::Le(a, b, d) => Cond::Le(a.clone(), b.clone(), *d),
                        FactKind::Ne(a, b, d) => Cond::Ne(a.clone(), b.clone(), *d),
                        FactKind::Is(p, truth) => Cond::Is(p.clone(), *truth),
                    };
                    by.holds(&cond)
                })
                .cloned()
                .collect()
        };
        let mut kept = held(self, other);
        for fact in held(other, self) {
            if !kept.iter().any(|k| k.kind == fact.kind) {
                kept.push(fact);
            }
        }
        self.facts = kept;
        self.unsigned.retain(|p| other.unsigned.contains(p));
        self.limits.retain(|l| other.limits.contains(l));
        self.learned = self.learned.max(other.learned);
    }

    /// What `other` knows is known too: both are so of the same moment.
    pub fn join_known(&mut self, other: &Facts<P>) {
        for fact in &other.facts {
            let cond = match &fact.kind {
                FactKind::Le(a, b, d) => Cond::Le(a.clone(), b.clone(), *d),
                FactKind::Ne(a, b, d) => Cond::Ne(a.clone(), b.clone(), *d),
                FactKind::Is(p, truth) => Cond::Is(p.clone(), *truth),
            };
            self.assume(&cond);
        }
        for place in &other.unsigned {
            self.unsigned(place.clone());
        }
    }

    /// Where a scope starts: what's learned after it is forgotten by `forget_since`.
    pub fn mark(&self) -> usize {
        self.learned
    }

    /// Ends what was learned since `mark`, as the scope it holds in ends.
    pub fn forget_since(&mut self, mark: usize) {
        self.facts.retain(|f| f.id < mark);
    }

    /// Ends what was learned since `mark` but what `outlives` says of each of its places: a
    /// scope's end ends what it learned of its own variables, and what it learned of the ones
    /// around it holds on.
    pub fn forget_since_but(&mut self, mark: usize, outlives: impl Fn(&P) -> bool) {
        self.facts
            .retain(|f| f.id < mark || f.kind.places().into_iter().all(&outlives));
    }

    /// Ends what's known about the places `changed` says could have changed.
    pub fn forget(&mut self, changed: impl Fn(&P) -> bool) {
        self.facts
            .retain(|f| f.kind.places().into_iter().all(|p| !changed(p)));
    }

    /// Ends what's known about the places `changed` says could have changed, but `rising`,
    /// which only goes up, keeps what it's known to be at least: `x - rising <= c` still
    /// holds as it goes up, where `x` doesn't change.
    pub fn forget_rising(&mut self, rising: &P, changed: impl Fn(&P) -> bool) {
        self.facts.retain(|f| match &f.kind {
            FactKind::Le(a, Term::Place(b), _) if b == rising => match a {
                Term::Zero => true,
                Term::Place(a) => !changed(a),
            },
            kind => kind.places().into_iter().all(|p| !changed(p)),
        });
    }

    /// `place` has had `n` added to it, `i = i + 1`: what's known of it is moved as far, so
    /// `i - n <= -1` before is `i - n <= 0` after.
    pub fn shift(&mut self, place: &P, n: i128) {
        // Never below 0 before, `n` more is at least `n`: `list.push(x)` makes `list.len >= 1`.
        if n > 0 && self.unsigned.contains(place) {
            self.shift_known(place, n);
            self.assume(&Cond::Le(Term::Zero, Term::Place(place.clone()), -n));
            return;
        }
        self.shift_known(place, n);
    }

    fn shift_known(&mut self, place: &P, n: i128) {
        let moved = |a: &Term<P>, b: &Term<P>, d: i128| -> Option<i128> {
            let (up, down) = (
                matches!(a, Term::Place(p) if p == place),
                matches!(b, Term::Place(p) if p == place),
            );
            match (up, down) {
                (true, false) => d.checked_add(n),
                (false, true) => d.checked_sub(n),
                _ => Some(d),
            }
        };
        self.facts.retain_mut(|f| match &mut f.kind {
            FactKind::Le(a, b, d) | FactKind::Ne(a, b, d) => match moved(a, b, *d) {
                Some(shifted) => {
                    *d = shifted;
                    true
                }
                None => false,
            },
            FactKind::Is(..) => true,
        });
    }

    /// `place` has had at least `n` added to it, how much more not known: what's known of how
    /// small it is moves by `n`, and what's known of how large it is is forgotten.
    pub fn raise(&mut self, place: &P, n: i128) {
        let is = |t: &Term<P>| matches!(t, Term::Place(p) if p == place);
        // `place - x <= c` and `place - x != c` bound it from above: no longer known.
        self.facts.retain(|f| match &f.kind {
            FactKind::Le(a, _, _) => !is(a),
            FactKind::Ne(a, b, _) => !is(a) && !is(b),
            FactKind::Is(..) => true,
        });
        self.shift(place, n);
    }

    /// `place` may now also be `value`, as one of several it stands for any of: what's known
    /// of it is loosened as far as it has to be to hold of `value` too. `e - n <= -1` and a
    /// `value` of `n` give `e - n <= 0`. What can't be loosened is forgotten.
    pub fn widen(&mut self, place: &P, value: &Value<P>) {
        let is = |t: &Term<P>| matches!(t, Term::Place(p) if p == place);
        if value.minus != Term::Zero || is(&value.term) {
            self.facts.retain(|f| !f.kind.places().contains(&place));
            return;
        }
        let before = self.clone();
        let (term, offset) = (&value.term, value.offset);
        self.facts.retain_mut(|f| match &mut f.kind {
            // `place - b <= d`: `value - b` is `term - b + offset`.
            FactKind::Le(a, b, d) if is(a) && !is(b) => {
                match before.bound(term, b).and_then(|e| e.checked_add(offset)) {
                    Some(e) => {
                        *d = (*d).max(e);
                        true
                    }
                    None => false,
                }
            }
            // `a - place <= d`: `a - value` is `a - term - offset`.
            FactKind::Le(a, b, d) if is(b) && !is(a) => {
                match before.bound(a, term).and_then(|e| e.checked_sub(offset)) {
                    Some(e) => {
                        *d = (*d).max(e);
                        true
                    }
                    None => false,
                }
            }
            kind => !kind.places().contains(&place),
        });
    }

    /// What's known of `from` is known of `to` too: `let p = xs[i]` is one of what `xs.[]`
    /// stands for.
    pub fn copy(&mut self, from: &P, to: &P) {
        let is = |t: &Term<P>| matches!(t, Term::Place(p) if p == from);
        let swap = |t: &Term<P>| match is(t) {
            true => Term::Place(to.clone()),
            false => t.clone(),
        };
        let copies: Vec<FactKind<P>> = (self.facts.iter())
            .filter_map(|f| match &f.kind {
                FactKind::Le(a, b, d) if is(a) != is(b) => Some(FactKind::Le(swap(a), swap(b), *d)),
                FactKind::Ne(a, b, d) if is(a) != is(b) => Some(FactKind::Ne(swap(a), swap(b), *d)),
                _ => None,
            })
            .collect();
        copies.into_iter().for_each(|kind| self.learn(kind));
    }

    /// `place` is never below 0, whatever's learned or forgotten.
    pub fn unsigned(&mut self, place: P) {
        if !self.unsigned.contains(&place) {
            self.unsigned.push(place);
        }
    }

    /// `place` is never below `min` nor above `max`, whatever's learned or forgotten.
    pub fn limits(&mut self, place: P, min: i128, max: i128) {
        if !self.limits.iter().any(|(p, ..)| *p == place) {
            self.limits.push((place, min, max));
        }
    }

    /// Learns that `cond` holds, until its scope ends or what it's about changes. Of an
    /// `Any`, nothing is learned: which one holds isn't known.
    pub fn assume(&mut self, cond: &Cond<P>) {
        match cond {
            Cond::All(all) => all.iter().for_each(|c| self.assume(c)),
            Cond::Le(a, b, c) => self.learn(FactKind::Le(a.clone(), b.clone(), *c)),
            Cond::Is(p, value) => self.learn(FactKind::Is(p.clone(), *value)),
            // Kept as it is; and where one side of it can't be, the other: `len != 0` of
            // an unsigned `len` is `len > 0`.
            Cond::Ne(a, b, c) => {
                self.learn(FactKind::Ne(a.clone(), b.clone(), *c));
                let (below, above) = Self::sides(a, b, *c);
                if self.refuted(&below) {
                    self.assume(&above);
                } else if self.refuted(&above) {
                    self.assume(&below);
                }
            }
            // Of several, the one that doesn't contradict what's known: `len != 0` of an
            // unsigned `len` is `len > 0`, as `len < 0` can't be.
            Cond::Any(any) => {
                let possible: Vec<&Cond<P>> = any.iter().filter(|c| !self.refuted(c)).collect();
                if let [only] = possible[..] {
                    self.assume(only);
                }
            }
            Cond::Unknown => {}
        }
    }

    /// Whether `cond` is known not to hold.
    pub fn refuted(&self, cond: &Cond<P>) -> bool {
        match cond {
            // `a - b <= c` fails where `b - a <= -c - 1` holds.
            Cond::Le(a, b, c) => self.holds(&Cond::Le(b.clone(), a.clone(), -c - 1)),
            Cond::Is(p, value) => self.holds(&Cond::Is(p.clone(), !value)),
            // `a - b != c` fails where it's known to be equal.
            Cond::Ne(a, b, c) => {
                self.holds(&Cond::Le(a.clone(), b.clone(), *c))
                    && self.holds(&Cond::Le(b.clone(), a.clone(), -c))
            }
            Cond::All(all) => all.iter().any(|c| self.refuted(c)),
            Cond::Any(any) => any.iter().all(|c| self.refuted(c)),
            Cond::Unknown => false,
        }
    }

    fn learn(&mut self, kind: FactKind<P>) {
        self.facts.push(Fact {
            id: self.learned,
            kind,
        });
        self.learned += 1;
    }

    /// Whether `cond` is known to hold.
    pub fn holds(&self, cond: &Cond<P>) -> bool {
        match cond {
            Cond::All(all) => all.iter().all(|c| self.holds(c)),
            Cond::Any(any) => any.iter().any(|c| self.holds(c)),
            Cond::Le(a, b, c) => {
                let least = self.least(a, b);
                // `len <= capacity` and `len != capacity`: `len < capacity`.
                let just_above = c.checked_add(1).is_some_and(|above| {
                    least == Some(above)
                        && self.facts.iter().any(|f| match &f.kind {
                            FactKind::Ne(x, y, d) => {
                                (x == a && y == b && *d == above)
                                    || (x == b && y == a && *d == -above)
                            }
                            _ => false,
                        })
                });
                least.is_none_or(|d| d <= *c) || just_above
            }
            Cond::Is(p, value) => (self.facts.iter())
                .any(|f| matches!(&f.kind, FactKind::Is(q, v) if q == p && v == value)),
            // Known as it is, either way round, or one side of it known.
            Cond::Ne(a, b, c) => {
                let known = self.facts.iter().any(|f| match &f.kind {
                    FactKind::Ne(x, y, d) => {
                        (x == a && y == b && d == c) || (x == b && y == a && *d == -c)
                    }
                    _ => false,
                });
                let (below, above) = Self::sides(a, b, *c);
                known || self.holds(&below) || self.holds(&above)
            }
            Cond::Unknown => false,
        }
    }

    /// The two ways `a - b != c` can hold: `a - b < c`, and `a - b > c`.
    fn sides(a: &Term<P>, b: &Term<P>, c: i128) -> (Cond<P>, Cond<P>) {
        (
            Cond::Le(a.clone(), b.clone(), c - 1),
            Cond::Le(b.clone(), a.clone(), -c - 1),
        )
    }

    /// The least `d` known with `a - b <= d`, if one is: what's known of how far `a` can be
    /// above `b`. With `b` zero, the most `a` can be; with `a` zero, minus the least `b` can be.
    pub fn bound(&self, a: &Term<P>, b: &Term<P>) -> Option<i128> {
        self.least(a, b).filter(|&d| d != i128::MAX)
    }

    /// The least `d` known with `a - b <= d`, `i128::MAX` if there's none. `None` if what's
    /// known contradicts itself, which only happens in code that can't run: anything holds.
    fn least(&self, a: &Term<P>, b: &Term<P>) -> Option<i128> {
        if a == b {
            return Some(0);
        }
        // Terms by index: `a` first, `b` second, then 0, then the rest.
        let mut terms: Vec<&Term<P>> = vec![a, b, &Term::Zero];
        let index = |terms: &mut Vec<&Term<P>>, t: &Term<P>| -> usize {
            if let Some(i) = terms.iter().position(|n| *n == t) {
                return i;
            }
            terms.len()
        };
        let mut edges = Vec::new();
        for fact in &self.facts {
            if let FactKind::Le(x, y, c) = &fact.kind {
                let i = index(&mut terms, x);
                if i == terms.len() {
                    terms.push(x);
                }
                let j = index(&mut terms, y);
                if j == terms.len() {
                    terms.push(y);
                }
                edges.push((i, j, *c));
            }
        }
        // What's never below 0: `0 - t <= 0`.
        let zero = terms.iter().position(|t| **t == Term::Zero).unwrap_or(2);
        for (i, t) in terms.iter().enumerate() {
            let at_least_zero = match t {
                Term::Place(p) => self.unsigned.contains(p),
                Term::Zero => false,
            };
            if at_least_zero {
                edges.push((zero, i, 0));
            }
            if let Term::Place(p) = t
                && let Some(&(_, min, max)) = self.limits.iter().find(|(l, ..)| l == p)
            {
                edges.push((i, zero, max));
                edges.push((zero, i, -min));
            }
        }
        // Shortest chains from `a`, by Bellman-Ford: still shortening after a round per
        // term is a chain that goes round and adds up to less than 0, a contradiction.
        const FAR: i128 = i128::MAX / 4;
        let mut dist = vec![FAR; terms.len()];
        dist[0] = 0;
        for round in 0..=terms.len() {
            let mut shorter = false;
            for &(x, y, c) in &edges {
                if dist[x] < FAR && dist[x] + c < dist[y] {
                    dist[y] = dist[x] + c;
                    shorter = true;
                }
            }
            if !shorter {
                break;
            }
            if round == terms.len() {
                return None;
            }
        }
        Some(if dist[1] >= FAR { i128::MAX } else { dist[1] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(p: &'static str) -> Value<&'static str> {
        Value::place(p)
    }

    #[test]
    fn widened_to_cover_another() {
        let mut facts = Facts::default();
        // Every element below `n`; then `n` itself is put among them.
        facts.assume(&Cond::compare(&v("e"), Compare::Less, &v("n")));
        facts.widen(&"e", &v("n"));
        assert!(!facts.holds(&Cond::compare(&v("e"), Compare::Less, &v("n"))));
        assert!(facts.holds(&Cond::compare(&v("e"), Compare::LessOrEqual, &v("n"))));
        // `n` goes up by one: below it again.
        facts.shift(&"n", 1);
        assert!(facts.holds(&Cond::compare(&v("e"), Compare::Less, &v("n"))));
        // Something nothing's known of: forgotten.
        facts.widen(&"e", &v("x"));
        assert!(!facts.holds(&Cond::compare(&v("e"), Compare::LessOrEqual, &v("n"))));
    }

    #[test]
    fn copied_to_one_of_them() {
        let mut facts = Facts::default();
        facts.assume(&Cond::compare(&v("e"), Compare::Less, &v("n")));
        facts.copy(&"e", &"p");
        assert!(facts.holds(&Cond::compare(&v("p"), Compare::Less, &v("n"))));
    }

    #[test]
    fn follows_a_chain() {
        let mut facts = Facts::default();
        facts.assume(&Cond::compare(&v("i"), Compare::Less, &v("n")));
        facts.assume(&Cond::compare(&v("n"), Compare::LessOrEqual, &v("len")));
        assert!(facts.holds(&Cond::compare(&v("i"), Compare::Less, &v("len"))));
        assert!(!facts.holds(&Cond::compare(&v("len"), Compare::Less, &v("i"))));
    }

    #[test]
    fn numbers_against_a_length() {
        let mut facts = Facts::default();
        facts.unsigned("len");
        // `len > 2` gives `1 < len`, not `3 < len`.
        facts.assume(&Cond::compare(
            &v("len"),
            Compare::Greater,
            &Value::number(2),
        ));
        assert!(facts.holds(&Cond::compare(&Value::number(1), Compare::Less, &v("len"))));
        assert!(facts.holds(&Cond::compare(&Value::number(2), Compare::Less, &v("len"))));
        assert!(!facts.holds(&Cond::compare(&Value::number(3), Compare::Less, &v("len"))));
    }

    #[test]
    fn scopes_and_changes() {
        let mut facts = Facts::default();
        let mark = facts.mark();
        facts.assume(&Cond::compare(&v("i"), Compare::Less, &v("len")));
        let goal = Cond::compare(&v("i"), Compare::Less, &v("len"));
        assert!(facts.holds(&goal));
        facts.forget(|p| *p == "len");
        assert!(!facts.holds(&goal));
        facts.assume(&goal);
        facts.forget_since(mark);
        assert!(!facts.holds(&goal));
    }

    #[test]
    fn a_term_less_another() {
        let mut facts = Facts::default();
        facts.unsigned("i");
        facts.unsigned("n");
        facts.assume(&Cond::compare(&v("i"), Compare::Less, &v("n")));
        // `n - 1 - i`: inside `0..n`.
        let at = v("n")
            .less(&Value::number(1))
            .unwrap()
            .less(&v("i"))
            .unwrap();
        assert!(facts.holds(&Cond::compare(&at, Compare::Less, &v("n"))));
        assert!(facts.holds(&Cond::compare(
            &at,
            Compare::GreaterOrEqual,
            &Value::number(0)
        )));
        assert!(!facts.holds(&Cond::compare(&at, Compare::Less, &Value::number(1))));
        // Two terms added aren't followed.
        assert!(v("n").plus(&v("i")).is_none());
    }

    #[test]
    fn not_zero_of_unsigned_is_above_it() {
        let mut facts = Facts::default();
        facts.unsigned("len");
        facts.assume(&Cond::compare(
            &v("len"),
            Compare::NotEqual,
            &Value::number(0),
        ));
        assert!(facts.holds(&Cond::compare(
            &v("len"),
            Compare::GreaterOrEqual,
            &Value::number(1)
        )));
    }

    #[test]
    fn not_equal_of_signed() {
        let mut facts = Facts::default();
        facts.assume(&Cond::compare(
            &v("b"),
            Compare::NotEqual,
            &Value::number(0),
        ));
        assert!(facts.holds(&Cond::compare(
            &v("b"),
            Compare::NotEqual,
            &Value::number(0)
        )));
        assert!(facts.holds(&Cond::compare(
            &Value::number(0),
            Compare::NotEqual,
            &v("b")
        )));
        assert!(!facts.holds(&Cond::compare(&v("b"), Compare::Greater, &Value::number(0))));
    }

    #[test]
    fn unsigned_is_at_least_zero() {
        let mut facts = Facts::default();
        facts.unsigned("i");
        facts.assume(&Cond::compare(
            &v("len"),
            Compare::Greater,
            &Value::number(0),
        ));
        assert!(facts.holds(&Cond::compare(
            &Value::number(0),
            Compare::LessOrEqual,
            &v("i")
        )));
        assert!(facts.holds(&Cond::compare(&Value::number(0), Compare::Less, &v("len"))));
    }
}
