import { basename } from "node:path";
import type { Dependencies, Dependency, Tool } from "./types";

type Parsed = Omit<Dependency, "manifest" | "ecosystem">;

interface ManifestType {
  ecosystem: string;
  matches: (path: string, name: string) => boolean;
  parse: (text: string) => Parsed[];
}

type Obj = Record<string, unknown>;

function isObj(v: unknown): v is Obj {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function entries(section: unknown, scope: string, skip: (name: string) => boolean = () => false): Parsed[] {
  if (!isObj(section)) return [];
  return Object.entries(section)
    .filter(([name]) => !skip(name))
    .map(([name, v]) => ({ name, version: versionOf(v), scope }));
}

function versionOf(v: unknown): string {
  if (typeof v === "string") return v;
  if (isObj(v)) {
    if (typeof v.version === "string") return v.version;
    if (typeof v.path === "string") return "path";
    if (typeof v.git === "string") return "git";
    if (typeof v.sdk === "string") return "sdk";
  }
  return "";
}

/** Splits a PEP 508 requirement such as `requests[socks]>=2.0; python_version<"3.8"` into name and version spec. */
function pep508(line: string, scope: string): Parsed | null {
  const m = /^([A-Za-z0-9][A-Za-z0-9._-]*)\s*(\[[^\]]*\])?\s*([^;]*)/.exec(line.trim());
  if (!m) return null;
  return { name: m[1]!, version: m[3]!.trim(), scope };
}

function parsePackageJson(text: string): Parsed[] {
  const pkg = JSON.parse(text) as Obj;
  return [
    ...entries(pkg.dependencies, "prod"),
    ...entries(pkg.devDependencies, "dev"),
    ...entries(pkg.peerDependencies, "peer"),
    ...entries(pkg.optionalDependencies, "optional"),
  ];
}

function parseRequirements(text: string): Parsed[] {
  return text
    .split("\n")
    .map((l) => l.replace(/(^|\s)#.*$/, "").trim())
    .filter((l) => l !== "" && !l.startsWith("-") && !/^[a-z+]+:\/\//.test(l))
    .map((l) => pep508(l, "prod"))
    .filter((d): d is Parsed => d !== null);
}

function parsePyproject(text: string): Parsed[] {
  const doc = Bun.TOML.parse(text) as Obj;
  const out: Parsed[] = [];
  const addAll = (list: unknown, scope: string) => {
    if (!Array.isArray(list)) return;
    for (const d of list) {
      const parsed = typeof d === "string" ? pep508(d, scope) : null;
      if (parsed) out.push(parsed);
    }
  };
  const project = isObj(doc.project) ? doc.project : {};
  addAll(project.dependencies, "prod");
  if (isObj(project["optional-dependencies"])) {
    for (const [group, list] of Object.entries(project["optional-dependencies"])) addAll(list, group);
  }
  const tool = isObj(doc.tool) ? doc.tool : {};
  const poetry = isObj(tool.poetry) ? tool.poetry : {};
  out.push(...entries(poetry.dependencies, "prod", (n) => n === "python"));
  out.push(...entries(poetry["dev-dependencies"], "dev"));
  if (isObj(poetry.group)) {
    for (const [group, body] of Object.entries(poetry.group)) {
      if (isObj(body)) out.push(...entries(body.dependencies, group));
    }
  }
  return out;
}

function parseGoMod(text: string): Parsed[] {
  const out: Parsed[] = [];
  let inBlock = false;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line.startsWith("require (")) {
      inBlock = true;
      continue;
    }
    if (inBlock && line === ")") {
      inBlock = false;
      continue;
    }
    const body = inBlock ? line : line.startsWith("require ") ? line.slice(8).trim() : null;
    if (!body) continue;
    const m = /^(\S+)\s+(\S+)(.*)$/.exec(body);
    if (m) out.push({ name: m[1]!, version: m[2]!, scope: m[3]!.includes("// indirect") ? "indirect" : "prod" });
  }
  return out;
}

function parseCargo(text: string): Parsed[] {
  const doc = Bun.TOML.parse(text) as Obj;
  return [
    ...entries(doc.dependencies, "prod"),
    ...entries(doc["dev-dependencies"], "dev"),
    ...entries(doc["build-dependencies"], "build"),
  ];
}

function xmlTag(block: string, tag: string): string {
  return new RegExp(`<${tag}>\\s*([^<]*?)\\s*</${tag}>`).exec(block)?.[1] ?? "";
}

function parsePom(text: string): Parsed[] {
  const out: Parsed[] = [];
  for (const m of text.matchAll(/<dependency>([\s\S]*?)<\/dependency>/g)) {
    const block = m[1]!;
    const group = xmlTag(block, "groupId");
    const artifact = xmlTag(block, "artifactId");
    if (!artifact) continue;
    out.push({ name: group ? `${group}:${artifact}` : artifact, version: xmlTag(block, "version"), scope: xmlTag(block, "scope") || "compile" });
  }
  return out;
}

const GRADLE_CONFIG = String.raw`\b(implementation|api|compileOnly|runtimeOnly|kapt|ksp|annotationProcessor|classpath|lintChecks|coreLibraryDesugaring|[a-z][A-Za-z]*(?:Implementation|Api|CompileOnly|RuntimeOnly))`;
const GRADLE_STRING = new RegExp(`${GRADLE_CONFIG}\\s*\\(?\\s*(?:platform\\(\\s*)?(["'])([^"']+)\\2`, "g");
const GRADLE_CATALOG = new RegExp(`${GRADLE_CONFIG}\\s*\\(?\\s*(?:platform\\(\\s*)?(libs\\.[\\w.]+)`, "g");

function parseGradle(text: string): Parsed[] {
  const out: Parsed[] = [];
  for (const m of text.matchAll(GRADLE_STRING)) {
    const parts = m[3]!.split(":");
    if (parts.length < 2) continue;
    out.push({ name: `${parts[0]}:${parts[1]}`, version: parts[2] ?? "", scope: m[1]! });
  }
  for (const m of text.matchAll(GRADLE_CATALOG)) out.push({ name: m[2]!, version: "catalog", scope: m[1]! });
  return out;
}

function parseVersionCatalog(text: string): Parsed[] {
  const doc = Bun.TOML.parse(text) as Obj;
  const versions = isObj(doc.versions) ? doc.versions : {};
  const resolve = (v: unknown): string => {
    if (typeof v === "string") return v;
    if (isObj(v) && typeof v.ref === "string") return String(versions[v.ref] ?? v.ref);
    return "";
  };
  const out: Parsed[] = [];
  if (isObj(doc.libraries)) {
    for (const [alias, lib] of Object.entries(doc.libraries)) {
      if (typeof lib === "string") {
        const [g, a, v] = lib.split(":");
        out.push({ name: `${g}:${a}`, version: v ?? "", scope: "library" });
      } else if (isObj(lib)) {
        const name = typeof lib.module === "string" ? lib.module : `${lib.group ?? ""}:${lib.name ?? alias}`;
        out.push({ name, version: resolve(lib.version), scope: "library" });
      }
    }
  }
  if (isObj(doc.plugins)) {
    for (const plugin of Object.values(doc.plugins)) {
      if (typeof plugin === "string") {
        const [id, v] = plugin.split(":");
        out.push({ name: id!, version: v ?? "", scope: "plugin" });
      } else if (isObj(plugin) && typeof plugin.id === "string") {
        out.push({ name: plugin.id, version: resolve(plugin.version), scope: "plugin" });
      }
    }
  }
  return out;
}

function parseGemfile(text: string): Parsed[] {
  const out: Parsed[] = [];
  let scope = "prod";
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    const group = /^group\s+(.+?)\s+do\b/.exec(line);
    if (group) {
      scope = group[1]!.replace(/[:\s]/g, "");
      continue;
    }
    if (line === "end") {
      scope = "prod";
      continue;
    }
    const gem = /^gem\s+["']([^"']+)["'](?:\s*,\s*["']([^"']+)["'])?/.exec(line);
    if (gem) out.push({ name: gem[1]!, version: gem[2] ?? "", scope });
  }
  return out;
}

