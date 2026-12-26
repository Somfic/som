# Package registry

*Status (2026-12-23): `@package.som`, `@package.lock` and versions worked out from the API are there,
and so is the registry, [som-language/registry](https://github.com/som-language/registry), which a program
names packages from by `package("wgpu", "0.1")`. "Still to do" under Hosting says what isn't.*

Every package on the registry follows semver, and not because its author promises to:
the version is computed from the package's API, and the registry checks it. Hosting is
git repos and CI, no server of our own.

## `@package.som`

A package says what it is in `@package.som`, at its root: som, worked out while compiling.
The file is like the inside of a block: items and statements, then the `Package` it ends in.

```som
fn mine(name: string, at: string) -> Dependency = git("github.com/som-language/" + name, at)

let base = [local("../anim"), mine("json", "v1")]

Package {
    name: "tria"
    about: "A third-person game: walking, ragdolls, cloth and a real-time renderer"
    license: "MIT"
    uses: base
}
```

- **`som::package` is there without a `use`**: `Package`, `Dependency`, `local`, `git`, `Command` and `run`
  (`std/package/package.som`). Fields left out take their defaults.
- **It can only use the standard library.** It's read before the packages it names are
  found.
- **It isn't part of the program.** A program's folder is loaded without it, and nothing can
  `use` it. Its loose statements are the body of a function of its own, `@package`, not the
  program's `main`.
- **How it's read:** the file is checked after the standard library alone, then
  `@package().written` is run while compiling, and the driver reads that text back
  (`crates/driver/src/package.rs`).

### What it uses

The packages in `uses` are what `use name` finds, in the program and in each library with a
`@package.som` of its own (`crates/driver/src/package.rs`, declared where the loader declares
a unit's libraries):

- **`package("wgpu", "0.1")`** is the registry's `wgpu`, at 0.1.0 or a later version that breaks nothing
  (0.1.x; from 1.0 on, 1.x). "Resolving dependencies" below says which.
- **`local("../anim")`** is the folder, relative to the `@package.som`.
- **`git("github.com/som-language/json", "main")`** is the commit `@package.lock` says.
  The url is `host/owner/repo`, then the folder in it if the repository holds several
  packages. `at` is a tag or branch, or a commit written whole (40 characters).
- **`@package.local`** has a git package come from a folder of this computer instead, to change it
  and a program that uses it together, without pushing it or touching any `@package.som`. It's a
  line for each repository, the folder relative to the file, and `#` before a comment:

  ```
  github.com/som-language/wgpu ../wgpu
  ```

  It's the program's, or that of the nearest folder above it, so one goes for every program
  below. Every package of the program that uses the repository gets the folder, whichever tag or
  branch each says. The lock keeps the commit, for when the line is gone. It's about one
  computer: keep it out of git.
- **A package's name** is the one its own `@package.som` gives, or else its folder's.
- It's the only way a package is found: a `use` of one `@package.som` doesn't name is "module not found". A package checked on its own (`som check anim`) names itself as its users do (`use anim::dbpf`).

### What has to be installed: `system`

A C library that can't be compiled with the package, as `wgpu-native`, which is written in Rust, or isn't worth it, as
SDL, is installed on the computer. The package says which, and its files say `use` of it, as of any other:

```som
Package {
    name: "sdl"
    uses: [Dependency::System { name: "sdl3", header: "SDL3/SDL.h", library: "SDL3" }]
}
```

- **`name`:** what `use` calls it, `use sdl3`.
- **`header`:** the header that imports, `<name>.h` if it says nothing.
- **`library`:** what's linked, `SDL3` for `libSDL3`: `name` if it says nothing.
- **`brew`:** what Homebrew calls it, `wgpu-native`: `name` if it says nothing.

`system("raylib")` is short for one that's called the same everywhere.

- som finds it where the system has its libraries, and doesn't install it. Where it's missing, the error says how to:
  `brew install sdl3`.
- **`som package system`** prints every one a program needs, its packages' too, a line each:
  `brew install $(som package system)`. The packages' CI and the registry install what it says.
- **It has to be said:** in a package, `use extern "raylib"` is an error if `@package.som` doesn't have raylib, so
  that list is whole. A program with no `@package.som` can use any. `extern "c"` and a JavaScript file
  (`extern "sdl.js"`) are nothing to install.
- It's a version's, as all of `@package.som` is: one that needs another library says so itself.

### What it's built with: `Dependency::Extern`

C or C++ code that lives in someone else's repository is named, not copied in, and som compiles
it with the package:

```som
Package {
    name: "image"
    uses: [Dependency::Extern {
        url: "github.com/nothings/stb"
        at: "013ac3beddff3dbffafd5177e7972067cd2b5083"
        glue: ["stb.c"]
    }]
}
```

A file of the package says `use stb`, as it does for another package, and the library's functions are in
the namespace `stb::` (`use stb as s` renames it): the header is found in the package (`stb.h`, beside
`image.som`, which includes the repository's own), and the library is what compiling made.

- **`url`, `at`:** a repository, as `git` says it, at a tag, branch or commit; the folder in it
  if only that is wanted, `github.com/amerkoleci/joltc/src`. It's fetched like a `git` package:
  at the commit `@package.lock` says, once, into the cache.
- **`name`:** what `use` calls it, `use jolt`: the repository's name if it says nothing. Several
  that say the same are one library, which is how one is made of more than one repository.
- **`header`:** the header `use <name>` imports, as `from` says it, `SDL3/SDL.h`: `<name>.h`, found
  anywhere in the library's folder, if it says nothing.
- **`sources`, `skip`:** globs from the repository's folder, `src/*.c`, `**/*.cpp`: what's
  compiled, and of that what isn't. (A library with only `glue`, like stb, has none.)
- **`glue`:** C or C++ of the package itself, beside its `.som` files, compiled with
  the library: what makes it usable from som, `extern "C"` for C++. The package folder is on the
  include path for it.
- **`include`:** where `#include` looks in the repository, from its folder: `["."]`, the folder itself, if
  it says nothing, and nowhere in it with `[]`.
- **`headers`:** directories of the repository whose headers are the library's own: `use extern`
  imports the constants and types of what they declare, as it does of the package's own headers (the
  glue's, which always are) and of those in a folder named like the library (`cui/cui.h`). For a
  header of the repository in no such folder, joltc's `include/joltc.h`.
- **`defines`, `flags`:** `-D` for each, and more flags for the compiler: `-std=c++17`. What
  `@package.som` shares between entries is a function returning the list, since a list moves
  when it's used.
- **`patches`:** unified diffs (`git diff` writes them), relative to the `@package.som`, for what
  the package changes of the code: kept as files, not as a copy of the code. They're applied to a copy of
  the checkout, made once in the cache (`patched/`) for these patches as they are, as what's
  fetched is shared and never changed. One that doesn't apply says which.
- **C or C++** is by the file's extension, `.c` or `.cpp`/`.cc`/`.cxx`, with the compiler som
  links with (`zig c++` for `zig cc`), so they agree on the runtime; C++ is linked with it. som
  sees C: a C++ library gets its `extern "C"` header from the glue.
- **When:** the links are made wherever the package is read, so `som check` and the editor
  import its headers (fetching runs no code, so it isn't asked about); compiling is `som build`,
  `som run`, `som test` and `som check`'s, before anything is checked. Each file is compiled again only if it
  or a file it read changed, or how. Each library is a line of the build's progress, `extern`, with its `clone`, `patch` and `build` beside it.
  Nothing is compiled for another system yet.
- **Where it is:** a folder like `libs/<name>` in the package's `.build/extern/<name>/`: the library,
  and links to the package and the fetched repositories, which is what a `use extern` finds
  (`crates/driver/src/extern_code.rs`).
- **What's wrong is an error where it's written**, in `som check`/`som build` and in the editor while
  the `@package.som` is open, with the value underlined: a repository that isn't `host/owner/repo`,
  one that isn't there or needs a login, a tag or branch it hasn't (with the close one, `did you mean
  `master`?`), a glue file or patch the package lacks, and, once it's fetched, a `sources` pattern that
  matches nothing or an `include` or `headers` folder it hasn't. The same is said of `git(…)` and `local(…)`.
  The editor asks a repository once in a few minutes (`git ls-remote`, which never prompts for a
  login), and a commit written whole is fetched once, so what's typed meanwhile costs nothing.
- **`som package update`** asks for its tag or branch again, as it does for a `git` package;
  `som package update stb` names it by its library's name.

### What it builds

What `uses` doesn't say how to make, a package says what builds, a program and its arguments, run from
the package's folder, before its C is compiled:

```som
Package {
    name: "protos"
    uses: [Dependency::Extern { url: "github.com/owner/protos", at: "v2", sources: ["gen/*.c"] }]
    build: [run("sh", ["generate.sh"])]
}
```

- **`run(program, args)`** is a `Command` (`std/package/package.som`); its `folder` is where it's
  run, relative to the `@package.som`, the package's own by default. `make` isn't special: cmake or a
  script is written the same way, and what to build for which system is for `@if`.
- **When:** `som build`, `som run`, `som test` and `som check` run the `build` of the program's `@package.som`
  and of each package it uses, a package's after those of the ones it uses, before anything is
  checked: the checks read the libraries. The editor runs nothing, and says
  how to build when a library isn't there. It's one `extern` step of the build's progress, and
  only there if something runs.
- **Left to the program it runs:** som doesn't know what's up to date. `make` does, and a build
  that has nothing to do is quick.
- **Another system:** nothing is run for `--platform` of another: the libraries here aren't its.
- **None of it is run until it's trusted**, nor is C code compiled: `som build` shows what it would run and asks, and
  `som build --trust` says yes beforehand, for a script or CI. It's asked about again only when it changes
  (`docs/build-plan.md`).
- **C files it makes** needn't be there before: a `sources` pattern or `glue` file that isn't there is an error once
  `build` ran.
- **A failure** shows what the program printed.

### `@package.lock`

Next to the program's `@package.som`, written for it: a line for each repository and tag or
branch, with the commit it's at.

```
# the commit each git package is fetched at: `som package update` fetches them anew
github.com/som-language/json main 0123456789abcdef0123456789abcdef01234567
```

- One for the program covers every package it uses, its packages' packages too: a library's
  own lock isn't read.
- A package of the registry has its name after the commit, and its version's tag as what it's at:
  `github.com/som-language/wgpu v0.1.0 2b920d09… wgpu`. There's one version of each.
- A tag or branch it doesn't name yet is asked of the repository (`git ls-remote`) and
  added. One it names is used without asking, so a program builds the same each time and
  without the network once fetched. A whole commit needs no line.
- Each commit is fetched once, alone (`git fetch --depth 1`, the whole history if the host
  won't give one commit), into `~/.cache/som/git/<host>/<owner>/<repo>/<commit>`
  (`$SOM_CACHE/git`), and used from there after.
- `som package update` asks again for every tag and branch, prints which moved, and leaves
  out those nothing uses any more; `som package update json` asks only for `json`'s. If one
  can't be fetched, the lock stays as it was.
- `som package` prints each git package's commit, and whether it's been fetched yet.
- One left out of `@package.som` for a moment isn't forgotten, and comes back at the commit it was.
  A locked version of a registry's package gives way only when everything that uses the package asks for
  versions it doesn't do for: with 0.2.0 locked, `package("sdl", "0.3")` is 0.3.0, unless something else in the program still
  asks for 0.2, which is an error.

The packages are in the GitHub organization [som-language](https://github.com/som-language), a repository each, which the examples name by `package(…)`.

Still to do: the target as an input (`@if WEB`).

## Versions are computed, not chosen

A package doesn't say its version: it has no number to raise and no tags to make. Each commit on its `main`
that passes its CI and changes its code becomes a version, and the registry works out which, by
comparing the public API (`som api`) with the last version's (`som release bump`). Both are read by the
same som, so one that writes APIs otherwise changes nothing.

- **patch**: the API is identical.
- **minor**: the old API is contained in the new one; only additions.
- **major**: anything else.

A version number is then a fact about the API: a patch means the API is identical.

Every package starts at 0.1.0. Before 1.0 a breaking change is the next 0.x and anything else a
patch, so `0.3.1` can always take the place of `0.3.0`. 1.0.0 is the one version an author
chooses: the package is ready for its API to be counted on.

How an author says so is still to be decided: a line in the `@package.som` is likely.

### What `som api` must show

Anything a dependent can observe is part of the API, the inferred included, or a change
to it slips through as a patch:

- **Inferred error sets.** A new error breaks a caller matching every error: major.
- **Contracts.** A stronger `@require`, or a weaker `@contract` or `@effect`, is major; the
  other way round is minor. No other registry can check behaviour this far. As compared
  now: a `@require` taken away or a `@contract` added, nothing else changed, is minor; any
  other change to them is major.
- **Derives.** Dropping `@Copy` or `@Eq` is major.
- **Field defaults.** `about: string = ""`. A default added is minor; one changed or
  taken away is major, since a literal that leaves the field out changes or stops compiling.
  `.. = …` says the private fields all have defaults, so a literal can make one.
- **Enum variants.** A new one breaks exhaustive matches: major. An enum marked open to
  new variants (something like `@nonexhaustive`) is not for now.
- **Trait methods.** A new one without a default is major. So is a `pub fn` in a trait
  losing its `pub`: `x.next()` then has to be `Iterator::next(&x)`.
- **Blanket impls.** A new one upstream can collide with an impl downstream (orphan rule):
  major.
- **Constants' values.** A dependent can use one while compiling, in a type (`[u8; MAX]`)
  or an `@if`, so `som api` shows it: `const MAX: usize = 64`, a long one by its
  fingerprint.
- Whether a function can run while compiling needn't be shown: any can. Size and layout
  aren't shown either: only `size_of` sees them, and counting every private field as a
  break would make nearly every change major.

The dump reads as the source does: `impl Box<T> where T is Copy { fn get(&self) -> T }`,
`prop len: usize`, a trait's `fn area(&self) -> i32`, one line an item, so a diff of two is
a diff of lines.

### Additions must not break

"Minor is additions only" holds only if adding something can never break a dependent.
Rust accepts some breakage here, from glob imports and method ambiguity. som rules it out
in the language:

- **No glob imports.** A name is used by name, so a new one upstream can't shadow one.
- **A type's own method wins** over a trait's of the same name (decided 2026-12-13):
  implementing a trait, or a trait gaining a method, never makes `p.name()` ambiguous. The
  trait's is called through it, `Named::name(&p)`, and code generic over the trait gets the
  trait's. Two traits' methods of one name stay ambiguous, as in Rust; the error names the
  traits to call through. A trait gaining a method is a major change anyway.

### What still slips through

A behaviour change behind an unchanged API. Contracts catch part of it. The registry can
also run the previous release's tests against the new code and, if they fail, suggest a
major bump: a hint, not a proof.

## Hosting: git repos all the way down

Close to Julia's General registry, with ideas from Go modules.

A package's name is flat (`wgpu`, not `som-language/wgpu`), as `use wgpu` is, and is the first's
to publish it.

1. **Packages live in their authors' own git repos.** A version is a commit there, never a tag, which
   could be moved or deleted.
2. **The index is one git repo**, one append-only file per package, `packages/<name>`: its repository, then
   a line for each version with its commit. Its history is an audit log of every publish.
3. **A package is added once**, by a pull request with a file that has no versions. The registry's
   workflow then makes them: `update.som` finds the commits, `version.sh` builds the package as it is and as it was
   and compares their APIs, in a job that can only read, and another job adds the line, and what changed as
   `changes/<name>/<version>.md`. A package's CI starts it for the commit it passed, with the organization's
   `REGISTRY_TOKEN`; without that, the commit is found on the quarter of an hour. A version whose som code no
   longer checks with today's som is followed by a breaking one, as no program of today uses it.
4. **som reads it with git** (`crates/driver/src/registry.rs`), fetched into `~/.cache/som/registry`, and only when
   what's there hasn't a version that will do. `$SOM_REGISTRY` is another registry, a url or a folder.

A release on GitHub is only for people to read: the packages' shared CI (`som-language/.github`) makes one
for each version the registry has, with what changed.

Still to do:

- **Mirrors**, so a deleted repo breaks nothing: the commit pushed to a repo the registry owns, or a store of
  tarballs keyed by tree hash. Clients fetch from the mirror and fall back to the author's repo.
- **Yanking**: a version no longer picked for new programs, never deleted.
- **The API's hash and the dependencies** in a version's line. The hash can double as the interface key for
  separate compilation; the dependencies would save fetching a version only to find a newer one is needed.
- **Precompiled `.sompkg`s** per version and target.

### Resolving dependencies

A program has one version of each package: the lowest that will do for everything in it that uses the package
(minimal version selection, Go's). It's deterministic, needs no solver, and as versions are only ever added
it's the same with an old copy of the registry as with a new one. A package found late can ask for a newer
version of one found before; the packages are then found again with that (`settle` in
`crates/driver/src/package.rs`), and as versions only go up, that ends.

`som package update` goes to the newest version that breaks nothing, of the packages that are only used by others too
(`update` in `crates/driver/src/package.rs`). Two that can't take each other's place, 0.1 and 0.2, are an error.

## It doesn't rebuild the world

A publish costs about two front-end runs of one package; the packages depending on it
are not touched.

- **Only the front end.** `som api` needs parsing, name resolution and type checking; no
  code generation, no C compiler.
- **Dependencies come in as stored interfaces.** CI checks the package against the
  interfaces its dependencies already have in the index, taking the lowest version each
  constraint allows so the result doesn't depend on the day.
- **A release never re-checks its dependents.** If B goes from 1.3 to 1.4, the registry
  has shown its API only grew; everything that used 1.3 still checks.

For that last one, **an API names other packages' items, never copies them in**: if A
gives out `B::Foo`, A's API says "`Foo` from `b` ^1", not Foo's fields. The same for an
error set holding B's errors: it says `B::Error`. Otherwise a minor release of B changes
A's API without A publishing anything, and every release has to re-check everything
downstream. This rule fixes the format of `som api`: decide it before anything else.

Rough load: 1000 packages releasing weekly is about 150 publishes a day, each a clone
and a few seconds of front end. Free CI minutes cover it.

### What does grow

- **The index repo.** A big git index gets slow to clone (crates.io moved away from
  it). Git stays the source of truth; clients fetch single index files over plain HTTP,
  only for the packages they resolve.
- **Publishes at the same time.** One file per package means they rarely conflict; a
  merge queue takes care of the rest. Two releases of one package: the second rebases
  and diffs again.
- **A new compiler changing the API format.** Each API is stored with its format
  version. On a package's next publish its previous version's API is computed again,
  once, with the new compiler; nothing is recomputed all at once.
- **The expensive checks**, `.sompkg`s for every target and running the previous
  release's tests, run after the merge, never in the way of a publish. A failure marks
  the version with a warning, or yanks it.

## Open questions

- How `som api` is written down and versioned: text to diff, or a structured format with
  its own diff?
- Whether a breaking change can be marked to prompt a migration (Elm shows the diff when
  the major bump is computed).
- Pre-releases: are they allowed, and is their bump checked too?
