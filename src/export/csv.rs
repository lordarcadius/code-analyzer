use std::collections::HashMap;
use std::io::{self, BufWriter, Write};

use crate::types::{GitResult, Report};

const HEADER: [&str; 10] = [
    "path",
    "language",
    "kind",
    "code_lines",
    "comment_lines",
    "blank_lines",
    "total_lines",
    "complexity",
    "is_test",
    "commits",
];

/// Quotes a field when RFC 4180 needs it: a comma, a quote or a line break inside.
fn field(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// One row per counted file, CRLF line ends, no BOM; `commits` is empty without git history.
pub fn write(r: &Report, w: &mut dyn Write) -> io::Result<()> {
    let commits: HashMap<&str, u64> = match &r.git {
        GitResult::Ok(g) => g
            .churn
            .iter()
            .map(|c| (c.path.as_str(), c.commits))
            .collect(),
        GitResult::Skipped(_) => HashMap::new(),
    };
    let git = matches!(r.git, GitResult::Ok(_));
    let mut w = BufWriter::new(w);
    write!(w, "{}\r\n", HEADER.join(","))?;
    for f in &r.files {
        let commits = if git {
            commits
                .get(f.path.as_str())
                .copied()
                .unwrap_or(0)
                .to_string()
        } else {
            String::new()
        };
        write!(
            w,
            "{},{},{},{},{},{},{},{},{},{}\r\n",
            field(&f.path),
            field(f.language),
            f.category.label().to_lowercase(),
            f.code,
            f.comment,
            f.blank,
            f.lines,
            f.complexity,
            f.is_test,
            commits
        )?;
    }
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_the_fields_that_need_it() {
        assert_eq!(field("src/a.ts"), "src/a.ts");
        assert_eq!(field("a,b"), "\"a,b\"");
        assert_eq!(field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(field("a\nb"), "\"a\nb\"");
    }
}
