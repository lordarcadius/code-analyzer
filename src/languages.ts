import { basename, extname } from "node:path";
import type { LanguageDef } from "./types";

const C_STYLE = {
  lineComments: ["//"],
  blockComments: [["/*", "*/"]] as [string, string][],
  strings: ['"', "'"],
  operators: ["&&", "||"],
};
const HASH = { lineComments: ["#"], strings: ['"', "'"] };
const HTML_COMMENT = [["<!--", "-->"]] as [string, string][];

const KW_C = ["if", "for", "while", "case", "catch"];
const KW_CSHARP = [...KW_C, "foreach"];
const KW_GO = ["if", "for", "case"];
const KW_KOTLIN = ["if", "for", "while", "when", "catch"];
const KW_SWIFT = ["if", "for", "while", "repeat", "case", "catch", "guard"];
const KW_RUST = ["if", "for", "while", "loop", "match"];
const KW_PYTHON = ["if", "elif", "for", "while", "except", "case", "and", "or"];
const KW_RUBY = ["if", "elsif", "unless", "for", "while", "until", "when", "rescue", "and", "or"];
const KW_SHELL = ["if", "elif", "for", "while", "until", "case"];
const KW_PHP = ["if", "elseif", "for", "foreach", "while", "case", "catch", "and", "or"];
const KW_LUA = ["if", "elseif", "for", "while", "repeat", "and", "or"];
const KW_PERL = ["if", "elsif", "unless", "for", "foreach", "while", "until"];
const KW_LISP = ["if", "when", "unless", "cond", "case"];
const KW_ML = ["if", "for", "while", "match", "when"];

const C_FAMILY = { ...C_STYLE, keywords: KW_C, ternary: true };
const JS_FAMILY = { ...C_STYLE, multilineStrings: ["`"], keywords: KW_C, ternary: true };

