use std::fmt::{Debug, Display};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};
use std::sync::Arc;

/// A unit compiled on its own: the standard library, a library, a program. What a unit's
/// arenas hold is numbered from 0 within it, and its id says which unit it's of, so a unit's
/// ids mean the same whatever was compiled before it. Numbered within a session, in the order
/// units are added: the units a unit uses come before it.
pub type UnitId = u32;

/// Items stored by id, unit by unit: each unit's are added to its own part, and only the last
/// unit's, the one being compiled, can be added to or changed. The earlier units' parts are
/// shared, not copied, by a clone. Removing an item leaves its slot empty, so every other id
/// stays valid.
#[derive(serde::Serialize)]
pub struct Arena<T> {
    units: Vec<Arc<Vec<Option<T>>>>,
    live: usize,
}

/// An item in an [`Arena`]: which unit's, and where among that unit's.
pub struct Id<T> {
    _marker: PhantomData<T>,
    unit: UnitId,
    index: u32,
}

// MIR locals as `_3`, blocks as `bb3`.
pub trait IdPrefix {
    const PREFIX: &'static str;
}

impl<T: IdPrefix> Display for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", T::PREFIX, self.index)
    }
}

impl<T> Debug for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.unit {
            0 => write!(f, "Id({})", self.index),
            unit => write!(f, "Id({unit}:{})", self.index),
        }
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> serde::Serialize for Id<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(((self.unit as u64) << 32) | self.index as u64)
    }
}

/// Read as [`renumbering`] says, while it says anything.
impl<'de, T> serde::Deserialize<'de> for Id<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = u64::deserialize(deserializer)?;
        Ok(renumbering::id(Id::in_unit((id >> 32) as UnitId, id as u32 as usize)))
    }
}

/// What ids are read as: a unit's, saved where the units it uses were numbered otherwise,
/// read with those units numbered as they are now; and the ids of a kind that's made again
/// when it's read (a type, interned again), each read as what it is now.
pub mod renumbering {
    use super::{Id, UnitId};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// How ids are read: each unit as which, and the ids of each kind, by its name, as which.
    #[derive(Default)]
    pub struct Renumbering {
        pub units: HashMap<UnitId, UnitId>,
        pub ids: HashMap<&'static str, HashMap<(UnitId, u32), (UnitId, u32)>>,
    }

    impl Renumbering {
        /// Ids of kind `T` read as `map` says: what it doesn't have, as it is.
        pub fn ids_of<T>(&mut self, map: impl IntoIterator<Item = (Id<T>, Id<T>)>) {
            let map = map.into_iter().map(|(from, to)| ((from.unit, from.index), (to.unit, to.index)));
            self.ids.entry(std::any::type_name::<T>()).or_default().extend(map);
        }
    }

    thread_local! {
        static NOW: RefCell<Option<Arc<Renumbering>>> = const { RefCell::new(None) };
    }

    /// Runs `read`, reading ids as `renumbering` says.
    pub fn reading<R>(renumbering: Renumbering, read: impl FnOnce() -> R) -> R {
        reading_with(Some(Arc::new(renumbering)), read)
    }

    /// `reading`, on each of the threads that read parts of what was written together.
    pub fn reading_shared<R>(renumbering: &Arc<Renumbering>, read: impl FnOnce() -> R) -> R {
        reading_with(Some(renumbering.clone()), read)
    }

    /// How ids are read now.
    pub(crate) fn now() -> Option<Arc<Renumbering>> {
        NOW.with(|now| now.borrow().clone())
    }

    pub(crate) fn reading_with<R>(renumbering: Option<Arc<Renumbering>>, read: impl FnOnce() -> R) -> R {
        let outer = NOW.with(|now| now.replace(renumbering));
        let result = read();
        NOW.with(|now| *now.borrow_mut() = outer);
        result
    }

