#!/usr/bin/env bash
# Writes the version som is released as where cargo reads it, `som --version`'s: `set-version.sh 1.2.0`.
# In Cargo.lock too, so the tagged source builds with `--locked`. On main it stays 0.1.0.
set -euo pipefail
cd "$(dirname "$0")/.."
sed -i.bak "s/^version = \".*\"/version = \"$1\"/" crates/tools/cli/Cargo.toml
sed -i.bak "/^name = \"som-cli\"/{n;s/^version = \".*\"/version = \"$1\"/;}" Cargo.lock
rm crates/tools/cli/Cargo.toml.bak Cargo.lock.bak
