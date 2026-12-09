use std::fs;
use std::path::Path;

use tempfile::TempDir;

use crate::analyze::{AnalyzeOptions, analyze};
use crate::types::Report;

pub fn temp_dir() -> TempDir {
    tempfile::Builder::new()
        .prefix("code-analyzer-test-")
        .tempdir()
        .expect("a temporary folder")
}

pub fn write_tree(root: &Path, files: &[(&str, &str)]) {
    for (rel, content) in files {
        let abs = root.join(rel);
        fs::create_dir_all(abs.parent().expect("a file has a parent folder")).unwrap();
        fs::write(abs, content).unwrap();
    }
}

pub fn analyze_dir(root: &Path, configure: impl FnOnce(&mut AnalyzeOptions)) -> Report {
    let mut opts = AnalyzeOptions {
        root: root.to_path_buf(),
        use_gitignore: true,
        excludes: Vec::new(),
        max_file_size: 1024 * 1024,
        duplicates: true,
        git: false,
        git_max_commits: 10000,
        skip_paths: Vec::new(),
        now_ms: None,
        duplicate_line_budget: crate::duplicates::LINE_BUDGET,
    };
    configure(&mut opts);
    analyze(&opts, None, None).expect("the folder can be analysed")
}
