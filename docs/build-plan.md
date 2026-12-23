# What a build runs, shown first

*Status (2026-12-23): there, in `crates/driver/src/plan.rs` (what's run, and what was trusted) and
`crates/tools/cli/src/plan.rs` (how it's shown and asked).*

A package can bring C code, patches, flags for the C compiler and commands of its own (`make`,
`sh generate.sh`), and building a program runs them. Whoever builds it sees them first, and nothing
runs until they've said yes.

## The commands

| Command | What it does |
|---|---|
| `som build` | Builds, if everything it would run is trusted. If not, shows the plan and asks; where nobody can answer, it runs nothing and exits with 1 |
| `som build --trust` | Trusts the plan, and builds |
| `som build --plan` | Shows the whole plan, what's trusted too, and never builds |

- `som run`, `som test` and `som check` do the same and take the same options: a program is checked against the C
  libraries of its packages, so they're made first.
- The editor runs nothing of a package's, so it never asks.
- A program that uses only som has nothing to show: `som build` just builds it.
- **Whether somebody can answer:** som's input and what it prints both go to a terminal, and `CI` isn't set, as it is on
  GitHub's runners, GitLab's and most others. A script or an agent gets the plan and exit code 1.
- **CI says `--trust`**, as what it builds was looked at before it was merged. It isn't taken for a yes that nobody is
  there: a new commit of a package would run unseen, on a machine that may hold secrets.

## The plan

Only what isn't trusted yet is written out; the rest is one line. In the order it would run:

```
This runs code of 2 packages you haven't said you trust.

  image  github.com/som-language/image at 29f92f0a, used by wgpu
    compiles  stb of github.com/nothings/stb at 013ac3be: the package's stb.c
              1 file with zig cc -c -O2 -fPIC -ffunction-sections -fdata-sections -w -Irepo0/. -Ipackage package/stb.c

  protos  github.com/owner/protos at 9c1e2f70, used by app
    patches   github.com/owner/proto-c at 77ab01c2 with fix-endian.patch, which is 5e1c309d
              /home/me/.cache/som/git/github.com/owner/protos/9c1e2f70/fix-endian.patch
    compiles  protos of github.com/owner/proto-c at 77ab01c2: gen/*.c
              14 files, each with zig cc -c -O2 … -std=c11 -fplugin=./x.so repo0/gen/a.c
    flags     of protos: -std=c11 -fplugin=./x.so
              ! -fplugin=./x.so isn't a flag known to be harmless: some have the C compiler run or read other files
    runs      sh generate.sh at 9c1e2f70
              reads /home/me/.cache/som/git/github.com/owner/protos/9c1e2f70/generate.sh

  1 package more is as you trusted before.

Trust this and go on? [y/N]
```

- **Each package** has its name, repository, commit, and what in the program uses it: a command nobody
  expected can be followed to whoever brought it in.
- **`runs`** is a `build` command as it would be typed, the folder it runs in if that isn't the package's, and each of its
  arguments that is a file of the package, with where that file is. `make` says little by itself, so
  its `Makefile` is named.
- **`patches`** names the files, which are there to read.
- **`compiles`** is what of which repository, how many files that is, and the command for one of them: they differ only
  by the file. `flags`, `defines` and `includes` are what the package says of how.
- **`!`** marks what deserves a second look: a flag that isn't known to be harmless, or a path out of the package.
- What a package says is shown on one line with nothing in it a terminal acts on, so it can't hide a part of the plan.

## What fetching does

The plan needs every package's `@package.som`, so packages and the C code they name are fetched before it's
shown. Fetching runs none of their code: git copies files. An `@package.som` is worked out by som while
compiling, which can't start a program.

## What's remembered

What's trusted is kept on this computer, never in the program's repository: one that could say its own
commands are to be trusted would defeat it. It's a file for each package in `~/.som/trusted/` (`$SOM_TRUSTED`), named after
its repository, with what the plan said of it, so that a change to it can be shown. So:

- A package trusted for one program is trusted for the others, and two programs can use it at two commits.
- **A package with `build` commands** is asked about again at each new commit, as the files those run may have changed.
- **A package that only compiles C** is asked about again when how it's compiled changes (its flags, its
  repositories or their commits, its patches and what's in them), not at each commit: compiling C runs none of it.
- **For another system** (`--target web`) no `build` is run, so it's neither shown nor asked about.
- **A `local` package, and the program itself,** are asked about when their commands or flags change, not
  when their files do: they're being worked on.
- When something trusted has changed, the plan shows the change, the old line and the new.

## Flags

A package's `flags` go to the C compiler, and a few make it run or read what it shouldn't: `-fplugin=`,
`-B` and `-wrapper` have it run other programs, `@file` reads more flags from a file, `-I/…` and
`-include` can name any file of the computer. A list of the bad ones would always miss one, so it's the
other way round: `-std=`, `-O`, `-W…`, `-m…`, `-D`, `-fno-…`, `-ffp-contract=` and `-fvisibility=` are known to be harmless,
but not with a comma in them, which passes a part on to another tool, as `-mllvm` does. Any other is marked `!`.

## What it doesn't do

It isn't a sandbox. A command that's trusted can do whatever its user can, and so can the program once it runs,
with every package in it. The plan says what runs to build it, no more.
