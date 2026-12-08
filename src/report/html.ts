import { isSource } from "../aggregate";
import type {
  Category,
  Contributor,
  Dependency,
  DirNode,
  DuplicateBlock,
  DuplicateLocation,
  FileChurn,
  FileStats,
  GitStats,
  Hotspot,
  LanguageStats,
  Marker,
  MarkerKind,
  Report,
  Tool,
} from "../types";

type IdenticalGroup = Report["duplication"]["identicalGroups"][number];
type Manifest = Report["dependencies"]["manifests"][number];
type TestRow = Report["tests"]["byLanguage"][number];
type Month = GitStats["monthly"][number];
import { colourClasses, columns, legend, mixBar, rankedBars, shareBar, SLOT_COUNT, type Part } from "./charts";
import { CLIENT_SCRIPT } from "./client";
import { bytes, date, esc, fmt, pathHtml, pct, ratio } from "./format";
import { STYLES } from "./styles";

export const MAX_FILE_ROWS = 5000;
const MAX_MARKER_ROWS = 1000;
const MAX_DEPENDENCY_ROWS = 2000;
const MAX_LIST_ROWS = 200;
const MAX_TREE_ROWS = 2000;
const MAX_TREE_CHILDREN = 25;
const MAX_DUPLICATE_ROWS = 20;
const DUPLICATE_PATHS_SHOWN = 3;
const TOP_ROWS = 10;
const SHORT_HISTORY_MONTHS = 18;

const CATEGORY_LABELS: Record<Category, string> = {
  programming: "Programming",
  markup: "Markup",
  data: "Data",
  docs: "Docs",
};

const CODE_HINT = "Lines with code on them, including a line with code and a comment after it.";
const TOTAL_HINT = "Code, comment-only and blank lines added up.";
const MARKER_KINDS: MarkerKind[] = ["TODO", "FIXME", "HACK", "XXX"];

interface Column<T> {
  label: string;
  num?: boolean;
  cls?: string;
  /** Shown as the header's tooltip. */
  hint?: string;
  /** Cell text; escaped when rendered. */
  text?: (row: T) => string;
  /** Cell markup; the caller escapes any data inside it. */
  html?: (row: T) => string;
  /** Sort value for numeric columns. */
  sort?: (row: T) => number;
}

function num<T>(label: string, get: (row: T) => number, hint?: string): Column<T> {
  return { label, num: true, sort: get, text: (r) => fmt(get(r)), hint };
}

function col<T>(label: string, text: (row: T) => string, cls?: string): Column<T> {
  return { label, text, cls };
}

function pathCol<T>(label: string, get: (row: T) => string): Column<T> {
  return { label, cls: "path code", html: (r) => pathHtml(get(r)) };
}

function table<T>(cols: Column<T>[], rows: T[], opts: { id?: string; sortable?: boolean; wide?: boolean; cls?: string; rowAttrs?: (row: T) => string } = {}): string {
  const head = cols
    .map((c) => {
      const attrs = (c.num ? ' class="num"' : "") + (c.hint ? ` title="${esc(c.hint)}"` : "");
      return `<th scope="col"${attrs}>${opts.sortable ? `<button type="button">${esc(c.label)}</button>` : esc(c.label)}</th>`;
    })
    .join("");
  const body = rows
    .map((r) => {
      const cells = cols
        .map((c) => {
          const classes = [c.num ? "num" : "", c.cls ?? ""].filter(Boolean).join(" ");
          const attrs = (classes ? ` class="${classes}"` : "") + (c.sort ? ` data-v="${c.sort(r)}"` : "");
          return `<td${attrs}>${c.html ? c.html(r) : esc(c.text ? c.text(r) : "")}</td>`;
        })
        .join("");
      return `<tr${opts.rowAttrs ? opts.rowAttrs(r) : ""}>${cells}</tr>`;
    })
    .join("");
  const classes = [opts.sortable ? "sortable" : "", opts.wide ? "wide" : "", opts.cls ?? ""].filter(Boolean).join(" ");
  return `<table${opts.id ? ` id="${opts.id}"` : ""}${classes ? ` class="${classes}"` : ""}><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>`;
}

