use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use globset::{GlobBuilder, GlobMatcher};
use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;

use crate::js;
use crate::types::{ExcludeReason, ExcludedDir};

pub const DEFAULT_EXCLUDED_DIRS: &[&str] = &[
    ".git",
    ".repo",
    "node_modules",
    "bower_components",
    "vendor",
    "dist",
    "build",
    "out",
    "target",
    ".gradle",
    ".idea",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".nuxt",
    "coverage",
    "Pods",
    "DerivedData",
    ".dart_tool",
    ".cxx",
    "generated",
    "__generated__",
    "__snapshots__",
    ".svelte-kit",
    ".turbo",
    ".angular",
    ".expo",
    ".kotlin",
    ".fvm",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    ".terraform",
];

const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "bun.lockb",
    "Cargo.lock",
    "go.sum",
    "poetry.lock",
    "Pipfile.lock",
    "uv.lock",
    "Gemfile.lock",
    "composer.lock",
    "pubspec.lock",
    "Podfile.lock",
    "packages.lock.json",
    "gradle.lockfile",
    "flake.lock",
    "mix.lock",
];

static GENERATED_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"@generated|(?-u:\b)DO NOT (EDIT|MODIFY)(?-u:\b)|(?-u:\b)([Aa]uto-?generated|AUTO-?GENERATED)(?-u:\b)").unwrap()
});
static MINIFIED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.-]min\.(js|css)$").unwrap());
static GENERATED_NAMES: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
    [
        (r"\.(g|freezed|gr|mocks)\.dart$", "generated Dart code"),
        (
            r"\.pb\.|\.pb(enum|json)\.dart$|_pb2(_grpc)?\.pyi?$",
            "protobuf output",
        ),
        (
            r"\.generated\.[^.]+$|(?i:\.designer\.cs)$",
            "generated file name",
        ),
        (r"\.(js|mjs|cjs|css|ts)\.map$", "source map"),
        (r"\.snap$", "test snapshot"),
    ]
    .map(|(pattern, reason)| (Regex::new(pattern).unwrap(), reason))
});
static TEST_DIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)(tests?|__tests__|androidTest)/").unwrap());
static TEST_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\.(test|spec)\.[^/]+|_test\.(go|py)|Tests?\.(java|kt|kts|swift|cs|scala|groovy)|_spec\.rb)$|(^|/)test_[^/]+\.py$").unwrap()
});

const ASSET_EXTENSIONS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".avif", ".bmp", ".ico", ".icns", ".tif", ".tiff",
    ".heic", ".psd", ".ai", ".eps", ".ttf", ".otf", ".woff", ".woff2", ".eot", ".mp3", ".wav",
    ".ogg", ".oga", ".flac", ".aac", ".m4a", ".opus", ".mp4", ".m4v", ".mov", ".webm", ".mkv",
    ".avi", ".zip", ".gz", ".tgz", ".bz2", ".xz", ".zst", ".7z", ".rar", ".tar", ".jar", ".aar",
    ".apk", ".aab", ".ipa", ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".odt",
    ".ods", ".odp",
];

const MAX_AVERAGE_LINE: f64 = 500.0;
const BINARY_SNIFF_BYTES: usize = 8000;

/// An `--exclude` pattern, matched as `Bun.Glob` matches: each leading `!` flips the result, and an invalid pattern is literal text.
pub struct Exclude {
    negated: bool,
    glob: GlobMatcher,
}

impl Exclude {
    pub fn new(pattern: &str) -> Exclude {
        let body = pattern.trim_start_matches('!');
        let negated = (pattern.len() - body.len()) % 2 == 1;
        let build = |p: &str| GlobBuilder::new(p).literal_separator(true).build();
        let glob = build(body)
            .or_else(|_| build(&globset::escape(body)))
            .expect("an escaped pattern is a valid glob");
        Exclude {
            negated,
            glob: glob.compile_matcher(),
        }
    }

    pub fn is_match(&self, rel: &str) -> bool {
        self.glob.is_match(rel) != self.negated
    }
}

pub struct WalkedFile {
    pub rel: String,
    pub abs: PathBuf,
    /// Why `.gitattributes` marks the file generated or vendored.
    pub generated: Option<&'static str>,
}

#[derive(Default)]
pub struct WalkResult {
    pub files: Vec<WalkedFile>,
    pub excluded_dirs: Vec<ExcludedDir>,
    pub excluded_files: u64,
    pub gitignored_files: u64,
    pub symlinks: u64,
    pub unreadable: Vec<String>,
}