export const LANGUAGES: LanguageDef[] = [
  // Programming
  { name: "JavaScript", category: "programming", extensions: [".js", ".mjs", ".cjs", ".jsx"], shebangs: ["node", "nodejs", "bun", "deno"], ...JS_FAMILY },
  { name: "TypeScript", category: "programming", extensions: [".ts", ".mts", ".cts", ".tsx"], shebangs: ["ts-node", "tsx"], ...JS_FAMILY },
  { name: "Java", category: "programming", extensions: [".java"], ...C_FAMILY, multilineStrings: ['"""'] },
  { name: "Kotlin", category: "programming", extensions: [".kt", ".kts"], ...C_STYLE, nestedComments: true, multilineStrings: ['"""'], keywords: KW_KOTLIN },
  { name: "Scala", category: "programming", extensions: [".scala", ".sc"], ...C_STYLE, multilineStrings: ['"""'], keywords: KW_C },
  { name: "Groovy", category: "programming", extensions: [".groovy", ".gvy", ".gradle"], filenames: ["Jenkinsfile"], ...C_FAMILY, multilineStrings: ['"""', "'''"] },
  { name: "C", category: "programming", extensions: [".c"], ...C_FAMILY },
  { name: "C++", category: "programming", extensions: [".cpp", ".cc", ".cxx", ".c++", ".hpp", ".hh", ".hxx", ".h++", ".ipp", ".tpp", ".inl", ".ino"], ...C_FAMILY },
  { name: "C/C++ Header", category: "programming", extensions: [".h"], ...C_FAMILY },
  { name: "Objective-C", category: "programming", extensions: [".m"], ...C_FAMILY },
  { name: "Objective-C++", category: "programming", extensions: [".mm"], ...C_FAMILY },
  { name: "C#", category: "programming", extensions: [".cs", ".csx"], ...C_STYLE, keywords: KW_CSHARP, ternary: true },
  { name: "Go", category: "programming", extensions: [".go"], ...C_STYLE, multilineStrings: ["`"], keywords: KW_GO },
  { name: "Rust", category: "programming", extensions: [".rs"], lineComments: ["//"], blockComments: [["/*", "*/"]], nestedComments: true, multilineStrings: ['"'], operators: ["&&", "||"], keywords: KW_RUST },
  { name: "Swift", category: "programming", extensions: [".swift"], ...C_STYLE, strings: ['"'], nestedComments: true, multilineStrings: ['"""'], keywords: KW_SWIFT, ternary: true },
  { name: "Dart", category: "programming", extensions: [".dart"], ...C_FAMILY, multilineStrings: ['"""', "'''"] },
  { name: "PHP", category: "programming", extensions: [".php", ".phtml"], shebangs: ["php"], ...C_STYLE, lineComments: ["//", "#"], keywords: KW_PHP, ternary: true },
  { name: "Python", category: "programming", extensions: [".py", ".pyw", ".pyi"], shebangs: ["python"], ...HASH, multilineStrings: ['"""', "'''"], keywords: KW_PYTHON },
  { name: "Ruby", category: "programming", extensions: [".rb", ".rake", ".gemspec", ".ru"], filenames: ["Gemfile", "Rakefile", "Podfile", "Fastfile", "Vagrantfile", "Brewfile", "Appfile", "Guardfile"], shebangs: ["ruby"], ...HASH, keywords: KW_RUBY, operators: ["&&", "||"], ternary: true },
  { name: "Perl", category: "programming", extensions: [".pl", ".pm"], shebangs: ["perl"], ...HASH, keywords: KW_PERL, operators: ["&&", "||"], ternary: true },
  { name: "Shell", category: "programming", extensions: [".sh", ".bash", ".zsh", ".ksh"], filenames: [".bashrc", ".bash_profile", ".zshrc", ".zprofile", ".profile"], shebangs: ["sh", "bash", "zsh", "ksh", "dash", "ash", "mksh"], ...HASH, commentNeedsSpace: true, keywords: KW_SHELL, operators: ["&&", "||"] },
  { name: "Fish", category: "programming", extensions: [".fish"], shebangs: ["fish"], ...HASH, commentNeedsSpace: true, keywords: ["if", "for", "while", "switch"] },
  { name: "PowerShell", category: "programming", extensions: [".ps1", ".psm1", ".psd1"], shebangs: ["pwsh"], lineComments: ["#"], blockComments: [["<#", "#>"]], strings: ['"', "'"], keywords: ["if", "elseif", "for", "foreach", "while", "switch", "catch"] },
  { name: "Batch", category: "programming", extensions: [".bat", ".cmd"], lineComments: ["::", "REM ", "rem "], strings: ['"'] },
  { name: "Lua", category: "programming", extensions: [".lua"], shebangs: ["lua"], lineComments: ["--"], blockComments: [["--[[", "]]"]], strings: ['"', "'"], keywords: KW_LUA },
  { name: "R", category: "programming", extensions: [".r"], shebangs: ["Rscript"], ...HASH, keywords: ["if", "for", "while", "repeat"], operators: ["&&", "||"] },
  { name: "Julia", category: "programming", extensions: [".jl"], shebangs: ["julia"], lineComments: ["#"], blockComments: [["#=", "=#"]], nestedComments: true, strings: ['"'], multilineStrings: ['"""'], keywords: ["if", "elseif", "for", "while", "catch"], operators: ["&&", "||"], ternary: true },
  { name: "Elixir", category: "programming", extensions: [".ex", ".exs"], shebangs: ["elixir"], ...HASH, multilineStrings: ['"""'], keywords: ["if", "unless", "case", "cond", "with", "rescue", "catch", "and", "or"], operators: ["&&", "||"] },
  { name: "Erlang", category: "programming", extensions: [".erl", ".hrl"], shebangs: ["escript"], lineComments: ["%"], strings: ['"'], keywords: ["if", "case", "receive", "catch"] },
  { name: "Haskell", category: "programming", extensions: [".hs"], lineComments: ["--"], blockComments: [["{-", "-}"]], nestedComments: true, strings: ['"'], keywords: ["if", "case"], operators: ["&&", "||"] },
  { name: "Elm", category: "programming", extensions: [".elm"], lineComments: ["--"], blockComments: [["{-", "-}"]], nestedComments: true, strings: ['"'], multilineStrings: ['"""'], keywords: ["if", "case"], operators: ["&&", "||"] },
  { name: "OCaml", category: "programming", extensions: [".ml", ".mli"], blockComments: [["(*", "*)"]], nestedComments: true, strings: ['"'], keywords: KW_ML, operators: ["&&", "||"] },
  { name: "F#", category: "programming", extensions: [".fs", ".fsi", ".fsx"], lineComments: ["//"], blockComments: [["(*", "*)"]], strings: ['"'], multilineStrings: ['"""'], keywords: [...KW_ML, "elif"], operators: ["&&", "||"] },
  { name: "Clojure", category: "programming", extensions: [".clj", ".cljs", ".cljc"], lineComments: [";"], strings: ['"'], keywords: KW_LISP },
  { name: "Common Lisp", category: "programming", extensions: [".lisp", ".lsp"], lineComments: [";"], blockComments: [["#|", "|#"]], nestedComments: true, strings: ['"'], keywords: KW_LISP },
  { name: "Scheme", category: "programming", extensions: [".scm", ".ss"], lineComments: [";"], blockComments: [["#|", "|#"]], nestedComments: true, strings: ['"'], keywords: KW_LISP },
  { name: "Racket", category: "programming", extensions: [".rkt"], lineComments: [";"], blockComments: [["#|", "|#"]], nestedComments: true, strings: ['"'], keywords: KW_LISP },
  { name: "Emacs Lisp", category: "programming", extensions: [".el"], lineComments: [";"], strings: ['"'], keywords: KW_LISP },
  { name: "Zig", category: "programming", extensions: [".zig"], lineComments: ["//"], strings: ['"', "'"], keywords: ["if", "for", "while", "switch", "catch", "orelse", "and", "or"] },
  { name: "Nim", category: "programming", extensions: [".nim", ".nims"], lineComments: ["#"], blockComments: [["#[", "]#"]], nestedComments: true, strings: ['"', "'"], multilineStrings: ['"""'], keywords: ["if", "elif", "for", "while", "case", "except", "when", "and", "or"] },
  { name: "Crystal", category: "programming", extensions: [".cr"], shebangs: ["crystal"], ...HASH, keywords: KW_RUBY, operators: ["&&", "||"], ternary: true },
  { name: "CoffeeScript", category: "programming", extensions: [".coffee"], lineComments: ["#"], blockComments: [["###", "###"]], strings: ['"', "'"], multilineStrings: ['"""', "'''"], keywords: ["if", "unless", "for", "while", "when", "catch", "and", "or"], operators: ["&&", "||"] },
  { name: "D", category: "programming", extensions: [".d"], ...C_FAMILY, blockComments: [["/*", "*/"], ["/+", "+/"]] },
  { name: "Fortran", category: "programming", extensions: [".f90", ".f95", ".f03", ".f08", ".f", ".for"], lineComments: ["!"], strings: ['"', "'"] },
  { name: "Visual Basic", category: "programming", extensions: [".vb", ".bas", ".vbs"], lineComments: ["'"], strings: ['"'] },
  { name: "Pascal", category: "programming", extensions: [".pas", ".dpr", ".lpr"], lineComments: ["//"], blockComments: [["{", "}"], ["(*", "*)"]], strings: ["'"] },
  { name: "Ada", category: "programming", extensions: [".adb", ".ads"], lineComments: ["--"], strings: ['"'] },
  { name: "COBOL", category: "programming", extensions: [".cob", ".cbl"], lineComments: ["*>"], strings: ['"', "'"] },
  { name: "VHDL", category: "programming", extensions: [".vhd", ".vhdl"], lineComments: ["--"], strings: ['"'] },
  { name: "Verilog", category: "programming", extensions: [".v", ".vh"], ...C_STYLE, strings: ['"'], keywords: ["if", "for", "while", "case"], ternary: true },
  { name: "SystemVerilog", category: "programming", extensions: [".sv", ".svh"], ...C_STYLE, strings: ['"'], keywords: ["if", "for", "foreach", "while", "case"], ternary: true },
  { name: "Assembly", category: "programming", extensions: [".asm", ".s"], lineComments: [";", "//"], blockComments: [["/*", "*/"]], strings: ['"'] },
  { name: "CUDA", category: "programming", extensions: [".cu", ".cuh"], ...C_FAMILY },
  { name: "GLSL", category: "programming", extensions: [".glsl", ".vert", ".frag", ".geom", ".comp", ".tesc", ".tese"], ...C_FAMILY },
  { name: "HLSL", category: "programming", extensions: [".hlsl", ".fx"], ...C_FAMILY },
  { name: "Metal", category: "programming", extensions: [".metal"], ...C_FAMILY },
  { name: "WGSL", category: "programming", extensions: [".wgsl"], ...C_STYLE, keywords: ["if", "for", "while", "loop", "case"] },
  { name: "Solidity", category: "programming", extensions: [".sol"], ...C_FAMILY },
  { name: "AIDL", category: "programming", extensions: [".aidl"], ...C_STYLE },
  { name: "HIDL", category: "programming", extensions: [".hal"], ...C_STYLE },
  { name: "Vala", category: "programming", extensions: [".vala"], ...C_FAMILY },
  { name: "Haxe", category: "programming", extensions: [".hx"], ...C_FAMILY },
  { name: "ActionScript", category: "programming", extensions: [".as"], ...C_FAMILY },
  { name: "QML", category: "programming", extensions: [".qml"], ...JS_FAMILY },
  { name: "Odin", category: "programming", extensions: [".odin"], ...C_STYLE, nestedComments: true, keywords: ["if", "for", "switch", "case"] },
  { name: "Gleam", category: "programming", extensions: [".gleam"], lineComments: ["//"], strings: ['"'], keywords: ["case"], operators: ["&&", "||"] },
  { name: "Mojo", category: "programming", extensions: [".mojo"], ...HASH, multilineStrings: ['"""', "'''"], keywords: KW_PYTHON },
  { name: "Vue", category: "programming", extensions: [".vue"], ...JS_FAMILY, blockComments: [["/*", "*/"], ["<!--", "-->"]] },
  { name: "Svelte", category: "programming", extensions: [".svelte"], ...JS_FAMILY, blockComments: [["/*", "*/"], ["<!--", "-->"]] },
  { name: "Astro", category: "programming", extensions: [".astro"], ...JS_FAMILY, blockComments: [["/*", "*/"], ["<!--", "-->"]] },
  { name: "SQL", category: "programming", extensions: [".sql"], lineComments: ["--"], blockComments: [["/*", "*/"]], strings: ["'", '"'] },
  { name: "Awk", category: "programming", extensions: [".awk"], shebangs: ["awk", "gawk"], ...HASH, keywords: ["if", "for", "while"], operators: ["&&", "||"] },
  { name: "Tcl", category: "programming", extensions: [".tcl"], shebangs: ["tclsh"], ...HASH, keywords: ["if", "for", "foreach", "while", "switch"] },
  { name: "Jsonnet", category: "programming", extensions: [".jsonnet", ".libsonnet"], ...C_STYLE, lineComments: ["//", "#"], keywords: ["if"] },
  { name: "Makefile", category: "programming", extensions: [".mk", ".mak"], filenames: ["Makefile", "makefile", "GNUmakefile"], lineComments: ["#"], keywords: ["ifeq", "ifneq", "ifdef", "ifndef"] },
  { name: "CMake", category: "programming", extensions: [".cmake"], filenames: ["CMakeLists.txt"], lineComments: ["#"], blockComments: [["#[[", "]]"]], strings: ['"'], keywords: ["if", "elseif", "foreach", "while"] },
  { name: "Dockerfile", category: "programming", extensions: [".dockerfile"], filenames: ["Dockerfile", "Containerfile"], lineComments: ["#"] },
  { name: "Starlark", category: "programming", extensions: [".bzl", ".star"], filenames: ["BUILD", "BUILD.bazel", "WORKSPACE", "WORKSPACE.bazel", "MODULE.bazel"], ...HASH, multilineStrings: ['"""', "'''"], keywords: KW_PYTHON },
  { name: "GN", category: "programming", extensions: [".gn", ".gni"], ...HASH, keywords: ["if", "foreach"] },
  { name: "Meson", category: "programming", filenames: ["meson.build", "meson_options.txt"], lineComments: ["#"], strings: ["'"], multilineStrings: ["'''"], keywords: ["if", "elif", "foreach", "and", "or"] },
  { name: "Nix", category: "programming", extensions: [".nix"], lineComments: ["#"], blockComments: [["/*", "*/"]], strings: ['"'], multilineStrings: ["''"], keywords: ["if"], operators: ["&&", "||"] },
  { name: "HCL", category: "programming", extensions: [".tf", ".tfvars", ".hcl"], lineComments: ["#", "//"], blockComments: [["/*", "*/"]], strings: ['"'], keywords: ["if", "for"], operators: ["&&", "||"], ternary: true },

  // Markup and styles
  { name: "HTML", category: "markup", extensions: [".html", ".htm", ".xhtml"], blockComments: HTML_COMMENT },
  { name: "XML", category: "data", extensions: [".xml", ".xsd", ".xsl", ".xslt", ".plist", ".xaml", ".resx", ".csproj", ".fsproj", ".vbproj", ".props", ".targets", ".nuspec"], blockComments: HTML_COMMENT },
  { name: "CSS", category: "markup", extensions: [".css", ".pcss"], blockComments: [["/*", "*/"]], strings: ['"', "'"] },
  { name: "SCSS", category: "markup", extensions: [".scss"], lineComments: ["//"], blockComments: [["/*", "*/"]], strings: ['"', "'"] },
  { name: "Sass", category: "markup", extensions: [".sass"], lineComments: ["//"], blockComments: [["/*", "*/"]] },
  { name: "Less", category: "markup", extensions: [".less"], lineComments: ["//"], blockComments: [["/*", "*/"]], strings: ['"', "'"] },
  { name: "Stylus", category: "markup", extensions: [".styl"], lineComments: ["//"], blockComments: [["/*", "*/"]] },
  { name: "Handlebars", category: "markup", extensions: [".hbs", ".handlebars"], blockComments: [["{{!--", "--}}"], ["{{!", "}}"], ["<!--", "-->"]] },
  { name: "Mustache", category: "markup", extensions: [".mustache"], blockComments: [["{{!", "}}"], ["<!--", "-->"]] },
  { name: "EJS", category: "markup", extensions: [".ejs"], blockComments: [["<%#", "%>"], ["<!--", "-->"]] },
  { name: "ERB", category: "markup", extensions: [".erb"], blockComments: [["<%#", "%>"], ["<!--", "-->"]] },
  { name: "JSP", category: "markup", extensions: [".jsp"], blockComments: [["<%--", "--%>"], ["<!--", "-->"]] },
  { name: "Razor", category: "markup", extensions: [".cshtml", ".razor"], blockComments: [["@*", "*@"], ["<!--", "-->"]] },
  { name: "Pug", category: "markup", extensions: [".pug", ".jade"], lineComments: ["//-", "//"] },
  { name: "Jinja", category: "markup", extensions: [".j2", ".jinja", ".jinja2"], blockComments: [["{#", "#}"]] },
  { name: "Twig", category: "markup", extensions: [".twig"], blockComments: [["{#", "#}"]] },

  // Data and config
  { name: "JSON", category: "data", extensions: [".json", ".jsonc", ".json5"], lineComments: ["//"], blockComments: [["/*", "*/"]], strings: ['"'] },
  { name: "YAML", category: "data", extensions: [".yml", ".yaml"], lineComments: ["#"], commentNeedsSpace: true },
  { name: "TOML", category: "data", extensions: [".toml"], lineComments: ["#"], strings: ['"', "'"], multilineStrings: ['"""', "'''"] },
  { name: "INI", category: "data", extensions: [".ini", ".cfg", ".conf"], lineComments: [";", "#"] },
  { name: "Properties", category: "data", extensions: [".properties"], lineComments: ["#"] },
  { name: "Protocol Buffers", category: "data", extensions: [".proto"], ...C_STYLE, strings: ['"'] },
  { name: "GraphQL", category: "data", extensions: [".graphql", ".gql"], lineComments: ["#"], strings: ['"'], multilineStrings: ['"""'] },
  { name: "Thrift", category: "data", extensions: [".thrift"], lineComments: ["//", "#"], blockComments: [["/*", "*/"]], strings: ['"'] },
  { name: "Blueprint", category: "data", extensions: [".bp"], lineComments: ["//"], blockComments: [["/*", "*/"]], strings: ['"'] },
  { name: "SVG", category: "data", extensions: [".svg"], blockComments: HTML_COMMENT },

  // Docs
  { name: "Markdown", category: "docs", extensions: [".md", ".markdown", ".mdx"], blockComments: HTML_COMMENT },
  { name: "reStructuredText", category: "docs", extensions: [".rst"] },
  { name: "AsciiDoc", category: "docs", extensions: [".adoc", ".asciidoc"], lineComments: ["//"] },
  { name: "TeX", category: "docs", extensions: [".tex", ".sty"], lineComments: ["%"] },
  { name: "Text", category: "docs", extensions: [".txt"] },
];