function scroll(html: string): string {
  return `<div class="scroll">${html}</div>`;
}

/** For short tables: scrolls sideways on narrow screens but never cuts rows off. */
function scrollX(html: string): string {
  return `<div class="scroll-x">${html}</div>`;
}

/** A page section: a heading on the page ground with at most one short line under it, then its cards. */
function section(id: string, title: string, subHtml: string, body: string): string {
  return `<section id="${id}" aria-labelledby="${id}-h"><div class="section-head"><h2 id="${id}-h">${esc(title)}</h2>${subHtml ? `<p>${subHtml}</p>` : ""}</div><div class="stack">${body}</div></section>`;
}

function card(title: string, body: string, metaHtml = ""): string {
  const head = title || metaHtml ? `<div class="card-head">${title ? `<h3>${esc(title)}</h3>` : ""}${metaHtml ? `<div class="meta">${metaHtml}</div>` : ""}</div>` : "";
  return `<div class="card">${head}${body}</div>`;
}

function tile(label: string, value: string, note = ""): string {
  return `<div class="tile"><div class="label">${esc(label)}</div><div class="value" title="${esc(value)}">${esc(value)}</div>${note ? `<div class="note">${esc(note)}</div>` : ""}</div>`;
}

function pill(text: string, kind = ""): string {
  return `<span class="pill${kind ? ` ${kind}` : ""}">${esc(text)}</span>`;
}

function capNote(shown: number, total: number, where: string): string {
  return total > shown ? `<p class="caption">Showing ${fmt(shown)} of ${fmt(total)}. ${esc(where)}</p>` : "";
}

function empty(text: string): string {
  return `<p class="empty">${esc(text)}</p>`;
}

function plural(n: number, one: string, many: string): string {
  return `${fmt(n)} ${n === 1 ? one : many}`;
}

/** The first few locations, then "and N more", so one long list cannot stretch its row. */
function someLocations(htmls: string[]): string {
  const shown = htmls.slice(0, DUPLICATE_PATHS_SHOWN).join("<br>");
  const rest = htmls.length - DUPLICATE_PATHS_SHOWN;
  return rest > 0 ? `${shown}<br><span class="more">and ${fmt(rest)} more</span>` : shown;
}

function filterBox(tableId: string, placeholder: string, extra = ""): string {
  return `<div class="filters" data-filter-for="${tableId}"><input type="search" placeholder="${esc(placeholder)}" aria-label="${esc(placeholder)}">${extra}</div>`;
}

function skippedFiles(r: Report): number {
  const s = r.skipped;
  return s.binary.length + s.tooLarge.length + s.generated.length + s.unrecognised.reduce((sum, u) => sum + u.files, 0);
}

function header(r: Report): string {
  const m = r.meta;
  const facts = [`<span class="code">${pathHtml(m.root)}</span>`];
  if (r.git.ok && r.git.stats.branch) facts.push(`Branch ${esc(r.git.stats.branch)}`);
  facts.push(`${esc(m.generatedAt.slice(0, 16).replace("T", " "))} UTC`);
  facts.push(`${esc(m.tool)} ${esc(m.version)}`);
  return `<header class="page-head"><h1>${esc(m.name)}</h1><p class="subtitle">${facts.join('<span class="sep" aria-hidden="true">·</span>')}</p></header>`;
}

function nav(r: Report): string {
  const items = [
    ["overview", "Overview"], ["languages", "Languages"], ["folders", "Folders"], ["files", "Files"],
    ["complexity", "Complexity"], ["tests", "Tests"], ["duplication", "Duplication"], ["todos", "TODOs"],
    ["dependencies", "Dependencies"], ["git", "Git"], ["skipped", "Skipped"],
  ];
  const links = items.map(([id, label]) => `<li><a href="#${id}">${esc(label!)}</a></li>`).join("");
  return `<nav class="side" aria-label="Sections"><div class="brand"><span class="brand-name" title="${esc(r.meta.name)}">${esc(r.meta.name)}</span><span class="brand-tag">Code report</span></div><ul>${links}</ul></nav>`;
}

