#!/bin/sh
# Compare real Bookokrat source files without adding test dependencies to the app.
set -eu
# Usage: sh parity.sh <candidate ref or checkout> [candidate global ref or checkout]
candidate_local=${1:?Pass a candidate Git ref or path to a checkout}
candidate_global=${2:-$candidate_local}
source_file() {
    if [ -f "$1/src/$2.rs" ]; then
        cat "$1/src/$2.rs"
    else
        git show "$1:src/$2.rs"
    fi
}
dir=$(dirname "$0")
temp=$(mktemp -d "$dir/parity.XXXXXXXX")
trap 'rm -rf "$temp"' EXIT
mkdir "$temp/src"
cat > "$temp/Cargo.toml" <<'TOML'
[package]
name = "search-parity"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
memchr = "=2.7.5"
log = "=0.4.29"
TOML
cp "$dir/parity.rs" "$temp/src/main.rs"
git show 8a9923f:src/search.rs > "$temp/src/local.rs"
git show 8a9923f:src/search_engine.rs > "$temp/src/global.rs"
source_file "$candidate_local" search > "$temp/src/new_local.rs"
source_file "$candidate_global" search_engine > "$temp/src/new_global.rs"
CARGO_TARGET_DIR="$temp/target" cargo run --release --manifest-path "$temp/Cargo.toml"
