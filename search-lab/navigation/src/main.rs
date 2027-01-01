//! Independent navigation probes. Run via run.py from a checkout with the two baseline commits.
use ignore::{WalkBuilder, WalkState};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{Atom, AtomKind, CaseMatching, Normalization},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::Instant,
};

#[allow(dead_code)]
mod base {
    include!(concat!(env!("OUT_DIR"), "/base.rs"));
}
#[allow(dead_code)]
mod local {
    include!(concat!(env!("OUT_DIR"), "/local.rs"));
}
include!(concat!(env!("OUT_DIR"), "/metadata.rs"));

struct Count;
#[global_allocator]
static HEAP: Count = Count;
static RECORD: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if RECORD.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if RECORD.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(size, Relaxed);
        }
        unsafe { System.realloc(p, layout, size) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if RECORD.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}

// timeval and rusage use different integer widths on macOS and Linux.
#[allow(clippy::unnecessary_cast)]
fn usage() -> (i64, i64) {
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut r) }, 0);
    let us = |t: libc::timeval| t.tv_sec as i64 * 1_000_000 + t.tv_usec as i64;
    (
        us(r.ru_utime) + us(r.ru_stime),
        r.ru_maxrss as i64 / if cfg!(target_os = "macos") { 1024 } else { 1 },
    )
}

fn measure<T>(mut op: impl FnMut() -> T) -> T {
    let start = Instant::now();
    let first = std::hint::black_box(op());
    let cold = start.elapsed().as_nanos();
    drop(first);
    let cpu = usage().0;
    let start = Instant::now();
    let warm_out = std::hint::black_box(op());
    let warm = start.elapsed().as_nanos();
    let (end_cpu, rss) = usage();
    drop(warm_out);
    RECORD.store(true, Relaxed);
    let out = std::hint::black_box(op());
    RECORD.store(false, Relaxed);
    print!(
        "{cold} {warm} {} {rss} {} {} ",
        end_cpu - cpu,
        ALLOCS.load(Relaxed),
        BYTES.load(Relaxed)
    );
    out
}

type Book = (String, String);
fn book(path: &Path) -> Option<Book> {
    let raw = path.to_str()?.to_owned();
    let ext = path.extension()?.to_str()?.to_lowercase();
    if !matches!(ext.as_str(), "epub" | "pdf" | "djv" | "djvu") {
        return None;
    }
    let title = parse_calibre_opf(path.parent()?).unwrap();
    Some((title, raw))
}

fn scan(mode: &str, path: &Path) -> Vec<Book> {
    let mut books: Vec<Book> = if mode == "walkdir" {
        walkdir::WalkDir::new(path)
            .max_depth(3)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| book(e.path()))
            .collect()
    } else {
        let output = Mutex::new(Vec::new());
        let walker = WalkBuilder::new(path)
            .standard_filters(false)
            .max_depth(Some(3))
            .threads(4)
            .build_parallel();
        walker.run(|| {
            Box::new(|entry| {
                if let Ok(entry) = entry
                    && entry.file_type().is_some_and(|t| t.is_file())
                    && let Some(item) = book(entry.path())
                {
                    output.lock().unwrap().push(item)
                }
                WalkState::Continue
            })
        });
        output.into_inner().unwrap()
    };
    // Match the exact comparator used in BookManager::scan.
    #[allow(clippy::unnecessary_sort_by)]
    books.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    books
}

fn fingerprint(items: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    items.hash(&mut h);
    h.finish()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = args[1].as_str();
    if mode == "walkdir" || mode == "ignore" {
        let mut books = measure(|| scan(mode, Path::new(&args[2])));
        let order = fingerprint(&books);
        books.sort();
        println!("{} {order} {}", books.len(), fingerprint(&books));
        return;
    }
    let titles = [
        "Computer Systems A Programmer’s Perspective",
        "Algorithm Design",
        "Programming in Rust",
        "Café and Café",
        "The Art of Computer Programming",
        "Data Structures and Algorithms",
        "编程入门",
        "The C Programming Language",
        "History",
        "A Practical Guide",
    ];
    let rows: Vec<_> = (0..args[2].parse::<usize>().unwrap())
        .map(|i| format!("{:04} {}", i, titles[i % titles.len()]))
        .collect();
    let query = args[3].as_str();
    macro_rules! exact {
        ($m:ident) => {{
            let hits = measure(|| $m::find_matches_in_text(query, &rows));
            println!(
                "{} {} {}",
                hits.len(),
                fingerprint(format!("{hits:?}")),
                fingerprint(hits.iter().map(|hit| hit.index).collect::<Vec<_>>())
            );
        }};
    }
    match mode {
        "main" => exact!(base),
        "perf" => exact!(local),
        "fuzzy" | "substring" => {
            let kind = if mode == "fuzzy" {
                AtomKind::Fuzzy
            } else {
                AtomKind::Substring
            };
            let mut matcher = None;
            let hits = measure(|| {
                let engine = matcher.get_or_insert_with(|| Matcher::new(Config::DEFAULT));
                let atom = Atom::new(
                    query,
                    CaseMatching::Ignore,
                    Normalization::Never,
                    kind,
                    false,
                );
                let mut chars = Vec::new();
                let mut hits = Vec::new();
                let mut indices = Vec::new();
                for (i, row) in rows.iter().enumerate() {
                    indices.clear();
                    if let Some(score) =
                        atom.indices(Utf32Str::new(row, &mut chars), engine, &mut indices)
                    {
                        hits.push((i, score, std::mem::take(&mut indices)));
                    }
                }
                hits
            });
            println!(
                "{} {} {}",
                hits.len(),
                fingerprint(&hits),
                fingerprint(hits.iter().map(|hit| hit.0).collect::<Vec<_>>())
            );
        }
        _ => panic!("unknown mode"),
    }
}

#[test]
fn substring_indices_omit_overlapping_matches() {
    let rows = vec![String::from("aaaa")];
    let actual = local::find_matches_in_text("aa", &rows);
    assert_eq!(actual[0].highlight_ranges, [(0, 2), (1, 3), (2, 4)]);
    let atom = Atom::new(
        "aa",
        CaseMatching::Ignore,
        Normalization::Never,
        AtomKind::Substring,
        false,
    );
    let mut indices = vec![];
    atom.indices(
        Utf32Str::new(&rows[0], &mut vec![]),
        &mut Matcher::new(Config::DEFAULT),
        &mut indices,
    )
    .unwrap();
    assert_eq!(indices.len(), 2);
}