function overview(r: Report): string {
  const t = r.totals;
  const skipped = skippedFiles(r);
  const largest = r.languages.find((l) => isSource(l.category));
  const tiles = [
    tile("Code lines", fmt(t.code), `of ${fmt(t.lines)} lines`),
    tile("Files", fmt(t.files), skipped > 0 ? `${fmt(skipped)} more skipped` : "none skipped"),
    tile("Languages", fmt(r.languages.length), largest ? `Largest: ${largest.name}` : ""),
    tile("Test code", pct(ratio(r.tests.testCode, r.tests.testCode + r.tests.otherCode)), plural(r.tests.testFiles, "test file", "test files")),
    r.duplication.searched
      ? tile("Duplicated code", pct(ratio(r.duplication.duplicatedLines, r.duplication.analysedLines)), `${fmt(r.duplication.duplicatedLines)} lines`)
      : tile("Duplicated code", "Off", "turned off with --no-duplicates"),
    r.git.ok
      ? tile("Commits", fmt(r.git.stats.totalCommits), plural(byName(r.git.stats.contributors).length, "contributor", "contributors"))
      : tile("TODO and FIXME", fmt(r.markers.items.length), "in comments"),
  ];

  const parts: Part[] = [
    { label: "Code", value: t.code, cls: "lcode", tip: `Code: ${fmt(t.code)} lines (${pct(ratio(t.code, t.lines))})` },
    { label: "Comments", value: t.comment, cls: "lcomment", tip: `Comments: ${fmt(t.comment)} lines (${pct(ratio(t.comment, t.lines))})` },
    { label: "Blank", value: t.blank, cls: "lblank", tip: `Blank: ${fmt(t.blank)} lines (${pct(ratio(t.blank, t.lines))})` },
  ].filter((p) => p.value > 0);
  const lines =
    t.lines === 0
      ? empty("No lines were counted.")
      : shareBar(parts, "Lines split into code, comments and blank lines") +
        legend(parts.map((p) => ({ label: p.label, cls: p.cls, value: fmt(p.value) }))) +
        `<p class="caption">Code lines have code on them, even with a comment after it. Comment lines hold only comments, and blank lines are empty or only spaces. Together they make up all ${fmt(t.lines)} lines.</p>`;

  return `<section id="overview" aria-labelledby="overview-h"><h2 id="overview-h" class="sr-only">Overview</h2><div class="stack"><div class="tiles six">${tiles.join("")}</div>${card("Lines", lines, `${fmt(t.lines)} lines`)}</div></section>`;
}

function languages(r: Report, cls: (name: string) => string): string {
  const source = r.languages.filter((l) => isSource(l.category));
  const rest = source.slice(SLOT_COUNT);
  const restCode = rest.reduce((s, l) => s + l.code, 0);
  const parts: Part[] = source.slice(0, SLOT_COUNT).map((l) => ({ label: l.name, value: l.code, cls: cls(l.name), tip: `${l.name}: ${fmt(l.code)} code lines (${pct(l.share ?? 0)})` }));
  if (restCode > 0) parts.push({ label: "Other", value: restCode, cls: "cother", tip: `Other (${plural(rest.length, "language", "languages")}): ${fmt(restCode)} code lines (${pct(ratio(restCode, r.sourceCode))})` });

  const share =
    source.length === 0
      ? empty("No programming or markup files were found.")
      : shareBar(parts, "Share of source code lines by language") + legend(parts.map((p) => ({ label: p.label, cls: p.cls, value: pct(ratio(p.value, r.sourceCode)) })));

  const langTable = table<LanguageStats>(
    [
      { label: "Language", cls: "nowrap", html: (l) => `<span class="dot ${isSource(l.category) ? cls(l.name) : ""}"></span>${esc(l.name)}` },
      col("Kind", (l) => CATEGORY_LABELS[l.category], "dim"),
      num("Files", (l) => l.files),
      num("Code lines", (l) => l.code, CODE_HINT),
      num("Total lines", (l) => l.lines, TOTAL_HINT),
      { label: "Share", num: true, sort: (l) => l.share ?? -1, text: (l) => (l.share === null ? "-" : pct(l.share)) },
    ],
    r.languages,
    { sortable: true, wide: true },
  );

  return section(
    "languages",
    "Languages",
    "The share counts code lines in programming and markup languages only, so data, config and docs files do not hide the code.",
    card("Share of source code", share + `<div class="gap"></div>` + scroll(langTable), plural(r.languages.length, "language", "languages")),
  );
}

