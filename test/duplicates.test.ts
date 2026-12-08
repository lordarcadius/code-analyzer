import { afterAll, expect, test } from "bun:test";
import { countLines } from "../src/count";
import { findDuplicates, fingerprint, groupIdentical } from "../src/duplicates";
import { LANGUAGE_BY_NAME } from "../src/languages";
import { analyzeDir, cleanup, tempDir, writeTree } from "./helpers";

afterAll(cleanup);

const BLOCK = ["const alpha = compute(1);", "const beta = alpha * 2;", "log(beta);", "if (beta > 3) {", "notify(alpha);", "save(beta);"];

function fp(path: string, lines: string[]) {
  const counted = countLines(lines, LANGUAGE_BY_NAME.get("TypeScript")!);
  return fingerprint(path, lines, counted.kinds);
}

test("finds a 6-line block repeated in two files", () => {
  const r = findDuplicates([fp("a.ts", ["start();", ...BLOCK, "end();"]), fp("b.ts", ["other();", ...BLOCK, "finish();"])]);
  expect(r.blocks).toEqual([
    {
      lines: 6,
      locations: [
        { path: "a.ts", start: 2, end: 7 },
        { path: "b.ts", start: 2, end: 7 },
      ],
    },
  ]);
  expect(r.duplicatedLines).toBe(12);
  expect(r.analysedLines).toBe(16);
});

test("does not report a 5-line block", () => {
  const five = BLOCK.slice(0, 5);
  const r = findDuplicates([fp("a.ts", ["start();", ...five, "end();"]), fp("b.ts", ["other();", ...five, "finish();"])]);
  expect(r.blocks).toEqual([]);
  expect(r.duplicatedLines).toBe(0);
});

test("ignores blank, comment, import and brace-only lines when comparing", () => {
  const noisy = ["import { x } from './x';", BLOCK[0]!, "", BLOCK[1]!, "// note", BLOCK[2]!, "}", BLOCK[3]!, "});", BLOCK[4]!, BLOCK[5]!];
  const r = findDuplicates([fp("a.ts", noisy), fp("b.ts", BLOCK)]);
  expect(r.blocks).toHaveLength(1);
  expect(r.blocks[0]!.locations).toEqual([
    { path: "a.ts", start: 2, end: 11 },
    { path: "b.ts", start: 1, end: 6 },
  ]);
});

test("groups identical files and leaves out near-empty ones", () => {
  const groups = groupIdentical([
    { path: "a.ts", hash: 1n, code: 10 },
    { path: "b.ts", hash: 1n, code: 10 },
    { path: "c.ts", hash: 2n, code: 10 },
    { path: "x/__init__.py", hash: 3n, code: 0 },
    { path: "y/__init__.py", hash: 3n, code: 0 },
  ]);
  expect(groups).toEqual([{ code: 10, paths: ["a.ts", "b.ts"] }]);
});

test("--no-duplicates turns off the block search but still groups identical files", async () => {
  const root = tempDir();
  const text = `${BLOCK.join("\n")}\n`;
  writeTree(root, { "a.ts": `start();\n${text}`, "b.ts": `other();\n${text}`, "c.ts": text, "copy/c.ts": text });
  const on = await analyzeDir(root);
  expect(on.duplication.searched).toBe(true);
  expect(on.duplication.blocks.length).toBeGreaterThan(0);
  const off = await analyzeDir(root, { duplicates: false });
  expect(off.duplication).toEqual({ searched: false, analysedLines: 0, duplicatedLines: 0, blocks: [], identicalGroups: [{ code: 6, paths: ["c.ts", "copy/c.ts"] }] });
});

test("identical copies are reported once, not again as repeated blocks", async () => {
  const root = tempDir();
  const text = `${[...BLOCK, "done(alpha, beta);"].join("\n")}\n`;
  writeTree(root, { "a.ts": text, "copy/a.ts": text });
  const r = await analyzeDir(root);
  expect(r.duplication.identicalGroups).toEqual([{ code: 7, paths: ["a.ts", "copy/a.ts"] }]);
  expect(r.duplication.blocks).toEqual([]);
});