function parseComposer(text: string): Parsed[] {
  const doc = JSON.parse(text) as Obj;
  const platform = (n: string) => n === "php" || n.startsWith("ext-");
  return [...entries(doc.require, "prod", platform), ...entries(doc["require-dev"], "dev", platform)];
}

function parsePubspec(text: string): Parsed[] {
  const doc = Bun.YAML.parse(text) as Obj;
  return [...entries(doc.dependencies, "prod"), ...entries(doc.dev_dependencies, "dev")];
}

function parseCsproj(text: string): Parsed[] {
  const out: Parsed[] = [];
  for (const m of text.matchAll(/<PackageReference\b([^>]*?)(\/>|>([\s\S]*?)<\/PackageReference>)/g)) {
    const attrs = m[1]!;
    const name = /Include="([^"]+)"/.exec(attrs)?.[1];
    if (!name) continue;
    const version = /Version="([^"]+)"/.exec(attrs)?.[1] ?? xmlTag(m[3] ?? "", "Version");
    out.push({ name, version, scope: "prod" });
  }
  return out;
}

const MANIFESTS: ManifestType[] = [
  { ecosystem: "npm", matches: (_, n) => n === "package.json", parse: parsePackageJson },
  { ecosystem: "PyPI", matches: (_, n) => /^requirements.*\.txt$/.test(n), parse: parseRequirements },
  { ecosystem: "PyPI", matches: (_, n) => n === "pyproject.toml", parse: parsePyproject },
  { ecosystem: "Go", matches: (_, n) => n === "go.mod", parse: parseGoMod },
  { ecosystem: "Cargo", matches: (_, n) => n === "Cargo.toml", parse: parseCargo },
  { ecosystem: "Maven", matches: (_, n) => n === "pom.xml", parse: parsePom },
  { ecosystem: "Gradle", matches: (_, n) => n === "build.gradle" || n === "build.gradle.kts", parse: parseGradle },
  { ecosystem: "Gradle", matches: (p, n) => n.endsWith(".versions.toml") && (p === `gradle/${n}` || p.endsWith(`/gradle/${n}`)), parse: parseVersionCatalog },
  { ecosystem: "RubyGems", matches: (_, n) => n === "Gemfile", parse: parseGemfile },
  { ecosystem: "Composer", matches: (_, n) => n === "composer.json", parse: parseComposer },
  { ecosystem: "pub", matches: (_, n) => n === "pubspec.yaml", parse: parsePubspec },
  { ecosystem: "NuGet", matches: (_, n) => n.endsWith(".csproj"), parse: parseCsproj },
];

