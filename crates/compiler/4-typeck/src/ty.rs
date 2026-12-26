use som_ast::Primitive;
use som_base::{Arena, Id};
use som_resolve::{DefId, DefKind, Names};
use std::collections::HashMap;

use crate::unify::Unifier;

/// Interned: equal types have equal ids.
pub type TypeId = Id<Ty>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    /// Unifies with anything, so one mistake doesn't cascade into more errors.
    Error,
    Unit,
    Bool,
    Char,
    /// Text's bytes. Only ever behind a reference, which holds where they start and how many
    /// there are: som's `str` is `&` of this, like `[u8]` is of a slice.
    Str,
    /// A pointer to text ending in a zero byte, as C takes it.
    CStr,
    Int(IntTy),
    Float(FloatTy),
    /// An untyped raw pointer.
    Pointer,
    /// Nothing checks what it points to.
    Ptr(TypeId),
    /// `*[T]`: a raw pointer to a number of slots for `T`s, known at run time and held beside it.
    /// Which of them hold a value, nothing says.
    PtrSlice(TypeId),
    Ref {
        mutable: bool,
        to: TypeId,
    },
    Struct(DefId, Vec<TypeId>),
    Optional(TypeId),
    /// `[T; N]`. `len` is a [`Ty::Value`], or a value parameter or variable standing for one.
    Array {
        element: TypeId,
        len: TypeId,
    },
    /// A value standing where a type argument goes: `64` in `Buffer<64>` or `[u8; 64]`. Not
    /// the type of anything: types written with it, like `Buffer<64>` and `Buffer<65>`, differ.
    Value(Value),
    /// `A + B`, of values. Kept in a normal form (see [`TypeTable::normalize`]), so equal sums
    /// are the same type.
    Add(TypeId, TypeId),
    /// `A * B`, of values. Normalized like [`Ty::Add`].
    Mul(TypeId, TypeId),
    /// `@channels(A)`: function `def` called on values, while compiling. Once they're all
    /// known it's the value it gives (see [`TypeTable::normalize`]), or, until that's worked
    /// out, the error type.
    Call(DefId, Vec<TypeId>),
    /// Some number of `T`s, known at run time. Only ever behind a reference, which holds where
    /// they start and how many there are: som's `[T]` is `&` of this, and `[mut T]` `&mut`.
    Slice(TypeId),
    /// A type parameter, inside the generic function that declares it.
    Param(DefId),
    /// An associated type of `base`'s implementation of trait `trait_`, the `index`th it
    /// declares: `I::Item`. Worked out through the implementation once `base` is known.
    Assoc {
        base: TypeId,
        trait_: DefId,
        index: usize,
    },
    Fn {
        params: Vec<TypeId>,
        ret: TypeId,
    },
    /// A function's own type: `is_even`'s, no other's. It holds nothing, since the type says
    /// which function it is, so a call through it is a call of that function. It becomes a
    /// `Fn`, the function's address, where one is expected. With a generic function's type
    /// arguments.
    FnItem(DefId, Vec<TypeId>),
    /// An anonymous function's own type, `n => *n > limit`'s: it holds what it captures, and
    /// a call through it is a call of its body. With the type arguments of the function it's
    /// written in, whose type parameters its body can use. A struct in MIR.
    Closure(DefId, Vec<TypeId>),
    /// `any Display`: a value of any type implementing the trait, with the trait's arguments.
    /// It owns the value, on the heap, and that type's methods for the trait. A struct in
    /// MIR: where the value is, and a function for each method.
    Any(DefId, Vec<TypeId>),
    /// An inference variable. Never appears in the final `Typed` result.
    Var(u32),
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Int(u128),
    Bool(bool),
    /// `Open` in `File<Open>`: one of an enum's variants, which hold nothing, by its
    /// definition.
    Variant(DefId),
    /// `"roms/pong.ch8"` in `embed("roms/pong.ch8")`, of `fn embed(path: string) -> [u8;
    /// @file_size(path)]`: text, known while compiling.
    Text(Box<str>),
}

/// A call in a type with its arguments known, `channels(Alpha::Translucent)`: run while
/// compiling for the value it stands for. Equal calls give the same value.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeCall {
    pub func: DefId,
    pub args: Vec<Value>,
}