const byFilename = new Map<string, LanguageDef>();
const byExtension = new Map<string, LanguageDef>();
const byShebang = new Map<string, LanguageDef>();
for (const lang of LANGUAGES) {
  for (const f of lang.filenames ?? []) byFilename.set(f, lang);
  for (const e of lang.extensions ?? []) byExtension.set(e, lang);
  for (const s of lang.shebangs ?? []) byShebang.set(s, lang);
}

export const LANGUAGE_BY_NAME = new Map(LANGUAGES.map((l) => [l.name, l]));

/** Extension used for grouping unrecognised files: lowercase, or "" when the name has none. */
export function extensionOf(path: string): string {
  return extname(basename(path)).toLowerCase();
}

/** Detects a language from the file name alone: exact name, then `Dockerfile.*`, then extension. */
export function detectByName(path: string): LanguageDef | undefined {
  const name = basename(path);
  const exact = byFilename.get(name);
  if (exact) return exact;
  if (name.startsWith("Dockerfile.")) return byFilename.get("Dockerfile");
  return byExtension.get(extensionOf(path));
}

/** Detects a language from a `#!` first line, following `/usr/bin/env [-S] tool`. */
export function detectByShebang(firstLine: string): LanguageDef | undefined {
  if (!firstLine.startsWith("#!")) return undefined;
  const parts = firstLine.slice(2).trim().split(/\s+/);
  let tool = basename(parts[0] ?? "");
  if (tool === "env") tool = basename(parts.slice(1).find((p) => !p.startsWith("-")) ?? "");
  return byShebang.get(tool) ?? byShebang.get(tool.replace(/[\d.]+$/, ""));
}
