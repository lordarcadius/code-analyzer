use std::collections::HashMap;
use std::fs;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use yaml_rust2::{Yaml, YamlLoader};

use crate::js;
use crate::scan::WalkedFile;
use crate::types::{Dependencies, Dependency, Manifest, Tool};

struct Parsed {
    name: String,
    version: String,
    scope: String,
}

type ParseResult = Result<Vec<Parsed>, String>;

/// A parsed manifest as JavaScript holds it, so key order and `String(value)` follow JavaScript rules.
enum Val {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Val>),
    Obj(Vec<(String, Val)>),
}

/// A key JavaScript treats as an array index, which object key order puts first.
fn array_index(key: &str) -> Option<u32> {
    let canonical = key == "0"
        || (!key.is_empty() && !key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit()));
    key.parse::<u32>()
        .ok()
        .filter(|&n| canonical && n != u32::MAX)
}

impl Val {
    /// Builds an object as a JavaScript engine orders its keys: array indexes ascending, then the rest in insertion order.
    fn object(pairs: impl IntoIterator<Item = (String, Val)>) -> Val {
        let map: IndexMap<String, Val> = pairs.into_iter().collect();
        let (mut ordered, named): (Vec<_>, Vec<_>) =
            map.into_iter().partition(|(k, _)| array_index(k).is_some());
        ordered.sort_by_key(|(k, _)| array_index(k));
        ordered.extend(named);
        Val::Obj(ordered)
    }

