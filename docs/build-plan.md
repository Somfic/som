# What a build runs, shown first

*Status (2026-12-23): decided, not written. What `som build` does today is in
`docs/package-registry.md`, "What it's built with" and "What it builds".*

A package can bring C code, patches, flags for the C compiler and commands of its own (`make`,
`sh generate.sh`), and building a program runs them. Whoever builds it sees them first, and nothing
runs until they've said yes.

## The commands

| Command | What it does |
|---|---|
| `som build` | Builds, if everything it would run has been accepted. If not, shows the plan, runs nothing and exits with 1 |
| `som build --accept` | Accepts the plan, and builds |
| `som build --plan` | Shows the whole plan, what's accepted too, and never builds |

- `som run` and `som test` build first, so they do the same and take the same options.
- `som check` and the editor run nothing of a package's, so they never ask.
- A program that uses only som has nothing to show: `som build` just builds it.
- Nothing is asked for at a prompt: a script or an agent gets the same answer as a person, the plan
  and exit code 1. CI says `--accept`, as what it builds was looked at before it was merged.
- `--accept` takes the place of `--allow-build`, which allows every package's commands at once
  without showing any.

## The plan

Only what isn't accepted yet is written out; the rest is one line. In the order it would run:

```
This build runs code of 2 packages you haven't accepted.

  image  github.com/som-language/image at 41d3f131, used by wgpu
    compiles  1 file of C, stb.c, with github.com/nothings/stb at 013ac3be
              zig cc -c -O2 -fPIC -ffunction-sections -fdata-sections -w -I… stb.c

  protos  github.com/owner/protos at 9c1e2f70, used by the program
    runs      sh generate.sh
              in the package's folder; reads ~/.cache/som/git/github.com/owner/protos/9c1e2f70…/generate.sh
    patches   github.com/owner/proto-c at 77ab01c2 with fix-endian.patch
    compiles  14 files of C, gen/*.c
              zig cc -c -O2 … -std=c11
    ! -fplugin=./x.so  makes the C compiler run code of the package

  1 more package is as you accepted it: physics

Nothing has been run. `som build --accept` accepts this and builds.
```

- **Each package** has its name, repository, commit, and what in the program uses it: a command nobody
  expected can be followed to whoever brought it in.
- **`runs`** is a `build` command as it would be typed, the folder it runs in, and each of its
  arguments that is a file of the package, with where that file is. `make` says little by itself, so
  its `Makefile` is named.
- **`patches`** names the files, which are there to read.
- **`compiles`** is how many files, and the command for one of them: they differ only by the file.
- **`!`** marks what deserves a second look: a flag that isn't known to be harmless.

## What fetching does

The plan needs every package's `@package.som`, so packages and the C code they name are fetched before it's
shown. Fetching runs none of their code: git copies files. An `@package.som` is worked out by som while
compiling, which can't start a program.

## What's remembered

What's accepted is kept on this computer, never in the program's repository: one that could say its own
commands are accepted would defeat it. It's a file for each package in `~/.som/accepted/`, named after its
repository, with the commit and what the plan said of it, whole, so that a change to it can be shown. So:

- A package accepted for one program is accepted for the others.
- **A package with `build` commands** is asked about again at each new commit, as the files those run may have changed.
- **A package that only compiles C** is asked about again when how it's compiled changes (its flags, its
  repositories or their commits, its patches), not at each commit: compiling C runs none of it.
- **A `local` package, and the program itself,** are asked about when their commands or flags change, not
  when their files do: they're being worked on.
- When something accepted has changed, the plan shows the change, the old line and the new.

## Flags

A package's `flags` go to the C compiler, and a few make it run or read what it shouldn't: `-fplugin=`,
`-B` and `-wrapper` have it run other programs, `@file` reads more flags from a file, `-I/…` and
`-include` can name any file of the computer. A list of the bad ones would always miss one, so it's the
other way round: `-std=`, `-O`, `-W…` (without a comma, which passes it on to another tool), `-m…` and `-D`
are known to be harmless, and any other is marked `!`.

## What it doesn't do

It isn't a sandbox. A command that's accepted can do whatever its user can, and so can the program once it runs,
with every package in it. The plan says what runs to build it, no more.

## Writing it

1. **The plan as data**, in `crates/driver/src/package.rs`: `build_packages` is split into working out the steps
   and running them, and the plan is the first half. `extern_code::compile_one` already writes out its
   command to know whether a file is up to date.
2. **`--plan`** prints it.
3. **`~/.som/accepted/`**, `--accept`, and `som build` stopping; `--allow-build` goes.
4. **CI says `--accept`** before 3 is released: `som-language/.github`'s `package.yaml`, the docs site, and tria's `justfile`.

A test for each: a package whose `build` makes a file, which isn't there after `som build` and is after
`--accept`; the same package at a new commit asks again; one that only compiles C doesn't.
