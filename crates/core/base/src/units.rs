//! What of a session is each unit's: a unit is checked with the units it uses taken in, and
//! saved as only its own part ([`Units::part`]), which a session using it takes in
//! ([`Units::absorb`]) as it is, whatever else that session has.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;

pub use som_units_derive::Units;

use crate::{Id, UnitId};

/// A session's data, unit by unit.
pub trait Units: Sized {
    /// What of it is unit `unit`'s.
    fn part(&self, unit: UnitId) -> Self;
    /// Takes in `other`, another unit's part.
    fn absorb(&mut self, other: Self);
}

/// Which unit's something is.
pub trait InUnit {
    fn in_unit(&self) -> UnitId;
}

impl<T> InUnit for Id<T> {
    fn in_unit(&self) -> UnitId {
        self.unit()
    }
}

/// A pair is its first's: `(type, method name)`, `(parameter, trait)`.
impl<A: InUnit, B> InUnit for (A, B) {
    fn in_unit(&self) -> UnitId {
        self.0.in_unit()
    }
}

impl<K: InUnit + Eq + Hash + Clone, V: Clone> Units for HashMap<K, V> {
    fn part(&self, unit: UnitId) -> Self {
        (self.iter())
            .filter(|(k, _)| k.in_unit() == unit)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn absorb(&mut self, other: Self) {
        self.extend(other);
    }
}

impl<K: InUnit + Ord + Clone, V: Clone> Units for BTreeMap<K, V> {
    fn part(&self, unit: UnitId) -> Self {
        (self.iter())
            .filter(|(k, _)| k.in_unit() == unit)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn absorb(&mut self, other: Self) {
        self.extend(other);
    }
}

impl<K: InUnit + Eq + Hash + Clone> Units for HashSet<K> {
    fn part(&self, unit: UnitId) -> Self {
        self.iter().filter(|k| k.in_unit() == unit).cloned().collect()
    }

    fn absorb(&mut self, other: Self) {
        self.extend(other);
    }
}

impl<T: InUnit + Clone> Units for Vec<T> {
    fn part(&self, unit: UnitId) -> Self {
        self.iter().filter(|t| t.in_unit() == unit).cloned().collect()
    }

    fn absorb(&mut self, other: Self) {
        self.extend(other);
    }
}

/// The entries of `map` whose value is unit `unit`'s.
pub fn part_by_value<K: Eq + Hash + Clone, V: InUnit + Clone>(
    map: &HashMap<K, V>,
    unit: UnitId,
) -> HashMap<K, V> {
    (map.iter())
        .filter(|(_, v)| v.in_unit() == unit)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// A list units add to, each element its own unit's.
pub trait UnitList: Clone {
    /// Its elements of unit `unit`'s, if it has any.
    fn part(&self, unit: UnitId) -> Option<Self>;
    /// `other`'s elements after its own.
    fn append(&mut self, other: Self);
}

impl<T: InUnit + Clone> UnitList for Vec<T> {
    fn part(&self, unit: UnitId) -> Option<Self> {
        let part: Vec<T> = self.iter().filter(|t| t.in_unit() == unit).cloned().collect();
        (!part.is_empty()).then_some(part)
    }

    fn append(&mut self, other: Self) {
        self.extend(other);
    }
}

/// Of each list in `map`, the elements unit `unit` added.
pub fn part_elements<K: Eq + Hash + Clone, L: UnitList>(
    map: &HashMap<K, L>,
    unit: UnitId,
) -> HashMap<K, L> {
    (map.iter())
        .filter_map(|(k, list)| Some((k.clone(), list.part(unit)?)))
        .collect()
}

/// Each of `other`'s lists' elements after those `map` has of it.
pub fn absorb_elements<K: Eq + Hash, L: UnitList>(map: &mut HashMap<K, L>, other: HashMap<K, L>) {
    for (k, list) in other {
        match map.get_mut(&k) {
            Some(existing) => existing.append(list),
            None => {
                map.insert(k, list);
            }
        }
    }
}

/// Each of `other`'s entries into `all`: the same map, or one with more.
pub fn absorb_all<C: IntoIterator + Extend<C::Item>>(all: &mut C, other: C) {
    all.extend(other);
}
