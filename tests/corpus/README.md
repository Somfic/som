# Corpus

Every som program the compiler is tested against. Each case is either a single
`<category>/<name>.som` file, or a `<category>/<name>/` directory with a
`main.som` for multi-file projects.

The header comments at the top of the case (or its `main.som`) say what
should happen:

```som
// expect: exit 42                     compiles, runs, and exits with 42
// expect: ok                          passes every check (not run; may have no main)
// expect: error                       fails with at least one error
// expect: error Mismatch InvalidOperands  fails with at least these error kinds
// ignore: reason                      known failure, skipped by default
```

The `som_corpus` crate (in `tests/`) turns every case into a `#[test]` at build time:

```sh
cargo test -p som_corpus                     # run everything
cargo test -p som_corpus -- borrow_check::   # one category
cargo test -p som_corpus -- --ignored        # only the known failures
SOM_NO_OPTIMIZE=1 cargo test -p som_corpus  # without the optimizer, which has to work too
SOM_CHECK_PROOFS=1 cargo test -p som_corpus # with `--check-proofs`: what the prover showed is checked as it runs
```

A `// run: tests` line builds the case as `som test` does: it runs its `@test` functions, not `main`.

A `// fixes: none` line checks that nothing the compiler tells of it, warning or hint, comes
with a fix: what's written is needed as it is, on every system, though checking here sees only
the branches of its `@if`s for this one.

Adding a test means adding a file; no Rust needed.
