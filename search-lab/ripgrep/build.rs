// Generate engines in OUT_DIR so the probe always tests the actual revisions.
use std::{env, fs, path::PathBuf, process::Command};

fn engine(commit: &str) -> String {
    let output = Command::new("git")
        .args(["show", &format!("{commit}:src/search_engine.rs")])
        .output()
        .unwrap();
    assert!(output.status.success(), "Fetch {commit} from the fork");
    String::from_utf8(output.stdout)
        .unwrap()
        .split("#[cfg(test)]")
        .next()
        .unwrap()
        .to_owned()
}

fn indexed(source: &str, grep: bool) -> String {
    let source = source.replace("struct ProcessedSection {", "struct ProcessedSection {\n    index_text: crate::Index,")
        .replace("                lines,\n                is_pdf:", "                index_text: crate::Index::new(lines.iter().map(|line| line.text.as_str())),\n                lines,\n                is_pdf:");
    let source = source.replace("let mut perfect_matches = 0;", &format!("let mut perfect_matches = 0; let mut filter = crate::Filter::new(&query_words, {grep});"))
        .replace("let phrase_lower = phrase.to_lowercase();", &format!("let phrase_lower = phrase.to_lowercase(); let mut filter = crate::Filter::new(std::slice::from_ref(&phrase_lower), {grep});"));
    let pattern = "for (line_idx, line) in section.lines.iter().enumerate() {\n                let line_lower = line.text.to_lowercase();";
    assert_eq!(source.matches(pattern).count(), 2);
    source.replace(pattern,"for line_idx in filter.hits(&section.index_text) {\n                let line = &section.lines[line_idx]; let line_lower = section.index_text.line(line_idx);")
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let base = engine("8a9923f");
    let fast = engine("8e24533");
    fs::write(out.join("mainline.rs"), base).unwrap();
    fs::write(out.join("cutoff.rs"), &fast).unwrap();
    fs::write(out.join("control.rs"), indexed(&fast, false)).unwrap();
    fs::write(out.join("grep.rs"), indexed(&fast, true)).unwrap();
}
