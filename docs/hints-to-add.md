# Hints and warnings to add

What som could say about a program besides its errors, roughly in order of how often each
catches a real mistake. Done so far: unused code, needless `mut`/`else`/`== true`/parens/`;`/
`,`/casts/qualifiers (an enum's or a module's)/`From::from`, `@fn()` for calls worked out while compiling, and conditions
that are always true or never (`SettledCondition`, from the prover).

A **warning** is shown always: the code very likely doesn't do what it reads like. A **hint**
is shown with `--hints`: it means the same written more simply. How each is worded is in
`docs/messages.md`. Each should have a fix when
there's one obvious rewrite, so `som check --fix` (with `--hints` for hints) applies it.

## Done since

Each with one test in `crates/driver/tests/`. A fix only where there's one obvious rewrite.

**Warnings**, from the prover (`5-prove/src/findings.rs`, `prover_hints.rs`):
- `x + 1` where `x` is always its type's most: it always stops there.
- `x << k` where `k` is always at least the width: every bit is moved out.
- `for i in n..0` with `n` never below 0: the loop never runs.
- A `@require` or `@contract` that can never hold.

**Warnings**, from the code as written (`suspicious.rs`):
- A loop whose every way through leaves on the first pass. No fix: what was meant isn't known.
- `(a / b) as f64` of integers: the fraction is gone before the conversion. Not where `a % b`
  is used too, which says it was meant.
- `x == 0.0 / 0.0` (never true) and `!=` (always true).
- A `///` above a statement or at the end of a block: documents nothing.
- `x & 0`, `x * 0`, `x % 1`, `x | ~0`, `x ^ x`: the same whatever `x` is.

**Hints**, from the prover: a condition that isn't needed, an `else if`, a loop's condition or a side of an
`&&` or `||` that's always true (one that's never true is a warning); a `@require` or `@contract` that always holds; `x else y` where `x`
always has a value; `xs.get(i) else …` with `i` always in range → `xs[i]`; an `else` that never
runs.

**Hints**, shorter forms (`shorter.rs`): `for x in xs if c`, `return x if c` (and `break`,
`continue`), `self.x` → `.x`, `Point { x }`, `fn f() = e`, `!(a < b)` → `a >= b`, `!!x`,
`let x = if …` for a variable set by both branches, an empty `Drop`, `?` for `else return none`
and `else e => fail e`, `x else y` for `if x { x } else { y }`, `"{s}"` → `s`, and
`impl Copy for T {}` → `@Copy` above `T`.

**Hints**, about signatures and calls (`signatures.rs`): a `T!` function that never fails, a
`T?` one that never gives `none`, a `&mut` parameter nothing changes through, an `any Trait`
only one type is made into, `xs.where(p).first()` → `xs.first(p)`, `with_index()` whose index
is never read, `assert(c)` of a `c` known while compiling, and a struct written out that's one
of its type's constants: `vec4(0, 0, 0, 0)` → `Vec4::ZERO`. Only structs: a number is never
said to be some constant that happens to have its value.

**Hints**, from what's written alone (`2-parser/src/self_type.rs`): a type named in its own impl block, `Http` in
`impl Http { fn new() -> Http }` → `Self`, which `som format` writes too. An impl's parameters
that are its struct's, `impl<T> List<T>` → `impl List`, faded, and its bounds, `impl<T is Hash> Show for List<T>` →
`impl Show for List where T is Hash` (`2-parser/src/impl_params.rs`), likewise.

**Fixes that broke code**, found when CI's tidy applied every hint's fix (`4b1ca6f1`), now
mended, each with a test:
- An `else` in an `else if` chain was removed when only the last branch left
  (the `json` package).
- An `@if`'s `else` was removed: it decides which code exists, so `c::sinf` ended up in GPU
  code (`std/math.som` and others).
- The `v` of `@for v in T { v => … }` was renamed `_v`, making it match every variant: every
  enum was shown as its first variant's name.