impl TypeCall {
    /// As it's written, without its `@`: `channels(Alpha::Translucent)`.
    pub fn text(&self, names: &Names) -> String {
        let args: Vec<String> = (self.args.iter())
            .map(|value| match value {
                Value::Variant(def) => match names.def(*def).kind {
                    som_resolve::DefKind::Variant { strukt, .. } => {
                        let enum_ = names.def(names.strukt(strukt));
                        format!("{}::{}", enum_.name, names.def(*def).name)
                    }
                    _ => names.def(*def).name.to_string(),
                },
                value => value.to_string(),
            })
            .collect();
        format!("{}({})", names.def(self.func).name, args.join(", "))
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Variant(def) => write!(f, "variant {def:?}"),
            Value::Text(text) => write!(f, "{text:?}"),
        }
    }
}

pub use som_ast::{FloatTy, IntTy};

impl Ty {
    /// A struct's fields aren't children: a struct is a name, and its fields belong to its
    /// definition. With `map_children`, the one place that knows how types nest.
    pub fn children(&self) -> Vec<TypeId> {
        match self {
            Ty::Ref { to: inner, .. }
            | Ty::Assoc { base: inner, .. }
            | Ty::Ptr(inner)
            | Ty::PtrSlice(inner)
            | Ty::Optional(inner)
            | Ty::Slice(inner) => vec![*inner],
            Ty::Array { element, len } => vec![*element, *len],
            Ty::Add(a, b) | Ty::Mul(a, b) => vec![*a, *b],
            Ty::Fn { params, ret } => params.iter().chain([ret]).copied().collect(),
            Ty::Struct(_, args)
            | Ty::FnItem(_, args)
            | Ty::Closure(_, args)
            | Ty::Any(_, args)
            | Ty::Call(_, args) => args.clone(),
            Ty::Error
            | Ty::Unit
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::CStr
            | Ty::Int(_)
            | Ty::Float(_)
            | Ty::Pointer
            | Ty::Param(_)
            | Ty::Value(_)
            | Ty::Var(_) => Vec::new(),
        }
    }

    pub fn map_children(&self, mut f: impl FnMut(TypeId) -> TypeId) -> Ty {
        match self {
            Ty::Ref { mutable, to } => Ty::Ref {
                mutable: *mutable,
                to: f(*to),
            },
            Ty::Optional(inner) => Ty::Optional(f(*inner)),
            Ty::Ptr(to) => Ty::Ptr(f(*to)),
            Ty::PtrSlice(element) => Ty::PtrSlice(f(*element)),
            Ty::Assoc {
                base,
                trait_,
                index,
            } => Ty::Assoc {
                base: f(*base),
                trait_: *trait_,
                index: *index,
            },
            Ty::Slice(element) => Ty::Slice(f(*element)),
            Ty::Array { element, len } => Ty::Array {
                element: f(*element),
                len: f(*len),
            },
            Ty::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|&p| f(p)).collect(),
                ret: f(*ret),
            },
            Ty::Struct(def, args) => Ty::Struct(*def, args.iter().map(|&a| f(a)).collect()),
            Ty::FnItem(def, args) => Ty::FnItem(*def, args.iter().map(|&a| f(a)).collect()),
            Ty::Closure(def, args) => Ty::Closure(*def, args.iter().map(|&a| f(a)).collect()),
            Ty::Any(def, args) => Ty::Any(*def, args.iter().map(|&a| f(a)).collect()),
            Ty::Call(def, args) => Ty::Call(*def, args.iter().map(|&a| f(a)).collect()),
            Ty::Add(a, b) => Ty::Add(f(*a), f(*b)),
            Ty::Mul(a, b) => Ty::Mul(f(*a), f(*b)),
            leaf => leaf.clone(),
        }
    }

    /// If both are the same kind apart from their children (both `&mut`, both arrays of 3...),
    /// the children paired up.
    pub fn zip_children(&self, other: &Ty) -> Option<Vec<(TypeId, TypeId)>> {
        let blank = |ty: &Ty| ty.map_children(|_| Id::new(0));
        (blank(self) == blank(other))
            .then(|| self.children().into_iter().zip(other.children()).collect())
    }

    pub fn is_arithmetic(&self) -> bool {
        matches!(self, Ty::Add(..) | Ty::Mul(..))
    }

    pub fn from_primitive(p: Primitive) -> Ty {
        if let Some(int) = p.int() {
            return Ty::Int(int);
        }
        if let Some(float) = p.float() {
            return Ty::Float(float);
        }
        match p {
            Primitive::Bool => Ty::Bool,
            Primitive::Char => Ty::Char,
            Primitive::Str => Ty::Str,
            Primitive::CStr => Ty::CStr,
            _ => unreachable!("numbers are handled above"),
        }
    }
}

