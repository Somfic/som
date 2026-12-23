#!/usr/bin/env bash
# Runs a part of the test programs `cargo test --no-run` built, each from its package's folder, as `cargo test`
# does: `run-tests.sh <list> corpus|tools|rest`. The list has a line for each: its package's folder, its name and
# where it is. What isn't in a part of its own is in `rest`, so a new test is run without being named here.
# There are no tests in doc comments, which only cargo could run.
set -uo pipefail

list=$1 part=$2

part_of() {
  case "$1:$2" in
    */tests:som_corpus) echo corpus ;;
    */tests:wgsl | */crates/tools/cli:*) echo tools ;;
    *) echo rest ;;
  esac
}

ran=0 failed=()
while IFS=$'\t' read -r folder name program <&3; do
  if [ "$(part_of "$folder" "$name")" != "$part" ]; then continue; fi
  ran=$((ran + 1))
  echo "== $name (${folder#"$PWD"/})"
  (cd "$folder" && "$program") || failed+=("$name (${folder#"$PWD"/})")
done 3< "$list"

if [ "$ran" = 0 ]; then
  echo "::error::there are no tests in $part"
  exit 1
fi
for name in "${failed[@]}"; do echo "::error::$name failed"; done
[ "${#failed[@]}" = 0 ]