    fn get(&self, key: &str) -> Option<&Val> {
        match self {
            Val::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }

    fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Val::str)
    }

    fn pairs(&self) -> &[(String, Val)] {
        match self {
            Val::Obj(pairs) => pairs,
            _ => &[],
        }
    }

    /// `String(value)`.
    fn js_string(&self) -> String {
        match self {
            Val::Null => "null".into(),
            Val::Bool(b) => b.to_string(),
            Val::Num(n) => js::number(*n),
            Val::Str(s) => s.clone(),
            Val::Arr(items) => items
                .iter()
                .map(|v| {
                    if matches!(v, Val::Null) {
                        String::new()
                    } else {
                        v.js_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(","),
            Val::Obj(_) => "[object Object]".into(),
        }
    }

    fn from_json(v: serde_json::Value) -> Val {
        use serde_json::Value as J;
        match v {
            J::Null => Val::Null,
            J::Bool(b) => Val::Bool(b),
            J::Number(n) => Val::Num(n.as_f64().unwrap_or(f64::NAN)),
            J::String(s) => Val::Str(s),
            J::Array(items) => Val::Arr(items.into_iter().map(Val::from_json).collect()),
            J::Object(map) => Val::object(map.into_iter().map(|(k, v)| (k, Val::from_json(v)))),
        }
    }

    fn from_toml(v: toml::Value) -> Val {
        use toml::Value as T;
        match v {
            T::String(s) => Val::Str(s),
            T::Integer(i) => Val::Num(i as f64),
            T::Float(f) => Val::Num(f),
            T::Boolean(b) => Val::Bool(b),
            T::Datetime(d) => Val::Str(d.to_string()),
            T::Array(items) => Val::Arr(items.into_iter().map(Val::from_toml).collect()),
            T::Table(t) => Val::from_toml_table(t),
        }
    }

    fn from_toml_table(t: toml::Table) -> Val {
        Val::object(t.into_iter().map(|(k, v)| (k, Val::from_toml(v))))
    }

    fn from_yaml(v: Yaml) -> Val {
        match v {
            Yaml::String(s) => Val::Str(s),
            Yaml::Integer(i) => Val::Num(i as f64),
            Yaml::Real(_) => Val::Num(v.as_f64().unwrap_or(f64::NAN)),
            Yaml::Boolean(b) => Val::Bool(b),
            Yaml::Array(items) => Val::Arr(items.into_iter().map(Val::from_yaml).collect()),
            Yaml::Hash(h) => Val::object(
                h.into_iter()
                    .map(|(k, v)| (Val::from_yaml(k).js_string(), Val::from_yaml(v))),
            ),
            Yaml::Null | Yaml::Alias(_) | Yaml::BadValue => Val::Null,
        }
    }
}

fn parse_json(text: &str, first_field: &str) -> Result<Val, String> {
    let doc = serde_json::from_str(text)
        .map(Val::from_json)
        .map_err(|e| format!("JSON Parse error: {e}"))?;
    not_null(doc, first_field)
}

fn parse_toml(text: &str) -> Result<Val, String> {
    text.parse::<toml::Table>()
        .map(Val::from_toml_table)
        .map_err(|e| format!("TOML Parse error: {}", e.message()))
}

fn parse_yaml(text: &str, first_field: &str) -> Result<Val, String> {
    let mut docs =
        YamlLoader::load_from_str(text).map_err(|e| format!("YAML Parse error: {}", e.info()))?;
    let doc = match docs.len() {
        0 => Val::Null,
        1 => Val::from_yaml(docs.remove(0)),
        _ => Val::Arr(docs.into_iter().map(Val::from_yaml).collect()),
    };
    not_null(doc, first_field)
}

/// Reading a field of `null` throws in JavaScript; this is the JavaScriptCore message for it.
fn not_null(doc: Val, first_field: &str) -> Result<Val, String> {
    match doc {
        Val::Null => Err(format!(
            "null is not an object (evaluating 't.{first_field}')"
        )),
        doc => Ok(doc),
    }
}

fn entries(section: Option<&Val>, scope: &str, skip: impl Fn(&str) -> bool) -> Vec<Parsed> {
    section
        .map(Val::pairs)
        .unwrap_or_default()
        .iter()
        .filter(|(name, _)| !skip(name))
        .map(|(name, v)| Parsed {
            name: name.clone(),
            version: version_of(v),
            scope: scope.into(),
        })
        .collect()
}

fn all(_: &str) -> bool {
    false
}

fn version_of(v: &Val) -> String {
    match v {
        Val::Str(s) => s.clone(),
        Val::Obj(_) => {
            if let Some(version) = v.get_str("version") {
                version.into()
            } else if v.get_str("path").is_some() {
                "path".into()
            } else if v.get_str("git").is_some() {
                "git".into()
            } else if v.get_str("sdk").is_some() {
                "sdk".into()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

fn regex(pattern: &str) -> Regex {
    let s = js::SPACE_CHARS;
    Regex::new(
        &pattern
            .replace(r"\s", &format!("[{s}]"))
            .replace(r"\S", &format!("[^{s}]"))
            .replace(r"\b", r"(?-u:\b)")
            .replace("DOT", js::DOT),
    )
    .expect("a valid pattern")
}

static PEP508: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^([A-Za-z0-9][A-Za-z0-9._-]*)\s*(\[[^\]]*\])?\s*([^;]*)"));

/// Splits a PEP 508 requirement such as `requests[socks]>=2.0; python_version<"3.8"` into name and version spec.
fn pep508(line: &str, scope: &str) -> Option<Parsed> {
    let m = PEP508.captures(js::trim(line))?;
    Some(Parsed {
        name: m[1].into(),
        version: js::trim(&m[3]).into(),
        scope: scope.into(),
    })
}

fn parse_package_json(text: &str) -> ParseResult {
    let pkg = parse_json(text, "dependencies")?;
    Ok([
        ("dependencies", "prod"),
        ("devDependencies", "dev"),
        ("peerDependencies", "peer"),
        ("optionalDependencies", "optional"),
    ]
    .into_iter()
    .flat_map(|(key, scope)| entries(pkg.get(key), scope, all))
    .collect())
}

static REQUIREMENT_COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"(^|\s)#DOT*$"));
static URL_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z+]+://").unwrap());

fn parse_requirements(text: &str) -> ParseResult {
    Ok(text
        .split('\n')
        .map(|l| {
            REQUIREMENT_COMMENT
                .replace(l.strip_suffix('\r').unwrap_or(l), "")
                .into_owned()
        })
        .filter_map(|l| {
            let l = js::trim(&l);
            if l.is_empty() || l.starts_with('-') || URL_LINE.is_match(l) {
                None
            } else {
                pep508(l, "prod")
            }
        })
        .collect())
}

fn parse_pyproject(text: &str) -> ParseResult {
    let doc = parse_toml(text)?;
    let mut out = Vec::new();
    let mut add_all = |list: Option<&Val>, scope: &str| {
        if let Some(Val::Arr(items)) = list {
            out.extend(
                items
                    .iter()
                    .filter_map(|d| d.str().and_then(|d| pep508(d, scope))),
            );
        }
    };
    let project = doc.get("project");
    add_all(project.and_then(|p| p.get("dependencies")), "prod");
    if let Some(optional @ Val::Obj(_)) = project.and_then(|p| p.get("optional-dependencies")) {
        for (group, list) in optional.pairs() {
            add_all(Some(list), group);
        }
    }
    let poetry = doc.get("tool").and_then(|t| t.get("poetry"));
    out.extend(entries(
        poetry.and_then(|p| p.get("dependencies")),
        "prod",
        |n| n == "python",
    ));
    out.extend(entries(
        poetry.and_then(|p| p.get("dev-dependencies")),
        "dev",
        all,
    ));
    if let Some(groups) = poetry.and_then(|p| p.get("group")) {
        for (group, body) in groups.pairs() {
            out.extend(entries(body.get("dependencies"), group, all));
        }
    }
    Ok(out)
}

static GO_REQUIRE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(\S+)\s+(\S+)(DOT*)$"));

fn parse_go_mod(text: &str) -> ParseResult {
    let mut out = Vec::new();
    let mut in_block = false;
    for raw in text.split('\n') {
        let line = js::trim(raw);
        if line.starts_with("require (") {
            in_block = true;
            continue;
        }
        if in_block && line == ")" {
            in_block = false;
            continue;
        }
        let body = if in_block {
            line
        } else if let Some(rest) = line.strip_prefix("require ") {
            js::trim(rest)
        } else {
            continue;
        };
        if let Some(m) = GO_REQUIRE.captures(body) {
            let scope = if m[3].contains("// indirect") {
                "indirect"
            } else {
                "prod"
            };
            out.push(Parsed {
                name: m[1].into(),
                version: m[2].into(),
                scope: scope.into(),
            });
        }
    }
    Ok(out)
}

fn parse_cargo(text: &str) -> ParseResult {
    let doc = parse_toml(text)?;
    Ok([
        ("dependencies", "prod"),
        ("dev-dependencies", "dev"),
        ("build-dependencies", "build"),
    ]
    .into_iter()
    .flat_map(|(key, scope)| entries(doc.get(key), scope, all))
    .collect())
}

static XML_TAGS: LazyLock<HashMap<&str, Regex>> = LazyLock::new(|| {
    ["groupId", "artifactId", "version", "scope", "Version"]
        .into_iter()
        .map(|tag| (tag, regex(&format!(r"<{tag}>\s*([^<]*?)\s*</{tag}>"))))
        .collect()
});

fn xml_tag(block: &str, tag: &str) -> String {
    XML_TAGS[tag]
        .captures(block)
        .map(|m| m[1].to_string())
        .unwrap_or_default()
}

static POM_DEPENDENCY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<dependency>(.*?)</dependency>").unwrap());

fn parse_pom(text: &str) -> ParseResult {
    let mut out = Vec::new();
    for m in POM_DEPENDENCY.captures_iter(text) {
        let block = &m[1];
        let group = xml_tag(block, "groupId");
        let artifact = xml_tag(block, "artifactId");
        if artifact.is_empty() {
            continue;
        }
        let scope = xml_tag(block, "scope");
        out.push(Parsed {
            name: if group.is_empty() {
                artifact
            } else {
                format!("{group}:{artifact}")
            },
            version: xml_tag(block, "version"),
            scope: if scope.is_empty() {
                "compile".into()
            } else {
                scope
            },
        });
    }
    Ok(out)
}

static GRADLE_STRING: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"\b(implementation|api|compileOnly|runtimeOnly|kapt|ksp|annotationProcessor|classpath|lintChecks|coreLibraryDesugaring|[a-z][A-Za-z]*(?:Implementation|Api|CompileOnly|RuntimeOnly))\s*\(?\s*(?:platform\(\s*)?(?:"([^"']+)"|'([^"']+)')"#,
    )
});

