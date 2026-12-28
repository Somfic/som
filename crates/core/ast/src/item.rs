use crate::{Expr, Id, Ident, Path, Span, TypeExpr};
use std::path::PathBuf;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Item {
    Func(Id<Func>),
    Struct(Id<Struct>),
    Use(Use),
    Extern(Extern),
    Impl(Impl),
    Trait(Id<Trait>),
    Alias(Alias),
    Const(Id<Const>),
}

/// `@attribute(Struct | Field)` above a struct or a trait: what `@Name` can be written above.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttributeTargets {
    pub structs: bool,
    pub enums: bool,
    pub fields: bool,
}

/// `@Range(0, 120)` or `@Eq` above a struct, an enum or a field.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Attribute {
    /// Its span takes in the `@`.
    pub name: Ident,
    /// With parentheses after it: a function nothing can name, giving the attribute's struct
    /// made of what's in them, which `@attribute(f, Range)` in an `@for` calls.
    pub value: Option<Id<Func>>,
}

/// Its value is made of literals, operators, casts, other constants and arrays or structs of
/// those; each use stands for it.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Const {
    pub doc: Option<String>,
    pub visibility: Visibility,
    pub name: Ident,
    pub ty: Option<Id<TypeExpr>>,
    pub value: Id<Expr>,
    /// `@const f(x)` written as an expression ([`Expr::InPlace`]), which gives its type.
    pub in_place: bool,
}

impl Const {
    /// The name of one written in place, or of a check on its own: `@assert(…);`.
    pub const UNNAMED: &'static str = som_lang::Builtin::Const.name();

    pub fn is_named(&self) -> bool {
        &*self.name.name != Self::UNNAMED
    }
}

/// `lib`: every module of its library (or of the program, for one of a program's own). `mod`: its module, the folder
/// it's in. Private: its own file, and for a field, method or property also its type's `impl` blocks, wherever they are.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Visibility {
    #[default]
    Private,
    Module,
    Package,
    Public,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Alias {
    pub doc: Option<String>,
    pub visibility: Visibility,
    pub name: Ident,
    pub generics: Vec<Generic>,
    pub ty: Id<TypeExpr>,
    /// `type Color = distinct Vec3;`: a type of its own, made the same way as `ty`, not
    /// another name for it. It has `ty`'s operators, and of its methods those its impl blocks
    /// `use`; a value converts to and from `ty` with `as`.
    pub distinct: bool,
}

/// `pub use Vec3::{mix, clamp};` among an impl block's members.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct MethodUse {
    pub from: Path,
    pub names: Vec<Ident>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Use {
    pub path: Path,
    /// `use wgpu as gpu3d`: the name it's called by here, `gpu3d::Gpu`, in place of its own.
    pub alias: Option<Ident>,
    /// The `*` of `use som::io::*`: its functions and constants are named alone too, `println`.
    pub all: Option<Span>,
    /// `pub use som::collections;`: whoever sees this module sees what it uses too, as if
    /// written here.
    pub public: bool,
}

