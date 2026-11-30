# Compilation units: what's left

As of 2026-11-30.

## Where it stands

Libraries are compilation units of their own, and a library's cache depends only on it and the libraries it uses. The corpus passes: 1618 cases, also with `SOM_CORPUS_WHOLE=1`.

- **Ids carry their unit.** `Id<T>` is a unit plus an index within it. Arenas and `PerId` tables keep each unit's part apart, and an earlier unit's part is shared, not copied. Modules (`ModuleId`) and impl blocks (`ImplId`) are numbered the same way. Nothing in the passes counts offsets any more.
- **A library is checked after only what it uses.** Its own part is saved in `<program>/.build/[triple]/<lib>.somlib`, stamped by its files, std's stamp and its dependencies' stamps.
- **A program's session takes each part in** (`som_base::units`, `#[derive(Units)]`). Units are renumbered and types interned again as a part is read.
- **Tested by hand:** in a diamond (`a` and `b` both use `c`), `c` is checked once and editing `a` re-checks only `a`. Libraries using each other give "module `x` uses itself".

The commits run from `3b01e528` to `53fd08c6` on `main`. Everything below builds on per-unit ids and per-unit parts.

## Check independent units in parallel

Two libraries with no dependency path between them can now be checked at the same time; they're still checked one after another. Each library's check already reads only std and its dependencies' parts, and writes only its own part.

- [ ] Schedule the libraries by dependency in `Chain::saved_or_check` (`crates/driver/src/library.rs`), checking a library once every library it uses has a part.
- [ ] Give each check its own session: `std.clone()` plus its dependencies' parts. This works today; it only needs threads.
- [ ] Take the parts into the program's session in the same order as now, so unit numbers stay deterministic.
- [ ] Check that what's shared across threads is `Send`: `Library`, `Ast` (`Arc<dyn Fn>` in `system`), and the thread-local renumbering and sources tables. Those are per-thread, which is what's wanted.
- [ ] Header imports write into the program's `.build/imports`: two libraries importing the same header in parallel could race on the cache file.

## An object file per library

A `.somlib` caches only the front end. Lowering, the optimizer and C codegen still run over the whole program, and the C compiler is where most of a build's time goes. Rust's split is the model: an rlib holds metadata plus object code for the crate's non-generic functions, and generics are instantiated where they're used.

- [ ] Lower and compile a library's non-generic functions when the library is checked, into `<lib>.o` beside its `.somlib`, under the same stamp.
- [ ] Give a library's functions symbol names that are the same in every program: the unit's name plus the function's path, not a number lowering gives out.
- [ ] In the program's C, declare a library's functions it reaches instead of defining them, and link `<lib>.o`.
- [ ] Generic functions and their instances stay with the program, as now.

What's given up is inlining and tree shaking across libraries. Unused library functions are linked in unless the linker drops them (`-ffunction-sections`, `--gc-sections`), and LTO could win inlining back later.

## Smaller parts

wgpu's part is 9.3 MB, against 3.5 MB for all of std. Most of it is wgpu's own: its imported headers (`webgpu.h`, SDL3) are 65k expressions and 1,580 functions. About 1.9 MB is source text, some of it std's, written again because `@for` copies made for wgpu's structs carry spans into std's files.

- [ ] Write a source the session already has (std's files) as a reference by its identifier, and resolve it from the session when reading (`som_base::sources`).
- [ ] Write only the types past std's in a part's type table. Every session's table begins with std's, and `take_in` already skips them on reading.
- [ ] Consider caching header bindings once per header and system, rather than per program's `.build/imports`.

## Behaviour to settle

Three cases changed or are untested. None shows up in the corpus or the examples.

- [ ] **Fail listeners.** A library's fail listeners are now added to std's, where before the last unit with any replaced them. Decide which is meant, and test a library that defines one.
- [ ] **Arithmetic in types across siblings.** A type like `N * M` is kept in a normal form whose terms are sorted by type id. When two sibling libraries' types meet in one session, `take_in` puts them in normal form again. Add a corpus case where two libraries' value-parameter arithmetic meets in the program.
- [ ] **Writes to an earlier unit** are found only at run time: an arena panics when an earlier unit's shared part is written. Add a test checking a program after two libraries, so a pass that still writes into an earlier unit (as `settle_enum_value_params` did) fails in CI, not in a user's build.

## Follow-ups

- [ ] **Take-in cost.** Reading wgpu's part into a session takes about 60 ms, almost all of it reading the 9.3 MB part. Smaller parts (above) should bring that down.
- [ ] **Proving and borrow-checking libraries.** Like std, a library unit is only loaded, resolved and type checked. Its bodies are proven and borrow-checked only when it's checked as a program (`som check libs/wgpu`). Run those passes when a library's part is made, so a dependency's errors are found once, where they are.
- [ ] **Library errors in the editor.** A library with errors, or one being edited, falls back to being loaded with the program, which reports them in place. Check this through the LSP, not only `som check`.
- [ ] **Project dependencies.** Libraries are found through `SOM_PATH` and `libs/`. A project manifest naming its dependencies and their versions would replace that. A cycle should then be an error naming both libraries, as Cargo's is, rather than "module `x` uses itself".
