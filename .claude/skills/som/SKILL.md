---
name: som
description: Writing and changing som code, the language this repo builds. Use when writing, editing or reviewing any .som file (std/, tests/corpus/, examples, programs) or answering how something is written in som. Says where the language is described, what differs from Rust, how to check code, and to write down every quirk found along the way.
---

# Writing som

som is this repo's own language, and it's still being built. Don't fill gaps with Rust: much
looks like Rust, but plenty differs. When unsure how something is written, look it up instead of
guessing.

## Where the truth is

- `docs/tour.md`: the language, one feature at a time, each section a whole program. Read the
  section for a feature before writing it.
- `tests/corpus/<feature>/`: small programs that compile and run, one folder per feature
  (`optionals/`, `failing/`, `closures/`, `typestate/`, …). The newest syntax is always here,
  because the corpus has to pass; a doc can lag behind it.
- `std/`: the standard library, written in som, so it's also the biggest example of current
  style. What `List`, `Map`, `string` and the rest offer is in their files there.
- `docs/compile-time-code.md` (`@const`, `@for`, `@if`, attributes), `docs/shaders.md`,
  `docs/errors.md`, `docs/any.md`, `docs/package-registry.md` for their own areas.
- `TODO.md`: known bugs and rough edges. A quirk may already be listed there, with a workaround.

## What differs from Rust

Each point has its section in `docs/tour.md`.

- Don't end lines with `;`. It's optional, and the editor shows it faded; use it only between
  two statements on one line. `if c a else b` needs no braces. A branch starting with `-`,
  `(` or `[` is set apart from the condition by a space.
- Items on lines of their own need no `,`, in any list: fields, arguments, an array's elements, those of an `@for`.
- `fn f(x: i32) = x * 2`: a one-expression body comes after `=`, and the `->` can be left out.
  A block without `->` gives nothing, whatever its last line is.
- `fn open(title: string, width: i32 = 800)`: the last parameters can have defaults, which a call
  leaves out by their order; there are no named arguments. A trait's method has them in the trait.
- Inside a method, `.field` is `self.field`.
- In an impl block its own type is `Self`, `fn new() -> Self = Self { … }`: `som format` writes it so. A pattern
  doesn't take `Self`.
- `match` arms take `|`: `"yes" | "y" => …`, `North | South => …`. The patterns beside each other can't bind names,
  and there are no guards.
- `for x, i in xs` gives each value and its place, `for (a, b), i in pairs` each tuple taken apart too.
- `"{x}"` shows a float with six digits; `x.exact` is the text that reads back as the same number.
- `enum Key: i32 { W = 87, S = 83 }`, `enum Header: string { ContentType = "content-type" }`: variants with values
  need their type after the enum's name, any type at all. `key as i32` gives the value; `"{key}"` is still the variant's name.
- `scheme: enum { Http, Https }` in `struct Url` is an enum of its own, `Url::Scheme`, as visible as the field and with the
  struct's `@Copy`, `@Eq` and `@Hash`, or those above the field, and the struct's type parameters it names. Only a struct's field can have one; there are no inline structs, `(w: f32, h: f32)` is that.
- `T?` is a `T` or `none`, with no `Some`. Write `x else fallback`, or `if x { … }`, where `x`
  inside the `if` is the value itself. `?` passes `none` on.
- `T!` is a `T` or a failure, and any `Display` value with no `Rc`, `any` or raw pointer in it can be the failure. Write `fail "why"`,
  `x else fail "doing what"`, `x else e => …` and `?`. There's no `Result`, `Ok` or `Err` to
  write, and a `T!` can't be dropped without being handled. A `@test` can use `?` without a `-> !`: a failure fails it.
- `panic("message")` stops the program, `@panic("message")` stops compiling, and `@impossible` marks a place that can't be reached.
  All stand for a value of whatever type is expected there. A function of your own that never returns says
  `fn stop() -> @impossible`, and a call of it does too.
- `= @builtin` is the body of a std function the compiler makes, nowhere else. A new one goes in `BuiltinFunc` (`som_lang`), and what
  the compiler does for it in `som_mir::builtins`, which doesn't compile without it.
- Plain `+ - *` stop the program when they go past the end of the type. `+% -% *%` wrap and
  `+| -| *|` saturate: say which one you mean.
- `[i]` compiles only where the index is proven in range. Otherwise use `.get(i) else …`.
  `@require` and `@contract` are proven while compiling, not checked at run time.
- `@draft` above a function, or `@draft file` first in a file, checks what isn't proven there (indexes, divisors,
  narrowing, called `@require`s) as the program runs, and stops it. For prototypes: not in `std/` or a package. Its own
  `@contract`s, and what a shader runs, still have to be proven. `--strict` (`som check`, `run`, `test`, `build`) gives what's left as errors.
