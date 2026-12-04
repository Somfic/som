use std::ops::Index;

use som_base::{Arena, Id, Span, UnitId};

/// A kind of node, unit by unit as an [`Arena`] keeps them, each with where it's written.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Nodes<T> {
    nodes: Arena<T>,
    spans: Arena<Span>,
}

impl<T> Default for Nodes<T> {
    fn default() -> Self {
        Self {
            nodes: Arena::new(),
            spans: Arena::new(),
        }
    }
}

impl<T> Nodes<T> {
    pub fn alloc(&mut self, node: T, span: Span) -> Id<T> {
        self.spans.alloc(span);
        self.nodes.alloc(node)
    }

    pub fn span(&self, id: Id<T>) -> &Span {
        &self.spans[Id::in_unit(id.unit(), id.index())]
    }

    pub fn replace(&mut self, id: Id<T>, node: T, span: Span) {
        self.nodes[id] = node;
        self.spans[Id::in_unit(id.unit(), id.index())] = span;
    }

    pub fn get_mut(&mut self, id: Id<T>) -> &mut T {
        &mut self.nodes[id]
    }

    /// Every unit's, the earliest unit's first.
    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        self.nodes.iter_with_ids()
    }

    /// Unit `unit`'s own.
    pub fn of_unit(&self, unit: UnitId) -> impl Iterator<Item = (Id<T>, &T)> {
        self.nodes.unit_with_ids(unit)
    }

    /// Adds unit `unit`, which nodes are added to from now on.
    pub fn start_unit(&mut self, unit: UnitId) {
        self.nodes.start_unit(unit);
        self.spans.start_unit(unit);
    }

    /// How many unit `unit` has: the length of a table of its, indexed by id.
    pub fn slots(&self, unit: UnitId) -> usize {
        self.nodes.slots_of(unit)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

impl<T> Index<Id<T>> for Nodes<T> {
    type Output = T;

    fn index(&self, id: Id<T>) -> &T {
        &self.nodes[id]
    }
}

impl<T: Clone> Nodes<T> {
    /// The node for `id`, even an earlier unit's: copied first if it's shared with what was
    /// compiled before.
    pub fn copied_mut(&mut self, id: Id<T>) -> &mut T {
        self.nodes.copied_mut(id).expect("a node")
    }
}

impl<T: Clone> som_base::units::Units for Nodes<T> {
    fn part(&self, unit: UnitId) -> Self {
        Self {
            nodes: self.nodes.part(unit),
            spans: self.spans.part(unit),
        }
    }

    fn absorb(&mut self, other: Self) {
        self.nodes.absorb(other.nodes);
        self.spans.absorb(other.spans);
    }
}
