"""Count LLVM-instrumented added lines and branch outcomes in src/search.rs."""
from pathlib import Path
import re
import subprocess
import sys

diff = subprocess.check_output(
    ["git", "diff", "-U0", "8a9923f", "--", "src/search.rs"], text=True
)
added = set()
for match in re.finditer(r"^@@ .*?\+(\d+)(?:,(\d+))? @@", diff, re.M):
    start = int(match[1])
    added.update(range(start, start + int(match[2] or 1)))
active = False
for kind in ["DA", "BRDA"]:
    covered = {}
    for line in Path(sys.argv[1]).read_text().splitlines():
        if line.startswith("SF:"):
            active = Path(line[3:]).resolve() == Path("src/search.rs").resolve()
        if active and line.startswith(kind + ":"):
            parts = line.split(":")[1].split(",")
            if int(parts[0]) in added:
                key = tuple(parts[:-1])
                covered[key] = covered.get(key, 0) + int(parts[-1].replace("-", "0"))
    print(kind, sum(bool(value) for value in covered.values()), "/", len(covered),
          "misses", [k for k, v in covered.items() if not v])
    assert covered, "No records for this worktree"
