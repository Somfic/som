# An ECS library for som

*Status (2026-12-04): planning. The language pieces below the line "What exists" are done and
tested; everything after it is not started. Nothing of the library itself is written.*

The goal is an entity-component-system library written in som: entities are ids, components
are plain structs stored in columns, and systems are functions that query the components they
need. This note says what the language already gives us, what we added to get here, what's
still missing, and what to do next. Nothing in it is decided beyond what's marked done.

## What exists

Read these first; the ECS leans on all of them.

### Raw storage and layout (already in the language)

- `Alloc<T>` and `*T` with `put`, `take`, `at`, `at_mut`, `view`, `view_mut`
  (`std/mem/alloc.som`).
- `mem::size_of<T>()`, and now `align_of<T>()`, `type_id<T>()` and `type_name<T>()`
  (`std/mem/mem.som`).
- Struct `@for f in T` reflection, `@Component`-style attributes, per-instance checking of
  generic code (`docs/compile-time-code.md`, sections 4.5 to 4.7c).
- Iterators that hold `&mut` and give `&mut` (`IndexIterMut`, `std/iter/indexing.som`).

### Added in this round

**`type_id`, `align_of`, `type_name`** (`std/mem/mem.som`; tests `tests/corpus/std_lib/type_id.som`)

- Each is a stub whose body the compile-time pass fills in per instance
  (`measures` in `crates/compiler/8-comptime/src/lib.rs`, driven by `Mir::measures`).
- `type_id<T>() -> u64` is FNV-1a over `Mir::type_key`, a string with each struct's definition
  in it (`crates/core/mir/src/display.rs`). It is a hash and not a counter on purpose: the code
  run for `@const` is lowered separately from the program, so a counter would give different
  numbers in each, and `@const ID = type_id<T>()` would bake in the wrong one. It is stable
  inside one build, not across builds. Don't save it. A collision between two types is
  possible and nothing checks for one (64 bits, so it should take billions of types).
- `type_name<T>()` gives the type with its module in front: `Position`, `som::data::List<i32>`.
- A function type can't be written as a type argument yet (`type_name<fn(i32) -> bool>()` is
  a parse error), which is a parser gap, not part of this.

**`any Trait`** (renamed from `dyn Trait`; `docs/any.md`, tests `tests/corpus/any_traits`)

- `any` is a contextual keyword: it only means this before a trait name, so `numbers.any(...)`
  still works. `out` is contextual the same way (before a name on the same line). `fail` stays
  reserved, since `fail (x)` and `fail - 1` can't be told apart from a variable.
  The rule is one pass at the end of `lex()` (`contextual_keywords`,
  `crates/compiler/1-lexer/src/lib.rs`), so the parser, the terminal highlighter and the
  LSP agree. The VS Code grammar approximates it with a regex lookahead
  (`editors/vscode/syntaxes/som.tmLanguage.json`) and hasn't been tried in an editor.
- Written `dyn Shape` gives "`dyn` is written `any`" with a fix.
- The compiler's names changed too: `Ty::Any`, `TypeExpr::Any`, `NotAny`, `any_*`, `anys`,
  `any.rs` in typeck and lowering.
- An `any`'s type tag is now `type_id` of what it holds, so `d.type_id() == type_id<T>()`
  would hold, and the tag means the same while compiling and when running.
- The rule for choosing between `any Shape` and `<T: Shape>` is in `docs/any.md`: ask whether
  the type can differ, as the program runs, in the one place you're writing.

**`as?` and `Downcast<T>`**

- `value as? T` gives `T?`. `Expr::TryCast` (`crates/core/ast/src/expr.rs`), parsed after `as`
  when a `?` follows (`crates/compiler/2-parser/src/expr/mod.rs`), checked by `infer_try_cast`
  (`crates/compiler/4-typeck/src/check/ops.rs`), lowered by `try_cast`
  (`crates/compiler/6-lower/src/rvalue.rs`).
- A reference to an `any` is asked for a reference to what it holds: `animal as? &Dog`,
  `&mut animal as? &mut Dog`. It compares the tag, then borrows the value from wherever it
  lives, inline or on the heap (`downcast_any`, `crates/compiler/6-lower/src/any.rs`). The
  target must implement the `any`'s trait, or it's an error (`InvalidTryCast`, with hints).
- Any type can implement `Downcast<T>` (`std/traits.som`) and then be `as?` of a `T`.
- An owned `any as? T` is not supported: a mismatch would have to drop the value. The error
  says to ask by reference.
- Tests: `tests/corpus/any_traits/downcast_*`.

**`Cast<T>`**

- `as` now tries the language's own conversions, then the type's `Cast`, then the target's
  `From`. Where a type has both `Cast` and `From`, `as` uses `Cast`.
- It's recorded in `Records::casts` (`crates/compiler/4-typeck/src/lib.rs`), not in the `From`
  conversions map, because the prover and editor read that one as `[target, source]`.
- Test: `tests/corpus/conversions/as_through_cast.som`.
- Not done: numbers don't implement `Cast`, so `T: Cast<u32>` doesn't accept an `i32`.

**`each` in contracts** (tests `tests/corpus/invariants/each_*`)

- `@contract each .sparse < .dense.len` above a struct: said of every element, `none`s
  skipped. `Expr::Each`, parsed only inside a `@contract` (`ctx.contract`), so `each` stays a
  name everywhere else. Its type is the element type, unwrapped (`each` in
  `crates/compiler/4-typeck/src/check/field.rs`).
