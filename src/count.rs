use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::js;
use crate::languages::{LANGUAGES, LanguageDef};
use crate::types::MarkerKind;

pub const BLANK: u8 = 0;
pub const CODE: u8 = 1;
pub const COMMENT: u8 = 2;

#[derive(Debug, PartialEq)]
pub struct FoundMarker {
    pub line: u64,
    pub kind: MarkerKind,
    pub text: String,
}

pub struct CountResult {
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
    pub complexity: u64,
    /// Per line: BLANK, CODE or COMMENT.
    pub kinds: Vec<u8>,
    pub markers: Vec<FoundMarker>,
}

#[derive(Clone, Copy, PartialEq)]
enum OpenerKind {
    Line,
    Block,
    String,
    MultilineString,
}

struct Opener {
    open: &'static [u8],
    close: &'static [u8],
    kind: OpenerKind,
}

struct Compiled {
    openers: Vec<Opener>,
    first_chars: HashSet<u8>,
    keywords: HashSet<&'static [u8]>,
    operators: Vec<&'static [u8]>,
    ternary: bool,
    nested: bool,
    comment_needs_space: bool,
}

const MAX_MARKER_TEXT: usize = 160;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)(TODO|FIXME|HACK|XXX)(?-u:\b)").unwrap());
static MARKER_LEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^[{}*#/!;-]*$", js::SPACE_CHARS)).unwrap());
static MARKER_FOLLOW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^[{}]*[:(]", js::SPACE_CHARS)).unwrap());

/// A marker counts when it opens the comment or is followed by ":" or "(", so prose such as "a TODO step" is not reported.
fn find_marker(text: &str) -> Option<(MarkerKind, String)> {
    let m = MARKER.find(text)?;
    let after = &text[m.end()..];
    if !MARKER_LEAD.is_match(&text[..m.start()]) && !MARKER_FOLLOW.is_match(after) {
        return None;
    }
    let kind = match m.as_str() {
        "TODO" => MarkerKind::Todo,
        "FIXME" => MarkerKind::Fixme,
        "HACK" => MarkerKind::Hack,
        _ => MarkerKind::Xxx,
    };
    let full = format!("{}{after}", m.as_str());
    Some((
        kind,
        js::slice_utf16(js::trim(&full), MAX_MARKER_TEXT).to_string(),
    ))
}

static COMPILED: LazyLock<HashMap<&'static str, Compiled>> =
    LazyLock::new(|| LANGUAGES.iter().map(|l| (l.name, compile(l))).collect());

fn compile(lang: &'static LanguageDef) -> Compiled {
    let mut openers: Vec<Opener> = lang
        .line_comments
        .iter()
        .map(|o| Opener {
            open: o.as_bytes(),
            close: b"",
            kind: OpenerKind::Line,
        })
        .chain(lang.block_comments.iter().map(|(o, c)| Opener {
            open: o.as_bytes(),
            close: c.as_bytes(),
            kind: OpenerKind::Block,
        }))
        .chain(lang.strings.iter().map(|o| Opener {
            open: o.as_bytes(),
            close: o.as_bytes(),
            kind: OpenerKind::String,
        }))
        .chain(lang.multiline_strings.iter().map(|o| Opener {
            open: o.as_bytes(),
            close: o.as_bytes(),
            kind: OpenerKind::MultilineString,
        }))
        .collect();
    openers.sort_by_key(|o| std::cmp::Reverse(o.open.len()));
    Compiled {
        first_chars: openers.iter().map(|o| o.open[0]).collect(),
        openers,
        keywords: lang.keywords.iter().map(|k| k.as_bytes()).collect(),
        operators: lang.operators.iter().map(|o| o.as_bytes()).collect(),
        ternary: lang.ternary,
        nested: lang.nested_comments,
        comment_needs_space: lang.comment_needs_space,
    }
}

fn is_space(ch: Option<&u8>) -> bool {
    matches!(ch, Some(b' ' | b'\t' | b'\x0C' | b'\x0B' | b'\r'))
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$'
}

fn is_ident_part(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

fn starts_at(line: &[u8], i: usize, s: &[u8]) -> bool {
    line.get(i..).is_some_and(|rest| rest.starts_with(s))
}

#[derive(PartialEq)]
enum Mode {
    Normal,
    Block,
    String,
}

/// Classifies each line as code, comment or blank with a small state machine.
/// - Tracks line comments, block comments (optionally nested) and strings, so comment markers inside strings are ignored.
/// - Single-line strings left open are closed at the end of the line; multiline strings carry over.
/// - Counts decision keywords and operators found in code, and TODO-style markers found in comments.
/// - Works on bytes: every delimiter, keyword and operator is ASCII, so a multibyte character never matches one.
pub fn count_lines(lines: &[&str], lang: &LanguageDef) -> CountResult {
    let c = &COMPILED[lang.name];
    let mut r = CountResult {
        code: 0,
        comment: 0,
        blank: 0,
        complexity: 0,
        kinds: vec![BLANK; lines.len()],
        markers: Vec::new(),
    };

    let mut mode = Mode::Normal;
    let mut multiline = false;
    let mut open: &[u8] = b"";
    let mut close: &[u8] = b"";
    let mut depth = 0u32;

    for (li, text) in lines.iter().enumerate() {
        if js::trim(text).is_empty() {
            r.kinds[li] = BLANK;
            r.blank += 1;
            if mode == Mode::String && !multiline {
                mode = Mode::Normal;
            }
            continue;
        }
        let line = text.as_bytes();
        let mut has_code = false;
        let mut has_comment = false;
        let mut comment_text = String::new();
        let n = line.len();
        let mut i = 0;

        while i < n {
            if mode == Mode::Block {
                has_comment = true;
                let start = i;
                let mut end = n;
                while i < n {
                    if c.nested && starts_at(line, i, open) {
                        depth += 1;
                        i += open.len();
                    } else if starts_at(line, i, close) {
                        depth -= 1;
                        i += close.len();
                        if depth == 0 {
                            mode = Mode::Normal;
                            end = i - close.len();
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                comment_text.push(' ');
                comment_text.push_str(&text[start..end]);
                continue;
            }

            if mode == Mode::String {
                has_code = true;
                while i < n {
                    if line[i] == b'\\' {
                        i += 2;
                    } else if starts_at(line, i, close) {
                        i += close.len();
                        mode = Mode::Normal;
                        break;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }

            let ch = line[i];
            if is_space(Some(&ch)) {
                i += 1;
                continue;
            }

            if c.first_chars.contains(&ch) {
                let opener = c.openers.iter().find(|o| starts_at(line, i, o.open));
                let skip_comment = opener.is_some_and(|o| o.kind == OpenerKind::Line)
                    && c.comment_needs_space
                    && i > 0
                    && !is_space(line.get(i - 1));
                if let Some(o) = opener.filter(|_| !skip_comment) {
                    if o.kind == OpenerKind::Line {
                        has_comment = true;
                        comment_text.push(' ');
                        comment_text.push_str(&text[i + o.open.len()..]);
                        break;
                    }
                    i += o.open.len();
                    open = o.open;
                    close = o.close;
                    if o.kind == OpenerKind::Block {
                        mode = Mode::Block;
                        depth = 1;
                        has_comment = true;
                    } else {
                        mode = Mode::String;
                        multiline = o.kind == OpenerKind::MultilineString;
                        has_code = true;
                    }
                    continue;
                }
            }

            has_code = true;
            if is_ident_start(ch) {
                let mut j = i + 1;
                while j < n && is_ident_part(line[j]) {
                    j += 1;
                }
                if c.keywords.contains(&line[i..j]) {
                    r.complexity += 1;
                }
                i = j;
                continue;
            }
            if let Some(op) = c.operators.iter().find(|o| starts_at(line, i, o)) {
                r.complexity += 1;
                i += op.len();
                continue;
            }
            if c.ternary
                && ch == b'?'
                && i > 0
                && is_space(line.get(i - 1))
                && is_space(line.get(i + 1))
            {
                r.complexity += 1;
            }
            i += 1;
        }

        if mode == Mode::String && !multiline {
            mode = Mode::Normal;
        }

        if has_code {
            r.kinds[li] = CODE;
            r.code += 1;
        } else {
            r.kinds[li] = COMMENT;
            r.comment += 1;
        }

        if has_comment && let Some((kind, text)) = find_marker(&comment_text) {
            r.markers.push(FoundMarker {
                line: li as u64 + 1,
                kind,
                text,
            });
        }
    }
    r
}

/// Splits text into lines, accepting LF and CRLF, without a phantom line after a final newline.
pub fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for l in &mut lines {
        if let Some(stripped) = l.strip_suffix('\r') {
            *l = stripped;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::by_name;

    fn count(text: &str, language: &str) -> (u64, u64, u64) {
        let r = count_lines(&split_lines(text), by_name(language));
        (r.code, r.comment, r.blank)
    }

    fn run(text: &str, language: &str) -> CountResult {
        count_lines(&split_lines(text), by_name(language))
    }

    #[test]
    fn a_block_comment_spanning_lines_counts_as_comment_lines() {
        assert_eq!(
            count(
                "/*\n * about\n */\nconst x = 1; /* trailing */\n",
                "JavaScript"
            ),
            (1, 3, 0)
        );
    }

    #[test]
    fn comment_markers_inside_strings_are_code() {
        assert_eq!(
            count(
                "const u = \"http://example.com\";\nconst v = \"/* no */\";\n",
                "JavaScript"
            ),
            (2, 0, 0)
        );
    }

    #[test]
    fn a_js_template_literal_can_span_lines() {
        assert_eq!(
            count("const t = `\n// not a comment\n`;\n", "JavaScript"),
            (3, 0, 0)
        );
    }

    #[test]
    fn python_hash_comments_and_docstrings() {
        let text = "# comment\nx = 1  # trailing\n\ndef f():\n    \"\"\"Docstring\n    # still docstring\n    \"\"\"\n    return x\n";
        assert_eq!(count(text, "Python"), (6, 1, 1));
    }

    #[test]
    fn shell_comments_need_whitespace_before_the_hash() {
        assert_eq!(
            count(
                "#!/bin/bash\n# comment\necho $# args\necho \"#not a comment\"\n",
                "Shell"
            ),
            (2, 2, 0)
        );
    }

    #[test]
    fn html_comments() {
        assert_eq!(
            count("<!-- one\ntwo -->\n<p>Hi</p> <!-- note -->\n", "HTML"),
            (1, 2, 0)
        );
    }

    #[test]
    fn nested_rust_block_comments() {
        assert_eq!(
            count(
                "/* outer /* inner */ still comment */\nfn main() {}\n/* a\n/* b */\nc */\n",
                "Rust"
            ),
            (1, 4, 0)
        );
    }

    #[test]
    fn a_line_with_code_and_a_comment_counts_as_code() {
        assert_eq!(count("int x = 1; // set x\n", "C"), (1, 0, 0));
    }

    #[test]
    fn crlf_line_endings() {
        assert_eq!(count("a = 1\r\n\r\n# c\r\n", "Python"), (1, 1, 1));
    }

    #[test]
    fn a_missing_final_newline_still_counts_the_last_line() {
        assert_eq!(split_lines("a = 1\nb = 2"), ["a = 1", "b = 2"]);
        assert_eq!(split_lines("a = 1\n"), ["a = 1"]);
        assert!(split_lines("").is_empty());
        assert_eq!(count("a = 1\nb = 2", "Python"), (2, 0, 0));
    }

    #[test]
    fn a_whitespace_only_line_inside_a_block_comment_is_blank() {
        assert_eq!(count("/*\n   \n*/\n", "C"), (0, 2, 1));
    }

    #[test]
    fn a_backslash_before_a_multibyte_character_in_a_string() {
        assert_eq!(count("s = \"\\é\" # c\nt = 1\n", "Python"), (2, 0, 0));
        assert_eq!(run("s = \"\\é\" # TODO: x\n", "Python").markers.len(), 1);
    }

    #[test]
    fn counts_decision_points_in_javascript() {
        let text = [
            "if (a && b) {",
            "  for (const x of y) { while (z) {} }",
            "} else if (c || d) {",
            "  switch (e) { case 1: break; case 2: break; }",
            "}",
            "try {} catch (err) {}",
            "const v = a ? 1 : 2;",
        ]
        .join("\n");
        assert_eq!(run(&text, "JavaScript").complexity, 10);
    }

    #[test]
    fn ignores_keywords_in_comments_and_strings() {
        assert_eq!(
            run(
                "// if for while && ||\nconst s = \"if && ||\";\n/* case catch */\n",
                "JavaScript"
            )
            .complexity,
            0
        );
    }

    #[test]
    fn ignores_optional_chaining_nullish_operators_and_optional_types() {
        assert_eq!(
            run(
                "const v = a?.b ?? c;\ntype T = { x?: string };\n",
                "TypeScript"
            )
            .complexity,
            0
        );
    }

    #[test]
    fn ignores_identifiers_that_contain_keywords() {
        assert_eq!(
            run("const iffy = format(forEach, whileLoop);\n", "JavaScript").complexity,
            0
        );
    }

    #[test]
    fn counts_decision_points_in_python() {
        assert_eq!(
            run(
                "if a and b:\n    pass\nelif c or d:\n    pass\nfor x in y:\n    pass\n",
                "Python"
            )
            .complexity,
            5
        );
    }

    fn marker(line: u64, kind: MarkerKind, text: &str) -> FoundMarker {
        FoundMarker {
            line,
            kind,
            text: text.into(),
        }
    }

    #[test]
    fn finds_markers_that_start_a_comment_or_are_followed_by_a_colon_or_bracket() {
        let text = [
            "// TODO: fix this",
            "/* HACK */",
            "/**",
            " * XXX: remove",
            " */",
        ]
        .join("\n");
        assert_eq!(
            run(&text, "JavaScript").markers,
            [
                marker(1, MarkerKind::Todo, "TODO: fix this"),
                marker(2, MarkerKind::Hack, "HACK"),
                marker(4, MarkerKind::Xxx, "XXX: remove")
            ]
        );
        assert_eq!(
            run("x = 1 # FIXME(vipul) later\n", "Python").markers,
            [marker(1, MarkerKind::Fixme, "FIXME(vipul) later")]
        );
    }

    #[test]
    fn does_not_report_markers_in_strings_identifiers_or_prose() {
        let text =
            "const s = \"TODO: not here\";\nconst TODO_LIST = 1;\n// moves the TODO step forward\n";
        assert!(run(text, "JavaScript").markers.is_empty());
    }
}
