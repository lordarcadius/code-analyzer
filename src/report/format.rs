use crate::js;

/// Escapes text for HTML element content and quoted attribute values.
pub fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Escapes a path and lets it wrap after each slash.
pub fn path_html(path: &str) -> String {
    esc(path).replace('/', "/<wbr>")
}

/// A whole number with en-US thousands separators.
pub fn fmt(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn pct(ratio: f64) -> String {
    if ratio > 0.0 && ratio < 0.001 {
        return "<0.1%".into();
    }
    format!("{}%", js::to_fixed(ratio * 100.0, 1))
}

pub fn ratio(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    if n < 1024 * 1024 {
        return format!("{} KB", js::to_fixed(n as f64 / 1024.0, 1));
    }
    format!("{} MB", js::to_fixed(n as f64 / 1024.0 / 1024.0, 1))
}

pub fn date(seconds: i64) -> String {
    js::iso_date(seconds)
}

/// Axis tick text: in full below 10,000, compact (12K, 3.4M) above.
pub fn compact(n: f64) -> String {
    if n < 10_000.0 {
        return fmt(n.round() as u64);
    }
    if n < 1_000_000.0 {
        return format!("{}K", (n / 1000.0).round());
    }
    let millions = js::to_fixed(n / 1_000_000.0, 1);
    format!("{}M", millions.strip_suffix(".0").unwrap_or(&millions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_paths_and_dates() {
        assert_eq!(
            esc(r#"<a href="x">'&'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(path_html("a/<b>/c"), "a/<wbr>&lt;b&gt;/<wbr>c");
        assert_eq!(
            [fmt(0), fmt(999), fmt(1000), fmt(1234567)],
            ["0", "999", "1,000", "1,234,567"]
        );
        assert_eq!(
            [pct(0.0), pct(0.0005), pct(0.00125), pct(1.0)],
            ["0.0%", "<0.1%", "0.1%", "100.0%"]
        );
        assert_eq!(
            [bytes(1023), bytes(1536), bytes(5 * 1024 * 1024)],
            ["1023 B", "1.5 KB", "5.0 MB"]
        );
        assert_eq!(
            [
                compact(0.5),
                compact(9999.0),
                compact(12_345.0),
                compact(3_000_000.0),
                compact(3_450_000.0)
            ],
            ["1", "9,999", "12K", "3M", "3.5M"]
        );
        assert_eq!(date(1_700_000_000), "2023-11-14");
    }
}