function mixParts(node: DirNode, slotNames: string[], cls: (name: string) => string): Part[] {
  const parts: Part[] = [];
  let other = 0;
  for (const name of slotNames) {
    const v = node.languages[name] ?? 0;
    if (v > 0) parts.push({ label: name, value: v, cls: cls(name), tip: `${name}: ${fmt(v)} code lines (${pct(ratio(v, node.code))})` });
  }
  for (const [name, v] of Object.entries(node.languages)) if (!slotNames.includes(name)) other += v;
  if (other > 0) parts.push({ label: "Other", value: other, cls: "cother", tip: `Other: ${fmt(other)} code lines (${pct(ratio(other, node.code))})` });
  return parts;
}

function folders(r: Report, slotNames: string[], cls: (name: string) => string): string {
  const rows: string[] = [];
  let truncated = false;
  let usesOther = false;
  const row = (depth: number, nameHtml: string, files: number, code: number, mix: string) =>
    `<tr data-depth="${depth}"${depth > 1 ? " hidden" : ""}><td class="name" style="padding-left:${depth * 16}px">${nameHtml}</td><td class="num">${fmt(files)}</td><td class="num">${fmt(code)}</td><td>${mix}</td></tr>`;

  const visit = (node: DirNode, depth: number) => {
    if (rows.length >= MAX_TREE_ROWS) {
      truncated = true;
      return;
    }
    const toggle = node.children.length > 0 ? `<button type="button" class="toggle" aria-expanded="${depth === 0}" aria-label="Show or hide ${esc(node.name)}"></button>` : `<span class="spacer"></span>`;
    const parts = mixParts(node, slotNames, cls);
    if (parts.some((p) => p.cls === "cother")) usesOther = true;
    rows.push(row(depth, `${toggle}${esc(node.name)}${depth === 0 ? "" : "/"}`, node.files, node.code, mixBar(parts)));
    node.children.slice(0, MAX_TREE_CHILDREN).forEach((child) => visit(child, depth + 1));
    const rest = node.children.slice(MAX_TREE_CHILDREN);
    if (rest.length > 0 && rows.length < MAX_TREE_ROWS) {
      const sum = (get: (n: DirNode) => number) => rest.reduce((s, n) => s + get(n), 0);
      rows.push(row(depth + 1, `<span class="spacer"></span><span class="more">${plural(rest.length, "more folder", "more folders")}</span>`, sum((n) => n.files), sum((n) => n.code), ""));
    }
  };
  visit(r.tree, 0);

  const legendItems = slotNames.map((n) => ({ label: n, cls: cls(n) }));
  if (usesOther) legendItems.push({ label: "Other", cls: "cother" });
  const tableHtml = `<table id="dir-tree" class="tree wide"><thead><tr><th scope="col">Folder</th><th scope="col" class="num">Files</th><th scope="col" class="num" title="${esc(CODE_HINT)}">Code lines</th><th scope="col">Language mix</th></tr></thead><tbody>${rows.join("")}</tbody></table>`;
  const note = truncated ? `<p class="caption">The tree stops at ${fmt(MAX_TREE_ROWS)} rows. The full tree is in the JSON output (--json).</p>` : "";
  return section(
    "folders",
    "Folders",
    `Sorted by code lines, with the ${fmt(MAX_TREE_CHILDREN)} largest subfolders of each folder.`,
    card("", (legendItems.length > 1 ? legend(legendItems) + `<div class="gap"></div>` : "") + scroll(tableHtml) + note),
  );
}

