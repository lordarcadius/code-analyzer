#!/usr/bin/env bun
import { stat } from "node:fs/promises";
import { resolve } from "node:path";
import { parseArgs } from "node:util";
import pkg from "../package.json";
import { analyze } from "./analyze";
import { isSource } from "./aggregate";
import { defaultReportPath, openInBrowser } from "./output";
import { fmt, pct } from "./report/format";
import { renderHtml } from "./report/html";

const USAGE = `Usage: code-analyzer [folder] [options]

Analyses the source code in [folder] (default: the current folder), writes an offline HTML report
and opens it in your web browser.

Options:
  -o, --output <file>        Report file (default: ~/Documents/CodeAnalyzer/<folder name>.html)
      --no-open              Do not open the report in a browser
      --open                 Open the report even when not run in a terminal
      --json <file>          Also write the raw data as JSON
      --exclude <glob>       Leave out matching paths, relative to the folder (repeatable)
      --no-gitignore         Do not follow .gitignore files
      --no-duplicates        Skip the repeated-block search (saves memory on very large trees)
      --no-git               Skip git history insights
      --git-max-commits <n>  Newest commits to read (default: 10000, 0 for all)
      --max-file-size <KB>   Skip files larger than this (default: 1024)
  -h, --help                 Show this help
  -v, --version              Show the version`;

class UsageError extends Error {}

function positiveInt(value: string | undefined, fallback: number, flag: string): number {
  if (value === undefined) return fallback;
  if (!/^\d+$/.test(value)) throw new UsageError(`${flag} needs a whole number, got "${value}"`);
  return Number(value);
}

function parse(argv: string[]) {
  let parsed;
  try {
    parsed = parseArgs({
      args: argv,
      allowPositionals: true,
      options: {
        output: { type: "string", short: "o" },
        open: { type: "boolean" },
        "no-open": { type: "boolean" },
        json: { type: "string" },
        exclude: { type: "string", multiple: true },
        "no-gitignore": { type: "boolean" },
        "no-duplicates": { type: "boolean" },
        "no-git": { type: "boolean" },
        "git-max-commits": { type: "string" },
        "max-file-size": { type: "string" },
        help: { type: "boolean", short: "h" },
        version: { type: "boolean", short: "v" },
      },
    });
  } catch (err) {
    throw new UsageError((err as Error).message);
  }
  const { values, positionals } = parsed;
  if (values.help) return { kind: "help" } as const;
  if (values.version) return { kind: "version" } as const;
  if (positionals.length > 1) throw new UsageError("Give at most one folder.");
  const folder = resolve(positionals[0] ?? ".");
  return {
    kind: "run",
    folder,
    output: values.output ? resolve(values.output) : defaultReportPath(folder),
    json: values.json ? resolve(values.json) : undefined,
    open: !values["no-open"] && (values.open || process.stdout.isTTY === true),
    excludes: values.exclude ?? [],
    useGitignore: !values["no-gitignore"],
    duplicates: !values["no-duplicates"],
    git: !values["no-git"],
    gitMaxCommits: positiveInt(values["git-max-commits"], 10000, "--git-max-commits"),
    maxFileSize: positiveInt(values["max-file-size"], 1024, "--max-file-size") * 1024,
  } as const;
}

async function main(argv: string[]): Promise<number> {
  let opts;
  try {
    opts = parse(argv);
  } catch (err) {
    if (!(err instanceof UsageError)) throw err;
    console.error(`code-analyzer: ${err.message}\n\n${USAGE}`);
    return 2;
  }
  if (opts.kind === "help") {
    console.log(USAGE);
    return 0;
  }
  if (opts.kind === "version") {
    console.log(pkg.version);
    return 0;
  }

  const info = await stat(opts.folder).catch(() => null);
  if (!info?.isDirectory()) {
    console.error(`code-analyzer: ${opts.folder} is not a folder.`);
    return 1;
  }

  const tty = process.stderr.isTTY;
  const report = await analyze({
    root: opts.folder,
    useGitignore: opts.useGitignore,
    excludes: opts.excludes,
    maxFileSize: opts.maxFileSize,
    duplicates: opts.duplicates,
    git: opts.git,
    gitMaxCommits: opts.gitMaxCommits,
    skipPaths: [opts.output, ...(opts.json ? [opts.json] : [])],
    onProgress: tty ? (done, total) => process.stderr.write(`\rReading files: ${fmt(done)} of ${fmt(total)}`) : undefined,
    onStage: tty ? (stage) => process.stderr.write(`\n${stage}...`) : undefined,
  });
  if (tty) process.stderr.write("\n");

  try {
    await Bun.write(opts.output, renderHtml(report));
  } catch (err) {
    console.error(`code-analyzer: could not write the report to ${opts.output}: ${(err as Error).message}. Choose another file with -o.`);
    return 1;
  }
  if (opts.json) await Bun.write(opts.json, JSON.stringify(report, null, 2));

  const top = report.languages
    .filter((l) => isSource(l.category))
    .slice(0, 5)
    .map((l) => `${l.name} ${pct(l.share ?? 0)}`)
    .join(", ");
  console.log(`Analysed ${fmt(report.totals.files)} files (${fmt(report.totals.lines)} lines, ${fmt(report.totals.code)} code) in ${(report.meta.durationMs / 1000).toFixed(1)} s`);
  if (top) console.log(`Languages: ${top}`);
  if (!report.git.ok && opts.git) console.log(`Git insights skipped: ${report.git.reason}`);
  console.log(`Report: ${opts.output}`);
  if (opts.json) console.log(`JSON: ${opts.json}`);
  if (opts.open && !(await openInBrowser(opts.output))) console.error(`code-analyzer: could not open a browser. Open ${opts.output} in a browser.`);
  return 0;
}

try {
  process.exitCode = await main(process.argv.slice(2));
} catch (err) {
  console.error(`code-analyzer: ${(err as Error).message}`);
  process.exitCode = 1;
}
