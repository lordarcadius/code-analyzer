import { isSource } from "../aggregate";
import type {
  Category,
  CategoryStats,
  Contributor,
  Dependency,
  DirNode,
  DuplicateBlock,
  FileChurn,
  FileStats,
  GitStats,
  Hotspot,
  LanguageStats,
  Marker,
  Report,
  Tool,
} from "../types";

type IdenticalGroup = Report["duplication"]["identicalGroups"][number];
type Manifest = Report["dependencies"]["manifests"][number];
type TestRow = Report["tests"]["byLanguage"][number];
type Month = GitStats["monthly"][number];
import { colourClasses, columns, legend, rankedBars, segmentedBar, SLOT_COUNT, thinBar, type Part } from "./charts";
import { CLIENT_SCRIPT } from "./client";
import { bytes, date, esc, fmt, pct, ratio } from "./format";
import { STYLES } from "./styles";

export const MAX_FILE_ROWS = 5000;
const MAX_MARKER_ROWS = 1000;
const MAX_DEPENDENCY_ROWS = 2000;
const MAX_LIST_ROWS = 200;
const MAX_TREE_ROWS = 2000;
const MAX_TREE_CHILDREN = 25;
const MAX_CONTRIBUTOR_ROWS = 500;
const MAX_DUPLICATE_ROWS = 50;
const TOP_BARS = 15;
const TOP_CONTRIBUTOR_BARS = 10;
const TOP_CHURN = 20;
const MONTH_LABELS_ALL_MAX = 18;

const CATEGORY_LABELS: Record<Category, string> = {
  programming: "Programming",
  markup: "Markup and styles",
  data: "Data and config",
  docs: "Docs",
};

interface Column<T> {
  label: string;
  num?: boolean;
  cls?: string;
  /** Cell text; escaped when rendered. */
  text?: (row: T) => string;
  /** Cell markup; the caller escapes any data inside it. */
  html?: (row: T) => string;
  /** Sort value for numeric columns. */
  sort?: (row: T) => number;
}

function num<T>(label: string, get: (row: T) => number): Column<T> {
  return { label, num: true, sort: get, text: (r) => fmt(get(r)) };
}

function col<T>(label: string, text: (row: T) => string, cls?: string): Column<T> {
  return { label, text, cls };
}

function table<T>(cols: Column<T>[], rows: T[], opts: { id?: string; sortable?: boolean; rowAttrs?: (row: T) => string } = {}): string {
  const head = cols
    .map((c) => `<th scope="col"${c.num ? ' class="num"' : ""}>${opts.sortable ? `<button type="button">${esc(c.label)}</button>` : esc(c.label)}</th>`)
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
  const classes = opts.sortable ? ' class="sortable"' : "";
  return `<table${opts.id ? ` id="${opts.id}"` : ""}${classes}><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>`;
}

function section(id: string, title: string, subHtml: string, body: string): string {
  return `<section id="${id}"><h2>${esc(title)}</h2>${subHtml ? `<p class="sub">${subHtml}</p>` : ""}${body}</section>`;
}

function card(title: string, body: string): string {
  return `<div class="card">${title ? `<h3>${esc(title)}</h3>` : ""}${body}</div>`;
}

function tile(label: string, value: string, detail = ""): string {
  return `<div class="tile"><div class="label">${esc(label)}</div><div class="value">${esc(value)}</div>${detail ? `<div class="detail">${esc(detail)}</div>` : ""}</div>`;
}

function capNote(shown: number, total: number, where: string): string {
  return total > shown ? `<p class="note">Showing ${fmt(shown)} of ${fmt(total)}. ${esc(where)}</p>` : "";
}

function empty(text: string): string {
  return `<p class="muted">${esc(text)}</p>`;
}

function header(r: Report): string {
  const m = r.meta;
  return `<header class="top"><h1>Code report: ${esc(m.name)}</h1><p><span class="mono">${esc(m.root)}</span></p><p>Generated ${esc(m.generatedAt.replace("T", " ").slice(0, 19))} UTC by ${esc(m.tool)} ${esc(m.version)} in ${esc((m.durationMs / 1000).toFixed(1))} s</p></header>`;
}

