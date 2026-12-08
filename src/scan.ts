import { readdir } from "node:fs/promises";
import { basename, join } from "node:path";
import ignore, { type Ignore } from "ignore";

export const DEFAULT_EXCLUDED_DIRS = new Set([
  ".git", ".repo", "node_modules", "bower_components", "vendor", "dist", "build", "out", "target",
  ".gradle", ".idea", ".venv", "venv", "__pycache__", ".next", ".nuxt", "coverage", "Pods",
  "DerivedData", ".dart_tool", ".cxx",
]);

const LOCKFILES = new Set([
  "package-lock.json", "npm-shrinkwrap.json", "yarn.lock", "pnpm-lock.yaml", "bun.lock", "bun.lockb",
  "Cargo.lock", "go.sum", "poetry.lock", "Pipfile.lock", "uv.lock", "Gemfile.lock", "composer.lock",
  "pubspec.lock", "Podfile.lock", "packages.lock.json", "gradle.lockfile", "flake.lock", "mix.lock",
]);

const GENERATED_HEADER = /@generated|\bDO NOT (EDIT|MODIFY)\b|\b([Aa]uto-?generated|AUTO-?GENERATED)\b/;
const MAX_AVERAGE_LINE = 500;
const BINARY_SNIFF_BYTES = 8000;

export interface WalkOptions {
  root: string;
  useGitignore: boolean;
  excludes: string[];
  /** Absolute paths never to report, such as the report file itself. */
  skipPaths?: string[];
}

export interface WalkedFile {
  rel: string;
  abs: string;
}

export interface WalkResult {
  files: WalkedFile[];
  excludedDirs: { path: string; reason: "default" | "gitignore" | "exclude" }[];
  excludedFiles: number;
  gitignoredFiles: number;
  symlinks: number;
  unreadable: string[];
}

interface IgnoreLevel {
  base: string;
  ig: Ignore;
}

/** Applies each `.gitignore` from the root down; a deeper file can re-include what a shallower one ignored. */
function isIgnored(levels: IgnoreLevel[], rel: string, isDir: boolean): boolean {
  let ignored = false;
  for (const { base, ig } of levels) {
    const local = base === "" ? rel : rel.slice(base.length + 1);
    const r = ig.test(isDir ? `${local}/` : local);
    if (r.ignored) ignored = true;
    else if (r.unignored) ignored = false;
  }
  return ignored;
}

/** Walks the folder without following symlinks, skipping excluded and ignored paths. Paths are POSIX and relative to the root. */
export async function walk(opts: WalkOptions): Promise<WalkResult> {
  const result: WalkResult = { files: [], excludedDirs: [], excludedFiles: 0, gitignoredFiles: 0, symlinks: 0, unreadable: [] };
  const globs = opts.excludes.map((p) => new Bun.Glob(p));
  const skip = new Set(opts.skipPaths ?? []);
  const excluded = (rel: string) => globs.some((g) => g.match(rel));

  async function visit(absDir: string, relDir: string, levels: IgnoreLevel[]): Promise<void> {
    let entries;
    try {
      entries = await readdir(absDir, { withFileTypes: true });
    } catch (err) {
      if (relDir === "") throw err;
      result.unreadable.push(relDir);
      return;
    }
    entries.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));

    let here = levels;
    if (opts.useGitignore && entries.some((e) => e.name === ".gitignore" && e.isFile())) {
      const rules = await Bun.file(join(absDir, ".gitignore")).text();
      here = [...levels, { base: relDir, ig: ignore().add(rules) }];
    }

    for (const e of entries) {
      const rel = relDir === "" ? e.name : `${relDir}/${e.name}`;
      const abs = join(absDir, e.name);
      if (e.isSymbolicLink()) {
        result.symlinks++;
      } else if (e.isDirectory()) {
        if (DEFAULT_EXCLUDED_DIRS.has(e.name)) result.excludedDirs.push({ path: rel, reason: "default" });
        else if (excluded(rel)) result.excludedDirs.push({ path: rel, reason: "exclude" });
        else if (isIgnored(here, rel, true)) result.excludedDirs.push({ path: rel, reason: "gitignore" });
        else await visit(abs, rel, here);
      } else if (e.isFile()) {
        if (skip.has(abs)) continue;
        if (excluded(rel)) result.excludedFiles++;
        else if (isIgnored(here, rel, false)) result.gitignoredFiles++;
        else result.files.push({ rel, abs });
      }
    }
  }

  await visit(opts.root, "", []);
  return result;
}

/** Reason a file is generated, judged from its name alone, or null. */
export function generatedByName(path: string): string | null {
  const name = basename(path);
  if (LOCKFILES.has(name)) return "lockfile";
  if (/[.-]min\.(js|css)$/.test(name)) return "minified";
  return null;
}

/** Reason a file is generated, judged from its content, or null. */
export function generatedByContent(lines: string[], bytes: number): string | null {
  if (lines.slice(0, 5).some((l) => GENERATED_HEADER.test(l))) return "generated header";
  if (lines.length > 0 && bytes / lines.length > MAX_AVERAGE_LINE) return "very long lines";
  return null;
}

export function isBinary(bytes: Uint8Array): boolean {
  return bytes.subarray(0, BINARY_SNIFF_BYTES).includes(0);
}

const TEST_DIR = /(^|\/)(tests?|__tests__|androidTest)\//;
const TEST_NAME = /(\.(test|spec)\.[^/]+|_test\.(go|py)|Tests?\.(java|kt|kts|swift|cs|scala|groovy)|_spec\.rb)$|(^|\/)test_[^/]+\.py$/;

export function isTestPath(path: string): boolean {
  return TEST_DIR.test(path) || TEST_NAME.test(path);
}
