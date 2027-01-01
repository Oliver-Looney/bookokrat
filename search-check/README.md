# Bookokrat search performance and parity checks

Run from a full clone of Oliver-Looney/bookokrat on macOS or Linux with Rust, Git and Python 3. Fetch all fork branches so the older comparison commits resolve. These checks are independent of Bookokrat's test target.

```sh
git fetch origin
tip=origin/perf/search-memchr
sh search-check/bench.sh "$tip" "$tip^"
sh search-check/parity.sh "$tip"
```

Both commands accept a checkout path in place of a revision. The benchmark takes the final revision followed by the cutoff revision. The first commit changes only the local matcher and the final two commits change only the global engine. Benchmark each distinct source once. The main baseline is 8a9923f. The additional controls are the offset-only search from 9ac9920 and the standard-library whole-line matcher from 9aa266c.

The local CSV contains first and repeated calls from 31 shuffled fresh child processes per variant. The global TSV contains 31 rotated trials per engine. Setup+first includes creating the engine from already extracted lines. The synthetic global fixture has 50,000 lines in sections of 50. Times are median and nearest-rank p95 microseconds. Allocation counts include reallocations and come from a separate pass. CPU measures process time. Peak RSS includes fixtures and harness data. Keep the machine idle. Compare distributions and avoid absolute time thresholds in CI.

For real documents, supply a third argument to bench.sh pointing to the private directory of UTF-8 exports produced using the instructions in 37e2290:search-lab/README.md. Do not commit the exports. The driver requires algorithm.txt, csapp.txt, epub.txt, html.txt and djvu.txt. It regroups lines into synthetic pages and excludes extraction and UI costs.

The local probe verifies a digest over indices, scores and ranges. The global probe compares entire result lists before recording measurements. The seeded parity test also checks randomized Unicode, query syntax, contexts, targets and repeated lines. It reports baseline-only panics separately for quoted terms whose lowercase form changes byte length. Any candidate panic or mismatch fails the run.

## Coverage

With cargo-llvm-cov and llvm-tools installed, run in a checkout of the candidate. The branch option is experimental. The coverage script reports the changed production lines separately from test code.

```sh
RUSTC_BOOTSTRAP=1 RUSTFLAGS=-Zcoverage-options=branch cargo llvm-cov --locked --lib --lcov --output-path /tmp/book-search.lcov -- search::tests search_engine::tests
git show origin/experiment/search-combined-tests:search-check/coverage.py | python3 - /tmp/book-search.lcov
```
