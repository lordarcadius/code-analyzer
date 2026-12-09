mod charts;
pub mod format;
mod icons;

use indexmap::IndexMap;

use self::charts::{
    Bin, LegendItem, Part, RankedRow, SLOT_COUNT, colour_class, columns, legend, mix_bar,
    ranked_bars, share_bar,
};
use self::format::{bytes, date, esc, fmt, path_html, pct, ratio};
use self::icons::{icon, sprite};
use crate::js;
use crate::types::{
    Category, Contributor, DirNode, DuplicateLocation, ExcludeReason, ExcludedDir, GitResult,
    GitStats, LanguageStats, MarkerKind, MonthCount, Report, Severity, TestRow,
};

const STYLES: &str = include_str!("styles.css");
pub const CLIENT_SCRIPT: &str = include_str!("client.js");

const MAX_FILE_ROWS: usize = 500;
const MAX_MARKER_ROWS: usize = 300;
const MAX_DEPENDENCY_ROWS: usize = 500;
const MAX_LIST_ROWS: usize = 200;
const MAX_TREE_ROWS: usize = 800;
const MAX_TREE_CHILDREN: usize = 25;
const MAX_DUPLICATE_ROWS: usize = 20;
const DUPLICATE_PATHS_SHOWN: usize = 3;
const TOP_ROWS: usize = 10;
const SHORT_HISTORY_MONTHS: usize = 18;

const LINES_CAPTION: &str = "<b>Code lines</b> have code on them, even with a comment after it. <b>Total lines</b> also count comment-only and blank lines.";
const FULL_FILES: &str = "For every file, use --format xlsx, csv or json.";
const FULL_LIST: &str = "For the full list, use --format xlsx or json.";

/// Each section's id (also its icon), nav label, heading and hue, in page order.
const SECTIONS: [(&str, &str, &str, &str); 11] = [
    ("overview", "Overview", "Overview", "blue"),
    ("languages", "Languages", "Languages", "cyan"),
    ("folders", "Folders", "Folders", "teal"),
    ("files", "Files", "Files", "slate"),
    ("complexity", "Complexity", "Complexity", "orange"),
    ("tests", "Tests", "Tests", "emerald"),
    ("duplication", "Duplication", "Duplication", "rose"),
    ("todos", "TODOs", "TODO and FIXME notes", "amber"),
    ("dependencies", "Dependencies", "Dependencies", "lime"),
    ("git", "Git", "Git history", "blue"),
    ("skipped", "Skipped", "Skipped", "slate"),
];

fn section_info(id: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    *SECTIONS
        .iter()
        .find(|s| s.0 == id)
        .expect("every section is listed in SECTIONS")
}

/// An icon on a soft tile of its hue; `small` for nav items and stat tiles.
fn itile(icon_id: &str, hue: &str, small: bool) -> String {
    format!(
        r#"<span class="itile{} hue-{hue}">{}</span>"#,
        if small { " sm" } else { "" },
        icon(icon_id)
    )
}

type CellFn<'a, T> = Box<dyn Fn(&T) -> String + 'a>;
type SortFn<'a, T> = Box<dyn Fn(&T) -> f64 + 'a>;

struct Column<'a, T> {
    label: &'static str,
    num: bool,
    cls: &'static str,
    /// Hidden on phones.
    opt: bool,
    /// Cell markup; text columns escape their text when added.
    html: CellFn<'a, T>,
    /// Sort value for numeric columns.
    sort: Option<SortFn<'a, T>>,
}

/// A table built column by column; taking the rows first lets each column's closure know the row type.
struct Table<'a, T> {
    rows: &'a [T],
    cols: Vec<Column<'a, T>>,
    id: Option<&'static str>,
    sortable: bool,
    wide: bool,
    row_attrs: Option<CellFn<'a, T>>,
}

impl<'a, T> Table<'a, T> {
    fn new(rows: &'a [T]) -> Self {
        Table {
            rows,
            cols: Vec::new(),
            id: None,
            sortable: false,
            wide: false,
            row_attrs: None,
        }
    }

    fn column(
        mut self,
        label: &'static str,
        num: bool,
        cls: &'static str,
        html: CellFn<'a, T>,
        sort: Option<SortFn<'a, T>>,
    ) -> Self {
        self.cols.push(Column {
            label,
            num,
            cls,
            opt: false,
            html,
            sort,
        });
        self
    }

    /// Hides the last column added on phones.
    fn opt(mut self) -> Self {
        if let Some(col) = self.cols.last_mut() {
            col.opt = true;
        }
        self
    }

    fn num(self, label: &'static str, get: impl Fn(&T) -> u64 + Copy + 'a) -> Self {
        self.column(
            label,
            true,
            "",
            Box::new(move |r| fmt(get(r))),
            Some(Box::new(move |r| get(r) as f64)),
        )
    }

    /// A numeric column whose text is not the plain sort value.
    fn num_text(
        self,
        label: &'static str,
        sort: impl Fn(&T) -> f64 + 'a,
        text: impl Fn(&T) -> String + 'a,
    ) -> Self {
        self.column(
            label,
            true,
            "",
            Box::new(move |r| esc(&text(r))),
            Some(Box::new(sort)),
        )
    }

    fn text(
        self,
        label: &'static str,
        text: impl Fn(&T) -> String + 'a,
        cls: &'static str,
    ) -> Self {
        self.column(label, false, cls, Box::new(move |r| esc(&text(r))), None)
    }

    fn html(
        self,
        label: &'static str,
        html: impl Fn(&T) -> String + 'a,
        cls: &'static str,
    ) -> Self {
        self.column(label, false, cls, Box::new(html), None)
    }

    fn path(self, label: &'static str, get: impl Fn(&T) -> String + 'a) -> Self {
        self.html(label, move |r| path_html(&get(r)), "path code")
    }

    fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// The id the client script filters the table by.
    fn id(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }

    fn row_attrs(mut self, attrs: impl Fn(&T) -> String + 'a) -> Self {
        self.row_attrs = Some(Box::new(attrs));
        self
    }

