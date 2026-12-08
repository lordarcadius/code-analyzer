import { stat } from "node:fs/promises";
import { basename } from "node:path";
import pkg from "../package.json";
import { buildReport } from "./aggregate";
import { countLines, splitLines } from "./count";
import { readDependencies } from "./dependencies";
import { findDuplicates, fingerprint, groupIdentical, type Fingerprint } from "./duplicates";
import { readGit } from "./git";
import { detectByName, detectByShebang, extensionOf } from "./languages";
import { generatedByContent, generatedByName, isBinary, isTestPath, walk } from "./scan";
import type { FileStats, GitResult, Marker, Report, Skipped } from "./types";

export interface AnalyzeOptions {
  root: string;
  useGitignore: boolean;
  excludes: string[];
  maxFileSize: number;
  duplicates: boolean;
  git: boolean;
  gitMaxCommits: number;
  skipPaths?: string[];
  now?: Date;
  onProgress?: (done: number, total: number) => void;
  onStage?: (stage: string) => void;
}

const READ_CONCURRENCY = 32;
const PROGRESS_EVERY = 250;

async function forEachLimited<T>(items: T[], limit: number, fn: (item: T) => Promise<void>): Promise<void> {
  let next = 0;
  const worker = async () => {
    while (next < items.length) await fn(items[next++]!);
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
}

/**
 * Analyses a folder and returns the full report.
 * - Walks the folder, then reads and counts files a few at a time; file text is dropped after counting.
 * - Files are skipped as unrecognised, too large, binary, generated or unreadable, and each skip is recorded.
 * - Duplicates, dependencies and git history are computed after all files are counted.
 */
export async function analyze(opts: AnalyzeOptions): Promise<Report> {
  const started = performance.now();
  const walked = await walk({ root: opts.root, useGitignore: opts.useGitignore, excludes: opts.excludes, skipPaths: opts.skipPaths });

  const files: FileStats[] = [];
  const markers: Marker[] = [];
  const fingerprints: Fingerprint[] = [];
  const hashes: { path: string; hash: bigint; code: number }[] = [];
  const unrecognised = new Map<string, number>();
  const skipped: Skipped = {
    excludedDirs: walked.excludedDirs,
    excludedFiles: walked.excludedFiles,
    gitignoredFiles: walked.gitignoredFiles,
    symlinks: walked.symlinks,
    binary: [],
    tooLarge: [],
    generated: [],
    unreadable: [...walked.unreadable],
    unrecognised: [],
  };

  const countUnrecognised = (ext: string) => unrecognised.set(ext, (unrecognised.get(ext) ?? 0) + 1);

  let done = 0;
  await forEachLimited(walked.files, READ_CONCURRENCY, async ({ rel, abs }) => {
    try {
      const nameReason = generatedByName(rel);
      if (nameReason) {
        skipped.generated.push({ path: rel, reason: nameReason });
        return;
      }
      const byName = detectByName(rel);
      const ext = extensionOf(rel);
      if (!byName && ext !== "") {
        countUnrecognised(ext);
        return;
      }
      const { size } = await stat(abs);
      if (size > opts.maxFileSize) {
        skipped.tooLarge.push({ path: rel, bytes: size });
        return;
      }
      const bytes = await Bun.file(abs).bytes();
      if (isBinary(bytes)) {
        skipped.binary.push(rel);
        return;
      }
      const text = new TextDecoder().decode(bytes);
      const lines = splitLines(text);
      const lang = byName ?? detectByShebang(lines[0] ?? "");
      if (!lang) {
        countUnrecognised("(no extension)");
        return;
      }
      const contentReason = generatedByContent(lines, bytes.length);
      if (contentReason) {
        skipped.generated.push({ path: rel, reason: contentReason });
        return;
      }
      const counted = countLines(lines, lang);
      files.push({
        path: rel,
        language: lang.name,
        category: lang.category,
        bytes: bytes.length,
        lines: lines.length,
        code: counted.code,
        comment: counted.comment,
        blank: counted.blank,
        complexity: lang.category === "programming" ? counted.complexity : 0,
        isTest: isTestPath(rel),
      });
      for (const m of counted.markers) markers.push({ path: rel, ...m });
      hashes.push({ path: rel, hash: BigInt(Bun.hash(bytes)), code: counted.code });
      if (opts.duplicates && lang.category === "programming") fingerprints.push(fingerprint(rel, lines, counted.kinds));
    } catch {
      skipped.unreadable.push(rel);
    } finally {
      done++;
      if (opts.onProgress && (done % PROGRESS_EVERY === 0 || done === walked.files.length)) opts.onProgress(done, walked.files.length);
    }
  });

  hashes.sort((a, b) => a.path.localeCompare(b.path));
  const identicalGroups = groupIdentical(hashes);
  const copies = new Set(identicalGroups.flatMap((g) => g.paths.slice(1)));
  fingerprints.sort((a, b) => a.path.localeCompare(b.path));
  if (opts.duplicates) opts.onStage?.("Looking for repeated code (--no-duplicates skips this)");
  const blocks = findDuplicates(fingerprints.filter((fp) => !copies.has(fp.path)));

  const dependencies = await readDependencies(walked.files);
  if (opts.git) opts.onStage?.("Reading git history (--no-git skips this)");
  const git: GitResult = opts.git ? await readGit(opts.root, opts.gitMaxCommits, opts.now) : { ok: false, reason: "turned off with --no-git" };

  skipped.unrecognised = [...unrecognised.entries()]
    .map(([extension, count]) => ({ extension, files: count }))
    .sort((a, b) => b.files - a.files || a.extension.localeCompare(b.extension));
  skipped.binary.sort();
  skipped.tooLarge.sort((a, b) => a.path.localeCompare(b.path));
  skipped.generated.sort((a, b) => a.path.localeCompare(b.path));
  skipped.unreadable.sort();

  return buildReport({
    meta: {
      tool: pkg.name,
      version: pkg.version,
      root: opts.root,
      name: basename(opts.root) || opts.root,
      generatedAt: (opts.now ?? new Date()).toISOString(),
      durationMs: Math.round(performance.now() - started),
      maxFileSize: opts.maxFileSize,
      useGitignore: opts.useGitignore,
      excludes: opts.excludes,
    },
    files,
    markers,
    duplication: { ...blocks, identicalGroups, searched: opts.duplicates },
    dependencies,
    git,
    skipped,
  });
}
