import type {
  Category,
  CategoryStats,
  DirNode,
  FileStats,
  GitResult,
  Hotspot,
  LanguageStats,
  Marker,
  MarkerKind,
  Report,
} from "./types";

const CATEGORIES: Category[] = ["programming", "markup", "data", "docs"];
const SIZE_BINS: { label: string; max: number }[] = [
  { label: "0-49", max: 50 },
  { label: "50-199", max: 200 },
  { label: "200-499", max: 500 },
  { label: "500-999", max: 1000 },
  { label: "1,000+", max: Infinity },
];
const TOP_COUNT = 20;

export function isSource(category: Category): boolean {
  return category === "programming" || category === "markup";
}

function languageStats(files: FileStats[]): { languages: LanguageStats[]; sourceCode: number } {
  const map = new Map<string, LanguageStats>();
  for (const f of files) {
    let s = map.get(f.language);
    if (!s) {
      s = { name: f.language, category: f.category, files: 0, lines: 0, code: 0, comment: 0, blank: 0, bytes: 0, complexity: 0, share: null };
      map.set(f.language, s);
    }
    s.files++;
    s.lines += f.lines;
    s.code += f.code;
    s.comment += f.comment;
    s.blank += f.blank;
    s.bytes += f.bytes;
    s.complexity += f.complexity;
  }
  const languages = [...map.values()].sort((a, b) => b.code - a.code || b.lines - a.lines || a.name.localeCompare(b.name));
  const sourceCode = languages.filter((l) => isSource(l.category)).reduce((sum, l) => sum + l.code, 0);
  for (const l of languages) l.share = isSource(l.category) ? (sourceCode === 0 ? 0 : l.code / sourceCode) : null;
  return { languages, sourceCode };
}

function categoryStats(files: FileStats[]): CategoryStats[] {
  return CATEGORIES.map((category) => {
    const inCat = files.filter((f) => f.category === category);
    return {
      category,
      files: inCat.length,
      lines: inCat.reduce((s, f) => s + f.lines, 0),
      code: inCat.reduce((s, f) => s + f.code, 0),
    };
  });
}

function buildTree(rootName: string, files: FileStats[]): DirNode {
  const root: DirNode = { name: rootName, path: "", files: 0, lines: 0, code: 0, languages: {}, children: [] };
  const index = new Map<string, DirNode>([["", root]]);
  for (const f of files) {
    const segments = f.path.split("/").slice(0, -1);
    const chain = [root];
    let path = "";
    for (const seg of segments) {
      path = path === "" ? seg : `${path}/${seg}`;
      let node = index.get(path);
      if (!node) {
        node = { name: seg, path, files: 0, lines: 0, code: 0, languages: {}, children: [] };
        index.set(path, node);
        chain[chain.length - 1]!.children.push(node);
      }
      chain.push(node);
    }
    for (const node of chain) {
      node.files++;
      node.lines += f.lines;
      node.code += f.code;
      node.languages[f.language] = (node.languages[f.language] ?? 0) + f.code;
    }
  }
  const sort = (node: DirNode) => {
    node.children.sort((a, b) => b.code - a.code || a.name.localeCompare(b.name));
    node.children.forEach(sort);
  };
  sort(root);
  return root;
}

function testStats(files: FileStats[]): Report["tests"] {
  const byLang = new Map<string, Report["tests"]["byLanguage"][number]>();
  const tests: Report["tests"] = { testFiles: 0, testCode: 0, otherFiles: 0, otherCode: 0, byLanguage: [] };
  for (const f of files) {
    if (f.category !== "programming") continue;
    let row = byLang.get(f.language);
    if (!row) {
      row = { language: f.language, testFiles: 0, testCode: 0, otherFiles: 0, otherCode: 0 };
      byLang.set(f.language, row);
    }
    if (f.isTest) {
      row.testFiles++;
      row.testCode += f.code;
      tests.testFiles++;
      tests.testCode += f.code;
    } else {
      row.otherFiles++;
      row.otherCode += f.code;
      tests.otherFiles++;
      tests.otherCode += f.code;
    }
  }
  tests.byLanguage = [...byLang.values()].sort((a, b) => b.testCode + b.otherCode - (a.testCode + a.otherCode));
  return tests;
}

function hotspots(files: FileStats[], git: GitResult): Hotspot[] {
  if (!git.ok) return [];
  const commitsByPath = new Map(git.stats.churn.map((c) => [c.path, c.commits]));
  return files
    .filter((f) => f.complexity > 0 && commitsByPath.has(f.path))
    .map((f) => {
      const commits = commitsByPath.get(f.path)!;
      return { path: f.path, language: f.language, complexity: f.complexity, commits, score: f.complexity * commits };
    })
    .sort((a, b) => b.score - a.score || a.path.localeCompare(b.path))
    .slice(0, TOP_COUNT);
}

export interface AggregateInput {
  meta: Report["meta"];
  files: FileStats[];
  markers: Marker[];
  duplication: Report["duplication"];
  dependencies: Report["dependencies"];
  git: GitResult;
  skipped: Report["skipped"];
}

/** Builds the report from per-file results: language, category and directory totals, tests, complexity and hotspots. */
export function buildReport(input: AggregateInput): Report {
  const files = [...input.files].sort((a, b) => b.code - a.code || a.path.localeCompare(b.path));
  const { languages, sourceCode } = languageStats(files);
  const programming = files.filter((f) => f.category === "programming");
  const programmingCode = programming.reduce((s, f) => s + f.code, 0);
  const totalComplexity = programming.reduce((s, f) => s + f.complexity, 0);

  const counts: Record<MarkerKind, number> = { TODO: 0, FIXME: 0, HACK: 0, XXX: 0 };
  for (const m of input.markers) counts[m.kind]++;

  return {
    meta: input.meta,
    totals: {
      files: files.length,
      lines: files.reduce((s, f) => s + f.lines, 0),
      code: files.reduce((s, f) => s + f.code, 0),
      comment: files.reduce((s, f) => s + f.comment, 0),
      blank: files.reduce((s, f) => s + f.blank, 0),
      bytes: files.reduce((s, f) => s + f.bytes, 0),
    },
    sourceCode,
    languages,
    categories: categoryStats(files),
    tree: buildTree(input.meta.name, files),
    files,
    sizeHistogram: SIZE_BINS.map((bin, i) => ({
      label: bin.label,
      files: files.filter((f) => f.code >= (SIZE_BINS[i - 1]?.max ?? 0) && f.code < bin.max).length,
    })),
    tests: testStats(files),
    complexity: {
      total: totalComplexity,
      per1k: programmingCode === 0 ? 0 : (totalComplexity / programmingCode) * 1000,
      top: [...programming].sort((a, b) => b.complexity - a.complexity || a.path.localeCompare(b.path)).filter((f) => f.complexity > 0).slice(0, TOP_COUNT),
      hotspots: hotspots(files, input.git),
    },
    duplication: input.duplication,
    markers: { counts, items: [...input.markers].sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line) },
    dependencies: input.dependencies,
    git: input.git,
    skipped: input.skipped,
  };
}