struct IgnoreLevel {
    /// The folder holding the rules, relative to the scanned folder; empty for the scanned folder and the levels above it.
    base: String,
    /// The scanned folder, relative to a level above it; empty for the levels inside.
    prefix: String,
    rules: Gitignore,
}

/// `rel` relative to the folder `base`, both relative to the scanned folder.
fn local<'a>(base: &str, rel: &'a str) -> &'a str {
    if base.is_empty() {
        rel
    } else {
        &rel[base.len() + 1..]
    }
}

/// One `.gitignore` as the `ignore` npm package tests a path: a parent folder that is ignored decides first, then the last matching rule.
/// Parent folders that end at or before byte `from` are not tested, so the scanned folder and its parents are never ignored.
fn test_level(rules: &Gitignore, path: &str, is_dir: bool, from: usize) -> Match<()> {
    for (i, _) in path.match_indices('/').filter(|&(i, _)| i > from) {
        if rules.matched(&path[..i], true).is_ignore() {
            return Match::Ignore(());
        }
    }
    match rules.matched(path, is_dir) {
        Match::Ignore(_) => Match::Ignore(()),
        Match::Whitelist(_) => Match::Whitelist(()),
        Match::None => Match::None,
    }
}

/// Applies each level from the lowest priority up; a later level can re-include what an earlier one ignored.
fn is_ignored(levels: &[IgnoreLevel], rel: &str, is_dir: bool) -> bool {
    let mut ignored = false;
    for level in levels {
        let local = local(&level.base, rel);
        let found = if level.prefix.is_empty() {
            test_level(&level.rules, local, is_dir, 0)
        } else {
            let path = format!("{}/{local}", level.prefix);
            test_level(&level.rules, &path, is_dir, level.prefix.len())
        };
        match found {
            Match::Ignore(_) => ignored = true,
            Match::Whitelist(_) => ignored = false,
            Match::None => {}
        }
    }
    ignored
}

/// The global excludes file: `core.excludesFile`, else `$XDG_CONFIG_HOME/git/ignore` or `~/.config/git/ignore`.
fn excludes_file(top: &Path) -> Option<PathBuf> {
    match crate::git::git(top, &["config", "--path", "--get", "core.excludesFile"]) {
        Ok((true, out)) => Some(top.join(out.trim_end_matches(['\n', '\r']))),
        _ => {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
            Some(config.join("git").join("ignore"))
        }
    }
}

/// The git folder of the work tree at `top`; a `.git` file points to it, and a linked work tree shares its `info` folder.
fn git_dir(top: &Path) -> Option<PathBuf> {
    let dot = top.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let dir = top.join(text.strip_prefix("gitdir:")?.trim());
    Some(match fs::read_to_string(dir.join("commondir")) {
        Ok(common) => dir.join(common.trim()),
        Err(_) => dir,
    })
}

/// The work tree root holding the scanned folder, and the folders from it down to the scanned folder's parent.
fn repo_parents(root: &Path) -> Option<(&Path, Vec<&Path>)> {
    let top = root.ancestors().find(|dir| dir.join(".git").exists())?;
    let mut parents: Vec<&Path> = root
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(top))
        .collect();
    parents.reverse();
    Some((top, parents))
}

/// The scanned folder relative to `dir`, one of its parents, with `/` between names.
fn prefix_from(root: &Path, dir: &Path) -> Option<String> {
    let names: Vec<_> = root
        .strip_prefix(dir)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    Some(names.join("/"))
}

/// Ignore rules from outside the scanned folder, lowest priority first.
/// - The global excludes file, then `.git/info/exclude`, then each `.gitignore` from the repository root down to the folder's parent.
/// - None when the folder is not in a git work tree, as git does.
fn parent_levels(root: &Path) -> Vec<IgnoreLevel> {
    let Some((top, parents)) = repo_parents(root) else {
        return Vec::new();
    };
    let mut sources: Vec<(PathBuf, &Path)> = Vec::new();
    sources.extend(excludes_file(top).map(|file| (file, top)));
    sources.extend(git_dir(top).map(|dir| (dir.join("info").join("exclude"), top)));
    sources.extend(parents.into_iter().map(|dir| (dir.join(".gitignore"), dir)));

    sources
        .into_iter()
        .filter_map(|(file, dir)| {
            let rules = parse_gitignore(&js::decode_text(&fs::read(file).ok()?));
            if rules.is_empty() {
                return None;
            }
            Some(IgnoreLevel {
                base: String::new(),
                prefix: prefix_from(root, dir)?,
                rules,
            })
        })
        .collect()
}

