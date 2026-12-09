//! JavaScript number, string, date and sort behaviour, reproduced exactly: the report and `--json` formats are defined by it.

use std::cmp::Ordering;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};
use serde::Serialize;
use serde_json::ser::{Formatter, PrettyFormatter};

/// The characters JavaScript's `trim()` and regex `\s` treat as white space, for use inside a regex class.
pub const SPACE_CHARS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// What JavaScript's regex `.` matches without the `s` flag.
pub const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `String.prototype.localeCompare` with the default locale: the ICU root collation.
pub fn locale_cmp(a: &str, b: &str) -> Ordering {
    static COLLATOR: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| {
        Collator::try_new(Default::default(), CollatorOptions::default())
            .expect("the root collation is compiled in")
    });
    COLLATOR.compare(a, b)
}

/// The order of `Array.prototype.sort()` without a comparator, and of `<` on strings: UTF-16 code units.
pub fn utf16_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `Number.prototype.toFixed`: an exact tie rounds up, where Rust's formatting rounds to even.
pub fn to_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.abs() >= 1e21 {
        return number(x);
    }
    if x < 0.0 {
        return format!("-{}", to_fixed(-x, digits));
    }
    let exact = format!("{:.*}", digits + 30, x);
    let (int_part, frac) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut kept: Vec<u8> = int_part.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes().get(digits).is_some_and(|&d| d >= b'5') {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let int_len = kept.len() - digits;
    let text = String::from_utf8(kept).unwrap_or_default();
    if digits == 0 {
        text
    } else {
        format!("{}.{}", &text[..int_len], &text[int_len..])
    }
}

/// `Number.prototype.toString()`: the shortest digits that round-trip, in exponent form below 1e-6 and from 1e21.
pub fn number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x < 0.0 {
        return format!("-{}", number(-x));
    }
    let sci = format!("{x:e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp + 1;
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e >= 0 { '+' } else { '-' };
        let (first, rest) = digits.split_at(1);
        if rest.is_empty() {
            format!("{first}e{sign}{}", e.abs())
        } else {
            format!("{first}.{rest}e{sign}{}", e.abs())
        }
    }
}

/// Pretty JSON as `JSON.stringify` writes floats: `1` for a whole number, `null` for NaN and infinity.
struct JsFormatter(PrettyFormatter<'static>);

impl Formatter for JsFormatter {
    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, v: f64) -> io::Result<()> {
        w.write_all(
            if v.is_finite() {
                number(v)
            } else {
                "null".into()
            }
            .as_bytes(),
        )
    }
    fn begin_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object_value(w)
    }
    fn end_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object_value(w)
    }
}

/// `JSON.stringify(value, null, 2)`, written as it is made.
pub fn write_pretty<W: io::Write, T: Serialize>(w: W, value: &T) -> io::Result<()> {
    let mut ser =
        serde_json::Serializer::with_formatter(w, JsFormatter(PrettyFormatter::with_indent(b"  ")));
    value.serialize(&mut ser).map_err(io::Error::from)
}

/// `JSON.stringify(value, null, 2)`.
#[cfg(test)]
pub fn stringify_pretty<T: Serialize>(value: &T) -> String {
    let mut out = Vec::new();
    write_pretty(&mut out, value).expect("the report serialises to JSON");
    String::from_utf8(out).expect("serde_json writes UTF-8")
}

/// UTF-8 text as `TextDecoder` reads it: a leading BOM dropped, invalid bytes replaced.
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// Truncates to `max` UTF-16 code units, as `String.prototype.slice(0, max)` does.
pub fn slice_utf16(s: &str, max: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &s[..i];
        }
    }
    s
}

/// Node's POSIX `path.basename`.
pub fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or("")
}

