use super::summary::{Block, Kind, Summary, summarise};
use crate::report::format::fmt;
use crate::types::Report;

/// Escapes the characters that would start Markdown formatting inside running text.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A code span that holds any text, backticks included.
fn code(text: &str) -> String {
    let mut fence = String::from("`");
    while text.contains(fence.as_str()) {
        fence.push('`');
    }
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}").replace('|', "\\|")
}

fn cell(value: &str, kind: Kind) -> String {
    match kind {
        _ if value.is_empty() => String::new(),
        Kind::Path => code(value),
        Kind::Text | Kind::Number => esc(value),
    }
}

/// A short Markdown summary, sized for an AI agent's context: capped tables that point to the full JSON.
pub fn render(r: &Report) -> String {
    let Summary {
        title,
        facts,
        blocks,
    } = summarise(r);
    let mut out = format!("# {}\n\n", esc(&title));
    let mut facts = facts.into_iter();
    if let Some(root) = facts.next() {
        out.push_str(&code(&root));
    }
    for fact in facts {
        out.push_str(" · ");
        out.push_str(&esc(&fact));
    }
    out.push_str("\n\n");

    for block in blocks {
        match block {
            Block::Heading(h) => out.push_str(&format!("## {}\n\n", esc(&h))),
            Block::Text(t) => out.push_str(&format!("{}\n\n", esc(&t))),
            Block::Items(items) => {
                for item in items {
                    out.push_str("- ");
                    if !item.label.is_empty() {
                        out.push_str(&format!("**{}:** ", item.label));
                    }
                    out.push_str(&esc(&item.text));
                    out.push('\n');
                    for path in &item.paths {
                        out.push_str(&format!("  - {}\n", code(path)));
                    }
                }
                out.push('\n');
            }
            Block::Table(t) => {
                let titles: Vec<String> = t.columns.iter().map(|(name, _)| esc(name)).collect();
                let rule: Vec<&str> = t
                    .columns
                    .iter()
                    .map(|(_, kind)| if *kind == Kind::Number { "--:" } else { "---" })
                    .collect();
                out.push_str(&format!(
                    "| {} |\n|{}|\n",
                    titles.join(" | "),
                    rule.join("|")
                ));
                for row in &t.rows {
                    let cells: Vec<String> = row
                        .iter()
                        .zip(&t.columns)
                        .map(|(value, (_, kind))| cell(value, *kind))
                        .collect();
                    out.push_str(&format!("| {} |\n", cells.join(" | ")));
                }
                if t.total > t.rows.len() {
                    out.push_str(&format!(
                        "\nShowing {} of {}. Full data: `--format json`.\n",
                        fmt(t.rows.len() as u64),
                        fmt(t.total as u64)
                    ));
                }
                out.push('\n');
            }
        }
    }
    out.push_str("Full data: `--format json`. Every file as a table: `--format csv`.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_text_and_fences_code_that_holds_backticks() {
        assert_eq!(esc("*.test.* | a_b"), "\\*.test.\\* \\| a\\_b");
        assert_eq!(code("src/a_b.ts"), "`src/a_b.ts`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`a"), "`` `a ``");
        assert_eq!(code("a|b"), "`a\\|b`");
    }
}