/// The `.gitattributes` files from the repository root down to the scanned folder's parent; none outside a git work tree.
fn parent_attrs(root: &Path) -> Vec<AttrLevel> {
    let Some((_, parents)) = repo_parents(root) else {
        return Vec::new();
    };
    parents
        .into_iter()
        .filter_map(|dir| {
            let text = js::decode_text(&fs::read(dir.join(".gitattributes")).ok()?);
            Some(parse_gitattributes("", &prefix_from(root, dir)?, &text))
        })
        .collect()
}

/// The `linguist-generated` and `linguist-vendored` rules of one `.gitattributes`.
/// A match sets the attribute and a whitelist match unsets it; the last matching line wins, as in git.
struct AttrLevel {
    /// As in `IgnoreLevel`.
    base: String,
    prefix: String,
    generated: Gitignore,
    vendored: Gitignore,
}

/// Reads the two linguist attributes; `attr` and `attr=true` set one, `-attr`, `!attr` and other values unset it.
fn parse_gitattributes(base: &str, prefix: &str, text: &str) -> AttrLevel {
    let mut generated = GitignoreBuilder::new(".");
    let mut vendored = GitignoreBuilder::new(".");
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(pattern) = words.next().filter(|p| !p.starts_with(['#', '!'])) else {
            continue;
        };
        let pattern = literal_braces(pattern);
        for attr in words {
            let (name, set) = match attr.split_once('=') {
                Some((name, value)) => (name, value == "true"),
                None => match attr.strip_prefix(['-', '!']) {
                    Some(name) => (name, false),
                    None => (attr, true),
                },
            };
            let builder = match name {
                "linguist-generated" => &mut generated,
                "linguist-vendored" => &mut vendored,
                _ => continue,
            };
            let line = if set {
                pattern.clone()
            } else {
                format!("!{pattern}")
            };
            let _ = builder.add_line(None, &line);
        }
    }
    let build = |b: GitignoreBuilder| b.build().unwrap_or_else(|_| Gitignore::empty());
    AttrLevel {
        base: base.to_string(),
        prefix: prefix.to_string(),
        generated: build(generated),
        vendored: build(vendored),
    }
}

/// Why the `.gitattributes` files from the root down mark a file generated or vendored.
fn linguist(levels: &[AttrLevel], rel: &str) -> Option<&'static str> {
    let (mut generated, mut vendored) = (false, false);
    for level in levels {
        let local = local(&level.base, rel);
        let path = if level.prefix.is_empty() {
            Cow::Borrowed(local)
        } else {
            Cow::Owned(format!("{}/{local}", level.prefix))
        };
        for (rules, set) in [
            (&level.generated, &mut generated),
            (&level.vendored, &mut vendored),
        ] {
            match rules.matched(path.as_ref(), false) {
                Match::Ignore(_) => *set = true,
                Match::Whitelist(_) => *set = false,
                Match::None => {}
            }
        }
    }
    if generated {
        Some("linguist-generated in .gitattributes")
    } else if vendored {
        Some("linguist-vendored in .gitattributes")
    } else {
        None
    }
}

