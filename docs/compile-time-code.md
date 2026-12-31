# Compile-time code

*Design spec. Status: steps 0–12 done, step 13's `@for` around items, and step 14's
`@for (i, v) in Kind` among `match` arms and `@for f in Point` among statements, in `crates/compiler/8-comptime`: `@const` with
calls, loops, recursion, heap memory and text while compiling; structs, enums, arrays,
optionals and text as values; constants in impl blocks and function bodies; `@const` as an
expression; `@assert` and `@panic`; `@const` once per generic instance; and `@for` and `@if`,
including over a generic function's or impl block's `N`. The rest is proposed.*

Som code can already be worked out while compiling, but only a little of it: a `const` can be
literals, operators, casts and other constants, and nothing else. This spec lets **any som
code run while compiling**, written in the same som as the rest of the program. The same
`fn` works in both places: called at run time it runs then, called from an `@const` it runs
while compiling, and only its result ends up in the program.

The idea comes from Zig (`comptime`, `inline for`) and Jai (`#run`, `#insert`). Som's
version is built on what it already has: `const`, value generics like `<N: usize>`, and `@`
for things the compiler does (`@require`, `@impossible`).

---

## 1. The syntax

There are four things, and each has a single meaning:

| Written | Means | Runs |
|---|---|---|
| `@const X = expr` | A named constant. `expr` can now call functions | While compiling |
| `@const expr` / `@const { … }` | This value, worked out where it's written | While compiling |
| `@f(args)` / `@a::f(args)` | A call of an ordinary `fn`, the same as `@const f(args)`. On its own at the top level, a check: `@assert(…)`. A built-in's name (`@impossible`, `@ident`, …) always means the built-in | While compiling |
| `@for x in xs { … }` | One copy of the body for each `x` | The loop while compiling, the copies at run time |
| `@if cond { … } else { … }` | Only the branch `cond` picks exists | The choice while compiling, the branch at run time |

The rule: **`@` marks the parts of the program the compiler settles statically.** That
includes named constants, so the plain `const` keyword goes away: every constant is
`@const X = …`, from `@const CELLS = COLS * ROWS` to `@const SHAPES = all_rotations()`.
There's one spelling, and reading any line tells you what's settled while compiling.

`@const` evaluates. `@for` and `@if` don't run their bodies while compiling: they decide which
code exists. In Zig these are `comptime { }` and `inline for`.

### Grammar

```
item  := …
       | ("pub" | "mod")? "@const" name (":" type)? "=" expr ";"
       | "@" path "(" args ")" ";"   // a check run while compiling: `@assert(…);`

expr  := …
       | "@const" unary_expr          // binds like `-` and `!`
       | "@const" block
       | "@" path "(" args ")"        // a call while compiling; `path` isn't a built-in

stmt  := …
       | "@for" pattern "in" expr block
       | "@if" expr block ("else" (block | stmt_if_static))?
```

A declaration and an expression both start with `@const`. In a function body the parser
tells them apart by what follows: a name and then `:` or `=` is a declaration
(`@const LIMIT = 10`), and anything else is an expression (`@const f(x)`).

`@const` binds like a prefix operator, so `@const f(x) + 1` is `(@const f(x)) + 1`. To cover
more, use a block or parentheses. This keeps it from silently swallowing the rest of a line.

### What counts as statically known

A *static* expression is one the compiler can work out without running the program:

- literals, and arrays and structs of statically known values
- constants, and `usize::MAX` and the other limits
- a generic value parameter (`N` in `struct Buffer<N: usize>`), in monomorphized code
- calls whose arguments are all statically known
- `@const` anything
- the built-ins in [section 5](#5-built-ins)

`@for`'s iterable, `@if`'s condition, and everything an `@const` uses must be
static. Naming a local or a parameter there is a `ConstNotKnown` error that points at the
name: "`n` is only known when the program runs".

### Replacing `const`

Every `const` in the std library, the examples and the corpus becomes `@const`, including
associated constants: `pub const PI = …` becomes `pub @const PI = …`. There's no transition:
`const` is no longer read as a constant at all, and is an ordinary name.

### Constants without a type: numbers

A whole number written out is whatever number type it's used as, a float too where that float
holds it exactly (`let x: f32 = 640`; `16777217` as an `f32` is `LiteralNotExact`), and an
`i32` where nothing decides. In a bit operation (`~`, `&`, `|`, `^`, `<<`, `>>`) it's an
integer. A float written out is any float type, an `f64` where nothing decides.

A constant without a written type whose value is a number written out, or arithmetic of
those and of other such constants, is the same at each use: `@const W = 640` is a `usize`
counting, a `u32` hashing and an `f32` in float maths, as `640` written there would be. Its
value is worked out once, by its initializer, as one that runs code is (4.3), and made the
type of each use there (`ConstKind::as_number_of`); each use is checked to fit, as a literal
is. `W / H` of two used as `f32`s is float division, as `640.0 / 360.0` is. A constant with a
written type, `@const W: usize = 640`, or one whose value runs code, is that one type.

---

## 2. Examples

### Tables computed while compiling

`example/tetris/main.som` writes out 28 rotation masks by hand. Instead, it writes the 7
pieces and lets the compiler rotate them:

```rust
/// Turns a 4x4 mask a quarter clockwise, inside its top-left `size`×`size` box.
fn rotate(mask: i32, size: i32) -> i32 {
    let mut turned = 0
    for y in 0..size {
        for x in 0..size {
            if filled(mask, x, y) {
                // (x, y) moves to (size - 1 - y, x)
                turned = turned | (0x8000 >> (x * 4 + (size - 1 - y)))
            }
        }
    }
    turned
}

fn all_rotations() -> [i32; 28] {
    let bases = [0x0F00, 0x44C0, 0x4460, 0xCC00, 0x06C0, 0x0E40, 0x0C60] // I J L O S T Z
    let boxes = [4, 3, 3, 2, 3, 3, 3]
    let mut masks = [0; 28]
    for k in 0..7 {
        let mut mask = bases[k]
        for r in 0..4 {
            masks[k * 4 + r] = mask
            mask = rotate(mask, boxes[k])
        }
    }
    masks
}

/// Worked out while compiling: the program only has the 28 numbers.
@const SHAPES: [i32; 28] = all_rotations()
```

This gives exactly the hand-written table (checked). `rotate` is an ordinary function, and
the game could call it at run time as well.

### A value worked out in place

```rust
fn crc32(bytes: &[u8]) -> u32 {
    let table = @const crc_table()      // [u32; 256], baked into the program
    …
}
```

### Unrolled loops

```rust
impl Vector<N, f32> where N: usize {
    pub prop magnitude {
        let mut sum = 0.0
        @for i in 0..N { sum = sum + .components[i] * .components[i] }
        f32::sqrt(sum)
    }
}
```

Each copy has `i` as a known number, so `.components[i]` needs nothing from the prover.

### Branches only some types have

```rust
impl Vector where T is Copy {
    @if N >= 3 {
        pub prop z = .components[2]
    }
}
```

For `Vector<2, _>` there is no `z` at all. This replaces the separate `impl Vector<2, T>`,
`impl Vector<3, T>` and `impl Vector<4, T>` blocks. Item-level `@if` like this comes in phase
3, see the [plan](#7-the-plan).

### Generating declarations

```rust
// std/hash.som: ten impls become one loop.
@for T in [u8, u16, u32, usize, i8, i16, i32, i64, isize] {
    impl Hash for T {
        fn hash(&self, hasher: &mut Hasher) { hasher.write(*self as u64) }
    }
}

// An enum's index and name, with nothing to keep up to date by hand.
impl Kind {
    pub fn index(self) -> usize = match self {
        @for (i, v) in @variants(Kind) { v => i, }
    }
}

// Field-by-field equality for any struct.
pub fn fields_eq<T>(a: &T, b: &T) -> bool {
    @for f in @fields(T) {
        if a.@field(f) != b.@field(f) { return false }
    }
    true
}
```

---

## 3. How the compiler does it today

The relevant parts as they are now:

| Pass | What it does with constants |
|---|---|
| `1-lexer` | `@name` lexes as `TokenKind::Builtin`. `BUILTINS` lists them, for the parser and the editor |
| `2-parser` | `expr.rs` turns the `Builtin` token into `@impossible`, or `@builtin`, the body of a std function the compiler makes (`som_mir::builtins` says what each is). `item.rs` reads `@require` |
| `3-resolve` | `check_const_expr` allows only literals, operators, casts, constants, arrays and structs; anything else is `ConstNotKnown`. `check_consts` finds `ConstCycle` |
| `4-typeck` | `const_number` works a constant out from its AST, for array lengths |
| `5-prove` | `const_int` does the same again, for facts |
| `6-lower` | A constant has no value of its own: each use lowers its AST expression again, in place |
| `9-optimize` | `fold.rs` folds MIR constants, wrapping like the C backend (`-fwrapv`). `shake.rs` drops what nothing uses |
| `10-codegen` | MIR to C. The C compiler lays out structs |

Two things follow from this:

1. **A constant's value is never stored anywhere.** It's an AST expression copied to each use.
   That's fine for `W * H` but wrong for a call: it would run once per use, at run time.
2. **Types need numbers before MIR exists.** `[i32; COLS * ROWS]` is worked out in typeck,
   long before there's any MIR to run. A constant computed by a function can't be known there
   without running code in the middle of type checking.

---

## 4. Design

### 4.1 Initializers: run code on the MIR that's already there

Each `@const` that isn't plain arithmetic, and each `@const` expression, is lowered into an
**initializer**: a MIR function with no parameters whose body computes the value. Wherever the
value is used, lowering writes a placeholder:

```rust
ConstKind::Pending(InitId)
```

From there:

1. `7-borrowcheck` checks initializers like any other function, so code run while compiling
   follows the same rules as code run later.
2. A new pass, `som_comptime`, runs each initializer once in a **MIR interpreter**, then
   replaces every `Pending(id)` with the value it got.
3. `shake.rs` drops the initializers, along with any function only they called.
   `all_rotations` and `rotate` never make it into the C.

The pipeline becomes:

```
lex → parse → resolve → typeck → prove → lower → borrowcheck → comptime → optimize → codegen
```

Running after the borrow checker means the interpreter only ever sees code that has passed
every check. It never has to deal with a broken program.

Lowering is monomorphized, so an `@const` inside a generic function is run once for each
instance, and `@const f(N)` uses that instance's `N`.

Plain constants (`@const COLS = 10`) keep working as they do now. `const_number` and
`const_int` still handle them, and lowering still inlines them. Only constants that need code
run become initializers.

### 4.2 The interpreter

`som_comptime` gets a small interpreter over MIR:

```rust
enum Value {
    Int(i128, IntTy),       // wraps to the type's width, like -fwrapv
    Float(f64, FloatTy),
    Bool(bool),
    Unit,
    Str(Rc<str>),
    Func(FuncId),
    Aggregate { variant: Option<usize>, fields: Vec<Value> },  // struct, enum, array, optional
    Pointer { alloc: AllocId, offset: usize },                 // into its own heap
    Null,
}
```

- **Places** (`Projection`s) are paths into a frame's locals or into an allocation. References
  are places.
- **Intrinsics.** `Resize`, `Free`, `Read`, `Write`, `Offset`, `View` and `IsNull` work on an
  interpreter-owned heap: `Vec<Option<Vec<Value>>>`, one entry per allocation. This means
  `List`, `Map` and `string` work while compiling as long as they don't end up in the result
  (see 4.3).
- **Arithmetic** matches what the program would do at run time: `+%` wraps to the width,
  `+|` stays at the end, and a plain `+` going past is an error (`ConstOverflowed`); floats are IEEE `f64`/`f32`. `usize` and `isize` take the target's width, which for now is
  the host's, the same as the C backend.

Things that stop evaluation, each with its own error:

| Error | When |
|---|---|
| `ConstCallsExtern` | It calls an `extern "c"` function. Later, an allowlist of pure ones (`sqrt`, `sin`, …) done in Rust |
| `ConstReachedImpossible` | It reaches `@impossible` |
| `ConstDividedByZero` | It divides by zero, or computes `MIN / -1` |
| `ConstOutOfBounds` | It reads past an allocation, which only unchecked pointer code can do |
| `ConstTooLong` | It runs past a step limit (default 10 million MIR statements, `--const-steps` to change) |

Each error shows the **call stack while compiling**, using the spans MIR statements already
carry:

```
error: this constant reaches `@impossible`
  --> tetris/main.som:52:9
   |
52 |         @impossible
   |         ^^^^^^^^^^^^ reached here
   = while working out `rotate(...)`, called at tetris/main.som:61:20
   = while working out `SHAPES`, at tetris/main.som:67:1
```

### 4.3 Baking the result into the program

What an initializer returns has to make sense in the compiled program, so it has to be
**free of memory**:

- ints, floats, bools, `()`
- `string`s with the literal count (`usize::MAX`), already part of the program and never freed
- arrays, structs, enums and optionals of the above

A result holding a pointer, a reference, an `Alloc` or a `List` is a `ConstHoldsMemory` error
that names the field: "`SHAPES.items` points to memory that only exists while compiling".
A `string` built while compiling is turned into a literal, because its bytes are known.

MIR gets one new constant:

```rust
ConstKind::Aggregate { variant: Option<usize>, fields: Vec<Const> }
```

Codegen writes small aggregates as C compound literals. Arrays over a size threshold become a
single `static const` global that each use reads from, so a 256-entry table isn't repeated at
every use.

### 4.4 Constants used in types: in rounds

A constant worked out by running code can be used where typeck or the prover need its
number: array lengths (`struct Ring { slots: [i32; SIZE] }`), `[0; SIZE]`, and an `@if`'s
condition. **Done** (step 15), in rounds (`typecheck_rounds` in the driver):

1. Typeck checks the program with the constants worked out so far
   (`som_typeck::check_with(ast, names, &known)`). A computed constant needed where its value
   has to be known, and not known yet, is *needed*: what's made of it is `Ty::Error`, with no
   error said (it unifies with anything, so nothing follows from it).
2. If nothing's needed, or there are real errors, that's the result.
3. Otherwise each needed constant is worked out: `som_lower::lower_inits` lowers its
   initializer and only what it runs (lowering's worklist finds methods through traits, drop
   glue), the borrow checker checks that, and `som_comptime::evaluate`
   runs it. If what it runs has a type that isn't known yet (made of another constant still
   to be worked out), it waits for a later round.
4. Then typeck checks the program again, with them known. A round that works nothing new
   out is a constant needed to work itself out: `ConstCycle` (typeck's), at the constant.

The prover and lowering use the values worked out (`Typed::const_value`). Rounds were chosen
over evaluating on demand inside typeck (how Zig and rustc's queries do it): what a
constant runs is decided by lowering, not typeck, so a typeck-side "what it calls" would miss
dispatch and drop glue; and a constant's value feeds back into the whole program's
types anyway. A program that needs no computed constant in a type is checked once.

### 4.4b Calls in types

**Done.** A type argument, or an array's length, can be a call worked out while compiling,
so what a type is made of can follow from its value parameters:

```som
pub enum Alpha { Opaque, Translucent }
fn channels(alpha: Alpha) -> usize = if alpha == Alpha::Translucent 4 else 3
pub type Color<A: Alpha = Alpha::Opaque> = distinct Vector<@channels(A), f32>

let solid = vec3(0.1, 0.2, 0.3) as Color                          // a Vector<3, f32>
let glass = vec4(0.1, 0.2, 0.3, 0.5) as Color<Alpha::Translucent> // a Vector<4, f32>
```

Also `[f32; @channels(A)]`, `struct Buf<N: usize> { b: [u8; @double(N)] }`,
`fn f<N: usize>() -> [i32; @next_pow2(N)]` and `[i32; @f(3)]`. The arguments are what a type
argument can be: numbers, `true` and `false`, variants, value parameters, constants, `N + 1`,
and other calls. Written without its `@`, `f(3)` is an error whose fix adds it.

- *Typeck.* `@f(A)` is `Ty::Call(f, [A])`. The function can't be generic, its parameters'
  types and what it gives are written, and what it gives is an integer, a `bool` or an enum
  whose variants hold nothing (`TypeCallNotFunction`, `TypeCallNotValue`). Once every argument
  is a value, `TypeTable::normalize` makes it the value it gives, keyed by the function and
  the arguments (`TypeCall`): equal calls give the same value, so `Buf<@double(2)>` is
  `Buf<4>`. Before that's worked out it's the error type, and the call is noted in the table
  (`TypeTable::unknown_calls`), as a constant not worked out yet is noted as *needed*. A call
  whose arguments aren't all known yet, `@f(N)` in a generic function, stays a call: it
  unifies with the same call, and with a value once worked out.
- *In rounds.* The driver works out the calls a round needed alongside its constants
  (`work_out_calls`): `som_lower::lower_call` lowers the function and what it runs, the borrow
  checker checks it, and `som_comptime::call` runs it on the arguments. A negative number is
  `TypeCallNotValue`; one needed to work itself out, `TypeCallCycle`.
- *Per instance.* A call only an instance has, `@next_pow2(M + 1)` in `inner<9>` reached
  through `outer<9>`, is met by lowering, which checks generic code once. Lowering notes it in
  its table the same way; the driver works it out into `Typed`'s table and lowers again
  (`lower_rounds`). A program with none is lowered once.

The prover doesn't know what a call gives in generic code: `cells[0]` of an
`[i32; @double(N)]` there is `Unproven`.

**Parameters named in types.** A parameter a function's types name is a value parameter too,
of its type, given by the argument rather than in `<…>`:

```som
pub fn embed(path: string) -> [u8; @File::size(path)] { … }   // std: som::io::File
@const ROM = File::embed("roms/pong.ch8")                    // a [u8; 132]
```

- *Parser.* `Func::from_params` notes each such parameter and the generic of the same name
  added for it; the types mean the generic, the body still has the parameter.
- *Typeck.* At a call, the argument has to be known while compiling: text, a number or `true`
  written out, a constant of one, a value parameter or a variant (`ArgNotKnown` otherwise).
  It's bound to the generic, and the return type normalized again, so the call in it is
  worked out. Text is `Value::Text`; a value parameter can be a `string`.
- *Paths.* A relative path used while compiling is from the file being worked out; for a call
  in a type needed by such a call, from the call's file (`note_call` with its span).

### 4.5 `@for` and `@if` inside function bodies

The body of an `@for` is **checked once per iteration**, with the loop variable bound as a
statically known value, the way a generic body is checked per type argument. Lowering unrolls
it. Because each copy knows `i`:

- `.components[i]` with `i` known to be below `N` needs no `@require` and no check
- each copy can have different types (needed for `@fields(T)`, phase 3)

`@if` type-checks only the branch its condition picks. The other branch is parsed and
resolved, but never type-checked or lowered. This is what lets `@if N >= 3 { .components[2] }`
compile for `N = 2`.

Phase 2 limit: the iterable and the condition can't depend on a generic parameter of the
function they're in. Allowing that means checking generic code once per instance (phase 3).

### 4.6 The big question: checking generics once vs per instance

Som checks a generic function once, against its bounds, like Rust does. Reflection
(`@fields(T)`, `@variants(E)`) and `@if N >= 3` in generic code don't fit that: what the body
contains depends on `T` and `N`.

Two ways to do it:

1. **Check per instance, only where it's needed.** A generic item that uses `@for`/`@if`
   over its own parameters, or reflection on them, is checked again for each instance it's used
   with. Errors name the instance ("in `Vector<2, f32>`"). Every other generic stays checked
   once. *Recommended*: the cost is paid only by code that asks for it.
2. **Bound the reflection.** `T: struct` could make `@fields(T)` available, with field types
   only known as `type`. This stays checked once but can do far less.

Phase 3 depends on this choice.

### 4.7 Checking generics per instance

Decided: option 1 of [4.6](#46-the-big-question-checking-generics-once-vs-per-instance),
checking per instance only the generic code that needs it.

**Done: `@if` on a function's generic value parameters** (`per_instance_*.som`). Checked
once, generically, an `@if` whose condition is worked out from the function's (or its impl
block's) value parameters is a *region*: not checked, and the function is checked for each
instance. Lowering, as it reaches an instance (`describe<2>`), checks it
(`som_typeck::check_instance`): the program's items again, with the instance's parameters
standing for what they are, then only that function's body, where `@if N == 2` is known. It
starts from lowering's type table, which only grows, so the ids lowering has stay theirs and
it takes the grown table back. Lowering builds the body from what that check found
(`FnBuilder`'s own `typed`); errors in it, only those inside its regions, are said as the
instance's, with where it's first used ("in `describe<2>`: …", `Error::InInstance`, whose
kind is the error's). An instance nothing uses isn't checked. Two `@if`s that between them
always return aren't known to, checked generically (`region_missing_return.som`).

Each instance is proven too (`som_prove::prove_instance`), with its value parameters numbers
(`N` is 3, not `Place::Len(N)`): `.cells[N - 1]` under `@if N >= 1` is proven in bounds, and
`.cells[N]` is said to be out of them, as the instance's error (`per_instance_index_*.som`).
The generic prover skips regions.

**Done: `@for f in T` over a generic type** (`fields_of_a_generic.som`,
`fields_eq_generic_args.som`, `fields_indexed_generic.som`). Once every module is loaded, an
`@for` among statements over a name that's no struct or enum is written out once for each
struct there is (`Ast.per_type`: the statement standing for it → each struct's copy, a
block), and each copy resolved where it's written. The type checker says whether the name is
one of the function's type parameters (else `ReflectNotStruct`); if it is, the statement is a
region. Checking an instance picks the copy for `T`'s struct (`Typed::chosen_arm`), which
lowering and the prover then use; `T` that isn't a struct (`count<i32>`) is
`ReflectNotStruct`, and a field without `!=` is said as `fields_eq<Holder>`'s `Mismatch`.
The AST grows by a copy for each struct for each such `@for`.

Not done yet: *pinning* (a region can still change the type of a variable outside it, per
instance; each instance is checked as a whole, so it's consistent, but the generic check
doesn't see it).

`@for (i, k) in T` among a `match`'s arms, over a generic enum: the whole `match` is written
out once for every enum (`Ast::per_type_matches`), with that enum's arms, and is a region:
each instance checks the copy for `T`'s enum (`Typed::chosen_match`), which lowering and the
prover use. `T` that isn't an enum is `ReflectNotEnum`. One such `@for` per `match`, for now.

A function whose `@if`s on its parameters decide whether it returns (`@if N >= 3 { return a; }
else @if N < 3 { return b; }`, or two `@if`s one after the other) is checked for that in
each instance, where they're worked out: `pick<1>` falling off its end is the error.

The plan, in two passes:

**Pass 1: function bodies.** `@if N >= 3 { … }` and `@if N == 2 { … }` in generic function
and method bodies, including branches that only type-check or prove for some `N`; `@for` over
a generic parameter where copies differ; and what step 14's reflection (`@fields(T)`) needs.

1. *Typeck finds them.* A generic function's body is checked as now. If it meets an `@if`
   or `@for` (later, reflection) that depends on the function's own generic parameters, what
   it found for that body is thrown away, its errors too, and the function is marked *per
   instance*. Other generic code stays checked once.
2. *Lowering asks for each instance.* Lowering already finds the instances (`describe<3>`,
   `Vector<2, f32>`), walking from `main`. For a per-instance function it asks for that
   instance to be checked: the body checked again with its parameters bound (`N` is
   `Ty::Value(3)`, `T` is `f32`). The check starts from lowering's own type table, so its
   `TypeId`s are lowering's (the table only grows, so lowering then takes it over). It gives a
   `Typed` for that body, where `@if N >= 3` is a known `true` or `false`.
3. *The prover runs per instance too*, with `N` a number, not `Place::Len(N)`: `.components[2]`
   under `@if N >= 3` is proven.
4. *Lowering builds the body from the instance's `Typed`.* `FnBuilder` gets a `typed` of its
   own instead of `self.l.typed` (about 100 places), the global one for everything else.
5. *The driver says which instance* an error is in: "in `describe<2>`: …". Instance errors
   are collected while lowering and reported before the borrow checker and codegen.
6. *The borrow checker* already works on per-instance MIR; `lower_generic`'s stand-ins skip
   per-instance functions.

Stages, the corpus passing after each: instance checking in typeck; lowering wired up, for
`@if` over a value parameter; the prover per instance; errors naming the instance.

`@for f in T` over a generic `T` (`fields_eq<T>`, step 14) needs a step before these: its
copies can't be written out after loading, as a concrete type's are, since `T`'s fields are
only known for an instance. For each instance of such a function, the `@for`s over its
parameters are written out then (from the body's place in the source, as now), the copies
resolved in the function's scope, and only then checked and proven as above.

**Pass 2: members only some instances have.** Done:

```
impl Row {
    @if N >= 3 {
        pub prop third = .cells[2]
        pub fn sum3(&self) -> i32 = .cells[0] + .cells[1] + .cells[2]
    } else @if N == 2 {
        pub prop third = .cells[1] * 10
    } else {
        pub prop third = 0
    }
}

impl Pair {
    @if T == i32 { pub fn sum(&self) -> i32 = .a + .b }
}
```

- *Parsing.* An `@if` among an impl's members gives each member in it the condition
  (`Func::when`, nested `@if`s all of theirs). `else` adds `!(c)` (an `Expr::Not` over the
  same condition), `else @if d` adds `!(c)` and `d`. Resolve resolves each condition once,
  with the block, in terms of the block's own parameters (not a member's copies of them), so
  members in one `@if` share it. Members of one name in different branches aren't duplicates.
- *Types in conditions.* In an `@if`'s condition (in a body, too) a type can be compared with
  another: `T == f32`, `T != Point`. A primitive is parsed as `Expr::Type`; a name that's a
  type and not a value resolves to the type. Known once `T` is: for each instance, or at a
  member's use. An enum value parameter compares with a variant, `@if A == Alpha::Translucent`. A generic struct named without arguments (`Pair`) is any `Pair`. A type
  compared with a value is `TypeNotCompared`.
- *Each member is checked generically, quietly*: for its type, which a `prop` without one
  gets from its body. Its errors are dropped and it's marked per instance; the member, whole,
  is a region, so it's checked and proven for each instance lowering reaches, with errors said
  as "in `Row::third<2>`: …".
- *At a use* (`row.third`, `row.sum3()`), the block's parameters are matched against the
  receiver's type (`Row<2>`: `N` is 2) and the conditions worked out. False: `MemberNotHere`
  (`Row<2>` has no `third`); not known, the receiver's type generic: `MemberMaybeNotHere`,
  whose hint is to use it in `@if N >= 3 { … }` (pass 1), where each instance is checked and
  it is known. Among properties or methods of one name, those whose condition is false don't
  count.
- *The editor* completes only the members a value's type has
  (`som_typeck::member_holds`, which works the conditions out from the finished `Typed`).

**Value parameters in the prover.** `N` is a place the prover knows facts about
(`Place::Len(N)`, the same as `a.len` of an `[T; N]`): `if N >= 3 { a[2] }` and
`@require N >= 1` prove `a[0]` in a generic body, where the type checker used to reject a
written index into an array of length `N` outright. At a call, `N` is the call's argument: a
number (`first(&[])` gives "`N >= 1` is false"), or the caller's own `M`, which its own
`@require` has to say enough about.

### 4.7b Calling C while compiling

Like Jai's `#run`, an extern function is called for real (`8-comptime/src/foreign.rs`):
looked up in its `extern "lib"` block's library, loaded once and never unloaded, or, for C's
own (`extern "c"`, a plain `extern { … }`), in the compiler's process. libffi makes the call
from the declaration's signature; a variadic's extras are promoted as C does. The functions
the interpreter does itself (`memcpy`, `strlen`, `snprintf`, …) still are.

Anything can run while compiling (decided 2026-12-13), so a function's `som api` says nothing
about it. What C does to the program's surroundings is the compiler's then:

- **Printing** (`printf`, `puts`, `putchar`) goes to the compiler's stderr, while it builds;
  the editor leaves it out (`som_comptime::hide_printing`). The program doesn't print it.
- **Reading the terminal** (`getchar`) is the end of the input: while compiling there's none.
  A file is read for real (`getline` on its `FILE*`).
- **Ending the program** (`exit`, `abort`) is an error, `ConstExited`: there's no program to
  end. Reached only on a path the call takes, like a failed `@assert`.

The interpreter's memory isn't real memory, so it crosses into C through a bridge:

- An allocation a call's arguments reach (through pointers in it too) is *pinned*: a real
  buffer at a fixed address for as long as the constant is being worked out. Before each
  call every pinned allocation is copied into its buffer; after it, what C changed is copied
  back (a pointer's bytes C didn't change stay the pointer, the rest becomes data).
- A pointer to a local passes a copy of what it points to, written back after.
- An address C gives (`getenv`'s text, `fopen`'s `FILE*`) is a `Root::Foreign` place, read and
  written as real memory; one inside a pinned buffer is that allocation's, so `strchr` and
  `strtod`'s `end` compare equal to the interpreter's own pointers.

Decided: the editor calls them too, on every check. Not supported: callbacks (a function
pointer passed to C), `i128`, slices by value, enums and optionals by value, static libraries
(`.a`: only a shared one can be loaded). A constant's value can't hold an address from C
(`ConstHoldsMemory`), but text it gives, kept as `cstr` or `string`, is copied into the
program. What C keeps of a pinned buffer after the constant points to nothing.

### 4.7b2 Names made by `@for` around items: `(i, a)` and `@ident`

**Done.** An `@for` around items can name each element's place too, `@for (i, a) in [x, y]`,
written as its number, and make one name of several, `@ident(a, b, "_", i)`: names, numbers
and text joined. `@ident` is joined as each `@for` writes out its copies (`fold_idents`),
except inside an `@for` still to be written out, whose names aren't there yet, so nested loops
work. The standard library's swizzles are written so, every one a prop an editor lists:

```som
@for (i0, p0) in [x, y, z, w] {
    @for (i1, p1) in [x, y, z, w] {
        pub prop @ident(p0, p1): Vector<2, T> = Vector { components: [.components[i0], .components[i1]] }
        …
    }
}
```

The loops' own names have to be ones the elements aren't: `[r, g, b, a]` holds `a`.

`@ident` is read as if what it makes had been written, so `@ident("u32")` is the type. What
can't be a name (`@ident("First Name")`) is an error.

### 4.7b3 `@for` around items over what's worked out: a struct from a file

**Done.** An `@for` around items, or among a struct's fields, an enum's variants or an `impl`'s
members, can go through a list worked out while compiling: a call with `@`, or a constant.

```som
struct Column { name: string, kind: string }
fn columns(path: string) -> List<Column> { … }   // reads the file's first line

struct Person {
    @for c in @columns("people.csv") { pub @ident(c.name): @ident(c.kind), }
}
```

The list is an array or a `List` (which only has to last while compiling) of text, whole
numbers, `bool`s, or structs of those. In the body `c` is written as its value, `c.name` as that
field's, in text too: `"{c.name}"`. `tests/corpus/const_eval/struct_from_a_csv` is the whole program.

- *Loading twice.* What the list is decides what there is to check, and the list is itself
  checked and run. So the program is loaded without the copies, the lists are worked out in it,
  and it's loaded again with them known (`driver/src/loops.rs`, `Ast::elements`), once more for
  each `@for` inside another's body. A program with no such `@for` is loaded once.
- *Errors.* Without the copies, whatever uses them is wrong. Lowering what a list runs stops at a
  function with an error in it (`lower_inits_around`), and only those errors are said. A list
  that needs what's made from it is so an error where it uses it: `Row` has no field `a` yet.
- *Not done.* An enum as an element.

### 4.7c Attributes: impls for every marked type, `@fields` and `@pub_fields`

**Done.** An attribute is a struct or a trait with `@attribute(…)` above it, naming what it can
be written above: `Struct`, `Enum`, `Field`, or several, `Struct | Enum`. `@Eq` above a type marks
it, as Java's annotations or Rust's `#[derive(…)]` do, and an `@for T in @Eq { … }` holds impls,
each for every type marked with it: bodies written once, in som, by reflection. What the `@for`
goes through is what's written above the type: `@Eq` is the mark, `Eq` the trait. The trait gives
no impls by itself; the `@for` does. One attribute can give several impls, or none (a plain
marker, `@attribute(Struct) struct Hidden {}`), and anyone can declare their own.

```som
@Copy @Eq @Hash
struct Point { x: i32, y: i32 }
```

The standard library's `Copy` (an empty body), `Eq` and `Hash` are written this way:

```som
@attribute(Struct | Enum)
pub trait Eq { fn eq(&self, other: &Self) -> bool }

@for T in @Eq {
    impl Eq for T where T is @fields Eq {
        fn eq(&self, other: &T) -> bool = match self {
            @for v in T {
                v(mine) => match other {
                    v(theirs) => {
                        @for f in v { if mine.f != theirs.f { return false } }
                        true
                    },
                    _ => false,
                },
            }
        }
    }
}
```

- **What's inside.** Only impls of a trait, for `T`, for now (free functions and constants
  per type would need `@ident`, and a list of every marked type the whole program, see 4.8).
  The parser makes each a blanket impl over `T` (`Impl::attribute`), its `where` bounds on
  `T`; `where` also bounds an ordinary impl's parameters.
- **Required or optional.** An impl whose `where` a marked type's fields can't meet, whatever
  its type arguments, is an error at the mark, `DeriveUnmet` (fields of a type parameter are
  left to each use, where `Pair<fn()>` simply isn't `Eq`). Inside `@if T is @fields Hash { … }`
  the impls are optional (`Impl::optional`): bounded by the `@if`'s condition, and left out
  for a type that doesn't meet it, rather than an error.
- **Marked, not automatic.** A struct never starts copying or comparing because of what's in
  it. A mark names an attribute (`UnknownAttribute` otherwise) and goes above what it's for
  (`AttributeMisplaced`). An enum whose variants hold nothing is no different: `==` on
  it needs `@Eq` (it still copies unmarked). Using `==` on an unmarked type says to mark it,
  with the attribute whose required impl gives `Eq`, and a fix that does. Parsed into
  `Struct::attributes`, resolved by `resolve_attribute` (`Names::attributes`,
  `ImplDef::attribute`), checked in `check_derives`, kept in `Impls::fields` and
  `ImplInfo::attribute`.
- **What it's given.** A struct's fields are what its attribute takes, in their order, those with
  a default last: `@attribute(Field) struct Range { low: i32, high: i32, step: i32 = 1 }`, then
  `@Range(0, 120)` above a field. The parser makes the struct a function of its fields, `@new`
  (`attribute_new`), as visible as the struct, and each use with parentheses a function of its own
  calling it (`Attribute::value`), so what's given is checked, and its names found, where it's
  written, whether anything reads it or not. Without parentheses every field needs a default
  (`AttributeNeeds`), and a trait takes nothing (`AttributeTakesNothing`). It can't have type
  parameters.
- **Reading it.** In `@for f in T`, `@attribute(f, Range)` is a `Range?`: a call of that function,
  or `none`. Over `@itself(T)` it's the type's own. The call is by what it is, not by its name
  (`Written::Attribute`), so an `@for` in another module reads it too. It's worked out each time
  it's read.
- **The bound.** `T is @fields Trait` is on `T`'s fields, not `T`: the implementation is a
  marked struct's or enum's (every variant's fields) when each field's type has `Trait`, counting
  this implementation itself, a field's type parameters read as the type gives them
  (`Pair<i32>`'s `T` is `i32`). The numbers' built-in operators count (`i32` is `Eq`), and
  `T?` is `Eq` as `T` is. A raw pointer, a reference or a function never counts: a type
  holding one says itself what it is (`List`, `Rc`). Checked in `som_typeck::find_impl`, from
  `Impls::fields`, each struct's field types as written, read lazily through the type's
  arguments, so lowering and the editor use the same rule.
- **A type's own implementation comes first**, as for any blanket implementation; that's how a
  type opts out, or does something else.
- **Privacy.** `@fields` goes through every field, private ones too, and its methods read them
  (`check_field_visible` lets them): for traits that compare, hash or copy, showing none of
  them. `@pub_fields` counts only the fields seen from where the implementation is written,
  and `@for f in T` in it writes out only those: for traits that show what they find
  (`Debug`), so a type's private fields stay its own. The parser marks such an `@for`
  (`Reflected::seen_only`) and leaves the others out (`field_seen`).
- **Reflecting variants and what they hold.** Among a `match`'s arms, `v(b)` is variant `v`
  with what it holds bound, `Circle(b__0)`, `Rect { w: b__w, h: b__h }`, and `@for f in v {
  … b.f … }` goes through its fields, `b.f` written as the binding. Over a generic `T`, a
  struct is written out too, as the one variant it has: `v(b)` binds all of it, and `b.f`
  stays a field. So one body serves both. After a `=>`, `v(b)` makes the variant instead, of
  what each `b.f` is: `k => { @for f in v { let b.f = Read::read()? } v(b) }`, tuple or named,
  in whichever module the enum is (`traits/variants_made_of_values_in_another_module`). An arm written by reflection that some copies
  never reach isn't an error (`Ast::reflected_bodies`): `_ => false` above, for a struct.
- **Hash** hashes the variant's index, then each field; `impl Hash for &T where T is Hash` hashes
  what a reference refers to, since a binding of a field that doesn't copy is one.

Anyone can write their own: `@attribute(Struct | Enum)` above `trait Count` and `@for T in @Count { impl Count
for T where T: @fields Count { … } }`, then `@Count` above a type
(`traits/fields_bound_for_a_trait_of_your_own.som`, `traits/attribute_gives_several_impls.som`).

- **Making one.** Among a constructor's fields, `T { @for f in T { f: …, } }` writes `f: …,`
  for each field (a field given by name comes first, the reflection leaving it out). Over a
  generic `T` the constructor is written out for every struct (`Ast::per_type_constructs`),
  each copy bound to its struct itself (`Ast::constructs_of`), not by its name, which where
  it's written may not see, and each instance picks its own, as a `match`'s copies are. With
  `Trait::make(…)`'s `Self` taken from what's expected, a struct of what's made is made:
  `wgpu::Room`, `let cells: Cells = gpu.room(count)` (`const_eval/constructor_fields_by_reflection.som`).

A field of a type parameter has what the parameter's bounds give it (`Impls::param_bounds`),
so in a function where `T is Eq`, a `Pair<T>` is `Eq` too. Arrays are `Eq` and `Hash` when their
items are (the standard library's `impl Eq for [T; N] where T is Eq, N: usize`), so a struct holding
one is, `Vector` among them. A `@fields` bound anywhere but on the `T` of an impl inside an
`@for T in @Name` is an error (`FieldsBoundMisplaced`), `impl Eq for T where T is @fields Eq`
written on its own among them.

### 4.8 Other things left for later

- **Only rerunning what changed.** Constants are worked out again on every check, including
  the C they call. Keeping each one's value with what it depends on (the functions it runs,
  the constants it reads) and rerunning it only when one of those changed would make the
  editor faster, and calls into C less surprising.

- **A query-based type checker.** Constants in types are worked out in rounds and instances
  are checked as lowering reaches them, with no typeck restructuring; pass 2 of 4.7 didn't
  need one either (a use works its member's conditions out from the receiver's type).
  Re-checking only what changed, for an editor's speed, could want queries.
- **What macros do that this doesn't** (compile-time code instead of a macro system, like
  Zig): names made from an element (`@ident`, below); calls with any number of arguments
  (`println!`'s; tuples or variadics); new syntax (`html!`, `sql!`: not planned); embedding
  files (`@embed`, step 9); attributes on items beyond `@test`.

- **Where a failure is, when the program runs.** While compiling, an error in the standard
  library is said where the program called into it. When the program runs too: standard-library
  functions with `panic` or `@impossible` in them take the caller's `Location` as a hidden last
  parameter, passed on by any that are themselves such functions (Rust's `#[track_caller]`).
  Planned: the same for a program's own functions.
- **Names made from an element**: `@for N in 1..4 { fn twice_N() … }` writes `twice_N` four
  times over. `@ident("twice_{N}")` (step 14), or another spelling.
- **`@if` as a value**: `@if N >= 3 { a } else { b }` can't end a function as its value, in
  generic code or not: it's a statement, so each branch `return`s.
- **The editor runs constants on every check**: one that runs for the step limit (10 million
  steps) takes a few seconds in a debug build. The editor could use a lower limit.
- **Types on functions** (from the same discussion, not compile-time code): properties with
  a `: type`, like Rust. A function's block body without a `->` gives `()` now, whatever its
  last line is; only `= value` has its return type worked out.

---

## 5. Built-ins

New entries in `som_lexer::BUILTINS`, so the editor offers them:

| Built-in | Gives | Phase |
|---|---|---|
| `@const` | See above | 1 |
| `@for`, `@if` | See above | 2 |
| `@embed("path")` | A file's bytes (`[u8; _]`) or text (`string`), relative to the source file | 1 |
| `@variants(E)` | An enum's variants, each with `.name` and `.index` | 3 |
| `@fields(T)` | A struct's fields, each with `.name` and `.type` | 3 |
| `value.@field(f)` | That field of `value` | 3 |
| `@ident("xy")` | A name, made from text | 3 |
| `@size_of(T)` | See below | 3 |

`panic("why")` isn't a built-in either, but a function of the standard library that never
returns, `-> @impossible`. When the program runs, it says what failed and where, then stops; as
`@panic("why")`, it's an error while compiling (`ConstFailed`), as in
`@if N > 4 { @panic("no room for {N}") }`. A call of it stands for a value of any type.

`som::meta` has what else a check can have the compiler say: `@meta::warn("…")`, `@meta::hint("…")` and
`@meta::error("…")`, which stops the program compiling but not what's running, so several things wrong
are said at once. They're shown as the compiler's own are, in an editor too. What a package says points at
the program's code that calls it, or uses the generic function it's in, with the package's line beside
it: the uses are followed out through the package's other generic functions (`8-comptime/src/uses.rs`).
What a package says of its own code is only shown when the package itself is checked. As the program runs
they do nothing.

`assert(ok, "why")` is an ordinary function of the standard library too,
built on `panic`. Called when the program runs, it checks then; called with `@`
(`@assert(SIZE % 8 == 0, "…")`, which can stand on its own at the top level), it checks
while compiling. Anyone can write their own checks the same way. While compiling, an
error in the standard library is said where the program called into it, not inside it.

`@size_of` needs care: the C compiler lays out structs, not som. The interpreter already works
out C's layout for the memory it allocates (`8-comptime/src/memory.rs`), mirroring codegen's
struct definitions, so `@size_of` can use that.

---

## 6. Errors, all together

| Kind | Pass | Phase |
|---|---|---|
| `ConstNotKnown` (exists, now also for `@const`, `@for`, `@if`) | resolve | 1 |
| `ConstCycle` (exists) | resolve | 1 |
| `ConstCallsExtern` | comptime | 1 |
| `ConstReachedImpossible` | comptime | 1 |
| `ConstDividedByZero` | comptime | 1 |
| `ConstOutOfBounds` | comptime | 1 |
| `ConstTooLong` | comptime | 1 |
| `ConstHoldsMemory` | comptime | 1 |
| `ConstNeededTooEarly` | typeck | 1, gone in 4 (gone) |
| `ConstFailed` | comptime | 1 |
| `TypeCallNotFunction`, `TypeCallNotValue`, `TypeCallCycle` | typeck, driver | calls in types |

---

## 7. The plan

Section 8 breaks these phases into small steps, each with its own test.

**Phase 1: run code for values.**

0. *Parser:* `@const` declarations at item level, in `impl` blocks and in function bodies.
   `const` is still accepted, with a warning and a fix. Migrate `std/`, `example/` and
   `tests/corpus/` in the same change.
1. *Resolve:* `check_const_expr` allows calls, method calls, blocks, `if`, `match` and loops.
   It still reports locals of a surrounding function (`ConstNotKnown`) and still finds
   `ConstCycle`, now also through calls.
2. *Parser/lexer:* `@const` as a prefix expression, plus `@assert` and `@embed`.
3. *Typeck:* `const_number` returns `None` for computed constants. Where a number was required,
   report `ConstNeededTooEarly`.
4. *Lower:* computed constants and `@const` sites become initializers and `Pending` operands.
5. *New crate* `crates/compiler/8-comptime` (renumbering `optimize` and `codegen`): the
   interpreter, baking, and the errors above.
6. *MIR/codegen:* `ConstKind::Aggregate` and `static const` globals for big arrays.

   Done when `tests/corpus/constants/not_known_while_compiling.som`, rewritten with `@const`,
   changes from `expect: error ConstNotKnown` to `expect: exit 60`, and tetris uses `SHAPES`.

**Phase 2: `@for` and `@if` in function bodies,** over static values that don't depend on
the function's own generic parameters.

**Phase 3: generating items and reflection.** Item-level `@for`/`@if`, `@ident`, `@fields`,
`@variants`, types as values (`@for T in [u8, u16]`). Needs the decision in 4.6.

**Phase 4: computed constants in types,** evaluated on demand during typeck (4.4).

---

## 8. Steps

The phases broken into small steps. Each one needs exactly one thing the step before it
didn't, and each becomes a test in `tests/corpus/const_eval/` that should pass when that
step is done. Build them in this order.

### Phase 1

**Step 0. Constant arithmetic, spelled `@const`.** `step_00_arithmetic.som`, `exit 200`
```rust
@const COLS = 10
@const ROWS = 20
@const CELLS = COLS * ROWS
```
*Needs:* the parser to accept `@const` declarations, and `std/`, `example/` and
`tests/corpus/` migrated from `const`. No interpreter yet. This is a good first commit on
its own. **Done.**

**Step 1. Call a simple function.** `step_01_call.som`, `exit 4`
```rust
fn kilobytes(n: i32) -> i32 = n * 1024
@const BUFFER = kilobytes(4)
fn main() -> i32 = BUFFER / 1024
```
*Needs:* calls allowed in `check_const_expr`, initializers and `Pending` in lowering, the
`som_comptime` crate with call frames, integer arithmetic and `return`, and baking a single
number. This step runs the whole pipeline end to end. **Done.**

**Step 2. Branches and recursion.** `step_02_recursion.som`
```rust
fn fib(n: i32) -> i32 = n if n < 2 else fib(n - 1) + fib(n - 2)
@const FIB_20 = fib(20)
```
*Needs:* the interpreter to follow branches and recursive calls, and the step limit
(`ConstTooLong`). **Done.**

**Step 3. Loops, changing locals, and an array as the result.** `step_03_array.som`
```rust
fn squares() -> [i32; 10] {
    let mut table = [0; 10]
    for i in 0..10 { table[i] = i * i }
    table
}
@const SQUARES = squares()
```
*Needs:* places and indexing in the interpreter, range iterators (`IterOwned`/`next`
calls), and `ConstKind::Aggregate` in MIR and codegen. **Done.**

**Step 4. Structs, enums and `match`.** `step_04_structs.som`
```rust
enum Channel { Red, Green, Blue }
struct Rgb { r: u8, g: u8, b: u8 }

fn pure(c: Channel) -> Rgb = match c {
    Red   => Rgb { r: 255, g: 0, b: 0 },
    Green => Rgb { r: 0, g: 255, b: 0 },
    Blue  => Rgb { r: 0, g: 0, b: 255 },
}
@const RED = pure(Channel::Red)
```
*Needs:* variants and `match` (a switch on the variant) in the interpreter, and struct
aggregates in codegen. **Done.**

**Step 5. Heap memory while running, with a result that has none.** `step_05_heap.som`
```rust
fn first_primes() -> [i32; 8] {
    let mut found: List<i32> = List::empty()
    let mut n = 2
    while found.len < 8 {
        let mut prime = true
        for p in &found { if p != 0 && n % p == 0 { prime = false } }
        if prime { found.push(n) }
        n = n + 1
    }
    let mut table = [0; 8]
    for i in 0..8 { table[i] = *found.at(i) }
    table
}
@const PRIMES = first_primes()
```
*Needs:* the interpreter heap for the `Alloc` intrinsics, references, and `Drop`. Returning
`found` itself is `ConstHoldsMemory` (`keeps_a_list.som`). **Done.**

**Step 6. Text built while compiling.** `step_06_text.som`
```rust
@const MAJOR = 0
@const MINOR = 3
fn banner() -> string = "som v{MAJOR}.{MINOR}"
@const BANNER = banner()
```
*Needs:* `Display` and `display_len` writing through raw `*u8` pointers, and turning the
built `string` into a literal (count `usize::MAX`) in the program. **Done.**

**Step 7. Constants inside impl blocks and functions.** `step_07_scopes.som`
```rust
impl Circle {
    pub @const TAU = f32::PI * 2.0
}

fn wrap(i: usize) -> usize {
    @const SIZE = kilobytes(1) as usize
    i % SIZE if SIZE != 0 else 0
}
```
*Needs:* `@const` declarations in `impl` blocks and function bodies. In a body, the parser
tells a declaration (a name, then `:` or `=`) from an expression. **Done.**

**Step 8. `@const` as an expression.** `step_08_in_place.som`
```rust
fn is_prime_small(n: i32) -> bool {
    for p in &@const first_primes() { if p == n { return true } }
    false
}
```
*Needs:* `@const` as a prefix expression, initializers created at an expression rather than
for a name, and `ConstNotKnown` when it names a local such as `n` (`local_named.som`). **Done.**

**Step 9. Checks and files while compiling.** `step_09_assert_embed.som`
```rust
@assert(PRIMES[0] == 2, "the first prime is 2")
@const HELP: string = @embed("help.txt")
```
*Needs:* `panic` and the standard library's `assert` (**done**: `const_eval/assert*.som`,
`fail_in_a_function.som`), and the `@embed` built-in, with paths relative to the source
file. Phase 1 is done.

### Phase 2

**Step 10. `@const` once per generic instance.** `step_10_per_instance.som`
```rust
fn identity<N: usize>() -> [[i32; N]; N] = @const make_identity<N>()
```
*Needs:* `N` to count as statically known in monomorphized code, with one initializer per
instance. (This only needs phase 1's machinery, but it's the first step that touches
generics, so it opens phase 2.) **Done**: lowering keys an initializer by its constant and
the function instance it's in, and builds it with that instance's arguments.

**Step 11. `@for` and `@if` over fixed values.** `step_11_unroll.som`
```rust
fn sum4(v: [i32; 4]) -> i32 {
    let mut s = 0
    @for i in 0..4 { s = s + v[i] }
    s
}

@const DEBUG = false
fn log(msg: string) { @if DEBUG { print(msg) } }
```
*Needs:* the body checked once per iteration with `i` known, the loop unrolled in lowering,
and the untaken `@if` branch never type-checked. Phase 2 is done. **Done**, with the body checked
once (each copy has the same types until phase 3): `@for` loops over a range of known numbers
(including a generic function's `N`, settled per instance in lowering) or an array written
out, and lowering unrolls it; `@if` and `else @if` take their condition from literals and
constants, and only the branch picked is checked and lowered.

### Phase 3

**Step 12. `@for` over a generic parameter.** `step_12_generic_for.som`
```rust
impl Vector<N, f32> where N: usize {
    pub prop magnitude {
        let mut sum = 0.0
        @for i in 0..N { sum = sum + .components[i] * .components[i] }
        f32::sqrt(sum)
    }
}
```
*Needs:* nothing beyond step 11. **Done**: the body is checked once, its types the same in
every copy, and lowering unrolls it for each instance's `N`. The decision in
[4.6](#46-the-big-question-checking-generics-once-vs-per-instance) is only needed once copies
can differ in type: `@if N >= 3`, and reflection (step 13 on). The prover checks the body once
too, for every `N`: `.components[i]` and `.components[N - 1 - i]` are proven, a value being
one term less another and a number (`N - 1 - i < N` is `0 - i <= 0`).

**Step 13. Generating items.** `step_13_items.som`
```rust
impl Vector where T is Copy {
    @if N >= 3 { pub prop z = .components[2] }
}

@for T in [u8, u16, u32, i32, i64] {
    impl Hash for T { fn hash(&self, h: &mut Hasher) { h.write(*self as u64) } }
}
```
*Needs:* `@for` and `@if` at item level, types as values, and the generated items registered
with resolve after expansion.

`@for` around items is **done**, written out before parsing: each copy of the body's tokens,
with the name written as that element (a type, or a number of a range), is put where the
`@for` was and parsed like anything else. Its list is written out, `[u8, u16]` or `0..4`, or
worked out ([4.7b3](#47b3-for-around-items-over-whats-worked-out-a-struct-from-a-file)). `std/hash.som` uses it. Not done: `@if N >= 3` in a
generic impl, which needs [4.6](#46-the-big-question-checking-generics-once-vs-per-instance);
and names made from the element (`fn twice_{N}`), which is `@ident`.

**Step 14. Reflection.** `step_14_reflection.som`
```rust
impl Kind {
    pub fn index(self) -> usize = match self {
        @for (i, v) in @variants(Kind) { v => i, }
    }
}

pub fn fields_eq<T>(a: &T, b: &T) -> bool {
    @for f in @fields(T) { if a.@field(f) != b.@field(f) { return false } }
    true
}
```
*Needs:* `@variants`, `@fields`, `.@field(f)`, and `@for` producing `match` arms. `@ident`
can come here too, for swizzles. Phase 3 is done.

Written `@for (i, v) in Kind`, not `@for (i, v) in @variants(Kind)`: going through a type
goes through its variants (and, for a struct, will go through its fields). **Done** for
`match` arms: the `@for` is kept, its body's place in the source and where its copies go,
until every module is loaded; then `Kind` is looked up, preferring the module it's written
in, and each copy's tokens are written with `v` as the variant's pattern (`Red`,
`Circle(_)`, `Rect { .. }`) and `i` as its index, parsed, and put among the arms.
Resolve and the type checker see the arms written out, so a `match` is still checked to cover
every variant.

Fields the same way, with no `@fields` or `.@field(f)`: `@for f in Point { if a.f != b.f
{ return false; } }` writes `f` as each field's name, so `a.f` is `a.hello`, then `a.bye`;
`(i, f)` gives its index too. **Done** among statements, for a struct that isn't generic: the
`@for` stands as a statement until it's written out, then is a block of the copies. An `@if`
in the body can pick by `i`. Generic types too, `fields_eq<T>`, written out for each
instance ([4.7](#47-checking-generics-per-instance)). Not done: `@for` over a type among
items, and properties of the element (`v.value`, `v.name`, `f.index`). The body names the
element everywhere it's written, so a local called the same is written over too.

### Phase 4

**Step 15. A computed constant as a type.** `step_15_in_types.som`
```rust
@const SIZE = next_power_of_two(100)
struct Ring { slots: [i32; SIZE] }
```
*Needs:* evaluating during typeck, with cycle detection through types. **Done**, in rounds
([4.4](#44-constants-used-in-types-in-rounds)): `step_15_in_types.som` exits 128, and
`array_length.som`, which was `error ConstNeededTooEarly`, now runs; a cycle through a type is
`ConstCycle` (`in_types_cycle.som`, `in_types_struct_cycle.som`).

---

## 9. Error cases and other tests

All in `tests/corpus/const_eval/`, in the corpus's usual format (`// expect: exit N` /
`// expect: error Kind`), next to the step tests from section 8. Some overlap with the steps;
they're listed here so every error kind has a test:

| File | Expect |
|---|---|
| `calls_a_function.som`: `@const W = width()` | `exit 60` |
| `table.som`: `@const SHAPES = all_rotations()`, sums them | `exit …` |
| `with_a_list.som`: builds a `List` while compiling, returns an array | `exit …` |
| `string_built.som`: concatenates while compiling | `exit …` |
| `in_place.som`: `@const` in a function body | `exit …` |
| `per_instance.som`: `@const f(N)` in a generic | `exit …` |
| `local_named.som`: `@const f(n)` with `n` a local | `error ConstNotKnown` |
| `calls_c.som`: `@const X = c::rand()` | `error ConstCallsExtern` |
| `reaches_impossible.som` | `error ConstReachedImpossible` |
| `divides_by_zero.som` | `error ConstDividedByZero` |
| `forever.som`: `loop {}` | `error ConstTooLong` |
| `keeps_a_list.som`: returns a `List` | `error ConstHoldsMemory` |
| `array_length.som`: `[i32; computed()]` | `exit 0` (was `error ConstNeededTooEarly`) |
| `calls_itself.som`: `@const A = f(); fn f() = A` | `error ConstCycle` |
| `assert.som`: `@assert(SIZE % 8 == 0, "…")` with `SIZE` 12 | `error ConstFailed` |
| `wraps.som`: `+%` of an `i8` while compiling equals run time | `exit …` |

There's also one property worth testing outside the corpus: for any function in the corpus,
`@const f(args)` and `f(args)` give the same value. That catches the interpreter and the C
backend drifting apart.

---

## 10. Not in scope

- Results that depend only on the source: code run while compiling can read files, the
  clock or the environment through C (4.7b), and builds then differ with them.
- Generating code from text (Jai's `#insert "…"`). `@ident` covers names, and `@for` how many
  there are; everything else is written as som.
- Caching results between builds.
