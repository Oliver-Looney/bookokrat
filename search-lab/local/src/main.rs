#![allow(dead_code)]
use std::{
    env,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

macro_rules! source {
    ($name:ident) => {
        mod $name {
            include!(concat!(env!("SOURCES"), "/", stringify!($name), ".rs"));
        }
    };
}
source!(base);
source!(perf);
source!(memchr_search);
source!(regex_search);

#[cfg(feature = "count")]
mod allocations {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static BYTES: AtomicUsize = AtomicUsize::new(0);
    #[global_allocator]
    static ALLOCATOR: Counting = Counting;
    struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            CALLS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
            unsafe { System.alloc(layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            CALLS.fetch_add(1, Relaxed);
            BYTES.fetch_add(size, Relaxed);
            unsafe { System.realloc(ptr, layout, size) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    pub fn reset() -> (usize, usize) {
        (CALLS.swap(0, Relaxed), BYTES.swap(0, Relaxed))
    }
}
#[cfg(not(feature = "count"))]
mod allocations {
    pub fn reset() -> (usize, usize) {
        (0, 0)
    }
}

// libc uses different integer widths on macOS and Linux.
#[allow(clippy::unnecessary_cast)]
fn usage() -> (i64, i64) {
    let mut usage = std::mem::MaybeUninit::uninit();
    let usage = unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()), 0);
        usage.assume_init()
    };
    let us = |t: libc::timeval| t.tv_sec as i64 * 1_000_000 + t.tv_usec as i64;
    let rss = usage.ru_maxrss as i64 * if cfg!(target_os = "macos") { 1 } else { 1024 };
    (us(usage.ru_utime) + us(usage.ru_stime), rss)
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let items = match args[2].as_str() {
        "short" => vec![
            "The reading example on this page describes a system with input and output."
                .to_owned();
            10_000
        ],
        "dense" => vec!["a".repeat(10_000)],
        "unicode" => vec!["café 🌍".repeat(30); 1000],
        path => std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect(),
    };
    let queries = &args[3..];
    // Each child has one first call and one immediate repeat with identical inputs.
    macro_rules! measure {
        ($module:ident) => {{
            let mut records = Vec::with_capacity(2);
            for _ in 0..2 {
                let mut outputs = Vec::with_capacity(queries.len());
                let cpu = usage().0;
                allocations::reset();
                let t = Instant::now();
                for query in queries {
                    outputs.push(black_box($module::find_matches_in_text(
                        black_box(query),
                        black_box(&items),
                    )));
                }
                let elapsed = t.elapsed().as_nanos();
                let (calls, bytes) = allocations::reset();
                let (end, rss) = usage();
                let mut hash = DefaultHasher::new();
                for hits in outputs {
                    hits.len().hash(&mut hash);
                    for hit in hits {
                        hit.index.hash(&mut hash);
                        hit.score.to_bits().hash(&mut hash);
                        hit.highlight_ranges.hash(&mut hash);
                    }
                }
                records.push((elapsed, end - cpu, rss, calls, bytes, hash.finish()));
            }
            for (ns, cpu, rss, calls, bytes, digest) in records {
                println!("{ns} {cpu} {rss} {calls} {bytes} {digest}");
            }
        }};
    }
    match args[1].as_str() {
        "base" => measure!(base),
        "perf" => measure!(perf),
        "memchr" => measure!(memchr_search),
        "regex" => measure!(regex_search),
        _ => panic!("unknown variant"),
    }
}