/// Linked from `library`, or from libc when no library is named.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Extern {
    /// From `extern` to the closing `}` or `;`, not counting a `use` before it.
    pub span: Span,
    pub library: Option<String>,
    pub library_span: Option<Span>,
    /// `extern "raylib" from "raylib.h"`, and where it's written.
    pub header: Option<(String, Span)>,
    pub use_module: bool,
    /// `pub use extern "stb"`: whoever sees this module sees the library's too.
    pub public: bool,
    /// `use extern "stb_image" as image2d`: the name the library's module is called by.
    pub alias: Option<Ident>,
    /// The `*` of `use extern "raylib"::*`, as a [`Use`]'s.
    pub all: Option<Span>,
    /// Set while loading, when it's not the one the block is written in: a library's
    /// functions go in a module named after it (`raylib::InitWindow`).
    pub module: Option<crate::ModuleId>,
    pub funcs: Vec<Id<Func>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Impl {
    pub target: Path,
    pub target_args: Vec<Id<TypeExpr>>,
    /// A type that isn't a struct: `bool` in `impl Add for bool`. `target` is then just its
    /// text, for showing.
    pub target_ty: Option<Id<TypeExpr>>,
    /// `impl Drop for Rc`: the name alone, for every `Rc`, whose parameters are the struct's own. Settled once
    /// every module is loaded (`som_parser::settle_impls`), which gives `generics` and `target_args` them: then it isn't
    /// bare, unless there's no such struct.
    pub bare: bool,
    /// What its `where` says, as written: `T is Hash`, `N: usize`. `generics` say it too.
    pub wheres: Vec<Generic>,
    pub trait_: Option<(Path, Vec<Id<TypeExpr>>)>,
    pub types: Vec<(Ident, Id<TypeExpr>)>,
    pub generics: Vec<Generic>,
    pub methods: Vec<Id<Func>>,
    /// Named through the type, `f32::PI`, or `Self::PI` inside.
    pub consts: Vec<Id<Const>>,
    /// `pub use Vec3::{mix, clamp};` in a distinct type's impl block: the methods of the type
    /// it's made like that it has too, taking and giving it where they took and gave that.
    pub uses: Vec<MethodUse>,
    /// Where missing methods go.
    pub close: som_base::Span,
    /// In `@for T in @Eq { … }`: the attribute whose marked types it's for.
    pub attribute: Option<Ident>,
    /// Where its parameters are written: none for one the compiler makes.
    pub written: Option<ImplHeader>,
    /// Inside an `@if` there: left out for a type whose fields don't meet its bounds, rather
    /// than an error.
    pub optional: bool,
}

/// An impl block's header as written.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ImplHeader {
    /// From after `impl` to the end of what its `where` says.
    pub header: som_base::Span,
    /// The `<T>` of `impl<T> List<T>`, which says what a `where` would, and that of `List<T>`.
    pub params: Option<som_base::Span>,
    pub args: Option<som_base::Span>,
    /// Where in the file the target ends, its arguments with it.
    pub target_end: usize,
    pub said: Vec<Said>,
}

