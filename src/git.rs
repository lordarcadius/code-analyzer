use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};

use indexmap::IndexMap;

use crate::js;
use crate::types::{Contributor, FileChurn, GitResult, GitStats, MonthCount};

const DAY: i64 = 86_400;

fn git(cwd: &Path, args: &[&str]) -> std::io::Result<(bool, String)> {
    let out = Command::new("git")
        .args(["-c", "core.quotePath=false", "-C"])
        .arg(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

/// `Number(text) || fallback` for the digit strings git prints.
fn number_or(text: &str, fallback: i64) -> i64 {
    js::trim(text)
        .parse::<i64>()
        .ok()
        .filter(|&n| n != 0)
        .unwrap_or(fallback)
}

/// Lists every month from the first to the last, so gaps show as zero.
fn month_range(counts: &HashMap<String, u64>, first: i64, last: i64) -> Vec<MonthCount> {
    let end = js::iso_month(last);
    let start = js::iso_month(first);
    let (mut y, mut m): (i64, u32) = (
        start[..start.len() - 3].parse().unwrap_or(1970),
        start[start.len() - 2..].parse().unwrap_or(1),
    );
    let mut out = Vec::new();
    loop {
        let key = format!("{y:04}-{m:02}");
        out.push(MonthCount {
            commits: counts.get(&key).copied().unwrap_or(0),
            month: key.clone(),
        });
        if key >= end {
            break;
        }
        m += 1;
        if m == 13 {
            y += 1;
            m = 1;
        }
    }
    out
}

/// Reads git history for the folder, limited to the newest `limit` commits (0 reads all).
/// - `-C <folder> --relative -- .` keeps only changes inside the folder, with paths relative to it.
/// - `core.quotePath=false` and `-z` keep unusual and non-ASCII paths unquoted, so they match scanned paths.
pub fn read_git(root: &Path, limit: u64, now_seconds: i64) -> GitResult {
    let skipped = |reason: &str| GitResult::Skipped(reason.into());
    let Ok((inside_ok, inside)) = git(root, &["rev-parse", "--is-inside-work-tree"]) else {
        return skipped("git is not installed");
    };
    if !inside_ok || js::trim(&inside) != "true" {
        return skipped("the folder is not in a git repository");
    }
    if !git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok_and(|(ok, _)| ok) {
        return skipped("the repository has no commits yet");
    }
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|(_, out)| js::trim(&out).to_string())
        .unwrap_or_default();
    let total = git(
        root,
        &["rev-list", "--count", "--no-merges", "HEAD", "--", "."],
    )
    .map(|(_, out)| out)
    .unwrap_or_default();

    let limit_text = limit.to_string();
    let mut args = vec![
        "log",
        "--no-merges",
        "--no-renames",
        "--relative",
        "--numstat",
        "-z",
        "--format=%x1e%H%x1f%aN%x1f%aE%x1f%at",
    ];
    if limit > 0 {
        args.extend(["-n", &limit_text]);
    }
    args.extend(["--", "."]);
    let log = match git(root, &args) {
        Ok((true, out)) => out,
        _ => return skipped("git log failed"),
    };

    let mut contributors: IndexMap<String, Contributor> = IndexMap::new();
    let mut churn: IndexMap<String, FileChurn> = IndexMap::new();
    let mut monthly: HashMap<String, u64> = HashMap::new();
    let mut commits = 0u64;
    let mut first = i64::MAX;
    let mut last = 0i64;
    let mut last30 = 0u64;
    let mut last90 = 0u64;
    let mut active90: HashSet<String> = HashSet::new();

    for chunk in log.split('\x1e') {
        if chunk.is_empty() {
            continue;
        }
        let mut parts = chunk.split('\0');
        let mut header = parts.next().unwrap_or("").split('\x1f').skip(1);
        let name = header.next().unwrap_or("").to_string();
        let email = header.next().unwrap_or("").to_string();
        let at = number_or(header.next().unwrap_or("0"), 0);
        let lower = email.to_lowercase();
        let key = if lower.is_empty() {
            name.clone()
        } else {
            lower
        };
        commits += 1;
        first = first.min(at);
        last = last.max(at);
        *monthly.entry(js::iso_month(at)).or_default() += 1;
        if now_seconds - at <= 30 * DAY {
            last30 += 1;
        }
        if now_seconds - at <= 90 * DAY {
            last90 += 1;
            active90.insert(key.clone());
        }

        let c = contributors.entry(key).or_insert_with(|| Contributor {
            name: name.clone(),
            email,
            commits: 0,
            added: 0,
            removed: 0,
            first: at,
            last: at,
        });
        c.commits += 1;
        c.first = c.first.min(at);
        if at >= c.last {
            c.last = at;
            c.name = name;
        }

        for raw in parts {
            let entry = raw.strip_prefix('\n').unwrap_or(raw);
            let mut fields = entry.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let added = number_or(added, 0) as u64;
            let removed = number_or(removed, 0) as u64;
            c.added += added;
            c.removed += removed;
            let f = churn.entry(path.to_string()).or_insert_with(|| FileChurn {
                path: path.to_string(),
                commits: 0,
                added: 0,
                removed: 0,
            });
            f.commits += 1;
            f.added += added;
            f.removed += removed;
        }
    }

    if commits == 0 {
        return skipped("no commits touch this folder");
    }

    let mut contributors: Vec<Contributor> = contributors.into_values().collect();
    contributors.sort_by(|a, b| {
        b.commits
            .cmp(&a.commits)
            .then_with(|| js::locale_cmp(&a.name, &b.name))
    });
    let mut churn: Vec<FileChurn> = churn.into_values().collect();
    churn.sort_by(|a, b| {
        b.commits
            .cmp(&a.commits)
            .then_with(|| js::locale_cmp(&a.path, &b.path))
    });

    GitResult::Ok(GitStats {
        branch: if branch.is_empty() {
            None
        } else {
            Some(branch)
        },
        commits_analysed: commits,
        total_commits: number_or(&total, commits as i64) as u64,
        limit,
        first_commit: first,
        last_commit: last,
        contributors,
        monthly: month_range(&monthly, first, last),
        churn,
        last30,
        last90,
        active_authors90: active90.len() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};

    fn run(cwd: &Path, args: &[&str], author: Option<(&str, &str, &str)>) {
        let mut cmd = Command::new("git");
        cmd.args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
        ])
        .args(args)
        .current_dir(cwd);
        if let Some((name, email, date)) = author {
            for (k, v) in [("NAME", name), ("EMAIL", email), ("DATE", date)] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v)
                    .env(format!("GIT_COMMITTER_{k}"), v);
            }
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    const APRIL_2024: i64 = 1_711_929_600;

    fn repo() -> tempfile::TempDir {
        let repo = temp_dir();
        let r = repo.path();
        run(r, &["init", "-q", "-b", "main"], None);
        write_tree(
            r,
            &[
                ("src/a.ts", "if (a) {\n  run();\n}\n"),
                ("src/café.ts", "if (b) b();\n"),
            ],
        );
        run(r, &["add", "-A"], None);
        run(
            r,
            &["commit", "-q", "-m", "one"],
            Some(("Alice", "alice@example.com", "2024-01-15T10:00:00Z")),
        );
        write_tree(
            r,
            &[
                ("src/a.ts", "if (a) {\n  run();\n  stop();\n}\n"),
                ("README.md", "# Repo\n"),
            ],
        );
        run(r, &["add", "-A"], None);
        run(
            r,
            &["commit", "-q", "-m", "two"],
            Some(("Bob", "bob@example.com", "2024-03-02T10:00:00Z")),
        );
        write_tree(r, &[("src/café.ts", "if (b) b();\nif (c) c();\n")]);
        run(r, &["add", "-A"], None);
        run(
            r,
            &["commit", "-q", "-m", "three"],
            Some(("Alice", "alice@example.com", "2024-03-20T10:00:00Z")),
        );
        repo
    }

    fn stats(r: GitResult) -> GitStats {
        match r {
            GitResult::Ok(stats) => stats,
            GitResult::Skipped(reason) => panic!("{reason}"),
        }
    }

    #[test]
    fn reads_contributors_months_and_churn() {
        let repo = repo();
        let s = stats(read_git(repo.path(), 10000, APRIL_2024));
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!((s.commits_analysed, s.total_commits), (3, 3));
        let people: Vec<(&str, u64, u64, u64)> = s
            .contributors
            .iter()
            .map(|c| (c.name.as_str(), c.commits, c.added, c.removed))
            .collect();
        assert_eq!(people, [("Alice", 2, 5, 0), ("Bob", 1, 2, 0)]);
        let month = |month: &str, commits| MonthCount {
            month: month.into(),
            commits,
        };
        assert_eq!(
            s.monthly,
            [
                month("2024-01", 1),
                month("2024-02", 0),
                month("2024-03", 2)
            ]
        );
        let churn: Vec<(&str, u64)> = s
            .churn
            .iter()
            .map(|f| (f.path.as_str(), f.commits))
            .collect();
        assert_eq!(
            churn,
            [("src/a.ts", 2), ("src/café.ts", 2), ("README.md", 1)]
        );
        assert_eq!((s.last30, s.last90, s.active_authors90), (2, 3, 2));
    }

    #[test]
    fn a_subfolder_scan_uses_paths_relative_to_the_subfolder_including_non_ascii_names() {
        let repo = repo();
        let report = analyze_dir(&repo.path().join("src"), |o| {
            o.git = true;
            o.now_ms = Some(APRIL_2024 * 1000);
        });
        let GitResult::Ok(s) = report.git else {
            panic!("git was skipped")
        };
        let churn: Vec<&str> = s.churn.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(churn, ["a.ts", "café.ts"]);
        let hotspots: Vec<(&str, u64)> = report
            .complexity
            .hotspots
            .iter()
            .map(|h| (h.path.as_str(), h.commits))
            .collect();
        assert_eq!(hotspots, [("café.ts", 2), ("a.ts", 2)]);
    }

    #[test]
    fn limits_the_number_of_commits_read() {
        let repo = repo();
        let limited = stats(read_git(repo.path(), 2, js::now_ms() / 1000));
        assert_eq!((limited.commits_analysed, limited.total_commits), (2, 3));
    }

    #[test]
    fn is_skipped_outside_a_repository_and_in_a_repository_without_commits() {
        let reason = |r: GitResult| match r {
            GitResult::Skipped(reason) => reason,
            GitResult::Ok(_) => "read".into(),
        };
        let plain = temp_dir();
        assert_eq!(
            reason(read_git(plain.path(), 10000, 0)),
            "the folder is not in a git repository"
        );
        let fresh = temp_dir();
        run(fresh.path(), &["init", "-q"], None);
        assert_eq!(
            reason(read_git(fresh.path(), 10000, 0)),
            "the repository has no commits yet"
        );
    }
}
