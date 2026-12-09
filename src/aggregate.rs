use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use rayon::prelude::*;

use crate::insights::find_insights;
use crate::js;
use crate::types::{
    Category, Complexity, Dependencies, DirNode, Duplication, FileStats, GitResult, Hotspot,
    LanguageStats, Marker, MarkerCounts, Markers, Meta, Report, SCHEMA_VERSION, Skipped, TestRow,
    Tests, Totals,
};

const TOP_COUNT: usize = 20;

fn language_stats(files: &[FileStats]) -> (Vec<LanguageStats>, u64) {
    let mut map: IndexMap<&'static str, LanguageStats> = IndexMap::new();
    for f in files {
        let s = map.entry(f.language).or_insert_with(|| LanguageStats {
            name: f.language,
            category: f.category,
            files: 0,
            lines: 0,
            code: 0,
            comment: 0,
            blank: 0,
            share: None,
        });
        s.files += 1;
        s.lines += f.lines;
        s.code += f.code;
        s.comment += f.comment;
        s.blank += f.blank;
    }
    let mut languages: Vec<LanguageStats> = map.into_values().collect();
    languages.sort_by(|a, b| {
        b.code
            .cmp(&a.code)
            .then(b.lines.cmp(&a.lines))
            .then_with(|| js::locale_cmp(a.name, b.name))
    });
    let source_code: u64 = languages
        .iter()
        .filter(|l| l.category.is_source())
        .map(|l| l.code)
        .sum();
    for l in &mut languages {
        if l.category.is_source() {
            l.share = Some(if source_code == 0 {
                0.0
            } else {
                l.code as f64 / source_code as f64
            });
        }
    }
    (languages, source_code)
}

fn dir_node(name: &str, path: &str) -> DirNode {
    DirNode {
        name: name.into(),
        path: path.into(),
        files: 0,
        lines: 0,
        code: 0,
        languages: IndexMap::new(),
        children: Vec::new(),
    }
}

fn add_file(node: &mut DirNode, f: &FileStats) {
    node.files += 1;
    node.lines += f.lines;
    node.code += f.code;
    *node.languages.entry(f.language).or_insert(0) += f.code;
}

/// Nests the flat nodes under their parents, each folder's children sorted by code lines.
fn nest(nodes: &mut [Option<DirNode>], children: &[Vec<usize>], i: usize) -> DirNode {
    let mut node = nodes[i].take().expect("each folder is nested once");
    node.children = children[i]
        .iter()
        .map(|&c| nest(nodes, children, c))
        .collect();
    node.children.sort_by(|a, b| {
        b.code
            .cmp(&a.code)
            .then_with(|| js::locale_cmp(&a.name, &b.name))
    });
    node
}

fn build_tree(root_name: &str, files: &[FileStats]) -> DirNode {
    let mut nodes = vec![dir_node(root_name, "")];
    let mut children: Vec<Vec<usize>> = vec![Vec::new()];
    let mut index: HashMap<String, usize> = HashMap::new();
    for f in files {
        add_file(&mut nodes[0], f);
        let mut parent = 0;
        for (end, _) in f.path.match_indices('/') {
            let path = &f.path[..end];
            let i = match index.get(path) {
                Some(&i) => i,
                None => {
                    let name = &path[path.rfind('/').map_or(0, |s| s + 1)..];
                    nodes.push(dir_node(name, path));
                    children.push(Vec::new());
                    children[parent].push(nodes.len() - 1);
                    index.insert(path.to_string(), nodes.len() - 1);
                    nodes.len() - 1
                }
            };
            add_file(&mut nodes[i], f);
            parent = i;
        }
    }
    let mut nodes: Vec<Option<DirNode>> = nodes.into_iter().map(Some).collect();
    nest(&mut nodes, &children, 0)
}

fn test_stats(files: &[FileStats]) -> Tests {
    let mut by_lang: IndexMap<&'static str, TestRow> = IndexMap::new();
    let mut tests = Tests {
        test_files: 0,
        test_code: 0,
        other_files: 0,
        other_code: 0,
        by_language: Vec::new(),
    };
    for f in files.iter().filter(|f| f.category == Category::Programming) {
        let row = by_lang.entry(f.language).or_insert_with(|| TestRow {
            language: f.language,
            test_files: 0,
            test_code: 0,
            other_files: 0,
            other_code: 0,
        });
        if f.is_test {
            row.test_files += 1;
            row.test_code += f.code;
            tests.test_files += 1;
            tests.test_code += f.code;
        } else {
            row.other_files += 1;
            row.other_code += f.code;
            tests.other_files += 1;
            tests.other_code += f.code;
        }
    }
    tests.by_language = by_lang.into_values().collect();
    tests
        .by_language
        .sort_by_key(|r| Reverse(r.test_code + r.other_code));
    tests
}

