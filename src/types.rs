//! The report. Field order is the order `--json` writes, so it is part of the format.

use indexmap::IndexMap;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

/// Raised whenever a JSON field is cut, renamed or changes meaning.
pub const SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Programming,
    Markup,
    Data,
    Docs,
}

impl Category {
    /// Programming and markup count towards the share of source code.
    pub fn is_source(self) -> bool {
        matches!(self, Category::Programming | Category::Markup)
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::Programming => "Programming",
            Category::Markup => "Markup",
            Category::Data => "Data",
            Category::Docs => "Docs",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum MarkerKind {
    #[serde(rename = "TODO")]
    Todo,
    #[serde(rename = "FIXME")]
    Fixme,
    #[serde(rename = "HACK")]
    Hack,
    #[serde(rename = "XXX")]
    Xxx,
}

impl MarkerKind {
    pub const ALL: [MarkerKind; 4] = [
        MarkerKind::Todo,
        MarkerKind::Fixme,
        MarkerKind::Hack,
        MarkerKind::Xxx,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            MarkerKind::Todo => "TODO",
            MarkerKind::Fixme => "FIXME",
            MarkerKind::Hack => "HACK",
            MarkerKind::Xxx => "XXX",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Marker {
    pub path: String,
    pub line: u64,
    pub kind: MarkerKind,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStats {
    pub path: String,
    pub language: &'static str,
    pub category: Category,
    pub lines: u64,
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
    pub complexity: u64,
    pub is_test: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct LanguageStats {
    pub name: &'static str,
    pub category: Category,
    pub files: u64,
    pub lines: u64,
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
    /// Share of source code lines (programming and markup); None for data and docs.
    pub share: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DirNode {
    pub name: String,
    pub path: String,
    pub files: u64,
    pub lines: u64,
    pub code: u64,
    pub languages: IndexMap<&'static str, u64>,
    pub children: Vec<DirNode>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DuplicateLocation {
    pub path: String,
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DuplicateBlock {
    pub lines: u64,
    pub locations: Vec<DuplicateLocation>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct IdenticalGroup {
    pub code: u64,
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Duplication {
    pub analysed_lines: u64,
    pub duplicated_lines: u64,
    pub blocks: Vec<DuplicateBlock>,
    pub identical_groups: Vec<IdenticalGroup>,
    /// False when the repeated-block search did not run; `reason` says why.
    pub searched: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dependency {
    pub manifest: String,
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub scope: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub evidence: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Manifest {
    pub path: String,
    pub ecosystem: &'static str,
    pub count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dependencies {
    pub manifests: Vec<Manifest>,
    pub dependencies: Vec<Dependency>,
    pub tooling: Vec<Tool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Contributor {
    pub name: String,
    pub email: String,
    pub commits: u64,
    pub added: u64,
    pub removed: u64,
    pub first: i64,
    pub last: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileChurn {
    pub path: String,
    pub commits: u64,
    pub added: u64,
    pub removed: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MonthCount {
    pub month: String,
    pub commits: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStats {
    pub branch: Option<String>,
    pub commits_analysed: u64,
    pub total_commits: u64,
    pub limit: u64,
    pub first_commit: i64,
    pub last_commit: i64,
    pub contributors: Vec<Contributor>,
    pub monthly: Vec<MonthCount>,
    pub churn: Vec<FileChurn>,
    pub last30: u64,
    pub last90: u64,
    pub active_authors90: u64,
}

#[derive(Clone, Debug)]
pub enum GitResult {
    Ok(GitStats),
    Skipped(String),
}

impl Serialize for GitResult {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(2))?;
        match self {
            GitResult::Ok(stats) => {
                map.serialize_entry("ok", &true)?;
                map.serialize_entry("stats", stats)?;
            }
            GitResult::Skipped(reason) => {
                map.serialize_entry("ok", &false)?;
                map.serialize_entry("reason", reason)?;
            }
        }
        map.end()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Hotspot {
    pub path: String,
    pub language: &'static str,
    pub complexity: u64,
    pub commits: u64,
    pub score: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExcludeReason {
    Default,
    Gitignore,
    Exclude,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExcludedDir {
    pub path: String,
    pub reason: ExcludeReason,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TooLarge {
    pub path: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Generated {
    pub path: String,
    pub reason: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExtensionCount {
    pub extension: String,
    pub files: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub excluded_dirs: Vec<ExcludedDir>,
    pub excluded_files: u64,
    pub gitignored_files: u64,
    pub symlinks: u64,
    pub binary: Vec<String>,
    pub too_large: Vec<TooLarge>,
    pub generated: Vec<Generated>,
    pub unreadable: Vec<String>,
    pub unrecognised: Vec<ExtensionCount>,
    /// Images, fonts, media and archives: not code, so never counted.
    pub assets: Vec<ExtensionCount>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub tool: &'static str,
    pub version: &'static str,
    pub root: String,
    pub name: String,
    pub generated_at: String,
    pub duration_ms: u64,
    pub max_file_size: u64,
    pub use_gitignore: bool,
    pub excludes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warn,
    Info,
}

/// One "look at this first" finding; `section` is the HTML section id it points to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Insight {
    pub severity: Severity,
    pub section: &'static str,
    pub title: String,
    pub detail: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Totals {
    pub files: u64,
    pub lines: u64,
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestRow {
    pub language: &'static str,
    pub test_files: u64,
    pub test_code: u64,
    pub other_files: u64,
    pub other_code: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tests {
    pub test_files: u64,
    pub test_code: u64,
    pub other_files: u64,
    pub other_code: u64,
    pub by_language: Vec<TestRow>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Complexity {
    pub per1k: f64,
    pub top: Vec<FileStats>,
    pub hotspots: Vec<Hotspot>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MarkerCounts {
    #[serde(rename = "TODO")]
    pub todo: u64,
    #[serde(rename = "FIXME")]
    pub fixme: u64,
    #[serde(rename = "HACK")]
    pub hack: u64,
    #[serde(rename = "XXX")]
    pub xxx: u64,
}

impl MarkerCounts {
    pub fn get(&self, kind: MarkerKind) -> u64 {
        match kind {
            MarkerKind::Todo => self.todo,
            MarkerKind::Fixme => self.fixme,
            MarkerKind::Hack => self.hack,
            MarkerKind::Xxx => self.xxx,
        }
    }

    pub fn add(&mut self, kind: MarkerKind) {
        match kind {
            MarkerKind::Todo => self.todo += 1,
            MarkerKind::Fixme => self.fixme += 1,
            MarkerKind::Hack => self.hack += 1,
            MarkerKind::Xxx => self.xxx += 1,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Markers {
    pub counts: MarkerCounts,
    pub items: Vec<Marker>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema_version: u32,
    pub meta: Meta,
    pub insights: Vec<Insight>,
    pub totals: Totals,
    pub source_code: u64,
    pub languages: Vec<LanguageStats>,
    pub tree: DirNode,
    pub files: Vec<FileStats>,
    pub tests: Tests,
    pub complexity: Complexity,
    pub duplication: Duplication,
    pub markers: Markers,
    pub dependencies: Dependencies,
    pub git: GitResult,
    pub skipped: Skipped,
}
