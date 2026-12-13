# Compilation units: what's left

As of 2026-11-30.

## Where it stands

Libraries are compilation units of their own, and a library's cache depends only on it and the libraries it uses. The corpus passes: 1618 cases, also with `SOM_CORPUS_WHOLE=1`.

- **Ids carry their unit.** `Id<T>` is a unit plus an index within it. Arenas and `PerId` tables keep each unit's part apart, and an earlier unit's part is shared, not copied. Modules (`ModuleId`) and impl blocks (`ImplId`) are numbered the same way. Nothing in the passes counts offsets any more.
- **A library is checked after only what it uses.** Its own part is saved in `<program>/.build/[triple]/<package>.sompkg`, stamped by its files, std's stamp and its dependencies' stamps.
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

A `.sompkg` caches only the front end. Lowering, the optimizer and C codegen still run over the whole program, and the C compiler is where most of a build's time goes. Rust's split is the model: an rlib holds metadata plus object code for the crate's non-generic functions, and generics are instantiated where they're used.

- [ ] Lower and compile a library's non-generic functions when the library is checked, into `<lib>.o` beside its `.sompkg`, under the same stamp.
- [ ] Give a library's functions symbol names that are the same in every program: the unit's name plus the function's path, not a number lowering gives out.
- [ ] In the program's C, declare a library's functions it reaches instead of defining them, and link `<lib>.o`.
- [ ] Generic functions and their instances stay with the program, as now.

What's given up is inlining and tree shaking across libraries. Unused library functions are linked in unless the linker drops them (`-ffunction-sections`, `--gc-sections`), and LTO could win inlining back later.

## Smaller parts

wgpu's part is 9.3 MB, against 3.5 MB for all of std, and taking it in is about 57 ms: 40 ms reading the AST, resolver and type checker's parts, under 1 ms for the types, 5 ms for taking them in. Measured (2026-11-30), the bytes are:

| | bytes |
|---|---|
| AST | 5.3 MB |
| source text | 1.9 MB (SDL3's generated bindings are 1.6 MB of it; std's files 9 KB) |
| resolver | 1.1 MB |
| type checker | 0.6 MB |
| type table | 0.35 MB |

About 400,000 spans are written, 14 bytes or so each, most of the AST, resolver and type checker's parts. Writing std's sources by reference or only the types past std's would save well under 5%, so neither is worth doing. What would is less to read:

- [ ] Write a span in fewer bytes. Its line and column are 4 of its 6 numbers, and could be worked out from its offset, but doing that when reading costs about what reading the bytes does. A span that's read lazily would need `Span`'s fields not to be public.
- [ ] Import only the functions and types of a header that are used, or write each header's bindings once per header and system (`.build/imports`), not into every library's part. SDL3 and webgpu are 65k expressions and 1,580 functions, nearly all of it unused.

## Tested

`crates/driver/tests/units.rs` checks programs after packages, each named in an `@package.som`.

- [x] **Arithmetic in types across siblings.** A type like `N * M` is kept in a normal form whose terms are sorted by type id. When two sibling libraries' types meet in one session, `take_in` puts them in normal form again. Two libraries that don't use each other write `A * B` over their own parameters, and the program has them meet.
- [x] **Writes to an earlier unit** are found only at run time: an arena panics when an earlier unit's shared part is written. A program is checked after two libraries that use a third, and again with every part read as saved, so a pass that still writes into an earlier unit (as `settle_enum_value_params` did) fails in CI, not in a user's build.

## Follow-ups

- [x] **Proving and borrow-checking libraries.** Done when a library's part is made (`pipeline::check_bodies`): its own functions are proven, lowered with each instance checked, and borrow-checked, once, and a program using it is told what's wrong where it is. wgpu takes 225 ms to check cold, 8 ms to save, then it's read as saved.
- [x] **Library errors in the editor.** Tested through `som_driver::analyze`, which the LSP calls. This found that an editor's in-memory session was kept by what the files were on disk, so a library edited after being analyzed showed no errors: it's kept only by the libraries before the one being edited now (`Chain::kept`).
- [x] **Project dependencies.** (Since replaced by `@package.som`, `docs/package-registry.md`.) A library was declared where it's used, at the root of the program or library that uses it: `use wgpu from "../../libs/wgpu";`, the path a folder from the file that writes it. Nothing is looked for any more: `$SOM_PATH` and `libs/` are gone. A name is one library and a folder one name, a cycle names who uses whom, and a library is declared nowhere else, std not at all.
- [x] **Git sources.** `git("github.com/owner/repo", "v1")` in `@package.som`, fetched into a cache folder at the commit `@package.lock` says, then a folder like any other (`docs/package-registry.md`).
- [ ] **Versions, platforms.** If they're wanted, a `som.toml` could hold them; a program's `use … from` stays for a folder. Bumping a revision means editing a source file, which is what a file for tools would be for.
