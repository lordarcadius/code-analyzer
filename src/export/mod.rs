mod csv;
mod markdown;
mod pdf;
mod summary;
mod xlsx;

use std::io::{self, Write};

use crate::js;
use crate::report::render_html;
use crate::types::Report;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Html,
    Json,
    Md,
    Csv,
    Xlsx,
    Pdf,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Html,
        Format::Json,
        Format::Md,
        Format::Csv,
        Format::Xlsx,
        Format::Pdf,
    ];

    /// The name `--format` takes, which is also the file extension.
    pub fn name(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Json => "json",
            Format::Md => "md",
            Format::Csv => "csv",
            Format::Xlsx => "xlsx",
            Format::Pdf => "pdf",
        }
    }

    pub fn from_name(name: &str) -> Option<Format> {
        Format::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(name))
    }

    /// The label of its line in the summary.
    pub fn label(self) -> &'static str {
        match self {
            Format::Html => "Report",
            Format::Json => "JSON",
            Format::Md => "Markdown",
            Format::Csv => "CSV",
            Format::Xlsx => "Excel",
            Format::Pdf => "PDF",
        }
    }

    /// Text formats can go to standard output.
    pub fn is_text(self) -> bool {
        !matches!(self, Format::Xlsx | Format::Pdf)
    }
}

pub fn write(format: Format, r: &Report, w: &mut dyn Write) -> io::Result<()> {
    match format {
        Format::Html => w.write_all(render_html(r).as_bytes()),
        Format::Json => js::write_pretty(&mut *w, r),
        Format::Md => w.write_all(markdown::render(r).as_bytes()),
        Format::Csv => csv::write(r, w),
        Format::Xlsx => w.write_all(&xlsx::render(r).map_err(io::Error::other)?),
        Format::Pdf => w.write_all(&pdf::render(r)),
    }
}