function nav(r: Report): string {
  const items = [
    ["summary", "Summary"], ["languages", "Languages"], ["directories", "Directories"], ["files", "Files"],
    ["complexity", "Complexity"], ["tests", "Tests"], ["duplication", "Duplication"], ["markers", "TODO/FIXME"],
    ["dependencies", "Dependencies"], ...(r.git.ok ? [["git", "Git"]] : []), ["skipped", "Skipped"],
  ];
  return `<nav class="sections" aria-label="Sections"><ul>${items.map(([id, label]) => `<li><a href="#${id}">${esc(label!)}</a></li>`).join("")}</ul></nav>`;
}

function summary(r: Report): string {
  const t = r.totals;
  const programmingCode = r.tests.testCode + r.tests.otherCode;
  const skippedCount = r.skipped.binary.length + r.skipped.tooLarge.length + r.skipped.generated.length + r.skipped.unrecognised.reduce((s, u) => s + u.files, 0);
  const tiles = [
    tile("Files analysed", fmt(t.files), `${fmt(skippedCount)} more skipped`),
    tile("Total lines", fmt(t.lines), bytes(t.bytes)),
    tile("Code lines", fmt(t.code), `${fmt(r.sourceCode)} in programming and markup`),
    tile("Comment lines", fmt(t.comment), `${pct(ratio(t.comment, t.code + t.comment))} of code and comments`),
    tile("Blank lines", fmt(t.blank)),
    tile("Languages", fmt(r.languages.length), r.languages[0] ? `Largest: ${r.languages[0].name}` : ""),
    tile("Test code", pct(ratio(r.tests.testCode, programmingCode)), `${fmt(r.tests.testFiles)} test files`),
    r.duplication.searched
      ? tile("Duplicated code", pct(ratio(r.duplication.duplicatedLines, r.duplication.analysedLines)), `${fmt(r.duplication.duplicatedLines)} lines`)
      : tile("Duplicated code", "Off", "--no-duplicates"),
    tile("TODO and FIXME", fmt(r.markers.items.length)),
    tile("Dependencies", fmt(r.dependencies.dependencies.length), `${fmt(r.dependencies.manifests.length)} manifests`),
  ];
  if (r.git.ok) {
    tiles.push(tile("Commits", fmt(r.git.stats.totalCommits), r.git.stats.branch ? `on ${r.git.stats.branch}` : ""));
    tiles.push(tile("Contributors", fmt(r.git.stats.contributors.length), `${fmt(r.git.stats.activeAuthors90)} active in 90 days`));
  }
  return section("summary", "Summary", "", `<div class="tiles">${tiles.join("")}</div>`);
}