- The `,` after a struct literal's first field written alone was removed: `P {⏎ a⏎ b: 2 }`
  reads as a block.
- `made[i as usize]` lost its `as`, making `for i in 0..5`'s `i` a `usize`. A conversion of
  something whose type isn't settled yet is no longer said to be needless.
- The formatter wrote `x as *as cstr`: a `*` ending a type is now spaced from the next `as`.

CI's tidy job applies warnings' fixes only now, not hints'.

## Warnings

### A value assigned and never read

`let mut v = 1; v = 2`: the `1` is never read. Also a value overwritten on every path before
anything reads it, and an assignment just before a `return` that doesn't use it. rustc's
`unused_assignments`; som says nothing now. Needs liveness over the MIR, which the borrow
checker has. Fix: remove the dead assignment when its value has no effect.

### A pure call or operation whose value is thrown away

`pure(3)` or `x + 1` as a statement does nothing. som already knows which functions are pure
(what `CouldBeConst` uses), so unlike Rust's opt-in `#[must_use]` this needs no marking. A
call that can fail is already an error when ignored. Fix: remove the statement.

### Unconditional recursion

A function where every path calls itself before returning: it never ends. rustc warns about
this. Cheap on the MIR: does every path from the start reach a call to the function before a
return.

### The same thing on both sides

`a == a`, `a - a`, `x = x`, `if c { e } else { e }` with both branches the same, the same
condition twice in an `else if` chain. Almost always a copy-paste slip. Cheap, on the AST
(compared by what's written, ignoring layout).

### A field nothing reads

A private struct's field that's set but never read: the field part of rustc's `dead_code`.
`unused.rs` does functions, structs and variants, not fields. A field only written by a
`@contract` or read through `@fields` derives counts as read.

### Whether unused code should be warnings

Code that's never reached and a value stored but never used are warnings: often a real mistake.
Unused variables, functions and imports are hints; Rust makes them warnings. An unused
variable often means a bug (a value worked out and then forgotten), but while editing they
come and go. A middle way: an unused variable holding a worked-out value (not a parameter, not
`_`-named) is a warning, the rest stay hints.

## Hints

Each means the same as something simpler. All have one fix.

- `.len == 0` / `.len != 0` → `.is_empty` / `!….is_empty`, where the type has `is_empty`.
- `(x) => f(x)` → `f`, where `f` is a function taking just that.
- `if c { true } else { false }` → `c` (and `!c` the other way round).
- `else { if … }` with nothing else in the block → `else if …`.
- `x = x + 1` → `x += 1`, for every operator with an assigning form.
- `let r = e; r` at the end of a block → `e`.
- `return e` as a function's last statement → `e`.
- `for i in 0..xs.len` whose body only reads `xs[i]` → `for x in xs` (or `for x in &xs`).
- A `.share()`, or a copy, of a value never used again after it → the value itself. Like
  clippy's `redundant_clone`; faster code too. Needs the same liveness as the dead-store
  warning.
- `match` with one arm and `_ => {}` → `if`, where a pattern can be an `if`'s condition.

## Left out on purpose

- Taste lints: argument counts, function length, complexity scores.
- `==` on floats: often what's meant (exact sentinels, tests), and the alternative isn't
  obvious.
- A `#[must_use]`-style attribute: purity is known without it.
- Naming conventions: check first whether the parser already enforces them.
- `let _ = e` → `e`: `let _` keeps the value until the end of the scope, which can matter.
- Merging `match` arms with the same body: som patterns have no `|`.
- A `pub` item nothing outside uses → `mod`/`pkg`: what's public is the author's choice of
  API, which no use of it can tell.

## Making settled conditions smarter still

- Say *why*: which earlier condition, `@require`, or type limit makes it so. Needs the facts to
  remember where each came from (a span per fact).
- `match` guards and patterns the prover knows can't match (`n` is known `> 0` but an arm is
  `0 =>`).
- An `assert` whose condition is always false: the program always stops there.
- A whole branch never running because of a settled condition could be shown faded in an editor,
  like unused code.