/// Node's POSIX `path.extname`: `.bashrc` has no extension, `foo.` has `.`.
pub fn extname(path: &str) -> &str {
    let bytes = path.as_bytes();
    let mut start_dot: Option<usize> = None;
    let mut start_part = 0;
    let mut end: Option<usize> = None;
    let mut matched_slash = true;
    let mut pre_dot_state = 0;
    for i in (0..bytes.len()).rev() {
        let code = bytes[i];
        if code == b'/' {
            if !matched_slash {
                start_part = i + 1;
                break;
            }
            continue;
        }
        if end.is_none() {
            matched_slash = false;
            end = Some(i + 1);
        }
        if code == b'.' {
            if start_dot.is_none() {
                start_dot = Some(i);
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot.is_some() {
            pre_dot_state = -1;
        }
    }
    match (start_dot, end) {
        (Some(dot), Some(end))
            if pre_dot_state != 0
                && !(pre_dot_state == 1 && dot == end - 1 && dot == start_part + 1) =>
        {
            &path[dot..end]
        }
        _ => "",
    }
}

/// Node's `path.resolve`: absolute, with `.` and `..` resolved without following symlinks.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    let abs = std::path::absolute(path)?;
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}

/// Node's `pathToFileURL(path).href` for an absolute POSIX path.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for &b in path.to_string_lossy().as_bytes() {
        let keep = b.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@[]|^".contains(&b);
        if keep {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// Names the call and the path in an error, as Bun's file errors do: `<error>, open '<path>'`.
pub fn path_error(err: io::Error, call: &str, path: &Path) -> io::Error {
    io::Error::new(err.kind(), format!("{err}, {call} '{}'", path.display()))
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Year, month and day of a day count since 1970-01-01, by Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `new Date(ms).toISOString()`.
pub fn iso_string(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}

/// The UTC year and month (`YYYY-MM`) of a time in seconds.
pub fn iso_month(seconds: i64) -> String {
    let (y, m, _) = civil_from_days(seconds.div_euclid(86_400));
    format!("{y:04}-{m:02}")
}

/// The UTC date (`YYYY-MM-DD`) of a time in seconds.
pub fn iso_date(seconds: i64) -> String {
    let (y, m, d) = civil_from_days(seconds.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fixed_rounds_exact_ties_up() {
        assert_eq!(to_fixed(0.25, 1), "0.3");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(2.5, 0), "3");
        assert_eq!(to_fixed(0.35, 1), "0.3");
        assert_eq!(to_fixed(99.95, 1), "100.0");
        assert_eq!(to_fixed(9.96, 1), "10.0");
        assert_eq!(to_fixed(0.0, 1), "0.0");
        assert_eq!(to_fixed(12.345678, 2), "12.35");
        assert_eq!(to_fixed(1e21, 1), "1e+21");
    }

    #[test]
    fn number_follows_ecmascript_to_string() {
        assert_eq!(number(1.0), "1");
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(number(2.5e-6), "0.0000025");
        assert_eq!(number(1e-6), "0.000001");
        assert_eq!(number(5e-7), "5e-7");
        assert_eq!(number(1.5e-7), "1.5e-7");
        assert_eq!(number(123.456), "123.456");
        assert_eq!(number(1e20), "100000000000000000000");
        assert_eq!(number(1e21), "1e+21");
        assert_eq!(number(-1.0), "-1");
        assert_eq!(number(-0.0), "0");
    }

    #[test]
    fn stringify_matches_json_stringify() {
        let v = serde_json::json!({ "a": 1, "b": [], "c": {}, "d": [1.0f64, 0.25f64, "x\u{1f}\"\\"], "e": null });
        assert_eq!(
            stringify_pretty(&v),
            "{\n  \"a\": 1,\n  \"b\": [],\n  \"c\": {},\n  \"d\": [\n    1,\n    0.25,\n    \"x\\u001f\\\"\\\\\"\n  ],\n  \"e\": null\n}"
        );
    }

    #[test]
    fn locale_cmp_uses_the_root_collation() {
        assert_eq!(locale_cmp("_", "/"), Ordering::Less);
        assert_eq!(locale_cmp("src_x", "src/a"), Ordering::Less);
        assert_eq!(locale_cmp("a", "B"), Ordering::Less);
        assert_eq!(locale_cmp("a", "A"), Ordering::Less);
        assert_eq!(locale_cmp("café", "cafe"), Ordering::Greater);
        assert_eq!(locale_cmp("café", "cafg"), Ordering::Less);
        assert_eq!(locale_cmp("x", "x"), Ordering::Equal);
    }

    #[test]
    fn utf16_cmp_orders_by_code_unit() {
        assert_eq!(utf16_cmp("B", "a"), Ordering::Less);
        assert_eq!(utf16_cmp("\u{FF5E}", "\u{1F600}"), Ordering::Greater);
    }

    #[test]
    fn trim_and_decode_follow_javascript() {
        assert_eq!(trim("\u{FEFF} a\u{A0}"), "a");
        assert_eq!(trim("\u{85}a"), "\u{85}a");
        assert_eq!(decode_text(b"\xEF\xBB\xBFhi"), "hi");
        assert_eq!(decode_text(b"a\xFFb"), "a\u{FFFD}b");
        assert_eq!(slice_utf16("ab\u{1F600}c", 3), "ab");
        assert_eq!(slice_utf16("abc", 3), "abc");
    }

    #[test]
    fn extname_matches_node() {
        for (path, ext) in [
            ("a.ts", ".ts"),
            ("dir/a.b.c", ".c"),
            (".bashrc", ""),
            ("foo.", "."),
            ("...", "."),
            ("..", ""),
            (".a.b", ".b"),
            ("noext", ""),
            ("dir.d/file", ""),
            ("a/.hidden", ""),
        ] {
            assert_eq!(extname(path), ext, "{path}");
        }
    }

    #[test]
    fn basename_matches_node() {
        assert_eq!(basename("/usr/bin/env"), "env");
        assert_eq!(basename("dir/"), "dir");
        assert_eq!(basename("/"), "");
        assert_eq!(basename("plain"), "plain");
    }

    #[test]
    fn resolve_is_lexical() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(resolve(Path::new("a/../b/./c")).unwrap(), cwd.join("b/c"));
        assert_eq!(resolve(Path::new("")).unwrap(), cwd);
        #[cfg(unix)]
        assert_eq!(
            resolve(Path::new("/x/../../y/")).unwrap(),
            PathBuf::from("/y")
        );
    }

    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn file_url_percent_encodes() {
        assert_eq!(
            file_url(Path::new("/tmp/my report#1?.html")),
            "file:///tmp/my%20report%231%3F.html"
        );
        assert_eq!(
            file_url(Path::new("/tmp/café/100%.html")),
            "file:///tmp/caf%C3%A9/100%25.html"
        );
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso_string(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_string(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
        assert_eq!(iso_date(1_709_164_800), "2024-02-29");
        assert_eq!(iso_month(1_704_067_199), "2023-12");
        assert_eq!(iso_month(1_704_067_200), "2024-01");
    }
}