/// What an impl's header says of a parameter: `T is Hash`, `N: usize`, or only `T`, `plain`.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Said {
    pub name: Box<str>,
    pub span: som_base::Span,
    pub plain: bool,
    /// `N: usize`.
    pub typed: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Trait {
    pub doc: Option<String>,
    pub visibility: Visibility,
    pub name: Ident,
    pub generics: Vec<Generic>,
    pub types: Vec<AssocType>,
    /// `type Predicate = fn(&Self::Item) -> bool;`: names the trait gives types, in terms of
    /// `Self` and its parameters. Implementations don't write them.
    pub aliases: Vec<TraitAlias>,
    /// `trait IndexMut: Index`: whatever implements it implements these too.
    pub supers: Vec<Path>,
    /// Generic over `Self` first, then the trait's generics, then its own. One with a body
    /// is what implementations get if they don't write it.
    pub methods: Vec<Id<Func>>,
    /// The functions its methods' parameters' defaults are kept as.
    pub defaults: Vec<Id<Func>>,
    /// `@attribute(Struct | Enum)` above it: `@Name` marks a type for the impls of an `@for`.
    pub attribute_on: Option<AttributeTargets>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct AssocType {
    pub doc: Option<String>,
    pub name: Ident,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct TraitAlias {
    pub doc: Option<String>,
    pub name: Ident,
    pub ty: Id<TypeExpr>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Func {
    pub doc: Option<String>,
    /// A trait's methods, and its implementations', are as visible as the trait.
    pub visibility: Visibility,
    pub name: Ident,
    pub generics: Vec<Generic>,
    /// `where T is Compare` after its signature: what the parameters it has from its impl have to be, for the
    /// type to have it. Once every module is loaded, `generics` say it too.
    pub wheres: Vec<Generic>,
    pub params: Vec<Param>,
    /// `fn embed(path: string) -> [u8; @file_size(path)]`: a parameter its types name is also
    /// a value parameter, which the types mean, given the argument, known while compiling.
    /// Each as the generic it is, then the parameter it's from.
    pub from_params: Vec<(usize, usize)>,
    pub returns: Option<Id<TypeExpr>>,
    /// `-> @impossible`: it never returns, so a call of it stands for a value of any type.
    pub never_returns: bool,
    pub body: Option<Id<Expr>>,
    pub variadic: bool,
    /// The extern symbol, when that isn't its name: som's `init_window` is raylib's
    /// `InitWindow`. Worked out while checking.
    pub link_name: Option<Box<str>>,
    /// `@c_type("int (const char *, ...)")` on an extern: its type as C declares it.
    pub c_type: Option<Box<str>>,
    /// `@weak` on an extern: the program links without it, its address then null, so
    /// `f as * != mem::null()` says whether it can be called.
    pub weak: bool,
    /// Worked out while checking.
    pub library: Option<PathBuf>,
    /// A signature implementations follow, not a function of its own.
    pub in_trait: bool,
    /// `pub fn next` in a trait: called on values too, `iter.next()`. Without it, a trait's
    /// method is only called through the trait, `Collect::add(&mut all, value)`.
    pub on_values: bool,
    /// `prop len: usize`, read as `list.len`, taking an unwritten `&self`. Properties are
    /// named apart from methods, so a type can have a `len` of each.
    pub prop: bool,
    /// `prop mut x = .components[0]`: a property that names a place inside its `self`,
    /// fields and indexes written out, so it can be assigned to and lent as `&mut` too.
    pub writable: bool,
    /// `@require i < self.len`: known to hold wherever it's called.
    pub requires: Vec<Where>,
    /// `@contract result < .capacity`: what's so of what it gives, `result`.
    pub ensures: Vec<Where>,
    /// `@contract kernel(i) => i < items.len`: what's so of what a parameter that's a
    /// function is called with.
    pub calls: Vec<CallFact>,
    /// `@effect .len += 1`, `@unchanged .len`: how its `self`'s properties change, for what's
    /// known of them.
    pub effects: Vec<Effect>,
    /// `@test`: run by `som test`, and otherwise reached from nothing.
    pub test: bool,
    /// `@draft` above it, or `@draft file` first in its file: what isn't proven in it is checked as the program
    /// runs.
    pub draft: bool,
    /// `@if N >= 3 { pub prop z … }` around it, among an impl block's members: what has to
    /// hold, of the block's parameters, for a type to have it.
    pub when: Vec<Id<Expr>>,
}

/// `@require i < self.len, "a position in it"`: the reason is for error messages.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Where {
    pub condition: Id<Expr>,
    pub reason: Option<Box<str>>,
}

/// `@contract kernel(i) => i < items.len`: each value function parameter `callee` is called
/// with, named `params`, has `fact` hold of it. A closure given for it relies on that.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct CallFact {
    pub callee: Ident,
    pub params: Vec<Ident>,
    pub fact: Where,
}

/// `@effect .len += 1` on `push`: what a property of `self` is after a call, from what it was.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Effect {
    pub prop: Ident,
    pub change: EffectChange,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectChange {
    /// `len + 1`, `len - 1`: as much more. `len` alone, as it was, is 0 more.
    Add(i128),
    /// `len = 0`.
    Set(i128),
    /// `is_open = false`.
    Is(bool),
    /// `capacity + 1 or more`: grown by at least as much, how much more not known.
    AtLeast(i128),
    /// `.len = N`, `.len = values.len`: what an expression of the function's parameters is
    /// at the call.
    SetTo(Id<Expr>),
    /// `.len += other.len`.
    AddBy(Id<Expr>),
    /// `@unchanged each`: its elements stay among those it had, but what it's given of their
    /// type, a `T` or `T?`, which may be added: `push`, `pop`, `swap`. What's known of every
    /// one of them, from an `each` in a `@contract`, is kept. Its `prop` is the `each`.
    Elements,
}

/// `T`, `T is Hash + Eq`, or a value parameter, `N: usize`.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Generic {
    pub name: Ident,
    pub ty: Option<Id<TypeExpr>>,
    pub bounds: Vec<Bound>,
    /// `F is fn(&T) -> bool`: what calling an `F` takes and gives. A function, or a function's
    /// address, that does.
    pub signature: Option<Id<TypeExpr>>,
    /// `Self` in `trait Add<Other = Self>`. Only a struct's or a trait's parameters have one.
    pub default: Option<Id<TypeExpr>>,
    /// The module its type and signature are written in, if that isn't the one it's in: a struct's parameter,
    /// in an impl for every one of that struct.
    pub from: Option<crate::ModuleId>,
}

