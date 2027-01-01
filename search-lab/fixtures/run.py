"""Extract private UTF-8 workloads and measure reader ingestion, without timing file exports."""
import argparse
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("algorithm", type=Path)
parser.add_argument("csapp", type=Path)
parser.add_argument("djvu", type=Path)
parser.add_argument("output", type=Path)
parser.add_argument("--trials", type=int, default=31)
args = parser.parse_args()
if args.trials < 1:
    parser.error("expected a positive trial count")
os.umask(0o077)
args.output.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory(dir=args.output) as temp:
    work = Path(temp)
    html = work / 'fixture.html'
    html.write_text('<html><head><title>Library</title></head><body><h1>Reading</h1>'
                    + ''.join(f'<p>Chapter {i}. The reader checks a café, é, 🌍, '
                              'İstanbul, punctuation a.b, a*b and overlapping aaaa.</p>'
                              for i in range(100))
                    + '<pre>def double(n):\n    return n * 2</pre></body></html>',
                    encoding='utf-8')
    sources = dict(html=html, epub=Path("tests/testdata/test_book_7_chapters.epub"),
                   djvu=args.djvu, algorithm=args.algorithm, csapp=args.csapp)
    timings = {name: [] for name in sources}
    for n in range(args.trials):
        order = list(sources)
        order = order[n % len(order):] + order[:n % len(order)]
        cmd = [here / 'extract']
        for name in order:
            cmd.extend([sources[name], work / f"{name}.txt"])
        result = subprocess.run(cmd, check=True, stdout=subprocess.PIPE, text=True)
        for row in result.stdout.splitlines():
            name, count, extract, index = row.split()
            timings[name].append((int(extract) / 1e6, int(index) / 1e3))
            if n == 0:
                target = args.output / f'{name}.txt'
                with target.open('xb') as output:
                    output.write((work / target.name).read_bytes())
                print(name, count, 'lines', flush=True)
    print('format extraction_ms_median p95 index_us_median p95')
    for name, times in timings.items():
        print(name, *(round(v, 3) for series in zip(*times)
                       for v in [statistics.median(series), sorted(series)[math.ceil(len(series) * .95) - 1]]))
