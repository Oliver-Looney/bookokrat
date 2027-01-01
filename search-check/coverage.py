"""Summarize LLVM line and branch records in the two search diffs."""
from pathlib import Path
import re
import subprocess
import sys

for path in [Path("src/search.rs"), Path("src/search_engine.rs")]:
    diff = subprocess.check_output(["git", "diff", "-U0", "8a9923f", "--", path], text=True)
    added = set()
    for match in re.finditer(r"^@@ .*?\+(\d+)(?:,(\d+))? @@", diff, re.M):
        start = int(match[1])
        added.update(range(start, start + int(match[2] or 1)))
    tests = path.read_text().split("#[cfg(test)]")[0].count("\n") + 1
    records = {"DA": {}, "BRDA": {}}
    for report in sys.argv[1:]:
        active = False
        for line in Path(report).read_text().splitlines():
            if line.startswith("SF:"):
                active = Path(line[3:]).resolve() == path.resolve()
            kind, _, data = line.partition(":")
            if active and kind in records:
                fields = data.split(",")
                if int(fields[0]) in added:
                    key = tuple(fields[:-1])
                    counts = records[kind]
                    counts[key] = counts.get(key, 0) + int(fields[-1].replace("-", "0"))
    for kind, counts in records.items():
        assert counts, f"No records for {path} {kind}"
        for scope, entries in [("all", counts), ("production", {k:v for k,v in counts.items() if int(k[0]) < tests})]:
            missed = [key for key, hits in entries.items() if not hits]
            print(path, scope, kind, len(entries) - len(missed), "/", len(entries), "missed", missed)