/// Reads "group:artifact:version" strings; `libs.*` references are skipped, as the version catalog lists them.
fn parse_gradle(text: &str) -> ParseResult {
    let mut out = Vec::new();
    for m in GRADLE_STRING.captures_iter(text) {
        let value = m.get(2).or_else(|| m.get(3)).map_or("", |g| g.as_str());
        let parts: Vec<&str> = value.split(':').collect();
        if parts.len() < 2 {
            continue;
        }
        out.push(Parsed {
            name: format!("{}:{}", parts[0], parts[1]),
            version: parts.get(2).copied().unwrap_or("").into(),
            scope: m[1].into(),
        });
    }
    Ok(out)
}

/// A Gradle rich version such as `{ strictly = "1.0" }`, shown by its strongest constraint.
fn rich_version(v: &Val) -> String {
    ["strictly", "require", "prefer"]
        .into_iter()
        .find_map(|key| v.get_str(key))
        .unwrap_or("")
        .into()
}

fn parse_version_catalog(text: &str) -> ParseResult {
    let doc = parse_toml(text)?;
    let versions = doc.get("versions");
    let resolve = |v: Option<&Val>| -> String {
        match v {
            Some(Val::Str(s)) => s.clone(),
            Some(v @ Val::Obj(_)) => match v.get_str("ref") {
                Some(r) => match versions.and_then(|vs| vs.get(r)) {
                    Some(rich @ Val::Obj(_)) => rich_version(rich),
                    Some(other) => other.js_string(),
                    None => r.to_string(),
                },
                None => rich_version(v),
            },
            _ => String::new(),
        }
    };
    let mut out = Vec::new();
    if let Some(libraries @ Val::Obj(_)) = doc.get("libraries") {
        for (alias, lib) in libraries.pairs() {
            match lib {
                Val::Str(s) => {
                    let mut parts = s.split(':');
                    let (g, a, v) = (parts.next(), parts.next(), parts.next());
                    out.push(Parsed {
                        name: format!("{}:{}", g.unwrap_or("undefined"), a.unwrap_or("undefined")),
                        version: v.unwrap_or("").into(),
                        scope: "library".into(),
                    });
                }
                Val::Obj(_) => {
                    let name = match lib.get_str("module") {
                        Some(module) => module.to_string(),
                        None => {
                            let group = lib.get("group").map_or_else(String::new, Val::js_string);
                            let name = lib
                                .get("name")
                                .map_or_else(|| alias.clone(), Val::js_string);
                            format!("{group}:{name}")
                        }
                    };
                    out.push(Parsed {
                        name,
                        version: resolve(lib.get("version")),
                        scope: "library".into(),
                    });
                }
                _ => {}
            }
        }
    }
    if let Some(plugins @ Val::Obj(_)) = doc.get("plugins") {
        for (_, plugin) in plugins.pairs() {
            match plugin {
                Val::Str(s) => {
                    let mut parts = s.split(':');
                    let (id, v) = (parts.next().unwrap_or(""), parts.next());
                    out.push(Parsed {
                        name: id.into(),
                        version: v.unwrap_or("").into(),
                        scope: "plugin".into(),
                    });
                }
                Val::Obj(_) => {
                    if let Some(id) = plugin.get_str("id") {
                        out.push(Parsed {
                            name: id.into(),
                            version: resolve(plugin.get("version")),
                            scope: "plugin".into(),
                        });
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

static GEM_GROUP: LazyLock<Regex> = LazyLock::new(|| regex(r"^group\s+(DOT+?)\s+do\b"));
static GEM_GROUP_STRIP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("[:{}]", js::SPACE_CHARS)).unwrap());
static GEM: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"^gem\s+["']([^"']+)["'](?:\s*,\s*["']([^"']+)["'])?"#));

fn parse_gemfile(text: &str) -> ParseResult {
    let mut out = Vec::new();
    let mut scope = String::from("prod");
    for raw in text.split('\n') {
        let line = js::trim(raw);
        if let Some(group) = GEM_GROUP.captures(line) {
            scope = GEM_GROUP_STRIP.replace_all(&group[1], "").into_owned();
            continue;
        }
        if line == "end" {
            scope = "prod".into();
            continue;
        }
        if let Some(gem) = GEM.captures(line) {
            out.push(Parsed {
                name: gem[1].into(),
                version: gem.get(2).map_or("", |v| v.as_str()).into(),
                scope: scope.clone(),
            });
        }
    }
    Ok(out)
}

fn parse_composer(text: &str) -> ParseResult {
    let doc = parse_json(text, "require")?;
    let platform = |n: &str| n == "php" || n.starts_with("ext-");
    let mut out = entries(doc.get("require"), "prod", platform);
    out.extend(entries(doc.get("require-dev"), "dev", platform));
    Ok(out)
}

fn parse_pubspec(text: &str) -> ParseResult {
    let doc = parse_yaml(text, "dependencies")?;
    let mut out = entries(doc.get("dependencies"), "prod", all);
    out.extend(entries(doc.get("dev_dependencies"), "dev", all));
    Ok(out)
}

static PACKAGE_REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"<PackageReference\b([^>]*?)(/>|>((?s:.)*?)</PackageReference>)"));
static INCLUDE_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"Include="([^"]+)""#).unwrap());
static VERSION_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"Version="([^"]+)""#).unwrap());

fn parse_csproj(text: &str) -> ParseResult {
    let mut out = Vec::new();
    for m in PACKAGE_REFERENCE.captures_iter(text) {
        let attrs = &m[1];
        let Some(name) = INCLUDE_ATTR.captures(attrs).map(|c| c[1].to_string()) else {
            continue;
        };
        let version = match VERSION_ATTR.captures(attrs) {
            Some(v) => v[1].to_string(),
            None => xml_tag(m.get(3).map_or("", |b| b.as_str()), "Version"),
        };
        out.push(Parsed {
            name,
            version,
            scope: "prod".into(),
        });
    }
    Ok(out)
}

static REQUIREMENTS_NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"^requirementsDOT*\.txt$"));

struct ManifestType {
    ecosystem: &'static str,
    matches: fn(&str, &str) -> bool,
    parse: fn(&str) -> ParseResult,
}

const MANIFESTS: &[ManifestType] = &[
    ManifestType {
        ecosystem: "npm",
        matches: |_, n| n == "package.json",
        parse: parse_package_json,
    },
    ManifestType {
        ecosystem: "PyPI",
        matches: |_, n| REQUIREMENTS_NAME.is_match(n),
        parse: parse_requirements,
    },
    ManifestType {
        ecosystem: "PyPI",
        matches: |_, n| n == "pyproject.toml",
        parse: parse_pyproject,
    },
    ManifestType {
        ecosystem: "Go",
        matches: |_, n| n == "go.mod",
        parse: parse_go_mod,
    },
    ManifestType {
        ecosystem: "Cargo",
        matches: |_, n| n == "Cargo.toml",
        parse: parse_cargo,
    },
    ManifestType {
        ecosystem: "Maven",
        matches: |_, n| n == "pom.xml",
        parse: parse_pom,
    },
    ManifestType {
        ecosystem: "Gradle",
        matches: |_, n| n == "build.gradle" || n == "build.gradle.kts",
        parse: parse_gradle,
    },
    ManifestType {
        ecosystem: "Gradle",
        matches: |p, n| {
            n.ends_with(".versions.toml")
                && (p == format!("gradle/{n}") || p.ends_with(&format!("/gradle/{n}")))
        },
        parse: parse_version_catalog,
    },
    ManifestType {
        ecosystem: "RubyGems",
        matches: |_, n| n == "Gemfile",
        parse: parse_gemfile,
    },
    ManifestType {
        ecosystem: "Composer",
        matches: |_, n| n == "composer.json",
        parse: parse_composer,
    },
    ManifestType {
        ecosystem: "pub",
        matches: |_, n| n == "pubspec.yaml",
        parse: parse_pubspec,
    },
    ManifestType {
        ecosystem: "NuGet",
        matches: |_, n| n.ends_with(".csproj"),
        parse: parse_csproj,
    },
];

fn manifest_type(path: &str) -> Option<&'static ManifestType> {
    let name = js::basename(path);
    MANIFESTS.iter().find(|m| (m.matches)(path, name))
}

static GRADLE_BUILD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(build|settings)\.gradle(\.kts)?$").unwrap());
static TSCONFIG: LazyLock<Regex> = LazyLock::new(|| regex(r"^tsconfigDOT*\.json$"));
static DOTNET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(csproj|fsproj|vbproj|sln)$").unwrap());
static DOCKERFILE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(Dockerfile|Containerfile)(\.DOT+)?$"));
static COMPOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(docker-)?compose\.ya?ml$").unwrap());
static GITHUB_WORKFLOW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)\.github/workflows/[^/]+\.ya?ml$").unwrap());
static CIRCLECI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)\.circleci/config\.ya?ml$").unwrap());

