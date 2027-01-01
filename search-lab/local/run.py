"""Interleave fresh processes, checking all score and range digests against main."""
import csv
import math
from pathlib import Path
import random
import statistics
import subprocess
import sys

BIN = Path(__file__).resolve().parent / "target"
variants = ["base", "perf", "memchr", "regex"]
scenarios = {
    "common": ("short", "example"),
    "absent": ("short", "absent"),
    "overlap": ("dense", "aa"),
    "unicode": ("unicode", "é"),
    "typing": ("short", "e", "ex", "exa", "exam", "examp", "exampl", "example"),
}
if len(sys.argv) > 1:
    directory = Path(sys.argv[1])
    scenarios = {}
    for name, query in [("algorithm", "the"), ("csapp", "the"), ("epub", "chapter"),
                        ("html", "return"), ("djvu", "double")]:
        source = directory / (name + ".txt")
        assert source.stat().st_size > 0
        scenarios[name] = (source, query)
        if name in ("algorithm", "csapp"):
            scenarios[name + "_rare"] = (source, "copyright")
            scenarios[name + "_absent"] = (source, "qxznotfound31")

writer = csv.writer(sys.stdout)
writer.writerow(["case", "variant", "call", "median_us", "p95_us",
                 "median_cpu_us", "median_peak_MiB", "alloc_calls", "requested_bytes"])
rng = random.Random(42)
for case, args in scenarios.items():
    samples = {(name, i): [] for name in variants for i in range(2)}
    expected = None
    for trial in range(32):
        order = variants.copy()
        rng.shuffle(order)
        for name in order:
            child = BIN / ("count" if trial == 31 else "time")
            lines = subprocess.check_output([child, name, *args], text=True).splitlines()
            assert len(lines) == 2
            for i, row in enumerate(lines):
                ns, cpu, rss, calls, size, digest = map(int, row.split())
                if expected is None:
                    expected = digest
                assert digest == expected, (case, name, i)
                samples[name, i].append((ns / 1000, cpu, rss / 2**20, calls, size))
    for (name, i), records in samples.items():
        latency, cpu, rss, _, _ = zip(*records[:-1])
        writer.writerow([case, name, ("first", "warm")[i], statistics.median(latency),
                         sorted(latency)[math.ceil(.95 * len(latency)) - 1],
                         statistics.median(cpu), round(statistics.median(rss), 2),
                         *records[-1][-2:]])
    sys.stdout.flush()
