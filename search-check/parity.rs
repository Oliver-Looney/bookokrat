//! Seeded differential checks of complete match lists, scores, ranges and navigation targets.
#![allow(dead_code)]
mod global;
mod local;
mod new_global;
mod new_local;

use std::panic::catch_unwind;

const SEED: u64 = 28753;
const TOKENS: &[&str] = &[
    "", "abc", "aa", "ABAB", "beta", "cat", "scatter", "🌍", "é", "e\u{301}", "İ", "ẞ", "ß", "ς",
    "Σ", "δ", "東京", "猫", "!", "C++", ".", ":", "*", "?", "^", "$", "\\", "\"", "\0", "🔥", "K",
    "k", "a", "AB", "b", "B", "a-b", "b.b", " ", "𐐀",
];

struct Random(u64);
impl Random {
    fn index(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn text(&mut self, max: usize) -> String {
        let spaces = ["", "", "", " ", "  ", "\n", "\t", "\u{a0}", "\u{2002}"];
        let mut text = String::new();
        for i in 0..=self.index(max) {
            if i > 0 {
                text.push_str(spaces[self.index(spaces.len())]);
            }
            text.push_str(TOKENS[self.index(TOKENS.len())]);
        }
        text
    }
}

macro_rules! engine {
    ($module:ident, $lines:expr, $pdf:expr) => {{
        let mut engine = $module::SearchEngine::new();
        let sections = $lines.chunks(13).enumerate().map(|(page, lines)| {
            let content = lines
                .iter()
                .enumerate()
                .map(|(n, text)| $module::SearchLine {
                    text: text.clone(),
                    node_index: n * 2 + page,
                    y_bounds: $pdf.then_some((n as f32, n as f32 + 0.5)),
                })
                .collect();
            (page, content)
        });
        if $pdf {
            engine.process_pdf_pages(sections.collect());
        } else {
            engine.process_chapters(
                sections
                    .map(|(i, lines)| (i, format!("Section {i}"), lines))
                    .collect(),
            );
        }
        engine
    }};
}

#[derive(Default, Debug)]
struct Counts {
    equal: usize,
    baseline_panics: usize,
    different: usize,
}

fn check(lines: &[String], queries: &[String], totals: &mut Counts) {
    for q in queries {
        let old = local::find_matches_in_text(q, lines);
        let new = new_local::find_matches_in_text(q, lines);
        assert_eq!(format!("{old:?}"), format!("{new:?}"), "local {q:?}");
        totals.equal += 1;
    }
    for pdf in [false, true] {
        let old = engine!(global, lines, pdf);
        let new = engine!(new_global, lines, pdf);
        for q in queries {
            let new_results = new.search_fuzzy(q);
            let Ok(results) = catch_unwind(|| old.search_fuzzy(q)) else {
                // Main can slice inside a UTF-8 character when a quoted phrase
                // changes byte length during lowercasing.
                let phrase = q.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"'));
                assert!(
                    phrase.is_some_and(|s| s.len() != s.to_lowercase().len()),
                    "Unexpected baseline panic for {q:?}"
                );
                if totals.baseline_panics < 2 {
                    eprintln!("baseline panicked with {q:?}, pdf={pdf}");
                }
                totals.baseline_panics += 1;
                continue;
            };
            if format!("{results:?}") == format!("{new_results:?}") {
                totals.equal += 1;
            } else {
                if totals.different < 2 {
                    eprintln!(
                        "query {q:?}, pdf={pdf}, old={:?}, new={:?}",
                        results.first(),
                        new_results.first()
                    );
                }
                totals.different += 1;
            }
        }
    }
}

fn main() {
    // Mute only panics deliberately caught from the baseline.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !info
            .location()
            .is_some_and(|p| p.file().ends_with("/global.rs"))
        {
            hook(info);
        }
    }));
    let mut rng = Random(SEED);
    let mut counts = Counts::default();
    check(
        &["kkk".into(), "İ".into()],
        &["\"K\"".into(), "\"İ\"".into()],
        &mut counts,
    );
    for _ in 0..160 {
        let mut lines = (0..rng.index(80)).map(|_| rng.text(14)).collect::<Vec<_>>();
        let mut queries = vec![String::new(), "a".into(), "b b".into(), "\"aa\"".into()];
        for _ in 0..15 {
            let term = rng.text(3);
            queries.push(term.clone());
            queries.push(format!("\"{term}\""));
        }
        if rng.index(2) == 1 {
            lines.extend(std::iter::repeat_n("aa b".to_owned(), 55));
        }
        if rng.index(5) == 0 {
            lines.push("İ🔥ßaB".repeat(145));
        }
        check(&lines, &queries, &mut counts);
    }
    println!("seed={SEED} {counts:?}");
    assert_eq!(counts.different, 0);
}
