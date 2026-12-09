use rust_xlsxwriter::{Color, DocProperties, Format, Workbook, XlsxError};

use crate::report::by_name;
use crate::report::format::{bytes, date, fmt, ratio};
use crate::types::{DirNode, ExcludeReason, GitResult, Report, Severity};

/// Excel's row limit, less the header row.
const MAX_ROWS: usize = 1_048_575;
const HEADER_BLUE: u32 = 0x1F4FD8;

enum Cell {
    Text(String),
    Int(u64),
    Ratio(f64),
    Decimal(f64),
    Bool(bool),
    Empty,
}

fn text(value: impl Into<String>) -> Cell {
    Cell::Text(value.into())
}

struct Styles {
    header: Format,
    int: Format,
    ratio: Format,
    decimal: Format,
    wrap: Format,
}

/// Adds one sheet: a bold frozen header with a filter, set column widths, then up to MAX_ROWS rows.
/// Returns the rows that did not fit, so the summary can say so.
fn sheet(
    wb: &mut Workbook,
    s: &Styles,
    name: &str,
    columns: &[(&str, f64)],
    rows: impl Iterator<Item = Vec<Cell>>,
) -> Result<usize, XlsxError> {
    let ws = wb.add_worksheet_with_constant_memory()?;
    ws.set_name(name)?;
    for (col, (title, width)) in columns.iter().enumerate() {
        ws.set_column_width(col as u16, *width)?;
        ws.write_string_with_format(0, col as u16, *title, &s.header)?;
    }
    ws.set_freeze_panes(1, 0)?;
    let mut written = 0;
    let mut left_out = 0;
    for row in rows {
        if written == MAX_ROWS {
            left_out += 1;
            continue;
        }
        written += 1;
        let r = written as u32;
        for (col, cell) in row.into_iter().enumerate() {
            let c = col as u16;
            match cell {
                Cell::Text(v) if v.contains('\n') => {
                    ws.write_string_with_format(r, c, v, &s.wrap)?;
                }
                Cell::Text(v) => {
                    ws.write_string(r, c, v)?;
                }
                Cell::Int(v) => {
                    ws.write_number_with_format(r, c, v as f64, &s.int)?;
                }
                Cell::Ratio(v) => {
                    ws.write_number_with_format(r, c, v, &s.ratio)?;
                }
                Cell::Decimal(v) => {
                    ws.write_number_with_format(r, c, v, &s.decimal)?;
                }
                Cell::Bool(v) => {
                    ws.write_boolean(r, c, v)?;
                }
                Cell::Empty => {}
            }
        }
    }
    if written > 0 {
        ws.autofilter(0, 0, written as u32, columns.len() as u16 - 1)?;
    }
    Ok(left_out)
}

fn flatten<'a>(node: &'a DirNode, depth: u64, out: &mut Vec<(&'a DirNode, u64)>) {
    out.push((node, depth));
    for child in &node.children {
        flatten(child, depth + 1, out);
    }
}

fn main_language(node: &DirNode) -> String {
    node.languages
        .iter()
        .max_by_key(|(_, code)| **code)
        .map(|(name, _)| name.to_string())
        .unwrap_or_default()
}

