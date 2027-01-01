use std::{env, fs, path::PathBuf, process::Command};

fn source(commit: &str, path: &str) -> String {
    let out = Command::new("git")
        .args(["show", &format!("{commit}:src/{path}.rs")])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "fetch commit {commit} before building"
    );
    String::from_utf8(out.stdout).unwrap()
}

fn main() {
    let dest = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (commit, file) in [("8a9923f", "base.rs"), ("9ac9920", "local.rs")] {
        fs::write(dest.join(file), source(commit, "search")).unwrap();
    }
    let book = source("8a9923f", "book_manager");
    let start = book.find("fn parse_calibre_opf(").unwrap();
    let end = book[start..].find("\n    }").unwrap();
    fs::write(dest.join("metadata.rs"), &book[start..start + end + 6]).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
