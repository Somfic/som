//! Shared by the type checker, which has inference variables to look through, and lowering,
//! which works on concrete types.

use som_ast::{Func, Id};
use som_lang::LangTrait;
use som_base::PerId;
use som_resolve::{DefId, ImplDef, ImplId};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::ty::{Ty, TypeId, TypeTable};

/// An impl block, by its id in `Names::impls`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct ImplInfo {
    pub trait_: Option<DefId>,
    /// What `target` and `types` are written in terms of, as `Ty::Param`s.
    pub params: Vec<DefId>,
    /// `None` if it didn't resolve.
    pub target: Option<TypeId>,
    pub trait_args: Vec<TypeId>,
    /// For `target`, in the trait's order.
    pub types: Vec<Option<TypeId>>,
    /// As written, in the order written.
    pub written_types: Vec<TypeId>,
    pub methods: Vec<Id<Func>>,
    /// `impl IterRef for C where C is Index`: the traits a type has to have for it to be the
    /// type's. `None` for one written for a type.
    pub blanket: Option<Vec<DefId>>,
    /// One written for a type, `impl Can for W<T> where T is Four`: the traits each of `params` has to
    /// have, in their order, for it to be the type's, each with its arguments, `S is Holds<T>`,
    /// in terms of `params` (empty until they're lowered). Empty for a blanket one.
    pub bounds: Vec<Vec<(DefId, Vec<TypeId>)>>,
    /// `impl Eq for T where T is @fields Eq`: the traits each of a type's fields has to have,
    /// for a struct's or enum's to be it.
    pub fields: Vec<DefId>,
    /// In `@for T in @Eq`: it's only for types marked with the attribute.
    pub attribute: Option<DefId>,
    /// Inside an `@if` there: a marked type whose fields don't meet `fields` goes without.
    pub optional: bool,
    /// With `@pub_fields`: where it's written, from which only the fields seen count.
    pub seen_from: Option<Seer>,
}

/// Where something is written, for what it sees: its library (`""` for the program's own), its module and its file.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Seer {
    pub unit: String,
    pub module: som_ast::ModuleId,
    pub file: String,
}

/// Where a field is seen from.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum Seen {
    Everywhere,
    InLibrary(String),
    InModule(som_ast::ModuleId),
    InFile(String),
}

impl Seen {
    pub fn by(&self, seer: &Seer) -> bool {
        match self {
            Seen::Everywhere => true,
            Seen::InLibrary(u) => *u == seer.unit,
            Seen::InModule(m) => *m == seer.module,
            Seen::InFile(f) => *f == seer.file,
        }
    }
}

/// Every `impl` block, by its id in `Names::impls`, and what a `@fields` bound looks at.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, som_base::units::Units)]
pub struct Impls {
    pub list: PerId<ImplDef, ImplInfo>,
    /// Each struct's and enum's fields, as `Fields` says.
    pub fields: HashMap<DefId, Fields>,
    /// The language's traits, by definition: what numbers have built in, like `Eq`.
    pub lang: HashMap<DefId, LangTrait>,
    /// Each type parameter's bounds, with the traits those require too: what a field of a
    /// type parameter, `Pair<T>`'s in a function where `T is Eq`, is known to have.
    pub param_bounds: HashMap<DefId, Vec<DefId>>,
    /// The structs marked `copy`, which copy without an `impl Copy`.
    pub copy_structs: HashSet<DefId>,
    /// The C structs only ever held by their address: a raw pointer, written as the struct.
    pub handles: HashSet<DefId>,
    /// Each distinct type made like a number, `bool` or `char`, and that type: it has what
    /// that type has built in, `Add` to `Integer`, as its operators are its own.
    pub distinct_primitives: HashMap<DefId, Ty>,
    /// Each distinct type's parameters, and the type it's made like in terms of them.
    pub made_like: HashMap<DefId, (Vec<DefId>, TypeId)>,
    /// Which are of each trait, found when it's first asked: see [`Impls::of_trait`].
    #[serde(skip)]
    by_trait: ByTrait,
}

/// The impl blocks of each trait, the earliest unit's first.
#[derive(Clone, Default)]
struct ByTrait(OnceLock<HashMap<DefId, Vec<ImplId>>>);

/// Not a unit's own: found again.
impl som_base::units::Units for ByTrait {
    fn part(&self, _: som_base::UnitId) -> Self {
        Self::default()
    }

