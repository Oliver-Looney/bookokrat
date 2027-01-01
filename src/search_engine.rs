use log::debug;
use memchr::memmem::Finder;

const MIN_SUBSTRING_BYTES: usize = 4;
const MAX_RESULTS: usize = 50;

/// Identifies whether a search result is from EPUB or PDF
#[derive(Debug, Clone)]
pub enum SearchResultTarget {
    /// EPUB result: chapter index and node index in Markdown AST
    Epub {
        chapter_index: usize,
        node_index: usize,
    },
    /// PDF result: page index and line bounds for selection
    Pdf {
        page_index: usize,
        line_index: usize,
        /// Y bounds of the line (y0, y1) for creating selection
        line_y_bounds: (f32, f32),
    },
}

#[derive(Debug, Clone)]
pub struct BookSearchResult {
    /// Target location (EPUB chapter or PDF page)
    pub target: SearchResultTarget,
    /// Display title (chapter title for EPUB, "Page N" for PDF)
    pub section_title: String,
    pub line_number: usize,
    pub snippet: String,
    pub context_before: String,
    pub context_after: String,
    pub match_score: f64,
    pub match_positions: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct SearchLine {
    pub text: String,
    pub node_index: usize,
    /// For PDF: Y bounds of this line (y0, y1). None for EPUB.
    pub y_bounds: Option<(f32, f32)>,
}

#[derive(Debug)]
struct ProcessedSection {
    index: usize,
    title: String,
    lines: Vec<SearchLine>,
    is_pdf: bool,
}

pub struct SearchEngine {
    sections: Vec<ProcessedSection>,
    is_pdf_mode: bool,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            sections: Vec::new(),
            is_pdf_mode: false,
        }
    }

    /// Process EPUB chapters for search indexing
    pub fn process_chapters(&mut self, chapters: Vec<(usize, String, Vec<SearchLine>)>) {
        self.is_pdf_mode = false;
        self.sections = chapters
            .into_iter()
            .map(|(index, title, lines)| ProcessedSection {
                index,
                title,
                lines,
                is_pdf: false,
            })
            .collect();
    }

    /// Process PDF pages for search indexing
    pub fn process_pdf_pages(&mut self, pages: Vec<(usize, Vec<SearchLine>)>) {
        self.is_pdf_mode = true;
        self.sections = pages
            .into_iter()
            .map(|(page_num, lines)| ProcessedSection {
                index: page_num,
                title: format!("Page {}", page_num + 1),
                lines,
                is_pdf: true,
            })
            .collect();
    }

    pub fn search_fuzzy(&self, query: &str) -> Vec<BookSearchResult> {
        if query.is_empty() {
            return Vec::new();
        }

        let trimmed = query.trim();
        if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() > 2 {
            let phrase = &trimmed[1..trimmed.len() - 1];
            return self.search_exact_phrase(phrase);
        }

        self.search_word_based(query)
    }

    fn search_word_based(&self, query: &str) -> Vec<BookSearchResult> {
        let mut results = Vec::new();

        let query_words: Vec<String> = query
            .split_whitespace()
            .map(|w| w.to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();

        if query_words.is_empty() {
            return Vec::new();
        }

        let finders: Vec<_> = query_words.iter().map(Finder::new).collect();

        // Stable ranking keeps the earliest perfect matches ahead of all later hits.
        let mut perfect_matches = 0;
        'sections: for section in &self.sections {
            for (line_idx, line) in section.lines.iter().enumerate() {
                let line_lower = line.text.to_lowercase();

                let mut matched_words = 0;
                let mut all_match_positions = Vec::new();

                // Query terms contain no whitespace, so a substring cannot span words.
                for (word, finder) in query_words.iter().zip(&finders) {
                    let Some(pos) = finder.find(line_lower.as_bytes()) else {
                        continue;
                    };
                    if word.len() < MIN_SUBSTRING_BYTES
                        && !line_lower.split_whitespace().any(|w| w.starts_with(word))
                    {
                        continue;
                    }

                    matched_words += 1;
                    for (char_pos, (byte_idx, _)) in line.text.char_indices().enumerate() {
                        if byte_idx >= pos && byte_idx < pos + word.len() {
                            all_match_positions.push(char_pos);
                        }
                    }
                }

                let match_ratio = matched_words as f64 / query_words.len() as f64;

                // Include results where:
                // - All words match (perfect match)
                // - At least half the words match for multi-word queries
                // - Single word queries must match
                let include_result = if query_words.len() == 1 {
                    matched_words > 0
                } else {
                    match_ratio >= 0.5
                };

                if include_result {
                    let (context_before, context_after) = self.extract_context(section, line_idx);

                    // Truncate very long snippet lines to keep results readable
                    let max_snippet_chars = 300;
                    let snippet = if line.text.chars().count() > max_snippet_chars {
                        let truncated: String = line.text.chars().take(max_snippet_chars).collect();
                        format!("{truncated}...")
                    } else {
                        line.text.clone()
                    };

                    let target = if section.is_pdf {
                        SearchResultTarget::Pdf {
                            page_index: section.index,
                            line_index: line.node_index,
                            line_y_bounds: line.y_bounds.unwrap_or((0.0, 0.0)),
                        }
                    } else {
                        SearchResultTarget::Epub {
                            chapter_index: section.index,
                            node_index: line.node_index,
                        }
                    };

                    results.push(BookSearchResult {
                        target,
                        section_title: section.title.clone(),
                        line_number: line_idx,
                        snippet,
                        context_before,
                        context_after,
                        match_score: match_ratio,
                        match_positions: all_match_positions,
                    });
                    if matched_words == query_words.len() {
                        perfect_matches += 1;
                        if perfect_matches == MAX_RESULTS {
                            break 'sections;
                        }
                    }
                }
            }
        }

        results.sort_by(|a, b| {
            b.match_score
                .partial_cmp(&a.match_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        results.truncate(MAX_RESULTS);

        debug!(
            "Word-based search for '{}' found {} results",
            query,
            results.len()
        );
        results
    }

    fn search_exact_phrase(&self, phrase: &str) -> Vec<BookSearchResult> {
        if phrase.is_empty() {
            return Vec::new();
        }

        let mut results = Vec::new();
        let phrase_lower = phrase.to_lowercase();
        let phrase_finder = Finder::new(&phrase_lower);

        for section in &self.sections {
            for (line_idx, line) in section.lines.iter().enumerate() {
                let line_lower = line.text.to_lowercase();

                let mut match_positions_in_line = Vec::new();

                // Keep the original phrase width for highlights and non-overlapping matches.
                // Lowercasing can change byte lengths, so the cursor may split a character.
                let mut search_start = 0;
                while search_start < line_lower.len() {
                    let Some(offset) = phrase_finder.find(&line_lower.as_bytes()[search_start..])
                    else {
                        break;
                    };
                    let absolute_start = search_start + offset;
                    for (char_pos, (byte_idx, _ch)) in line.text.char_indices().enumerate() {
                        if byte_idx >= absolute_start && byte_idx < absolute_start + phrase.len() {
                            match_positions_in_line.push(char_pos);
                        }
                    }

                    search_start = absolute_start + phrase.len();
                }

                if !match_positions_in_line.is_empty() {
                    let (context_before, context_after) = self.extract_context(section, line_idx);

                    let max_snippet_chars = 300;
                    let snippet = if line.text.chars().count() > max_snippet_chars {
                        let truncated: String = line.text.chars().take(max_snippet_chars).collect();
                        format!("{truncated}...")
                    } else {
                        line.text.clone()
                    };

                    let target = if section.is_pdf {
                        SearchResultTarget::Pdf {
                            page_index: section.index,
                            line_index: line.node_index,
                            line_y_bounds: line.y_bounds.unwrap_or((0.0, 0.0)),
                        }
                    } else {
                        SearchResultTarget::Epub {
                            chapter_index: section.index,
                            node_index: line.node_index,
                        }
                    };

                    results.push(BookSearchResult {
                        target,
                        section_title: section.title.clone(),
                        line_number: line_idx,
                        snippet,
                        context_before,
                        context_after,
                        match_score: 1.0, // Exact match gets highest score
                        match_positions: match_positions_in_line,
                    });
                    if results.len() == MAX_RESULTS {
                        return results;
                    }
                }
            }
        }

        debug!(
            "Phrase search for '{}' found {} results",
            phrase,
            results.len()
        );
        results
    }

    fn extract_context(&self, section: &ProcessedSection, line_idx: usize) -> (String, String) {
        // Limit context to 1 line before and 1 line after to keep results concise
        let context_lines = 1;
        let max_line_length = 200; // Truncate context lines longer than this

        let before_start = line_idx.saturating_sub(context_lines);
        let before_end = line_idx;
        let context_before = if before_start < before_end {
            section.lines[before_start..before_end]
                .iter()
                .filter(|line| !line.text.trim().is_empty())
                .take(1)
                .map(|line| {
                    if line.text.chars().count() > max_line_length {
                        let truncated: String = line.text.chars().take(max_line_length).collect();
                        format!("{truncated}...")
                    } else {
                        line.text.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            String::new()
        };

        let after_start = (line_idx + 1).min(section.lines.len());
        let after_end = (line_idx + 1 + context_lines).min(section.lines.len());
        let context_after = if after_start < after_end {
            section.lines[after_start..after_end]
                .iter()
                .filter(|line| !line.text.trim().is_empty())
                .take(1)
                .map(|line| {
                    if line.text.chars().count() > max_line_length {
                        let truncated: String = line.text.chars().take(max_line_length).collect();
                        format!("{truncated}...")
                    } else {
                        line.text.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            String::new()
        };

        (context_before, context_after)
    }

    pub fn clear(&mut self) {
        self.sections.clear();
        self.is_pdf_mode = false;
    }

    /// Returns true if the search engine is in PDF mode
    pub fn is_pdf_mode(&self) -> bool {
        self.is_pdf_mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, node_index: usize) -> SearchLine {
        SearchLine {
            text: text.into(),
            node_index,
            y_bounds: Some((5.0, 10.0)),
        }
    }

    #[test]
    fn short_terms_require_a_prefix_but_longer_terms_match_inside_words() {
        let mut engine = SearchEngine::new();
        engine.process_pdf_pages(vec![(0, vec![line("scatter", 0), line("a\tcat!", 1)])]);
        let hits = engine.search_fuzzy("cat");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].match_positions, [2, 3, 4]);
        let hits = engine.search_fuzzy("catt");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].match_positions, [1, 2, 3, 4]);
        assert!(engine.search_fuzzy("missing").is_empty());
    }

    #[test]
    fn quoted_matches_do_not_overlap() {
        let mut engine = SearchEngine::new();
        engine.process_pdf_pages(vec![(0, vec![line("aaaaa", 0)])]);
        let hits = engine.search_fuzzy("\"aa\"");
        assert_eq!(hits[0].match_positions, [0, 1, 2, 3]);
    }

    #[test]
    fn quoted_matches_handle_changes_in_lowercase_byte_length() {
        for (text, query, expected) in [("kkk", r#""K""#, vec![0, 1, 2]), ("İ", r#""İ""#, vec![0])]
        {
            let mut engine = SearchEngine::new();
            engine.process_pdf_pages(vec![(0, vec![line(text, 0)])]);
            assert_eq!(engine.search_fuzzy(query)[0].match_positions, expected);
        }
    }

    #[test]
    fn limit_keeps_complete_lines_and_context_across_pages() {
        for count in [0, 1, 49, 50, 51] {
            let mut engine = SearchEngine::new();
            engine.process_pdf_pages(
                (0..count)
                    .map(|page| {
                        (
                            page,
                            vec![line("before", 0), line("Été, été", 1), line("after", 2)],
                        )
                    })
                    .collect(),
            );
            for query in ["été", "\"été\""] {
                let results = engine.search_fuzzy(query);
                assert_eq!(results.len(), count.min(MAX_RESULTS));
                for (page, hit) in results.iter().enumerate() {
                    assert!(matches!(hit.target, SearchResultTarget::Pdf {
                        page_index, line_index: 1, line_y_bounds: (5.0, 10.0)
                    } if page_index == page));
                    assert_eq!(hit.snippet, "Été, été");
                    assert_eq!(hit.context_before, "before");
                    assert_eq!(hit.context_after, "after");
                    if query.starts_with('"') {
                        assert_eq!(hit.match_positions, [0, 1, 2, 5, 6, 7]);
                    }
                }
            }
        }
    }

    #[test]
    fn late_perfect_matches_displace_earlier_partial_matches_in_order() {
        let mut engine = SearchEngine::new();
        let mut lines = vec![line("one", 0); MAX_RESULTS];
        lines.extend((0..=MAX_RESULTS).map(|i| line("one two", i)));
        engine.process_chapters(vec![(7, "Chapter".into(), lines)]);
        let hits = engine.search_fuzzy("one two");
        assert_eq!(hits.len(), MAX_RESULTS);
        for (i, hit) in hits.iter().enumerate() {
            assert_eq!(hit.match_score, 1.0);
            assert!(matches!(hit.target, SearchResultTarget::Epub {
                chapter_index: 7, node_index
            } if node_index == i));
        }
    }
}