type ToolTest = fn(&str, &str) -> bool;

const TOOL_RULES: &[(&str, ToolTest)] = &[
    ("Gradle", |_, n| GRADLE_BUILD.is_match(n) || n == "gradlew"),
    ("Maven", |_, n| n == "pom.xml"),
    ("npm", |_, n| n == "package-lock.json"),
    ("Yarn", |_, n| n == "yarn.lock"),
    ("pnpm", |_, n| n == "pnpm-lock.yaml"),
    ("Bun", |_, n| n == "bun.lock" || n == "bun.lockb"),
    ("Node.js package", |_, n| n == "package.json"),
    ("TypeScript", |_, n| TSCONFIG.is_match(n)),
    ("Python packaging", |_, n| {
        ["pyproject.toml", "setup.py", "setup.cfg", "Pipfile"].contains(&n)
            || REQUIREMENTS_NAME.is_match(n)
    }),
    ("Go modules", |_, n| n == "go.mod"),
    ("Cargo", |_, n| n == "Cargo.toml"),
    ("Bundler", |_, n| n == "Gemfile"),
    ("Composer", |_, n| n == "composer.json"),
    ("Flutter / Dart pub", |_, n| n == "pubspec.yaml"),
    (".NET", |_, n| DOTNET.is_match(n)),
    ("Docker", |_, n| {
        DOCKERFILE.is_match(n) || COMPOSE.is_match(n)
    }),
    ("GitHub Actions", |p, _| GITHUB_WORKFLOW.is_match(p)),
    ("GitLab CI", |_, n| n == ".gitlab-ci.yml"),
    ("Jenkins", |_, n| n == "Jenkinsfile"),
    ("CircleCI", |p, _| CIRCLECI.is_match(p)),
    ("Azure Pipelines", |_, n| n == "azure-pipelines.yml"),
    ("Bitbucket Pipelines", |_, n| n == "bitbucket-pipelines.yml"),
    ("Make", |_, n| n == "Makefile" || n == "GNUmakefile"),
    ("CMake", |_, n| n == "CMakeLists.txt"),
    ("Bazel", |_, n| {
        [
            "WORKSPACE",
            "WORKSPACE.bazel",
            "MODULE.bazel",
            "BUILD.bazel",
        ]
        .contains(&n)
    }),
    ("Soong (Android.bp)", |_, n| n == "Android.bp"),
    ("Android make (Android.mk)", |_, n| n == "Android.mk"),
    ("Meson", |_, n| n == "meson.build"),
];