    /// `units`, each unit's part, each where its unit is now: what's not moved stays.
    pub(super) fn place<P: Default + IsEmpty>(units: Vec<P>) -> Vec<P> {
        NOW.with(|now| {
            let now = now.borrow();
            let Some(now) = now.as_ref().filter(|now| !now.units.is_empty()) else {
                return units;
            };
            let mut placed: Vec<P> = Vec::new();
            for (u, part) in units.into_iter().enumerate() {
                if part.is_empty() {
                    continue;
                }
                let at = now.units.get(&(u as UnitId)).copied().unwrap_or(u as UnitId) as usize;
                while placed.len() <= at {
                    placed.push(P::default());
                }
                placed[at] = part;
            }
            placed
        })
    }

    /// A unit's part with nothing in it.
    pub trait IsEmpty {
        fn is_empty(&self) -> bool;
    }

    impl<T> IsEmpty for std::sync::Arc<Vec<T>> {
        fn is_empty(&self) -> bool {
            self.as_ref().is_empty()
        }
    }

    pub(super) fn id<T>(id: Id<T>) -> Id<T> {
        NOW.with(|now| {
            let now = now.borrow();
            let Some(now) = now.as_ref() else {
                return id;
            };
            if let Some(&(unit, index)) = (now.ids.get(std::any::type_name::<T>()))
                .and_then(|ids| ids.get(&(id.unit, id.index)))
            {
                return Id::in_unit(unit, index as usize);
            }
            match now.units.get(&id.unit) {
                Some(&unit) => Id::in_unit(unit, id.index()),
                None => id,
            }
        })
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.unit == other.unit && self.index == other.index
    }
}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// An earlier unit's first, then by where it is in its unit: the order things were added in.
impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.unit, self.index).cmp(&(other.unit, other.index))
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        ((self.unit as u64) << 32 | self.index as u64).hash(state);
    }
}

impl<T> Id<T> {
    /// Item `index` of unit 0: what's in an arena that's only ever one unit's, a function's
    /// locals.
    pub const fn new(index: usize) -> Self {
        Self::in_unit(0, index)
    }

    pub const fn in_unit(unit: UnitId, index: usize) -> Self {
        Self {
            _marker: PhantomData,
            unit,
            index: index as u32,
        }
    }

    /// Where it is among its unit's items: what a table of that unit's is indexed by.
    pub const fn index(self) -> usize {
        self.index as usize
    }

    pub const fn unit(self) -> UnitId {
        self.unit
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Arena<T> {
    /// One with room for unit 0's items.
    pub fn new() -> Self {
        Self {
            units: vec![Arc::new(Vec::new())],
            live: 0,
        }
    }

    /// The unit items are added to now: the last.
    pub fn unit(&self) -> UnitId {
        (self.units.len() - 1) as UnitId
    }

    /// Adds unit `unit`, which items are added to from now on; units are added in order, and
    /// one with nothing yet in it is taken over.
    pub fn start_unit(&mut self, unit: UnitId) {
        while self.units.len() <= unit as usize {
            self.units.push(Arc::new(Vec::new()));
        }
        debug_assert_eq!(self.unit(), unit, "units are added in order");
    }

    /// One that goes on after this one's items, which it shares: a unit of its own, empty.
    pub fn following(&self) -> Self {
        let mut units = self.units.clone();
        units.push(Arc::new(Vec::new()));
        Self { units, live: self.live }
    }

    fn own(&mut self) -> &mut Vec<Option<T>> {
        Arc::get_mut(self.units.last_mut().expect("a unit")).expect(
            "only the unit being compiled is changed, and its items are its arena's alone",
        )
    }

    pub fn alloc(&mut self, item: T) -> Id<T> {
        let unit = self.unit();
        let own = self.own();
        let id = Id::in_unit(unit, own.len());
        own.push(Some(item));
        self.live += 1;
        id
    }

    pub fn get(&self, id: Id<T>) -> Option<&T> {
        self.units.get(id.unit as usize)?.get(id.index())?.as_ref()
    }

    /// Only a unit whose items are this arena's alone can be changed: an earlier unit's,
    /// shared with what was compiled before, is only read.
    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        let unit = self.units.get_mut(id.unit as usize)?;
        let items = Arc::get_mut(unit)
            .unwrap_or_else(|| panic!("an earlier unit's item is only read: {id:?}"));
        items.get_mut(id.index())?.as_mut()
    }

    /// `a`'s item is `b`'s, and `b`'s `a`'s: both the unit being compiled's.
    pub fn swap(&mut self, a: Id<T>, b: Id<T>) {
        debug_assert!(a.unit == self.unit() && b.unit == self.unit());
        self.own().swap(a.index(), b.index());
    }

    // The id isn't reused.
    pub fn remove(&mut self, id: Id<T>) -> Option<T> {
        if id.unit != self.unit() {
            return None;
        }
        let item = self.own().get_mut(id.index())?.take()?;
        self.live -= 1;
        Some(item)
    }

    /// Keeps the unit being compiled's items that `keep` says to.
    pub fn retain(&mut self, mut keep: impl FnMut(Id<T>, &T) -> bool) {
        let unit = self.unit();
        let mut removed = 0;
        for (i, slot) in self.own().iter_mut().enumerate() {
            if slot.as_ref().is_some_and(|item| !keep(Id::in_unit(unit, i), item)) {
                *slot = None;
                removed += 1;
            }
        }
        self.live -= removed;
    }

    /// Every unit's items, the earliest unit's first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.units.iter().flat_map(|unit| unit.iter().flatten())
    }

