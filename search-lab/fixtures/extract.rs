use crate::book_manager::BookManager;
use crate::search_engine::{SearchEngine, SearchLine};
use crate::settings::{RuntimeSettings, Settings};
use std::{fs, io::Write, path::Path, time::Instant};

enum Input {
    Pages(Vec<(usize, Vec<SearchLine>)>),
    Chapters(Vec<(usize, String, Vec<SearchLine>)>),
}

pub fn extract(input: &Path, output: &Path) -> Result<(), String> {
    let started = Instant::now();
    let source = match input.extension().and_then(|s| s.to_str()) {
        Some("pdf") => Input::Pages(crate::App::extract_pdf_search_pages(input)),
        Some("djvu" | "djv") => Input::Pages(crate::App::extract_djvu_search_pages(input)),
        Some("epub" | "html" | "htm") => {
            let empty = tempfile::tempdir().map_err(|e| e.to_string())?;
            let settings = RuntimeSettings::in_memory(Settings::default());
            let books = BookManager::new_with_directory(empty.path().to_str().unwrap(), settings);
            let mut epub = books.load_epub(input.to_str().unwrap())?;
            Input::Chapters(crate::epub_analysis::analyze_epub(&mut epub, 0).search_sections)
        }
        _ => return Err("unsupported extension".into()),
    };
    let extraction = started.elapsed();
    let mut count = 0;
    if !output.exists() {
        let mut file = fs::File::create_new(output).map_err(|e| e.to_string())?;
        let mut write = |lines: &[SearchLine]| {
            for line in lines {
                for item in line.text.lines() {
                    writeln!(file, "{item}").unwrap();
                    count += 1;
                }
            }
        };
        match &source {
            Input::Pages(pages) => pages.iter().for_each(|(_, lines)| write(lines)),
            Input::Chapters(chapters) => chapters.iter().for_each(|(_, _, lines)| write(lines)),
        }
        if count == 0 {
            return Err("empty text layer".into());
        }
    }
    let started = Instant::now();
    let mut engine = SearchEngine::new();
    match source {
        Input::Pages(pages) => engine.process_pdf_pages(pages),
        Input::Chapters(chapters) => engine.process_chapters(chapters),
    }
    let indexing = started.elapsed();
    std::hint::black_box(engine);
    println!(
        "{} {} {} {}",
        output.file_stem().unwrap().to_string_lossy(),
        count,
        extraction.as_nanos(),
        indexing.as_nanos()
    );
    Ok(())
}