/// End of the globset character class opening at `open`, or `None` when it is unclosed.
fn class_end(chars: &[char], open: usize) -> Option<usize> {
    let mut i = open + 1;
    if matches!(chars.get(i), Some('!' | '^')) {
        i += 1;
    }
    let first = i;
    while i < chars.len() {
        match chars[i] {
            ']' if i > first => return Some(i),
            '[' if chars.get(i + 1) == Some(&':') => {
                let name = chars[i + 2..]
                    .iter()
                    .take_while(|c| c.is_ascii_lowercase())
                    .count();
                let close = i + 2 + name;
                if name <= 8 && chars.get(close) == Some(&':') && chars.get(close + 1) == Some(&']')
                {
                    i = close + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Escapes `{` and `}` outside character classes: git and the `ignore` npm package read them literally, globset as alternation.
fn literal_braces(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                let end = (i + 2).min(chars.len());
                out.extend(&chars[i..end]);
                i = end;
                continue;
            }
            '[' => match class_end(&chars, i) {
                Some(end) => {
                    out.extend(&chars[i..=end]);
                    i = end;
                }
                None => out.push('['),
            },
            c @ ('{' | '}') => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// Parses a `.gitignore` as the `ignore` npm package does.
/// - Braces are literal, and matching ignores case.
/// - A line with an unclosed `[` matches nothing.
fn parse_gitignore(text: &str) -> Gitignore {
    let mut builder = GitignoreBuilder::new(".");
    builder
        .case_insensitive(true)
        .expect("setting case sensitivity cannot fail")
        .allow_unclosed_class(false);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let _ = builder.add_line(None, &literal_braces(line));
    }
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

struct Walker<'a> {
    use_gitignore: bool,
    excludes: Vec<Exclude>,
    skip: HashSet<&'a Path>,
    result: WalkResult,
    levels: Vec<IgnoreLevel>,
    attrs: Vec<AttrLevel>,
}

impl Walker<'_> {
    fn excluded(&self, rel: &str) -> bool {
        self.excludes.iter().any(|g| g.is_match(rel))
    }

    fn visit(&mut self, abs_dir: &Path, rel_dir: &str) -> io::Result<()> {
        let listed = fs::read_dir(abs_dir).and_then(|dir| {
            dir.map(|e| {
                e.and_then(|e| {
                    Ok((
                        e.file_name().to_string_lossy().into_owned(),
                        e.path(),
                        e.file_type()?,
                    ))
                })
            })
            .collect::<io::Result<Vec<_>>>()
        });
        let mut entries = match listed {
            Ok(entries) => entries,
            Err(err) if rel_dir.is_empty() => return Err(js::path_error(err, "scandir", abs_dir)),
            Err(_) => {
                self.result.unreadable.push(rel_dir.to_string());
                return Ok(());
            }
        };
        entries.sort_by(|a, b| js::utf16_cmp(&a.0, &b.0));

        let pushed = self.use_gitignore
            && entries
                .iter()
                .any(|(name, _, t)| name == ".gitignore" && t.is_file());
        if pushed {
            let path = abs_dir.join(".gitignore");
            let text = js::decode_text(
                &fs::read(&path).map_err(|err| js::path_error(err, "open", &path))?,
            );
            self.levels.push(IgnoreLevel {
                base: rel_dir.to_string(),
                prefix: String::new(),
                rules: parse_gitignore(&text),
            });
        }
        let attributes = entries
            .iter()
            .any(|(name, _, t)| name == ".gitattributes" && t.is_file())
            .then(|| fs::read(abs_dir.join(".gitattributes")).ok())
            .flatten();
        if let Some(bytes) = &attributes {
            self.attrs
                .push(parse_gitattributes(rel_dir, "", &js::decode_text(bytes)));
        }

        for (name, abs, file_type) in entries {
            let rel = if rel_dir.is_empty() {
                name.clone()
            } else {
                format!("{rel_dir}/{name}")
            };
            if file_type.is_symlink() {
                self.result.symlinks += 1;
            } else if file_type.is_dir() {
                let reason = if DEFAULT_EXCLUDED_DIRS.contains(&name.as_str()) {
                    Some(ExcludeReason::Default)
                } else if self.excluded(&rel) {
                    Some(ExcludeReason::Exclude)
                } else if is_ignored(&self.levels, &rel, true) {
                    Some(ExcludeReason::Gitignore)
                } else {
                    None
                };
                match reason {
                    Some(reason) => self
                        .result
                        .excluded_dirs
                        .push(ExcludedDir { path: rel, reason }),
                    None => self.visit(&abs, &rel)?,
                }
            } else if file_type.is_file() {
                if self.skip.contains(abs.as_path()) {
                    continue;
                }
                if self.excluded(&rel) {
                    self.result.excluded_files += 1;
                } else if is_ignored(&self.levels, &rel, false) {
                    self.result.gitignored_files += 1;
                } else {
                    let generated = linguist(&self.attrs, &rel);
                    self.result.files.push(WalkedFile {
                        rel,
                        abs,
                        generated,
                    });
                }
            }
        }

        if pushed {
            self.levels.pop();
        }
        if attributes.is_some() {
            self.attrs.pop();
        }
        Ok(())
    }
}

/// Walks the folder without following symlinks, skipping excluded and ignored paths. Paths are POSIX and relative to the root.
/// With `use_gitignore`, the rules of the git repository around the folder apply too.
pub fn walk(
    root: &Path,
    use_gitignore: bool,
    excludes: &[String],
    skip_paths: &[PathBuf],
) -> io::Result<WalkResult> {
    let mut walker = Walker {
        use_gitignore,
        excludes: excludes.iter().map(|p| Exclude::new(p)).collect(),
        skip: skip_paths.iter().map(PathBuf::as_path).collect(),
        result: WalkResult::default(),
        levels: if use_gitignore {
            parent_levels(root)
        } else {
            Vec::new()
        },
        attrs: parent_attrs(root),
    };
    walker.visit(root, "")?;
    Ok(walker.result)
}

/// Reason a file is generated, judged from its name alone.
pub fn generated_by_name(path: &str) -> Option<&'static str> {
    let name = js::basename(path);
    if LOCKFILES.contains(&name) {
        return Some("lockfile");
    }
    if MINIFIED.is_match(name) {
        return Some("minified");
    }
    GENERATED_NAMES
        .iter()
        .find(|(pattern, _)| pattern.is_match(name))
        .map(|(_, reason)| *reason)
}

/// Reason a file is generated, judged from its content.
pub fn generated_by_content(lines: &[&str], bytes: usize) -> Option<&'static str> {
    if lines.iter().take(5).any(|l| GENERATED_HEADER.is_match(l)) {
        return Some("generated header");
    }
    if !lines.is_empty() && bytes as f64 / lines.len() as f64 > MAX_AVERAGE_LINE {
        return Some("very long lines");
    }
    None
}

/// Images, fonts, media, archives and office documents: files with no code to count. `ext` is lowercase with its dot.
pub fn is_asset(ext: &str) -> bool {
    ASSET_EXTENSIONS.contains(&ext)
}

pub fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0)
}