    fn absorb(&mut self, _: Self) {
        self.0.take();
    }
}

/// A struct's fields (an enum's: its every variant's), written in terms of its `params`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Fields {
    pub params: Vec<DefId>,
    pub types: Vec<TypeId>,
    /// What each of `types` is called.
    pub names: Vec<String>,
    /// Where each of `types` is seen from.
    pub seen: Vec<Seen>,
    pub is_enum: bool,
    /// The attributes it's marked with, `@Copy @Eq`: the only `@for`s whose impls it has.
    pub attributes: Vec<DefId>,
}

impl Impls {
    /// `ty`, or what it's made like if it's a distinct type made like a primitive: what
    /// decides what it has built in.
    pub fn builtin_view<'t>(&'t self, ty: &'t Ty) -> &'t Ty {
        match ty {
            Ty::Struct(def, args) if args.is_empty() => {
                self.distinct_primitives.get(def).unwrap_or(ty)
            }
            _ => ty,
        }
    }

    /// Every unit's impl blocks, the earliest unit's first.
    pub fn iter(&self) -> impl Iterator<Item = &ImplInfo> {
        self.list.iter().map(|(_, info)| info)
    }

    /// Every unit's impl blocks with their ids, the earliest unit's first.
    pub fn with_ids(&self) -> impl Iterator<Item = (ImplId, &ImplInfo)> {
        self.list.iter()
    }

    /// The impl blocks of `trait_` with their ids, in [`Impls::with_ids`]'s order.
    pub fn of_trait(&self, trait_: DefId) -> impl Iterator<Item = (ImplId, &ImplInfo)> {
        let by_trait = self.by_trait.0.get_or_init(|| {
            let mut by_trait: HashMap<DefId, Vec<ImplId>> = HashMap::new();
            for (id, info) in self.with_ids() {
                if let Some(trait_) = info.trait_ {
                    by_trait.entry(trait_).or_default().push(id);
                }
            }
            by_trait
        });
        by_trait.get(&trait_).into_iter().flatten().map(|&id| (id, &self.list[id]))
    }

    pub fn get(&self, id: ImplId) -> Option<&ImplInfo> {
        self.list.get(id)
    }

    /// Every unit's impl blocks' ids.
    pub fn ids(&self) -> Vec<ImplId> {
        self.list.iter().map(|(id, _)| id).collect()
    }
}

impl std::ops::Index<ImplId> for Impls {
    type Output = ImplInfo;
    fn index(&self, id: ImplId) -> &ImplInfo {
        &self.list[id]
    }
}

impl std::ops::IndexMut<ImplId> for Impls {
    fn index_mut(&mut self, id: ImplId) -> &mut ImplInfo {
        self.by_trait.0.take();
        &mut self.list[id]
    }
}

impl ImplInfo {
    pub(crate) fn subst(&self, args: &[TypeId]) -> Vec<(DefId, TypeId)> {
        self.params
            .iter()
            .copied()
            .zip(args.iter().copied())
            .collect()
    }
}

