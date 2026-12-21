# som

A compiler for som, a language of its own, written in Rust (`crates/`), with its standard
library (`std/`) and a few packages (`packages/`) written in som: only generic things that std
leaves out because they have external dependencies (`sdl`, `wgpu`, `image`, `json`, `dessert`),
and the small programs that use them in `example/`.

The game engine written in som (rendering, physics, animation, ecs, …) is `~/tria`, and the game
on it is `~/hiraeth`. They are the biggest programs that use the language: a change here that
breaks them is checked there, with `~/som/target/debug/som check example/level` (or any package)
from `~/tria`.

- Before writing or editing any `.som` file, load the `som` skill, including for a corpus case
  added for a compiler change.
- The language and compiler are under active development: breaking changes that make them better
  are welcome. Write down anything illogical or any workaround in `TODO.md`, as the skill says.
- Tests: `cargo test -p som_corpus -- <category>::` for one corpus category, and the whole corpus
  once at the end.
- `just run|test|build|check|format <path>` runs the som CLI from this checkout, as `cargo som` does; `just corpus [category::]` runs the corpus, and `just` lists them.