function filesSection(r: Report): string {
  const shown = r.files.slice(0, MAX_FILE_ROWS);
  const langOptions = [...new Set(shown.map((f) => f.language))].sort().map((l) => `<option value="${esc(l)}">${esc(l)}</option>`).join("");
  const filters = filterBox("file-table", "Filter by path", `<select aria-label="Filter files by language"><option value="">All languages</option>${langOptions}</select>`);
  const all = table<FileStats>(
    [
      pathCol("File", (f) => f.path),
      col("Language", (f) => f.language, "nowrap"),
      num("Code lines", (f) => f.code, CODE_HINT),
      num("Total lines", (f) => f.lines, TOTAL_HINT),
      { label: "Complexity", num: true, sort: (f) => f.complexity, text: (f) => (f.category === "programming" ? fmt(f.complexity) : "-") },
      { label: "Test", html: (f) => (f.isTest ? pill("Test", "data") : "") },
    ],
    shown,
    { id: "file-table", sortable: true, wide: true, rowAttrs: (f) => ` data-lang="${esc(f.language)}"` },
  );
  const caption = `<p class="caption">Code lines have code on them. Total lines also count comment-only and blank lines. Select a column name to sort by it.</p>`;
  return section(
    "files",
    "Files",
    "",
    card("All files", filters + scroll(all) + caption + capNote(shown.length, r.files.length, "The largest files are shown. The full list is in the JSON output (--json)."), plural(r.files.length, "file", "files")),
  );
}

function complexitySection(r: Report): string {
  const c = r.complexity;
  const top =
    c.top.length === 0
      ? empty("No decision points were found.")
      : scrollX(
          table<FileStats>(
            [
              pathCol("File", (f) => f.path),
              num("Complexity", (f) => f.complexity),
              num("Code lines", (f) => f.code, CODE_HINT),
              { label: "Per 100 lines", num: true, sort: (f) => ratio(f.complexity, f.code), text: (f) => (ratio(f.complexity, f.code) * 100).toFixed(1) },
            ],
            c.top.slice(0, TOP_ROWS),
            { sortable: true },
          ),
        );
  const hotspots = !r.git.ok
    ? empty(`Hotspots need git history, which is not available: ${r.git.reason}.`)
    : c.hotspots.length === 0
      ? empty("No file has both decision points and commits.")
      : scrollX(table<Hotspot>([pathCol("File", (h) => h.path), num("Complexity", (h) => h.complexity), num("Commits", (h) => h.commits), num("Score", (h) => h.score)], c.hotspots.slice(0, TOP_ROWS), { sortable: true }));
  return section(
    "complexity",
    "Complexity",
    `Decision points per file (if, loops, case, catch, &amp;&amp;, ||), estimated from keywords: ${esc(c.per1k.toFixed(1))} per 1,000 code lines.`,
    `<div class="grid2">${card("Most complex files", top)}${card("Hotspots", hotspots, "Complexity times commits")}</div>`,
  );
}

function testsSection(r: Report): string {
  const t = r.tests;
  const rows = table<TestRow>(
    [
      col("Language", (x) => x.language),
      num("Test files", (x) => x.testFiles),
      num("Test code", (x) => x.testCode),
      num("Other code", (x) => x.otherCode),
      { label: "Test share", num: true, sort: (x) => ratio(x.testCode, x.testCode + x.otherCode), text: (x) => pct(ratio(x.testCode, x.testCode + x.otherCode)) },
    ],
    t.byLanguage,
    { sortable: true },
  );
  return section(
    "tests",
    "Tests",
    "Test files are found by path and name, such as test/ folders and *.test.* or *Test.kt files.",
    card("Test code by language", t.byLanguage.length === 0 ? empty("No programming files were found.") : scroll(rows), `${pct(ratio(t.testCode, t.testCode + t.otherCode))} test code`),
  );
}

