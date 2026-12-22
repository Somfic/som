//! The traits a type has by what's in it, which the compiler says. `Parallel`: what more than one
//! thread may use; a type holding a raw pointer says it itself, with an `impl`. `Owned`: what holds
//! no reference, so may outlive the function it's made in.

use som_lang::LangTrait;
use som_resolve::DefId;
use std::borrow::Cow;
use std::collections::HashSet;

use crate::impls::{Impls, field_has_trait, match_type, resolve_assoc, substitute};
use crate::ty::{Ty, TypeId, TypeTable};

/// What keeps a type from having the trait.
pub(crate) struct Obstacle {
    /// The fields to it, the outermost first, each with the type it's a field of: none if it's
    /// the type itself.
    pub path: Vec<(DefId, String)>,
    /// Its type, in the table that was searched.
    pub ty: TypeId,
    pub why: Why,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It's a raw pointer, or holds one and doesn't say it's `Parallel`.
    RawPointer,
    /// An `Rc`, whose count is for one thread.
    Rc,
    /// An `any`, which may hold what isn't.
    Any,
    /// A type parameter not required to be.
    Unbounded,
    /// It's a reference, which isn't `Owned`.
    Reference,
    /// A closure, which lends what it captures.
    Lent,
    /// What's in it isn't known here.
    Unknown,
}

/// An [`Obstacle`] as it's reported.
#[derive(Clone, Debug, PartialEq)]
pub struct Unfit {
    /// `ground.kids`: empty if it's the type itself, or in one that isn't the program's.
    pub path: String,
    /// It's somewhere inside what's at `path`, as an `Rc` in a `List` is.
    pub within: bool,
    pub held: String,
    pub why: Why,
}

/// What a closure captures, each named, in terms of the type parameters of the function it's
/// written in.
pub(crate) struct Captured {
    pub params: Vec<DefId>,
    pub values: Vec<(String, TypeId)>,
}

pub(crate) struct Search<'a> {
    impls: &'a Impls,
    trait_: DefId,
    captured: &'a dyn Fn(DefId) -> Option<Captured>,
    /// Copied only if a type has to be made that isn't in it yet.
    pub table: Cow<'a, TypeTable>,
    resolve: &'a dyn Fn(TypeId) -> TypeId,
    /// A type inside itself, `struct Node { next: List<Node> }`, is what the rest of it is.
    seen: HashSet<TypeId>,
}

/// A type that grows inside itself, `struct A<T> { next: List<A<List<T>>> }`, has no end. No
/// program can be made of one, so how deep it's followed only has to be more than any is.
const DEEPEST: usize = 200;

impl<'a> Search<'a> {
    pub fn new(
        impls: &'a Impls,
        table: &'a TypeTable,
        trait_: DefId,
        captured: &'a dyn Fn(DefId) -> Option<Captured>,
        resolve: &'a dyn Fn(TypeId) -> TypeId,
    ) -> Self {
        Search {
            impls,
            trait_,
            captured,
            table: Cow::Borrowed(table),
            resolve,
            seen: HashSet::new(),
        }
    }

    pub fn obstacle(&mut self, ty: TypeId) -> Option<Obstacle> {
        self.obstacle_within(ty, 0)
    }

