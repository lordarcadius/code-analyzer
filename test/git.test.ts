import { afterAll, beforeAll, expect, test } from "bun:test";
import { join } from "node:path";
import { readGit } from "../src/git";
import { analyzeDir, cleanup, tempDir, writeTree } from "./helpers";

afterAll(cleanup);

function git(cwd: string, args: string[], author?: { name: string; email: string; date: string }) {
  const env = author
    ? { ...process.env, GIT_AUTHOR_NAME: author.name, GIT_AUTHOR_EMAIL: author.email, GIT_AUTHOR_DATE: author.date, GIT_COMMITTER_NAME: author.name, GIT_COMMITTER_EMAIL: author.email, GIT_COMMITTER_DATE: author.date }
    : process.env;
  const r = Bun.spawnSync(["git", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", "-c", "user.name=Test", "-c", "user.email=test@example.com", ...args], { cwd, env, stderr: "pipe" });
  if (r.exitCode !== 0) throw new Error(`git ${args.join(" ")} failed: ${r.stderr.toString()}`);
}

const ALICE = { name: "Alice", email: "alice@example.com" };
const BOB = { name: "Bob", email: "bob@example.com" };
let repo = "";

beforeAll(() => {
  repo = tempDir();
  git(repo, ["init", "-q", "-b", "main"]);
  writeTree(repo, { "src/a.ts": "if (a) {\n  run();\n}\n", "src/café.ts": "if (b) b();\n" });
  git(repo, ["add", "-A"]);
  git(repo, ["commit", "-q", "-m", "one"], { ...ALICE, date: "2024-01-15T10:00:00Z" });
  writeTree(repo, { "src/a.ts": "if (a) {\n  run();\n  stop();\n}\n", "README.md": "# Repo\n" });
  git(repo, ["add", "-A"]);
  git(repo, ["commit", "-q", "-m", "two"], { ...BOB, date: "2024-03-02T10:00:00Z" });
  writeTree(repo, { "src/café.ts": "if (b) b();\nif (c) c();\n" });
  git(repo, ["add", "-A"]);
  git(repo, ["commit", "-q", "-m", "three"], { ...ALICE, date: "2024-03-20T10:00:00Z" });
});

test("reads contributors, months and churn", async () => {
  const r = await readGit(repo, 10000, new Date("2024-04-01T00:00:00Z"));
  if (!r.ok) throw new Error(r.reason);
  const s = r.stats;
  expect(s.branch).toBe("main");
  expect(s.commitsAnalysed).toBe(3);
  expect(s.totalCommits).toBe(3);
  expect(s.contributors.map((c) => [c.name, c.commits, c.added, c.removed])).toEqual([
    ["Alice", 2, 5, 0],
    ["Bob", 1, 2, 0],
  ]);
  expect(s.monthly).toEqual([
    { month: "2024-01", commits: 1 },
    { month: "2024-02", commits: 0 },
    { month: "2024-03", commits: 2 },
  ]);
  expect(s.churn.map((f) => [f.path, f.commits])).toEqual([
    ["src/a.ts", 2],
    ["src/café.ts", 2],
    ["README.md", 1],
  ]);
  expect(s.last30).toBe(2);
  expect(s.last90).toBe(3);
  expect(s.activeAuthors90).toBe(2);
});

test("a subfolder scan uses paths relative to the subfolder, including non-ASCII names", async () => {
  const report = await analyzeDir(join(repo, "src"), { git: true, now: new Date("2024-04-01T00:00:00Z") });
  if (!report.git.ok) throw new Error(report.git.reason);
  expect(report.git.stats.churn.map((f) => f.path)).toEqual(["a.ts", "café.ts"]);
  expect(report.complexity.hotspots.map((h) => [h.path, h.commits])).toEqual([
    ["café.ts", 2],
    ["a.ts", 2],
  ]);
});

test("limits the number of commits read", async () => {
  const r = await readGit(repo, 2);
  if (!r.ok) throw new Error(r.reason);
  expect(r.stats.commitsAnalysed).toBe(2);
  expect(r.stats.totalCommits).toBe(3);
});

test("is skipped outside a repository and in a repository without commits", async () => {
  const plain = tempDir();
  expect(await readGit(plain, 10000)).toEqual({ ok: false, reason: "the folder is not in a git repository" });
  const fresh = tempDir();
  git(fresh, ["init", "-q"]);
  expect(await readGit(fresh, 10000)).toEqual({ ok: false, reason: "the repository has no commits yet" });
});
