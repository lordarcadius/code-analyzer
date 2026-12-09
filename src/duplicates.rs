use std::sync::LazyLock;

use indexmap::IndexMap;
use rayon::prelude::*;
use regex::Regex;
use xxhash_rust::xxh32::xxh32;

use crate::count::CODE;
use crate::js;
use crate::types::{DuplicateBlock, DuplicateLocation, IdenticalGroup};

pub const WINDOW: usize = 6;
const MIN_IDENTICAL_CODE: u64 = 3;
/// Code lines the repeated-block search holds at most: about 20 bytes each, so near 1 GB.
pub const LINE_BUDGET: u64 = 50_000_000;

static IMPORT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CHARS;
    Regex::new(&format!(
        r"^(import|package|using|#include|from[{s}]+[^{s}]+[{s}]+import)(?-u:\b)"
    ))
    .unwrap()
});

pub struct Fingerprint {
    pub path: String,
    /// Two independent 32-bit hashes per kept line, so a window hash has about 53 useful bits.
    a: Vec<u32>,
    b: Vec<u32>,
    line_nos: Vec<u32>,
}

/// Hashes the code lines worth comparing: trimmed, without import lines and lines with no letter or digit.
pub fn fingerprint(path: &str, lines: &[&str], kinds: &[u8]) -> Fingerprint {
    let mut fp = Fingerprint {
        path: path.to_string(),
        a: Vec::new(),
        b: Vec::new(),
        line_nos: Vec::new(),
    };
    for (i, line) in lines.iter().enumerate() {
        if kinds[i] != CODE {
            continue;
        }
        let t = js::trim(line);
        if !t.bytes().any(|c| c.is_ascii_alphanumeric()) || IMPORT_LINE.is_match(t) {
            continue;
        }
        fp.a.push(xxh32(t.as_bytes(), 0));
        fp.b.push(xxh32(t.as_bytes(), 0x9e37_79b9));
        fp.line_nos.push(i as u32 + 1);
    }
    fp
}

impl Fingerprint {
    pub fn lines(&self) -> u64 {
        self.a.len() as u64
    }
}

fn window_hash(fp: &Fingerprint, start: usize) -> u64 {
    let mut x: u32 = 0x811c_9dc5;
    let mut y: u32 = 0x2545_f491;
    for i in start..start + WINDOW {
        x = (x ^ fp.a[i]).wrapping_mul(0x0100_0193);
        y = (y ^ fp.b[i]).wrapping_mul(0x5bd1_e995);
        y ^= y >> 15;
    }
    (u64::from(x & 0x1f_ffff) << 32) + u64::from(y)
}

pub struct FileEntry {
    pub path: String,
    pub hash: u64,
    pub code: u64,
}

/// Groups files with identical content; only files with a few code lines count, so empty stubs are not reported.
pub fn group_identical(files: &[FileEntry]) -> Vec<IdenticalGroup> {
    let mut groups: IndexMap<u64, Vec<&FileEntry>> = IndexMap::new();
    for f in files {
        if f.code >= MIN_IDENTICAL_CODE {
            groups.entry(f.hash).or_default().push(f);
        }
    }
    let mut out: Vec<IdenticalGroup> = groups
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|g| IdenticalGroup {
            code: g[0].code,
            paths: g.iter().map(|f| f.path.clone()).collect(),
        })
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.code * (g.paths.len() as u64 - 1)));
    out
}

pub struct Found {
    pub analysed_lines: u64,
    pub duplicated_lines: u64,
    pub blocks: Vec<DuplicateBlock>,
}

