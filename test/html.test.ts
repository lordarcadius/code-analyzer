import { afterAll, beforeAll, expect, test } from "bun:test";
import { CLIENT_SCRIPT } from "../src/report/client";
import { renderHtml } from "../src/report/html";
import type { Report } from "../src/types";
import { analyzeDir, cleanup, tempDir, writeTree } from "./helpers";

afterAll(cleanup);

const EVIL_NAME = "<img src=x onerror=alert(1)>.js";
let html = "";
let name = "";

beforeAll(async () => {
  const root = tempDir();
  writeTree(root, {
    [EVIL_NAME]: "// TODO: <script>alert(1)</script>\nconst a = 1;\n",
    "package.json": JSON.stringify({ dependencies: { '"><svg onload=x>': "<b>1</b>" } }),
  });
  const report: Report = await analyzeDir(root);
  report.git = {
    ok: true,
    stats: {
      branch: "<i>main</i>",
      commitsAnalysed: 1,
      totalCommits: 1,
      limit: 10000,
      firstCommit: 1700000000,
      lastCommit: 1700000000,
      contributors: [{ name: "<b onmouseover=x>Eve</b>", email: '"eve"@x', commits: 1, added: 1, removed: 0, first: 1700000000, last: 1700000000 }],
      monthly: [{ month: "2023-11", commits: 1 }],
      churn: [{ path: EVIL_NAME, commits: 1, added: 1, removed: 0 }],
      last30: 0,
      last90: 0,
      activeAuthors90: 0,
    },
  };
  name = report.meta.name;
  html = renderHtml(report);
});

test("names the project in the title and the heading", () => {
  expect(html).toContain(`<title>${name}: code report</title>`);
  expect(html).toContain(`<h1>${name}</h1>`);
});

test("says what code, comment and blank lines are", () => {
  expect(html).toContain("Code lines have code on them, even with a comment after it.");
});

test("escapes file names, marker text, dependency names and git authors", () => {
  expect(html).not.toContain("<img src=x");
  expect(html).toContain("&lt;img src=x onerror=alert(1)&gt;.js");
  expect(html).not.toContain("<script>alert(1)</script>");
  expect(html).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
  expect(html).not.toContain("<svg onload");
  expect(html).not.toContain("<b>1</b>");
  expect(html).not.toContain("<b onmouseover");
  expect(html).not.toContain("<i>main</i>");
  expect(html).toContain("&lt;b onmouseover=x&gt;Eve&lt;/b&gt;");
});

test("leaves contributor emails out of the page", () => {
  expect(html).not.toContain("eve&quot;@x");
  expect(html).not.toContain('eve"@x');
});

test("the only script is the fixed client script, with no report data inside it", () => {
  const scripts = [...html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g)];
  expect(scripts).toHaveLength(1);
  expect(scripts[0]![1]).toBe(CLIENT_SCRIPT);
});

test("loads nothing from the network", () => {
  expect(html).not.toMatch(/\b(src|href)\s*=\s*["']?\s*(https?:)?\/\//i);
  expect(html).not.toMatch(/@import|url\(\s*["']?https?:/i);
});
