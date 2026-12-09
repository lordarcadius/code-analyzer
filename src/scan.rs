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
static TEST_DIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)(tests?|__tests__|androidTest)/").unwrap());
static TEST_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\.(test|spec)\.[^/]+|_test\.(go|py)|Tests?\.(java|kt|kts|swift|cs|scala|groovy)|_spec\.rb)$|(^|/)test_[^/]+\.py$").unwrap()
});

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
    base: String,
    rules: Gitignore,
}

/// One `.gitignore` as the `ignore` npm package tests a path: a parent folder that is ignored decides first, then the last matching rule.
fn test_level(rules: &Gitignore, local: &str, is_dir: bool) -> Match<()> {
    for (i, _) in local.match_indices('/') {
        if rules.matched(&local[..i], true).is_ignore() {
            return Match::Ignore(());
        }
    }
    match rules.matched(local, is_dir) {
        Match::Ignore(_) => Match::Ignore(()),
        Match::Whitelist(_) => Match::Whitelist(()),
        Match::None => Match::None,
    }
}

/// Applies each `.gitignore` from the root down; a deeper file can re-include what a shallower one ignored.
fn is_ignored(levels: &[IgnoreLevel], rel: &str, is_dir: bool) -> bool {
    let mut ignored = false;
    for level in levels {
        let local = if level.base.is_empty() {
            rel
        } else {
            &rel[level.base.len() + 1..]
        };
        match test_level(&level.rules, local, is_dir) {
            Match::Ignore(_) => ignored = true,
            Match::Whitelist(_) => ignored = false,
            Match::None => {}
        }
    }
    ignored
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
                rules: parse_gitignore(&text),
            });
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
                    self.result.files.push(WalkedFile { rel, abs });
                }
            }
        }

        if pushed {
            self.levels.pop();
        }
        Ok(())
    }
}

/// Walks the folder without following symlinks, skipping excluded and ignored paths. Paths are POSIX and relative to the root.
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
        levels: Vec::new(),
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
    None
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
                (".git/config", "c"),
            ],
        );
        let r = files(root.path(), true, &[], &[]);
        assert_eq!(rels(&r), ["src/z.ts"]);
        let mut dirs: Vec<&str> = r.excluded_dirs.iter().map(|d| d.path.as_str()).collect();
        dirs.sort();
        assert_eq!(dirs, [".git", "app/build", "node_modules"]);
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
        assert_eq!(unrecognised, [(".png", 1), ("(no extension)", 1)]);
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