/// A sum of products of unknowns: each product, its unknowns sorted, and how many times it's
/// added. The empty product is the constant.
pub type Polynomial = std::collections::BTreeMap<Vec<TypeId>, u128>;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct TypeTable {
    tys: Arena<Ty>,
    ids: HashMap<Ty, TypeId>,
    /// What an inference variable is numbered to come after every one in it.
    pub(crate) next_var: u32,
    /// In lowering's table, each distinct type with parameters: those, and what it's made
    /// like in terms of them. An instance of one, `Color<4>`, is interned as that.
    erased: HashMap<DefId, (Vec<DefId>, TypeId)>,
    /// What each type made like another was, for checking an instance of a function with the
    /// distinct types as they are.
    erased_from: HashMap<TypeId, Ty>,
    /// What each call in a type gives, once it's worked out.
    calls: HashMap<TypeCall, Value>,
    /// The calls met that aren't worked out yet, in the order met.
    unknown_calls: Vec<TypeCall>,
    /// Where each call was first written, for what's said about it.
    call_spans: HashMap<TypeCall, som_base::Span>,
    pub error: TypeId,
    pub unit: TypeId,
    pub bool: TypeId,
    pub i32: TypeId,
    pub f32: TypeId,
    pub f64: TypeId,
    pub pointer: TypeId,
    /// `str`: a reference to text's bytes.
    pub str_ref: TypeId,
    /// What text is: the standard library's `string`, once it's loaded, or else `&str`.
    pub text: TypeId,
    pub cstr: TypeId,
    pub u8: TypeId,
    pub usize: TypeId,
    pub char: TypeId,
}

impl Default for TypeTable {
    fn default() -> Self {
        let mut table = TypeTable {
            tys: Arena::new(),
            ids: HashMap::new(),
            next_var: 0,
            erased: HashMap::new(),
            erased_from: HashMap::new(),
            calls: HashMap::new(),
            unknown_calls: Vec::new(),
            call_spans: HashMap::new(),
            error: Id::new(0),
            unit: Id::new(0),
            bool: Id::new(0),
            i32: Id::new(0),
            f32: Id::new(0),
            f64: Id::new(0),
            pointer: Id::new(0),
            str_ref: Id::new(0),
            text: Id::new(0),
            cstr: Id::new(0),
            u8: Id::new(0),
            usize: Id::new(0),
            char: Id::new(0),
        };
        table.error = table.intern(Ty::Error);
        table.unit = table.intern(Ty::Unit);
        table.bool = table.intern(Ty::Bool);
        table.i32 = table.intern(Ty::Int(IntTy::I32));
        table.f32 = table.intern(Ty::Float(FloatTy::F32));
        table.f64 = table.intern(Ty::Float(FloatTy::F64));
        table.pointer = table.intern(Ty::Pointer);
        let str = table.intern(Ty::Str);
        table.str_ref = table.intern(Ty::Ref {
            mutable: false,
            to: str,
        });
        table.text = table.str_ref;
        table.cstr = table.intern(Ty::CStr);
        table.u8 = table.intern(Ty::Int(IntTy::U8));
        table.usize = table.intern(Ty::Int(IntTy::USize));
        table.char = table.intern(Ty::Char);
        table
    }
}

impl TypeTable {
    /// Whether a `ty` is two words, where its elements start and how many there are: `&[T]`, `str`
    /// and `*[T]`.
    pub fn has_len(&self, ty: TypeId) -> bool {
        match self.get(ty) {
            Ty::PtrSlice(_) => true,
            Ty::Ref { to, .. } => matches!(self.get(*to), Ty::Slice(_) | Ty::Str),
            _ => false,
        }
    }

