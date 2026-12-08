import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { analyze, type AnalyzeOptions } from "../src/analyze";

const made: string[] = [];

export function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "code-analyzer-test-"));
  made.push(dir);
  return dir;
}

export function writeTree(root: string, files: Record<string, string | Uint8Array>): void {
  for (const [rel, content] of Object.entries(files)) {
    const abs = join(root, rel);
    mkdirSync(dirname(abs), { recursive: true });
    writeFileSync(abs, content);
  }
}

export function cleanup(): void {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
}

export function analyzeDir(root: string, overrides: Partial<AnalyzeOptions> = {}) {
  return analyze({ root, useGitignore: true, excludes: [], maxFileSize: 1024 * 1024, duplicates: true, git: false, gitMaxCommits: 10000, ...overrides });
}
