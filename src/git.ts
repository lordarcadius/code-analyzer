import type { Contributor, FileChurn, GitResult } from "./types";

const DAY = 86400;

async function git(cwd: string, args: string[]): Promise<{ code: number; out: string }> {
  const proc = Bun.spawn(["git", "-c", "core.quotePath=false", "-C", cwd, ...args], { stdout: "pipe", stderr: "ignore", stdin: "ignore" });
  const out = await new Response(proc.stdout).text();
  return { code: await proc.exited, out };
}

function month(seconds: number): string {
  return new Date(seconds * 1000).toISOString().slice(0, 7);
}

/** Lists every month from the first to the last, so gaps show as zero. */
function monthRange(counts: Map<string, number>, first: number, last: number): { month: string; commits: number }[] {
  const out: { month: string; commits: number }[] = [];
  const start = new Date(first * 1000);
  const end = month(last);
  for (let y = start.getUTCFullYear(), m = start.getUTCMonth(); ; m++) {
    if (m === 12) {
      y++;
      m = 0;
    }
    const key = `${y}-${String(m + 1).padStart(2, "0")}`;
    out.push({ month: key, commits: counts.get(key) ?? 0 });
    if (key >= end) break;
  }
  return out;
}

/**
 * Reads git history for the folder, limited to the newest `limit` commits (0 reads all).
 * - `-C <folder> --relative -- .` keeps only changes inside the folder, with paths relative to it.
 * - `core.quotePath=false` and `-z` keep unusual and non-ASCII paths unquoted, so they match scanned paths.
 */
export async function readGit(root: string, limit: number, now: Date = new Date()): Promise<GitResult> {
  let inside;
  try {
    inside = await git(root, ["rev-parse", "--is-inside-work-tree"]);
  } catch {
    return { ok: false, reason: "git is not installed" };
  }
  if (inside.code !== 0 || inside.out.trim() !== "true") return { ok: false, reason: "the folder is not in a git repository" };

  const head = await git(root, ["rev-parse", "--verify", "-q", "HEAD"]);
  if (head.code !== 0) return { ok: false, reason: "the repository has no commits yet" };

  const branchOut = await git(root, ["rev-parse", "--abbrev-ref", "HEAD"]);
  const branch = branchOut.out.trim();
  const total = await git(root, ["rev-list", "--count", "--no-merges", "HEAD", "--", "."]);

  const args = ["log", "--no-merges", "--no-renames", "--relative", "--numstat", "-z", "--format=%x1e%H%x1f%aN%x1f%aE%x1f%at"];
  if (limit > 0) args.push("-n", String(limit));
  args.push("--", ".");
  const log = await git(root, args);
  if (log.code !== 0) return { ok: false, reason: "git log failed" };

  const contributors = new Map<string, Contributor>();
  const churn = new Map<string, FileChurn>();
  const monthly = new Map<string, number>();
  const nowSec = Math.floor(now.getTime() / 1000);
  let commits = 0;
  let first = Infinity;
  let last = 0;
  let last30 = 0;
  let last90 = 0;
  const active90 = new Set<string>();

  for (const chunk of log.out.split("\x1e")) {
    if (chunk === "") continue;
    const parts = chunk.split("\0");
    const [, name = "", email = "", time = "0"] = parts[0]!.split("\x1f");
    const at = Number(time);
    const key = email.toLowerCase() || name;
    commits++;
    first = Math.min(first, at);
    last = Math.max(last, at);
    monthly.set(month(at), (monthly.get(month(at)) ?? 0) + 1);
    if (nowSec - at <= 30 * DAY) last30++;
    if (nowSec - at <= 90 * DAY) {
      last90++;
      active90.add(key);
    }

    let c = contributors.get(key);
    if (!c) {
      c = { name, email, commits: 0, added: 0, removed: 0, first: at, last: at };
      contributors.set(key, c);
    }
    c.commits++;
    c.first = Math.min(c.first, at);
    if (at >= c.last) {
      c.last = at;
      c.name = name;
    }

    for (const raw of parts.slice(1)) {
      const entry = raw.replace(/^\n/, "");
      if (entry === "") continue;
      const t1 = entry.indexOf("\t");
      const t2 = entry.indexOf("\t", t1 + 1);
      if (t1 < 0 || t2 < 0) continue;
      const added = Number(entry.slice(0, t1)) || 0;
      const removed = Number(entry.slice(t1 + 1, t2)) || 0;
      const path = entry.slice(t2 + 1);
      c.added += added;
      c.removed += removed;
      const f = churn.get(path) ?? { path, commits: 0, added: 0, removed: 0 };
      f.commits++;
      f.added += added;
      f.removed += removed;
      churn.set(path, f);
    }
  }

  if (commits === 0) return { ok: false, reason: "no commits touch this folder" };

  return {
    ok: true,
    stats: {
      branch: branch === "" ? null : branch,
      commitsAnalysed: commits,
      totalCommits: Number(total.out.trim()) || commits,
      limit,
      firstCommit: first,
      lastCommit: last,
      contributors: [...contributors.values()].sort((a, b) => b.commits - a.commits || a.name.localeCompare(b.name)),
      monthly: monthRange(monthly, first, last),
      churn: [...churn.values()].sort((a, b) => b.commits - a.commits || a.path.localeCompare(b.path)),
      last30,
      last90,
      activeAuthors90: active90.size,
    },
  };
}
