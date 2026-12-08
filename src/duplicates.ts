import { CODE } from "./count";
import type { DuplicateBlock, Duplication } from "./types";

export const WINDOW = 6;
const MIN_IDENTICAL_CODE = 3;
const IMPORT_LINE = /^(import|package|using|#include|from\s+\S+\s+import)\b/;
const HAS_WORD = /[A-Za-z0-9]/;

export interface Fingerprint {
  path: string;
  /** Two independent 32-bit hashes per kept line, so a window hash has about 53 useful bits. */
  a: Uint32Array;
  b: Uint32Array;
  lineNos: Uint32Array;
}

/** Hashes the code lines worth comparing: trimmed, without import lines and lines with no letter or digit. */
export function fingerprint(path: string, lines: string[], kinds: Uint8Array): Fingerprint {
  const a: number[] = [];
  const b: number[] = [];
  const lineNos: number[] = [];
  for (let i = 0; i < lines.length; i++) {
    if (kinds[i] !== CODE) continue;
    const t = lines[i]!.trim();
    if (!HAS_WORD.test(t) || IMPORT_LINE.test(t)) continue;
    a.push(Bun.hash.xxHash32(t, 0));
    b.push(Bun.hash.xxHash32(t, 0x9e3779b9));
    lineNos.push(i + 1);
  }
  return { path, a: Uint32Array.from(a), b: Uint32Array.from(b), lineNos: Uint32Array.from(lineNos) };
}

function windowHash(fp: Fingerprint, start: number): number {
  let x = 0x811c9dc5;
  let y = 0x2545f491;
  for (let i = start; i < start + WINDOW; i++) {
    x = Math.imul(x ^ fp.a[i]!, 0x01000193) >>> 0;
    y = Math.imul(y ^ fp.b[i]!, 0x5bd1e995) >>> 0;
    y = (y ^ (y >>> 15)) >>> 0;
  }
  return (x & 0x1fffff) * 0x100000000 + y;
}

interface FileEntry {
  path: string;
  hash: bigint;
  code: number;
}

/** Groups files with identical content; only files with a few code lines count, so empty stubs are not reported. */
export function groupIdentical(files: FileEntry[]): Duplication["identicalGroups"] {
  const groups = new Map<bigint, FileEntry[]>();
  for (const f of files) {
    if (f.code < MIN_IDENTICAL_CODE) continue;
    const list = groups.get(f.hash);
    if (list) list.push(f);
    else groups.set(f.hash, [f]);
  }
  return [...groups.values()]
    .filter((g) => g.length > 1)
    .map((g) => ({ code: g[0]!.code, paths: g.map((f) => f.path) }))
    .sort((x, y) => y.code * (y.paths.length - 1) - x.code * (x.paths.length - 1));
}

/**
 * Finds runs of at least WINDOW kept lines that appear more than once.
 * - Pass 1 hashes every window into one typed array and sorts it to find repeated hashes.
 * - Pass 2 marks lines covered by a repeated window and merges consecutive repeated windows into runs.
 * - Runs that start with the same window are reported together as one block.
 */
export function findDuplicates(fps: Fingerprint[]): Pick<Duplication, "analysedLines" | "duplicatedLines" | "blocks"> {
  let total = 0;
  let analysedLines = 0;
  for (const fp of fps) {
    analysedLines += fp.a.length;
    total += Math.max(0, fp.a.length - WINDOW + 1);
  }
  const all = new Float64Array(total);
  let k = 0;
  for (const fp of fps) {
    for (let i = 0; i + WINDOW <= fp.a.length; i++) all[k++] = windowHash(fp, i);
  }
  all.sort();
  const repeated = new Set<number>();
  for (let i = 1; i < all.length; i++) if (all[i] === all[i - 1]) repeated.add(all[i]!);

  let duplicatedLines = 0;
  const runs = new Map<number, { lines: number; location: { path: string; start: number; end: number } }[]>();
  for (const fp of fps) {
    if (fp.a.length < WINDOW) continue;
    const marked = new Uint8Array(fp.a.length);
    let runStart = -1;
    let runHash = 0;
    const closeRun = (lastWindow: number) => {
      const endIdx = lastWindow + WINDOW - 1;
      const entry = { lines: endIdx - runStart + 1, location: { path: fp.path, start: fp.lineNos[runStart]!, end: fp.lineNos[endIdx]! } };
      const list = runs.get(runHash);
      if (list) list.push(entry);
      else runs.set(runHash, [entry]);
      runStart = -1;
    };
    for (let i = 0; i + WINDOW <= fp.a.length; i++) {
      const h = windowHash(fp, i);
      if (repeated.has(h)) {
        if (runStart < 0) {
          runStart = i;
          runHash = h;
        }
        marked.fill(1, i, i + WINDOW);
      } else if (runStart >= 0) {
        closeRun(i - 1);
      }
    }
    if (runStart >= 0) closeRun(fp.a.length - WINDOW);
    for (const m of marked) duplicatedLines += m;
  }

  const blocks: DuplicateBlock[] = [...runs.values()]
    .filter((list) => list.length > 1)
    .map((list) => ({ lines: list.reduce((min, r) => Math.min(min, r.lines), Infinity), locations: list.map((r) => r.location) }))
    .sort((x, y) => y.lines * (y.locations.length - 1) - x.lines * (x.locations.length - 1));

  return { analysedLines, duplicatedLines, blocks };
}