function duplicationSection(r: Report): string {
  const d = r.duplication;
  const groups = d.identicalGroups.slice(0, MAX_DUPLICATE_ROWS);
  const identical =
    groups.length === 0
      ? empty("No identical files.")
      : scroll(table<IdenticalGroup>([num("Code lines", (g) => g.code), num("Copies", (g) => g.paths.length), { label: "Files", cls: "path code", html: (g) => someLocations(g.paths.map(pathHtml)) }], groups)) +
        capNote(groups.length, d.identicalGroups.length, "The largest groups are shown. The full list is in the JSON output (--json).");
  const shownBlocks = d.blocks.slice(0, MAX_DUPLICATE_ROWS);
  const where = (l: DuplicateLocation) => `${pathHtml(l.path)}<span class="nowrap">:${l.start}-${l.end}</span>`;
  const blocks = !d.searched
    ? empty("The repeated-block search was turned off with --no-duplicates.")
    : shownBlocks.length === 0
      ? empty("No repeated blocks.")
      : scroll(table<DuplicateBlock>([num("Lines", (b) => b.lines), num("Copies", (b) => b.locations.length), { label: "Where", cls: "path code", html: (b) => someLocations(b.locations.map(where)) }], shownBlocks)) +
        capNote(shownBlocks.length, d.blocks.length, "The largest blocks are shown. The full list is in the JSON output (--json).");
  const sub = d.searched
    ? `Runs of 6 or more matching code lines in programming files: ${esc(pct(ratio(d.duplicatedLines, d.analysedLines)))} of ${esc(fmt(d.analysedLines))} compared lines.`
    : "Files with identical content. The repeated-block search was turned off with --no-duplicates.";
  return section(
    "duplication",
    "Duplication",
    sub,
    `<div class="grid2">${card("Repeated blocks", blocks, d.searched ? plural(d.blocks.length, "block", "blocks") : "")}${card("Identical files", identical, plural(d.identicalGroups.length, "group", "groups"))}</div>`,
  );
}

function markersSection(r: Report): string {
  const m = r.markers;
  const counts = MARKER_KINDS.filter((k) => m.counts[k] > 0).map((k) => pill(`${k} ${fmt(m.counts[k])}`)).join("");
  const shown = m.items.slice(0, MAX_MARKER_ROWS);
  const body =
    m.items.length === 0
      ? empty("No TODO, FIXME, HACK or XXX comments were found.")
      : filterBox("marker-table", "Filter markers") +
        scroll(table<Marker>([{ label: "Marker", html: (x) => pill(x.kind) }, pathCol("Where", (x) => `${x.path}:${x.line}`), col("Text", (x) => x.text)], shown, { id: "marker-table", sortable: true, wide: true })) +
        capNote(shown.length, m.items.length, "The full list is in the JSON output (--json).");
  return section("todos", "TODO and FIXME", "Markers at the start of a comment, or followed by a colon or bracket.", card("All markers", body, counts));
}

function dependenciesSection(r: Report): string {
  const d = r.dependencies;
  const tools =
    d.tooling.length === 0
      ? empty("No build, package or CI files were found.")
      : `<div class="pills">${d.tooling.map((t: Tool) => `<span class="pill" tabindex="0" data-tip="Found in ${esc(t.evidence)}">${esc(t.name)}</span>`).join("")}</div>`;
  const hasProblem = d.manifests.some((x) => x.error);
  const manifests =
    d.manifests.length === 0
      ? empty("No manifests were found.")
      : scroll(
          table<Manifest>(
            [pathCol("Manifest", (x) => x.path), col("Ecosystem", (x) => x.ecosystem), num("Dependencies", (x) => x.count), ...(hasProblem ? [col<Manifest>("Problem", (x) => x.error ?? "")] : [])],
            d.manifests,
            { sortable: true },
          ),
        );
  const shown = d.dependencies.slice(0, MAX_DEPENDENCY_ROWS);
  const deps =
    d.dependencies.length === 0
      ? ""
      : card(
          "All dependencies",
          filterBox("dep-table", "Filter dependencies") +
            scroll(table<Dependency>([col("Package", (x) => x.name), col("Version", (x) => x.version), col("Scope", (x) => x.scope), col("Ecosystem", (x) => x.ecosystem), pathCol("Manifest", (x) => x.manifest)], shown, { id: "dep-table", sortable: true, wide: true })) +
            capNote(shown.length, d.dependencies.length, "The full list is in the JSON output (--json)."),
          plural(d.dependencies.length, "dependency", "dependencies"),
        );
  return section(
    "dependencies",
    "Dependencies",
    "Read from manifest files. Nothing is looked up online, so versions are shown as written.",
    `<div class="grid2">${card("Build, package and CI tools", tools)}${card("Manifests", manifests, plural(d.manifests.length, "manifest", "manifests"))}</div>` + deps,
  );
}