- The prover keeps it as facts about a place of its own, `sparse.[]`
  (`crates/compiler/5-prove/src/elements.rs`). `let p = .sparse[i]` copies them to `p`;
  `.sparse[i] = v` loosens them just enough to hold of `v`; a list known to be empty holds
  every one.
- `@unchanged each` on a method (`EffectChange::Elements`) keeps them: what it's given of a
  generic type (`value: T`) may be added, nothing else. `push`, `pop`, `clear` and `swap`
  have it. Any other `&mut` call, `&mut xs[i]`, or `xs[i].push(…)` forgets them. The mark is
  trusted, not checked against the body, as `@effect` is.
- The limit: a write can only loosen what's known of every element, never tighten it. A
  sparse set's swap-remove needs tightening (every slot below `len - 1` after the pop, true
  only because the one slot holding `last` is overwritten), which takes the invariant
  `sparse[dense[i]] == i`, not something `each` can say. So `example/ecs/sparse.som` checks
  `p < .values.len` instead, and `each` suits what only grows. A `@trust` statement was
  considered and not added.
- Not done: `each` in `@require` or a function's `@contract` isn't tried; `.iter().all(…)`
  as another spelling needs optionals narrowed through references first.

## What's missing for the ECS

Ordered by how likely each is to block the library. Where I say "unverified" I haven't tried
it.

1. **Queries as types.** The nicest query is a struct, `struct Q { pos: &mut Position,
   vel: &Velocity }`, with `@for f in Q` giving each field's type as a type and whether it's
   `&` or `&mut`. The design doc lists `@fields(T)` with `.type`; the tour only shows
   `@name(f)` and `value.f`. Unverified whether a field's type can be used as a type
   argument (`world.column<@type(f)>()`) or inspected for `&`/`&mut`. Without it, queries have
   to be tuples, which are hand-written `Tuple2` to `Tuple8` structs (`std/tuple.som`) with no
   variadic generics, so each arity needs its own `Fetch` impl.
2. **Giving out several references from one world.** A query iterator must hand out `&mut A`
   and `&B` from different columns. The borrow checker can't prove that, so the iterator has to
   build the references from raw pointers. Unverified whether `*u8` to `*T` casts are
   convenient and whether an iterator can return a `&mut` made that way. If not, we need an
   explicit unchecked-reference escape hatch.
3. **A bound a type doesn't meet crashes lowering** (`TODO.md`, 2026-11-29). `square("hello")`
   against `T: Multiply` passes the checker and panics in `6-lower/src/instances.rs`. A generic
   `T: Component` API would hit this at the first mistake.
4. **Conflicting queries.** Two `&mut Position` in one query, or two systems that overlap, should
   be an error while compiling. We can express that with `@assert` over `@fields(Q)`, once
   item 1 works.
5. **Smaller papercuts** that will show up while writing it:
   - `map.get(&x)` needs `x` in a variable; a temporary doesn't live long enough.
   - `List<any Trait>` literals of mixed types don't infer their elements.
   - `Map.get` gives `&V?`, so `*(counts.get(&w) else &0)`.
6. **Parallel systems** are deferred (`TODO.md`, "Parallelism"): atomics, threads, and a
   `Parallel` auto-trait. Run systems on one thread first.

## Plan

The first step is a prototype that finds which of the gaps above are real.

1. **Storage.** `World` holds `Map<u64, any Storage>` keyed by `type_id<T>()`. `Column<T>` is
   a typed struct implementing `Storage` (remove, length, swap-remove), and `as?` gets the typed
   column back with no raw pointers.
2. **Entities.** A `@Copy @Eq @Hash` struct of index and generation, a free list, and a
   sparse-set `Column<T>` first. Archetypes later if the sparse set is too slow.
3. **Queries.** Start with the one-component case, `world.query<&mut Position>()`, then two,
   written as tuples. Try the struct form (item 1) once those work.
4. **Systems.** `fn(&mut World)` values in a list. No parameter injection from signatures: it
   would need reflection on function parameter types, which som doesn't have.
5. **Checks.** An `@assert` that rejects a query borrowing one component mutably twice.

A zero-change fallback, if the dynamic world is too much at first: a "static" world, a user
struct with one `Storage<T>` field per component, with queries and conflict checks written by
`@for f in World`. It doesn't need anything new from the compiler, and it would still show
whether the compile-time side holds up.

## Open questions

- What does `Storage` need so a column can be swapped, resized and dropped without knowing `T`?
  Erased through `any Storage`, or through an erased column of bytes and a drop function?
- Should a std `trait Any {}` with `impl<T> Any for T {}` exist, so `List<any Any>` can hold
  resources and events? Unverified that a blanket impl works with `any`.
- Do we want `as?` for owned values, with a mismatch giving back the original (`Self?` can't
  do that; it would need a `T!`-like pair)?
- Should numbers implement `Cast<T>` so generic code can bound on them?
- Is a collision check on `type_id` worth it (a `HashMap<u64, String>` in lowering that errors
  on two different keys)?

## Other loose ends from this round

- The tour and the readme don't mention `as?`, `Cast`, or the contextual `any` and `out`.
- Open a `.som` file in VS Code to check the new grammar rule colours `any Shape` and
  `f(out total)` and leaves `numbers.any(...)` alone. I couldn't run a check on the JSON here.
- `std/` is saved as a library (`std.somlib`) by `build_std` in `crates/tools/cli/src/lib.rs`, a
  change that was in the working tree and is not part of this work. If std changes behave
  oddly, rebuild it.