    /// Every unit's items, which have to be this arena's alone.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        (self.units.iter_mut())
            .flat_map(|unit| Arc::get_mut(unit).expect("only read: an earlier unit's").iter_mut().flatten())
    }

    /// Every unit's items with their ids, the earliest unit's first.
    pub fn iter_with_ids(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        (self.units.iter().enumerate()).flat_map(|(u, items)| {
            (items.iter().enumerate())
                .filter_map(move |(i, item)| Some((Id::in_unit(u as UnitId, i), item.as_ref()?)))
        })
    }

    /// Unit `unit`'s items with their ids.
    pub fn unit_with_ids(&self, unit: UnitId) -> impl Iterator<Item = (Id<T>, &T)> {
        (self.units.get(unit as usize).into_iter()).flat_map(move |items| {
            (items.iter().enumerate())
                .filter_map(move |(i, item)| Some((Id::in_unit(unit, i), item.as_ref()?)))
        })
    }

    /// Unit `unit`'s items, by index: `None` where one was removed.
    pub fn items_of(&self, unit: UnitId) -> &[Option<T>] {
        self.units.get(unit as usize).map_or(&[], |items| items.as_slice())
    }

    /// One with each unit's items as [`Arena::items_of`] gives them.
    pub fn from_slots(units: Vec<Vec<Option<T>>>) -> Self {
        let live = units.iter().flatten().flatten().count();
        Self { units: units.into_iter().map(Arc::new).collect(), live }
    }

    /// The unit being compiled's items.
    pub fn own_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.own().iter_mut().flatten()
    }

    /// The unit being compiled's items with their ids.
    pub fn own_with_ids(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        self.unit_with_ids(self.unit())
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// How many units it has room for.
    pub fn units(&self) -> usize {
        self.units.len()
    }

    // Counting removed items: the length for a `Vec` of the last unit's, indexed by id.
    pub fn slots(&self) -> usize {
        self.slots_of(self.unit())
    }

    // Counting removed items: the length for a `Vec` of unit `unit`'s, indexed by id.
    pub fn slots_of(&self, unit: UnitId) -> usize {
        self.units.get(unit as usize).map_or(0, |items| items.len())
    }
}

impl<T> Index<Id<T>> for Arena<T> {
    type Output = T;

    fn index(&self, id: Id<T>) -> &T {
        self.get(id).expect("no item with this id")
    }
}

impl<T> IndexMut<Id<T>> for Arena<T> {
    fn index_mut(&mut self, id: Id<T>) -> &mut T {
        self.get_mut(id).expect("no item with this id")
    }
}

impl<T: Clone> IntoIterator for Arena<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        let all: Vec<T> = (self.units.into_iter())
            .flat_map(|unit| Arc::unwrap_or_clone(unit).into_iter().flatten())
            .collect();
        all.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a Arena<T> {
    type Item = &'a T;
    type IntoIter = Box<dyn Iterator<Item = &'a T> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

impl<'a, T> IntoIterator for &'a mut Arena<T> {
    type Item = &'a mut T;
    type IntoIter = std::iter::Flatten<std::slice::IterMut<'a, Option<T>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.own().iter_mut().flatten()
    }
}

