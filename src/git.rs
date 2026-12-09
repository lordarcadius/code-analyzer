use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use indexmap::IndexMap;
use indexmap::map::Entry;

use crate::js;
use crate::types::{Contributor, FileChurn, GitResult, GitStats, MonthCount};

const DAY: i64 = 86_400;

fn command(cwd: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotePath=false", "-C"])
        .arg(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

pub fn git(cwd: &Path, args: &[&str]) -> io::Result<(bool, String)> {
    let out = command(cwd, args).output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

/// Runs git and hands `each` its output one `0x1e`-separated record at a time, so the whole output is never held.
fn git_records(cwd: &Path, args: &[&str], mut each: impl FnMut(&str)) -> io::Result<bool> {
    let mut child = command(cwd, args).stdout(Stdio::piped()).spawn()?;
    let mut reader = BufReader::new(child.stdout.take().expect("stdout is piped"));
    let mut record = Vec::new();
    let read = loop {
        record.clear();
        match reader.read_until(0x1e, &mut record) {
            Ok(0) => break Ok(()),
            Ok(_) => each(&String::from_utf8_lossy(
                record.strip_suffix(&[0x1e]).unwrap_or(&record),
            )),
            Err(err) => break Err(err),
        }
    };
    drop(reader);
    let status = child.wait()?;
    read.map(|()| status.success())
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

/// Totals over a run of commits, newest first.
struct Tally {
    contributors: IndexMap<String, Contributor>,
    churn: IndexMap<String, FileChurn>,
    monthly: HashMap<String, u64>,
    commits: u64,
    first: i64,
    last: i64,
    last30: u64,
    last90: u64,
    active90: HashSet<String>,
}

impl Tally {
    fn new() -> Self {
        Tally {
            contributors: IndexMap::new(),
            churn: IndexMap::new(),
            monthly: HashMap::new(),
            commits: 0,
            first: i64::MAX,
            last: 0,
            last30: 0,
            last90: 0,
            active90: HashSet::new(),
        }
    }

    /// Adds one `git log` record: the commit header, then its numstat lines.
    fn add(&mut self, record: &str, now_seconds: i64) {
        if record.is_empty() {
            return;
        }
        let mut parts = record.split('\0');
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
        self.commits += 1;
        self.first = self.first.min(at);
        self.last = self.last.max(at);
        *self.monthly.entry(js::iso_month(at)).or_default() += 1;
        if now_seconds - at <= 30 * DAY {
            self.last30 += 1;
        }
        if now_seconds - at <= 90 * DAY {
            self.last90 += 1;
            self.active90.insert(key.clone());
        }

        let c = self.contributors.entry(key).or_insert_with(|| Contributor {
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
            let f = self
                .churn
                .entry(path.to_string())
                .or_insert_with(|| FileChurn {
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

    /// Adds the tally of the commits just older than these, giving what one read of both would.
    fn merge(&mut self, older: Tally) {
        for (key, o) in older.contributors {
            match self.contributors.entry(key) {
                Entry::Vacant(v) => {
                    v.insert(o);
                }
                Entry::Occupied(mut e) => {
                    let c = e.get_mut();
                    c.commits += o.commits;
                    c.added += o.added;
                    c.removed += o.removed;
                    c.first = c.first.min(o.first);
                    if o.last >= c.last {
                        c.last = o.last;
                        c.name = o.name;
                    }
                }
            }
        }
        for (path, o) in older.churn {
            match self.churn.entry(path) {
                Entry::Vacant(v) => {
                    v.insert(o);
                }
                Entry::Occupied(mut e) => {
                    let f = e.get_mut();
                    f.commits += o.commits;
                    f.added += o.added;
                    f.removed += o.removed;
                }
            }
        }
        for (month, n) in older.monthly {
            *self.monthly.entry(month).or_default() += n;
        }
        self.commits += older.commits;
        self.first = self.first.min(older.first);
        self.last = self.last.max(older.last);
        self.last30 += older.last30;
        self.last90 += older.last90;
        self.active90.extend(older.active90);
    }
}

const MAX_GIT_PROCESSES: u64 = 8;
const MIN_RANGE_COMMITS: u64 = 25;

/// Reads git history for the folder, limited to the newest `limit` commits (0 reads all).
/// - `-C <folder> --relative -- .` keeps only changes inside the folder, with paths relative to it.
/// - `core.quotePath=false` and `-z` keep unusual and non-ASCII paths unquoted, so they match scanned paths.
/// - Up to `threads` git processes (at most 8, each with 25 or more commits) read ranges of commits from a fixed HEAD at once.
/// - When any of them fails (for example, killed for lack of memory), one process reads all the commits again.
pub fn read_git(root: &Path, limit: u64, now_seconds: i64, threads: usize) -> GitResult {
    read_git_ranges(root, limit, now_seconds, threads, MIN_RANGE_COMMITS)
}

fn read_git_ranges(
    root: &Path,
    limit: u64,
    now_seconds: i64,
    threads: usize,
    min_range: u64,
) -> GitResult {
    let skipped = |reason: &str| GitResult::Skipped(reason.into());
    let Ok((inside_ok, inside)) = git(root, &["rev-parse", "--is-inside-work-tree"]) else {
        return skipped("git is not installed");
    };
    if !inside_ok || js::trim(&inside) != "true" {
        return skipped("the folder is not in a git repository");
    }
    let head = match git(root, &["rev-parse", "--verify", "-q", "HEAD"]) {
        Ok((true, out)) => js::trim(&out).to_string(),
        _ => return skipped("the repository has no commits yet"),
    };
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|(_, out)| js::trim(&out).to_string())
        .unwrap_or_default();
    let total = git(
        root,
        &["rev-list", "--count", "--no-merges", &head, "--", "."],
    )
    .ok()
    .filter(|(ok, _)| *ok)
    .and_then(|(_, out)| js::trim(&out).parse::<u64>().ok());

    // (skip, count) per git process; a count of 0 reads to the end.
    let ranges: Vec<(u64, u64)> = match total {
        Some(total) => {
            let reading = if limit > 0 { total.min(limit) } else { total };
            let parts = (threads as u64)
                .min(MAX_GIT_PROCESSES)
                .min(reading / min_range)
                .max(1);
            let size = reading.div_ceil(parts);
            (0..reading)
                .step_by(size.max(1) as usize)
                .map(|skip| (skip, size.min(reading - skip)))
                .collect()
        }
        None => vec![(0, limit)],
    };
    let mut all = read_ranges(root, &head, &ranges, now_seconds);
    if all.is_none() && ranges.len() > 1 {
        all = read_ranges(root, &head, &[(0, limit)], now_seconds);
    }
    let Some(Tally {
        contributors,
        churn,
        monthly,
        commits,
        first,
        last,
        last30,
        last90,
        active90,
    }) = all
    else {
        return skipped("git log failed");
    };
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
        total_commits: total.filter(|&t| t != 0).unwrap_or(commits),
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

/// Reads each `(skip, count)` range of commits from `head` in its own git process and merges them in history order; `None` when any read fails.
fn read_ranges(root: &Path, head: &str, ranges: &[(u64, u64)], now_seconds: i64) -> Option<Tally> {
    let read: Vec<io::Result<(bool, Tally)>> = std::thread::scope(|s| {
        let handles: Vec<_> = ranges
            .iter()
            .map(|&(skip, count)| {
                s.spawn(move || {
                    let skip = format!("--skip={skip}");
                    let count = (count > 0).then(|| count.to_string());
                    let mut args = vec![
                        "log",
                        "--no-merges",
                        "--no-renames",
                        "--relative",
                        "--numstat",
                        "-z",
                        "--format=%x1e%H%x1f%aN%x1f%aE%x1f%at",
                        &skip,
                    ];
                    if let Some(count) = &count {
                        args.extend(["-n", count]);
                    }
                    args.extend([head, "--", "."]);
                    let mut tally = Tally::new();
                    git_records(root, &args, |record| tally.add(record, now_seconds))
                        .map(|ok| (ok, tally))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a git reader thread panicked"))
            .collect()
    });
    let mut all = Tally::new();
    for part in read {
        match part {
            Ok((true, tally)) => all.merge(tally),
            _ => return None,
        }
    }
    Some(all)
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
        let s = stats(read_git(repo.path(), 10000, APRIL_2024, 1));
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
        let limited = stats(read_git(repo.path(), 2, js::now_ms() / 1000, 1));
        assert_eq!((limited.commits_analysed, limited.total_commits), (2, 3));
    }

    #[test]
    fn reading_in_parallel_ranges_matches_one_read() {
        let repo = repo();
        let json = |limit, parts| {
            serde_json::to_string(&read_git_ranges(repo.path(), limit, APRIL_2024, parts, 1))
                .unwrap()
        };
        for limit in [0, 2, 10000] {
            let one = json(limit, 1);
            for parts in [2, 3, 8] {
                assert_eq!(json(limit, parts), one, "limit {limit}, {parts} parts");
            }
        }
    }

    #[test]
    fn a_failed_range_read_gives_nothing_to_merge() {
        let repo = repo();
        assert!(read_ranges(repo.path(), "HEAD", &[(0, 0)], APRIL_2024).is_some());
        assert!(read_ranges(repo.path(), "no-such-ref", &[(0, 1), (1, 0)], APRIL_2024).is_none());
    }

    #[test]
    fn is_skipped_outside_a_repository_and_in_a_repository_without_commits() {
        let reason = |r: GitResult| match r {
            GitResult::Skipped(reason) => reason,
            GitResult::Ok(_) => "read".into(),
        };
        let plain = temp_dir();
        assert_eq!(
            reason(read_git(plain.path(), 10000, 0, 1)),
            "the folder is not in a git repository"
        );
        let fresh = temp_dir();
        run(fresh.path(), &["init", "-q"], None);
        assert_eq!(
            reason(read_git(fresh.path(), 10000, 0, 1)),
            "the repository has no commits yet"
        );
    }
}
