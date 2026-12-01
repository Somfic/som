//! Tuples: the standard library's `Tuple2<N0, N1, A, B>` to `Tuple8`. Each `N` is the name of
//! a value, as text, or `()` for none: `(w: u32, h: u32)` is `Tuple2<"w", "h", u32, u32>`, and
//! `(u32, u32)` is `Tuple2<(), (), u32, u32>`.

use som_ast::{Expr, Id, Ident, TupleNames, TypeExpr};
use som_resolve::DefKind;

use super::Checker;
use crate::ty::{Ty, TypeId, Value};
use crate::unify::VarKind;

/// A tuple type's names and values.
pub(super) struct TupleParts {
    pub names: Vec<TypeId>,
    pub values: Vec<TypeId>,
}

impl Checker<'_> {
    /// `ty`'s names and values, if it's a tuple.
    pub(super) fn tuple_parts(&self, ty: TypeId) -> Option<TupleParts> {
        let Ty::Struct(def, args) = self.u.shallow_ty(ty) else {
            return None;
        };
        if !self.names.is_tuple(*def) {
            return None;
        }
        let (names, values) = args.split_at(args.len() / 2);
        Some(TupleParts {
            names: names.to_vec(),
            values: values.to_vec(),
        })
    }

    /// The name a tuple's value has, if it has one: `name` is one of a tuple type's `N`s.
    pub(super) fn tuple_name(&self, name: TypeId) -> Option<Box<str>> {
        match self.u.shallow_ty(name) {
            Ty::Value(Value::Text(text)) => Some(text.clone()),
            _ => None,
        }
    }

    /// What a tuple type's `N`s are, as `names` says, for `count` values.
    pub(super) fn tuple_name_types(&mut self, names: &TupleNames, count: usize) -> Vec<TypeId> {
        match names {
            TupleNames::None => vec![self.u.table.unit; count],
            TupleNames::Named(names) => (names.iter())
                .map(|name| self.u.intern(Ty::Value(Value::Text(name.name.clone()))))
                .collect(),
            TupleNames::Any => (0..count).map(|_| self.u.fresh(VarKind::Any)).collect(),
        }
    }

    /// The names of tuple `id`'s values, whose `N`s are `names`: as written, `(w: 640, h:
    /// 480)`; or, `(640, 480)`, those of the tuple it's used as, or none.
    pub(super) fn name_tuple(&mut self, id: Id<Expr>, names: &[TypeId]) {
        match self.ast.tuple_names.get(&id) {
            Some(written) => {
                for (&name, written) in names.iter().zip(written) {
                    let text = self.u.intern(Ty::Value(Value::Text(written.name.clone())));
                    let _ = self.u.unify(name, text);
                }
            }
            None => self.deferred.tuple_names.extend(names),
        }
    }

    /// `size.w`: the position of the value of tuple `parts` named `field`, if one is.
    pub(super) fn tuple_field(&self, parts: &TupleParts, field: &Ident) -> Option<usize> {
        (parts.names.iter()).position(|&name| self.tuple_name(name).as_deref() == Some(&*field.name))
    }
}

impl Checker<'_> {
    /// `SIZE.width` of `@const SIZE = (width: 64, height: 32)`, in a count: the number that
    /// field is made with, where the constant is made with them written out.
    pub(super) fn const_field_number(&mut self, object: Id<TypeExpr>, field: &Ident) -> Option<i128> {
        let def = self.names.ty(object)?;
        let DefKind::Const(c) = self.names.def(def).kind else {
            return None;
        };
        let ty = self.check_const(c);
        let made = self.ast.consts[c].value;
        let Expr::Construct { ref fields, .. } = self.ast.exprs[made] else {
            return None;
        };
        // A tuple's values are made as `0`, `1`, … whatever names its type gives them.
        let name: Box<str> = match self.tuple_parts(ty) {
            Some(parts) => self.tuple_field(&parts, field)?.to_string().into(),
            None => field.name.clone(),
        };
        let &(_, value) = fields.iter().find(|(f, _)| f.name == name)?;
        self.const_number(value)
    }
}
