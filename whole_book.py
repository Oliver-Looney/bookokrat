"""Compare four whole-book engines using the original interleaved release driver."""
from pathlib import Path
import subprocess
import sys
import tempfile


def source(revision, path):
    return subprocess.check_output(["git", "show", f"{revision}:{path}"], text=True)


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    (root / "src").mkdir()
    for name in ["Cargo.toml", "Cargo.lock", "src/main.rs"]:
        text = source("4c99cfa", "search-lab/ripgrep/" + name)
        if name == "Cargo.toml":
            text = text.replace("[dependencies]", '[dependencies]\nmemchr = "=2.7.5"')
        if name == "src/main.rs":
            text = text.replace('"indexed", "grep"', '"str", "memchr"')
            text = text.replace('env!("OUT_DIR")', 'env!("CARGO_MANIFEST_DIR")')
        (root / name).write_text(text)
    engines = dict(mainline="8a9923f", cutoff="8e24533", control=sys.argv[1], grep=sys.argv[2])
    for name, revision in engines.items():
        path = Path(revision) / "src/search_engine.rs"
        engine = path.read_text() if path.exists() else source(revision, "src/search_engine.rs")
        (root / f"{name}.rs").write_text(engine.split("#[cfg(test)]")[0])
    cargo = ["cargo", "run", "--release", "--manifest-path", str(root / "Cargo.toml")]
    subprocess.run([*cargo, "--", *sys.argv[3:]], check=True)
