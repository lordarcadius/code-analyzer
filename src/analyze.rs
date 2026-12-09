use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use rayon::prelude::*;
use xxhash_rust::xxh3::xxh3_64;

use crate::aggregate::{AggregateInput, build_report};
use crate::count::{count_lines, split_lines};
use crate::dependencies::read_dependencies;
use crate::duplicates::{FileEntry, Fingerprint, find_duplicates, fingerprint, group_identical};
use crate::git::read_git;
use crate::js;
use crate::languages::{detect_by_name, detect_by_shebang, extension_of};
use crate::scan::{
    WalkedFile, generated_by_content, generated_by_name, is_binary, is_test_path, walk,
};
use crate::types::{
    Category, Duplication, FileStats, Generated, GitResult, Marker, Meta, Report, Skipped,
    TooLarge, Unrecognised,
};

pub struct AnalyzeOptions {
    pub root: PathBuf,
    pub use_gitignore: bool,
    pub excludes: Vec<String>,
    pub max_file_size: u64,
    pub duplicates: bool,
    pub git: bool,
    pub git_max_commits: u64,
    /// Absolute paths never to report, such as the report file itself.
    pub skip_paths: Vec<PathBuf>,
    /// The time the report is made, in milliseconds since 1970; the clock when None.
    pub now_ms: Option<i64>,
}

const PROGRESS_EVERY: usize = 250;