/**
 * Axis labels that do not overlap: each month in a short history, else each January, thinned to a stride.
 * - Phones get a wider stride; the labels between hide there ("minor").
 */
function monthLabels(months: Month[]): { label: string; show: boolean; minor: boolean }[] {
  const short = months.length <= SHORT_HISTORY_MONTHS;
  const count = short ? months.length : months.filter((m) => m.month.endsWith("-01")).length;
  const wide = Math.ceil(count / (short ? 10 : 16));
  const narrow = wide * Math.ceil(count / wide / (short ? 4 : 7));
  let k = -1;
  return months.map((m) => {
    if (!short && !m.month.endsWith("-01")) return { label: "", show: false, minor: false };
    k++;
    return { label: short ? m.month : m.month.slice(0, 4), show: k % wide === 0, minor: k % narrow !== 0 };
  });
}

/** Contributors are keyed by email in git; the page shows no emails, so one name with several emails is one person here, as in `git shortlog`. */
function byName(people: Contributor[]): Contributor[] {
  const merged = new Map<string, Contributor>();
  for (const c of people) {
    const m = merged.get(c.name);
    merged.set(c.name, m ? { ...m, commits: m.commits + c.commits, added: m.added + c.added, removed: m.removed + c.removed, first: Math.min(m.first, c.first), last: Math.max(m.last, c.last) } : c);
  }
  return [...merged.values()].sort((a, b) => b.commits - a.commits);
}

function gitSection(g: GitStats): string {
  const limited = g.limit > 0 && g.commitsAnalysed >= g.limit;
  const everyone = byName(g.contributors);
  const tiles = [
    tile("Commits", fmt(g.totalCommits), `${fmt(g.last90)} in the last 90 days`),
    tile("Contributors", fmt(everyone.length), `${fmt(g.activeAuthors90)} active in the last 90 days`),
    tile("First commit", date(g.firstCommit), limited ? "in the analysed range" : ""),
    tile("Last commit", date(g.lastCommit)),
  ].join("");
  const labels = monthLabels(g.monthly);
  const monthly = columns(
    g.monthly.map((m, i) => ({
      label: labels[i]!.label,
      value: m.commits,
      tip: `${m.month}: ${plural(m.commits, "commit", "commits")}`,
      showLabel: labels[i]!.show,
      minor: labels[i]!.minor,
    })),
  );
  const monthlyTable = `<details class="quiet"><summary>Show as a table</summary>${table<Month>([col("Month", (m) => m.month), num("Commits", (m) => m.commits)], g.monthly)}</details>`;
  const people = everyone.slice(0, TOP_ROWS);
  const contributors =
    rankedBars(people.map((c) => ({ label: c.name, value: c.commits, display: fmt(c.commits), tip: `${c.name}: ${plural(c.commits, "commit", "commits")}, +${fmt(c.added)} -${fmt(c.removed)} lines, last on ${date(c.last)}` }))) +
    (everyone.length > people.length ? `<p class="caption">${plural(everyone.length - people.length, "more contributor is", "more contributors are")} not shown.</p>` : "");
  const churn = scrollX(table<FileChurn>([pathCol("File", (f) => f.path), num("Commits", (f) => f.commits)], g.churn.slice(0, TOP_ROWS), { sortable: true }));
  const sub = limited
    ? `The newest ${fmt(g.commitsAnalysed)} of ${fmt(g.totalCommits)} commits that touch this folder, without merges. Use --git-max-commits 0 to read all of them.`
    : "Every commit that touches this folder, without merges.";
  return section(
    "git",
    "Git",
    esc(sub),
    `<div class="tiles four">${tiles}</div>` +
      card("Commits per month", monthly + monthlyTable, plural(g.monthly.length, "month", "months")) +
      `<div class="grid2">${card("Contributors", contributors, "By commits")}${card("Most changed files", churn)}</div>`,
  );
}