    /// `other`'s types made here too, and the calls it worked out: each of its types' ids and
    /// the id it has here. A unit's, read into a session that numbers its types otherwise. Its
    /// first `same`, which both began with, are the same here.
    pub fn take_in(&mut self, other: &TypeTable, same: usize) -> Vec<(TypeId, TypeId)> {
        let mut here: HashMap<TypeId, TypeId> = HashMap::new();
        // In the order they were made: what a type holds was made before it.
        for (id, ty) in other.tys.iter_with_ids().skip(same) {
            // A variable the unit settled, which nothing it kept still holds.
            if matches!(ty, Ty::Var(_)) {
                here.insert(id, self.error);
                continue;
            }
            let ty = ty.map_children(|child| match child.index() < same {
                true => child,
                false => here.get(&child).copied().unwrap_or(self.error),
            });
            let arithmetic = ty.is_arithmetic();
            let mut made = self.intern(ty);
            // Its terms in this table's order.
            if arithmetic {
                made = self.normalize(made);
            }
            here.insert(id, made);
        }
        for (call, value) in &other.calls {
            self.calls.entry(call.clone()).or_insert(value.clone());
        }
        for (call, span) in &other.call_spans {
            self.call_spans.entry(call.clone()).or_insert(span.clone());
        }
        here.into_iter().collect()
    }

    /// How many types it has.
    pub fn count(&self) -> usize {
        self.tys.len()
    }

    /// Every type it has, by id, in the order they were made.
    pub fn ids(&self) -> Vec<TypeId> {
        self.tys.iter_with_ids().map(|(id, _)| id).collect()
    }

    /// The id of `ty`, if it's been made.
    pub fn find(&self, ty: &Ty) -> Option<TypeId> {
        self.ids.get(ty).copied()
    }

    pub fn intern(&mut self, ty: Ty) -> TypeId {
        if let Some(&id) = self.ids.get(&ty) {
            return id;
        }
        // An instance of a distinct type with parameters: its own, made like what it's made
        // like with its arguments.
        if let Ty::Struct(def, args) = &ty
            && let Some((params, inner)) = self.erased.get(def).cloned()
        {
            let subst: Vec<(DefId, TypeId)> =
                params.into_iter().zip(args.iter().copied()).collect();
            let id = self.tys.alloc(ty.clone());
            self.ids.insert(ty, id);
            // Its arguments in, a call in it is worked out: `Vector<@channels(A), f32>`.
            let like = crate::impls::substitute(self, inner, &subst);
            let like = self.normalize(like);
            self.make_like(id, like);
            return id;
        }
        if let Ty::Var(var) = ty {
            self.next_var = self.next_var.max(var + 1);
        }
        let id = self.tys.alloc(ty.clone());
        self.ids.insert(ty, id);
        id
    }

    pub fn get(&self, id: TypeId) -> &Ty {
        &self.tys[id]
    }

    /// Makes each instance of distinct type `def`, whose `params` `inner` is written in terms
    /// of, what it's made like with its arguments: those there are now, and those interned
    /// later.
    pub fn erase_distinct(&mut self, def: DefId, params: Vec<DefId>, inner: TypeId) {
        let existing: Vec<(TypeId, Vec<TypeId>)> = (self.tys.iter_with_ids())
            .filter_map(|(id, ty)| match ty {
                Ty::Struct(d, args) if *d == def && !args.is_empty() => Some((id, args.clone())),
                _ => None,
            })
            .collect();
        self.erased.insert(def, (params.clone(), inner));
        for (id, args) in existing {
            let subst: Vec<(DefId, TypeId)> = params.iter().copied().zip(args).collect();
            let like = crate::impls::substitute(self, inner, &subst);
            let like = self.normalize(like);
            self.make_like(id, like);
        }
    }

    /// Makes type `id` the same as `like`, for what's made with it already as for what's made
    /// with it later: each type holding it holds it by its id. Whether that changed anything.
    pub fn make_like(&mut self, id: TypeId, like: TypeId) -> bool {
        if id == like || self.tys[id] == self.tys[like] {
            return false;
        }
        self.erased_from
            .entry(id)
            .or_insert_with(|| self.tys[id].clone());
        self.tys[id] = self.tys[like].clone();
        true
    }

    /// What type `id` was written as, if it's a distinct type made like another, as lowering's
    /// are: `Color<A, S>`, not the `Vector` it's made like.
    pub fn as_written(&self, id: TypeId) -> Option<&Ty> {
        self.erased_from.get(&id)
    }

