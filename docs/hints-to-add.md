# Hints and warnings to add

What som could say about a program besides its errors, roughly in order of how often each
catches a real mistake. Done so far: unused code, needless `mut`/`else`/`== true`/parens/`;`/
`,`/casts/qualifiers/`From::from`, `@fn()` for calls worked out while compiling, and conditions
that are always true or never (`SettledCondition`, from the prover).

A **warning** is shown always: the code very likely doesn't do what it reads like. A **hint**
is shown with `--hints`: it means the same written more simply. Each should have a fix when
there's one obvious rewrite, so `som check --fix` (with `--hints` for hints) applies it.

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

Unused variables, functions and imports are hints now; Rust makes them warnings. An unused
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

## Making settled conditions smarter still

- Say *why*: which earlier condition, `@require`, or type limit makes it so. Needs the facts to
  remember where each came from (a span per fact).
- `match` guards and patterns the prover knows can't match (`n` is known `> 0` but an arm is
  `0 =>`).
- An `assert` whose condition is always false: the program always stops there.
- A whole branch never running because of a settled condition could be shown faded in an editor,
  like unused code.
