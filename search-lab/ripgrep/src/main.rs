//! Interleaved comparison of document search, preserving Bookokrat's ranking and targets.
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{Searcher, SearcherBuilder, sinks::Bytes};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    env, fs,
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

macro_rules! import_engine {
    ($name:ident) => {
        #[allow(dead_code)]
        mod $name {
            include!(concat!(env!("OUT_DIR"), "/", stringify!($name), ".rs"));
        }
    };
}
import_engine!(mainline);
import_engine!(cutoff);
import_engine!(control);
import_engine!(grep);

struct Counter;
static RECORD: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if RECORD.load(Relaxed) {
            COUNT.fetch_add(1, Relaxed);
            BYTES.fetch_add(l.size(), Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if RECORD.load(Relaxed) {
            COUNT.fetch_add(1, Relaxed);
            BYTES.fetch_add(n, Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static ALLOCATOR: Counter = Counter;

#[derive(Debug)]
struct Index {
    text: String,
    starts: Vec<usize>,
    has_newline: bool,
}
impl Index {
    fn new<'a>(lines: impl ExactSizeIterator<Item = &'a str> + Clone) -> Self {
        let mut text = String::with_capacity(lines.clone().map(|s| s.len() + 1).sum());
        let mut starts = Vec::with_capacity(lines.len() + 1);
        starts.push(0);
        let mut has_newline = false;
        for line in lines {
            has_newline |= line.contains('\n');
            text.push_str(&line.to_lowercase());
            text.push('\n');
            starts.push(text.len());
        }
        Self {
            text,
            starts,
            has_newline,
        }
    }
    fn line(&self, i: usize) -> &str {
        &self.text[self.starts[i]..self.starts[i + 1] - 1]
    }
}
struct Filter<'a> {
    terms: &'a [String],
    grep: Option<(Searcher, RegexMatcher)>,
}
impl<'a> Filter<'a> {
    fn new(terms: &'a [String], use_grep: bool) -> Self {
        let grep = if use_grep && !terms.iter().any(|s| s.contains('\n')) {
            RegexMatcherBuilder::new()
                .fixed_strings(true)
                .line_terminator(Some(b'\n'))
                .build_many(terms)
                .ok()
                .map(|matcher| {
                    (
                        SearcherBuilder::new()
                            .line_number(true)
                            .bom_sniffing(false)
                            .build(),
                        matcher,
                    )
                })
        } else {
            None
        };
        Self { terms, grep }
    }
    fn hits(&mut self, index: &Index) -> Vec<usize> {
        if !index.has_newline
            && let Some((searcher, matcher)) = &mut self.grep
        {
            let mut rows = vec![];
            searcher
                .search_slice(
                    &*matcher,
                    index.text.as_bytes(),
                    Bytes(|line, _| {
                        rows.push(line as usize - 1);
                        Ok(true)
                    }),
                )
                .unwrap();
            return rows;
        }
        (0..index.starts.len() - 1)
            .filter(|&i| self.terms.iter().any(|term| index.line(i).contains(term)))
            .collect()
    }
}

fn usage() -> (u64, i64) {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) }, 0);
    let cpu = [usage.ru_utime, usage.ru_stime]
        .iter()
        .map(|t| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64)
        .sum();
    (
        cpu,
        usage.ru_maxrss as i64 / if cfg!(target_os = "macos") { 1024 } else { 1 },
    )
}

struct Stats {
    elapsed: u128,
    cpu: u64,
    count: usize,
    bytes: usize,
}
fn measure<T>(f: impl FnOnce() -> T) -> (T, Stats) {
    let cpu = usage().0;
    COUNT.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    let t = Instant::now();
    let result = black_box(f());
    let elapsed = t.elapsed().as_nanos();
    let count = COUNT.load(Relaxed);
    let bytes = BYTES.load(Relaxed);
    (
        result,
        Stats {
            elapsed,
            cpu: usage().0 - cpu,
            count,
            bytes,
        },
    )
}

