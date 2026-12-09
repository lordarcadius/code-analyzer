//! What the Markdown and PDF summaries say, as blocks that each writer lays out its own way.

use std::collections::BTreeMap;

use crate::js;
use crate::report::by_name;
use crate::report::format::{bytes, date, fmt, pct, ratio};
use crate::types::{ExcludeReason, FileStats, GitResult, MarkerKind, Report, Severity};

/// Rows per table; the JSON output has every row.
pub const ROWS: usize = 10;
const FEW_ROWS: usize = 5;
const LOCATIONS_SHOWN: usize = 3;

pub enum Block {
    Heading(String),
    Text(String),
    Items(Vec<Item>),
    Table(Table),
}

pub struct Item {
    pub label: &'static str,
    pub text: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Path,
}

pub struct Table {
    pub columns: Vec<(&'static str, Kind)>,
    pub rows: Vec<Vec<String>>,
    /// Rows before the cap; more than `rows.len()` means some were left out.
    pub total: usize,
}

pub struct Summary {
    pub title: String,
    pub facts: Vec<String>,
    pub blocks: Vec<Block>,
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", fmt(n), if n == 1 { one } else { many })
}

fn sentence(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn table<T>(
    items: &[T],
    cap: usize,
    columns: Vec<(&'static str, Kind)>,
    row: impl Fn(&T) -> Vec<String>,
) -> Block {
    Block::Table(Table {
        columns,
        rows: items.iter().take(cap).map(row).collect(),
        total: items.len(),
    })
}

fn heading(blocks: &mut Vec<Block>, title: &str) {
    blocks.push(Block::Heading(title.into()));
}

fn text(blocks: &mut Vec<Block>, value: impl Into<String>) {
    blocks.push(Block::Text(value.into()));
}

/// The report in short: each section's key numbers, what they mean and the top rows of its tables.
pub fn summarise(r: &Report) -> Summary {
    let mut b = Vec::new();
    let t = &r.totals;
    let m = &r.meta;

    let mut facts = vec![m.root.clone()];
    if let GitResult::Ok(g) = &r.git
        && let Some(branch) = g.branch.as_deref().filter(|b| !b.is_empty())
    {
        facts.push(format!("Branch {branch}"));
    }
    facts.push(format!(
        "{} UTC",
        m.generated_at
            .get(..16)
            .unwrap_or(&m.generated_at)
            .replacen('T', " ", 1)
    ));
    facts.push(format!("{} {}", m.tool, m.version));

    heading(&mut b, "Look at first");
    if r.insights.is_empty() {
        text(&mut b, "Nothing stands out.");
    } else {
        b.push(Block::Items(
            r.insights
                .iter()
                .map(|i| Item {
                    label: match i.severity {
                        Severity::Warn => "Warning",
                        Severity::Info => "Note",
                    },
                    text: format!("{}. {}", i.title, i.detail),
                    paths: i.paths.clone(),
                })
                .collect(),
        ));
    }

    heading(&mut b, "At a glance");
    let tests = &r.tests;
    let d = &r.duplication;
    let mut glance = vec![
        vec!["Files counted".into(), fmt(t.files)],
        vec!["Lines".into(), fmt(t.lines)],
        vec!["Code lines".into(), fmt(t.code)],
        vec!["Comment lines".into(), fmt(t.comment)],
        vec!["Blank lines".into(), fmt(t.blank)],
        vec!["Languages".into(), fmt(r.languages.len() as u64)],
        vec![
            "Test code".into(),
            pct(ratio(tests.test_code, tests.test_code + tests.other_code)),
        ],
        vec![
            "Repeated code".into(),
            if d.searched {
                pct(ratio(d.duplicated_lines, d.analysed_lines))
            } else {
                "not searched".into()
            },
        ],
        vec![
            "TODO and FIXME notes".into(),
            fmt(r.markers.items.len() as u64),
        ],
        vec![
            "Dependencies".into(),
            fmt(r.dependencies.dependencies.len() as u64),
        ],
    ];
    if let GitResult::Ok(g) = &r.git {
        glance.push(vec!["Commits".into(), fmt(g.total_commits)]);
    }
    b.push(table(
        &glance,
        glance.len(),
        vec![("Measure", Kind::Text), ("Value", Kind::Number)],
        Clone::clone,
    ));
    text(
        &mut b,
        "Code lines have code on them, even with a comment after it. Comment lines hold only comments. Blank lines are empty or only spaces.",
    );

    heading(&mut b, "Languages");
    text(
        &mut b,
        "Code lines by language. Share is the part of all programming and markup code; data and docs files have none.",
    );
    b.push(table(
        &r.languages,
        ROWS,
        vec![
            ("Language", Kind::Text),
            ("Kind", Kind::Text),
            ("Files", Kind::Number),
            ("Code", Kind::Number),
            ("Comments", Kind::Number),
            ("Share", Kind::Number),
        ],
        |l| {
            vec![
                l.name.into(),
                l.category.label().into(),
                fmt(l.files),
                fmt(l.code),
                fmt(l.comment),
                l.share.map(pct).unwrap_or_default(),
            ]
        },
    ));

    heading(&mut b, "Folders");
    if r.tree.children.is_empty() {
        text(&mut b, "All files sit in the top folder.");
    } else {
        text(&mut b, "Top-level folders by code lines.");
        b.push(table(
            &r.tree.children,
            ROWS,
            vec![
                ("Folder", Kind::Path),
                ("Files", Kind::Number),
                ("Code", Kind::Number),
                ("Main language", Kind::Text),
            ],
            |n| {
                vec![
                    n.path.clone(),
                    fmt(n.files),
                    fmt(n.code),
                    n.languages
                        .iter()
                        .max_by_key(|(_, code)| **code)
                        .map(|(name, _)| name.to_string())
                        .unwrap_or_default(),
                ]
            },
        ));
    }

    heading(&mut b, "Largest files");
    let source: Vec<&FileStats> = r.files.iter().filter(|f| f.category.is_source()).collect();
    b.push(table(
        &source,
        ROWS,
        vec![
            ("File", Kind::Path),
            ("Language", Kind::Text),
            ("Code", Kind::Number),
            ("Complexity", Kind::Number),
        ],
        |f| {
            vec![
                f.path.clone(),
                f.language.into(),
                fmt(f.code),
                fmt(f.complexity),
            ]
        },
    ));

    let c = &r.complexity;
    heading(&mut b, "Complexity");
    text(
        &mut b,
        format!(
            "Decision points (if, loops, case, catch, && and ||), estimated from keywords in programming files: {} per 1,000 code lines.",
            js::to_fixed(c.per1k, 1)
        ),
    );
    if !c.top.is_empty() {
        b.push(table(
            &c.top,
            ROWS,
            vec![
                ("File", Kind::Path),
                ("Complexity", Kind::Number),
                ("Code", Kind::Number),
            ],
            |f| vec![f.path.clone(), fmt(f.complexity), fmt(f.code)],
        ));
    }
    if !c.hotspots.is_empty() {
        text(
            &mut b,
            "Hotspots are complex files that also change often: complexity times commits.",
        );
        b.push(table(
            &c.hotspots,
            ROWS,
            vec![
                ("File", Kind::Path),
                ("Complexity", Kind::Number),
                ("Commits", Kind::Number),
            ],
            |h| vec![h.path.clone(), fmt(h.complexity), fmt(h.commits)],
        ));
    }

    heading(&mut b, "Tests");
    if tests.by_language.is_empty() {
        text(&mut b, "No programming files were found.");
    } else {
        text(
            &mut b,
            format!(
                "{} with {} code lines: {} of programming code. Test files are found by path and name, such as test/ folders and *.test.* or *Test.kt files.",
                plural(tests.test_files, "test file", "test files"),
                fmt(tests.test_code),
                pct(ratio(tests.test_code, tests.test_code + tests.other_code))
            ),
        );
        b.push(table(
            &tests.by_language,
            ROWS,
            vec![
                ("Language", Kind::Text),
                ("Test files", Kind::Number),
                ("Test code", Kind::Number),
                ("Other code", Kind::Number),
            ],
            |x| {
                vec![
                    x.language.into(),
                    fmt(x.test_files),
                    fmt(x.test_code),
                    fmt(x.other_code),
                ]
            },
        ));
    }

    heading(&mut b, "Duplication");
    if d.searched {
        text(
            &mut b,
            format!(
                "Runs of 6 or more matching code lines in programming files: {} of {} compared lines ({}).",
                fmt(d.duplicated_lines),
                fmt(d.analysed_lines),
                pct(ratio(d.duplicated_lines, d.analysed_lines))
            ),
        );
        if !d.blocks.is_empty() {
            b.push(table(
                &d.blocks,
                FEW_ROWS,
                vec![
                    ("Lines", Kind::Number),
                    ("Copies", Kind::Number),
                    ("Where", Kind::Path),
                ],
                |x| {
                    let places: Vec<String> = x
                        .locations
                        .iter()
                        .map(|l| format!("{}:{}-{}", l.path, l.start, l.end))
                        .collect();
                    vec![fmt(x.lines), fmt(x.locations.len() as u64), some(&places)]
                },
            ));
        }
    } else {
        text(
            &mut b,
            format!(
                "The repeated-block search did not run: {}.",
                d.reason.as_deref().unwrap_or_default()
            ),
        );
    }
    if !d.identical_groups.is_empty() {
        text(
            &mut b,
            format!(
                "{}: files with exactly the same content.",
                plural(
                    d.identical_groups.len() as u64,
                    "group of identical files",
                    "groups of identical files"
                )
            ),
        );
        b.push(table(
            &d.identical_groups,
            FEW_ROWS,
            vec![
                ("Code lines", Kind::Number),
                ("Copies", Kind::Number),
                ("Files", Kind::Path),
            ],
            |g| vec![fmt(g.code), fmt(g.paths.len() as u64), some(&g.paths)],
        ));
    }

    heading(&mut b, "TODO and FIXME notes");
    let mk = &r.markers;
    if mk.items.is_empty() {
        text(&mut b, "No TODO, FIXME, HACK or XXX comments were found.");
    } else {
        let counts: Vec<String> = MarkerKind::ALL
            .iter()
            .filter(|&&k| mk.counts.get(k) > 0)
            .map(|&k| format!("{} {}", k.as_str(), fmt(mk.counts.get(k))))
            .collect();
        text(&mut b, format!("{}.", sentence(&counts)));
        let mut items: Vec<_> = mk.items.iter().collect();
        items.sort_by_key(|x| matches!(x.kind, MarkerKind::Todo | MarkerKind::Xxx));
        b.push(table(
            &items,
            ROWS,
            vec![
                ("Note", Kind::Text),
                ("Where", Kind::Path),
                ("Text", Kind::Text),
            ],
            |x| {
                vec![
                    x.kind.as_str().into(),
                    format!("{}:{}", x.path, x.line),
                    x.text.clone(),
                ]
            },
        ));
    }

    heading(&mut b, "Dependencies");
    let deps = &r.dependencies;
    if deps.manifests.is_empty() {
        text(&mut b, "No manifests were found.");
    } else {
        text(
            &mut b,
            format!(
                "{} in {}, read from the files. Nothing is looked up online, so versions are shown as written.",
                plural(deps.dependencies.len() as u64, "dependency", "dependencies"),
                plural(deps.manifests.len() as u64, "manifest", "manifests")
            ),
        );
        b.push(table(
            &deps.manifests,
            ROWS,
            vec![
                ("Manifest", Kind::Path),
                ("Ecosystem", Kind::Text),
                ("Dependencies", Kind::Number),
                ("Problem", Kind::Text),
            ],
            |x| {
                vec![
                    x.path.clone(),
                    x.ecosystem.into(),
                    fmt(x.count),
                    x.error.clone().unwrap_or_default(),
                ]
            },
        ));
    }
    if !deps.tooling.is_empty() {
        let names: Vec<String> = deps.tooling.iter().map(|x| x.name.to_string()).collect();
        text(
            &mut b,
            format!("Build, package and CI tools: {}.", sentence(&names)),
        );
    }

    heading(&mut b, "Git");
    match &r.git {
        GitResult::Skipped(reason) => text(&mut b, format!("Not read: {reason}.")),
        GitResult::Ok(g) => {
            let people = by_name(&g.contributors);
            let range = if g.limit > 0 && g.commits_analysed >= g.limit {
                format!(
                    "The newest {} of {} commits, without merges.",
                    fmt(g.commits_analysed),
                    fmt(g.total_commits)
                )
            } else {
                format!(
                    "{} without merges.",
                    plural(g.total_commits, "commit", "commits")
                )
            };
            text(
                &mut b,
                format!(
                    "{range} First commit {}, last commit {}. {} in the last 30 days and {} in the last 90, by {} in the last 90 days.",
                    date(g.first_commit),
                    date(g.last_commit),
                    plural(g.last30, "commit", "commits"),
                    fmt(g.last90),
                    plural(g.active_authors90, "person", "people")
                ),
            );
            b.push(table(
                &people,
                FEW_ROWS,
                vec![
                    ("Contributor", Kind::Text),
                    ("Commits", Kind::Number),
                    ("Last commit", Kind::Text),
                ],
                |p| vec![p.name.clone(), fmt(p.commits), date(p.last)],
            ));
            if !g.churn.is_empty() {
                text(&mut b, "Most changed files that are still counted.");
                b.push(table(
                    &g.churn,
                    ROWS,
                    vec![("File", Kind::Path), ("Commits", Kind::Number)],
                    |f| vec![f.path.clone(), fmt(f.commits)],
                ));
            }
        }
    }

    heading(&mut b, "Not counted");
    let s = &r.skipped;
    let mut reasons: BTreeMap<&str, u64> = BTreeMap::new();
    for g in &s.generated {
        *reasons.entry(g.reason).or_default() += 1;
    }
    let by_reason = |reason: ExcludeReason| {
        s.excluded_dirs
            .iter()
            .filter(|x| x.reason == reason)
            .count() as u64
    };
    let ext_list = |list: &[crate::types::ExtensionCount]| {
        let shown: Vec<String> = list
            .iter()
            .take(FEW_ROWS)
            .map(|e| format!("{} {}", e.extension, fmt(e.files)))
            .collect();
        shown.join(", ")
    };
    let assets: u64 = s.assets.iter().map(|e| e.files).sum();
    let unrecognised: u64 = s.unrecognised.iter().map(|e| e.files).sum();
    let lines: Vec<String> = [
        (!s.excluded_dirs.is_empty()).then(|| {
            let parts: Vec<String> = [
                (
                    ExcludeReason::Default,
                    "always left out, such as node_modules and build",
                ),
                (ExcludeReason::Gitignore, "in .gitignore"),
                (ExcludeReason::Exclude, "matched by --exclude"),
            ]
            .into_iter()
            .filter(|(r, _)| by_reason(*r) > 0)
            .map(|(r, what)| format!("{} {what}", fmt(by_reason(r))))
            .collect();
            format!(
                "{}: {}",
                plural(s.excluded_dirs.len() as u64, "folder", "folders"),
                sentence(&parts)
            )
        }),
        (s.gitignored_files > 0).then(|| {
            format!(
                "{} in .gitignore",
                plural(s.gitignored_files, "file", "files")
            )
        }),
        (s.excluded_files > 0).then(|| {
            format!(
                "{} matched by --exclude",
                plural(s.excluded_files, "file", "files")
            )
        }),
        (!s.generated.is_empty()).then(|| {
            let parts: Vec<String> = reasons
                .iter()
                .map(|(r, n)| format!("{} {r}", fmt(*n)))
                .collect();
            format!(
                "{}: {}",
                plural(
                    s.generated.len() as u64,
                    "generated file",
                    "generated files"
                ),
                sentence(&parts)
            )
        }),
        (assets > 0).then(|| {
            format!(
                "{} (images, fonts, media, archives, documents): {}",
                plural(assets, "asset file", "asset files"),
                ext_list(&s.assets)
            )
        }),
        (unrecognised > 0).then(|| {
            format!(
                "{} of unrecognised types: {}",
                plural(unrecognised, "file", "files"),
                ext_list(&s.unrecognised)
            )
        }),
        (!s.binary.is_empty())
            .then(|| plural(s.binary.len() as u64, "binary file", "binary files")),
        (!s.too_large.is_empty()).then(|| {
            format!(
                "{} over {} (raise it with --max-file-size)",
                plural(s.too_large.len() as u64, "file", "files"),
                bytes(m.max_file_size)
            )
        }),
        (!s.unreadable.is_empty()).then(|| {
            plural(
                s.unreadable.len() as u64,
                "unreadable path",
                "unreadable paths",
            )
        }),
        (s.symlinks > 0).then(|| {
            format!(
                "{}, not followed",
                plural(s.symlinks, "symlink", "symlinks")
            )
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    if lines.is_empty() {
        text(&mut b, "Nothing was left out.");
    } else {
        b.push(Block::Items(
            lines
                .into_iter()
                .map(|text| Item {
                    label: "",
                    text,
                    paths: Vec::new(),
                })
                .collect(),
        ));
    }

    Summary {
        title: format!("{}: code report", m.name),
        facts,
        blocks: b,
    }
}

/// The first few entries, then "and N more".
fn some(values: &[String]) -> String {
    let shown = values[..values.len().min(LOCATIONS_SHOWN)].join(", ");
    match values.len().saturating_sub(LOCATIONS_SHOWN) {
        0 => shown,
        rest => format!("{shown} and {} more", fmt(rest as u64)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};

    #[test]
    fn largest_files_lists_only_programming_and_markup_files() {
        let root = temp_dir();
        let big_json = format!("[\n{}0\n]\n", "1,\n".repeat(50));
        write_tree(
            root.path(),
            &[
                ("fixture.json", big_json.as_str()),
                ("src/a.ts", "const a = 1;\nconst b = 2;\n"),
                ("page.html", "<p>hi</p>\n"),
            ],
        );
        let blocks = summarise(&analyze_dir(root.path(), |_| {})).blocks;
        let at = blocks
            .iter()
            .position(|b| matches!(b, Block::Heading(h) if h == "Largest files"))
            .expect("a Largest files heading");
        let Block::Table(t) = &blocks[at + 1] else {
            panic!("no table after Largest files")
        };
        let paths: Vec<&str> = t.rows.iter().map(|row| row[0].as_str()).collect();
        assert_eq!(paths, ["src/a.ts", "page.html"]);
        assert_eq!(t.total, 2);
    }
}
