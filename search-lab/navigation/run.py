"""Interleave cold-process + warm-call runs over generated title and Calibre fixtures."""
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import math

HERE = Path(__file__).resolve().parent
EXE = HERE / 'target/release/navigation-probe'
TRIALS = 31


def fixture(root, n):
    (root / 'metadata.db').touch()
    (root / '.ignore').write_text('Author*\n')
    for i in range(n):
        author = '.Hidden' if i == 0 else f'Author {i % 100}'
        folder = root / author / f'Book {i:04d}'
        folder.mkdir(parents=True)
        # Pairs intentionally have duplicate display names to check stable order.
        (folder / 'metadata.opf').write_text(
            f'<metadata><title>Volume {i // 2:04d}</title><creator>Author</creator></metadata>'
        )
        (folder / ('book.' + ['epub', 'PDF', 'djvu', 'djv'][i % 4])).touch()
        (folder / 'cover.jpg').touch()
        (folder / 'index.html').touch()
    (root / 'extra').mkdir()
    (root / 'extra' / 'link').symlink_to(root / '.Hidden', target_is_directory=True)
    deep = root / 'extra' / '1' / '2'
    deep.mkdir(parents=True)
    (deep / 'hidden.pdf').touch()


def run(label, modes, args, expected=None):
    data = {mode: [] for mode in modes}
    for trial in range(TRIALS):
        i = trial % len(modes)
        for mode in modes[i:] + modes[:i]:
            out = subprocess.check_output([EXE, mode, *args], text=True)
            data[mode].append(tuple(map(int, out.split())))
    ref = data[modes[0]][0]
    for mode in modes:
        cols = list(zip(*data[mode]))
        if expected is not None:
            assert all(r[6] == expected and r[8] == ref[8] for r in data[mode])
        if mode == 'perf':
            assert all(r[7:] == ref[7:] for r in data[mode])
        times = []
        for values in cols[:2]:
            times.extend([round(median(values)/1000, 1),
                          round(sorted(values)[math.ceil(TRIALS*.95)-1]/1000, 1)])
        print(label, mode, *times, *(median(c) for c in cols[2:7]),
              len(set(cols[7])), int(cols[8][0] == ref[8]), flush=True)


if __name__ == '__main__':
    print('fixture mode cold_us p95_us warm_us p95_us cpu_us peak_kib allocs bytes hits output_variants same_members')
    for n in (10, 1000):
        with tempfile.TemporaryDirectory() as d:
            fixture(Path(d), n)
            run(f'calibre_{n}', ['walkdir', 'ignore'], [d], n)
    for n, queries in [(200, ['pro', 'csapp']), (10000, ['p', 'pr', 'pro', 'csapp', 'café', 'xyzzy'])]:
        for q in queries:
            run(f'{n}_{q}', ['main', 'perf', 'substring', 'fuzzy'], [str(n), q])