/// Finds runs of at least WINDOW kept lines that appear more than once.
/// - Pass 1 hashes every window and sorts the hashes to find repeated ones.
/// - Pass 2 marks lines covered by a repeated window and merges consecutive repeated windows into runs.
/// - Runs that start with the same window are reported together as one block.
pub fn find_duplicates(fps: &[&Fingerprint]) -> Found {
    let analysed_lines: u64 = fps.iter().map(|fp| fp.a.len() as u64).sum();
    let mut all: Vec<u64> = Vec::with_capacity(
        fps.iter()
            .map(|fp| (fp.a.len() + 1).saturating_sub(WINDOW))
            .sum(),
    );
    for fp in fps {
        for i in 0..(fp.a.len() + 1).saturating_sub(WINDOW) {
            all.push(window_hash(fp, i));
        }
    }
    all.par_sort_unstable();
    let mut kept = 0;
    for i in 1..all.len() {
        if all[i] == all[i - 1] && (kept == 0 || all[kept - 1] != all[i]) {
            all[kept] = all[i];
            kept += 1;
        }
    }
    all.truncate(kept);
    all.shrink_to_fit();
    let repeated = all;

    let mut duplicated_lines = 0u64;
    let mut runs: IndexMap<u64, Vec<(u64, DuplicateLocation)>> = IndexMap::new();
    for fp in fps {
        if fp.a.len() < WINDOW {
            continue;
        }
        let mut marked = vec![false; fp.a.len()];
        let mut run: Option<(usize, u64)> = None;
        let mut close_run = |start: usize, hash: u64, last_window: usize| {
            let end = last_window + WINDOW - 1;
            let location = DuplicateLocation {
                path: fp.path.clone(),
                start: u64::from(fp.line_nos[start]),
                end: u64::from(fp.line_nos[end]),
            };
            runs.entry(hash)
                .or_default()
                .push(((end - start + 1) as u64, location));
        };
        for i in 0..=fp.a.len() - WINDOW {
            let h = window_hash(fp, i);
            if repeated.binary_search(&h).is_ok() {
                if run.is_none() {
                    run = Some((i, h));
                }
                marked[i..i + WINDOW].fill(true);
            } else if let Some((start, hash)) = run.take() {
                close_run(start, hash, i - 1);
            }
        }
        if let Some((start, hash)) = run {
            close_run(start, hash, fp.a.len() - WINDOW);
        }
        duplicated_lines += marked.iter().filter(|&&m| m).count() as u64;
    }

    let mut blocks: Vec<DuplicateBlock> = runs
        .into_values()
        .filter(|list| list.len() > 1)
        .map(|list| DuplicateBlock {
            lines: list.iter().map(|(lines, _)| *lines).min().unwrap_or(0),
            locations: list.into_iter().map(|(_, location)| location).collect(),
        })
        .collect();
    blocks.sort_by_key(|b| std::cmp::Reverse(b.lines * (b.locations.len() as u64 - 1)));
    Found {
        analysed_lines,
        duplicated_lines,
        blocks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::count::count_lines;
    use crate::languages::by_name;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};
    use crate::types::Duplication;

    const BLOCK: [&str; 6] = [
        "const alpha = compute(1);",
        "const beta = alpha * 2;",
        "log(beta);",
        "if (beta > 3) {",
        "notify(alpha);",
        "save(beta);",
    ];

    fn fp(path: &str, lines: &[&str]) -> Fingerprint {
        let counted = count_lines(lines, by_name("TypeScript"));
        fingerprint(path, lines, &counted.kinds)
    }

    fn with<'a>(first: &'a str, middle: &[&'a str], last: &'a str) -> Vec<&'a str> {
        let mut v = vec![first];
        v.extend_from_slice(middle);
        v.push(last);
        v
    }

    fn loc(path: &str, start: u64, end: u64) -> DuplicateLocation {
        DuplicateLocation {
            path: path.into(),
            start,
            end,
        }
    }

    #[test]
    fn window_hash_matches_known_values() {
        let f = fp("a.ts", &BLOCK);
        assert_eq!((f.a[0], f.b[0]), (3_550_897_236, 4_026_987_638));
        assert_eq!(window_hash(&f, 0), 6_679_727_144_917_363);
    }

    #[test]
    fn finds_a_6_line_block_repeated_in_two_files() {
        let a = fp("a.ts", &with("start();", &BLOCK, "end();"));
        let b = fp("b.ts", &with("other();", &BLOCK, "finish();"));
        let r = find_duplicates(&[&a, &b]);
        assert_eq!(
            r.blocks,
            [DuplicateBlock {
                lines: 6,
                locations: vec![loc("a.ts", 2, 7), loc("b.ts", 2, 7)]
            }]
        );
        assert_eq!(r.duplicated_lines, 12);
        assert_eq!(r.analysed_lines, 16);
    }

    #[test]
    fn does_not_report_a_5_line_block() {
        let a = fp("a.ts", &with("start();", &BLOCK[..5], "end();"));
        let b = fp("b.ts", &with("other();", &BLOCK[..5], "finish();"));
        let r = find_duplicates(&[&a, &b]);
        assert!(r.blocks.is_empty());
        assert_eq!(r.duplicated_lines, 0);
    }

    #[test]
    fn ignores_blank_comment_import_and_brace_only_lines_when_comparing() {
        let noisy = [
            "import { x } from './x';",
            BLOCK[0],
            "",
            BLOCK[1],
            "// note",
            BLOCK[2],
            "}",
            BLOCK[3],
            "});",
            BLOCK[4],
            BLOCK[5],
        ];
        let a = fp("a.ts", &noisy);
        let b = fp("b.ts", &BLOCK);
        let r = find_duplicates(&[&a, &b]);
        assert_eq!(r.blocks.len(), 1);
        assert_eq!(
            r.blocks[0].locations,
            [loc("a.ts", 2, 11), loc("b.ts", 1, 6)]
        );
    }

    #[test]
    fn groups_identical_files_and_leaves_out_near_empty_ones() {
        let entry = |path: &str, hash, code| FileEntry {
            path: path.into(),
            hash,
            code,
        };
        let groups = group_identical(&[
            entry("a.ts", 1, 10),
            entry("b.ts", 1, 10),
            entry("c.ts", 2, 10),
            entry("x/__init__.py", 3, 0),
            entry("y/__init__.py", 3, 0),
        ]);
        assert_eq!(
            groups,
            [IdenticalGroup {
                code: 10,
                paths: vec!["a.ts".into(), "b.ts".into()]
            }]
        );
    }

    #[test]
    fn no_duplicates_turns_off_the_block_search_but_still_groups_identical_files() {
        let root = temp_dir();
        let text = format!("{}\n", BLOCK.join("\n"));
        write_tree(
            root.path(),
            &[
                ("a.ts", &format!("start();\n{text}")),
                ("b.ts", &format!("other();\n{text}")),
                ("c.ts", &text),
                ("copy/c.ts", &text),
            ],
        );
        let on = analyze_dir(root.path(), |_| {});
        assert!(on.duplication.searched);
        assert!(!on.duplication.blocks.is_empty());
        let off = analyze_dir(root.path(), |o| o.duplicates = false);
        assert_eq!(
            off.duplication,
            Duplication {
                analysed_lines: 0,
                duplicated_lines: 0,
                blocks: vec![],
                identical_groups: vec![IdenticalGroup {
                    code: 6,
                    paths: vec!["c.ts".into(), "copy/c.ts".into()]
                }],
                searched: false,
                reason: Some("turned off with --no-duplicates".into()),
            }
        );
    }

    #[test]
    fn skips_the_block_search_over_the_line_budget_but_still_finds_identical_files() {
        let root = temp_dir();
        let text = format!("{}\ndone(alpha, beta);\n", BLOCK.join("\n"));
        write_tree(
            root.path(),
            &[
                ("a.ts", &format!("start();\n{text}")),
                ("b.ts", &text),
                ("copy/b.ts", &text),
            ],
        );
        let at = analyze_dir(root.path(), |o| o.duplicate_line_budget = 22);
        assert!(at.duplication.searched);
        let over = analyze_dir(root.path(), |o| o.duplicate_line_budget = 21);
        assert!(!over.duplication.searched);
        assert_eq!(over.duplication.analysed_lines, 0);
        assert_eq!(
            over.duplication.reason.as_deref(),
            Some("over 21 code lines to compare; leave folders out with --exclude")
        );
        assert_eq!(over.duplication.identical_groups.len(), 1);
    }

    #[test]
    fn identical_copies_are_reported_once_not_again_as_repeated_blocks() {
        let root = temp_dir();
        let text = format!("{}\ndone(alpha, beta);\n", BLOCK.join("\n"));
        write_tree(root.path(), &[("a.ts", &text), ("copy/a.ts", &text)]);
        let r = analyze_dir(root.path(), |_| {});
        assert_eq!(
            r.duplication.identical_groups,
            [IdenticalGroup {
                code: 7,
                paths: vec!["a.ts".into(), "copy/a.ts".into()]
            }]
        );
        assert!(r.duplication.blocks.is_empty());
    }
}
