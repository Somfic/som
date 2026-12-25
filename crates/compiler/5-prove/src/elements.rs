//! `each .places` in a `@contract`: what's known of every element of a list at once, kept
//! as facts about a place of its own, `places.[]`. Reading `places[i]` knows what they say;
//! writing a value there loosens them to hold of it too; changing the list any other way
//! forgets them, but for a method marked `@unchanged each`, which only adds what it's given.

use som_ast::{EffectChange, Expr, Func, Id};
use som_typeck::Ty;

use crate::facts::{Cond, Term};
use crate::{Place, Prover};

/// The name of the place that stands for any one element: `places.[]`. No field is named it.
const ELEMENTS: &str = "[]";

impl Place {
    /// The place standing for any one of this one's elements.
    pub(crate) fn elements(&self) -> Option<Place> {
        match self {
            Place::Path { root, path } => {
                let mut path = path.clone();
                path.push(ELEMENTS.into());
                Some(Place::Path { root: *root, path })
            }
            Place::Len(_) | Place::Quotient(..) | Place::Product(..) | Place::Sum(..) => None,
        }
    }

    /// The list this is an element of, or inside one of: `xs` of `xs.[]` or `xs.[].len`.
    fn list(&self) -> Option<Place> {
        let Place::Path { root, path } = self else {
            return None;
        };
        let at = path.iter().position(|p| &**p == ELEMENTS)?;
        Some(Place::Path {
            root: *root,
            path: path[..at].to_vec(),
        })
    }
}

