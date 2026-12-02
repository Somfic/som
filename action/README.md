# som release

A GitHub Action that releases a som program or library. It works out the next version and the
changelog from what the code lets others use (`som release`), saves that, and tags and
publishes a GitHub release.

```yaml
name: release
on:
  push:
    branches: [main, dev]

permissions:
  contents: write

jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0 # the tags and the other branch have to be there
      - uses: Somfic/som/action@main
        with:
          path: src
          prerelease-branch: dev
```

- A push to `main` releases `vX.Y.Z`. It's tagged, and the API it was is saved as a git note on
  that commit (`refs/notes/som-api`), so the next release is compared with this one. It isn't
  committed: no pull request can change what's compared with, and a clone doesn't fetch it.
- A push to `dev` releases `vX.Y.Z-alpha.N`, a prerelease of the version `main` would release
  next, compared with what `main`'s last release saved. It saves nothing.
- Nothing changed since the last release is no release. Other branches and pull requests release
  nothing.
- The first release is `0.1.0`.

## Inputs

| Input | Default | |
|---|---|---|
| `path` | `.` | The program or library: a `.som` file, or a directory of them |
| `stable-branch` | `main` | Pushes to it release stable versions |
| `prerelease-branch` | | Pushes to it release prereleases. Empty releases none |
| `prerelease-label` | `alpha` | `alpha` in `1.2.0-alpha.3` |
| `changelog-file` | | Added to on stable releases, and committed to `main`. Empty keeps none |
| `create-release` | `true` | Publish a GitHub release. `false` leaves that to you; stable releases are tagged anyway |
| `draft` | `false` | Make the release a draft to look over and publish yourself. It's tagged right away |
| `token` | `github.token` | Pushes the tag, the saved API and any changelog, publishes the release |
| `som-path` | | The som to use. Needed while there are no binaries to install |
| `som-version` | `latest` | A tag of the `Somfic/som` release to install, when it has binaries |

Releases of `Somfic/som` don't have binaries attached at the moment, so there's nothing for the
action to install: build som in an earlier step and give `som-path` (this repository's own workflow
does it with `cargo build`). For example:

```yaml
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo install --git https://github.com/Somfic/som som-cli --locked
      - uses: Somfic/som/action@main
        with:
          path: src
          som-path: som
```

If releases get binaries (Linux x64, macOS arm64, Windows x64, named
`som-<version>-<target>.tar.gz` or `.zip`), leaving `som-path` empty installs the latest one, or
the tag in `som-version`.

## Outputs

`released` (`true` or `false`), `version`, `tag`, `prerelease`, `changelog` (markdown) and
`ref` (the commit it's of).

To attach files to the release, set `create-release: false` and publish it yourself from the
outputs, after building at `ref`.

## Things to know

- A stable release's tag and saved API are pushed together, or neither is. Cancelling it after
  that and before the GitHub release is published leaves the tag: publish one from it yourself.
- With a changelog kept, it's committed to the stable branch, saying `[skip ci]`. If the branch
  is protected, that push is refused unless the token may bypass the protection.
- Releases from before the API was saved as a note saved it as `api.txt` in `path`: for one of
  those, that file at its tag is what's compared with.
- Pushes made with `github.token` don't start other workflows.
- The publishing uses the `gh` command, which GitHub's own runners have.
- A program that imports C headers (`extern "lib" from "lib.h"`) needs clang on the runner, which
  `som` reads them with: set `SOM_CC=clang`, as `gcc` can't. Nothing else here needs it.