    /// What type `id` is made of, to make another from: a distinct type made like another as
    /// it was written, `Color<Linear>`, so what's made from it is one too, not the `Vector`
    /// it's made like, and one made the same is itself.
    pub fn parts(&self, id: TypeId) -> &Ty {
        self.erased_from.get(&id).unwrap_or(&self.tys[id])
    }

    /// [`TypeTable::unerased`] of this table itself, which isn't kept.
    pub fn into_unerased(mut self) -> TypeTable {
        for (&id, ty) in &self.erased_from {
            self.tys[id] = ty.clone();
        }
        self.erased.clear();
        self.erased_from.clear();
        self
    }

    /// This table with each type made like another what it was: for checking an instance of
    /// a function, whose distinct types are themselves, with the ids lowering has.
    pub fn unerased(&self) -> TypeTable {
        let mut table = self.clone();
        for (&id, ty) in &self.erased_from {
            table.tys[id] = ty.clone();
        }
        table.erased.clear();
        table.erased_from.clear();
        table
    }

    /// Only for concrete types. An error length (`0` stands in) is one still to be worked out:
    /// code lowered with it, to run a constant, is thrown away.
    pub fn len(&self, len: TypeId) -> u64 {
        match self.get(len) {
            Ty::Value(Value::Int(n)) => *n as u64,
            Ty::Error => 0,
            other => unreachable!("an array's length is a number once it's concrete: {other:?}"),
        }
    }

    /// Arithmetic worked out as far as it can be, the rest in a normal form (a sum of
    /// products), so `A + B` and `B + A` are one type, as are `2 * N` and `N + N`. Variables
    /// are unknowns, so resolve one first to see through it.
    pub fn normalize(&mut self, id: TypeId) -> TypeId {
        match self.parts(id).clone() {
            ty if ty.is_arithmetic() => {
                // A call in it may be worked out: `@double(2) + 1` is `5`.
                let parts = ty.map_children(|child| self.normalize(child));
                let id = self.intern(parts);
                match self.polynomial(id) {
                    Some(poly) => self.from_polynomial(poly),
                    None => self.error,
                }
            }
            Ty::Call(func, args) => {
                let args: Vec<TypeId> = args.iter().map(|&a| self.normalize(a)).collect();
                // A call of one not worked out yet waits for it.
                if args.contains(&self.error) {
                    return self.error;
                }
                let call = self.intern(Ty::Call(func, args));
                match self.type_call(call) {
                    Some(call) => self.call_value(call),
                    None => call,
                }
            }
            ty if ty.children().is_empty() => id,
            ty => {
                let normalized = ty.map_children(|child| self.normalize(child));
                self.intern(normalized)
            }
        }
    }

    /// `None` if something in it isn't a number.
    pub fn polynomial(&self, id: TypeId) -> Option<Polynomial> {
        let mut poly = Polynomial::new();
        match self.get(id) {
            Ty::Value(Value::Int(n)) => {
                poly.insert(Vec::new(), *n);
            }
            Ty::Add(a, b) => {
                poly = self.polynomial(*a)?;
                for (product, n) in self.polynomial(*b)? {
                    let sum = poly.entry(product).or_default();
                    *sum = sum.checked_add(n)?;
                }
            }
            Ty::Mul(a, b) => {
                let (a, b) = (self.polynomial(*a)?, self.polynomial(*b)?);
                for (x, n) in &a {
                    for (y, m) in &b {
                        let mut product: Vec<TypeId> = x.iter().chain(y).copied().collect();
                        product.sort();
                        let sum = poly.entry(product).or_default();
                        *sum = sum.checked_add(n.checked_mul(*m)?)?;
                    }
                }
            }
            Ty::Param(_) | Ty::Var(_) | Ty::Call(..) => {
                poly.insert(vec![id], 1);
            }
            _ => return None,
        }
        poly.retain(|_, n| *n != 0);
        Some(poly)
    }

    pub fn from_polynomial(&mut self, poly: Polynomial) -> TypeId {
        let mut sum: Option<TypeId> = None;
        // The number goes last, as it's usually written: `N + 1`.
        let (constant, products): (Vec<_>, Vec<_>) = poly
            .into_iter()
            .partition(|(product, _)| product.is_empty());
        for (product, n) in products.into_iter().chain(constant) {
            let mut term =
                (n != 1 || product.is_empty()).then(|| self.intern(Ty::Value(Value::Int(n))));
            for unknown in product {
                term = Some(match term {
                    Some(term) => self.intern(Ty::Mul(term, unknown)),
                    None => unknown,
                });
            }
            let term = term.expect("a product has a number or an unknown");
            sum = Some(match sum {
                Some(sum) => self.intern(Ty::Add(sum, term)),
                None => term,
            });
        }
        sum.unwrap_or_else(|| self.intern(Ty::Value(Value::Int(0))))
    }