impl Generic {
    /// Has it be what `other`, another of the same name, says too.
    pub fn say(&mut self, other: Generic) {
        self.ty = self.ty.or(other.ty);
        self.signature = self.signature.or(other.signature);
        self.bounds.extend(other.bounds);
    }
}

impl Func {
    /// How many of its parameters a call has to give, `self` among them: those before the first
    /// with a default.
    pub fn required(&self) -> usize {
        (self.params.iter().position(|p| p.default.is_some())).unwrap_or(self.params.len())
    }

    /// Whether generic `i` is written in `<…>`: not one made for a parameter its types name.
    pub fn is_written_generic(&self, i: usize) -> bool {
        !self.from_params.iter().any(|&(g, _)| g == i)
    }

    /// The generics written in `<…>`, without those made for parameters its types name.
    pub fn written_generics(&self) -> impl Iterator<Item = &Generic> {
        (self.generics.iter().enumerate())
            .filter(|&(i, _)| self.is_written_generic(i))
            .map(|(_, g)| g)
    }
}

/// A trait a generic parameter has to implement: `Hash`, or `Call<&I::Item, bool>`.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Bound {
    pub trait_: Path,
    /// What's left out is the trait's default.
    pub args: Vec<Id<TypeExpr>>,
    /// `Iterator<Item = T>`: what the trait's associated types have to be.
    pub assoc: Vec<(Ident, Id<TypeExpr>)>,
    /// The trait and its arguments, `>` included.
    pub span: Span,
    /// `T is @fields Eq`: of each of `T`'s fields, not `T` itself.
    pub on: BoundOn,
    /// The bound read as a type, for `P is Predicate<&T>` naming an alias of a function's type.
    pub as_type: Option<Id<TypeExpr>>,
    /// The module it's written in, if that isn't the one it's in, as [`Generic::from`].
    pub from: Option<crate::ModuleId>,
}

/// What a bound is on: the parameter itself, `T is Eq`, or each of its fields.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoundOn {
    #[default]
    Type,
    /// `T is @fields Eq`: every field, private ones too.
    Fields,
    /// `T is @pub_fields Describe`: the fields seen from where the implementation is written.
    PubFields,
}