- `"{x}"` puts a value into text; no `format!`. There are no macros at all: compile-time code is
  plain functions called with `@`.
- `struct Row { @for c in @columns("a.csv") { @ident(c.name): @ident(c.kind), } }`: an `@for` among items, fields,
  variants or members goes through a list written out, or one worked out while compiling.
- `[a, for x in xs { f(x) }, if c { b }]` is a `List`, not an array: each line of a body that gives a value adds it, one that gives nothing is only done. `if c { a } else { b }` is one item, and alone leaves it an array.
- `[value; 4]` copies `value`. `array_of(i => make(i))` makes an array of values that move, as long as where it
  goes says: `let names: [string; 4] = array_of(i => "n{i}")`.
- `@Copy @Eq @Hash` above a struct, not `#[derive]`. A struct moves and doesn't compare until
  marked. An attribute is a trait or a struct with `@attribute(Struct | Enum | Field)` above it; a struct's fields are
  what it takes, `@Range(0, 120)`. `@for T in @Eq { impl … }` gives the marked types impls, and
  `@attribute(f, Range)` in `@for f in T` reads a field's, as a `Range?`.
- `T is Hash + Eq` says what a type is, `N: usize` what type a value has: a trait never goes after `:`. `impl<T> List<T>` says no more
  than `impl List`, and `som format` writes it so.
  `impl Drop for Rc` is of every `Rc`, with the struct's own `T`; `impl Hash for Rc where T is Hash` of some; `impl File<Open>`
  of one. A name that isn't the struct's is a parameter once `where` names it: `impl Hash for [T; N] where T is Hash, N: usize`,
  `impl Share for &T where T`. A method takes a `where` after its signature: `fn sort(&mut self) where T is Compare { … }`.
  A bare name is every one even with defaults: `impl Color` is of translucent ones too, `impl Color<Opaque>` isn't.
- `type` is a keyword only before an alias's name, `type Meters = f32`. Anywhere else it's a name: `event.type`, `fn socket(type: i32)`.
- `any Trait`, not `dyn Trait`. Closures are written `(x) => …` or `x => …`, and a capturing
  closure is taken as `F is fn(i32) -> i32`.
