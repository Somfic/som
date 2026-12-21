# The som compiler's commands, run from this checkout as `cargo som` runs them, without Cargo's status lines, in the folder `just` is run in:
# `just run example/chip8`, `just check std`, `just test packages/dessert`. `just` alone lists them.

set quiet
set positional-arguments

default:
    just --list

# Compile a program and run it.
[no-cd]
run *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- run "$@"

# Run a program's `@test` functions.
[no-cd]
test *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- test "$@"

# Compile a program to an executable.
[no-cd]
build *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- build "$@"

# Check a program for errors without compiling it.
[no-cd]
check *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- check "$@"

# Lay out .som files the one way, in place.
[no-cd]
format *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- format "$@"

# Print, save or compare the public API of a package.
[no-cd]
api *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- api "$@"

# Print what a package's `@package.som` says, or fetch its packages anew.
[no-cd]
package *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- package "$@"

# Versions and changelogs from what changed in a package's API.
[no-cd]
release *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- release "$@"

# The language server.
[no-cd]
lsp *args:
    cargo run -q --manifest-path {{justfile_directory()}}/Cargo.toml --bin som -- lsp "$@"

# The corpus: all of it, or one category as `just corpus visibility::`.
corpus *filter:
    cargo test -p som_corpus -- "$@"
