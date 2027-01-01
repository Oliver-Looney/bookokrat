#!/bin/sh
# Usage: sh bench.sh candidate cutoff [directory of extracted text files]
set -eu
candidate=$1
cutoff=$2
shift 2
dir=$(cd "$(dirname "$0")" && pwd)
export CARGO_TARGET_DIR="$dir/target"
export SOURCES="$CARGO_TARGET_DIR/modules"
mkdir -p "$SOURCES"

extract() {
    if [ -f "$1/src/$2.rs" ]; then
        cat "$1/src/$2.rs"
    else
        git show "$1:src/$2.rs"
    fi
}
extract 8a9923f search > "$SOURCES/base.rs"
extract 9ac9920 search > "$SOURCES/perf.rs"
extract "$candidate" search > "$SOURCES/memchr_search.rs"
extract 8a9923f search_engine > "$SOURCES/mainline.rs"
extract "$cutoff" search_engine > "$SOURCES/cutoff.rs"
extract 9aa266c search_engine > "$SOURCES/control.rs"
extract "$candidate" search_engine > "$SOURCES/finder.rs"

cargo build --manifest-path "$dir/Cargo.toml" --release --locked
cp "$CARGO_TARGET_DIR/release/local" "$CARGO_TARGET_DIR/time"
cargo build --manifest-path "$dir/Cargo.toml" --release --locked --features count --bin local
cp "$CARGO_TARGET_DIR/release/local" "$CARGO_TARGET_DIR/count"
python3 "$dir/run.py"
if [ "$#" -gt 0 ]; then
    python3 "$dir/run.py" "$1"
    set -- "$1"/*.txt
fi
"$CARGO_TARGET_DIR/release/global" "$@"
