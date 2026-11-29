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

- A push to `main` releases `vX.Y.Z`. The changelog (`CHANGELOG.md`) and the saved API
  (`api.txt` in `path`) are committed to the branch, so the next release is compared with this
  one.
- A push to `dev` releases `vX.Y.Z-alpha.N`, a prerelease of the version `main` would release
  next, compared with what `main` saved. It saves nothing and makes no commit, so merging `dev`
  into `main` has nothing to conflict on.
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
| `changelog-file` | `CHANGELOG.md` | Added to on stable releases. Empty keeps none |
| `create-release` | `true` | Tag and publish a GitHub release. `false` leaves that to you |
| `token` | `github.token` | Pushes the stable branch, publishes the release |
| `som-path` | | A som to use instead of installing one |
| `som-version` | `latest` | A tag of the `Somfic/som` release to install |

It installs som from the `Somfic/som` releases, which have Linux x64, macOS arm64 and Windows
x64 builds. On other runners, or to pin your own, build it and give `som-path`.

## Outputs

`released` (`true` or `false`), `version`, `tag`, `prerelease`, `changelog` (markdown) and
`ref` (the commit it's of).

To attach files to the release, set `create-release: false` and publish it yourself from the
outputs, after building at `ref`.

## Things to know

- If the stable branch is protected, the push of the release commit is refused unless the token
  may bypass the protection.
- Pushes made with `github.token` don't start other workflows, and the commit says `[skip ci]`.
- Cancelling a stable release part way can leave the API saved without a tag, and the next run
  then finds nothing to release. Don't cancel in-progress runs on the release branches.
- The publishing uses the `gh` command, which GitHub's own runners have.
- A program that imports C headers needs the C compiler it's built with on the runner too, as
  `som` compiles it to check it.