/// The report as a workbook: a summary sheet, then one filterable sheet per list. Contributor emails are left out.
pub fn render(r: &Report) -> Result<Vec<u8>, XlsxError> {
    let mut wb = Workbook::new();
    wb.set_properties(
        &DocProperties::new()
            .set_title(format!("{}: code report", r.meta.name))
            .set_author(format!("{} {}", r.meta.tool, r.meta.version)),
    );
    let s = Styles {
        header: Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(Color::RGB(HEADER_BLUE)),
        int: Format::new().set_num_format("#,##0"),
        ratio: Format::new().set_num_format("0.0%"),
        decimal: Format::new().set_num_format("0.0"),
        wrap: Format::new().set_text_wrap(),
    };
    let mut cut: Vec<(&str, usize)> = Vec::new();
    let t = &r.totals;
    let tests = &r.tests;
    let d = &r.duplication;
    let git = match &r.git {
        GitResult::Ok(g) => Some(g),
        GitResult::Skipped(_) => None,
    };

    let summary_index = 0;
    wb.add_worksheet_with_constant_memory()?
        .set_name("Summary")?;

    let insights = r.insights.iter().map(|i| {
        vec![
            text(match i.severity {
                Severity::Warn => "Warning",
                Severity::Info => "Note",
            }),
            text(&i.title),
            text(&i.detail),
            text(i.paths.join("\n")),
        ]
    });
    sheet(
        &mut wb,
        &s,
        "Look at first",
        &[
            ("Kind", 10.0),
            ("Finding", 48.0),
            ("Detail", 80.0),
            ("Files", 60.0),
        ],
        insights,
    )?;

    let languages = r.languages.iter().map(|l| {
        vec![
            text(l.name),
            text(l.category.label()),
            Cell::Int(l.files),
            Cell::Int(l.lines),
            Cell::Int(l.code),
            Cell::Int(l.comment),
            Cell::Int(l.blank),
            l.share.map_or(Cell::Empty, Cell::Ratio),
        ]
    });
    sheet(
        &mut wb,
        &s,
        "Languages",
        &[
            ("Language", 22.0),
            ("Kind", 14.0),
            ("Files", 10.0),
            ("Lines", 12.0),
            ("Code", 12.0),
            ("Comments", 12.0),
            ("Blank", 12.0),
            ("Share of source", 15.0),
        ],
        languages,
    )?;

    let mut nodes = Vec::new();
    flatten(&r.tree, 0, &mut nodes);
    let folders = nodes.iter().map(|(n, depth)| {
        vec![
            text(if n.path.is_empty() {
                "(top folder)"
            } else {
                &n.path
            }),
            Cell::Int(*depth),
            Cell::Int(n.files),
            Cell::Int(n.lines),
            Cell::Int(n.code),
            text(main_language(n)),
        ]
    });
    let left = sheet(
        &mut wb,
        &s,
        "Folders",
        &[
            ("Folder", 60.0),
            ("Depth", 8.0),
            ("Files", 10.0),
            ("Lines", 12.0),
            ("Code", 12.0),
            ("Main language", 18.0),
        ],
        folders,
    )?;
    cut.push(("Folders", left));

    let commits: std::collections::HashMap<&str, u64> = git
        .map(|g| {
            g.churn
                .iter()
                .map(|c| (c.path.as_str(), c.commits))
                .collect()
        })
        .unwrap_or_default();
    let files = r.files.iter().map(|f| {
        vec![
            text(&f.path),
            text(f.language),
            text(f.category.label()),
            Cell::Int(f.code),
            Cell::Int(f.comment),
            Cell::Int(f.blank),
            Cell::Int(f.lines),
            Cell::Int(f.complexity),
            Cell::Bool(f.is_test),
            if git.is_some() {
                Cell::Int(commits.get(f.path.as_str()).copied().unwrap_or(0))
            } else {
                Cell::Empty
            },
        ]
    });
    let left = sheet(
        &mut wb,
        &s,
        "Files",
        &[
            ("File", 70.0),
            ("Language", 18.0),
            ("Kind", 13.0),
            ("Code", 10.0),
            ("Comments", 11.0),
            ("Blank", 10.0),
            ("Lines", 10.0),
            ("Complexity", 12.0),
            ("Test", 8.0),
            ("Commits", 10.0),
        ],
        files,
    )?;
    cut.push(("Files", left));

    if git.is_some() {
        let hotspots = r.complexity.hotspots.iter().map(|h| {
            vec![
                text(&h.path),
                text(h.language),
                Cell::Int(h.complexity),
                Cell::Int(h.commits),
                Cell::Int(h.score),
            ]
        });
        sheet(
            &mut wb,
            &s,
            "Hotspots",
            &[
                ("File", 70.0),
                ("Language", 18.0),
                ("Complexity", 12.0),
                ("Commits", 10.0),
                ("Score", 10.0),
            ],
            hotspots,
        )?;
    }

    let blocks = d.blocks.iter().enumerate().flat_map(|(i, b)| {
        b.locations.iter().map(move |l| {
            vec![
                Cell::Int(i as u64 + 1),
                Cell::Int(b.lines),
                text(&l.path),
                Cell::Int(l.start),
                Cell::Int(l.end),
            ]
        })
    });
    let left = sheet(
        &mut wb,
        &s,
        "Repeated blocks",
        &[
            ("Block", 8.0),
            ("Lines", 8.0),
            ("File", 70.0),
            ("Start line", 11.0),
            ("End line", 11.0),
        ],
        blocks,
    )?;
    cut.push(("Repeated blocks", left));

    let identical = d.identical_groups.iter().enumerate().flat_map(|(i, g)| {
        g.paths
            .iter()
            .map(move |p| vec![Cell::Int(i as u64 + 1), Cell::Int(g.code), text(p)])
    });
    sheet(
        &mut wb,
        &s,
        "Identical files",
        &[("Group", 8.0), ("Code lines", 11.0), ("File", 70.0)],
        identical,
    )?;

    let todos = r.markers.items.iter().map(|m| {
        vec![
            text(m.kind.as_str()),
            text(&m.path),
            Cell::Int(m.line),
            text(&m.text),
        ]
    });
    let left = sheet(
        &mut wb,
        &s,
        "TODOs",
        &[("Note", 8.0), ("File", 60.0), ("Line", 8.0), ("Text", 80.0)],
        todos,
    )?;
    cut.push(("TODOs", left));

    let deps = &r.dependencies;
    let packages = deps.dependencies.iter().map(|x| {
        vec![
            text(&x.name),
            text(&x.version),
            text(&x.scope),
            text(x.ecosystem),
            text(&x.manifest),
        ]
    });
    let left = sheet(
        &mut wb,
        &s,
        "Dependencies",
        &[
            ("Package", 36.0),
            ("Version", 16.0),
            ("Scope", 16.0),
            ("Ecosystem", 12.0),
            ("Manifest", 50.0),
        ],
        packages,
    )?;
    cut.push(("Dependencies", left));
    let manifests = deps.manifests.iter().map(|x| {
        vec![
            text(&x.path),
            text(x.ecosystem),
            Cell::Int(x.count),
            text(x.error.clone().unwrap_or_default()),
        ]
    });
    sheet(
        &mut wb,
        &s,
        "Manifests",
        &[
            ("Manifest", 50.0),
            ("Ecosystem", 12.0),
            ("Dependencies", 13.0),
            ("Problem", 50.0),
        ],
        manifests,
    )?;
    let tools = deps
        .tooling
        .iter()
        .map(|x| vec![text(x.name), text(&x.evidence)]);
    sheet(
        &mut wb,
        &s,
        "Tools",
        &[("Tool", 24.0), ("Found in", 60.0)],
        tools,
    )?;

    if let Some(g) = git {
        let people = by_name(&g.contributors);
        let rows = people.iter().map(|p| {
            vec![
                text(&p.name),
                Cell::Int(p.commits),
                Cell::Int(p.added),
                Cell::Int(p.removed),
                text(date(p.first)),
                text(date(p.last)),
            ]
        });
        sheet(
            &mut wb,
            &s,
            "Contributors",
            &[
                ("Name", 30.0),
                ("Commits", 10.0),
                ("Lines added", 12.0),
                ("Lines removed", 14.0),
                ("First commit", 13.0),
                ("Last commit", 13.0),
            ],
            rows,
        )?;
        let months = g
            .monthly
            .iter()
            .map(|m| vec![text(&m.month), Cell::Int(m.commits)]);
        sheet(
            &mut wb,
            &s,
            "Commits per month",
            &[("Month", 10.0), ("Commits", 10.0)],
            months,
        )?;
        let churn = g.churn.iter().map(|c| {
            vec![
                text(&c.path),
                Cell::Int(c.commits),
                Cell::Int(c.added),
                Cell::Int(c.removed),
            ]
        });
        sheet(
            &mut wb,
            &s,
            "Most changed",
            &[
                ("File", 70.0),
                ("Commits", 10.0),
                ("Lines added", 12.0),
                ("Lines removed", 14.0),
            ],
            churn,
        )?;
    }

    let sk = &r.skipped;
    let reason = |x: ExcludeReason| match x {
        ExcludeReason::Default => "always left out",
        ExcludeReason::Gitignore => ".gitignore",
        ExcludeReason::Exclude => "--exclude",
    };
    let skipped = sk
        .excluded_dirs
        .iter()
        .map(|x| vec![text(&x.path), text("Folder"), text(reason(x.reason))])
        .chain(
            sk.generated
                .iter()
                .map(|x| vec![text(&x.path), text("Generated"), text(x.reason)]),
        )
        .chain(
            sk.too_large
                .iter()
                .map(|x| vec![text(&x.path), text("Too large"), text(bytes(x.bytes))]),
        )
        .chain(
            sk.binary
                .iter()
                .map(|p| vec![text(p), text("Binary"), Cell::Empty]),
        )
        .chain(
            sk.unreadable
                .iter()
                .map(|p| vec![text(p), text("Unreadable"), Cell::Empty]),
        )
        .chain(sk.assets.iter().map(|x| {
            vec![
                text(&x.extension),
                text("Asset type"),
                text(format!("{} files", x.files)),
            ]
        }))
        .chain(sk.unrecognised.iter().map(|x| {
            vec![
                text(&x.extension),
                text("Unrecognised type"),
                text(format!("{} files", x.files)),
            ]
        }));
    let left = sheet(
        &mut wb,
        &s,
        "Skipped",
        &[("Path or type", 60.0), ("What", 18.0), ("Why", 30.0)],
        skipped,
    )?;
    cut.push(("Skipped", left));

    let mut rows: Vec<(&str, Cell)> = vec![
        ("Project", text(&r.meta.name)),
        ("Folder", text(&r.meta.root)),
        (
            "Made",
            text(format!(
                "{} UTC",
                r.meta
                    .generated_at
                    .get(..16)
                    .unwrap_or(&r.meta.generated_at)
                    .replacen('T', " ", 1)
            )),
        ),
        ("Tool", text(format!("{} {}", r.meta.tool, r.meta.version))),
        ("Schema version", Cell::Int(u64::from(r.schema_version))),
        ("Files counted", Cell::Int(t.files)),
        ("Lines", Cell::Int(t.lines)),
        ("Code lines", Cell::Int(t.code)),
        ("Comment lines", Cell::Int(t.comment)),
        ("Blank lines", Cell::Int(t.blank)),
        ("Languages", Cell::Int(r.languages.len() as u64)),
        ("Test files", Cell::Int(tests.test_files)),
        (
            "Test code share",
            Cell::Ratio(ratio(tests.test_code, tests.test_code + tests.other_code)),
        ),
        (
            "Repeated code",
            if d.searched {
                Cell::Ratio(ratio(d.duplicated_lines, d.analysed_lines))
            } else {
                text(format!(
                    "not searched: {}",
                    d.reason.as_deref().unwrap_or_default()
                ))
            },
        ),
        (
            "Complexity per 1,000 code lines",
            Cell::Decimal(r.complexity.per1k),
        ),
        (
            "TODO and FIXME notes",
            Cell::Int(r.markers.items.len() as u64),
        ),
        ("Dependencies", Cell::Int(deps.dependencies.len() as u64)),
    ];
    match &r.git {
        GitResult::Ok(g) => {
            rows.push(("Commits", Cell::Int(g.total_commits)));
            rows.push(("Commits read", Cell::Int(g.commits_analysed)));
            rows.push(("Commits in the last 30 days", Cell::Int(g.last30)));
            rows.push(("First commit", text(date(g.first_commit))));
            rows.push(("Last commit", text(date(g.last_commit))));
        }
        GitResult::Skipped(reason) => {
            rows.push(("Git history", text(format!("not read: {reason}"))))
        }
    }
    for (name, left) in cut.into_iter().filter(|(_, n)| *n > 0) {
        rows.push((
            "Rows left out",
            text(format!(
                "{name}: {} rows past Excel's limit. Use {} for all of them.",
                fmt(left as u64),
                if name == "Files" {
                    "--format csv or json"
                } else {
                    "--format json"
                }
            )),
        ));
    }
    let ws = wb.worksheet_from_index(summary_index)?;
    ws.set_column_width(0, 34)?;
    ws.set_column_width(1, 60)?;
    ws.write_string_with_format(0, 0, "Measure", &s.header)?;
    ws.write_string_with_format(0, 1, "Value", &s.header)?;
    for (i, (name, value)) in rows.into_iter().enumerate() {
        let row = i as u32 + 1;
        ws.write_string(row, 0, name)?;
        match value {
            Cell::Int(v) => ws.write_number_with_format(row, 1, v as f64, &s.int)?,
            Cell::Ratio(v) => ws.write_number_with_format(row, 1, v, &s.ratio)?,
            Cell::Decimal(v) => ws.write_number_with_format(row, 1, v, &s.decimal)?,
            Cell::Text(v) => ws.write_string(row, 1, v)?,
            Cell::Bool(v) => ws.write_boolean(row, 1, v)?,
            Cell::Empty => ws,
        };
    }
    wb.save_to_buffer()
}
