#!/bin/sh
set -eu
dir=$(dirname "$0")
mkdir -p "$dir/target/source"
export SOURCES="$(cd "$dir/target/source" && pwd)"
git show "${BASE:-8a9923f}:src/search.rs" > "$SOURCES/base.rs"
git show "${PERF:-9ac9920}:src/search.rs" > "$SOURCES/perf.rs"
for name in memchr regex; do
    if test -n "${LAB:-}"; then
        cp "$LAB/$name/src/search.rs" "$SOURCES/${name}_search.rs"
    else
        git show "origin/experiment/search-$name:src/search.rs" > "$SOURCES/${name}_search.rs"
    fi
done
export CARGO_TARGET_DIR="$dir/target"
for mode in time count; do
    features=""
    if test "$mode" = count; then features="--features count"; fi
    cargo build --locked --release --manifest-path "$dir/Cargo.toml" $features
    cp "$dir/target/release/local-probe" "$dir/target/$mode"
done
