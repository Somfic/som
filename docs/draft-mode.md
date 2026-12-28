# Draft mode

*Status (2026-12-23): the proofs, `som check --strict` and the count are built, steps 1 and 2
[below](#in-what-order). The rest is a design. "Today" is
what the compiler did when this was written, read in its code or tried with a small program.*

Built: `@draft` above a function, or `@draft file` first in a file. In it, an index, a divisor, a narrowing or
a called function's `@require` that isn't proven is checked as the program runs (`6-lower/src/draft.rs`).

- Each is checked on its own: a check adds nothing to what the prover knows after it, as the prover and
  the compiled code don't always go through an expression in the same order.
- Still errors: an unproven `@contract` of its own, a `@require` about `each`, and whatever is proven
  separately for each instance of a generic function.
- What a shader runs has to be proven (`UncheckedOnGpu`), as the GPU can't stop.
- An editor marks each where it is with a hint, VS Code's grey dots, which says what isn't known. `som check
  --hints` prints them.
- `--strict`, on `som check`, `build`, `run` and `test`, gives each as the error it would be without `@draft`, for CI. `som check` and `som build`
  end with how many there are: "3 checks left to run time in 2 `@draft` functions". Both are about the program's own
  code, not its packages'. A build that's up to date already doesn't count them again.

som asks for proof before a program runs: that an index is inside, that a value isn't used after it's
moved, that nothing changes what's borrowed. That's right for code that's kept and in the way of code
that's tried out. Two features let a program start loose and be tightened in place, in one language:

- **`@draft`**, on a function or a file (`@draft file`): what can't be proven is checked as the program runs, and a value
  used after it's moved is copied instead.
- **`@Shared`**, on a struct: a value with several owners, any of which can change it, as an object is in
  Python. It's a kind of type, useful in strict code too.

```som
@draft
fn damage(players: &mut List<Player>, i: usize, amount: i32) {
    players[i].hp -= amount         // stops the program if there's no `i`th
}
```

## The rules

1. **`@draft` only accepts more.** A program that checks without it does the same with it. Taking it away
   gives errors, never another result.
2. **Strict code can trust everything it's given**, whoever calls it. What a draft hasn't proven is
   checked before strict code sees it.
3. **Never undefined.** A draft can stop the program. It can't read past an end, free twice or race.
4. **Every check and copy can be seen**: in the editor, and with `som check --strict`.

Rule 2 is why the borrow checker isn't simply turned off. Moves decide who frees a value, so ignoring them
frees it twice. And a `&mut` parameter is C's `restrict` (`10-codegen/src/lib.rs`), so two that are the same
place give wrong results without a word.

## What changes in a draft

| | Strict | `@draft` |
|---|---|---|
| `xs[i]` | proven inside | checked, stops |
| `a / b` | `b` proven not 0 | checked, stops |
| `let b: u8 = n` | proven to fit | checked, stops |
| `@require` of what's called | proven at the call | checked at the call, stops |
| `@contract` of its own result or struct | proven | checked where it returns, stops |
| a value used after it's moved | error | copied where it was moved |
| moving out of a reference | error | copied |
| conflicting borrows, a reference that outlives its value | error | **error** |
| types, unhandled `T!`, visibility | error | **error** |

What's *known* to be wrong stays an error: `[1, 2, 3][5]` is a mistake in a draft too. The prover already
tells the two apart (`never` in `ProveError`).

`@draft` covers the closures written in the function, and nothing it calls.

## Proofs

**Most of this exists.** `--check-proofs`, made for the prover's fuzzer, checks indexes, divisors,
`@require`s and `@contract`s again as the program runs (`6-lower/src/failure.rs`). A draft needs the
same checks where the prover did *not* succeed. The prover would hand over what it couldn't prove as it
hands over which `+` fits (`Typed::mark_fits`), and lowering would check those.

After a check the prover knows it holds, as after an `if`, so the next `xs[i]` needs none.

### Edge cases

- **`@require` has to be checked at the call.** `--check-proofs` checks it where the function starts,
  which would put the check in strict code and in the precompiled standard library, for every caller.
- **On the arguments' values, not on what was written.** In `below(next())`, `next()` runs once.
- **Shaders stay strict.** The GPU can't stop. A draft function reached from a shader gives its errors as
  before, saying that the shader is why.
- **While compiling, a check that fails is a compile error**, at the check.
- **`each` can't be run** (`runs`, in `failure.rs`), and checking every element at every call would be
  slow without saying so. It stays an error.
- **A `@contract` of a function giving `T?` or `T!`** isn't checked by `--check-proofs` today, nor are a
  struct's where one is made or a field is written (`TODO.md`). Rule 2 needs these first: strict code
  would rely on them unchecked. Until then those stay errors in a draft.
- **A generic function is proven per instance**, so what's unproven has to be kept per instance too, and
  in the saved lowering (`6-lower/src/cache.rs`).

## Moves

```som
@draft
fn main() {
    let team = load()
    let backup = team       // copied: `team` is used below
    show(team)              // moved: it's the last use
}
```

The borrow checker already says where a value used later was moved (`moved_at` in `UseAfterMove`). Those
places are lowered as copies and it's checked again, until there are none left. Each round only adds
copies, so it ends. A last use stays a move, which is what makes rule 1 true: strict code has no copies.

**What's missing is a way to copy.** `string`, `Rc` and `Arc` are `Share`, and cheap. A `List` isn't, and
the standard library has no trait for a real copy. It needs one, `Duplicate` say, written for `List`, `Map`,
`Set` and `Queue`, and worked out for a struct from its fields. An explicit `.duplicate()` is useful in
strict code as well.

### Edge cases

- **A copy isn't what Python does.** After `let b = a`, `b.push(1)` doesn't change `a`. This is the most
  likely surprise in the whole design: it runs, and gives something else than expected. So a copy that's
  changed while the original is still used is a warning: "this changes a copy of `team`; mark `Team`
  `@Shared` for both to be the same one".
- **Some things have no copy**: a `File`, `Process`, `Task`, an `any`, a type with a raw pointer. Moving
  these twice stays an error, with sharing as the hint.
- **In a loop**, a value moved each time round is copied each time, a list of a million as well. Mojo
  had implicit copies of `List` and took them out for this reason [1]. Here they're only in drafts and
  shown, but `--profile` has to name them too.
- **In generic code**, whether `T` can be copied depends on the instance, so an error can only be given
  there.

## `@Shared`

```som
@Shared
struct Player { name: string, hp: i32, items: List<Item>, target: Player? }

let hero = Player { name: "Ada", hp: 10, items: List::empty(), target: none }
let same = hero             // the same player
same.hp -= 3                // hero.hp is 7
```

It's on the type because values travel: a function that kept a second owner of a plain list and passed it
to a strict one would break rule 2. `Rc<T>` stays for sharing what doesn't change; today changing it is an
error, "every copy of it sees this".

A value is a counted pointer to its fields, which is `Share`, so it's never "used after it's moved".

### Changing what others hold

- **Reading or writing a field is done at once**, `p.hp = 4`, and needs no check.
- **A borrow that lasts**, `&mut p.items` given to a function or a loop over `p.items`, is noted in the
  object until it ends. Another that conflicts stops the program and names both places.
- **A method's `self` is the pointer, not a borrow of the whole object.** Otherwise a method that calls
  something that calls back stops the program, which is the usual complaint about Rust's
  `Rc<RefCell<T>>`: a long account of leaving Rust for games lists "dynamic borrow checking causes
  unexpected crashes after refactorings" [2]. Swift's classes work this way too.
- **A borrow is an owner while it lasts.** In `use_all(&mut p.items)`, something called may drop the
  last other owner of `p`. Lobster found it needs the same [3].

Swift checks this in release builds too, since version 5 [4]. It's usually cheap, but one user measured
0.35 s against 0.19 s parsing with and without it [5]. So checks belong on lasting borrows only,
and strict code that borrows once outside its loop pays once.

### Edge cases

- **Cycles leak.** `a.target = b`, `b.target = a` is never freed. There'd be a `Weak<T>`, and a report of
  what was never freed when a draft program ends, with its type and count. Lobster's author finds such a
  report largely enough [3]. Nim collects cycles instead, and advises marking types that have none, for
  the cost [6]. A collector can be added later without changing the language.
- **Dropping a long chain overflows the stack.** This is so today: a list of 2,000,000 `Rc` nodes ends in
  a segmentation fault where 1,000 is fine, as each drop calls the next. `@Shared` makes such chains
  common, so dropping has to go through a list of what's left to drop.
- **The prover knows little about it.** Any call, or a write through another `Player`, may change
  `p.items`, so what's known of it is forgotten. Strict code borrows the field first and proves things of that.
- **No `restrict`** for anything reached through one without a borrow.
- **No `@contract` on one**, to begin with: a method that calls out halfway would show it broken.
- **No references in its fields**: they'd have to outlive every owner. It has to be `Owned`.
- **A function can't give back a reference into one**, to begin with: the borrow would have to end in
  the caller.
- **One thread.** It isn't `Parallel`, so not in `@parallel for`, a `@task` or a shader. This is the wall a
  prototype hits when it's made fast, so the error should say what to do: take the plain data out first.
- **`==`, hashing and printing** could mean the object or its fields, and printing a cycle never ends.
  `==` is an error until `@Eq` is written, which compares fields; `same(a, b)` asks if it's one object.
- **As a constant**, one shared object would be in the program itself, changed by everyone. Not allowed.

## From draft to strict

`som check --strict` gives what `@draft` hides as the errors they'd be. A build says how much there is:
`draft: 14 checks, 3 copies`. The order matters:

> **Take `@draft` away before `@Shared`.** In a draft, a struct that's no longer `@Shared` is copied where
> it was shared. The program still checks and does something else. In strict code each of those places
> is an error.

This is the one trap found where tightening code changes what it does. The warning for a changed copy
catches part of it. An editor action, "make this a plain struct", should refuse while a draft uses the type.

A published package can't have `@draft` in it. It can have `@Shared`.

## What could go wrong with the idea

- **Drafts that never get strict.** Nothing can force it. The count at each build and the registry's rule are
  the pressure there is.
- **Two languages in one.** D has ownership per function too, `@live`, and a common criticism is that it
  splits the language [7]. Here both kinds use the same types and library, and a draft calls strict code
  freely. That's worth guarding: no function should be callable only from a draft.
- **Slow in the middle.** Mixing typed and untyped code in Racket made some programs over 100 times slower,
  because values were checked each time they crossed over [8]. Here strict code checks nothing extra.
  The danger is copies made by a draft in a loop, not checks.
- **Too little is loosened.** Types and `T!` are asked for as ever. If those turn out to be what's in the
  way, `@draft` won't feel like Python. Trying the first step tells.

Others that did part of this: OCaml at Jane Street goes the other way, garbage collected unless code asks
for more [9]. Rust has discussed cloning counted values by itself for years, and its present plan keeps every
count visible [10], which is a reason to keep copies out of strict code.

## In what order

1. **Proofs** (built): `[i]`, division and narrowing, and `@require` at calls.
2. **`som check --strict`**, the count, and the editor showing each check (built).
3. **The missing `@contract` checks**, which `--check-proofs` and its fuzzer gain from as well.
4. **`Duplicate`**, then copies instead of moves, with the warning for a changed copy.
5. **Dropping without recursion**, a bug to fix whatever becomes of this.
6. **`@Shared`** and `Weak`, tried on one real program before the details are settled.

Stop after 2 and use it for a while: it's worth having alone, and says whether 4 and 6 are.

It's done when:

- the whole corpus gives the same results with `@draft` on every file as without (rule 1);
- the prover's fuzzer, run on drafts, never gets past a check that should have stopped it;
- a program without `@draft` or `@Shared` compiles to the same C as before.

## To decide

- **Is a copy right, or should a draft give an error that offers `@Shared`?** Copies let more run, and are
  the likeliest to surprise. This design copies and warns.
- **On a file, a function or both?** Both here. A whole program, `som run --draft`, is easier to start with
  and easier to forget.
- **The names** `@draft`, `@Shared`, `Duplicate`. `@Shared` is close to the trait `Share`, which it has, and
  that `string` has too without being changeable by all.

## Sources

Read: 2, 3, 4, 6, 10. The others only as a search engine's summary, so check them before relying on a detail.

1. [Mojo 0.25.6 release notes](https://mojolang.org/releases/v0.25.6/)
2. [Leaving Rust gamedev after 3 years](https://loglog.games/blog/leaving-rust-gamedev/) (passages)
3. [Lobster: memory management](https://aardappel.github.io/lobster/memory_management.html) (passages)
4. [Swift 5 exclusivity enforcement](https://www.swift.org/blog/swift-5-exclusivity/) (passages)
5. [Swift forums: parsing performance and exclusivity checks](https://forums.swift.org/t/parsing-performance-and-exclusivity-checks/79333)
6. [Nim's memory management](https://nim-lang.org/docs/mm.html) (passages)
7. [D forum on `@live`](https://forum.dlang.org/post/vuro23$e9d$1@digitalmars.com), [Ownership and borrowing in D](https://dlang.org/blog/?p=2136)
8. [Is sound gradual typing dead?](https://blog.acolyer.org/2016/02/05/is-sound-gradual-typing-dead/)
9. [Oxidizing OCaml: locality](https://blog.janestreet.com/oxidizing-ocaml-locality/)
10. [Rust project goals: ergonomic ref-counting](https://goals.rust-lang.org/2026/ergonomic-rc.html) (passages)