    fn obstacle_within(&mut self, ty: TypeId, depth: usize) -> Option<Obstacle> {
        // One made here isn't a variable, and isn't in the table `resolve` reads.
        let ty = match self.table.get(ty) {
            Ty::Var(_) => (self.resolve)(ty),
            _ => ty,
        };
        let stop = |why| {
            Some(Obstacle {
                path: Vec::new(),
                ty,
                why,
            })
        };
        if depth > DEEPEST {
            return stop(Why::Unknown);
        }
        match self.table.get(ty).clone() {
            Ty::Unit
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Int(_)
            | Ty::Float(_)
            | Ty::Value(_)
            | Ty::Fn { .. }
            | Ty::FnItem(..)
            | Ty::Error => None,
            Ty::Ref { .. } | Ty::Slice(_) if self.owned() => stop(Why::Reference),
            Ty::Ref { to, .. } | Ty::Slice(to) | Ty::Optional(to) => {
                self.obstacle_within(to, depth + 1)
            }
            Ty::Array { element, .. } => self.obstacle_within(element, depth + 1),
            Ty::Param(def) => {
                let bounds = self.impls.param_bounds.get(&def);
                match bounds.is_some_and(|b| b.contains(&self.trait_)) {
                    true => None,
                    false => stop(Why::Unbounded),
                }
            }
            Ty::Struct(def, args) => {
                if !self.seen.insert(ty) {
                    return None;
                }
                if let Some(asked) = self.said_of(ty) {
                    return asked.into_iter().find_map(|arg| {
                        let mut found = self.obstacle_within(arg, depth + 1)?;
                        found.path.insert(0, (def, String::new()));
                        Some(found)
                    });
                }
                let impls = self.impls;
                if let Some((params, inner)) = impls.made_like.get(&def) {
                    let inner = self.given(*inner, params, &args);
                    return self.obstacle_within(inner, depth + 1);
                }
                let Some(fields) = impls.fields.get(&def) else {
                    return stop(Why::Unknown);
                };
                for (&field, name) in fields.types.iter().zip(&fields.names) {
                    let field = self.given(field, &fields.params, &args);
                    let pointer =
                        matches!(self.table.get(field), Ty::Ptr(_) | Ty::Pointer | Ty::CStr);
                    if pointer && !self.owned() {
                        return stop(Why::RawPointer);
                    }
                    if let Some(mut found) = self.obstacle_within(field, depth + 1) {
                        found.path.insert(0, (def, name.clone()));
                        return Some(found);
                    }
                }
                None
            }
            Ty::Closure(def, args) => {
                let Some(captured) = (self.captured)(def) else {
                    return stop(Why::Unknown);
                };
                if self.owned() {
                    let (name, value) = captured.values.into_iter().next()?;
                    let mut found = stop(Why::Lent)?;
                    found.ty = self.given(value, &captured.params, &args);
                    found.path.insert(0, (def, name));
                    return Some(found);
                }
                captured.values.into_iter().find_map(|(name, value)| {
                    let value = self.given(value, &captured.params, &args);
                    let mut found = self.obstacle_within(value, depth + 1)?;
                    found.path.insert(0, (def, name));
                    Some(found)
                })
            }
            Ty::Assoc { .. } => {
                let found = resolve_assoc(self.table.to_mut(), self.impls, ty, false);
                match found == ty {
                    true => stop(Why::Unknown),
                    false => self.obstacle_within(found, depth + 1),
                }
            }
            // What it points to is the type's own to look after: `List<&i32>` holds references.
            Ty::Ptr(to) if self.owned() => self.obstacle_within(to, depth + 1),
            Ty::Pointer | Ty::CStr if self.owned() => None,
            Ty::Ptr(_) | Ty::Pointer | Ty::CStr => stop(Why::RawPointer),
            Ty::Any(..) => stop(Why::Any),
            Ty::Add(..) | Ty::Mul(..) | Ty::Call(..) | Ty::Var(_) => stop(Why::Unknown),
        }
    }

    fn owned(&self) -> bool {
        self.impls.lang.get(&self.trait_) == Some(&LangTrait::Owned)
    }

    fn given(&mut self, ty: TypeId, params: &[DefId], args: &[TypeId]) -> TypeId {
        if params.is_empty() {
            return ty;
        }
        let given: Vec<(DefId, TypeId)> =
            params.iter().copied().zip(args.iter().copied()).collect();
        substitute(self.table.to_mut(), ty, &given)
    }

    /// If an `impl` written for it says `ty` has the trait, the types that have to be for it:
    /// `T` of `impl<T: Parallel> Parallel for Alloc<T>`. A blanket one says nothing: it would
    /// speak for types nobody looked at.
    fn said_of(&self, ty: TypeId) -> Option<Vec<TypeId>> {
        let resolve = |ty: TypeId| match self.table.get(ty) {
            Ty::Var(_) => (self.resolve)(ty),
            _ => ty,
        };
        let written = (self.impls.iter())
            .filter(|info| info.trait_ == Some(self.trait_) && info.blanket.is_none());
        written.into_iter().find_map(|info| {
            let mut bound = vec![None; info.params.len()];
            if !match_type(
                &self.table,
                info.target?,
                ty,
                &info.params,
                &mut bound,
                &resolve,
            ) {
                return None;
            }
            let mut asked = Vec::new();
            for (traits, given) in info.bounds.iter().zip(bound) {
                let Some(given) = given else { continue };
                for (trait_, _) in traits {
                    if *trait_ == self.trait_ {
                        asked.push(given);
                    } else if !field_has_trait(self.impls, &self.table, *trait_, given) {
                        return None;
                    }
                }
            }
            Some(asked)
        })
    }
}

/// Whether `ty` has `trait_`, one of those it has by what's in it, for a bound of an `impl`.
pub(crate) fn has_by_contents(
    impls: &Impls,
    table: &TypeTable,
    trait_: DefId,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> bool {
    Search::new(impls, table, trait_, &|_| None, resolve)
        .obstacle(resolve(ty))
        .is_none()
}
