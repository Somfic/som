# som

A compiler for som, a language of its own, written in Rust (`crates/`), with its standard
library (`std/`) and packages (`packages/`) written in som.

- Before writing or editing any `.som` file, load the `som` skill, including for a corpus case
  added for a compiler change.
- The language and compiler are under active development: breaking changes that make them better
  are welcome. Write down anything illogical or any workaround in `TODO.md`, as the skill says.
- Tests: `cargo test -p som_corpus -- <category>::` for one corpus category, and the whole corpus
  once at the end.