enum Outcome {
    Generated(&'static str),
    Unrecognised(String),
    TooLarge(u64),
    Binary,
    Unreadable,
    Counted {
        stats: FileStats,
        markers: Vec<Marker>,
        hash: u64,
        fingerprint: Option<Fingerprint>,
    },
}

fn read_file(file: &WalkedFile, opts: &AnalyzeOptions) -> io::Result<Outcome> {
    let rel = file.rel.as_str();
    if let Some(reason) = generated_by_name(rel) {
        return Ok(Outcome::Generated(reason));
    }
    let by_name = detect_by_name(rel);
    let ext = extension_of(rel);
    if by_name.is_none() && !ext.is_empty() {
        return Ok(Outcome::Unrecognised(ext));
    }
    let size = fs::metadata(&file.abs)?.len();
    if size > opts.max_file_size {
        return Ok(Outcome::TooLarge(size));
    }
    let bytes = fs::read(&file.abs)?;
    if is_binary(&bytes) {
        return Ok(Outcome::Binary);
    }
    let text = js::decode_text(&bytes);
    let lines = split_lines(&text);
    let Some(lang) = by_name.or_else(|| detect_by_shebang(lines.first().copied().unwrap_or("")))
    else {
        return Ok(Outcome::Unrecognised("(no extension)".into()));
    };
    if let Some(reason) = generated_by_content(&lines, bytes.len()) {
        return Ok(Outcome::Generated(reason));
    }
    let counted = count_lines(&lines, lang);
    let programming = lang.category == Category::Programming;
    Ok(Outcome::Counted {
        stats: FileStats {
            path: rel.to_string(),
            language: lang.name,
            category: lang.category,
            bytes: bytes.len() as u64,
            lines: lines.len() as u64,
            code: counted.code,
            comment: counted.comment,
            blank: counted.blank,
            complexity: if programming { counted.complexity } else { 0 },
            is_test: is_test_path(rel),
        },
        markers: counted
            .markers
            .into_iter()
            .map(|m| Marker {
                path: rel.to_string(),
                line: m.line,
                kind: m.kind,
                text: m.text,
            })
            .collect(),
        hash: xxh3_64(&bytes),
        fingerprint: (opts.duplicates && programming)
            .then(|| fingerprint(rel, &lines, &counted.kinds)),
    })
}

/// Analyses a folder and returns the full report.
/// - Walks the folder, then reads and counts files in parallel; file text is dropped after counting.
/// - Files are skipped as unrecognised, too large, binary, generated or unreadable, and each skip is recorded.
/// - Duplicates, dependencies and git history are computed after all files are counted.
pub fn analyze(
    opts: &AnalyzeOptions,
    on_progress: Option<&(dyn Fn(usize, usize) + Sync)>,
    on_stage: Option<&dyn Fn(&str)>,
) -> io::Result<Report> {
    let started = Instant::now();
    let walked = walk(
        &opts.root,
        opts.use_gitignore,
        &opts.excludes,
        &opts.skip_paths,
    )?;

    let total = walked.files.len();
    let done = Mutex::new(0usize);
    let outcomes: Vec<Outcome> = walked
        .files
        .par_iter()
        .map(|file| {
            let outcome = read_file(file, opts).unwrap_or(Outcome::Unreadable);
            let mut done = done.lock().unwrap_or_else(|e| e.into_inner());
            *done += 1;
            if let Some(report) = on_progress
                && (done.is_multiple_of(PROGRESS_EVERY) || *done == total)
            {
                report(*done, total);
            }
            outcome
        })
        .collect();

    let mut files = Vec::new();
    let mut markers = Vec::new();
    let mut fingerprints = Vec::new();
    let mut hashes = Vec::new();
    let mut unrecognised: HashMap<String, u64> = HashMap::new();
    let mut skipped = Skipped {
        excluded_dirs: walked.excluded_dirs,
        excluded_files: walked.excluded_files,
        gitignored_files: walked.gitignored_files,
        symlinks: walked.symlinks,
        binary: Vec::new(),
        too_large: Vec::new(),
        generated: Vec::new(),
        unreadable: walked.unreadable,
        unrecognised: Vec::new(),
    };
    for (file, outcome) in walked.files.iter().zip(outcomes) {
        let path = file.rel.clone();
        match outcome {
            Outcome::Generated(reason) => skipped.generated.push(Generated { path, reason }),
            Outcome::Unrecognised(ext) => *unrecognised.entry(ext).or_default() += 1,
            Outcome::TooLarge(bytes) => skipped.too_large.push(TooLarge { path, bytes }),
            Outcome::Binary => skipped.binary.push(path),
            Outcome::Unreadable => skipped.unreadable.push(path),
            Outcome::Counted {
                stats,
                markers: found,
                hash,
                fingerprint,
            } => {
                hashes.push(FileEntry {
                    path,
                    hash,
                    code: stats.code,
                });
                files.push(stats);
                markers.extend(found);
                fingerprints.extend(fingerprint);
            }
        }
    }

    hashes.sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    let identical_groups = group_identical(&hashes);
    let copies: HashSet<&str> = identical_groups
        .iter()
        .flat_map(|g| g.paths.iter().skip(1).map(String::as_str))
        .collect();
    fingerprints.sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    if opts.duplicates
        && let Some(stage) = on_stage
    {
        stage("Looking for repeated code (--no-duplicates skips this)");
    }
    let compared: Vec<&Fingerprint> = fingerprints
        .iter()
        .filter(|fp| !copies.contains(fp.path.as_str()))
        .collect();
    let found = find_duplicates(&compared);
    drop(compared);
    drop(fingerprints);

    let dependencies = read_dependencies(&walked.files);
    if opts.git
        && let Some(stage) = on_stage
    {
        stage("Reading git history (--no-git skips this)");
    }
    let git = if opts.git {
        read_git(
            &opts.root,
            opts.git_max_commits,
            opts.now_ms.unwrap_or_else(js::now_ms).div_euclid(1000),
        )
    } else {
        GitResult::Skipped("turned off with --no-git".into())
    };

    let mut unrecognised: Vec<Unrecognised> = unrecognised
        .into_iter()
        .map(|(extension, files)| Unrecognised { extension, files })
        .collect();
    unrecognised.sort_by(|a, b| {
        b.files
            .cmp(&a.files)
            .then_with(|| js::locale_cmp(&a.extension, &b.extension))
    });
    skipped.unrecognised = unrecognised;
    skipped.binary.sort_by(|a, b| js::utf16_cmp(a, b));
    skipped
        .too_large
        .sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    skipped
        .generated
        .sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    skipped.unreadable.sort_by(|a, b| js::utf16_cmp(a, b));

    let root = opts.root.to_string_lossy().into_owned();
    let name = opts
        .root
        .file_name()
        .map_or_else(|| root.clone(), |n| n.to_string_lossy().into_owned());
    Ok(build_report(AggregateInput {
        meta: Meta {
            tool: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            root,
            name,
            generated_at: js::iso_string(opts.now_ms.unwrap_or_else(js::now_ms)),
            duration_ms: (started.elapsed().as_secs_f64() * 1000.0).round() as u64,
            max_file_size: opts.max_file_size,
            use_gitignore: opts.use_gitignore,
            excludes: opts.excludes.clone(),
        },
        files,
        markers,
        duplication: Duplication {
            analysed_lines: found.analysed_lines,
            duplicated_lines: found.duplicated_lines,
            blocks: found.blocks,
            identical_groups,
            searched: opts.duplicates,
        },
        dependencies,
        git,
        skipped,
    }))
}