/// Names each build, package and CI tool found, with the first file that shows it.
fn detect_tooling(paths: &[&str]) -> Vec<Tool> {
    let mut found: Vec<Option<&str>> = vec![None; TOOL_RULES.len()];
    for p in paths {
        let name = js::basename(p);
        for (i, (_, test)) in TOOL_RULES.iter().enumerate() {
            if found[i].is_none() && test(p, name) {
                found[i] = Some(p);
            }
        }
    }
    TOOL_RULES
        .iter()
        .zip(found)
        .filter_map(|((name, _), evidence)| {
            evidence.map(|e| Tool {
                name,
                evidence: e.to_string(),
            })
        })
        .collect()
}

/// Reads each manifest and lists its dependencies; a manifest that fails to parse is reported with its error.
pub fn read_dependencies(files: &[WalkedFile]) -> Dependencies {
    let paths: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let mut result = Dependencies {
        manifests: Vec::new(),
        dependencies: Vec::new(),
        tooling: detect_tooling(&paths),
    };
    for f in files {
        let Some(kind) = manifest_type(&f.rel) else {
            continue;
        };
        let parsed = fs::read(&f.abs)
            .map_err(|e| e.to_string())
            .and_then(|bytes| (kind.parse)(&js::decode_text(&bytes)));
        match parsed {
            Ok(deps) => {
                result.manifests.push(Manifest {
                    path: f.rel.clone(),
                    ecosystem: kind.ecosystem,
                    count: deps.len() as u64,
                    error: None,
                });
                result
                    .dependencies
                    .extend(deps.into_iter().map(|d| Dependency {
                        manifest: f.rel.clone(),
                        ecosystem: kind.ecosystem,
                        name: d.name,
                        version: d.version,
                        scope: d.scope,
                    }));
            }
            Err(error) => result.manifests.push(Manifest {
                path: f.rel.clone(),
                ecosystem: kind.ecosystem,
                count: 0,
                error: Some(error),
            }),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{temp_dir, write_tree};

    const MANIFESTS: &[(&str, &str)] = &[
        (
            "web/package.json",
            r#"{"dependencies":{"react":"^19.0.0"},"devDependencies":{"vitest":"^3.0.0"}}"#,
        ),
        (
            "py/requirements-dev.txt",
            "# tools\nrequests[socks]>=2.31 ; python_version > '3.8'\n-r base.txt\nhttps://example.com/pkg.whl\nrich==13.7.0\n",
        ),
        (
            "py/pyproject.toml",
            "[project]\ndependencies = [\"httpx>=0.27\"]\n[project.optional-dependencies]\ndocs = [\"mkdocs\"]\n[tool.poetry.dependencies]\npython = \"^3.11\"\nclick = \"^8.1\"\n[tool.poetry.group.test.dependencies]\npytest = { version = \"^8.0\" }",
        ),
        (
            "go/go.mod",
            "module example.com/x\n\ngo 1.22\n\nrequire github.com/a/b v1.2.3\n\nrequire (\n\tgithub.com/c/d v0.4.0\n\tgolang.org/x/text v0.14.0 // indirect\n)\n",
        ),
        (
            "rs/Cargo.toml",
            "[package]\nname = \"x\"\n\n[dependencies]\nserde = { version = \"1.0\", features = [\"derive\"] }\nlocal = { path = \"../local\" }\n\n[dev-dependencies]\ninsta = \"1.34\"\n",
        ),
        (
            "java/pom.xml",
            "<project><dependencies><dependency><groupId>junit</groupId><artifactId>junit</artifactId><version>4.13.2</version><scope>test</scope></dependency><dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId></dependency></dependencies></project>",
        ),
        (
            "android/app/build.gradle.kts",
            "dependencies {\n    implementation(\"androidx.core:core-ktx:1.13.1\")\n    testImplementation(\"junit:junit:4.13.2\")\n    implementation(platform(libs.compose.bom))\n    ksp(libs.room.compiler)\n}\n",
        ),
        (
            "android/gradle/libs.versions.toml",
            "[versions]\nroom = \"2.6.1\"\n\n[libraries]\nroom-compiler = { module = \"androidx.room:room-compiler\", version.ref = \"room\" }\ncompose-bom = { group = \"androidx.compose\", name = \"compose-bom\", version = \"2024.06.00\" }\n\n[plugins]\nandroid-app = { id = \"com.android.application\", version = \"8.5.0\" }\n",
        ),
        (
            "rb/Gemfile",
            "source \"https://rubygems.org\"\ngem \"rails\", \"~> 7.1\"\ngroup :development, :test do\n  gem \"rspec\"\nend\n",
        ),
        (
            "php/composer.json",
            r#"{"require":{"php":">=8.1","ext-json":"*","laravel/framework":"^11.0"},"require-dev":{"phpunit":"^11"}}"#,
        ),
        (
            "dart/pubspec.yaml",
            "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  http: ^1.2.0\ndev_dependencies:\n  lints: ^4.0.0\n",
        ),
        (
            "cs/App.csproj",
            "<Project><ItemGroup><PackageReference Include=\"Newtonsoft.Json\" Version=\"13.0.3\" /><PackageReference Include=\"Serilog\"><Version>3.1.1</Version></PackageReference></ItemGroup></Project>",
        ),
        ("broken/package.json", "{ not json"),
        ("Dockerfile", "FROM alpine\n"),
        (".github/workflows/ci.yml", "on: push\n"),
        ("platform/Android.bp", "cc_library {}\n"),
    ];

    fn read(files: &[(&str, &str)]) -> Dependencies {
        let root = temp_dir();
        write_tree(root.path(), files);
        let walked: Vec<WalkedFile> = files
            .iter()
            .map(|(rel, _)| WalkedFile {
                rel: rel.to_string(),
                abs: root.path().join(rel),
                generated: None,
            })
            .collect();
        read_dependencies(&walked)
    }

    fn of<'a>(r: &'a Dependencies, manifest: &str) -> Vec<[&'a str; 3]> {
        r.dependencies
            .iter()
            .filter(|d| d.manifest == manifest)
            .map(|d| [d.name.as_str(), d.version.as_str(), d.scope.as_str()])
            .collect()
    }

    #[test]
    fn reads_every_supported_manifest_and_records_parse_errors() {
        let r = read(MANIFESTS);
        assert_eq!(
            of(&r, "web/package.json"),
            [["react", "^19.0.0", "prod"], ["vitest", "^3.0.0", "dev"]]
        );
        assert_eq!(
            of(&r, "py/requirements-dev.txt"),
            [["requests", ">=2.31", "prod"], ["rich", "==13.7.0", "prod"]]
        );
        assert_eq!(
            of(&r, "py/pyproject.toml"),
            [
                ["httpx", ">=0.27", "prod"],
                ["mkdocs", "", "docs"],
                ["click", "^8.1", "prod"],
                ["pytest", "^8.0", "test"]
            ]
        );
        assert_eq!(
            of(&r, "go/go.mod"),
            [
                ["github.com/a/b", "v1.2.3", "prod"],
                ["github.com/c/d", "v0.4.0", "prod"],
                ["golang.org/x/text", "v0.14.0", "indirect"]
            ]
        );
        assert_eq!(
            of(&r, "rs/Cargo.toml"),
            [
                ["serde", "1.0", "prod"],
                ["local", "path", "prod"],
                ["insta", "1.34", "dev"]
            ]
        );
        assert_eq!(
            of(&r, "java/pom.xml"),
            [
                ["junit:junit", "4.13.2", "test"],
                ["com.google.guava:guava", "", "compile"]
            ]
        );
        assert_eq!(
            of(&r, "android/app/build.gradle.kts"),
            [
                ["androidx.core:core-ktx", "1.13.1", "implementation"],
                ["junit:junit", "4.13.2", "testImplementation"]
            ]
        );
        assert_eq!(
            of(&r, "android/gradle/libs.versions.toml"),
            [
                ["androidx.room:room-compiler", "2.6.1", "library"],
                ["androidx.compose:compose-bom", "2024.06.00", "library"],
                ["com.android.application", "8.5.0", "plugin"]
            ]
        );
        assert_eq!(
            of(&r, "rb/Gemfile"),
            [
                ["rails", "~> 7.1", "prod"],
                ["rspec", "", "development,test"]
            ]
        );
        assert_eq!(
            of(&r, "php/composer.json"),
            [
                ["laravel/framework", "^11.0", "prod"],
                ["phpunit", "^11", "dev"]
            ]
        );
        assert_eq!(
            of(&r, "dart/pubspec.yaml"),
            [
                ["flutter", "sdk", "prod"],
                ["http", "^1.2.0", "prod"],
                ["lints", "^4.0.0", "dev"]
            ]
        );
        assert_eq!(
            of(&r, "cs/App.csproj"),
            [
                ["Newtonsoft.Json", "13.0.3", "prod"],
                ["Serilog", "3.1.1", "prod"]
            ]
        );

        let broken = r
            .manifests
            .iter()
            .find(|m| m.path == "broken/package.json")
            .unwrap();
        assert_eq!(broken.count, 0);
        assert!(
            broken
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("JSON Parse error: "))
        );
    }

    #[test]
    fn strips_comments_from_requirements_with_crlf_endings() {
        let r = read(&[(
            "requirements.txt",
            "# tools\r\nrequests>=2 # c\r\nrich==13.7.0\r\n",
        )]);
        assert_eq!(
            of(&r, "requirements.txt"),
            [["requests", ">=2", "prod"], ["rich", "==13.7.0", "prod"]]
        );
    }

    #[test]
    fn shows_gradle_rich_versions_by_their_strongest_constraint() {
        let r = read(&[(
            "gradle/libs.versions.toml",
            "[versions]\ns = { strictly = \"1.0\", prefer = \"1.1\" }\nr = { require = \"2.0\", prefer = \"2.1\" }\np = { prefer = \"3.0\" }\nx = { reject = [\"4.0\"] }\n[libraries]\nls = { module = \"g:s\", version.ref = \"s\" }\nlr = { module = \"g:r\", version.ref = \"r\" }\nlp = { module = \"g:p\", version.ref = \"p\" }\nlx = { module = \"g:x\", version.ref = \"x\" }\nli = { module = \"g:i\", version = { strictly = \"5.0\" } }\n",
        )]);
        assert_eq!(
            of(&r, "gradle/libs.versions.toml"),
            [
                ["g:s", "1.0", "library"],
                ["g:r", "2.0", "library"],
                ["g:p", "3.0", "library"],
                ["g:x", "", "library"],
                ["g:i", "5.0", "library"],
            ]
        );
    }

    #[test]
    fn detects_build_package_and_ci_tools() {
        let r = read(MANIFESTS);
        let tools: Vec<&str> = r.tooling.iter().map(|t| t.name).collect();
        for name in [
            "Gradle",
            "Maven",
            "Node.js package",
            "Python packaging",
            "Go modules",
            "Cargo",
            "Bundler",
            "Composer",
            "Flutter / Dart pub",
            ".NET",
            "Docker",
            "GitHub Actions",
            "Soong (Android.bp)",
        ] {
            assert!(tools.contains(&name), "{name}");
        }
    }

    #[test]
    fn keeps_javascript_key_order_and_string_conversion() {
        let r = read(&[
            (
                "d/package.json",
                r#"{"dependencies":{"b":"1","10":"2","2":"3","a":"4"}}"#,
            ),
            ("n/package.json", "null"),
            ("e/pubspec.yaml", ""),
            ("c/composer.json", "null"),
            (
                "g/pubspec.yaml",
                "name: x\ndependencies:\n  1: ^1.0\n  true: x\n  ~: y\n  a: 1.5\n",
            ),
            (
                "gradle/libs.versions.toml",
                "[versions]\na = 1.5\nb = { strictly = \"1\" }\nc = [1, \"x\"]\nd = 2024-01-02T03:04:05Z\n[libraries]\nl2 = \"g\"\nl4 = { group = 5, version.ref = \"b\" }\nl5 = { version.ref = \"c\" }\nl6 = { version.ref = \"d\" }\nl8 = { version.ref = \"zz\" }\n[plugins]\np1 = \"id:1:2\"\np2 = { id = \"x\", version.ref = \"a\" }\n",
            ),
        ]);
        assert_eq!(
            of(&r, "d/package.json"),
            [
                ["2", "3", "prod"],
                ["10", "2", "prod"],
                ["b", "1", "prod"],
                ["a", "4", "prod"]
            ]
        );
        assert_eq!(
            of(&r, "g/pubspec.yaml"),
            [
                ["1", "^1.0", "prod"],
                ["true", "x", "prod"],
                ["null", "y", "prod"],
                ["a", "", "prod"]
            ]
        );
        assert_eq!(
            of(&r, "gradle/libs.versions.toml"),
            [
                ["g:undefined", "", "library"],
                ["5:l4", "1", "library"],
                [":l5", "1,x", "library"],
                [":l6", "2024-01-02T03:04:05Z", "library"],
                [":l8", "zz", "library"],
                ["id", "1", "plugin"],
                ["x", "1.5", "plugin"],
            ]
        );
        let error = |path: &str| {
            r.manifests
                .iter()
                .find(|m| m.path == path)
                .and_then(|m| m.error.clone())
        };
        assert_eq!(
            error("n/package.json").as_deref(),
            Some("null is not an object (evaluating 't.dependencies')")
        );
        assert_eq!(
            error("e/pubspec.yaml").as_deref(),
            Some("null is not an object (evaluating 't.dependencies')")
        );
        assert_eq!(
            error("c/composer.json").as_deref(),
            Some("null is not an object (evaluating 't.require')")
        );
    }
}