macro_rules! trial {
    ($name:ident,$items:expr,$queries:expr,$debug:expr) => {{
        let data = $items
            .chunks(50)
            .enumerate()
            .map(|(p, chunk)| {
                (
                    p,
                    chunk
                        .iter()
                        .enumerate()
                        .map(|(i, s)| $name::SearchLine {
                            text: s.clone(),
                            node_index: i,
                            y_bounds: Some((0., 10.)),
                        })
                        .collect(),
                )
            })
            .collect();
        let (engine, setup) = measure(|| {
            let mut engine = $name::SearchEngine::new();
            engine.process_pdf_pages(data);
            engine
        });
        let (_, cold) = measure(|| engine.search_fuzzy(black_box($queries[0])));
        let cold = Stats {
            elapsed: setup.elapsed + cold.elapsed,
            cpu: setup.cpu + cold.cpu,
            count: setup.count + cold.count,
            bytes: setup.bytes + cold.bytes,
        };
        let mut metrics = vec![setup, cold];
        let mut out = vec![];
        for &q in $queries {
            let (results, stats) = measure(|| engine.search_fuzzy(black_box(q)));
            metrics.push(stats);
            if $debug {
                out.push(format!("{results:?}"));
            }
        }
        (metrics, out)
    }};
}
fn bench(label: &str, items: Vec<String>, queries: &[&str], rounds: usize) {
    let variants = ["main", "cutoff", "indexed", "grep"];
    let mut samples: Vec<Vec<Vec<Stats>>> = (0..4)
        .map(|_| (0..queries.len() + 2).map(|_| vec![]).collect())
        .collect();
    let mut reference = vec![];
    let only = option_env!("GREP_PROBE_ONLY");
    let mut allocations = vec![];
    let rounds = if only.is_some() {
        rounds.min(1)
    } else {
        rounds
    };
    for pass in 0..=rounds {
        RECORD.store(pass == 0, Relaxed);
        for step in 0..4 {
            let variant = (pass + step) % 4;
            if only.is_some_and(|name| name != variants[variant]) {
                continue;
            }
            let (stats, debug) = match variant {
                0 => trial!(mainline, items, queries, pass == 0),
                1 => trial!(cutoff, items, queries, pass == 0),
                2 => trial!(control, items, queries, pass == 0),
                _ => trial!(grep, items, queries, pass == 0),
            };
            if pass == 0 {
                allocations.push(stats);
                if variant == 0 || only.is_some() {
                    reference = debug;
                } else {
                    assert!(
                        reference == debug,
                        "result mismatch: {label} {}",
                        variants[variant]
                    );
                }
            } else {
                for (bucket, stat) in samples[variant].iter_mut().zip(stats) {
                    bucket.push(stat)
                }
            }
        }
    }
    if rounds == 0 {
        return;
    }
    let median = rounds / 2;
    let p95 = (rounds * 95).div_ceil(100) - 1;
    for (name, buckets) in variants.iter().zip(&mut samples) {
        if only.is_some_and(|v| v != *name) {
            continue;
        }
        let allocs = allocations.remove(0);
        for ((q, stats), alloc) in ["setup", "setup+first"]
            .into_iter()
            .chain(queries.iter().copied())
            .zip(buckets)
            .zip(allocs)
        {
            stats.sort_by_key(|s| s.elapsed);
            let m = &stats[median];
            let mut cpu: Vec<_> = stats.iter().map(|s| s.cpu).collect();
            cpu.sort();
            println!(
                "{label}\t{name}\t{q}\t{:.2}\t{:.2}\t{}\t{}\t{}",
                m.elapsed as f64 / 1000.,
                stats[p95].elapsed as f64 / 1000.,
                cpu[median],
                alloc.count,
                alloc.bytes
            );
        }
    }
}

fn main() {
    let sample = vec![
        "\u{feff}a\0b",
        "a\nb",
        "word",
        "dog",
        "CAT!",
        "",
        "e\u{301}é",
        "🌍",
        "cat dog",
        "cat-dog",
        "ababa",
        "aab",
        "x\r",
        "C++",
        "δδδδ",
        "abcabc",
        "１",
    ]
    .into_iter()
    .map(String::from)
    .cycle()
    .take(110)
    .collect::<Vec<_>>();
    for lines in [
        sample.clone(),
        sample.iter().map(|s| s.replace('\n', " ")).collect(),
    ] {
        bench(
            "parity",
            lines,
            &[
                "a",
                "ca",
                "aab",
                "CAT!",
                "cat dog",
                "🌍",
                "dog cat δ",
                "δδ",
                "\"aba\"",
                "\"δδ\"",
                "\"a\nb\"",
                "C++",
                "１",
                "x",
                "\"x\\\"",
                "\"\u{feff}a\"",
            ],
            0,
        );
    }
    println!("corpus\tengine\tquery\tmedian_us\tp95_us\tmedian_cpu_us\tallocations\tbytes");
    let synthetic=(0..50000).map(|n|format!("The reading example on page {}, section {}, describes a system with input and output.",n/50,n%50)).collect();
    bench(
        "synthetic",
        synthetic,
        &[
            "example",
            "\"reading example\"",
            "unmatched",
            "example 999",
            "\"page 999, section 49\"",
        ],
        31,
    );
    for path in env::args().skip(1) {
        let text = fs::read_to_string(&path).unwrap();
        let lines = text.lines().map(String::from).collect::<Vec<_>>();
        let label = std::path::Path::new(&path)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        bench(
            label,
            lines,
            &[
                "the",
                "\"the first\"",
                "unmatchedzz987",
                "algorithm design",
                "copyright",
                "double",
            ],
            31,
        );
    }
    eprintln!("peak KiB {}", usage().1);
}
