use crate::report::format::{bytes, date, fmt, pct, ratio};
use crate::types::{Category, GitResult, Insight, Report, Severity};

const HOTSPOTS_SHOWN: usize = 3;
const LARGE_FILE_CODE: u64 = 1000;
const LARGE_FILES_SHOWN: usize = 3;
/// Below this much programming code, a missing or thin test suite is not worth flagging.
const MIN_CODE_FOR_TESTS: u64 = 1000;
const LOW_TEST_SHARE: f64 = 0.10;
const HIGH_DUPLICATION: f64 = 0.05;
const QUIET_DAYS: i64 = 180;
const DAY: i64 = 86_400;

fn insight(
    severity: Severity,
    section: &'static str,
    title: String,
    detail: &str,
    paths: Vec<String>,
) -> Insight {
    Insight {
        severity,
        section,
        title,
        detail: detail.to_string(),
        paths,
    }
}

/// The short list of things to look at first, warnings before notes; each rule's threshold is a named constant above.
pub fn find_insights(r: &Report, now_seconds: i64) -> Vec<Insight> {
    let mut out = Vec::new();

    let hot = &r.complexity.hotspots;
    if !hot.is_empty() {
        out.push(insight(
            Severity::Warn,
            "complexity",
            "Complex files that change often".into(),
            "These files have many decision points and many commits. Bugs tend to collect here, so review and test them first.",
            hot.iter().take(HOTSPOTS_SHOWN).map(|h| h.path.clone()).collect(),
        ));
    }

    let large: Vec<&str> = r
        .files
        .iter()
        .filter(|f| f.category == Category::Programming && f.code >= LARGE_FILE_CODE)
        .map(|f| f.path.as_str())
        .collect();
    if !large.is_empty() {
        out.push(insight(
            Severity::Warn,
            "files",
            format!(
                "{} source {} {} {} or more code lines",
                fmt(large.len() as u64),
                if large.len() == 1 { "file" } else { "files" },
                if large.len() == 1 { "has" } else { "have" },
                fmt(LARGE_FILE_CODE)
            ),
            "Long files are harder to read, review and test. Splitting the largest ones helps most.",
            large
                .iter()
                .take(LARGE_FILES_SHOWN)
                .map(|p| p.to_string())
                .collect(),
        ));
    }

    let t = &r.tests;
    let programming_code = t.test_code + t.other_code;
    if programming_code > MIN_CODE_FOR_TESTS {
        let share = ratio(t.test_code, programming_code);
        if t.test_files == 0 {
            out.push(insight(
                Severity::Warn,
                "tests",
                "No test files found".into(),
                "No file matched the test naming rules, such as test/ folders, *.test.* or *Test.kt files.",
                Vec::new(),
            ));
        } else if share < LOW_TEST_SHARE {
            out.push(insight(
                Severity::Warn,
                "tests",
                format!("Test code is only {} of all code", pct(share)),
                "Below 10%, most of the code has no tests beside it.",
                Vec::new(),
            ));
        }
    }

    let d = &r.duplication;
    let repeated = ratio(d.duplicated_lines, d.analysed_lines);
    if d.searched && d.analysed_lines > 0 && repeated >= HIGH_DUPLICATION {
        out.push(insight(
            Severity::Warn,
            "duplication",
            format!("{} of compared code is repeated", pct(repeated)),
            "The same runs of code appear in more than one place. A fix in one copy is easy to miss in the others.",
            Vec::new(),
        ));
    }
    if !d.identical_groups.is_empty() {
        let n = d.identical_groups.len() as u64;
        out.push(insight(
            Severity::Info,
            "duplication",
            format!(
                "{} {} of identical files",
                fmt(n),
                if n == 1 { "group" } else { "groups" }
            ),
            "Files with exactly the same content. One copy may be enough.",
            Vec::new(),
        ));
    }

    let problems = r.markers.counts.fixme + r.markers.counts.hack;
    if problems > 0 {
        out.push(insight(
            Severity::Info,
            "todos",
            format!(
                "{} FIXME and HACK {}",
                fmt(problems),
                if problems == 1 { "note" } else { "notes" }
            ),
            "Comments that mark a known problem or a shortcut.",
            Vec::new(),
        ));
    }

    let broken: Vec<String> = r
        .dependencies
        .manifests
        .iter()
        .filter(|m| m.error.as_deref().is_some_and(|e| !e.is_empty()))
        .map(|m| m.path.clone())
        .collect();
    if !broken.is_empty() {
        out.push(insight(
            Severity::Warn,
            "dependencies",
            format!(
                "{} {} could not be read",
                fmt(broken.len() as u64),
                if broken.len() == 1 {
                    "manifest"
                } else {
                    "manifests"
                }
            ),
            "Their dependencies are missing from the counts. The Dependencies section shows the problem.",
            broken,
        ));
    }

    if let GitResult::Ok(g) = &r.git {
        let days = (now_seconds - g.last_commit) / DAY;
        if days >= QUIET_DAYS {
            out.push(insight(
                Severity::Info,
                "git",
                format!("No commits for {} days", fmt(days as u64)),
                &format!(
                    "The last commit that touches this folder was on {}.",
                    date(g.last_commit)
                ),
                Vec::new(),
            ));
        }
    }

    let too_large = r.skipped.too_large.len() as u64;
    if too_large > 0 {
        out.push(insight(
            Severity::Info,
            "skipped",
            format!(
                "{} {} over {} not counted",
                fmt(too_large),
                if too_large == 1 { "file" } else { "files" },
                bytes(r.meta.max_file_size)
            ),
            "Raise the limit with --max-file-size to count them.",
            Vec::new(),
        ));
    }

    out.sort_by_key(|i| i.severity);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};
    use crate::types::{FileChurn, GitStats, Hotspot, Manifest, TooLarge};

    fn titles(r: &Report, now: i64) -> Vec<String> {
        find_insights(r, now).into_iter().map(|i| i.title).collect()
    }

    fn empty_report() -> Report {
        let root = temp_dir();
        write_tree(root.path(), &[("a.txt", "x\n")]);
        analyze_dir(root.path(), |_| {})
    }

    #[test]
    fn a_small_clean_project_has_no_insights() {
        assert!(titles(&empty_report(), 0).is_empty());
    }

    #[test]
    fn large_files_fire_at_the_threshold_and_not_one_line_below() {
        let mut r = empty_report();
        let mut f = crate::types::FileStats {
            path: "big.ts".into(),
            language: "TypeScript",
            category: Category::Programming,
            lines: 0,
            code: 0,
            comment: 0,
            blank: 0,
            complexity: 0,
            is_test: false,
        };
        f.code = LARGE_FILE_CODE - 1;
        r.files = vec![f.clone()];
        assert!(titles(&r, 0).is_empty());
        f.code = LARGE_FILE_CODE;
        r.files = vec![f];
        assert_eq!(
            titles(&r, 0),
            ["1 source file has 1,000 or more code lines"]
        );
    }

    #[test]
    fn tests_rules_need_enough_code_and_fire_below_ten_percent() {
        let mut r = empty_report();
        r.tests.other_code = MIN_CODE_FOR_TESTS;
        assert!(titles(&r, 0).is_empty());
        r.tests.other_code = MIN_CODE_FOR_TESTS + 1;
        assert_eq!(titles(&r, 0), ["No test files found"]);
        r.tests.test_files = 1;
        r.tests.test_code = 109;
        r.tests.other_code = 992;
        assert_eq!(titles(&r, 0), ["Test code is only 9.9% of all code"]);
        r.tests.test_code = 110;
        r.tests.other_code = 990;
        assert!(titles(&r, 0).is_empty());
    }

    #[test]
    fn duplication_fires_at_five_percent() {
        let mut r = empty_report();
        r.duplication.analysed_lines = 1000;
        r.duplication.duplicated_lines = 49;
        assert!(titles(&r, 0).is_empty());
        r.duplication.duplicated_lines = 50;
        assert_eq!(titles(&r, 0), ["5.0% of compared code is repeated"]);
        r.duplication.searched = false;
        assert!(titles(&r, 0).is_empty());
    }

    #[test]
    fn notes_come_after_warnings() {
        let mut r = empty_report();
        r.markers.counts.fixme = 1;
        r.complexity.hotspots = vec![Hotspot {
            path: "a.ts".into(),
            language: "TypeScript",
            complexity: 2,
            commits: 3,
            score: 6,
        }];
        r.dependencies.manifests = vec![Manifest {
            path: "package.json".into(),
            ecosystem: "npm",
            count: 0,
            error: Some("bad JSON".into()),
        }];
        r.skipped.too_large = vec![TooLarge {
            path: "big.ts".into(),
            bytes: 2_000_000,
        }];
        let found = find_insights(&r, 0);
        let got: Vec<(Severity, &str)> = found
            .iter()
            .map(|i| (i.severity, i.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Severity::Warn, "Complex files that change often"),
                (Severity::Warn, "1 manifest could not be read"),
                (Severity::Info, "1 FIXME and HACK note"),
                (Severity::Info, "1 file over 1.0 MB not counted"),
            ]
        );
        assert_eq!(found[0].paths, ["a.ts"]);
    }

    #[test]
    fn a_quiet_history_fires_after_180_days() {
        let mut r = empty_report();
        r.git = GitResult::Ok(GitStats {
            branch: None,
            commits_analysed: 1,
            total_commits: 1,
            limit: 0,
            first_commit: 0,
            last_commit: 0,
            contributors: Vec::new(),
            monthly: Vec::new(),
            churn: Vec::<FileChurn>::new(),
            last30: 0,
            last90: 0,
            active_authors90: 0,
        });
        assert!(titles(&r, (QUIET_DAYS - 1) * DAY).is_empty());
        assert_eq!(titles(&r, QUIET_DAYS * DAY), ["No commits for 180 days"]);
    }
}