    /// Call `id` with its arguments, if they're all known.
    pub fn type_call(&self, id: TypeId) -> Option<TypeCall> {
        let Ty::Call(func, args) = self.get(id) else {
            return None;
        };
        let args = (args.iter())
            .map(|&a| match self.get(a) {
                Ty::Value(value) => Some(value.clone()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        Some(TypeCall { func: *func, args })
    }

    /// The value `call` gives; until it's worked out, the error type, and it's noted as
    /// needed (see [`TypeTable::unknown_calls`]).
    fn call_value(&mut self, call: TypeCall) -> TypeId {
        if let Some(value) = self.calls.get(&call).cloned() {
            return self.intern(Ty::Value(value));
        }
        if !self.unknown_calls.contains(&call) {
            self.unknown_calls.push(call);
        }
        self.error
    }

    /// What `call` gives, if it's been worked out.
    pub fn call_known(&self, call: &TypeCall) -> Option<Value> {
        self.calls.get(call).cloned()
    }

    /// Says what `call` gives, worked out by running it.
    pub fn know_call(&mut self, call: TypeCall, value: Value) {
        self.calls.insert(call, value);
    }

    /// The calls met whose values aren't known, in the order met: each stood for the error
    /// type, and the types made with it are to be made again once it's worked out.
    pub fn unknown_calls(&self) -> &[TypeCall] {
        &self.unknown_calls
    }

    /// Notes that `call` is written at `span`, if it's the first.
    pub fn note_call(&mut self, call: TypeCall, span: som_base::Span) {
        self.call_spans.entry(call).or_insert(span);
    }

    /// Where `call` was first written, if it was in what's been checked.
    pub fn call_span(&self, call: &TypeCall) -> Option<&som_base::Span> {
        self.call_spans.get(call)
    }

    pub fn iter(&self) -> impl Iterator<Item = (TypeId, &Ty)> {
        self.tys.iter_with_ids()
    }

    /// [`TypeTable::iter`] of those after the first `n`.
    pub fn iter_from(&self, n: usize) -> impl Iterator<Item = (TypeId, &Ty)> {
        (n..self.tys.slots()).map(|i| {
            let id = TypeId::new(i);
            (id, &self.tys[id])
        })
    }

    pub fn lookup(&self, ty: &Ty) -> Option<TypeId> {
        self.ids.get(ty).copied()
    }

    pub fn display(&self, id: TypeId, names: &Names) -> String {
        self.display_with(id, names, &[])
    }

    /// Type parameters shown as what `subst` says they stand for: `i32` rather than `T`.
    pub fn display_with(&self, id: TypeId, names: &Names, subst: &[(DefId, TypeId)]) -> String {
        self.render(id, names, subst, None)
    }

    /// With `vars`, a type still being inferred: variables are followed to what they're bound
    /// to, and one that isn't yet is shown as what it would become.
    pub(crate) fn render(
        &self,
        id: TypeId,
        names: &Names,
        subst: &[(DefId, TypeId)],
        vars: Option<&Unifier>,
    ) -> String {
        let get = |id: TypeId| self.get(vars.map_or(id, |u| u.shallow(id)));
        let show = |id: TypeId| self.render(id, names, subst, vars);
        match get(id) {
            // Once: what it stands for is in the caller's terms, which can be the same `T`.
            Ty::Param(def) if let Some(arg) = crate::impls::substituted(subst, *def) => {
                self.render(arg, names, &[], vars)
            }
            Ty::Error => "{unknown}".into(),
            Ty::Unit => "()".into(),
            Ty::Bool => "bool".into(),
            Ty::Char => "char".into(),
            Ty::Str => "str".into(),
            Ty::CStr => "cstr".into(),
            Ty::Int(int) => int.name().to_string(),
            Ty::Float(float) => float.name().to_string(),
            Ty::Pointer => "*".into(),
            Ty::Ptr(to) => format!("*{}", show(*to)),
            Ty::PtrSlice(element) => format!("*[{}]", show(*element)),
            Ty::Assoc {
                base,
                trait_,
                index,
            } => format!("{}::{}", show(*base), assoc_name(names, *trait_, *index)),
            Ty::Ref { mutable, to } => {
                let mutability = if *mutable { "mut " } else { "" };
                // `&i32?` is an optional reference.
                match get(*to) {
                    Ty::Str => "str".into(),
                    Ty::Optional(_) => format!("&{mutability}({})", show(*to)),
                    Ty::Slice(element) => format!("&{mutability}[{}]", show(*element)),
                    _ => format!("&{mutability}{}", show(*to)),
                }
            }
            // `fn() -> i32?` returns an optional.
            Ty::Optional(inner) => match get(*inner) {
                Ty::Fn { .. } => format!("({})?", show(*inner)),
                _ => format!("{}?", show(*inner)),
            },
            Ty::Array { element, len } => format!("[{}; {}]", show(*element), show(*len)),
            // `Door<State::Open>`, as it's written: a variant is named with its enum.
            Ty::Value(Value::Variant(def)) => match names.def(*def).kind {
                DefKind::Variant { strukt, .. } => {
                    format!("{}::{}", names.def(names.strukt(strukt)).name, names.def(*def).name)
                }
                _ => names.def(*def).name.to_string(),
            },
            Ty::Call(def, args) => {
                let args: Vec<String> = args.iter().map(|&a| show(a)).collect();
                format!("@{}({})", names.def(*def).name, args.join(", "))
            }
            Ty::Value(value) => value.to_string(),
            Ty::Add(a, b) => format!("{} + {}", show(*a), show(*b)),
            Ty::Mul(a, b) => {
                let side = |id: TypeId| match get(id) {
                    Ty::Add(..) => format!("({})", show(id)),
                    _ => show(id),
                };
                format!("{} * {}", side(*a), side(*b))
            }
            // Only reached on its own for a dereferenced slice, which is an error.
            Ty::Slice(element) => format!("[{}]", show(*element)),
            // `T!`, as it's written.
            Ty::Struct(def, args)
                if names.lang_struct(som_lang::LangStruct::Outcome) == Some(*def)
                    && let [ok] = args[..] =>
            {
                match get(ok) {
                    Ty::Unit => "!".into(),
                    Ty::Fn { .. } => format!("({})!", show(ok)),
                    _ => format!("{}!", show(ok)),
                }
            }
            // `(A, B)` or `(w: A, h: B)`, as it's written.
            Ty::Struct(def, args) if names.is_tuple(*def) => {
                let (value_names, values) = args.split_at(args.len() / 2);
                let values: Vec<String> = (value_names.iter().zip(values))
                    .map(|(&name, &value)| match get(name) {
                        Ty::Value(Value::Text(name)) => format!("{name}: {}", show(value)),
                        _ => show(value),
                    })
                    .collect();
                format!("({})", values.join(", "))
            }
            Ty::Struct(def, args) if !args.is_empty() => {
                let args: Vec<String> = args.iter().map(|&a| show(a)).collect();
                format!("{}<{}>", names.def(*def).name, args.join(", "))
            }
            Ty::Struct(def, _) | Ty::Param(def) => names.def(*def).name.to_string(),
            Ty::Fn { params, ret } => {
                let params: Vec<String> = params.iter().map(|&p| show(p)).collect();
                format!("fn({}) -> {}", params.join(", "), show(*ret))
            }
            // Named as in Rust's messages: `fn is_even`.
            Ty::FnItem(def, _) => format!("fn {}", names.def(*def).name),
            Ty::Closure(..) => "a closure".into(),
            Ty::Any(def, args) if args.is_empty() => format!("any {}", names.def(*def).name),
            Ty::Any(def, args) => {
                let args: Vec<String> = args.iter().map(|&a| show(a)).collect();
                format!("any {}<{}>", names.def(*def).name, args.join(", "))
            }
            Ty::Var(v) => match vars {
                Some(u) => u.display_var(*v, names),
                None => "_".into(),
            },
        }
    }
}

pub fn assoc_name(names: &Names, trait_: DefId, index: usize) -> String {
    match names.def(trait_).kind {
        som_resolve::DefKind::Trait(t) => names
            .trait_types(t)
            .get(index)
            .map(|&d| names.def(d).name.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}