    fn render(&self) -> String {
        let head: String = self
            .cols
            .iter()
            .map(|c| {
                let classes = join_classes(&[
                    if c.num { "num" } else { "" },
                    if c.opt { "opt" } else { "" },
                ]);
                let attrs = if classes.is_empty() {
                    String::new()
                } else {
                    format!(r#" class="{classes}""#)
                };
                let label = if self.sortable {
                    format!(r#"<button type="button">{}</button>"#, esc(c.label))
                } else {
                    esc(c.label)
                };
                format!(r#"<th scope="col"{attrs}>{label}</th>"#)
            })
            .collect();
        let mut body = String::new();
        for r in self.rows {
            body.push_str("<tr");
            if let Some(row_attrs) = &self.row_attrs {
                body.push_str(&row_attrs(r));
            }
            body.push('>');
            for c in &self.cols {
                let classes = join_classes(&[
                    if c.num { "num" } else { "" },
                    c.cls,
                    if c.opt { "opt" } else { "" },
                ]);
                body.push_str("<td");
                if !classes.is_empty() {
                    body.push_str(&format!(r#" class="{classes}""#));
                }
                if let Some(sort) = &c.sort {
                    body.push_str(&format!(r#" data-v="{}""#, js::number(sort(r))));
                }
                body.push('>');
                body.push_str(&(c.html)(r));
                body.push_str("</td>");
            }
            body.push_str("</tr>");
        }
        let classes = join_classes(&[
            if self.sortable { "sortable" } else { "" },
            if self.wide { "wide" } else { "" },
        ]);
        let id = self
            .id
            .map(|id| format!(r#" id="{id}""#))
            .unwrap_or_default();
        let class = if classes.is_empty() {
            String::new()
        } else {
            format!(r#" class="{classes}""#)
        };
        format!("<table{id}{class}><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>")
    }
}

fn join_classes(classes: &[&str]) -> String {
    classes
        .iter()
        .filter(|c| !c.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

fn scroll(html: &str) -> String {
    format!(r#"<div class="scroll">{html}</div>"#)
}

/// For short tables: scrolls sideways on narrow screens but never cuts rows off.
fn scroll_x(html: &str) -> String {
    format!(r#"<div class="scroll-x">{html}</div>"#)
}

/// A page section: its icon tile and heading on the page ground, one plain line on what it shows, then its cards.
fn section(id: &str, sub_html: &str, body: &str) -> String {
    let (_, _, heading, hue) = section_info(id);
    let sub = if sub_html.is_empty() {
        String::new()
    } else {
        format!("<p>{sub_html}</p>")
    };
    format!(
        r#"<section id="{id}" aria-labelledby="{id}-h"><div class="section-head">{}<div><h2 id="{id}-h">{}</h2>{sub}</div></div><div class="stack">{body}</div></section>"#,
        itile(id, hue, false),
        esc(heading)
    )
}

fn card(title: &str, body: &str, meta_html: &str) -> String {
    let head = if title.is_empty() && meta_html.is_empty() {
        String::new()
    } else {
        let title = if title.is_empty() {
            String::new()
        } else {
            format!("<h3>{}</h3>", esc(title))
        };
        let meta = if meta_html.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="meta">{meta_html}</div>"#)
        };
        format!(r#"<div class="card-head">{title}{meta}</div>"#)
    };
    format!(r#"<div class="card">{head}{body}</div>"#)
}

/// A stat tile: `look` is the icon and hue of what it counts.
fn tile(look: (&str, &str), label: &str, value: &str, note: &str) -> String {
    let note = if note.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="note">{}</div>"#, esc(note))
    };
    format!(
        r#"<div class="tile"><div class="label">{}<span>{}</span></div><div class="value" title="{value}">{value}</div>{note}</div>"#,
        itile(look.0, look.1, true),
        esc(label),
        value = esc(value)
    )
}

fn pill(text: &str, kind: &str) -> String {
    let kind = if kind.is_empty() {
        String::new()
    } else {
        format!(" {kind}")
    };
    format!(r#"<span class="pill{kind}">{}</span>"#, esc(text))
}

fn cap_note(shown: usize, total: usize, place: &str) -> String {
    if total > shown {
        format!(
            r#"<p class="caption">Showing {} of {}. {}</p>"#,
            fmt(shown as u64),
            fmt(total as u64),
            esc(place)
        )
    } else {
        String::new()
    }
}

fn empty(text: &str) -> String {
    format!(r#"<p class="empty">{}</p>"#, esc(text))
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", fmt(n), if n == 1 { one } else { many })
}

/// The first few locations, then "and N more", so one long list cannot stretch its row.
fn some_locations(htmls: Vec<String>) -> String {
    let shown = htmls
        .iter()
        .take(DUPLICATE_PATHS_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join("<br>");
    match htmls.len().checked_sub(DUPLICATE_PATHS_SHOWN) {
        Some(rest) if rest > 0 => format!(
            r#"{shown}<br><span class="more">and {} more</span>"#,
            fmt(rest as u64)
        ),
        _ => shown,
    }
}

fn filter_box(table_id: &str, placeholder: &str, extra: &str) -> String {
    format!(
        r#"<div class="filters" data-filter-for="{table_id}"><input type="search" placeholder="{p}" aria-label="{p}">{extra}</div>"#,
        p = esc(placeholder)
    )
}

fn unrecognised_files(r: &Report) -> u64 {
    r.skipped.unrecognised.iter().map(|u| u.files).sum()
}

fn asset_files(r: &Report) -> u64 {
    r.skipped.assets.iter().map(|u| u.files).sum()
}

fn skipped_files(r: &Report) -> u64 {
    let s = &r.skipped;
    (s.binary.len() + s.too_large.len() + s.generated.len()) as u64
        + unrecognised_files(r)
        + asset_files(r)
}

fn header(r: &Report) -> String {
    let m = &r.meta;
    let mut facts = vec![format!(
        r#"<span class="code">{}</span>"#,
        path_html(&m.root)
    )];
    if let GitResult::Ok(stats) = &r.git
        && let Some(branch) = stats.branch.as_deref().filter(|b| !b.is_empty())
    {
        facts.push(format!("Branch {}", esc(branch)));
    }
    let when = m
        .generated_at
        .get(..16)
        .unwrap_or(&m.generated_at)
        .replacen('T', " ", 1);
    facts.push(format!("{} UTC", esc(&when)));
    facts.push(format!("{} {}", esc(m.tool), esc(m.version)));
    format!(
        r#"<header class="page-head"><h1>{}</h1><p class="subtitle">{}</p></header>"#,
        esc(&m.name),
        facts.join(r#"<span class="sep" aria-hidden="true">·</span>"#)
    )
}

/// The section list: a sidebar from 1024px, a sheet the top bar's menu button opens below it.
fn sidebar(r: &Report) -> String {
    let links: String = SECTIONS
        .iter()
        .map(|(id, label, _, hue)| {
            format!(
                r##"<li><a href="#{id}">{}{}</a></li>"##,
                itile(id, hue, true),
                esc(label)
            )
        })
        .collect();
    let name = esc(&r.meta.name);
    format!(
        r#"<aside class="side" id="side"><div class="brand"><span class="itile brand-logo">{logo}</span><div class="brand-text"><span class="brand-name" title="{name}">{name}</span><span class="brand-tag">Code report</span></div><button type="button" class="iconbtn" id="menu-close" aria-label="Close sections">{close}</button></div><nav aria-label="Sections"><ul>{links}</ul></nav></aside>"#,
        logo = icon("languages"),
        close = icon("close"),
    )
}

fn topbar(r: &Report) -> String {
    format!(
        r#"<header class="topbar"><button type="button" class="iconbtn" id="menu" aria-label="Open sections" aria-controls="side" aria-expanded="false">{}</button><span class="name">{}</span><span class="sep" aria-hidden="true">/</span><span class="where" id="where">Overview</span></header>"#,
        icon("menu"),
        esc(&r.meta.name)
    )
}

/// The insights, warnings first, each with its reason and a link to the section that shows it.
fn look_first(r: &Report) -> String {
    let body = if r.insights.is_empty() {
        format!(
            r#"<p class="empty">{} Nothing stands out in file size, tests, repeated code, complexity, notes, manifests or history.</p>"#,
            pill("Fine", "ok")
        )
    } else {
        let items: String = r
            .insights
            .iter()
            .map(|i| {
                let (word, kind) = match i.severity {
                    Severity::Warn => ("Warning", "warn"),
                    Severity::Info => ("Note", "data"),
                };
                let paths = if i.paths.is_empty() {
                    String::new()
                } else {
                    let items: String = i
                        .paths
                        .iter()
                        .map(|p| format!("<li>{}</li>", path_html(p)))
                        .collect();
                    format!(r#"<ul class="paths code">{items}</ul>"#)
                };
                let (id, label, _, _) = section_info(i.section);
                format!(
                    r##"<li class="insight">{}<div><h4>{}</h4><p>{}</p>{paths}<a class="go" href="#{id}">Open {}{}</a></div></li>"##,
                    pill(word, kind),
                    esc(&i.title),
                    esc(&i.detail),
                    esc(label),
                    icon("arrow"),
                )
            })
            .collect();
        format!(r#"<ul class="insights">{items}</ul>"#)
    };
    let count = if r.insights.is_empty() {
        String::new()
    } else {
        plural(r.insights.len() as u64, "finding", "findings")
    };
    format!(
        r#"<div class="card"><div class="card-head"><h3>{}What to look at first</h3><div class="meta">{count}</div></div>{body}</div>"#,
        itile("first", "amber", false)
    )
}

fn overview(r: &Report) -> String {
    let t = &r.totals;
    let skipped = skipped_files(r);
    let largest = r.languages.iter().find(|l| l.category.is_source());
    let tests = &r.tests;
    let d = &r.duplication;
    let tiles = [
        tile(
            ("lines", "blue"),
            "Code lines",
            &fmt(t.code),
            &format!("of {} lines", fmt(t.lines)),
        ),
        tile(
            ("files", "slate"),
            "Files",
            &fmt(t.files),
            &if skipped > 0 {
                format!("{} more skipped", fmt(skipped))
            } else {
                "none skipped".into()
            },
        ),
        tile(
            ("languages", "cyan"),
            "Languages",
            &fmt(r.languages.len() as u64),
            &largest
                .map(|l| format!("Largest: {}", l.name))
                .unwrap_or_default(),
        ),
        tile(
            ("tests", "emerald"),
            "Test code",
            &pct(ratio(tests.test_code, tests.test_code + tests.other_code)),
            &plural(tests.test_files, "test file", "test files"),
        ),
        if d.searched {
            tile(
                ("duplication", "rose"),
                "Repeated code",
                &pct(ratio(d.duplicated_lines, d.analysed_lines)),
                &format!("{} lines", fmt(d.duplicated_lines)),
            )
        } else {
            tile(
                ("duplication", "rose"),
                "Repeated code",
                "Off",
                d.reason.as_deref().unwrap_or_default(),
            )
        },
        match &r.git {
            GitResult::Ok(g) => tile(
                ("git", "blue"),
                "Commits",
                &fmt(g.total_commits),
                &plural(
                    by_name(&g.contributors).len() as u64,
                    "contributor",
                    "contributors",
                ),
            ),
            GitResult::Skipped(_) => tile(
                ("todos", "amber"),
                "TODO and FIXME",
                &fmt(r.markers.items.len() as u64),
                "notes in comments",
            ),
        },
    ];

    let share = |n: u64| pct(ratio(n, t.lines));
    let parts: Vec<Part> = [
        Part {
            label: "Code",
            value: t.code,
            cls: "lcode",
            tip: format!("Code: {} lines ({})", fmt(t.code), share(t.code)),
        },
        Part {
            label: "Comments",
            value: t.comment,
            cls: "lcomment",
            tip: format!("Comments: {} lines ({})", fmt(t.comment), share(t.comment)),
        },
        Part {
            label: "Blank",
            value: t.blank,
            cls: "lblank",
            tip: format!("Blank: {} lines ({})", fmt(t.blank), share(t.blank)),
        },
    ]
    .into_iter()
    .filter(|p| p.value > 0)
    .collect();
    let lines = if t.lines == 0 {
        empty("No lines were counted.")
    } else {
        let items: Vec<LegendItem> = parts
            .iter()
            .map(|p| LegendItem {
                label: p.label,
                cls: p.cls,
                value: Some(fmt(p.value)),
            })
            .collect();
        let commented = ratio(t.comment, t.code + t.comment);
        format!(
            r#"{}{}<p class="caption">Code lines have code on them, even with a comment after it. Comment lines hold only comments, and blank lines are empty or only spaces. Together they make up all {} lines. {} of the lines with code or comments are comments.</p>"#,
            share_bar(&parts, "Lines split into code, comments and blank lines"),
            legend(&items),
            fmt(t.lines),
            pct(commented)
        )
    };

    format!(
        r#"<section id="overview" aria-labelledby="overview-h"><h2 id="overview-h" class="sr-only">Overview</h2><div class="stack"><div class="tiles six">{}</div>{}{}</div></section>"#,
        tiles.concat(),
        look_first(r),
        card("Lines", &lines, &format!("{} lines", fmt(t.lines)))
    )
}

fn languages(r: &Report, slot_names: &[&str]) -> String {
    let source: Vec<&LanguageStats> = r
        .languages
        .iter()
        .filter(|l| l.category.is_source())
        .collect();
    let rest = source.get(SLOT_COUNT..).unwrap_or_default();
    let rest_code: u64 = rest.iter().map(|l| l.code).sum();
    let mut parts: Vec<Part> = source
        .iter()
        .take(SLOT_COUNT)
        .map(|l| Part {
            label: l.name,
            value: l.code,
            cls: colour_class(slot_names, l.name),
            tip: format!(
                "{}: {} code lines ({})",
                l.name,
                fmt(l.code),
                pct(l.share.unwrap_or(0.0))
            ),
        })
        .collect();
    if rest_code > 0 {
        parts.push(Part {
            label: "Other",
            value: rest_code,
            cls: "cother",
            tip: format!(
                "Other ({}): {} code lines ({})",
                plural(rest.len() as u64, "language", "languages"),
                fmt(rest_code),
                pct(ratio(rest_code, r.source_code))
            ),
        });
    }

    let share = if source.is_empty() {
        empty("No programming or markup files were found.")
    } else {
        let items: Vec<LegendItem> = parts
            .iter()
            .map(|p| LegendItem {
                label: p.label,
                cls: p.cls,
                value: Some(pct(ratio(p.value, r.source_code))),
            })
            .collect();
        share_bar(&parts, "Share of source code lines by language") + &legend(&items)
    };

    let lang_table = Table::new(&r.languages)
        .html(
            "Language",
            |l| {
                format!(
                    r#"<span class="dot {}"></span>{}"#,
                    if l.category.is_source() {
                        colour_class(slot_names, l.name)
                    } else {
                        ""
                    },
                    esc(l.name)
                )
            },
            "nowrap",
        )
        .text("Kind", |l| l.category.label().into(), "dim")
        .opt()
        .num("Files", |l| l.files)
        .opt()
        .num("Code lines", |l| l.code)
        .num("Total lines", |l| l.lines)
        .opt()
        .num_text(
            "Share",
            |l| l.share.unwrap_or(-1.0),
            |l| l.share.map_or("-".into(), pct),
        )
        .sortable()
        .wide()
        .render();

    section(
        "languages",
        "What the code is written in. The share counts code lines in programming and markup languages only, so data, config and docs files do not hide the code.",
        &card(
            "Share of source code",
            &format!(
                r#"{share}<div class="gap"></div>{}<p class="caption">{LINES_CAPTION} <b>Share</b> is the part of all source code lines; data and docs files show a dash.</p>"#,
                scroll(&lang_table)
            ),
            &plural(r.languages.len() as u64, "language", "languages"),
        ),
    )
}

fn mix_parts(node: &DirNode, slot_names: &[&'static str]) -> Vec<Part> {
    let mut parts = Vec::new();
    for &name in slot_names {
        let v = node.languages.get(name).copied().unwrap_or(0);
        if v > 0 {
            parts.push(Part {
                label: name,
                value: v,
                cls: colour_class(slot_names, name),
                tip: format!(
                    "{name}: {} code lines ({})",
                    fmt(v),
                    pct(ratio(v, node.code))
                ),
            });
        }
    }
    let other: u64 = node
        .languages
        .iter()
        .filter(|(name, _)| !slot_names.contains(name))
        .map(|(_, v)| v)
        .sum();
    if other > 0 {
        parts.push(Part {
            label: "Other",
            value: other,
            cls: "cother",
            tip: format!(
                "Other: {} code lines ({})",
                fmt(other),
                pct(ratio(other, node.code))
            ),
        });
    }
    parts
}

struct Tree<'a> {
    slot_names: &'a [&'static str],
    rows: Vec<String>,
    truncated: bool,
    uses_other: bool,
}

impl Tree<'_> {
    fn row(depth: usize, name_html: &str, files: u64, code: u64, mix: &str) -> String {
        format!(
            r#"<tr data-depth="{depth}"{}><td class="name" style="padding-left:{}px">{name_html}</td><td class="num opt">{}</td><td class="num">{}</td><td class="opt">{mix}</td></tr>"#,
            if depth > 1 { " hidden" } else { "" },
            depth * 16,
            fmt(files),
            fmt(code)
        )
    }

    fn visit(&mut self, node: &DirNode, depth: usize) {
        if self.rows.len() >= MAX_TREE_ROWS {
            self.truncated = true;
            return;
        }
        let toggle = if node.children.is_empty() {
            r#"<span class="spacer"></span>"#.to_string()
        } else {
            format!(
                r#"<button type="button" class="toggle" aria-expanded="{}" aria-label="Show or hide {}"></button>"#,
                depth == 0,
                esc(&node.name)
            )
        };
        let parts = mix_parts(node, self.slot_names);
        if parts.iter().any(|p| p.cls == "cother") {
            self.uses_other = true;
        }
        let slash = if depth == 0 { "" } else { "/" };
        self.rows.push(Self::row(
            depth,
            &format!("{toggle}{}{slash}", esc(&node.name)),
            node.files,
            node.code,
            &mix_bar(&parts),
        ));
        for child in node.children.iter().take(MAX_TREE_CHILDREN) {
            self.visit(child, depth + 1);
        }
        let rest = node.children.get(MAX_TREE_CHILDREN..).unwrap_or_default();
        if !rest.is_empty() && self.rows.len() < MAX_TREE_ROWS {
            let name_html = format!(
                r#"<span class="spacer"></span><span class="more">{}</span>"#,
                plural(rest.len() as u64, "more folder", "more folders")
            );
            self.rows.push(Self::row(
                depth + 1,
                &name_html,
                rest.iter().map(|n| n.files).sum(),
                rest.iter().map(|n| n.code).sum(),
                "",
            ));
        }
    }
}

fn folders(r: &Report, slot_names: &[&'static str]) -> String {
    let mut tree = Tree {
        slot_names,
        rows: Vec::new(),
        truncated: false,
        uses_other: false,
    };
    tree.visit(&r.tree, 0);

    let mut legend_items: Vec<LegendItem> = slot_names
        .iter()
        .map(|&n| LegendItem {
            label: n,
            cls: colour_class(slot_names, n),
            value: None,
        })
        .collect();
    if tree.uses_other {
        legend_items.push(LegendItem {
            label: "Other",
            cls: "cother",
            value: None,
        });
    }
    let table_html = format!(
        r#"<table id="dir-tree" class="tree wide"><thead><tr><th scope="col">Folder</th><th scope="col" class="num opt">Files</th><th scope="col" class="num">Code lines</th><th scope="col" class="opt">Language mix</th></tr></thead><tbody>{}</tbody></table>"#,
        tree.rows.concat()
    );
    let note = if tree.truncated {
        format!(
            r#"<p class="caption">The tree stops at {} rows. For every folder, use --format xlsx or json.</p>"#,
            fmt(MAX_TREE_ROWS as u64)
        )
    } else {
        String::new()
    };
    let legend_html = if legend_items.len() > 1 {
        legend(&legend_items) + r#"<div class="gap"></div>"#
    } else {
        String::new()
    };
    section(
        "folders",
        &format!(
            "Where the code lives, largest folders first, with the {} largest subfolders of each folder. Select the arrow beside a folder to open it.",
            fmt(MAX_TREE_CHILDREN as u64)
        ),
        &card(
            "",
            &format!("{legend_html}{}{note}", scroll(&table_html)),
            "",
        ),
    )
}

fn files_section(r: &Report) -> String {
    let shown = &r.files[..r.files.len().min(MAX_FILE_ROWS)];
    let mut langs: Vec<&str> = Vec::new();
    for f in shown {
        if !langs.contains(&f.language) {
            langs.push(f.language);
        }
    }
    langs.sort_by(|a, b| js::utf16_cmp(a, b));
    let lang_options: String = langs
        .iter()
        .map(|l| format!(r#"<option value="{l}">{l}</option>"#, l = esc(l)))
        .collect();
    let kind_options: String = [
        Category::Programming,
        Category::Markup,
        Category::Data,
        Category::Docs,
    ]
    .iter()
    .filter(|c| shown.iter().any(|f| f.category == **c))
    .map(|c| format!(r#"<option value="{l}">{l}</option>"#, l = c.label()))
    .collect();
    let filters = filter_box(
        "file-table",
        "Filter by path",
        &format!(
            r#"<select data-attr="data-lang" aria-label="Filter files by language"><option value="">All languages</option>{lang_options}</select><select data-attr="data-kind" aria-label="Filter files by kind"><option value="">All kinds</option>{kind_options}<option value="test">Tests</option></select>"#
        ),
    );
    let all = Table::new(shown)
        .path("File", |f| f.path.clone())
        .text("Language", |f| f.language.into(), "nowrap")
        .opt()
        .num("Code lines", |f| f.code)
        .num("Total lines", |f| f.lines)
        .opt()
        .num_text(
            "Complexity",
            |f| f.complexity as f64,
            |f| {
                if f.category == Category::Programming {
                    fmt(f.complexity)
                } else {
                    "-".into()
                }
            },
        )
        .opt()
        .html(
            "Test",
            |f| {
                if f.is_test {
                    pill("Test", "data")
                } else {
                    String::new()
                }
            },
            "",
        )
        .opt()
        .id("file-table")
        .sortable()
        .wide()
        .row_attrs(|f| {
            format!(
                r#" data-lang="{}" data-kind="{}""#,
                esc(f.language),
                if f.is_test {
                    "test"
                } else {
                    f.category.label()
                }
            )
        })
        .render();
    let caption = format!(
        r#"<p class="caption">{LINES_CAPTION} <b>Complexity</b> counts decision points such as if, loops and catch. Select a column name to sort by it.</p>"#
    );
    let note = cap_note(
        shown.len(),
        r.files.len(),
        &format!("The largest files are shown. {FULL_FILES}"),
    );
    section(
        "files",
        "Every counted file, largest first. Filter by path, language or kind to find one.",
        &card(
            "All files",
            &format!("{filters}{}{caption}{note}", scroll(&all)),
            &plural(r.files.len() as u64, "file", "files"),
        ),
    )
}

fn complexity_section(r: &Report) -> String {
    let c = &r.complexity;
    let top = if c.top.is_empty() {
        empty("No decision points were found.")
    } else {
        scroll_x(
            &Table::new(&c.top[..c.top.len().min(TOP_ROWS)])
                .path("File", |f| f.path.clone())
                .num("Complexity", |f| f.complexity)
                .num("Code lines", |f| f.code)
                .opt()
                .num_text(
                    "Per 100 lines",
                    |f| ratio(f.complexity, f.code),
                    |f| js::to_fixed(ratio(f.complexity, f.code) * 100.0, 1),
                )
                .opt()
                .sortable()
                .render(),
        ) + r#"<p class="caption"><b>Per 100 lines</b> is complexity for each 100 code lines, so short, tangled files stand out.</p>"#
    };
    let hotspots = match &r.git {
        GitResult::Skipped(reason) => empty(&format!(
            "Hotspots need git history, which is not available: {reason}."
        )),
        GitResult::Ok(_) if c.hotspots.is_empty() => {
            empty("No file has both decision points and commits.")
        }
        GitResult::Ok(_) => {
            scroll_x(
                &Table::new(&c.hotspots[..c.hotspots.len().min(TOP_ROWS)])
                    .path("File", |h| h.path.clone())
                    .num("Complexity", |h| h.complexity)
                    .opt()
                    .num("Commits", |h| h.commits)
                    .opt()
                    .num("Score", |h| h.score)
                    .sortable()
                    .render(),
            ) + r#"<p class="caption"><b>Score</b> is complexity times commits: complex files that keep changing, where bugs tend to collect.</p>"#
        }
    };
    section(
        "complexity",
        &format!(
            "How many paths each file can take: decision points (if, loops, case, catch, &amp;&amp;, ||), counted from keywords. More paths are harder to read and test. This project has {} per 1,000 code lines.",
            esc(&js::to_fixed(c.per1k, 1))
        ),
        &format!(
            r#"<div class="grid2">{}{}</div>"#,
            card("Most complex files", &top, ""),
            card("Hotspots", &hotspots, "Complexity times commits")
        ),
    )
}

fn tests_section(r: &Report) -> String {
    let t = &r.tests;
    let share = |x: &TestRow| ratio(x.test_code, x.test_code + x.other_code);
    let rows = Table::new(&t.by_language)
        .text("Language", |x| x.language.into(), "")
        .num("Test files", |x| x.test_files)
        .opt()
        .num("Test code", |x| x.test_code)
        .num("Other code", |x| x.other_code)
        .opt()
        .num_text("Test share", share, move |x| pct(share(x)))
        .sortable()
        .render();
    let body = if t.by_language.is_empty() {
        empty("No programming files were found.")
    } else {
        scroll(&rows)
            + r#"<p class="caption"><b>Test code</b> and <b>Other code</b> are code lines. <b>Test share</b> is test code out of all code in that language.</p>"#
    };
    section(
        "tests",
        "How much of the code is tests. Test files are found by path and name, such as test/ folders and *.test.* or *Test.kt files.",
        &card(
            "Test code by language",
            &body,
            &format!(
                "{} test code",
                pct(ratio(t.test_code, t.test_code + t.other_code))
            ),
        ),
    )
}

fn duplication_section(r: &Report) -> String {
    let d = &r.duplication;
    let groups = &d.identical_groups[..d.identical_groups.len().min(MAX_DUPLICATE_ROWS)];
    let identical = if groups.is_empty() {
        empty("No identical files.")
    } else {
        scroll(
            &Table::new(groups)
                .num("Code lines", |g| g.code)
                .num("Copies", |g| g.paths.len() as u64)
                .html(
                    "Files",
                    |g| some_locations(g.paths.iter().map(|p| path_html(p)).collect()),
                    "path code",
                )
                .render(),
        ) + &cap_note(
            groups.len(),
            d.identical_groups.len(),
            &format!("The largest groups are shown. {FULL_LIST}"),
        )
    };
    let shown_blocks = &d.blocks[..d.blocks.len().min(MAX_DUPLICATE_ROWS)];
    let place = |l: &DuplicateLocation| {
        format!(
            r#"{}<span class="nowrap">:{}-{}</span>"#,
            path_html(&l.path),
            l.start,
            l.end
        )
    };
    let blocks = if !d.searched {
        empty(&format!(
            "The repeated-block search did not run: {}.",
            d.reason.as_deref().unwrap_or_default()
        ))
    } else if shown_blocks.is_empty() {
        empty("No repeated blocks.")
    } else {
        scroll(
            &Table::new(shown_blocks)
                .num("Lines", |b| b.lines)
                .num("Copies", |b| b.locations.len() as u64)
                .html(
                    "Where",
                    move |b| some_locations(b.locations.iter().map(place).collect()),
                    "path code",
                )
                .render(),
        ) + r#"<p class="caption"><b>Lines</b> is the length of the repeated run, and <b>Copies</b> how many places it appears.</p>"#
            + &cap_note(
                shown_blocks.len(),
                d.blocks.len(),
                &format!("The largest blocks are shown. {FULL_LIST}"),
            )
    };
    let sub = if d.searched {
        format!(
            "Code that appears in more than one place, where a fix in one copy is easy to miss in the others. Runs of 6 or more matching code lines in programming files: {} of {} compared lines.",
            esc(&pct(ratio(d.duplicated_lines, d.analysed_lines))),
            esc(&fmt(d.analysed_lines))
        )
    } else {
        "Files with identical content, where a fix in one copy is easy to miss in the others."
            .into()
    };
    let blocks_meta = if d.searched {
        plural(d.blocks.len() as u64, "block", "blocks")
    } else {
        String::new()
    };
    section(
        "duplication",
        &sub,
        &format!(
            r#"<div class="grid2">{}{}</div>"#,
            card("Repeated blocks", &blocks, &blocks_meta),
            card(
                "Identical files",
                &identical,
                &plural(d.identical_groups.len() as u64, "group", "groups")
            )
        ),
    )
}

fn markers_section(r: &Report) -> String {
    let m = &r.markers;
    let counts: String = MarkerKind::ALL
        .iter()
        .filter(|&&k| m.counts.get(k) > 0)
        .map(|&k| pill(&format!("{} {}", k.as_str(), fmt(m.counts.get(k))), ""))
        .collect();
    let shown = &m.items[..m.items.len().min(MAX_MARKER_ROWS)];
    let body = if m.items.is_empty() {
        empty("No TODO, FIXME, HACK or XXX comments were found.")
    } else {
        filter_box("marker-table", "Filter markers", "")
            + &scroll(
                &Table::new(shown)
                    .html("Marker", |x| pill(x.kind.as_str(), ""), "")
                    .path("Where", |x| format!("{}:{}", x.path, x.line))
                    .text("Text", |x| x.text.clone(), "")
                    .id("marker-table")
                    .sortable()
                    .wide()
                    .render(),
            )
            + &cap_note(shown.len(), m.items.len(), FULL_LIST)
    };
    section(
        "todos",
        "Notes left in comments: FIXME and HACK mark known problems or shortcuts, TODO and XXX work still to do. A marker counts at the start of a comment, or before a colon or bracket.",
        &card("All markers", &body, &counts),
    )
}

fn dependencies_section(r: &Report) -> String {
    let d = &r.dependencies;
    let tools = if d.tooling.is_empty() {
        empty("No build, package or CI files were found.")
    } else {
        let pills: String = d
            .tooling
            .iter()
            .map(|t| {
                format!(
                    r#"<span class="pill" tabindex="0" data-tip="Found in {}">{}</span>"#,
                    esc(&t.evidence),
                    esc(t.name)
                )
            })
            .collect();
        format!(r#"<div class="pills">{pills}</div>"#)
    };
    let has_problem = d
        .manifests
        .iter()
        .any(|x| x.error.as_deref().is_some_and(|e| !e.is_empty()));
    let manifests = if d.manifests.is_empty() {
        empty("No manifests were found.")
    } else {
        let mut table = Table::new(&d.manifests)
            .path("Manifest", |x| x.path.clone())
            .text("Ecosystem", |x| x.ecosystem.into(), "")
            .opt()
            .num("Dependencies", |x| x.count);
        if has_problem {
            table = table.text("Problem", |x| x.error.clone().unwrap_or_default(), "");
        }
        scroll(&table.sortable().render())
    };
    let shown = &d.dependencies[..d.dependencies.len().min(MAX_DEPENDENCY_ROWS)];
    let deps = if d.dependencies.is_empty() {
        String::new()
    } else {
        let all = Table::new(shown)
            .text("Package", |x| x.name.clone(), "")
            .text("Version", |x| x.version.clone(), "")
            .text("Scope", |x| x.scope.clone(), "")
            .opt()
            .text("Ecosystem", |x| x.ecosystem.into(), "")
            .opt()
            .path("Manifest", |x| x.manifest.clone())
            .opt()
            .id("dep-table")
            .sortable()
            .wide()
            .render();
        card(
            "All dependencies",
            &format!(
                "{}{}{}",
                filter_box("dep-table", "Filter dependencies", ""),
                scroll(&all),
                cap_note(shown.len(), d.dependencies.len(), FULL_LIST)
            ),
            &plural(d.dependencies.len() as u64, "dependency", "dependencies"),
        )
    };
    section(
        "dependencies",
        "What the project builds on, read from manifest files such as package.json, Cargo.toml and build.gradle. Nothing is looked up online, so versions are shown as written.",
        &format!(
            r#"<div class="grid2">{}{}</div>{deps}"#,
            card("Build, package and CI tools", &tools, ""),
            card(
                "Manifests",
                &manifests,
                &plural(d.manifests.len() as u64, "manifest", "manifests")
            )
        ),
    )
}

struct MonthLabel {
    label: String,
    show: bool,
    minor: bool,
}

/// Axis labels that do not overlap: each month in a short history, else each January, thinned to a stride.
/// - Phones get a wider stride; the labels between hide there ("minor").
fn month_labels(months: &[MonthCount]) -> Vec<MonthLabel> {
    let short = months.len() <= SHORT_HISTORY_MONTHS;
    let count = if short {
        months.len()
    } else {
        months.iter().filter(|m| m.month.ends_with("-01")).count()
    } as f64;
    let wide = (count / if short { 10.0 } else { 16.0 }).ceil() as usize;
    let narrow = if wide == 0 {
        0
    } else {
        wide * (count / wide as f64 / if short { 4.0 } else { 7.0 }).ceil() as usize
    };
    let mut k = 0usize;
    months
        .iter()
        .map(|m| {
            if !short && !m.month.ends_with("-01") {
                return MonthLabel {
                    label: String::new(),
                    show: false,
                    minor: false,
                };
            }
            let label = MonthLabel {
                label: if short {
                    m.month.clone()
                } else {
                    m.month.get(..4).unwrap_or(&m.month).to_string()
                },
                show: wide != 0 && k.is_multiple_of(wide),
                minor: narrow == 0 || !k.is_multiple_of(narrow),
            };
            k += 1;
            label
        })
        .collect()
}

/// Contributors are keyed by email in git; the page shows no emails, so one name with several emails is one person here, as in `git shortlog`.
pub fn by_name(people: &[Contributor]) -> Vec<Contributor> {
    let mut merged: IndexMap<&str, Contributor> = IndexMap::new();
    for c in people {
        match merged.get_mut(c.name.as_str()) {
            Some(m) => {
                m.commits += c.commits;
                m.added += c.added;
                m.removed += c.removed;
                m.first = m.first.min(c.first);
                m.last = m.last.max(c.last);
            }
            None => {
                merged.insert(&c.name, c.clone());
            }
        }
    }
    let mut out: Vec<Contributor> = merged.into_values().collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.commits));
    out
}

fn git_section(g: &GitStats) -> String {
    let limited = g.limit > 0 && g.commits_analysed >= g.limit;
    let everyone = by_name(&g.contributors);
    let tiles = [
        tile(
            ("git", "blue"),
            "Commits",
            &fmt(g.total_commits),
            &format!(
                "{} in the last 30 days, {} in 90",
                fmt(g.last30),
                fmt(g.last90)
            ),
        ),
        tile(
            ("people", "blue"),
            "Contributors",
            &fmt(everyone.len() as u64),
            &format!("{} active in the last 90 days", fmt(g.active_authors90)),
        ),
        tile(
            ("calendar", "blue"),
            "First commit",
            &date(g.first_commit),
            if limited { "in the analysed range" } else { "" },
        ),
        tile(
            ("calendar", "blue"),
            "Last commit",
            &date(g.last_commit),
            "",
        ),
    ]
    .concat();
    let bins: Vec<Bin> = g
        .monthly
        .iter()
        .zip(month_labels(&g.monthly))
        .map(|(m, l)| Bin {
            label: l.label,
            value: m.commits,
            tip: format!("{}: {}", m.month, plural(m.commits, "commit", "commits")),
            show_label: l.show,
            minor: l.minor,
        })
        .collect();
    let monthly = columns(&bins);
    let monthly_table = format!(
        r#"<details class="quiet"><summary>Show as a table</summary>{}</details>"#,
        Table::new(&g.monthly)
            .text("Month", |m| m.month.clone(), "")
            .num("Commits", |m| m.commits)
            .render()
    );
    let people = &everyone[..everyone.len().min(TOP_ROWS)];
    let rows: Vec<RankedRow> = people
        .iter()
        .map(|c| RankedRow {
            label: c.name.clone(),
            value: c.commits,
            display: fmt(c.commits),
            tip: format!(
                "{}: {}, +{} -{} lines, last on {}",
                c.name,
                plural(c.commits, "commit", "commits"),
                fmt(c.added),
                fmt(c.removed),
                date(c.last)
            ),
        })
        .collect();
    let more = if everyone.len() > people.len() {
        format!(
            r#"<p class="caption">{} not shown.</p>"#,
            plural(
                (everyone.len() - people.len()) as u64,
                "more contributor is",
                "more contributors are"
            )
        )
    } else {
        String::new()
    };
    let contributors = ranked_bars(&rows) + &more;
    let churn = scroll_x(
        &Table::new(&g.churn[..g.churn.len().min(TOP_ROWS)])
            .path("File", |f| f.path.clone())
            .num("Commits", |f| f.commits)
            .sortable()
            .render(),
    ) + r#"<p class="caption">Counted files only, so deleted, generated and skipped files drop out.</p>"#;
    let sub = if limited {
        format!(
            "Who works on the code and how often it changes. Read from the newest {} of {} commits that touch this folder, without merges. Use --git-max-commits 0 to read all of them.",
            fmt(g.commits_analysed),
            fmt(g.total_commits)
        )
    } else {
        "Who works on the code and how often it changes. Read from every commit that touches this folder, without merges.".into()
    };
    section(
        "git",
        &esc(&sub),
        &format!(
            r#"<div class="tiles four">{tiles}</div>{}<div class="grid2">{}{}</div>"#,
            card(
                "Commits per month",
                &(monthly + &monthly_table),
                &plural(g.monthly.len() as u64, "month", "months")
            ),
            card("Contributors", &contributors, "By commits"),
            card("Most changed files", &churn, "")
        ),
    )
}

fn skipped_section(r: &Report) -> String {
    let s = &r.skipped;
    let unrecognised = unrecognised_files(r);
    let assets = asset_files(r);
    let counts: Vec<String> = [
        (!s.excluded_dirs.is_empty())
            .then(|| plural(s.excluded_dirs.len() as u64, "folder", "folders")),
        (s.gitignored_files > 0).then(|| {
            format!(
                "{} in .gitignore",
                plural(s.gitignored_files, "file", "files")
            )
        }),
        (s.excluded_files > 0).then(|| {
            format!(
                "{} matched by --exclude",
                plural(s.excluded_files, "file", "files")
            )
        }),
        (assets > 0).then(|| {
            format!(
                "{} (images, fonts, media, archives and documents)",
                plural(assets, "asset", "assets")
            )
        }),
        (unrecognised > 0).then(|| {
            format!(
                "{} of unrecognised types",
                plural(unrecognised, "file", "files")
            )
        }),
        (!s.generated.is_empty()).then(|| {
            plural(
                s.generated.len() as u64,
                "generated file",
                "generated files",
            )
        }),
        (!s.binary.is_empty())
            .then(|| plural(s.binary.len() as u64, "binary file", "binary files")),
        (!s.too_large.is_empty()).then(|| {
            format!(
                "{} over {}",
                plural(s.too_large.len() as u64, "file", "files"),
                bytes(r.meta.max_file_size)
            )
        }),
        (!s.unreadable.is_empty()).then(|| {
            plural(
                s.unreadable.len() as u64,
                "unreadable path",
                "unreadable paths",
            )
        }),
        (s.symlinks > 0).then(|| {
            format!(
                "{}, not followed",
                plural(s.symlinks, "symlink", "symlinks")
            )
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    let sentence = match counts.as_slice() {
        [] => "Nothing was left out.".to_string(),
        [one] => format!("Left out of the counts: {one}."),
        [init @ .., last] => format!("Left out of the counts: {} and {last}.", init.join(", ")),
    };

    fn part<T>(title: &str, mut table: Table<'_, T>) -> String {
        let total = table.rows.len();
        if total == 0 {
            return String::new();
        }
        let shown = total.min(MAX_LIST_ROWS);
        table.rows = &table.rows[..shown];
        format!(
            r#"<div class="fold-part"><h3>{}</h3>{}{}</div>"#,
            esc(title),
            scroll(&table.render()),
            cap_note(shown, total, FULL_LIST)
        )
    }
    let reason_label = |d: &ExcludedDir| {
        match d.reason {
            ExcludeReason::Default => "Always excluded",
            ExcludeReason::Gitignore => ".gitignore",
            ExcludeReason::Exclude => "--exclude",
        }
        .to_string()
    };
    let parts = [
        part(
            "Excluded folders",
            Table::new(&s.excluded_dirs)
                .path("Folder", |d| d.path.clone())
                .text("Reason", reason_label, ""),
        ),
        part(
            "Assets",
            Table::new(&s.assets)
                .text("Extension", |u| u.extension.clone(), "")
                .num("Files", |u| u.files),
        ),
        part(
            "Unrecognised extensions",
            Table::new(&s.unrecognised)
                .text("Extension", |u| u.extension.clone(), "")
                .num("Files", |u| u.files),
        ),
        part(
            "Generated and vendored files",
            Table::new(&s.generated)
                .path("File", |g| g.path.clone())
                .text("Reason", |g| g.reason.into(), ""),
        ),
        part(
            "Too large",
            Table::new(&s.too_large)
                .path("File", |f| f.path.clone())
                .num_text("Size", |f| f.bytes as f64, |f| bytes(f.bytes)),
        ),
        part(
            "Binary files",
            Table::new(&s.binary).path("File", String::clone),
        ),
        part(
            "Unreadable",
            Table::new(&s.unreadable).path("Path", String::clone),
        ),
    ]
    .concat();
    let body = if parts.is_empty() {
        String::new()
    } else {
        format!(
            r#"<details class="card fold"><summary>Show what was skipped</summary>{parts}</details>"#
        )
    };
    section(
        "skipped",
        &format!(
            "What was not counted and why, so the numbers above can be trusted. {}",
            esc(&sentence)
        ),
        &body,
    )
}

/// Renders the whole report as one self-contained HTML page: inline styles and script, no external resources.
pub fn render_html(r: &Report) -> String {
    let slot_names: Vec<&'static str> = r
        .languages
        .iter()
        .filter(|l| l.category.is_source())
        .take(SLOT_COUNT)
        .map(|l| l.name)
        .collect();
    let git = match &r.git {
        GitResult::Ok(stats) => git_section(stats),
        GitResult::Skipped(reason) => section(
            "git",
            "",
            &card("", &empty(&format!("No git history: {reason}.")), ""),
        ),
    };
    let body = [
        overview(r),
        languages(r, &slot_names),
        folders(r, &slot_names),
        files_section(r),
        complexity_section(r),
        tests_section(r),
        duplication_section(r),
        markers_section(r),
        dependencies_section(r),
        git,
        skipped_section(r),
    ]
    .join("\n");
    let m = &r.meta;
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>{name}: code report</title>
<style>{STYLES}</style>
</head>
<body>
{sprite}
<div class="shell">
{sidebar}
<div class="canvas">
{topbar}
<main>
{header}
{body}
<footer><p><span class="who">Made by Vipul Kumar Jha</span><span class="sep" aria-hidden="true">·</span> <a href="https://github.com/lordarcadius" target="_blank" rel="noopener noreferrer">github.com/lordarcadius</a><span class="sep" aria-hidden="true">·</span> <a href="https://vipuljha.com" target="_blank" rel="noopener noreferrer">vipuljha.com</a></p><p>Made offline by {tool} {version} in {seconds} s. Nothing left this computer.</p></footer>
</main>
</div>
</div>
<div class="backdrop" id="backdrop" hidden></div>
<div id="tip" role="tooltip" hidden></div>
<script>{CLIENT_SCRIPT}</script>
</body>
</html>
"#,
        name = esc(&m.name),
        sprite = sprite(),
        sidebar = sidebar(r),
        topbar = topbar(r),
        header = header(r),
        tool = esc(m.tool),
        version = esc(m.version),
        seconds = esc(&js::to_fixed(m.duration_ms as f64 / 1000.0, 1)),
    )
}

#[cfg(test)]
mod tests {
    use regex::Regex;

    use super::*;
    use crate::test_support::{analyze_dir, temp_dir, write_tree};
    use crate::types::FileChurn;

    const EVIL_NAME: &str = "<img src=x onerror=alert(1)>.js";
    /// Windows file names cannot hold `<` or `>`, so there the evil name reaches the page only through git churn.
    #[cfg(windows)]
    const SOURCE_NAME: &str = "evil.js";
    #[cfg(not(windows))]
    const SOURCE_NAME: &str = EVIL_NAME;

    fn render() -> (String, String) {
        let root = temp_dir();
        write_tree(
            root.path(),
            &[
                (
                    SOURCE_NAME,
                    "// TODO: <script>alert(1)</script>\nconst a = 1;\n",
                ),
                (
                    "package.json",
                    r#"{"dependencies":{"\"><svg onload=x>":"<b>1</b>"}}"#,
                ),
            ],
        );
        let mut report = analyze_dir(root.path(), |_| {});
        report.git = GitResult::Ok(GitStats {
            branch: Some("<i>main</i>".into()),
            commits_analysed: 1,
            total_commits: 1,
            limit: 10000,
            first_commit: 1_700_000_000,
            last_commit: 1_700_000_000,
            contributors: vec![Contributor {
                name: "<b onmouseover=x>Eve</b>".into(),
                email: r#""eve"@x"#.into(),
                commits: 1,
                added: 1,
                removed: 0,
                first: 1_700_000_000,
                last: 1_700_000_000,
            }],
            monthly: vec![MonthCount {
                month: "2023-11".into(),
                commits: 1,
            }],
            churn: vec![FileChurn {
                path: EVIL_NAME.into(),
                commits: 1,
                added: 1,
                removed: 0,
            }],
            last30: 0,
            last90: 0,
            active_authors90: 0,
        });
        (render_html(&report), report.meta.name.clone())
    }

    #[test]
    fn lists_each_insight_with_its_reason_and_a_link_to_its_section() {
        let root = temp_dir();
        write_tree(root.path(), &[("a.ts", "const a = 1;\n")]);
        let mut report = analyze_dir(root.path(), |_| {});
        assert!(render_html(&report).contains("Nothing stands out"));
        report.insights = vec![crate::types::Insight {
            severity: Severity::Warn,
            section: "duplication",
            title: "12.0% of compared code is repeated".into(),
            detail: "A fix in one copy is easy to miss.".into(),
            paths: vec!["src/<x>.ts".into()],
        }];
        let html = render_html(&report);
        assert!(html.contains(r#"<span class="pill warn">Warning</span><div><h4>12.0% of compared code is repeated</h4><p>A fix in one copy is easy to miss.</p>"#));
        assert!(html.contains("<li>src/<wbr>&lt;x&gt;.ts</li>"));
        assert!(html.contains(r##"<a class="go" href="#duplication">Open Duplication"##));
    }

    #[test]
    fn every_section_has_a_sidebar_link_and_every_page_link_opens_a_section() {
        let (html, _) = render();
        let ids = |text: &str, pattern: &str| -> Vec<String> {
            Regex::new(pattern)
                .unwrap()
                .captures_iter(text)
                .map(|c| c[1].to_string())
                .collect()
        };
        let sections = ids(&html, r#"<section id="([^"]+)""#);
        let nav = &html[html.find(r#"<nav aria-label="Sections">"#).unwrap()..];
        let nav = &nav[..nav.find("</nav>").unwrap()];
        let links = r##"<a\b[^>]*\bhref="#([^"]+)""##;
        assert_eq!(ids(nav, links), sections);
        for target in ids(&html, links) {
            assert!(sections.contains(&target), "{target}");
        }
    }

    #[test]
    fn names_the_project_in_the_title_and_the_heading() {
        let (html, name) = render();
        assert!(html.contains(&format!("<title>{name}: code report</title>")));
        assert!(html.contains(&format!("<h1>{name}</h1>")));
    }

    #[test]
    fn says_what_code_comment_and_blank_lines_are() {
        let (html, _) = render();
        assert!(html.contains("Code lines have code on them, even with a comment after it."));
    }

    #[test]
    fn escapes_file_names_marker_text_dependency_names_and_git_authors() {
        let (html, _) = render();
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;.js"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<svg onload"));
        assert!(!html.contains("<b>1</b>"));
        assert!(!html.contains("<b onmouseover"));
        assert!(!html.contains("<i>main</i>"));
        assert!(html.contains("&lt;b onmouseover=x&gt;Eve&lt;/b&gt;"));
    }

    #[test]
    fn leaves_contributor_emails_out_of_the_page() {
        let (html, _) = render();
        assert!(!html.contains("eve&quot;@x"));
        assert!(!html.contains(r#"eve"@x"#));
    }

    #[test]
    fn the_only_script_is_the_fixed_client_script_with_no_report_data_inside_it() {
        let (html, _) = render();
        let scripts: Vec<&str> = Regex::new(r"(?s)<script\b[^>]*>(.*?)</script>")
            .unwrap()
            .captures_iter(&html)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        assert_eq!(scripts, [CLIENT_SCRIPT]);
    }

    const FOOTER_LINKS: [&str; 2] = [
        r#"<a href="https://github.com/lordarcadius" target="_blank" rel="noopener noreferrer">github.com/lordarcadius</a>"#,
        r#"<a href="https://vipuljha.com" target="_blank" rel="noopener noreferrer">vipuljha.com</a>"#,
    ];

    #[test]
    fn names_the_maker_with_links_that_load_nothing_until_clicked() {
        let (html, _) = render();
        let footer = &html[html.find("<footer>").unwrap()..html.find("</footer>").unwrap()];
        assert!(footer.contains("Made by Vipul Kumar Jha"));
        for link in FOOTER_LINKS {
            assert_eq!(html.matches(link).count(), 1, "{link}");
        }
    }

    #[test]
    fn loads_nothing_from_the_network() {
        let (mut html, _) = render();
        for link in FOOTER_LINKS {
            html = html.replacen(link, "", 1);
        }
        assert!(
            !Regex::new(r#"(?i)\b(src|href)\s*=\s*["']?\s*(https?:)?//"#)
                .unwrap()
                .is_match(&html)
        );
        assert!(
            !Regex::new(r#"(?i)@import|url\(\s*["']?https?:"#)
                .unwrap()
                .is_match(&html)
        );
    }

    #[test]
    fn month_labels_thin_out_long_histories() {
        let months = |n: usize| -> Vec<MonthCount> {
            (0..n)
                .map(|i| MonthCount {
                    month: format!("{}-{:02}", 2000 + i / 12, i % 12 + 1),
                    commits: 0,
                })
                .collect()
        };
        let shown = |labels: &[MonthLabel]| {
            labels
                .iter()
                .filter(|l| l.show)
                .map(|l| l.label.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown(&month_labels(&months(3))),
            ["2000-01", "2000-02", "2000-03"]
        );
        let long = month_labels(&months(240));
        assert_eq!(
            shown(&long),
            [
                "2000", "2002", "2004", "2006", "2008", "2010", "2012", "2014", "2016", "2018"
            ]
        );
        assert!(month_labels(&[]).is_empty());
    }
}