pub fn is_test_path(path: &str) -> bool {
    TEST_DIR.is_match(path) || TEST_NAME.is_match(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};
    use crate::types::Generated;

    fn files(root: &Path, use_gitignore: bool, excludes: &[&str], skip: &[PathBuf]) -> WalkResult {
        let excludes: Vec<String> = excludes.iter().map(|s| s.to_string()).collect();
        walk(root, use_gitignore, &excludes, skip).unwrap()
    }

    fn rels(r: &WalkResult) -> Vec<&str> {
        r.files.iter().map(|f| f.rel.as_str()).collect()
    }

    #[test]
    fn follows_nested_gitignore_files_including_negation() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (".gitignore", "*.log\nsecret/\n"),
                ("a.ts", "a"),
                ("debug.log", "x"),
                ("secret/key.ts", "k"),
                ("sub/.gitignore", "!keep.log\nlocal.ts\n"),
                ("sub/keep.log", "x"),
                ("sub/local.ts", "x"),
                ("sub/ok.ts", "x"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(
            rels(&r),
            [
                ".gitignore",
                "a.ts",
                "sub/.gitignore",
                "sub/keep.log",
                "sub/ok.ts"
            ]
        );
        assert_eq!(
            r.excluded_dirs,
            [ExcludedDir {
                path: "secret".into(),
                reason: ExcludeReason::Gitignore
            }]
        );
        assert_eq!(r.gitignored_files, 2);

        let all = files(root.path(), false, &[], &[]);
        assert!(rels(&all).contains(&"secret/key.ts"));
        assert!(rels(&all).contains(&"debug.log"));
    }

    #[test]
    fn a_folder_ignored_by_a_shallower_gitignore_keeps_its_files_ignored() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (".gitignore", "logs/\n"),
                ("sub/.gitignore", "!logs/\n"),
                ("sub/logs/a.ts", "a"),
                ("b.ts", "b"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), [".gitignore", "b.ts", "sub/.gitignore"]);
        assert_eq!(r.gitignored_files, 1);
    }

    #[test]
    fn follows_the_ignore_rules_of_the_repository_around_the_folder() {
        let repo = temp_dir();
        let elsewhere = temp_dir();
        let top = repo.path();
        let global = elsewhere.path().join("ignore");
        for args in [
            vec!["init", "-q"],
            vec!["config", "core.excludesFile", global.to_str().unwrap()],
        ] {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(top)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success());
        }
        fs::write(&global, "*.tmp.ts\n").unwrap();
        write_tree(
            top,
            &[
                (".gitignore", "*.log\napp/\n"),
                (".git/info/exclude", "secret.ts\n"),
                ("app/.gitignore", "!keep.log\n"),
                ("app/a.ts", "a"),
                ("app/b.log", "b"),
                ("app/keep.log", "k"),
                ("app/secret.ts", "s"),
                ("app/x.tmp.ts", "x"),
                ("app/sub/c.ts", "c"),
                ("top.ts", "t"),
            ],
        );

        let app = files(&top.join("app"), true, &[], &[]);
        assert_eq!(rels(&app), [".gitignore", "a.ts", "keep.log", "sub/c.ts"]);
        assert_eq!(app.gitignored_files, 3);

        let whole = files(top, true, &[], &[]);
        assert_eq!(rels(&whole), [".gitignore", "top.ts"]);
        assert!(whole.excluded_dirs.contains(&ExcludedDir {
            path: "app".into(),
            reason: ExcludeReason::Gitignore
        }));

        let unfiltered = files(&top.join("app"), false, &[], &[]);
        assert_eq!(unfiltered.files.len(), 7);
    }

    #[test]
    fn reads_info_exclude_through_a_git_file() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                ("w/.git", "gitdir: ../store/worktrees/w\n"),
                ("store/worktrees/w/commondir", "../..\n"),
                ("store/info/exclude", "x.ts\n"),
                ("w/x.ts", "x"),
                ("w/y.ts", "y"),
            ],
        );
        let r = files(&root.path().join("w"), true, &[], &[]);
        assert_eq!(rels(&r), [".git", "y.ts"]);
    }

    #[test]
    fn skips_files_gitattributes_marks_generated_or_vendored() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (
                    ".gitattributes",
                    "# linguist\napi/** linguist-generated=true\nthird_party/** linguist-vendored\nthird_party/own.ts -linguist-vendored\n",
                ),
                ("api/.gitattributes", "keep.ts linguist-generated=false\n"),
                ("api/client.ts", "const a = 1;\n"),
                ("api/keep.ts", "const k = 1;\n"),
                ("third_party/lib.ts", "const l = 1;\n"),
                ("third_party/own.ts", "const o = 1;\n"),
                ("src/app.ts", "const p = 1;\n"),
            ],
        );
        let r = analyze_dir(root.path(), |_| {});
        let counted: Vec<&str> = r.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(counted, ["api/keep.ts", "src/app.ts", "third_party/own.ts"]);
        let skipped: Vec<(&str, &str)> = r
            .skipped
            .generated
            .iter()
            .map(|g| (g.path.as_str(), g.reason))
            .collect();
        assert_eq!(
            skipped,
            [
                ("api/.gitattributes", "linguist-generated in .gitattributes"),
                ("api/client.ts", "linguist-generated in .gitattributes"),
                ("third_party/lib.ts", "linguist-vendored in .gitattributes"),
            ]
        );
    }

    #[test]
    fn applies_the_gitattributes_of_the_repository_around_the_folder() {
        let repo = temp_dir();
        let top = repo.path();
        write_tree(
            top,
            &[
                (".git/HEAD", "ref: refs/heads/main\n"),
                (
                    ".gitattributes",
                    "app/api/** linguist-generated\n*.gen.ts linguist-generated\n",
                ),
                ("app/.gitattributes", "keep.gen.ts -linguist-generated\n"),
                ("app/api/client.ts", "const c = 1;\n"),
                ("app/x.gen.ts", "const x = 1;\n"),
                ("app/keep.gen.ts", "const k = 1;\n"),
                ("app/a.ts", "const a = 1;\n"),
            ],
        );
        let r = analyze_dir(&top.join("app"), |_| {});
        let counted: Vec<&str> = r.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(counted, ["a.ts", "keep.gen.ts"]);
        let skipped: Vec<&str> = r
            .skipped
            .generated
            .iter()
            .map(|g| g.path.as_str())
            .collect();
        assert_eq!(skipped, ["api/client.ts", "x.gen.ts"]);
    }

    #[test]
    fn recognises_generated_files_by_name() {
        for (path, reason) in [
            ("lib/a.g.dart", Some("generated Dart code")),
            ("lib/a.freezed.dart", Some("generated Dart code")),
            ("test/a.mocks.dart", Some("generated Dart code")),
            ("api/x.pb.go", Some("protobuf output")),
            ("lib/x.pbjson.dart", Some("protobuf output")),
            ("x_pb2.py", Some("protobuf output")),
            ("x_pb2_grpc.py", Some("protobuf output")),
            ("x_pb2.pyi", Some("protobuf output")),
            ("Form1.Designer.cs", Some("generated file name")),
            ("src/types.generated.ts", Some("generated file name")),
            ("dist/app.js.map", Some("source map")),
            ("a.test.ts.snap", Some("test snapshot")),
            ("yarn.lock", Some("lockfile")),
            ("a.min.js", Some("minified")),
            ("lib/a.dart", None),
            ("map.ts", None),
            ("pb.go", None),
            ("libc.map", None),
            ("x.generated.c.template", None),
            ("designer.ts", None),
        ] {
            assert_eq!(generated_by_name(path), reason, "{path}");
        }
    }

    #[test]
    fn escapes_gitignore_braces_outside_classes() {
        for (line, escaped) in [
            ("*.{log,ts}", r"*.\{log,ts\}"),
            ("lit}", r"lit\}"),
            (r"\{a\}", r"\{a\}"),
            ("[{}]x", "[{}]x"),
            ("[]{]", "[]{]"),
            ("[!{]", "[!{]"),
            ("[[:alpha:]{]", "[[:alpha:]{]"),
            ("[{", r"[\{"),
            ("a[b{", r"a[b\{"),
            (r"a\", r"a\"),
        ] {
            assert_eq!(literal_braces(line), escaped, "{line}");
        }
    }

    #[test]
    fn gitignore_braces_match_literally() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (
                    ".gitignore",
                    "*.{log,ts}\n{a,b}/**\nlit{1}.ts\n[{]x.ts\n\\{y\\}.ts\n",
                ),
                ("a.ts", "a"),
                ("a/y.ts", "y"),
                ("b/z.ts", "z"),
                ("x.{log,ts}", "x"),
                ("lit{1}.ts", "l"),
                ("{x.ts", "x"),
                ("{y}.ts", "y"),
                ("{a,b}/c.ts", "c"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), [".gitignore", "a/y.ts", "a.ts", "b/z.ts"]);
        assert_eq!(r.gitignored_files, 5);
    }

    #[test]
    fn a_gitignore_line_with_an_unclosed_class_matches_nothing() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (".gitignore", "[abc\n[{\nx[]y\n"),
                ("[abc", "a"),
                ("[{", "b"),
                ("x[]y", "c"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), [".gitignore", "[abc", "[{", "x[]y"]);
        assert_eq!(r.gitignored_files, 0);
    }

    #[test]
    fn gitignore_matching_ignores_case() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (".gitignore", "build/\nsecret.ts\n"),
                ("Build/x.ts", "x"),
                ("Secret.ts", "s"),
                ("keep.ts", "k"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), [".gitignore", "keep.ts"]);
        assert_eq!(
            r.excluded_dirs,
            [ExcludedDir {
                path: "Build".into(),
                reason: ExcludeReason::Gitignore
            }]
        );
        assert_eq!(r.gitignored_files, 1);
    }

    // macOS file systems refuse names that are not UTF-8.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn reads_files_whose_names_are_not_utf8() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let root = temp_dir();
        let dir = root.path().join(OsStr::from_bytes(b"d\xfe"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("b.ts"), "b").unwrap();
        fs::write(root.path().join(OsStr::from_bytes(b"f\xfd.ts")), "f").unwrap();
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), ["d\u{FFFD}/b.ts", "f\u{FFFD}.ts"]);
        assert!(r.unreadable.is_empty());
        assert!(r.files.iter().all(|f| f.abs.is_file()));
    }

    #[test]
    fn always_excludes_dependency_and_build_folders() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                ("node_modules/x.js", "x"),
                ("app/build/y.js", "y"),
                ("src/z.ts", "z"),
                ("src/generated/g.ts", "g"),
                (".turbo/t.json", "t"),
                (".git/config", "c"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), ["src/z.ts"]);
        let mut dirs: Vec<&str> = r.excluded_dirs.iter().map(|d| d.path.as_str()).collect();
        dirs.sort();
        assert_eq!(
            dirs,
            [
                ".git",
                ".turbo",
                "app/build",
                "node_modules",
                "src/generated"
            ]
        );
        assert!(
            r.excluded_dirs
                .iter()
                .all(|d| d.reason == ExcludeReason::Default)
        );
    }

    #[test]
    fn applies_exclude_globs_to_files_and_folders() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[("src/a.ts", "a"), ("src/b.gen.ts", "b"), ("docs/c.md", "c")],
        );
        let r = files(root.path(), true, &["**/*.gen.ts", "docs"], &[]);
        assert_eq!(rels(&r), ["src/a.ts"]);
        assert_eq!(r.excluded_files, 1);
        assert_eq!(
            r.excluded_dirs,
            [ExcludedDir {
                path: "docs".into(),
                reason: ExcludeReason::Exclude
            }]
        );
    }

    #[test]
    fn exclude_patterns_match_as_bun_glob_does() {
        for (pattern, path, expected) in [
            ("*.ts", ".x.ts", true),
            ("src/*", "src/.hidden", true),
            ("docs", "docs", true),
            ("**/*.gen.ts", "b.gen.ts", true),
            ("src/**", "src", false),
            ("src/**", "src/a/b", true),
            ("{a,b}/x", "b/x", true),
            ("*", "a/b", false),
            ("**", "a/b", true),
            ("a/**/b", "a/b", true),
            ("[abc", "[abc", true),
            ("!a", "b", true),
            ("!a", "a", false),
            ("!!a", "a", true),
            ("src/", "src", false),
            ("*.TS", "a.ts", false),
            ("a?c", "a/c", false),
            ("**/test", "x/test", true),
            ("test/**", "test/a.ts", true),
        ] {
            assert_eq!(
                Exclude::new(pattern).is_match(path),
                expected,
                "{pattern} against {path}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks_so_a_loop_ends() {
        let root = temp_dir();
        write_tree(root.path(), &[("a.ts", "a")]);
        std::os::unix::fs::symlink(root.path(), root.path().join("loop")).unwrap();
        std::os::unix::fs::symlink(root.path().join("a.ts"), root.path().join("link.ts")).unwrap();
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), ["a.ts"]);
        assert_eq!(r.symlinks, 2);
    }

    #[test]
    fn skips_the_paths_it_is_told_to_skip() {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[("a.ts", "a"), ("report.html", "<p>old report</p>")],
        );
        let r = files(root.path(), true, &[], &[root.path().join("report.html")]);
        assert_eq!(rels(&r), ["a.ts"]);
    }

    #[test]
    fn records_binary_too_large_generated_and_unrecognised_files() {
        let root = temp_dir();
        let big = "const x = 1;\n".repeat(100);
        let long = format!("var s = \"{}\";\n", "x".repeat(600));
        write_tree(
            root.path(),
            &[
                ("ok.ts", "const a = 1;\n"),
                ("big.ts", &big),
                (
                    "gen.go",
                    "// Code generated by tool. DO NOT EDIT.\npackage x\n",
                ),
                ("package-lock.json", "{}"),
                ("app.min.js", "var a=1;"),
                ("long.js", &long),
                ("notes", "plain words\n"),
                ("run", "#!/bin/sh\necho hi\n"),
            ],
        );
        fs::write(root.path().join("bin.ts"), [0x63, 0x00, 0x01, 0x02]).unwrap();
        fs::write(root.path().join("photo.png"), [0x89, 0x50]).unwrap();
        fs::write(root.path().join("tool"), [0x7f, 0x45, 0x4c, 0x46, 0x00]).unwrap();

        let r = analyze_dir(root.path(), |o| o.max_file_size = 1000);
        let found: Vec<(&str, &str)> = r
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.language))
            .collect();
        assert_eq!(found, [("ok.ts", "TypeScript"), ("run", "Shell")]);
        assert_eq!(r.skipped.binary, ["bin.ts", "tool"]);
        assert_eq!(r.skipped.too_large.len(), 1);
        assert_eq!(
            (
                r.skipped.too_large[0].path.as_str(),
                r.skipped.too_large[0].bytes
            ),
            ("big.ts", 1300)
        );
        let generated = |path: &str, reason| Generated {
            path: path.into(),
            reason,
        };
        assert_eq!(
            r.skipped.generated,
            [
                generated("app.min.js", "minified"),
                generated("gen.go", "generated header"),
                generated("long.js", "very long lines"),
                generated("package-lock.json", "lockfile"),
            ]
        );
        let unrecognised: Vec<(&str, u64)> = r
            .skipped
            .unrecognised
            .iter()
            .map(|u| (u.extension.as_str(), u.files))
            .collect();
        assert_eq!(unrecognised, [("(no extension)", 1)]);
        let assets: Vec<(&str, u64)> = r
            .skipped
            .assets
            .iter()
            .map(|u| (u.extension.as_str(), u.files))
            .collect();
        assert_eq!(assets, [(".png", 1)]);
    }

    #[test]
    fn recognises_test_files_by_path() {
        for p in [
            "test/a.ts",
            "src/tests/b.py",
            "x/__tests__/c.js",
            "app/src/androidTest/D.kt",
            "a.test.ts",
            "b.spec.js",
            "c_test.go",
            "FooTest.java",
            "BarTest.kt",
            "pkg/test_util.py",
        ] {
            assert!(is_test_path(p), "{p}");
        }
        for p in [
            "src/app.ts",
            "src/contest.ts",
            "latest/x.ts",
            "Testing.java",
            "attest.py",
        ] {
            assert!(!is_test_path(p), "{p}");
        }
    }
}