/// `List<i32>` matches `List<T>`, binding `T` to `i32` in `bound`. `resolve` looks through
/// inference variables; one still unknown matches nothing but itself.
pub fn match_type(
    table: &TypeTable,
    pattern: TypeId,
    ty: TypeId,
    params: &[DefId],
    bound: &mut [Option<TypeId>],
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> bool {
    let ty = resolve(ty);
    match table.get(pattern) {
        Ty::Param(def) if let Some(i) = params.iter().position(|p| p == def) => match bound[i] {
            Some(earlier) => same(table, earlier, ty, resolve),
            None => {
                bound[i] = Some(ty);
                true
            }
        },
        Ty::Error => true,
        // A distinct type made like another, as lowering's are, given as itself: as written,
        // `Color<Linear>` fits `Color<A, S>`, but not `Color`, made like the same.
        _ if let (Some(p), Some(t)) = (table.as_written(pattern), table.as_written(ty)) => {
            p.zip_children(t).is_some_and(|pairs| {
                (pairs.into_iter()).all(|(p, t)| match_type(table, p, t, params, bound, resolve))
            })
        }
        // Given as what it's made like, `Vector<3, f32>` for `Color<A, S>` made like
        // `Vector<@channels(A), f32>`, its arguments are gone, so what's worked out from them
        // fits any value. Which impl it is was checked before.
        _ if table.as_written(pattern).is_some() => {
            match_made_like(table, pattern, ty, params, bound, resolve)
        }
        p => match p.zip_children(table.get(ty)) {
            Some(pairs) => {
                (pairs.into_iter()).all(|(p, t)| match_type(table, p, t, params, bound, resolve))
            }
            None => false,
        },
    }
}

/// [`match_type`] for a type made like a distinct one: a value worked out from its parameters
/// (`@channels(A)`, `N + 1`) fits any.
fn match_made_like(
    table: &TypeTable,
    pattern: TypeId,
    ty: TypeId,
    params: &[DefId],
    bound: &mut [Option<TypeId>],
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> bool {
    match table.get(pattern) {
        Ty::Call(..) | Ty::Add(..) | Ty::Mul(..) => true,
        Ty::Param(_) | Ty::Error => match_type(table, pattern, ty, params, bound, resolve),
        p => p.zip_children(table.get(resolve(ty))).is_some_and(|pairs| {
            (pairs.into_iter()).all(|(p, t)| match_made_like(table, p, t, params, bound, resolve))
        }),
    }
}

fn same(table: &TypeTable, a: TypeId, b: TypeId, resolve: &dyn Fn(TypeId) -> TypeId) -> bool {
    let (a, b) = (resolve(a), resolve(b));
    a == b
        || table
            .get(a)
            .zip_children(table.get(b))
            .is_some_and(|pairs| pairs.into_iter().all(|(x, y)| same(table, x, y, resolve)))
}

/// Its index, and each of its parameters for `ty` (the error type if `ty` doesn't say). With
/// `trait_args`, only an impl for those: `From<[i32; 3]>`, not any `From`.
///
/// An implementation written for the type comes first; a blanket one, `impl<C: Index>
/// IterRef for C`, only if there's none, and only for a type known to meet its bounds.
pub fn find_impl(
    impls: &Impls,
    table: &TypeTable,
    trait_: DefId,
    ty: TypeId,
    trait_args: &[TypeId],
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> Option<(ImplId, Vec<TypeId>)> {
    find_impl_within(impls, table, trait_, ty, trait_args, resolve, 0)
}

/// How many blanket implementations' bounds can be followed, one inside another: two
/// written in terms of each other would go on forever.
const DEEPEST_BLANKET: usize = 8;

fn find_impl_within(
    impls: &Impls,
    table: &TypeTable,
    trait_: DefId,
    ty: TypeId,
    trait_args: &[TypeId],
    resolve: &dyn Fn(TypeId) -> TypeId,
    depth: usize,
) -> Option<(ImplId, Vec<TypeId>)> {
    // `ty` has `b`, given `args` (none for any): one of the language's built in, or found the
    // same way.
    let has_given = |b: DefId, ty: TypeId, args: &[TypeId]| {
        if impls.lang.get(&b).is_some_and(|lang| lang.is_by_contents()) {
            return crate::contents::has_by_contents(impls, table, b, ty, resolve);
        }
        impls.lang.get(&b).is_some_and(|&lang| {
            let ty = table.get(resolve(ty));
            builtin_operator(impls.builtin_view(ty), lang)
                || (lang == LangTrait::Copy && always_copied(impls, table, ty, resolve))
                || (lang == LangTrait::Enum && is_enum(impls, ty))
        }) || find_impl_within(impls, table, b, ty, args, resolve, depth + 1).is_some()
    };
    let has_for = |b: DefId, ty: TypeId| has_given(b, ty, &[]);
    let fitting = |i: ImplId, info: &ImplInfo| {
        let target = info.target.filter(|_| info.trait_ == Some(trait_))?;
        let mut bound = vec![None; info.params.len()];
        let fits = match_type(table, target, ty, &info.params, &mut bound, resolve)
            && (info.trait_args.iter().zip(trait_args)).all(|(&pattern, &arg)| {
                match_type(table, pattern, arg, &info.params, &mut bound, resolve)
            });
        // Each parameter it's for meets its bounds, where what it is is known: `W<B>` isn't
        // `Can` by `impl Can for W<T> where T is Four` unless `B` is `Four`, and `Tex<f32, Byte>` isn't
        // by `impl  where T, S is Holds<T>` unless `Byte` is `Holds<f32>`: a bound's arguments are
        // what they name, the parameters as they were matched.
        let fits = fits
            && (depth >= DEEPEST_BLANKET
                || (info.bounds.iter().zip(&bound)).all(|(traits, given)| match given {
                    Some(given)
                        if !matches!(
                            table.get(resolve(*given)),
                            Ty::Var(_) | Ty::Param(_) | Ty::Error
                        ) =>
                    {
                        traits.iter().all(|(b, args)| {
                            let given_args = (args.iter())
                                .map(|&a| applied(impls, table, a, &info.params, &bound, resolve, depth))
                                .collect::<Option<Vec<TypeId>>>();
                            match given_args {
                                Some(given_args) => has_given(*b, *given, &given_args),
                                // One no argument of the impl's type says, `T` of `impl<T, S:
                                // Holds<T>> Foo for Bar<S>`, or still being worked out: any.
                                None => has_for(*b, *given),
                            }
                        })
                    }
                    _ => true,
                }));
        fits.then(|| {
            let args = bound
                .into_iter()
                .map(|b| b.unwrap_or(table.error))
                .collect();
            (i, args)
        })
    };
    // A distinct type given as itself, `Color<Linear>`, takes an impl for it before one for
    // what it's made like, whose operators it has too; anything else takes one for itself
    // before one for a distinct type made like it, which it may be as a value's type.
    let given_distinct = table.as_written(ty).is_some();
    let distinct = |info: &ImplInfo| info.target.is_some_and(|t| table.as_written(t).is_some());
    let own = (impls.of_trait(trait_))
        .filter(|(_, info)| info.blanket.is_none() && distinct(info) == given_distinct)
        .find_map(|(i, info)| fitting(i, info));
    let own = own.or_else(|| {
        (impls.of_trait(trait_))
            .filter(|(_, info)| info.blanket.is_none())
            .find_map(|(i, info)| fitting(i, info))
    });
    if own.is_some() {
        return own;
    }
    // A type still being worked out, or a type parameter, would fit any.
    let known = !matches!(
        table.get(resolve(ty)),
        Ty::Var(_) | Ty::Param(_) | Ty::Error
    );
    if !known || depth >= DEEPEST_BLANKET {
        return None;
    }
    impls.of_trait(trait_).find_map(|(i, info)| {
        let bounds = info.blanket.as_ref()?;
        let found = fitting(i, info)?;
        // `impl Sum<T> for T where T is Add + Default`: a number's `Add` is built in, not written, as
        // is its `Copy`.
        let has = |b: DefId| has_for(b, ty);
        // One for a marked type is for nothing else; a `@fields` bound outside an `@for` over an
        // attribute is an error, and gives nothing.
        let for_this = match info.attribute {
            Some(attribute) => {
                marked(impls, table, attribute, ty, resolve)
                    && fields_have(
                        impls,
                        table,
                        &info.fields,
                        info.seen_from.as_ref(),
                        ty,
                        resolve,
                        depth,
                    )
            }
            None => info.fields.is_empty(),
        };
        let meets = for_this && bounds.iter().all(|&b| has(b));
        meets.then_some(found)
    })
}

/// `pattern`, written in terms of `params`, each as `bound` has it: `T` the type it was matched
/// to, `I::Item` worked out through the impl that gives it, `Vec<T>` the type made of them.
/// `None` where one isn't known: a parameter left unmatched or still being worked out, or a
/// type made of known ones that's never been made itself, which only an impl for any could be for.
fn applied(
    impls: &Impls,
    table: &TypeTable,
    pattern: TypeId,
    params: &[DefId],
    bound: &[Option<TypeId>],
    resolve: &dyn Fn(TypeId) -> TypeId,
    depth: usize,
) -> Option<TypeId> {
    if depth >= DEEPEST_BLANKET {
        return None;
    }
    let known = |t: TypeId| (!matches!(table.get(resolve(t)), Ty::Var(_) | Ty::Error)).then(|| resolve(t));
    match table.get(pattern) {
        Ty::Param(p) => match params.iter().position(|q| q == p) {
            Some(at) => bound[at].and_then(known),
            None => None,
        },
        Ty::Var(_) | Ty::Error => None,
        &Ty::Assoc { base, trait_, index } => {
            let base = applied(impls, table, base, params, bound, resolve, depth)?;
            let (i, args) = find_impl_within(impls, table, trait_, base, &[], resolve, depth + 1)?;
            let written = impls[i].types.get(index).copied().flatten()?;
            let args: Vec<Option<TypeId>> = args.into_iter().map(|a| known(a)).collect();
            applied(impls, table, written, &impls[i].params, &args, resolve, depth + 1)
        }
        ty => {
            let mut unknown = false;
            let made = ty.map_children(|child| {
                applied(impls, table, child, params, bound, resolve, depth).unwrap_or_else(|| {
                    unknown = true;
                    child
                })
            });
            if unknown {
                return None;
            }
            table.find(&made)
        }
    }
}

/// Whether `ty`, a struct or an enum, is marked with `attribute`, `@Eq`.
fn marked(
    impls: &Impls,
    table: &TypeTable,
    attribute: DefId,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> bool {
    let Ty::Struct(def, _) = table.get(resolve(ty)) else {
        return false;
    };
    (impls.fields.get(def)).is_some_and(|f| f.attributes.contains(&attribute))
}

/// Whether every field of `ty`, a struct or an enum (its every variant's), has each of `traits`: a field's
/// type parameters read as what `ty` gives them. A raw pointer or a reference never does: a
/// type holding one says itself what it is. With `seer`, only the fields it sees count.
fn fields_have(
    impls: &Impls,
    table: &TypeTable,
    traits: &[DefId],
    seer: Option<&Seer>,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
    depth: usize,
) -> bool {
    let Ty::Struct(def, args) = table.get(resolve(ty)) else {
        return false;
    };
    let Some(fields) = impls.fields.get(def) else {
        return false;
    };
    // A field's `T` is what `ty` gives it, itself read as the caller reads it. It's never the caller's own `T`, though
    // that has the same name where `ty` is in another of its kind: `(u64, u32)` in what an `(f32, Dive)` holds.
    let given = |t: TypeId| match table.get(t) {
        Ty::Param(p) if let Some(i) = fields.params.iter().position(|q| q == p) => {
            args.get(i).map_or(t, |&a| resolve(a))
        }
        _ => resolve(t),
    };
    (fields.types.iter().zip(&fields.seen))
        .filter(|(_, seen)| seer.is_none_or(|s| seen.by(s)))
        .all(|(&field, _)| {
            (traits.iter()).all(|&trait_| field_has(impls, table, trait_, field, &given, depth + 1))
        })
}

/// Whether a field of type `ty`, written out, has `trait_`: as a `@fields` bound asks.
pub fn field_has_trait(impls: &Impls, table: &TypeTable, trait_: DefId, ty: TypeId) -> bool {
    field_has(impls, table, trait_, ty, &|t| t, 0)
}

/// Whether field type `ty` has `trait_`.
fn field_has(
    impls: &Impls,
    table: &TypeTable,
    trait_: DefId,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
    depth: usize,
) -> bool {
    let lang = impls.lang.get(&trait_).copied();
    if lang.is_some_and(LangTrait::is_by_contents) {
        return crate::contents::has_by_contents(impls, table, trait_, ty, resolve);
    }
    match table.get(resolve(ty)) {
        // A function's address is all there is of a function: it is copied, as the type checker's `is_copy` has it, and what holds one can be `@Copy`.
        Ty::Fn { .. } | Ty::FnItem(..) if lang == Some(LangTrait::Copy) => true,
        Ty::Pointer | Ty::Ptr(_) | Ty::PtrSlice(_) | Ty::Ref { .. } | Ty::Fn { .. } | Ty::FnItem(..) => false,
        Ty::Unit | Ty::Error => true,
        // A type parameter, `T` where the function says `T is Eq`.
        Ty::Param(p) => impls
            .param_bounds
            .get(p)
            .is_some_and(|b| b.contains(&trait_)),
        // What stands in for one as generic code is borrow checked: a struct by its definition.
        Ty::Struct(p, _) if impls.param_bounds.contains_key(p) => impls.param_bounds[p].contains(&trait_),
        // `T?` compares as `T` does.
        Ty::Optional(inner) if lang == Some(LangTrait::Eq) => {
            field_has(impls, table, trait_, *inner, resolve, depth)
        }
        t if lang.is_some_and(|l| builtin_operator(impls.builtin_view(t), l)) => true,
        // Numbers, `bool`, `&T`, plain enums: copied without an `impl Copy`.
        t if lang == Some(LangTrait::Copy) && always_copied(impls, table, t, resolve) => true,
        _ => find_impl_within(impls, table, trait_, ty, &[], resolve, depth).is_some(),
    }
}

pub fn substitute(table: &mut TypeTable, ty: TypeId, subst: &[(DefId, TypeId)]) -> TypeId {
    match table.parts(ty).clone() {
        Ty::Param(def) => substituted(subst, def).unwrap_or(ty),
        other if other.children().is_empty() => ty,
        other => {
            let replaced = other.map_children(|child| substitute(table, child, subst));
            table.intern(replaced)
        }
    }
}

pub(crate) fn substituted(subst: &[(DefId, TypeId)], def: DefId) -> Option<TypeId> {
    subst.iter().find(|(d, _)| *d == def).map(|&(_, ty)| ty)
}

/// For concrete types, as lowering has them: `ListIntoIter<i32>::Item` is `i32`. With `kept`,
/// each distinct type in it stays itself, `Color<Linear>`, as a type argument does, to say
/// which impl is meant; otherwise it's what it's made like, as a value's type is.
pub fn resolve_assoc(table: &mut TypeTable, impls: &Impls, ty: TypeId, kept: bool) -> TypeId {
    let t = match kept {
        true => table.parts(ty).clone(),
        false => table.get(ty).clone(),
    };
    if t.children().is_empty() {
        return ty;
    }
    let inner = t.map_children(|child| resolve_assoc(table, impls, child, kept));
    let inner = table.intern(inner);
    let Ty::Assoc {
        base,
        trait_,
        index,
    } = *table.get(inner)
    else {
        return inner;
    };
    let Some((i, args)) = find_impl(impls, table, trait_, base, &[], &|t| t) else {
        return inner;
    };
    let Some(written) = impls[i].types.get(index).copied().flatten() else {
        return inner;
    };
    let found = substitute(table, written, &impls[i].subst(&args));
    resolve_assoc(table, impls, found, kept)
}

/// Whether values of type `ty` have the operators of trait `lang` built in, as numbers have
/// `+` and `<`: they meet a bound of it, and can't implement it themselves.
/// Whether `ty` copies without an `impl Copy` for it: numbers, `bool`s, `char`s, pointers,
/// references that don't change what they refer to, structs marked `copy`, and optionals and
/// arrays of what copies. As the type checker's `is_copy` has it.
fn always_copied(
    impls: &Impls,
    table: &TypeTable,
    ty: &Ty,
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> bool {
    match ty {
        Ty::Int(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::Pointer
        | Ty::Ref { mutable: false, .. } => true,
        // A distinct type made like a number, `bool` or `char` is copied as that is.
        Ty::Struct(def, _) => impls.copy_structs.contains(def) || impls.distinct_primitives.contains_key(def),
        &Ty::Optional(inner) | &Ty::Array { element: inner, .. } => {
            let inner = resolve(inner);
            always_copied(impls, table, table.get(inner), resolve)
                || copy_trait(impls).is_some_and(|copy| field_has(impls, table, copy, inner, resolve, 0))
        }
        _ => false,
    }
}

/// Whether an `impl Copy` makes `ty` copy: one for it whose parameters bound by `Copy` are
/// given types that copy, as `copies` says. `impl Copy for Pair<T> where T is Copy` is `Pair<i32>`'s,
/// not `Pair<string>`'s.
pub fn impl_copies(
    impls: &Impls,
    table: &TypeTable,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
    copies: &mut dyn FnMut(TypeId) -> bool,
) -> bool {
    let found = copy_impl(impls, table, ty, resolve);
    impl_makes_copy(impls, found.as_ref(), copies)
}

/// The `impl Copy` for `ty`, if there is one, with the types it's given for its parameters:
/// what [`impl_makes_copy`] asks about.
pub fn copy_impl(
    impls: &Impls,
    table: &TypeTable,
    ty: TypeId,
    resolve: &dyn Fn(TypeId) -> TypeId,
) -> Option<(Id<ImplDef>, Vec<TypeId>)> {
    let copy = copy_trait(impls)?;
    find_impl(impls, table, copy, ty, &[], resolve)
}

/// Whether the `impl Copy` [`copy_impl`] found makes its type copy: the types it's given for
/// parameters bound by `Copy` copy, as `copies` says.
pub fn impl_makes_copy(
    impls: &Impls,
    found: Option<&(Id<ImplDef>, Vec<TypeId>)>,
    copies: &mut dyn FnMut(TypeId) -> bool,
) -> bool {
    let (Some(copy), Some((index, args))) = (copy_trait(impls), found) else {
        return false;
    };
    (impls.list[*index].params.iter().zip(args)).all(|(param, &arg)| {
        let bounds = impls.param_bounds.get(param).map(Vec::as_slice).unwrap_or(&[]);
        !bounds.contains(&copy) || copies(arg)
    })
}

/// The language's `Copy`, if the standard library is loaded.
fn copy_trait(impls: &Impls) -> Option<DefId> {
    impls
        .lang
        .iter()
        .find(|&(_, &l)| l == LangTrait::Copy)
        .map(|(&d, _)| d)
}

/// Whether `ty` is an enum: what `T is enum` asks of it.
pub fn is_enum(impls: &Impls, ty: &Ty) -> bool {
    matches!(ty, Ty::Struct(def, _) if impls.fields.get(def).is_some_and(|f| f.is_enum))
}

pub fn builtin_operator(ty: &Ty, lang: LangTrait) -> bool {
    match lang {
        LangTrait::Add | LangTrait::Subtract | LangTrait::Multiply | LangTrait::Divide => {
            matches!(ty, Ty::Int(_) | Ty::Float(_))
        }
        LangTrait::Negate => {
            matches!(ty, Ty::Int(int) if int.is_signed()) || matches!(ty, Ty::Float(_))
        }
        LangTrait::Compare => matches!(ty, Ty::Int(_) | Ty::Float(_) | Ty::Char),
        LangTrait::Eq => matches!(
            ty,
            Ty::Int(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::Pointer
        ),
        LangTrait::AddTo
        | LangTrait::Iterator
        | LangTrait::IterRef
        | LangTrait::IterMut
        | LangTrait::IterOwned
        | LangTrait::From
        | LangTrait::Drop
        | LangTrait::Copy
        | LangTrait::Share
        | LangTrait::Index
        | LangTrait::IndexMut
        | LangTrait::Display
        | LangTrait::Collect
        | LangTrait::Enum
        | LangTrait::Downcast
        | LangTrait::Cast
        | LangTrait::Parallel
        | LangTrait::Owned => false,
        LangTrait::Integer => matches!(ty, Ty::Int(_)),
    }
}

pub fn primitive_of(ty: &Ty) -> Option<som_ast::Primitive> {
    use crate::ty::FloatTy;
    use som_ast::Primitive as P;
    Some(match ty {
        Ty::Int(int) => P::Int(*int),
        Ty::Float(FloatTy::F32) => P::F32,
        Ty::Float(FloatTy::F64) => P::F64,
        Ty::Bool => P::Bool,
        Ty::Char => P::Char,
        Ty::Str => P::Str,
        Ty::CStr => P::CStr,
        _ => return None,
    })
}

/// The trait `func` is a method of, or implements one of, and that method as the trait
/// declares it.
pub fn declared_in_trait(
    ast: &som_ast::Ast,
    names: &som_resolve::Names,
    impls: &Impls,
    func: som_ast::Id<som_ast::Func>,
) -> Option<(DefId, som_ast::Id<som_ast::Func>)> {
    let f = &ast.funcs[func];
    if f.in_trait {
        let this = *names.type_params(func).first()?;
        return Some((*names.bounds(this).first()?, func));
    }
    let trait_ = impls.iter().find(|i| i.methods.contains(&func))?.trait_?;
    let som_resolve::DefKind::Trait(t) = names.def(trait_).kind else {
        return None;
    };
    let declared = (ast.traits[t].methods.iter().copied()).find(|&m| ast.same_method(m, func))?;
    Some((trait_, declared))
}

/// Whether values call `func` with `.`: it isn't a trait's, or its trait marks it `pub`.
pub fn on_values(
    ast: &som_ast::Ast,
    names: &som_resolve::Names,
    impls: &Impls,
    func: som_ast::Id<som_ast::Func>,
) -> bool {
    declared_in_trait(ast, names, impls, func)
        .is_none_or(|(_, declared)| ast.funcs[declared].on_values)
}