function skippedSection(r: Report): string {
  const s = r.skipped;
  const unrecognisedFiles = s.unrecognised.reduce((sum, u) => sum + u.files, 0);
  const counts = [
    s.excludedDirs.length > 0 ? plural(s.excludedDirs.length, "folder", "folders") : "",
    s.gitignoredFiles > 0 ? `${plural(s.gitignoredFiles, "file", "files")} in .gitignore` : "",
    s.excludedFiles > 0 ? `${plural(s.excludedFiles, "file", "files")} matched by --exclude` : "",
    unrecognisedFiles > 0 ? `${plural(unrecognisedFiles, "file", "files")} of unrecognised types` : "",
    s.generated.length > 0 ? plural(s.generated.length, "generated file", "generated files") : "",
    s.binary.length > 0 ? plural(s.binary.length, "binary file", "binary files") : "",
    s.tooLarge.length > 0 ? `${plural(s.tooLarge.length, "file", "files")} over ${bytes(r.meta.maxFileSize)}` : "",
    s.unreadable.length > 0 ? plural(s.unreadable.length, "unreadable path", "unreadable paths") : "",
    s.symlinks > 0 ? `${plural(s.symlinks, "symlink", "symlinks")}, not followed` : "",
  ].filter(Boolean);
  const sentence = counts.length === 0 ? "Nothing was left out." : `Left out of the counts: ${counts.length === 1 ? counts[0] : `${counts.slice(0, -1).join(", ")} and ${counts.at(-1)}`}.`;

  const part = <T,>(title: string, rows: T[], cols: Column<T>[]) =>
    rows.length === 0 ? "" : `<div class="fold-part"><h3>${esc(title)}</h3>${scroll(table(cols, rows.slice(0, MAX_LIST_ROWS)))}${capNote(Math.min(rows.length, MAX_LIST_ROWS), rows.length, "The full list is in the JSON output (--json).")}</div>`;
  const reasonLabel = { default: "Always excluded", gitignore: ".gitignore", exclude: "--exclude" };
  const parts =
    part("Excluded folders", s.excludedDirs, [pathCol("Folder", (d) => d.path), col("Reason", (d) => reasonLabel[d.reason])]) +
    part("Unrecognised extensions", s.unrecognised, [col("Extension", (u) => u.extension), num("Files", (u) => u.files)]) +
    part("Generated files", s.generated, [pathCol("File", (g) => g.path), col("Reason", (g) => g.reason)]) +
    part("Too large", s.tooLarge, [pathCol("File", (f) => f.path), { label: "Size", num: true, sort: (f) => f.bytes, text: (f) => bytes(f.bytes) }]) +
    part("Binary files", s.binary, [pathCol("File", (p) => p)]) +
    part("Unreadable", s.unreadable, [pathCol("Path", (p) => p)]);
  return section("skipped", "Skipped", esc(sentence), parts ? `<details class="card fold"><summary>Show what was skipped</summary>${parts}</details>` : "");
}

/** Renders the whole report as one self-contained HTML page: inline styles and script, no external resources. */
export function renderHtml(r: Report): string {
  const slotNames = r.languages.filter((l) => isSource(l.category)).slice(0, SLOT_COUNT).map((l) => l.name);
  const cls = colourClasses(slotNames);
  const body = [
    overview(r),
    languages(r, cls),
    folders(r, slotNames, cls),
    filesSection(r),
    complexitySection(r),
    testsSection(r),
    duplicationSection(r),
    markersSection(r),
    dependenciesSection(r),
    r.git.ok ? gitSection(r.git.stats) : section("git", "Git", "", card("", empty(`No git history: ${r.git.reason}.`))),
    skippedSection(r),
  ].join("\n");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${esc(r.meta.name)}: code report</title>
<style>${STYLES}</style>
</head>
<body>
<div class="shell">
${nav(r)}
<div class="canvas">
<main>
${header(r)}
${body}
<footer>Made offline by ${esc(r.meta.tool)} ${esc(r.meta.version)} in ${esc((r.meta.durationMs / 1000).toFixed(1))} s. Nothing left this computer.</footer>
</main>
</div>
</div>
<div id="tip" role="tooltip" hidden></div>
<script>${CLIENT_SCRIPT}</script>
</body>
</html>
`;
}
