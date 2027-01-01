# Search library comparison

Run from the root of a full clone of the fork on macOS or Linux with Rust, Git, Python 3 and the usual Bookokrat build prerequisites. The probe builds against the exact search modules in Git. The fork should have all four commits or branches available. The comparison uses 8a9923f, 9ac9920 and the remote-tracking branches experiment/search-memchr and experiment/search-regex.

## Run the literal search probe

```sh
git fetch origin
sh search-lab/local/build.sh
python3 search-lab/local/run.py
```

The Python driver uses a seeded, shuffled order over 31 fresh processes per build and scenario. Each process runs the whole query twice with the same input. Input construction, checking and output disposal are outside the timer. The typing case retains every prefix result until the timer stops. The separate counting binary records allocation and reallocation calls and requested bytes, including new capacity on resize. CPU is process CPU consumed during the call. Peak RSS is the process high-water mark including fixtures. The digest covers every item index, score and range. Failure to match the first output stops the run.

## Exercise reader extraction

Build the extractor from a disposable archive of 8a9923f with PDF support. Its only changes expose the existing extraction functions and replace the CLI with a fixture writer. Results include startup work inside the book loader, exclude writing text files and time index construction separately. The output folder contains extracted text. Keep it private and outside the checkout.

```sh
python3 search-lab/fixtures/build.py
D=$(mktemp -d)
python3 search-lab/fixtures/run.py tests/testdata/vhs_test.pdf tests/testdata/vhs_links.pdf search-lab/fixtures/listing.djvu "$D"
python3 search-lab/local/run.py "$D"
```

For the textbook workloads substitute your own paths for the first two arguments, in order Algorithm Design and Computer Systems A Programmer’s Perspective. Use a fresh output directory for each run. The two small public PDFs exercise the same loaders but have different hit distributions. The rare query copyright is specific to the textbook workloads. The synthetic two-line DjVu contains a bitmap and a word layer. HTML is generated in a temporary directory, and the EPUB is the seven-chapter fixture in the repository.

## Coverage

Run in each implementation checkout with cargo-llvm-cov and llvm-tools installed. The stable toolchain in the experiment required opting into Rust’s experimental branch instrumentation. The script compares the instrumented diff with the fork base.

```sh
RUSTC_BOOTSTRAP=1 RUSTFLAGS=-Zcoverage-options=branch cargo llvm-cov --locked --lcov --output-path /tmp/search.lcov --lib --test svg_snapshots -- search::tests test_content_search_svg test_toc_search_svg test_search_with_justified_text_svg test_book_search
git show origin/experiment/search-benchmarks:search-lab/local/coverage.py | python3 - /tmp/search.lcov
```