function languages(r: Report, cls: (name: string) => string): string {
  const source = r.languages.filter((l) => isSource(l.category));
  const top = source.slice(0, SLOT_COUNT);
  const rest = source.slice(SLOT_COUNT);
  const restCode = rest.reduce((s, l) => s + l.code, 0);
  const parts: Part[] = top.map((l) => ({ label: l.name, value: l.code, cls: cls(l.name), tip: `${l.name}: ${fmt(l.code)} code lines (${pct(l.share ?? 0)})` }));
  if (restCode > 0) parts.push({ label: "Other", value: restCode, cls: "cother", tip: `Other (${rest.length} languages): ${fmt(restCode)} code lines (${pct(ratio(restCode, r.sourceCode))})` });

  const shareCard =
    source.length === 0
      ? card("Share of source code", empty("No programming or markup files were found."))
      : card(
          "Share of source code",
          segmentedBar(parts, r.sourceCode, "Share of source code lines by language") +
            legend(parts.map((p) => ({ label: p.label, cls: p.cls }))) +
            `<h3 style="margin-top:20px">Languages ranked by code lines</h3>` +
            rankedBars(source.slice(0, TOP_BARS).map((l) => ({ label: l.name, value: l.code, display: pct(l.share ?? 0), tip: `${l.name}: ${fmt(l.code)} code lines in ${fmt(l.files)} files` }))),
        );

  const langTable = table<LanguageStats>(
    [
      { label: "Language", cls: "nowrap", html: (l) => `<span class="swatch ${isSource(l.category) ? cls(l.name) : ""}"></span>${esc(l.name)}` },
      col("Category", (l) => CATEGORY_LABELS[l.category]),
      num("Files", (l) => l.files),
      num("Code", (l) => l.code),
      num("Comments", (l) => l.comment),
      num("Blank", (l) => l.blank),
      num("Lines", (l) => l.lines),
      { label: "Share", num: true, sort: (l) => l.share ?? -1, text: (l) => (l.share === null ? "-" : pct(l.share)) },
      { label: "Complexity", num: true, sort: (l) => l.complexity, text: (l) => (l.category === "programming" ? fmt(l.complexity) : "-") },
    ],
    r.languages,
    { sortable: true },
  );

  const categoryCard = card(
    "Code lines by category",
    rankedBars(r.categories.map((c) => ({ label: CATEGORY_LABELS[c.category], value: c.code, display: fmt(c.code), tip: `${CATEGORY_LABELS[c.category]}: ${fmt(c.files)} files, ${fmt(c.code)} code lines, ${fmt(c.lines)} lines` }))) +
      `<div style="margin-top:16px">${table<CategoryStats>(
        [col("Category", (c) => CATEGORY_LABELS[c.category]), num("Files", (c) => c.files), num("Code", (c) => c.code), num("Lines", (c) => c.lines)],
        r.categories,
      )}</div>`,
  );

  return section(
    "languages",
    "Languages",
    "Share is measured over code lines in programming and markup languages. Data, config and docs are listed but not counted in the share.",
    shareCard + card("All languages", `<div class="scroll">${langTable}</div>`) + categoryCard,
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

function directories(r: Report, slotNames: string[], cls: (name: string) => string): string {
  const rows: string[] = [];
  let truncated = false;
  const row = (depth: number, nameHtml: string, files: number, code: number, lines: number, mix: string) =>
    `<tr data-depth="${depth}"${depth > 1 ? " hidden" : ""}><td class="name" style="padding-left:${10 + depth * 18}px">${nameHtml}</td><td class="num">${fmt(files)}</td><td class="num">${fmt(code)}</td><td class="num">${fmt(lines)}</td><td>${mix}</td></tr>`;

  const visit = (node: DirNode, depth: number) => {
    if (rows.length >= MAX_TREE_ROWS) {
      truncated = true;
      return;
    }
    const toggle = node.children.length > 0 ? `<button type="button" class="toggle" aria-expanded="${depth === 0}" aria-label="Show or hide ${esc(node.name)}"></button>` : `<span class="spacer"></span>`;
    rows.push(row(depth, `${toggle}${esc(node.name)}${depth === 0 ? "" : "/"}`, node.files, node.code, node.lines, thinBar(mixParts(node, slotNames, cls))));
    node.children.slice(0, MAX_TREE_CHILDREN).forEach((child) => visit(child, depth + 1));
    const rest = node.children.slice(MAX_TREE_CHILDREN);
    if (rest.length > 0 && rows.length < MAX_TREE_ROWS) {
      const sum = (get: (n: DirNode) => number) => rest.reduce((s, n) => s + get(n), 0);
      rows.push(row(depth + 1, `<span class="spacer"></span><span class="muted">${fmt(rest.length)} more folders</span>`, sum((n) => n.files), sum((n) => n.code), sum((n) => n.lines), ""));
    }
  };
  visit(r.tree, 0);

  const legendItems = slotNames.map((n) => ({ label: n, cls: cls(n) }));
  legendItems.push({ label: "Other", cls: "cother" });
  const tableHtml = `<table id="dir-tree" class="tree"><thead><tr><th scope="col">Folder</th><th scope="col" class="num">Files</th><th scope="col" class="num">Code</th><th scope="col" class="num">Lines</th><th scope="col">Language mix</th></tr></thead><tbody>${rows.join("")}</tbody></table>`;
  const note = truncated ? `<p class="note">The tree is cut at ${fmt(MAX_TREE_ROWS)} rows. The full tree is in the JSON output (--json).</p>` : "";
  return section(
    "directories",
    "Directories",
    `Folders sorted by code lines. Each folder shows its ${fmt(MAX_TREE_CHILDREN)} largest subfolders.`,
    card("", legend(legendItems) + `<div class="scroll" style="margin-top:12px">${tableHtml}</div>${note}`),
  );
}

function filesSection(r: Report): string {
  const largest = table<FileStats>([col("File", (f) => f.path, "path"), col("Language", (f) => f.language), num("Code", (f) => f.code), num("Lines", (f) => f.lines)], r.files.slice(0, 20));
  const histogram = columns(
    r.sizeHistogram.map((b) => ({ label: b.label, value: b.files, tip: `${b.label} code lines: ${fmt(b.files)} files`, showLabel: true })),
    true,
  );
  const shown = r.files.slice(0, MAX_FILE_ROWS);
  const langOptions = [...new Set(shown.map((f) => f.language))].sort().map((l) => `<option value="${esc(l)}">${esc(l)}</option>`).join("");
  const filters = `<div class="filters" data-filter-for="file-table"><input type="search" placeholder="Filter by path" aria-label="Filter files by path"><select aria-label="Filter files by language"><option value="">All languages</option>${langOptions}</select></div>`;
  const all = table<FileStats>(
    [
      col("File", (f) => f.path, "path"),
      col("Language", (f) => f.language),
      num("Code", (f) => f.code),
      num("Comments", (f) => f.comment),
      num("Blank", (f) => f.blank),
      num("Lines", (f) => f.lines),
      { label: "Complexity", num: true, sort: (f) => f.complexity, text: (f) => (f.category === "programming" ? fmt(f.complexity) : "-") },
      col("Test", (f) => (f.isTest ? "Yes" : "")),
    ],
    shown,
    { id: "file-table", sortable: true, rowAttrs: (f) => ` data-lang="${esc(f.language)}"` },
  );
  return section(
    "files",
    "Files",
    "",
    `<div class="grid2">${card("Largest files by code lines", largest)}${card("Files by size (code lines)", histogram)}</div>` +
      card("All files", filters + `<div class="scroll">${all}</div>` + capNote(shown.length, r.files.length, "The largest files are shown. The full list is in the JSON output (--json).")),
  );
}

function complexitySection(r: Report): string {
  const c = r.complexity;
  const tiles = `<div class="tiles">${tile("Total complexity", fmt(c.total))}${tile("Per 1,000 code lines", c.per1k.toFixed(1))}</div>`;
  const top =
    c.top.length === 0
      ? empty("No decision points were found.")
      : table<FileStats>(
          [col("File", (f) => f.path, "path"), col("Language", (f) => f.language), num("Complexity", (f) => f.complexity), num("Code", (f) => f.code), { label: "Per 100 lines", num: true, sort: (f) => ratio(f.complexity, f.code), text: (f) => (ratio(f.complexity, f.code) * 100).toFixed(1) }],
          c.top,
          { sortable: true },
        );
  const hotspots = !r.git.ok
    ? empty(`Hotspots need git history, which is not available: ${r.git.reason}.`)
    : c.hotspots.length === 0
      ? empty("No file has both decision points and commits.")
      : table<Hotspot>([col("File", (h) => h.path, "path"), col("Language", (h) => h.language), num("Complexity", (h) => h.complexity), num("Commits", (h) => h.commits), num("Score", (h) => h.score)], c.hotspots, { sortable: true });
  return section(
    "complexity",
    "Complexity",
    "Decision points (if, loops, case, catch, &amp;&amp;, || and ternaries) counted per file in programming languages. This is an estimate from keywords, not a full parse, and it is per file, not per function. Hotspots rank files by complexity times the number of commits that changed them.",
    tiles + `<div class="grid2" style="margin-top:12px">${card("Most complex files", top)}${card("Hotspots", hotspots)}</div>`,
  );
}

function testsSection(r: Report): string {
  const t = r.tests;
  const tiles = `<div class="tiles">${tile("Test code", pct(ratio(t.testCode, t.testCode + t.otherCode)), `${fmt(t.testCode)} of ${fmt(t.testCode + t.otherCode)} lines`)}${tile("Test files", fmt(t.testFiles), `${fmt(t.otherFiles)} other files`)}</div>`;
  const rows = table<TestRow>(
    [
      col("Language", (x) => x.language),
      num("Test files", (x) => x.testFiles),
      num("Test code", (x) => x.testCode),
      num("Other files", (x) => x.otherFiles),
      num("Other code", (x) => x.otherCode),
      { label: "Test share", num: true, sort: (x) => ratio(x.testCode, x.testCode + x.otherCode), text: (x) => pct(ratio(x.testCode, x.testCode + x.otherCode)) },
    ],
    t.byLanguage,
    { sortable: true },
  );
  return section(
    "tests",
    "Tests",
    "Test files are found by path: test/, tests/, __tests__/ and androidTest/ folders, and names such as *.test.*, *.spec.*, *_test.go, *Test.java, *Test.kt and test_*.py.",
    tiles + card("Test code by language", t.byLanguage.length === 0 ? empty("No programming files were found.") : rows),
  );
}

function duplicationSection(r: Report): string {
  const d = r.duplication;
  const tiles = d.searched
    ? `<div class="tiles">${tile("Duplicated", pct(ratio(d.duplicatedLines, d.analysedLines)), `${fmt(d.duplicatedLines)} of ${fmt(d.analysedLines)} lines`)}${tile("Identical file groups", fmt(d.identicalGroups.length))}${tile("Repeated blocks", fmt(d.blocks.length))}</div>`
    : `<div class="tiles">${tile("Identical file groups", fmt(d.identicalGroups.length))}</div>`;
  const groups = d.identicalGroups.slice(0, MAX_DUPLICATE_ROWS);
  const identical =
    groups.length === 0
      ? empty("No identical files.")
      : `<div class="scroll">${table<IdenticalGroup>([num("Code lines", (g) => g.code), num("Copies", (g) => g.paths.length), { label: "Files", html: (g) => g.paths.map((p) => esc(p)).join("<br>"), cls: "path" }], groups)}</div>` +
        capNote(groups.length, d.identicalGroups.length, "The largest groups are shown. The full list is in the JSON output (--json).");
  const shownBlocks = d.blocks.slice(0, MAX_DUPLICATE_ROWS);
  const blocks = !d.searched
    ? empty("The repeated-block search was turned off with --no-duplicates.")
    : shownBlocks.length === 0
      ? empty("No repeated blocks.")
      : `<div class="scroll">${table<DuplicateBlock>(
          [num("Lines", (b) => b.lines), num("Copies", (b) => b.locations.length), { label: "Where", html: (b) => b.locations.map((l) => `${esc(l.path)}:${l.start}-${l.end}`).join("<br>"), cls: "path" }],
          shownBlocks,
        )}</div>` + capNote(shownBlocks.length, d.blocks.length, "The largest blocks are shown. The full list is in the JSON output (--json).");
  return section(
    "duplication",
    "Duplication",
    "Repeated blocks are runs of 6 or more matching code lines in programming files. Lines are compared after trimming; blank, comment, import and brace-only lines are ignored, and the percentage is measured over the remaining lines.",
    tiles + card("Identical files", identical) + card("Repeated blocks", blocks),
  );
}

function markersSection(r: Report): string {
  const m = r.markers;
  const tiles = `<div class="tiles">${(["TODO", "FIXME", "HACK", "XXX"] as const).map((k) => tile(k, fmt(m.counts[k]))).join("")}</div>`;
  const shown = m.items.slice(0, MAX_MARKER_ROWS);
  const body =
    m.items.length === 0
      ? empty("No markers found in comments.")
      : `<div class="filters" data-filter-for="marker-table"><input type="search" placeholder="Filter markers" aria-label="Filter markers"></div>` +
        `<div class="scroll">${table<Marker>([col("Marker", (x) => x.kind), col("File", (x) => x.path, "path"), num("Line", (x) => x.line), col("Text", (x) => x.text)], shown, { id: "marker-table", sortable: true })}</div>` +
        capNote(shown.length, m.items.length, "The full list is in the JSON output (--json).");
  return section("markers", "TODO/FIXME", "TODO, FIXME, HACK and XXX in comments, where the marker starts the comment or is followed by a colon or bracket.", tiles + card("", body));
}

function dependenciesSection(r: Report): string {
  const d = r.dependencies;
  const tiles = `<div class="tiles">${tile("Dependencies", fmt(d.dependencies.length))}${tile("Manifests", fmt(d.manifests.length))}${tile("Tools found", fmt(d.tooling.length))}</div>`;
  const tooling = d.tooling.length === 0 ? empty("No build, package or CI files found.") : table<Tool>([col("Tool", (t) => t.name), col("Found in", (t) => t.evidence, "path")], d.tooling);
  const manifests =
    d.manifests.length === 0
      ? empty("No manifests found.")
      : `<div class="scroll">${table<Manifest>([col("Manifest", (x) => x.path, "path"), col("Ecosystem", (x) => x.ecosystem), num("Dependencies", (x) => x.count), col("Problem", (x) => x.error ?? "")], d.manifests, { sortable: true })}</div>`;
  const shown = d.dependencies.slice(0, MAX_DEPENDENCY_ROWS);
  const deps =
    d.dependencies.length === 0
      ? ""
      : card(
          "All dependencies",
          `<div class="filters" data-filter-for="dep-table"><input type="search" placeholder="Filter dependencies" aria-label="Filter dependencies"></div>` +
            `<div class="scroll">${table<Dependency>([col("Package", (x) => x.name), col("Version", (x) => x.version), col("Scope", (x) => x.scope), col("Ecosystem", (x) => x.ecosystem), col("Manifest", (x) => x.manifest, "path")], shown, { id: "dep-table", sortable: true })}</div>` +
            capNote(shown.length, d.dependencies.length, "The full list is in the JSON output (--json)."),
        );
  return section(
    "dependencies",
    "Dependencies",
    "Read from manifest files only. Nothing is looked up online, so versions are as written and there are no update or vulnerability checks.",
    tiles + `<div class="grid2" style="margin-top:12px">${card("Build, package and CI tools", tooling)}${card("Manifests", manifests)}</div>` + deps,
  );
}

function monthLabel(month: string, index: number, count: number): boolean {
  return count <= MONTH_LABELS_ALL_MAX || month.endsWith("-01") || index === 0;
}

function gitSection(g: GitStats): string {
  const limited = g.limit > 0 && g.commitsAnalysed >= g.limit;
  const tiles = [
    tile("Branch", g.branch ?? "(detached)"),
    tile("Commits", fmt(g.totalCommits), limited ? `Newest ${fmt(g.commitsAnalysed)} analysed` : "All analysed"),
    tile("Contributors", fmt(g.contributors.length)),
    tile("First commit", date(g.firstCommit), limited ? "in the analysed range" : ""),
    tile("Last commit", date(g.lastCommit)),
    tile("Last 30 days", fmt(g.last30), "commits"),
    tile("Last 90 days", fmt(g.last90), `commits by ${fmt(g.activeAuthors90)} authors`),
  ].join("");
  const monthly = columns(
    g.monthly.map((m, i) => ({
      label: g.monthly.length <= MONTH_LABELS_ALL_MAX ? m.month : m.month.slice(0, 4),
      value: m.commits,
      tip: `${m.month}: ${fmt(m.commits)} commits`,
      showLabel: monthLabel(m.month, i, g.monthly.length),
    })),
    false,
  );
  const monthlyTable = `<details><summary>Show as table</summary>${table<Month>([col("Month", (m) => m.month), num("Commits", (m) => m.commits)], g.monthly)}</details>`;
  const people = g.contributors.slice(0, MAX_CONTRIBUTOR_ROWS);
  const contributors =
    rankedBars(g.contributors.slice(0, TOP_CONTRIBUTOR_BARS).map((c) => ({ label: c.name, value: c.commits, display: fmt(c.commits), tip: `${c.name}: ${fmt(c.commits)} commits, +${fmt(c.added)} -${fmt(c.removed)} lines` }))) +
    `<div class="scroll" style="margin-top:16px">${table<Contributor>([col("Name", (c) => c.name), col("Email", (c) => c.email), num("Commits", (c) => c.commits), num("Added", (c) => c.added), num("Removed", (c) => c.removed), col("First", (c) => date(c.first)), col("Last", (c) => date(c.last))], people, { sortable: true })}</div>` +
    capNote(people.length, g.contributors.length, "The full list is in the JSON output (--json).");
  const churn = table<FileChurn>([col("File", (f) => f.path, "path"), num("Commits", (f) => f.commits), num("Added", (f) => f.added), num("Removed", (f) => f.removed)], g.churn.slice(0, TOP_CHURN), { sortable: true });
  const sub = limited
    ? `Based on the newest ${fmt(g.commitsAnalysed)} of ${fmt(g.totalCommits)} commits that touch this folder, without merges. Use --git-max-commits 0 to read all of them.`
    : "Based on every commit that touches this folder, without merges.";
  return section(
    "git",
    "Git",
    esc(sub),
    `<div class="tiles">${tiles}</div>` + card("Commits per month", monthly + monthlyTable) + `<div class="grid2" style="margin-top:12px">${card("Contributors", contributors)}${card("Most changed files", churn)}</div>`,
  );
}

function skippedSection(r: Report): string {
  const s = r.skipped;
  const unrecognisedFiles = s.unrecognised.reduce((sum, u) => sum + u.files, 0);
  const tiles = [
    tile("Excluded folders", fmt(s.excludedDirs.length)),
    tile("Ignored by .gitignore", fmt(s.gitignoredFiles), "files"),
    tile("Excluded by --exclude", fmt(s.excludedFiles), "files"),
    tile("Unrecognised", fmt(unrecognisedFiles), "files"),
    tile("Generated", fmt(s.generated.length), "files"),
    tile("Binary", fmt(s.binary.length), "files"),
    tile("Too large", fmt(s.tooLarge.length), `over ${bytes(r.meta.maxFileSize)}`),
    tile("Unreadable", fmt(s.unreadable.length)),
    tile("Symlinks", fmt(s.symlinks), "not followed"),
  ].join("");
  const list = <T,>(title: string, rows: T[], cols: Column<T>[]) =>
    rows.length === 0 ? "" : card(title, `<div class="scroll">${table(cols, rows.slice(0, MAX_LIST_ROWS))}</div>` + capNote(Math.min(rows.length, MAX_LIST_ROWS), rows.length, "The full list is in the JSON output (--json)."));
  const reasonLabel = { default: "Always excluded", gitignore: ".gitignore", exclude: "--exclude" };
  return section(
    "skipped",
    "Skipped",
    "Files and folders left out of the counts, and why.",
    `<div class="tiles">${tiles}</div>` +
      list("Unrecognised extensions", s.unrecognised, [col("Extension", (u) => u.extension), num("Files", (u) => u.files)]) +
      list("Excluded folders", s.excludedDirs, [col("Folder", (d) => d.path, "path"), col("Reason", (d) => reasonLabel[d.reason])]) +
      list("Generated files", s.generated, [col("File", (g) => g.path, "path"), col("Reason", (g) => g.reason)]) +
      list("Too large", s.tooLarge, [col("File", (f) => f.path, "path"), { label: "Size", num: true, sort: (f) => f.bytes, text: (f) => bytes(f.bytes) }]) +
      list("Binary files", s.binary, [col("File", (p) => p, "path")]) +
      list("Unreadable", s.unreadable, [col("Path", (p) => p, "path")]),
  );
}

/** Renders the whole report as one self-contained HTML page: inline styles and script, no external resources. */
export function renderHtml(r: Report): string {
  const slotNames = r.languages.filter((l) => isSource(l.category)).slice(0, SLOT_COUNT).map((l) => l.name);
  const cls = colourClasses(slotNames);
  const body = [
    summary(r),
    languages(r, cls),
    directories(r, slotNames, cls),
    filesSection(r),
    complexitySection(r),
    testsSection(r),
    duplicationSection(r),
    markersSection(r),
    dependenciesSection(r),
    r.git.ok ? gitSection(r.git.stats) : section("git", "Git", "", card("", empty(`No git insights: ${r.git.reason}.`))),
    skippedSection(r),
  ].join("\n");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Code report: ${esc(r.meta.name)}</title>
<style>${STYLES}</style>
</head>
<body>
${header(r)}
${nav(r)}
<main>
${body}
</main>
<footer>Made offline by ${esc(r.meta.tool)} ${esc(r.meta.version)}. No data left this computer.</footer>
<div id="tip" role="tooltip" hidden></div>
<script>${CLIENT_SCRIPT}</script>
</body>
</html>
`;
}