impl Prover<'_> {
    /// The elements place `expr` is among, and whether it's one of them as a whole: `xs[i]`
    /// is one of `xs.[]`; `xs[i].len` and `xs[i][j]` are inside one.
    pub(crate) fn elements_of(&self, expr: Id<Expr>) -> Option<(Place, bool)> {
        match &self.ast.exprs[expr] {
            // `pair[0]` is a field of the tuple, not one of several alike.
            Expr::Index { object, .. } if self.tuple_part(expr).is_some() => {
                Some((self.elements_of(*object)?.0, false))
            }
            Expr::Index { object, .. } => match self.place_of(*object) {
                Some(list) => Some((list.elements()?, true)),
                None => Some((self.elements_of(*object)?.0, false)),
            },
            Expr::Field { object, .. } | Expr::Deref(object) => {
                Some((self.elements_of(*object)?.0, false))
            }
            _ => None,
        }
    }

    /// `let p = xs[i]`: what's known of every element of `xs` is known of `p`.
    pub(crate) fn learn_element(&mut self, local: Place, value: Id<Expr>) {
        if let Some((elements, true)) = self.elements_of(value) {
            self.facts.copy(&elements, &local);
        }
    }

    /// `target = value`, or with no `value`, `target` lent as `&mut` or changed by a method:
    /// what's known of the elements it's among is loosened to hold of `value`, or forgotten.
    pub(crate) fn element_written(&mut self, target: Id<Expr>, value: Option<Id<Expr>>) {
        let Some((elements, whole)) = self.elements_of(target) else {
            return;
        };
        match value {
            Some(value) if whole => self.element_added(&elements, value),
            _ => self.facts.forget(|p| p.within(&elements)),
        }
    }

    /// `value` is now one of `elements`. `none` is no number: nothing's said of it.
    fn element_added(&mut self, elements: &Place, value: Id<Expr>) {
        if matches!(self.ast.exprs[value], Expr::None) {
            return;
        }
        // Facts of what's inside each, `xs.[].len`, aren't loosened: forgotten.
        self.facts.forget(|p| p.within(elements) && p != elements);
        let known = match self.is_integer(value) {
            true => self.known_value(value),
            false => None,
        };
        match known {
            Some(known) => self.facts.widen(elements, &known),
            None => self.facts.forget(|p| p == elements),
        }
    }

    /// After `receiver.method(args)` taking `&mut self`, for what's known of the elements of
    /// `receiver`: kept by a method marked `@unchanged each`, loosened by what it's given of
    /// their type; forgotten by any other.
    pub(crate) fn call_changes_elements(
        &mut self,
        func: Id<Func>,
        receiver: Id<Expr>,
        args: &[Id<Expr>],
    ) {
        let Some(elements) = self.place_of(receiver).and_then(|p| p.elements()) else {
            // `xs[i].push(v)`: one of `xs`'s elements changed.
            self.element_written(receiver, None);
            return;
        };
        let (owner, effects) = self.effects_of(func);
        if !effects.iter().any(|e| e.change == EffectChange::Elements) {
            self.facts.forget(|p| p.within(&elements));
            return;
        }
        // What's given for a parameter of a generic type, `value: T`: maybe added.
        let params = self.names.params(owner).to_vec();
        for (&param, &arg) in params.iter().skip(1).zip(args) {
            let mut ty = self.typed.local(param);
            if let Ty::Optional(inner) = *self.typed.ty(ty) {
                ty = inner;
            }
            if matches!(self.typed.ty(ty), Ty::Param(_)) {
                self.element_added(&elements, arg);
            }
        }
    }

    /// The elements of `receiver`, `receiver.[]`, if method `func` is marked `@unchanged each`:
    /// what's known of them, and inside them, it keeps through what it changes otherwise.
    pub(crate) fn kept_elements(&self, func: Id<Func>, receiver: Id<Expr>) -> Option<Place> {
        let (_, effects) = self.effects_of(func);
        if !effects.iter().any(|e| e.change == EffectChange::Elements) {
            return None;
        }
        self.place_of(receiver)?.elements()
    }

    /// The elements places a change of `expr`, as a loop's body makes it, may change:
    /// `xs.[]` for `xs[i] = v`, `xs.push(v)` and `xs[i].push(v)`.
    pub(crate) fn elements_changed(&self, expr: Id<Expr>, changed: &mut Vec<Place>) {
        for lent in self.lent_on(expr) {
            changed.extend(self.place_of(lent).and_then(|p| p.elements()));
            changed.extend(self.elements_of(lent).map(|(elements, _)| elements));
        }
        let target = match &self.ast.exprs[expr] {
            Expr::Assign { target, .. } => *target,
            Expr::Borrow {
                mutable: true,
                expr,
            } => *expr,
            Expr::MethodCall { receiver, .. }
                if self.method(expr).is_some_and(|f| self.takes_mut_self(f)) =>
            {
                if let Some(elements) = self.place_of(*receiver).and_then(|p| p.elements()) {
                    changed.push(elements);
                }
                *receiver
            }
            _ => return,
        };
        if let Some((elements, _)) = self.elements_of(target) {
            changed.push(elements);
        }
    }

    /// `cond`, but what it says of the elements of a list known to be empty, which holds of
    /// every one of none of them: `each .places < .len` of a `List::empty()`.
    pub(crate) fn without_empty(&self, cond: Cond<Place>) -> Cond<Place> {
        let empty = |t: &Term<Place>| match t {
            Term::Place(p) => p.list().is_some_and(|list| self.known_empty(&list)),
            Term::Zero => false,
        };
        match cond {
            Cond::All(all) => Cond::All(all.into_iter().map(|c| self.without_empty(c)).collect()),
            Cond::Any(any) => Cond::Any(any.into_iter().map(|c| self.without_empty(c)).collect()),
            Cond::Le(ref a, ref b, _) | Cond::Ne(ref a, ref b, _) if empty(a) || empty(b) => {
                Cond::always()
            }
            cond => cond,
        }
    }

    /// Whether `list.len` is known to be 0.
    fn known_empty(&self, list: &Place) -> bool {
        let Place::Path { root, path } = list else {
            return false;
        };
        let mut path = path.clone();
        path.push(som_lang::LEN.into());
        let len = Place::Path { root: *root, path };
        self.facts.holds(&Cond::Le(Term::Place(len), Term::Zero, 0))
    }
}
