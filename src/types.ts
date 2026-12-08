export type Category = "programming" | "markup" | "data" | "docs";

export interface LanguageDef {
  name: string;
  category: Category;
  extensions?: string[];
  filenames?: string[];
  shebangs?: string[];
  lineComments?: string[];
  blockComments?: [string, string][];
  nestedComments?: boolean;
  /** A line comment opener counts only at line start or after whitespace (shell `$#`, YAML `"#fff"`). */
  commentNeedsSpace?: boolean;
  /** String delimiters that end at the end of the line when left open. */
  strings?: string[];
  /** String delimiters that may span lines. */
  multilineStrings?: string[];
  keywords?: string[];
  operators?: string[];
  ternary?: boolean;
}

export type MarkerKind = "TODO" | "FIXME" | "HACK" | "XXX";

export interface Marker {
  path: string;
  line: number;
  kind: MarkerKind;
  text: string;
}

export interface FileStats {
  path: string;
  language: string;
  category: Category;
  bytes: number;
  lines: number;
  code: number;
  comment: number;
  blank: number;
  complexity: number;
  isTest: boolean;
}

export interface LanguageStats {
  name: string;
  category: Category;
  files: number;
  lines: number;
  code: number;
  comment: number;
  blank: number;
  bytes: number;
  complexity: number;
  /** Share of source code lines (programming and markup); null for data and docs. */
  share: number | null;
}

export interface CategoryStats {
  category: Category;
  files: number;
  lines: number;
  code: number;
}

export interface DirNode {
  name: string;
  path: string;
  files: number;
  lines: number;
  code: number;
  languages: Record<string, number>;
  children: DirNode[];
}

export interface DuplicateLocation {
  path: string;
  start: number;
  end: number;
}

export interface DuplicateBlock {
  lines: number;
  locations: DuplicateLocation[];
}

export interface Duplication {
  /** False when the repeated-block search was turned off with --no-duplicates. */
  searched: boolean;
  analysedLines: number;
  duplicatedLines: number;
  identicalGroups: { code: number; paths: string[] }[];
  blocks: DuplicateBlock[];
}

export interface Dependency {
  manifest: string;
  ecosystem: string;
  name: string;
  version: string;
  scope: string;
}

export interface Tool {
  name: string;
  evidence: string;
}

export interface Dependencies {
  manifests: { path: string; ecosystem: string; count: number; error?: string }[];
  dependencies: Dependency[];
  tooling: Tool[];
}

export interface Contributor {
  name: string;
  email: string;
  commits: number;
  added: number;
  removed: number;
  first: number;
  last: number;
}

export interface FileChurn {
  path: string;
  commits: number;
  added: number;
  removed: number;
}

export interface GitStats {
  branch: string | null;
  commitsAnalysed: number;
  totalCommits: number;
  limit: number;
  firstCommit: number;
  lastCommit: number;
  contributors: Contributor[];
  monthly: { month: string; commits: number }[];
  churn: FileChurn[];
  last30: number;
  last90: number;
  activeAuthors90: number;
}

export type GitResult = { ok: true; stats: GitStats } | { ok: false; reason: string };

export interface Hotspot {
  path: string;
  language: string;
  complexity: number;
  commits: number;
  score: number;
}

export interface Skipped {
  excludedDirs: { path: string; reason: "default" | "gitignore" | "exclude" }[];
  excludedFiles: number;
  gitignoredFiles: number;
  symlinks: number;
  binary: string[];
  tooLarge: { path: string; bytes: number }[];
  generated: { path: string; reason: string }[];
  unreadable: string[];
  unrecognised: { extension: string; files: number }[];
}

export interface Report {
  meta: {
    tool: string;
    version: string;
    root: string;
    name: string;
    generatedAt: string;
    durationMs: number;
    maxFileSize: number;
    useGitignore: boolean;
    excludes: string[];
  };
  totals: { files: number; lines: number; code: number; comment: number; blank: number; bytes: number };
  sourceCode: number;
  languages: LanguageStats[];
  categories: CategoryStats[];
  tree: DirNode;
  files: FileStats[];
  sizeHistogram: { label: string; files: number }[];
  tests: {
    testFiles: number;
    testCode: number;
    otherFiles: number;
    otherCode: number;
    byLanguage: { language: string; testFiles: number; testCode: number; otherFiles: number; otherCode: number }[];
  };
  complexity: { total: number; per1k: number; top: FileStats[]; hotspots: Hotspot[] };
  duplication: Duplication;
  markers: { counts: Record<MarkerKind, number>; items: Marker[] };
  dependencies: Dependencies;
  git: GitResult;
  skipped: Skipped;
}
