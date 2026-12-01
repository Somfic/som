use crate::{BinOp, Id, Ident, Path};

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum TypeExpr {
    Unit,
    Primitive(Primitive),
    Named {
        path: Path,
        args: Vec<Id<TypeExpr>>,
    },
    Pointer,
    /// `*T`: unchecked; what `List` is built on.
    PointerTo(Id<TypeExpr>),
    Reference {
        mutable: bool,
        lifetime: Option<Ident>,
        to: Id<TypeExpr>,
    },
    Optional(Id<TypeExpr>),
    /// `T!`: a `T`, or why there isn't one. `errors` are the types it says it fails with,
    /// `T!ParseError` or `T!(IoError, ParseError)`; left out, `T!`, they're worked out from
    /// what the function's body fails with. `!` alone is `()!`.
    Failable {
        ok: Id<TypeExpr>,
        errors: Option<Vec<Id<TypeExpr>>>,
    },
    /// `dyn Display`: a value of any type implementing the trait, which one known only as the
    /// program runs. It owns the value, on the heap, with that type's methods for the trait.
    Dyn {
        path: Path,
        args: Vec<Id<TypeExpr>>,
    },
    /// `#T`: the standard library's `Rc<T>`.
    Shared(Id<TypeExpr>),
    Array {
        element: Id<TypeExpr>,
        len: Id<TypeExpr>,
    },
    /// `64` in `Buffer<64>` or `[u8; 64]`.
    Int(u128),
    /// `true` in `Socket<true>`.
    Bool(bool),
    /// `A + B` in `[T; A + B]`. `op` is `+` or `*`.
    Binary {
        op: BinOp,
        lhs: Id<TypeExpr>,
        rhs: Id<TypeExpr>,
    },
    /// `SIZE.width` in `[false; SIZE.width * SIZE.height]`: a field of a constant, `object`
    /// a `Named` naming it.
    ConstField {
        object: Id<TypeExpr>,
        field: Ident,
    },
    /// `@channels(A)` in `Vector<@channels(A), f32>`: a function called while compiling,
    /// with values written as a type argument's are. What it gives is the value.
    Call {
        callee: Path,
        args: Vec<Id<TypeExpr>>,
    },
    /// `&[T]` or `&mut [T]`.
    Slice {
        element: Id<TypeExpr>,
        mutable: bool,
    },
    /// `[T]`, only what an `impl` is for: `impl Index<usize> for [T]`, whose `&self` is the
    /// slice.
    Elements(Id<TypeExpr>),
    /// `(A, B)` or `(w: A, h: B)`: the standard library's `Tuple2`, and so on.
    Tuple {
        elements: Vec<Id<TypeExpr>>,
        names: TupleNames,
    },
    /// Whatever the value given makes it: what `let (a, b) = pair;` says of each of `pair`'s
    /// values. Never written.
    Infer,
    Fn {
        params: Vec<Id<TypeExpr>>,
        returns: Option<Id<TypeExpr>>,
    },
}

pub use som_lang::{FloatTy, IntTy, Primitive};

/// What a tuple type says of its values' names.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum TupleNames {
    /// `(A, B)`.
    None,
    /// `(w: A, h: B)`.
    Named(Vec<crate::Ident>),
    /// Whatever the value given has: what `let (a, b) = size;` says of `size`. Never written.
    Any,
}
