//! Which of its `self`'s fields a method taking `&mut self` may change, so a call to it
//! forgets only what's known of those: `gpu.send()` changing `gpu.ring_used` leaves
//! `gpu.loaded` as it was.

use std::rc::Rc;

use som_ast::{Expr, Func, Id};
use som_resolve::DefId;

use crate::{Place, Prover};

/// What `self` place an expression is in: `self` as a whole, a field of it, however deep
/// (`self.a.b[i]` is in `a`), or neither.
enum Root {
    Whole,
    Field(Box<str>),
    Other,
}

impl Prover<'_> {
    /// The first-level fields of its `self` method `func` may change, or `None` if it may
    /// change any: it has no body to read, gives `self` away whole, or calls itself.
    pub(crate) fn writes(&self, func: Id<Func>) -> Option<Rc<[Box<str>]>> {
        if let Some(known) = self.writes.borrow().get(&func) {
            return known.clone();
        }
        // Being worked out: a call back into it could change anything.
        self.writes.borrow_mut().insert(func, None);
        let found = self.find_writes(func).map(|mut fields| {
            fields.sort();
            fields.dedup();
            Rc::from(fields)
        });
        self.writes.borrow_mut().insert(func, found.clone());
        found
    }

    fn find_writes(&self, func: Id<Func>) -> Option<Vec<Box<str>>> {
        let body = self.ast.funcs[func].body?;
        let this = *self.names.params(func).first()?;
        let mut fields = Vec::new();
        self.writes_in(body, false, this, &mut fields)?;
        Some(fields)
    }

    /// Adds the fields of `this` that `expr`, or anything in it, may change; `None` if it may
    /// change all of it. `this` alone is only read where `whole_ok`: as what a field, index,
    /// method or `*` is of.
    fn writes_in(
        &self,
        expr: Id<Expr>,
        whole_ok: bool,
        this: DefId,
        fields: &mut Vec<Box<str>>,
    ) -> Option<()> {
        let add = |root: Root, fields: &mut Vec<Box<str>>| match root {
            Root::Whole => None,
            Root::Field(f) => {
                fields.push(f);
                Some(())
            }
            Root::Other => Some(()),
        };
        for lent in self.lent_on(expr) {
            add(self.root(lent, this), fields)?;
        }
        let mut whole_ok_for: Option<Id<Expr>> = None;
        match &self.ast.exprs[expr] {
            Expr::Var(_) if self.names.expr(expr) == Some(this) && !whole_ok => return None,
            Expr::Assign { target, .. } => add(self.root(*target, this), fields)?,
            Expr::Borrow {
                mutable: true,
                expr: inner,
            } => add(self.root(*inner, this), fields)?,
            Expr::MethodCall { receiver, .. } => {
                whole_ok_for = Some(*receiver);
                let root = self.root(*receiver, this);
                match self.method(expr) {
                    Some(callee) if !self.takes_mut_self(callee) => {}
                    Some(callee) => match root {
                        Root::Whole => fields.extend(self.writes(callee)?.iter().cloned()),
                        root => add(root, fields)?,
                    },
                    None => add(root, fields)?,
                }
            }
            Expr::Field { object, .. } | Expr::Index { object, .. } => whole_ok_for = Some(*object),
            Expr::Deref(inner) => whole_ok_for = Some(*inner),
            _ => {}
        }
        let mut all = false;
        self.each_child(expr, &mut |child| {
            if !all
                && self
                    .writes_in(child, whole_ok_for == Some(child), this, fields)
                    .is_none()
            {
                all = true;
            }
        });
        (!all).then_some(())
    }

    fn root(&self, expr: Id<Expr>, this: DefId) -> Root {
        if let Some((tuple, name)) = self.tuple_part(expr) {
            return match self.root(tuple, this) {
                Root::Whole => Root::Field(name),
                root => root,
            };
        }
        match &self.ast.exprs[expr] {
            Expr::Var(_) if self.names.expr(expr) == Some(this) => Root::Whole,
            Expr::Deref(inner) | Expr::Index { object: inner, .. } => self.root(*inner, this),
            Expr::Field { object, field } => match self.root(*object, this) {
                // A `prop mut`: the field its place is in.
                Root::Whole if let Some([som_typeck::AliasStep::Field(_, name), ..]) =
                    self.typed.alias(expr) =>
                {
                    Root::Field(name.clone())
                }
                Root::Whole => Root::Field(field.name.clone()),
                root => root,
            },
            _ => Root::Other,
        }
    }

    /// The places a call to `&mut self` method `func` on `receiver` may change: the fields
    /// of it the method changes, or all of it.
    pub(crate) fn changed_by_call(&self, func: Id<Func>, receiver: Id<Expr>) -> Vec<Place> {
        let Some(place) = self.place_of(receiver) else {
            // Inside a `prop mut`'s place, `v.x.push(…)`: all of `v`.
            return self.changed_place(receiver).into_iter().collect();
        };
        let (Some(fields), Place::Path { root, path }) = (self.writes(func), &place) else {
            return vec![place];
        };
        (fields.iter())
            .map(|f| {
                let mut path = path.clone();
                path.push(f.clone());
                Place::Path { root: *root, path }
            })
            .collect()
    }
}