impl Bound {
    /// Just a trait, nothing given: `Self: Trait` in a trait's own methods.
    pub fn of(trait_: Path) -> Bound {
        let span = trait_.span();
        Bound {
            trait_,
            args: Vec::new(),
            assoc: Vec::new(),
            span,
            on: BoundOn::Type,
            as_type: None,
            from: None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Param {
    pub name: Ident,
    pub ty: Option<Id<TypeExpr>>,
    /// `out remainder: i32`: passed as a pointer, like `&mut i32`, for the function to fill
    /// in.
    pub out: bool,
    pub mutable: bool,
    /// `width: i32 = 800`: what it is when a call leaves it out, as a function nothing can name,
    /// generic as the one it's a parameter of, its body the value, called for each such call.
    pub default: Option<Id<Func>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Struct {
    pub doc: Option<String>,
    pub visibility: Visibility,
    pub name: Ident,
    pub generics: Vec<Generic>,
    pub fields: Vec<Field>,
    /// An enum's: it has no `fields` of its own; each variant has its own.
    pub variants: Option<Vec<Variant>>,
    /// `string` in `enum Header: string`: the type of its variants' values, which `as` gives.
    pub value_ty: Option<Id<TypeExpr>>,
    /// Set for structs imported from a C header, which are plain data, and for enums whose
    /// variants hold nothing.
    pub copy: bool,
    /// `extern struct Sqlite3;`: only C sees inside. Its values are pointers to one, which
    /// som can pass around but not look into or create.
    pub handle: bool,
    /// `@Copy @Icon("heart")` above it.
    pub attributes: Vec<Attribute>,
    /// `@attribute(Field)` above it: it's an attribute itself, its fields what it takes.
    pub attribute_on: Option<AttributeTargets>,
}

impl Struct {
    pub fn is_enum(&self) -> bool {
        self.variants.is_some()
    }

    pub fn variants(&self) -> &[Variant] {
        self.variants.as_deref().unwrap_or(&[])
    }

    /// Every variant's fields, one variant after another: how the payload is laid out.
    pub fn payload(&self) -> impl Iterator<Item = &Field> {
        self.variants().iter().flat_map(|v| &v.fields)
    }

    /// The number `as` converts it to: the one written after it, `W = 87`, or as in C, one more
    /// than the variant before it's (the first's is 0).
    pub fn variant_value(&self, variant: usize) -> i128 {
        let variants = self.variants();
        let mut value = -1;
        for v in &variants[..=variant] {
            value = match v.value {
                Some(VariantValue::Number(n)) => n,
                _ => value + 1,
            };
        }
        value
    }

    pub fn has_values(&self) -> bool {
        self.variants().iter().any(|v| v.value.is_some())
    }

    pub fn payload_start(&self, variant: usize) -> usize {
        self.variants()[..variant]
            .iter()
            .map(|v| v.fields.len())
            .sum()
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Variant {
    pub doc: Option<String>,
    pub name: Ident,
    pub kind: VariantKind,
    /// `W = 87`, or `Circle(f32) = 2` of one holding values. Only what `as` gives changes;
    /// which variant a value is stays as it is.
    pub value: Option<VariantValue>,
    /// Numbered `0`, `1`, … for `Circle(f32)`.
    pub fields: Vec<Field>,
}

/// What's after a variant's `=`, of its enum's [`Struct::value_ty`].
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub enum VariantValue {
    /// Where that's an integer type.
    Number(i128),
    /// Where it's any other, `"content-type"`: what the enum's `Cast` gives for the variant.
    Given(Id<Expr>),
}

impl Variant {
    /// `Jump(address: u16)`: values by position whose fields have names, so it's made and
    /// matched by them too, `Jump(address: 16)`.
    pub fn named_by_position(&self) -> bool {
        self.kind == VariantKind::Tuple
            && (self.fields.first()).is_some_and(|f| !f.name.name.starts_with(|c: char| c.is_ascii_digit()))
    }

    /// The `i`th `@contract` written above it: a function of the enum's, which nothing can name,
    /// taking its fields.
    pub fn fact_name(&self, i: usize) -> String {
        format!("@contract.{}.{i}", self.name.name)
    }

    /// Whether it's made and matched by its fields' names: `Draw { x, y }`, `Jump(address: a)`.
    pub fn has_names(&self) -> bool {
        self.kind == VariantKind::Named || self.named_by_position()
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantKind {
    Unit,
    Tuple,
    Named,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Field {
    pub doc: Option<String>,
    /// A variant's fields are as visible as the enum.
    pub visibility: Visibility,
    pub name: Ident,
    pub ty: Id<TypeExpr>,
    /// `@Range(0, 10)` above it, which `@attribute(f, Range)` reads in a `@for` over the fields.
    pub attributes: Vec<Attribute>,
    /// `about: string = ""`: what it is when a constructor leaves it out, as a function of
    /// the struct's that nothing can name, its body the value, called each time one is made.
    pub default: Option<Id<Func>>,
}