/// The earlier units' parts are shared with the clone; the last unit's is copied, so either
/// can go on changing its own.
impl<T: Clone> Clone for Arena<T> {
    fn clone(&self) -> Self {
        let mut units = self.units.clone();
        if let Some(last) = units.last_mut() {
            *last = Arc::new(last.as_ref().clone());
        }
        Self {
            units,
            live: self.live,
        }
    }
}

impl<T: Clone + Send + Sync> Arena<T> {
    /// A clone, made on several threads: of one with much in its last unit.
    pub fn clone_at_once(&self) -> Self {
        const SOME: usize = 256;
        let mut units = self.units.clone();
        if let Some(last) = units.last_mut() {
            let some: Vec<&[Option<T>]> = last.chunks(SOME).collect();
            *last = Arc::new(crate::parallel::map(&some, |some| some.to_vec()).into_iter().flatten().collect());
        }
        Self { units, live: self.live }
    }
}

/// A value for each id of an arena's, kept unit by unit as the arena is: what a pass works
/// out about a unit's items, `None` until it has.
#[derive(serde::Serialize)]
pub struct PerId<K, V> {
    units: Vec<Arc<Vec<V>>>,
    _marker: PhantomData<K>,
}

impl<K, V> Default for PerId<K, V> {
    fn default() -> Self {
        Self {
            units: Vec::new(),
            _marker: PhantomData,
        }
    }
}

/// Every unit's values are shared with the clone, and copied when either changes them.
impl<K, V> Clone for PerId<K, V> {
    fn clone(&self) -> Self {
        Self {
            units: self.units.clone(),
            _marker: PhantomData,
        }
    }
}

impl<K, V: Clone + Default> PerId<K, V> {
    /// Room for unit `unit`'s `len` ids, which values are set for from now on: the units
    /// before it, read only, and room for them if they have none yet.
    pub fn grow(&mut self, unit: UnitId, len: usize) {
        while self.units.len() <= unit as usize {
            self.units.push(Arc::new(Vec::new()));
        }
        let own = Arc::make_mut(&mut self.units[unit as usize]);
        if own.len() < len {
            own.resize(len, V::default());
        }
    }

    pub fn get(&self, id: Id<K>) -> Option<&V> {
        self.units.get(id.unit as usize)?.get(id.index())
    }

    /// The value for `id`: a unit's values shared with what was compiled before are copied
    /// first, so what's worked out now doesn't change theirs.
    pub fn get_mut(&mut self, id: Id<K>) -> &mut V {
        while self.units.len() <= id.unit as usize {
            self.units.push(Arc::new(Vec::new()));
        }
        let own = Arc::make_mut(&mut self.units[id.unit as usize]);
        if own.len() <= id.index() {
            own.resize(id.index() + 1, V::default());
        }
        &mut own[id.index()]
    }

    /// Leaves no room for the units with no value but the default.
    pub fn drop_unset(&mut self)
    where
        V: PartialEq,
    {
        for unit in &mut self.units {
            if unit.iter().all(|value| *value == V::default()) {
                *unit = Arc::default();
            }
        }
    }

    /// Unit `unit`'s values, by index.
    pub fn unit(&self, unit: UnitId) -> &[V] {
        self.units.get(unit as usize).map_or(&[], |values| values.as_slice())
    }

    /// Every value with its id, the earliest unit's first.
    pub fn iter(&self) -> impl Iterator<Item = (Id<K>, &V)> {
        (self.units.iter().enumerate()).flat_map(|(u, values)| {
            (values.iter().enumerate()).map(move |(i, v)| (Id::in_unit(u as UnitId, i), v))
        })
    }

    /// Each value made another, given its id, in the order of the ids.
    pub fn map_with_ids<W: Clone + Default>(self, mut f: impl FnMut(Id<K>, V) -> W) -> PerId<K, W> {
        PerId {
            units: (self.units.into_iter().enumerate())
                .map(|(unit, values)| {
                    let values = Arc::unwrap_or_clone(values).into_iter().enumerate();
                    Arc::new(values.map(|(i, v)| f(Id::in_unit(unit as UnitId, i), v)).collect())
                })
                .collect(),
            _marker: PhantomData,
        }
    }

