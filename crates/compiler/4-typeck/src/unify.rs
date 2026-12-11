use crate::ty::{Ty, TypeId, TypeTable};
use som_resolve::Names;

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Any,
    /// A whole number written out, or an untyped constant's: any integer type, or a float
    /// type, which it's exact in or an error says; defaults to `i32`.
    Int,
    /// Any integer type, never a float: what a bit operation, a shift, an index or a range
    /// needs. Defaults to `i32`.
    Integer,
    /// Any float type; defaults to `f64`.
    Float,
    /// A `str`, or a `cstr` for C; defaults to `str`.
    /// `'a'`: a `char`, or where an ASCII one is compared with bytes, a `u8`. Defaults to
    /// `char`.
    Character {
        ascii: bool,
    },
    Text,
    /// `[a, b, c]` or `[v; N]`: an array of `len` elements, or a slice. Defaults to the array.
    Collection {
        element: TypeId,
        len: TypeId,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Var {
    bound: Option<TypeId>,
    kind: VarKind,
}

/// A unit's inference variables, numbered on from those of the units before it: their types
/// are still in the table, so a variable numbered like one of theirs would be the same type,
/// and what's worked out for it would be taken as worked out for theirs.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct Vars {
    first: u32,
    list: Vec<Var>,
}

impl Vars {
    /// Numbered after every variable in `table`.
    fn after(table: &TypeTable) -> Vars {
        let first = (table.ids().into_iter())
            .filter_map(|id| match table.get(id) {
                Ty::Var(v) => Some(v + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        Vars { first, list: Vec::new() }
    }

    fn push(&mut self, var: Var) -> u32 {
        self.list.push(var);
        self.first + self.list.len() as u32 - 1
    }

    /// Whether `v` is one of these, not an earlier unit's.
    fn owns(&self, v: u32) -> bool {
        v >= self.first && ((v - self.first) as usize) < self.list.len()
    }

    fn numbers(&self) -> std::ops::Range<u32> {
        self.first..self.first + self.list.len() as u32
    }

    /// None, and the next numbered after these.
    fn clear(&mut self) {
        self.first += self.list.len() as u32;
        self.list.clear();
    }
}

impl std::ops::Index<u32> for Vars {
    type Output = Var;
    fn index(&self, v: u32) -> &Var {
        &self.list[(v - self.first) as usize]
    }
}

impl std::ops::IndexMut<u32> for Vars {
    fn index_mut(&mut self, v: u32) -> &mut Var {
        &mut self.list[(v - self.first) as usize]
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Unifier {
    pub table: TypeTable,
    vars: Vars,
    /// Arithmetic that can't be decided yet, like `?R * ?C` against `R * C`, to check again
    /// once more of its variables are known. See [`Unifier::settle`].
    deferred: Vec<(TypeId, TypeId)>,
    /// What `finish` gave for each type holding nothing it had to leave unresolved: asked again
    /// of the same type, as it is for every function that takes it, it gives the same.
    #[serde(skip)]
    finished: std::collections::HashMap<TypeId, TypeId>,
}

enum Arithmetic {
    /// Or now are: a variable was bound to make them.
    Equal,
    Unequal,
    Undecided,
}

impl Unifier {
    /// The types already in `table` keep their ids.
    pub fn with_table(table: TypeTable) -> Self {
        Unifier {
            vars: Vars::after(&table),
            table,
            deferred: Vec::new(),
            finished: Default::default(),
        }
    }

    /// Goes on in `table`, which has the types this unifier's has and more, among them the
    /// variables others made: the ones made from now on are numbered after those.
    pub fn move_to(&mut self, table: TypeTable) {
        let after = Vars::after(&table).first;
        while self.vars.first + (self.vars.list.len() as u32) < after {
            self.vars.list.push(Var { bound: None, kind: VarKind::Any });
        }
        self.table = table;
        self.finished.clear();
    }

    pub fn fresh(&mut self, kind: VarKind) -> TypeId {
        let var = self.vars.push(Var { bound: None, kind });
        self.table.intern(Ty::Var(var))
    }

    pub fn intern(&mut self, ty: Ty) -> TypeId {
        self.table.intern(ty)
    }

    pub fn get(&self, id: TypeId) -> &Ty {
        self.table.get(id)
    }

    pub fn shallow(&self, mut id: TypeId) -> TypeId {
        while let Ty::Var(v) = self.table.get(id)
            && let Some(bound) = self.vars[*v].bound
        {
            id = bound;
        }
        id
    }

    pub fn shallow_ty(&self, id: TypeId) -> &Ty {
        self.get(self.shallow(id))
    }

    pub fn var_kind(&self, id: TypeId) -> Option<VarKind> {
        match self.table.get(self.shallow(id)) {
            Ty::Var(v) => Some(self.vars[*v].kind),
            _ => None,
        }
    }

    /// On failure, nothing visible changes.
    pub fn unify(&mut self, a: TypeId, b: TypeId) -> Result<(), ()> {
        let (a, b) = (self.shallow(a), self.shallow(b));
        if a == b {
            return Ok(());
        }
        match (self.table.get(a).clone(), self.table.get(b).clone()) {
            (Ty::Error, _) | (_, Ty::Error) => Ok(()),
            (Ty::Var(v), Ty::Var(w)) => {
                // Two collections: the same number of the same elements.
                if let (
                    VarKind::Collection { element: x, len: n },
                    VarKind::Collection { element: y, len: m },
                ) = (self.vars[v].kind, self.vars[w].kind)
                {
                    self.unify(n, m)?;
                    self.unify(x, y)?;
                    self.vars[v].bound = Some(b);
                    return Ok(());
                }
                let kind =
                    merge(self.vars[v].kind, self.vars[w].kind).ok_or(())?;
                self.vars[w].kind = kind;
                self.vars[v].bound = Some(b);
                Ok(())
            }
            (Ty::Var(v), _) => self.bind(v, b),
            (_, Ty::Var(w)) => self.bind(w, a),
            (x, y) if x.is_arithmetic() || y.is_arithmetic() => self.unify_arithmetic(a, b),
            // `@f(?N)` against a number: equal once it's worked out.
            (x @ Ty::Call(..), y) | (x, y @ Ty::Call(..)) if x.zip_children(&y).is_none() => {
                self.unify_arithmetic(a, b)
            }
            (a, b) => match a.zip_children(&b) {
                Some(pairs) => pairs.into_iter().try_for_each(|(x, y)| self.unify(x, y)),
                None => Err(()),
            },
        }
    }

    /// Without changing anything: as it is, a `T` as a `T?`, or an array reference as a slice.
    /// An unknown fits whatever its kind allows. For choosing between overloads.
    pub fn could_fit(&self, expected: TypeId, found: TypeId) -> bool {
        let (e, f) = (self.shallow(expected), self.shallow(found));
        if e == f {
            return true;
        }
        let (wanted, given) = (self.table.get(e), self.table.get(f));
        match (wanted, given) {
            (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Var(v), _) => self.kind_allows(self.vars[*v].kind, f),
            (_, Ty::Var(w)) => self.kind_allows(self.vars[*w].kind, e),
            (x, y) if x.is_arithmetic() || y.is_arithmetic() => true,
            (Ty::Call(..), _) | (_, Ty::Call(..)) => true,
            (Ty::Optional(inner), given) if !matches!(given, Ty::Optional(_)) => {
                self.could_fit(*inner, f)
            }
            // `&[1, 2]` where a `&[T]` is wanted: an array, or a collection written out, which
            // borrowing makes one, of what the slice holds.
            (Ty::Ref { to: slice, .. }, Ty::Ref { to: array, .. })
                if let Ty::Slice(wanted) = *self.table.get(self.shallow(*slice))
                    && let Some(element) = self.array_element(*array) =>
            {
                self.could_fit(wanted, element)
            }
            (x, y) => match x.zip_children(y) {
                Some(pairs) => pairs.into_iter().all(|(a, b)| self.could_fit(a, b)),
                None => false,
            },
        }
    }

    /// What `ty` holds, if it's an array or a collection written out.
    fn array_element(&self, ty: TypeId) -> Option<TypeId> {
        let ty = self.shallow(ty);
        match self.table.get(ty) {
            Ty::Array { element, .. } => Some(*element),
            Ty::Var(v) => match self.vars[*v].kind {
                VarKind::Collection { element, .. } => Some(element),
                _ => None,
            },
            _ => None,
        }
    }

    fn kind_allows(&self, kind: VarKind, ty: TypeId) -> bool {
        let ty = self.shallow(ty);
        match (kind, self.table.get(ty)) {
            (_, Ty::Var(_) | Ty::Error) | (VarKind::Any, _) => true,
            // Wrapped in the optional where it's used.
            (kind, Ty::Optional(inner)) => self.kind_allows(kind, *inner),
            (VarKind::Int, t) => matches!(t, Ty::Int(_) | Ty::Float(_)),
            (VarKind::Integer, t) => matches!(t, Ty::Int(_)),
            (VarKind::Float, t) => matches!(t, Ty::Float(_)),
            (VarKind::Text, t) => matches!(t, Ty::CStr) || ty == self.table.text,
            (VarKind::Character { ascii }, t) => *t == Ty::Char || (ascii && ty == self.table.u8),
            (VarKind::Collection { .. }, Ty::Array { .. }) => true,
            (VarKind::Collection { .. }, Ty::Ref { to, .. }) => {
                matches!(self.table.get(self.shallow(*to)), Ty::Slice(_))
            }
            (VarKind::Collection { .. }, _) => false,
        }
    }

    fn resolved(&mut self, id: TypeId) -> TypeId {
        let id = self.shallow(id);
        let ty = self.table.get(id).clone();
        if ty.children().is_empty() {
            return id;
        }
        let resolved = ty.map_children(|child| self.resolved(child));
        self.table.intern(resolved)
    }

    /// `ty`, a whole number written out, has to be an integer from here: it's used in a bit
    /// operation, `~5`, `n & 3`.
    pub fn require_integer(&mut self, ty: TypeId) {
        let ty = self.shallow(ty);
        if let Ty::Var(v) = *self.table.get(ty)
            && self.vars[v].kind == VarKind::Int
        {
            self.vars[v].kind = VarKind::Integer;
        }
    }

    pub fn normalize(&mut self, id: TypeId) -> TypeId {
        let resolved = self.resolved(id);
        self.table.normalize(resolved)
    }

    /// `N + 1` against `4` makes `N` 3. What depends on unknown variables is checked again by
    /// [`Unifier::settle`].
    fn unify_arithmetic(&mut self, a: TypeId, b: TypeId) -> Result<(), ()> {
        match self.compare_arithmetic(a, b) {
            Arithmetic::Equal => Ok(()),
            Arithmetic::Unequal => Err(()),
            Arithmetic::Undecided => {
                self.deferred.push((a, b));
                Ok(())
            }
        }
    }

    /// Rechecks deferred arithmetic until nothing changes. Returns the pairs found unequal;
    /// what's still undecided is kept.
    pub fn settle(&mut self) -> Vec<(TypeId, TypeId)> {
        let mut unequal = Vec::new();
        loop {
            let mut progress = false;
            for (a, b) in std::mem::take(&mut self.deferred) {
                match self.compare_arithmetic(a, b) {
                    Arithmetic::Equal => progress = true,
                    Arithmetic::Unequal => unequal.push((a, b)),
                    Arithmetic::Undecided => self.deferred.push((a, b)),
                }
            }
            if !progress {
                return unequal;
            }
        }
    }

    /// A variable that's added, not multiplied by another, is solved if it's the only one left:
    /// `N + 1 = 4` makes `N` 3, but `N * M = 6` has many answers.
    fn compare_arithmetic(&mut self, a: TypeId, b: TypeId) -> Arithmetic {
        let (a, b) = (self.normalize(a), self.normalize(b));
        if a == b {
            return Arithmetic::Equal;
        }
        // Worked out to something that isn't arithmetic or a call any more, like a number.
        let open = |ty: &Ty| ty.is_arithmetic() || matches!(ty, Ty::Call(..));
        if !open(self.table.get(a)) && !open(self.table.get(b)) {
            return match self.unify(a, b) {
                Ok(()) => Arithmetic::Equal,
                Err(()) => Arithmetic::Unequal,
            };
        }
        let (Some(x), Some(y)) = (self.table.polynomial(a), self.table.polynomial(b)) else {
            return match self.has_var(a) || self.has_var(b) {
                true => Arithmetic::Undecided,
                false => Arithmetic::Unequal,
            };
        };
        // `x - y = 0`. Solvable here if it comes down to `factor * v + constant = 0`.
        let mut difference: std::collections::BTreeMap<Vec<TypeId>, i128> = x
            .into_iter()
            .map(|(product, n)| (product, n as i128))
            .collect();
        for (product, n) in y {
            *difference.entry(product).or_default() -= n as i128;
        }
        difference.retain(|_, n| *n != 0);
        let has_vars = difference
            .keys()
            .flatten()
            .any(|&unknown| self.has_var(unknown));
        let constant = difference.remove(&Vec::new()).unwrap_or(0);
        if let [(product, factor)] = &difference.iter().collect::<Vec<_>>()[..]
            && let [unknown] = product[..]
            && let Ty::Var(var) = *self.table.get(unknown)
        {
            let factor = **factor;
            if (-constant) % factor != 0 || (-constant) / factor < 0 {
                return Arithmetic::Unequal;
            }
            let value = (-constant / factor) as u128;
            let value = self.table.intern(Ty::Value(crate::ty::Value::Int(value)));
            return match self.bind(var, value) {
                Ok(()) => Arithmetic::Equal,
                Err(()) => Arithmetic::Unequal,
            };
        }
        match has_vars {
            true => Arithmetic::Undecided,
            false => Arithmetic::Unequal,
        }
    }

    /// Whether `ty` has a variable in it still unbound: `@f(?N)`.
    pub fn has_var(&self, ty: TypeId) -> bool {
        let ty = self.shallow(ty);
        match self.table.get(ty) {
            Ty::Var(_) => true,
            t => t.children().into_iter().any(|child| self.has_var(child)),
        }
    }

    /// Makes what's still unknown in `ty` the error type: it was already reported as wrong, so
    /// nothing more is said about it.
    pub fn poison(&mut self, ty: TypeId) {
        let ty = self.shallow(ty);
        match self.table.get(ty).clone() {
            Ty::Var(v) => self.vars[v].bound = Some(self.table.error),
            other => other
                .children()
                .into_iter()
                .for_each(|child| self.poison(child)),
        }
    }

    fn bind(&mut self, var: u32, ty: TypeId) -> Result<(), ()> {
        let fits = match self.vars[var].kind {
            VarKind::Any => true,
            VarKind::Int => matches!(self.table.get(ty), Ty::Int(_) | Ty::Float(_)),
            VarKind::Integer => matches!(self.table.get(ty), Ty::Int(_)),
            VarKind::Float => matches!(self.table.get(ty), Ty::Float(_)),
            VarKind::Text => ty == self.table.text || ty == self.table.cstr,
            VarKind::Character { ascii } => ty == self.table.char || (ascii && ty == self.table.u8),
            // An array of as many, or a slice, of the same elements.
            VarKind::Collection { element, len } => {
                let found = match self.table.get(ty).clone() {
                    Ty::Array { element, len: n } if self.unify(len, n).is_ok() => Some(element),
                    Ty::Ref { to, .. } => match self.table.get(self.shallow(to)) {
                        Ty::Slice(element) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                };
                match found {
                    Some(found) => self.unify(element, found).is_ok(),
                    None => false,
                }
            }
        };
        if !fits || self.occurs(var, ty) {
            return Err(());
        }
        self.vars[var].bound = Some(ty);
        Ok(())
    }

    fn occurs(&self, var: u32, ty: TypeId) -> bool {
        match self.table.get(self.shallow(ty)) {
            Ty::Var(v) if *v == var => true,
            Ty::Var(v) => match self.vars[*v].kind {
                VarKind::Collection { element, len } => {
                    self.occurs(var, element) || self.occurs(var, len)
                }
                _ => false,
            },
            ty => ty
                .children()
                .into_iter()
                .any(|child| self.occurs(var, child)),
        }
    }

    /// Unbound integer and float variables get their defaults; any other unbound variable is
    /// returned in `unresolved`.
    pub fn finish(&mut self, id: TypeId, unresolved: &mut Option<TypeId>) -> TypeId {
        let id = self.shallow(id);
        if let Some(&done) = self.finished.get(&id) {
            return done;
        }
        match self.table.get(id).clone() {
            Ty::Var(v) => match self.vars[v].kind {
                VarKind::Int | VarKind::Integer => {
                    self.vars[v].bound = Some(self.table.i32);
                    self.table.i32
                }
                VarKind::Float => {
                    self.vars[v].bound = Some(self.table.f64);
                    self.table.f64
                }
                VarKind::Any => {
                    unresolved.get_or_insert(id);
                    self.table.error
                }
                VarKind::Text => {
                    self.vars[v].bound = Some(self.table.text);
                    self.table.text
                }
                VarKind::Character { .. } => {
                    self.vars[v].bound = Some(self.table.char);
                    self.table.char
                }
                VarKind::Collection { element, len } => {
                    let element = self.finish(element, unresolved);
                    let len = self.finish(len, unresolved);
                    let array = self.intern(Ty::Array { element, len });
                    self.vars[v].bound = Some(array);
                    array
                }
            },
            ty => {
                if ty.children().is_empty() {
                    return id;
                }
                // Of this type alone, so one that's fine is kept whatever was found before it.
                let mut inside = None;
                let finished = ty.map_children(|child| self.finish(child, &mut inside));
                let finished = self.intern(finished);
                let done = self.table.normalize(finished);
                match inside {
                    Some(var) => {
                        unresolved.get_or_insert(var);
                    }
                    None => {
                        self.finished.insert(id, done);
                    }
                }
                done
            }
        }
    }

    /// Each type that holds an inference variable, and the type it is once that's settled, as
    /// [`Unifier::finish`] gives it; then no variables, nor what waits on them: what's kept for
    /// later units holds none, the types it's given by this map instead.
    pub fn finished(&mut self) -> Vec<(TypeId, TypeId)> {
        let mut finished = Vec::new();
        for id in self.table.ids() {
            // An earlier unit's, whose variables it settled itself.
            if self.mentions_unknown_var(id, 0) {
                continue;
            }
            let done = self.finish(id, &mut None);
            if done != id {
                finished.push((id, done));
            }
        }
        self.vars.clear();
        self.deferred.clear();
        finished
    }

    /// Every unbound variable with a default bound to it, as [`Unifier::finish`] would: what a
    /// unit kept for later ones is settled, so nothing checked after it can decide its types.
    pub fn settle_defaults(&mut self) {
        for v in self.vars.numbers() {
            if self.vars[v].bound.is_none() && self.vars[v].kind != VarKind::Any {
                let var = self.intern(Ty::Var(v));
                self.finish(var, &mut None);
            }
        }
    }

    /// Whether `id` holds a variable this unifier doesn't have.
    fn mentions_unknown_var(&self, id: TypeId, depth: usize) -> bool {
        depth < 32
            && match self.table.get(id) {
                Ty::Var(v) => !self.vars.owns(*v),
                ty => (ty.children().into_iter()).any(|c| self.mentions_unknown_var(c, depth + 1)),
            }
    }

    pub fn display(&self, id: TypeId, names: &Names) -> String {
        self.table.render(id, names, &[], Some(self))
    }

    /// On its own, the checker describes an unbound variable in words; inside a type, like
    /// `&_`, it's shown here. A literal's is shown as its default: `maybe(1)` is an `i32?`.
    pub(crate) fn display_var(&self, var: u32, names: &Names) -> String {
        match self.vars[var].kind {
            VarKind::Int | VarKind::Integer => "i32".into(),
            VarKind::Float => "f64".into(),
            VarKind::Any => "_".into(),
            VarKind::Text => som_lang::LangStruct::String.name().into(),
            VarKind::Character { .. } => "char".into(),
            VarKind::Collection { element, len } => {
                format!(
                    "[{}; {}]",
                    self.display(element, names),
                    self.display(len, names)
                )
            }
        }
    }
}

fn merge(a: VarKind, b: VarKind) -> Option<VarKind> {
    match (a, b) {
        (VarKind::Any, k) | (k, VarKind::Any) => Some(k),
        (a, b) if a == b => Some(a),
        // A whole number written out is whatever number the other has to be.
        (VarKind::Int, k @ (VarKind::Float | VarKind::Integer))
        | (k @ (VarKind::Float | VarKind::Integer), VarKind::Int) => Some(k),
        // `'a'` and `'é'` alike: a `u8` only if both are ASCII.
        (VarKind::Character { ascii: a }, VarKind::Character { ascii: b }) => {
            Some(VarKind::Character { ascii: a && b })
        }
        _ => None,
    }
}
