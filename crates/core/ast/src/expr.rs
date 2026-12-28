use crate::{Id, Ident, Path, TypeExpr};

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Expr {
    Hole,
    /// `f32` in `@if T == f32`. Only a primitive: a name, `T` or `Point`, is an
    /// [`Expr::Var`] the resolver finds a type for.
    Type(Id<TypeExpr>),
    /// `fail value`: the function gives up, failing with `value`, in a function giving a `T!`.
    /// In the `else` of a failure, `fail "reading the port"` says what was being done.
    Raise(Id<Expr>),
    /// `value?`: what the `T!` `value` holds, or if it failed, the function fails with it.
    Propagate(Id<Expr>),
    /// `@const f(x)`: a constant with no name ([`crate::Const::in_place`]).
    InPlace(Id<crate::Const>),
    Int(i128),
    Float(f64),
    Bool(bool),
    /// `'a'`: a `char`, or a `u8` where one is expected, if it's ASCII.
    Char(char),
    Str(Box<str>),
    None,
    Array(Vec<Id<Expr>>),
    Cast {
        value: Id<Expr>,
        ty: Id<TypeExpr>,
    },
    /// `each .sparse`, only in a `@contract`: any one of what's in it, unwrapped where it's
    /// an optional, so `each .sparse < .dense.len` is said of every place that has a value.
    Each(Id<Expr>),
    /// `value as? ty`: a `ty?`, with the value if it is one. What `Downcast` says.
    TryCast {
        value: Id<Expr>,
        ty: Id<TypeExpr>,
    },
    /// Either end can be left out where something else knows it: `s.slice(1..)`.
    Range {
        start: Option<Id<Expr>>,
        end: Option<Id<Expr>>,
        /// `a..=b`: up to and including `b`.
        inclusive: bool,
    },
    ArrayRepeat {
        value: Id<Expr>,
        count: Id<TypeExpr>,
    },
    Var(Path),
    Binary {
        op: BinOp,
        lhs: Id<Expr>,
        rhs: Id<Expr>,
    },
    Not(Id<Expr>),
    /// A literal's minus is part of it: `-1` is `Int(-1)`.
    Neg(Id<Expr>),
    BitNot(Id<Expr>),
    /// `@impossible`: a value of whatever type is expected there, as it's never used.
    Impossible,
    /// `@builtin`: the body of a function of the standard library that the compiler makes.
    Builtin,
    Borrow {
        mutable: bool,
        expr: Id<Expr>,
    },
    Deref(Id<Expr>),
    /// `out name`, as an argument: declares `name` in the surrounding block, zeroed, and
    /// passes `&mut name` for the function to fill in.
    Out(Ident),
    Assign {
        target: Id<Expr>,
        value: Id<Expr>,
    },
    Call {
        callee: Path,
        /// `Alloc<i32>::with_capacity(10)`: the arguments of the type whose function it is.
        owner_args: Vec<Id<TypeExpr>>,
        type_args: Vec<Id<TypeExpr>>,
        args: Vec<Id<Expr>>,
    },
    /// An anonymous function: `n => *n > limit`, `(a, b) => a + b`, `() => { … }`. It reads
    /// the variables around it that its body uses: its captures.
    Closure {
        params: Vec<crate::Param>,
        body: Id<Expr>,
    },
    /// Calling a function's address: `ops[0](5)`, `(pick())(x)`. A name, `f(x)`, is a
    /// `Call`, even when it names a variable.
    CallValue {
        callee: Id<Expr>,
        args: Vec<Id<Expr>>,
    },
    MethodCall {
        receiver: Id<Expr>,
        method: Ident,
        args: Vec<Id<Expr>>,
    },
    Field {
        object: Id<Expr>,
        field: Ident,
    },
    Index {
        object: Id<Expr>,
        index: Id<Expr>,
    },
    Construct {
        ty: Path,
        /// Left out, the fields' values decide them.
        args: Vec<Id<TypeExpr>>,
        fields: Vec<(Ident, Id<Expr>)>,
        /// `..base`: the fields not given are its.
        base: Option<Id<Expr>>,
    },
    Conditional {
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    },
    Fallback {
        optional: Id<Expr>,
        fallback: Id<Expr>,
    },
    /// `parse(text) else e => …`: what the `T!` `failable` holds, or if it failed, `body`,
    /// with `error`, a name, bound to why.
    Recover {
        failable: Id<Expr>,
        error: Id<Pattern>,
        body: Id<Expr>,
    },
    Match {
        scrutinee: Id<Expr>,
        arms: Vec<Arm>,
    },
    /// `"total: {n}"`: each value written through `Display`.
    Interpolated(Vec<Part>),
    Block {
        stmts: Vec<Id<Stmt>>,
        value: Option<Id<Expr>>,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub enum Part {
    /// An `Expr::Str`.
    Text(Id<Expr>),
    Value(Id<Expr>),
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Arm {
    pub pattern: Id<Pattern>,
    pub body: Id<Expr>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Pattern {
    Wildcard,
    /// A bare name that's one of an enum's variants, like `Empty`, is that variant instead;
    /// the resolver tells them apart.
    Binding {
        name: Ident,
        mutable: bool,
    },
    Int(i128),
    Bool(bool),
    Str(Box<str>),
    /// Any other pattern matched against an optional matches the value it holds.
    None,
    /// `fail e`, `fail ParseError::Empty`: a `T!` that failed, with what it failed with. A
    /// name takes the `Error`; anything else matches the value of its type `fail` was given.
    /// Any other pattern matched against a `T!` matches the `T` it holds.
    Failed(Id<Pattern>),
    /// `"a" | "b"`: whatever any of them matches, two at least. None of them binds a name.
    Either(Vec<Id<Pattern>>),
    Variant {
        path: Path,
        fields: PatternFields,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum PatternFields {
    Unit,
    Tuple(Vec<Id<Pattern>>),
    /// `rest` if `..` leaves the others out.
    Named {
        fields: Vec<(Ident, Id<Pattern>)>,
        rest: bool,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    LessThan,
    GreaterThan,
    LessThanOrEqual,
    GreaterThanOrEqual,
    Equals,
    NotEquals,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    /// Shifted by `a`'s width or more, no bits are left: `0`, or for `>>` of a negative
    /// number, `-1`.
    ShiftLeft,
    ShiftRight,
    /// `+%`, `-%`, `*%`: integers only, wrapping round past either end of their type, as hashes and
    /// random numbers want. A plain `+` that goes past an end stops the program.
    AddWrapping,
    SubtractWrapping,
    MultiplyWrapping,
    /// `+|`, `-|`, `*|`: integers only, kept at the end of their type they'd go past.
    AddSaturating,
    SubtractSaturating,
    MultiplySaturating,
}

/// What `+`, `-` or `*` does past either end of its integer type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// Stops the program: a plain `+`.
    Stop,
    /// Goes round to the other end: `+%`.
    Wrap,
    /// Stays at the end: `+|`.
    Saturate,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Stmt {
    Use(crate::Use),
    /// Its value can't name the function's locals.
    Const(Id<crate::Const>),
    Let {
        name: Ident,
        mutable: bool,
        ty: Option<Id<TypeExpr>>,
        value: Id<Expr>,
    },
    Expr(Id<Expr>),
    Loop {
        body: Vec<Id<Stmt>>,
    },
    While {
        condition: Id<Expr>,
        body: Vec<Id<Stmt>>,
    },
    /// `break x;` leaves the `for` loop whose variable is `x`, and every loop inside it.
    Break(Option<Ident>),
    Return(Option<Id<Expr>>),
    /// `continue x;` goes on with the next `x` of the `for` loop whose variable it is.
    Continue(Option<Ident>),
    For {
        name: Ident,
        mutable: bool,
        iterable: Id<Expr>,
        body: Vec<Id<Stmt>>,
    },
    /// The condition is a `bool`, or an optional: `if x` is `if x != none`.
    If {
        condition: Id<Expr>,
        then: Vec<Id<Stmt>>,
        otherwise: Option<Vec<Id<Stmt>>>,
    },
}
