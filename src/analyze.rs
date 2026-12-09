use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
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
use crate::report::format::fmt;
use crate::scan::{
    WalkedFile, generated_by_content, generated_by_name, is_asset, is_binary, is_test_path, walk,
};
use crate::types::{
    Category, Dependencies, Duplication, ExtensionCount, FileStats, Generated, GitResult, Marker,
    Meta, Report, Skipped, TooLarge,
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
    /// Code lines the repeated-block search may hold; over it, the search is skipped.
    pub duplicate_line_budget: u64,
}

const PROGRESS_EVERY: usize = 250;

enum Outcome {
    Generated(&'static str),
    Unrecognised(String),
    Asset(String),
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

/// Reads and counts one file; `kept` totals the lines fingerprinted so far, across threads.
fn read_file(file: &WalkedFile, opts: &AnalyzeOptions, kept: &AtomicU64) -> io::Result<Outcome> {
    let rel = file.rel.as_str();
    if let Some(reason) = file.generated.or_else(|| generated_by_name(rel)) {
        return Ok(Outcome::Generated(reason));
    }
    let by_name = detect_by_name(rel);
    let ext = extension_of(rel);
    if by_name.is_none() && !ext.is_empty() {
        return Ok(if is_asset(&ext) {
            Outcome::Asset(ext)
        } else {
            Outcome::Unrecognised(ext)
        });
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
        fingerprint: (opts.duplicates
            && programming
            && kept.load(Ordering::Relaxed) <= opts.duplicate_line_budget)
            .then(|| fingerprint(rel, &lines, &counted.kinds))
            .filter(|fp| {
                kept.fetch_add(fp.lines(), Ordering::Relaxed) + fp.lines()
                    <= opts.duplicate_line_budget
            }),
    })
}

/// Extension counts, most files first.
fn by_count(counts: HashMap<String, u64>) -> Vec<ExtensionCount> {
    let mut out: Vec<ExtensionCount> = counts
        .into_iter()
        .map(|(extension, files)| ExtensionCount { extension, files })
        .collect();
    out.sort_by(|a, b| {
        b.files
            .cmp(&a.files)
            .then_with(|| js::locale_cmp(&a.extension, &b.extension))
    });
    out
}

/// Everything the file scan finds, before git history is joined in.
struct Scanned {
    files: Vec<FileStats>,
    markers: Vec<Marker>,
    duplication: Duplication,
    dependencies: Dependencies,
    skipped: Skipped,
}

/// Walks the folder, reads and counts files in parallel, then finds duplicates and dependencies.
/// - File text is dropped as soon as a file is counted.
/// - Files are skipped as assets, unrecognised, too large, binary, generated or unreadable, and each skip is recorded.
fn scan(
    opts: &AnalyzeOptions,
    on_progress: Option<&(dyn Fn(usize, usize) + Sync)>,
    on_stage: Option<&dyn Fn(&str)>,
) -> io::Result<Scanned> {
    let walked = walk(
        &opts.root,
        opts.use_gitignore,
        &opts.excludes,
        &opts.skip_paths,
    )?;

    let total = walked.files.len();
    let done = Mutex::new(0usize);
    let kept = AtomicU64::new(0);
    let outcomes: Vec<Outcome> = walked
        .files
        .par_iter()
        .map(|file| {
            let outcome = read_file(file, opts, &kept).unwrap_or(Outcome::Unreadable);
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
    let mut assets: HashMap<String, u64> = HashMap::new();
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
        assets: Vec::new(),
    };
    for (file, outcome) in walked.files.iter().zip(outcomes) {
        let path = file.rel.clone();
        match outcome {
            Outcome::Generated(reason) => skipped.generated.push(Generated { path, reason }),
            Outcome::Unrecognised(ext) => *unrecognised.entry(ext).or_default() += 1,
            Outcome::Asset(ext) => *assets.entry(ext).or_default() += 1,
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

    hashes.par_sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    let identical_groups = group_identical(&hashes);
    let copies: HashSet<&str> = identical_groups
        .iter()
        .flat_map(|g| g.paths.iter().skip(1).map(String::as_str))
        .collect();
    let reason = if !opts.duplicates {
        Some("turned off with --no-duplicates".to_string())
    } else if kept.into_inner() > opts.duplicate_line_budget {
        fingerprints = Vec::new();
        Some(format!(
            "over {} code lines to compare; leave folders out with --exclude",
            fmt(opts.duplicate_line_budget)
        ))
    } else {
        None
    };
    fingerprints.par_sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    if reason.is_none()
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

    skipped.unrecognised = by_count(unrecognised);
    skipped.assets = by_count(assets);
    skipped.binary.sort_by(|a, b| js::utf16_cmp(a, b));
    skipped
        .too_large
        .sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    skipped
        .generated
        .sort_by(|a, b| js::locale_cmp(&a.path, &b.path));
    skipped.unreadable.sort_by(|a, b| js::utf16_cmp(a, b));

    Ok(Scanned {
        files,
        markers,
        duplication: Duplication {
            analysed_lines: found.analysed_lines,
            duplicated_lines: found.duplicated_lines,
            blocks: found.blocks,
            identical_groups,
            searched: reason.is_none(),
            reason,
        },
        dependencies,
        skipped,
    })
}

/// Analyses a folder and returns the full report.
/// - Git history is read on its own thread while the files are scanned, since neither needs the other.
/// - Churn is matched to the counted files afterwards, in `build_report`.
pub fn analyze(
    opts: &AnalyzeOptions,
    on_progress: Option<&(dyn Fn(usize, usize) + Sync)>,
    on_stage: Option<&dyn Fn(&str)>,
) -> io::Result<Report> {
    let started = Instant::now();
    let now_ms = opts.now_ms.unwrap_or_else(js::now_ms);
    let (scanned, git) = thread::scope(|s| {
        let job = opts.git.then(|| {
            s.spawn(|| {
                read_git(
                    &opts.root,
                    opts.git_max_commits,
                    now_ms.div_euclid(1000),
                    rayon::current_num_threads(),
                )
            })
        });
        let scanned = scan(opts, on_progress, on_stage)?;
        let git = match job {
            None => GitResult::Skipped("turned off with --no-git".into()),
            Some(job) => {
                if !job.is_finished()
                    && let Some(stage) = on_stage
                {
                    stage("Waiting for git history (--no-git skips this)");
                }
                job.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
            }
        };
        io::Result::Ok((scanned, git))
    })?;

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
            generated_at: js::iso_string(now_ms),
            duration_ms: (started.elapsed().as_secs_f64() * 1000.0).round() as u64,
            max_file_size: opts.max_file_size,
            use_gitignore: opts.use_gitignore,
            excludes: opts.excludes.clone(),
        },
        files: scanned.files,
        markers: scanned.markers,
        duplication: scanned.duplication,
        dependencies: scanned.dependencies,
        git,
        skipped: scanned.skipped,
        now_seconds: now_ms.div_euclid(1000),
    }))
}
