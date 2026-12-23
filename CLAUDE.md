# som

A compiler for som, a language of its own, written in Rust (`crates/`), with its standard
library (`std/`) written in som, and small programs in `example/`. What std leaves out because it
has external dependencies is in packages, each in a repository of its own in the GitHub
organization `som-language` (`sdl`, `wgpu`, `image`, `json`, `dessert`, …), which the examples
name by git. To change one together with a program that uses it, clone it and name the clone in
the program's `@package.local` (`docs/package-registry.md`).

The game engine written in som (rendering, physics, animation, ecs, …) is `~/tria`, and the game
on it is `~/hiraeth`. They are the biggest programs that use the language: a change here that
breaks them is checked there, with `~/som/target/debug/som check example/level` (or any package)
from `~/tria`.

- Before writing or editing any `.som` file, load the `som` skill, including for a corpus case
  added for a compiler change.
- The language and compiler are under active development: breaking changes that make them better
  are welcome. Write down anything illogical or any workaround in `TODO.md`, as the skill says.
- Tests: `cargo test -p som_corpus -- <category>::` for one corpus category, the ones a change
  touches. The whole corpus is CI's to run, on a push: here it keeps the machine busy for minutes.
- `just run|test|build|check|format <path>` runs the som CLI from this checkout, as `cargo som` does; `just corpus [category::]` runs the corpus, and `just` lists them.