- Functions and constants of another module, or of another file of this one, are always written with their module, `io::println`,
  `c::puts` (its own needs no `use`; the program's root has no name, so its files share them alone); its types and traits can be
  named alone after the `use`, `File`. `use som::io::*` lets all of them be. The prelude's (`assert`, `vec3`) have no `use` and are written alone.
- Visibility is nothing (its file), `mod`, `pkg` or `pub`. A folder is a module. A `use` starts from the folder with the `@package.som`
  (or the program's), whichever file it's in: `use genes::deep`, also in `genes`; `use creature::genes` is the same module as `use genes` in `creature`.
  `@package.som` names the packages a program uses, `package("wgpu", "0.3")`, and the C libraries that have to be
  installed, `system("raylib")`, both used by `use <name>`. "Package" means som code; "library" means only C libraries.
- `out p` passes a variable for the function to fill in. `Rc<T>` gives shared ownership, `Arc<T>`
  across threads.
- Raw pointers: `*` to anything; `*T` to one `T`, `mem::alloc<T>()`, with `take()`, `put(v)`, `at()`, `at_mut()` and `free()`; and
  `*[T]` to a number of slots, which it holds as `.capacity`: `mem::null<T>().many(0)`, then `slots.resize(8)`. Its `put(i, v)`,
  `take(i)`, `at(i)`, `part(start, count)` and `view(count)` need the index proven, and are in `std/mem/slots.som`. `p.many(n)` says how many
  a `*T` from C points to. `Alloc<T>` owns such slots and frees them.
- `impl Display` writes into `to: *[u8]`: `fn display(&self, to: *[u8]) = "({.x})".display(to)`, or a part at a time,
  `at = "(".display_at(to, 0)`, then `at = .x.display_at(to, at)`.
- `@parallel for x in &mut xs { *x = … }` (or `for x, i in`) runs on every core and is done when it ends; no
  `use` needed. `use som::parallel`: `parallel::map(count, i => …)` makes a list in order. Such a loop can't
  change anything but `x`, nor `break`, `return` or `fail`. What it reads and makes has to be `Parallel` (no `Rc`,
  `any` or raw pointer; a type parameter says `T is Parallel`; `@Parallel` above a struct vouches for its own raw pointers). Under about 30 µs of work it stays on one core by itself.
- `let mut task = @task build(id, ground)` does a call beside the program, and
  `@task fn load(…) -> Level` makes every call of `load` one, giving a `Task<Level>`. `task.poll()` gives what it made
  once, `none` until then; `task.finish()` waits; dropping it says it isn't wanted, so keep it. What it's given
  is moved in and has to be `Parallel` and `Owned` (no reference in it): share with an `Arc`. `use som::task`
  is only needed to write the type, `Task<Mesh>`.
- `fn loads(path: string, gpu: &mut Gpu) -> Level yields Loading { … yield Reading … }` stops at each `yield`. `loads("alps")` only makes
  one, a `loads::Coroutine`; `loading.poll(&mut gpu)` goes on to the next `yield`, given what's a reference anew, and gives the
  `Level` once (`true` once, for one that gives nothing); `loading.now` is what it yielded last, a `Loading?`; `loading.finish(&mut gpu)`
  does the rest at once. `yields` alone says nothing in between. No reference is kept over a `yield`: take it again after. Dropping one
  stops it. Not for methods, nor with a `where` (say `<T is Copy>`) or anything above it, such as `@test`.
- In a shader, `@variant if u.sea { … }` and `@variant match u.kind { … }` compile a version for each way, picked
  per draw by the uniform: only `bool`, `u32` and `i32` uniforms, joined with `!`, `&&`, `||`. It's a plain `if` on the CPU.
  A version is built beside the program when first drawn with, and one with all of the code is drawn until it's there;
  `material.build(&mut gpu, &[…])` makes them ahead. At most 64 a shader, so not on a number that changes each frame.
  `som run --profile` says which `if`s are worth it.
- C: `use extern "name"` reads the header into som (with a `@package.som`, `system("name")` there and `use name`), and `extern "c"` gives the C library as `c::`.

## Checking

- `som check <path>` checks a program, file or folder without building it. `som run`, `som test`
  and `som build` do what they say, and `som format` lays files out the one way.
  `som test --filter <name>` runs only the tests with that in their name (`--exact`: only the one called that), `--target web` builds for the
  browser, and `som run <path> --profile` times each function and each of the GPU's passes.
- `assert_recorded(&now, 0.001)` in a test compares a `Recording` (`use som::recorded`), rows of numbers by name, with the file it made in `recorded/` beside the test
  when that first ran: for a pose or a mesh that has to stay as it is. Delete the file to record it anew, only when the change is meant, and commit it.
- `@meta::warn("…")`, `@meta::hint("…")` and `@meta::error("…")` (`use som::meta`) have the compiler say something, in the editor
  too: `@if N > 64 { @meta::warn("…") }`. From a package, it points at the program's code using it. `@panic("…")` stops there instead.
- `--stack` (`som run`, `som test`, `som build`) makes a failure print the calls that led to it, and `meta::stack()` (`use som::meta`) give
  them; without it, that's an empty list.
- All of these first compile the C code of the program's packages and run their `build` commands, and stop with exit code 1
  and what that would be if it isn't trusted yet. Read it, and add `--trust` if it's what you expect of those packages.
- Use `target/debug/som` from this repo after `cargo build`, not an installed `som`.
- Once a change checks, run `som format` on the files you changed and `som check --fix` on the
  program, then look over what the fix changed and check again. A fix that breaks or changes
  what code does is a compiler bug: undo it and write it in `TODO.md`.
- If the error points into `std/`, std itself doesn't check, and no program will until that's
  fixed. Say so; don't work around it in the program.
- A new corpus case is just a file with a header (`// expect: exit 42`, `// expect: ok`,
  `// expect: error Kind`); see `tests/corpus/README.md`. Run one category with
  `cargo test -p som_corpus -- <category>::`.

## Write down every quirk

The language and compiler are under active development, and breaking changes are welcome when
they make things better. Nothing has to stay as it is for compatibility. So whenever something
seems illogical, or you have to work around the language, the compiler, std or the header
importer, write it down instead of quietly working around it:

- An error that's wrong or confusing, a construct that should work but doesn't, a needed
  workaround, something easy to get wrong, a missing std function, a hint that would have helped.
- Add it to `TODO.md` under a `### Found <doing what> (<date>)` section, as `- [ ] …`. Say what
  you wrote, what happened, what you expected, and the workaround you used, so it can be undone
  once fixed. Check first whether `TODO.md` already lists it.
- Mention it to the user when you finish, briefly. If the fix is a better design rather than a
  bug fix, say what you'd change; don't hold back because it would break existing code.
- If you do fix it, fix it properly. Change the syntax or behaviour, update every use in `std/`,
  `example/`, the packages (`github.com/som-language`), the corpus and the docs (including this file), and add no compatibility shim or
  migration message.

## Comments say what is, not what was

A comment, a doc or a config file describes the code as it is now and why it is that way. Never
leave a note on what it used to be or how it changed: no "was", "now", "no longer", "used to",
"moved from", "replaces", "split out of", dates of a change, or the old name. History is git's. When
code changes, rewrite the comments around it as if it had always been so, and delete what only
explained the old state.

## Keep this file current

When a language change renames, adds or removes syntax, update the list above in the same
commit.