fn hotspots(files: &[FileStats], git: &GitResult) -> Vec<Hotspot> {
    let GitResult::Ok(stats) = git else {
        return Vec::new();
    };
    let commits_by_path: HashMap<&str, u64> = stats
        .churn
        .iter()
        .map(|c| (c.path.as_str(), c.commits))
        .collect();
    let mut out: Vec<Hotspot> = files
        .iter()
        .filter(|f| f.complexity > 0)
        .filter_map(|f| {
            let commits = *commits_by_path.get(f.path.as_str())?;
            Some(Hotspot {
                path: f.path.clone(),
                language: f.language,
                complexity: f.complexity,
                commits,
                score: f.complexity * commits,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| js::locale_cmp(&a.path, &b.path))
    });
    out.truncate(TOP_COUNT);
    out
}

pub struct AggregateInput {
    pub meta: Meta,
    pub files: Vec<FileStats>,
    pub markers: Vec<Marker>,
    pub duplication: Duplication,
    pub dependencies: Dependencies,
    pub git: GitResult,
    pub skipped: Skipped,
    /// The time the report is made, for "no commits lately".
    pub now_seconds: i64,
}

/// Keeps churn only for files counted in this scan, so deleted, generated and skipped paths drop out.
fn keep_counted_churn(git: &mut GitResult, files: &[FileStats]) {
    if let GitResult::Ok(stats) = git {
        let counted: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
        stats.churn.retain(|c| counted.contains(c.path.as_str()));
    }
}

/// Builds the report from per-file results: language and directory totals, tests, complexity, hotspots and insights.
pub fn build_report(input: AggregateInput) -> Report {
    let mut files = input.files;
    files.par_sort_by(|a, b| {
        b.code
            .cmp(&a.code)
            .then_with(|| js::locale_cmp(&a.path, &b.path))
    });
    let mut git = input.git;
    keep_counted_churn(&mut git, &files);
    let (languages, source_code) = language_stats(&files);
    let programming: Vec<&FileStats> = files
        .iter()
        .filter(|f| f.category == Category::Programming)
        .collect();
    let programming_code: u64 = programming.iter().map(|f| f.code).sum();
    let total_complexity: u64 = programming.iter().map(|f| f.complexity).sum();

    let mut counts = MarkerCounts::default();
    for m in &input.markers {
        counts.add(m.kind);
    }
    let mut items = input.markers;
    items.par_sort_by(|a, b| js::locale_cmp(&a.path, &b.path).then(a.line.cmp(&b.line)));

    let mut top: Vec<&FileStats> = programming
        .iter()
        .copied()
        .filter(|f| f.complexity > 0)
        .collect();
    top.par_sort_by(|a, b| {
        b.complexity
            .cmp(&a.complexity)
            .then_with(|| js::locale_cmp(&a.path, &b.path))
    });
    let top: Vec<FileStats> = top.into_iter().take(TOP_COUNT).cloned().collect();

    let mut report = Report {
        schema_version: SCHEMA_VERSION,
        insights: Vec::new(),
        totals: Totals {
            files: files.len() as u64,
            lines: files.iter().map(|f| f.lines).sum(),
            code: files.iter().map(|f| f.code).sum(),
            comment: files.iter().map(|f| f.comment).sum(),
            blank: files.iter().map(|f| f.blank).sum(),
        },
        source_code,
        languages,
        tree: build_tree(&input.meta.name, &files),
        tests: test_stats(&files),
        complexity: Complexity {
            per1k: if programming_code == 0 {
                0.0
            } else {
                total_complexity as f64 / programming_code as f64 * 1000.0
            },
            top,
            hotspots: hotspots(&files, &git),
        },
        files,
        meta: input.meta,
        duplication: input.duplication,
        markers: Markers { counts, items },
        dependencies: input.dependencies,
        git,
        skipped: input.skipped,
    };
    report.insights = find_insights(&report, input.now_seconds);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FileChurn, GitStats};

    fn file(path: &str) -> FileStats {
        FileStats {
            path: path.into(),
            language: "TypeScript",
            category: Category::Programming,
            lines: 1,
            code: 1,
            comment: 0,
            blank: 0,
            complexity: 1,
            is_test: false,
        }
    }

    #[test]
    fn churn_keeps_only_counted_files() {
        let churn = |path: &str| FileChurn {
            path: path.into(),
            commits: 1,
            added: 1,
            removed: 0,
        };
        let mut git = GitResult::Ok(GitStats {
            branch: None,
            commits_analysed: 1,
            total_commits: 1,
            limit: 0,
            first_commit: 0,
            last_commit: 0,
            contributors: Vec::new(),
            monthly: Vec::new(),
            churn: vec![
                churn("deleted.ts"),
                churn("a.ts"),
                churn("package-lock.json"),
            ],
            last30: 0,
            last90: 0,
            active_authors90: 0,
        });
        keep_counted_churn(&mut git, &[file("a.ts")]);
        let GitResult::Ok(stats) = git else {
            unreachable!()
        };
        let paths: Vec<&str> = stats.churn.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["a.ts"]);
    }
}
