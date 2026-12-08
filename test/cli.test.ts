import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import pkg from "../package.json";
import type { Report } from "../src/types";
import { cleanup, tempDir } from "./helpers";

const ROOT = resolve(import.meta.dir, "..");
const FIXTURE = join(ROOT, "test/fixtures/sample");
let binary = "";

afterAll(cleanup);

beforeAll(() => {
  binary = join(tempDir(), process.platform === "win32" ? "code-analyzer.exe" : "code-analyzer");
  const build = Bun.spawnSync(
    [process.execPath, "build", "src/cli.ts", "--compile", "--minify", "--no-compile-autoload-dotenv", "--no-compile-autoload-bunfig", "--outfile", binary],
    { cwd: ROOT, stdout: "pipe", stderr: "pipe" },
  );
  if (build.exitCode !== 0) throw new Error(`build failed: ${build.stderr.toString()}`);
}, 120_000);

const RUNNERS: [string, () => string[]][] = [
  ["bun run src/cli.ts", () => [process.execPath, "run", join(ROOT, "src/cli.ts")]],
  ["compiled binary", () => [binary]],
];

function run(cmd: string[], args: string[], cwd = ROOT, env: Record<string, string | undefined> = process.env) {
  const r = Bun.spawnSync([...cmd, ...args], { cwd, env, stdout: "pipe", stderr: "pipe" });
  return { code: r.exitCode, out: r.stdout.toString(), err: r.stderr.toString() };
}

describe.each(RUNNERS)("%s", (_, cmd) => {
  test("analyses the sample project and writes the HTML and JSON reports", async () => {
    const out = tempDir();
    const html = join(out, "report.html");
    const json = join(out, "report.json");
    const r = run(cmd(), [FIXTURE, "-o", html, "--json", json, "--no-git"]);
    expect(r.code).toBe(0);
    expect(r.out).toContain(`Report: ${html}`);
    expect(existsSync(html)).toBe(true);
    const page = await Bun.file(html).text();
    expect(page).toContain("<title>sample: code report</title>");
    expect(page).toContain("<h1>sample</h1>");

    const report = JSON.parse(await Bun.file(json).text()) as Report;
    expect(report.meta.version).toBe(pkg.version);
    expect(report.languages.map((l) => l.name).sort()).toEqual(["CSS", "HTML", "JSON", "Java", "JavaScript", "Markdown", "Python", "Shell", "Text", "TypeScript"]);
    expect(report.files.find((f) => f.path === "scripts/deploy")?.language).toBe("Shell");
    expect(report.markers.counts).toEqual({ TODO: 1, FIXME: 1, HACK: 1, XXX: 0 });
    expect(report.dependencies.dependencies.map((d) => d.name).sort()).toEqual(["left-pad", "requests", "rich", "typescript"]);
    expect(report.tests.testFiles).toBe(1);
    expect(report.git).toEqual({ ok: false, reason: "turned off with --no-git" });
  });

  test("--no-duplicates turns off the repeated-block search", async () => {
    const out = tempDir();
    const json = join(out, "report.json");
    expect(run(cmd(), [FIXTURE, "-o", join(out, "report.html"), "--json", json, "--no-git", "--no-duplicates"]).code).toBe(0);
    const report = JSON.parse(await Bun.file(json).text()) as Report;
    expect(report.duplication.searched).toBe(false);
  });

  test("analyses the current folder when no folder is given", async () => {
    const out = tempDir();
    const json = join(out, "report.json");
    const r = run(cmd(), ["-o", join(out, "report.html"), "--json", json, "--no-git"], FIXTURE);
    expect(r.code).toBe(0);
    const report = JSON.parse(await Bun.file(json).text()) as Report;
    expect(report.meta.name).toBe("sample");
  });

  test("without -o, writes the report to Documents/CodeAnalyzer and overwrites it on the next run", async () => {
    const home = tempDir();
    const env = { ...process.env, HOME: home, USERPROFILE: home, XDG_CONFIG_HOME: join(home, ".config") };
    const report = join(home, "Documents", "CodeAnalyzer", "sample.html");
    const first = run(cmd(), [FIXTURE, "--no-git"], ROOT, env);
    expect(first.code).toBe(0);
    expect(first.out).toContain(`Report: ${report}`);
    const second = run(cmd(), [FIXTURE, "--no-git", "--no-open"], ROOT, env);
    expect(second.code).toBe(0);
    expect(second.out).toContain(`Report: ${report}`);
    expect(await Bun.file(report).text()).toContain("<h1>sample</h1>");
  });

  test("prints the version and help", () => {
    expect(run(cmd(), ["--version"])).toMatchObject({ code: 0, out: `${pkg.version}\n` });
    const help = run(cmd(), ["--help"]);
    expect(help.code).toBe(0);
    expect(help.out).toContain("Usage: code-analyzer [folder]");
  });

  test("exits 1 for a missing folder and 2 for bad usage", () => {
    expect(run(cmd(), [join(tempDir(), "missing")]).code).toBe(1);
    expect(run(cmd(), [FIXTURE, FIXTURE]).code).toBe(2);
    expect(run(cmd(), [FIXTURE, "--no-such-flag"]).code).toBe(2);
    expect(run(cmd(), [FIXTURE, "--git-max-commits", "many"]).code).toBe(2);
  });
});