export function manifestType(path: string): ManifestType | undefined {
  const name = basename(path);
  return MANIFESTS.find((m) => m.matches(path, name));
}

const TOOL_RULES: { name: string; test: (path: string, name: string) => boolean }[] = [
  { name: "Gradle", test: (_, n) => /^(build|settings)\.gradle(\.kts)?$/.test(n) || n === "gradlew" },
  { name: "Maven", test: (_, n) => n === "pom.xml" },
  { name: "npm", test: (_, n) => n === "package-lock.json" },
  { name: "Yarn", test: (_, n) => n === "yarn.lock" },
  { name: "pnpm", test: (_, n) => n === "pnpm-lock.yaml" },
  { name: "Bun", test: (_, n) => n === "bun.lock" || n === "bun.lockb" },
  { name: "Node.js package", test: (_, n) => n === "package.json" },
  { name: "TypeScript", test: (_, n) => /^tsconfig.*\.json$/.test(n) },
  { name: "Python packaging", test: (_, n) => ["pyproject.toml", "setup.py", "setup.cfg", "Pipfile"].includes(n) || /^requirements.*\.txt$/.test(n) },
  { name: "Go modules", test: (_, n) => n === "go.mod" },
  { name: "Cargo", test: (_, n) => n === "Cargo.toml" },
  { name: "Bundler", test: (_, n) => n === "Gemfile" },
  { name: "Composer", test: (_, n) => n === "composer.json" },
  { name: "Flutter / Dart pub", test: (_, n) => n === "pubspec.yaml" },
  { name: ".NET", test: (_, n) => /\.(csproj|fsproj|vbproj|sln)$/.test(n) },
  { name: "Docker", test: (_, n) => /^(Dockerfile|Containerfile)(\..+)?$/.test(n) || /^(docker-)?compose\.ya?ml$/.test(n) },
  { name: "GitHub Actions", test: (p) => /(^|\/)\.github\/workflows\/[^/]+\.ya?ml$/.test(p) },
  { name: "GitLab CI", test: (_, n) => n === ".gitlab-ci.yml" },
  { name: "Jenkins", test: (_, n) => n === "Jenkinsfile" },
  { name: "CircleCI", test: (p) => /(^|\/)\.circleci\/config\.ya?ml$/.test(p) },
  { name: "Azure Pipelines", test: (_, n) => n === "azure-pipelines.yml" },
  { name: "Bitbucket Pipelines", test: (_, n) => n === "bitbucket-pipelines.yml" },
  { name: "Make", test: (_, n) => n === "Makefile" || n === "GNUmakefile" },
  { name: "CMake", test: (_, n) => n === "CMakeLists.txt" },
  { name: "Bazel", test: (_, n) => ["WORKSPACE", "WORKSPACE.bazel", "MODULE.bazel", "BUILD.bazel"].includes(n) },
  { name: "Soong (Android.bp)", test: (_, n) => n === "Android.bp" },
  { name: "Android make (Android.mk)", test: (_, n) => n === "Android.mk" },
  { name: "Meson", test: (_, n) => n === "meson.build" },
];

/** Names each build, package and CI tool found, with the first file that shows it. */
export function detectTooling(paths: string[]): Tool[] {
  const found = new Map<string, string>();
  for (const p of paths) {
    const name = basename(p);
    for (const rule of TOOL_RULES) {
      if (!found.has(rule.name) && rule.test(p, name)) found.set(rule.name, p);
    }
  }
  return TOOL_RULES.filter((r) => found.has(r.name)).map((r) => ({ name: r.name, evidence: found.get(r.name)! }));
}

/** Reads each manifest and lists its dependencies; a manifest that fails to parse is reported with its error. */
export async function readDependencies(files: { rel: string; abs: string }[]): Promise<Dependencies> {
  const result: Dependencies = { manifests: [], dependencies: [], tooling: detectTooling(files.map((f) => f.rel)) };
  for (const f of files) {
    const type = manifestType(f.rel);
    if (!type) continue;
    try {
      const deps = type.parse(await Bun.file(f.abs).text());
      result.manifests.push({ path: f.rel, ecosystem: type.ecosystem, count: deps.length });
      for (const d of deps) result.dependencies.push({ manifest: f.rel, ecosystem: type.ecosystem, ...d });
    } catch (err) {
      result.manifests.push({ path: f.rel, ecosystem: type.ecosystem, count: 0, error: (err as Error).message });
    }
  }
  return result;
}