    pub fn map<W: Clone + Default>(self, mut f: impl FnMut(V) -> W) -> PerId<K, W> {
        PerId {
            units: (self.units.into_iter())
                .map(|values| Arc::new(Arc::unwrap_or_clone(values).into_iter().map(&mut f).collect()))
                .collect(),
            _marker: PhantomData,
        }
    }
}

impl<K, V: Clone + Default> Index<Id<K>> for PerId<K, V> {
    type Output = V;

    fn index(&self, id: Id<K>) -> &V {
        self.get(id).expect("no value for this id")
    }
}

/// The first item of unit 0: what a table of ids is filled with before it's set. A type
/// table's is its error type.
impl<T> Default for Id<T> {
    fn default() -> Self {
        Id::new(0)
    }
}

impl<K, V: Clone + Default> IndexMut<Id<K>> for PerId<K, V> {
    fn index_mut(&mut self, id: Id<K>) -> &mut V {
        self.get_mut(id)
    }
}

impl<T> Arena<T> {
    /// The id the next item added will have.
    pub fn next_id(&self) -> Id<T> {
        Id::in_unit(self.unit(), self.slots())
    }
}

impl<T: Clone> Arena<T> {
    /// The item for `id`, even an earlier unit's: a unit shared with what was compiled before
    /// is copied first, so the change is this arena's alone.
    pub fn copied_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        let unit = self.units.get_mut(id.unit as usize)?;
        Arc::make_mut(unit).get_mut(id.index())?.as_mut()
    }
}

impl<T: Clone> crate::units::Units for Arena<T> {
    /// Only unit `unit`'s items, where they are; the other units' parts empty.
    fn part(&self, unit: UnitId) -> Self {
        let mut units: Vec<Arc<Vec<Option<T>>>> =
            (0..=unit).map(|_| Arc::new(Vec::new())).collect();
        let own = self.units.get(unit as usize).cloned().unwrap_or_default();
        let live = own.iter().flatten().count();
        units[unit as usize] = own;
        Self { units, live }
    }

    /// Each unit `other` has items of, as `other` has them.
    fn absorb(&mut self, other: Self) {
        for (u, items) in other.units.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            while self.units.len() <= u {
                self.units.push(Arc::new(Vec::new()));
            }
            let before = self.units[u].iter().flatten().count();
            self.live = self.live - before + items.iter().flatten().count();
            self.units[u] = items;
        }
    }
}

impl<K, V: Clone> crate::units::Units for PerId<K, V> {
    fn part(&self, unit: UnitId) -> Self {
        let mut units: Vec<Arc<Vec<V>>> = (0..=unit).map(|_| Arc::new(Vec::new())).collect();
        units[unit as usize] = self.units.get(unit as usize).cloned().unwrap_or_default();
        Self {
            units,
            _marker: PhantomData,
        }
    }

    fn absorb(&mut self, other: Self) {
        for (u, values) in other.units.into_iter().enumerate() {
            if values.is_empty() {
                continue;
            }
            while self.units.len() <= u {
                self.units.push(Arc::new(Vec::new()));
            }
            self.units[u] = values;
        }
    }
}

/// Each unit's part where [`renumbering`] says that unit is now.
impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for Arena<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Written<T> {
            units: Vec<Arc<Vec<Option<T>>>>,
            live: usize,
        }
        let written = Written::deserialize(deserializer)?;
        Ok(Arena {
            units: renumbering::place(written.units),
            live: written.live,
        })
    }
}

impl<'de, K, V: serde::Deserialize<'de>> serde::Deserialize<'de> for PerId<K, V> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Written<K, V> {
            units: Vec<Arc<Vec<V>>>,
            _marker: PhantomData<K>,
        }
        let written = Written::<K, V>::deserialize(deserializer)?;
        Ok(PerId {
            units: renumbering::place(written.units),
            _marker: PhantomData,
        })
    }
}
