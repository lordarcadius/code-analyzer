use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str, TextStr};

use super::summary::{Block, Item, Kind, Summary, Table, summarise};
use crate::report::format::fmt;
use crate::types::Report;

const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 48.0;
const WIDTH: f32 = PAGE_W - 2.0 * MARGIN;
const TOP: f32 = PAGE_H - MARGIN;
/// The lowest line body text may use; the footer sits below it.
const BOTTOM: f32 = MARGIN + 18.0;
const BODY: f32 = 9.5;
const SMALL: f32 = 8.5;
const PAD: f32 = 4.0;
const ROW: f32 = 14.0;
const BLUE: [f32; 3] = [0.12, 0.31, 0.85];
const AMBER: [f32; 3] = [0.70, 0.40, 0.0];
const INK: f32 = 0.12;
const DIM: f32 = 0.42;
const RULE: f32 = 0.86;
const HEAD_FILL: f32 = 0.95;
const CREDIT: &str = "Made by Vipul Kumar Jha \u{b7} github.com/lordarcadius \u{b7} vipuljha.com";

/// Advance widths of Helvetica for ASCII 32 to 126, in thousandths of the font size.
const REGULAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
/// The same for Helvetica-Bold.
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

#[derive(Clone, Copy)]
enum Font {
    Regular,
    Bold,
}

impl Font {
    fn name(self) -> Name<'static> {
        match self {
            Font::Regular => Name(b"F1"),
            Font::Bold => Name(b"F2"),
        }
    }
}

/// Text in WinAnsiEncoding, the encoding of the built-in fonts; characters outside it become `?`.
fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            ' '..='~' | '\u{a0}'..='\u{ff}' => c as u8,
            '\u{2026}' => 0x85,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201c}' => 0x93,
            '\u{201d}' => 0x94,
            '\u{2022}' => 0x95,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{20ac}' => 0x80,
            '\t' => b' ',
            _ => b'?',
        })
        .collect()
}

fn width(text: &[u8], font: Font, size: f32) -> f32 {
    let table = match font {
        Font::Regular => &REGULAR,
        Font::Bold => &BOLD,
    };
    let units: u32 = text
        .iter()
        .map(|&b| match b {
            32..=126 => u32::from(table[usize::from(b - 32)]),
            0x85 => 1000,
            _ => 556,
        })
        .sum();
    units as f32 * size / 1000.0
}

/// Shortens text to fit `max` with an ellipsis: paths lose their start, other text its end.
fn fit(text: &[u8], font: Font, size: f32, max: f32, keep_end: bool) -> Vec<u8> {
    if width(text, font, size) <= max {
        return text.to_vec();
    }
    let room = max - width(&[0x85], font, size);
    let mut kept = 0;
    let mut used = 0.0;
    let order: Box<dyn Iterator<Item = &u8>> = if keep_end {
        Box::new(text.iter().rev())
    } else {
        Box::new(text.iter())
    };
    for &b in order {
        let w = width(&[b], font, size);
        if used + w > room {
            break;
        }
        used += w;
        kept += 1;
    }
    if keep_end {
        [&[0x85][..], &text[text.len() - kept..]].concat()
    } else {
        [&text[..kept], &[0x85][..]].concat()
    }
}

/// Breaks text into lines no wider than `max`; a word longer than a line is split.
fn wrap(text: &[u8], font: Font, size: f32, first: f32, rest: f32) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    let mut line: Vec<u8> = Vec::new();
    let max = |lines: &Vec<Vec<u8>>| if lines.is_empty() { first } else { rest };
    for word in text.split(|&b| b == b' ').filter(|w| !w.is_empty()) {
        let candidate = if line.is_empty() {
            word.to_vec()
        } else {
            [&line[..], b" ", word].concat()
        };
        if width(&candidate, font, size) <= max(&lines) {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        let mut rest_of_word = word;
        while width(rest_of_word, font, size) > max(&lines) {
            let mut n = 1;
            while n < rest_of_word.len() && width(&rest_of_word[..=n], font, size) <= max(&lines) {
                n += 1;
            }
            lines.push(rest_of_word[..n].to_vec());
            rest_of_word = &rest_of_word[n..];
        }
        line = rest_of_word.to_vec();
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

struct Layout {
    pages: Vec<Content>,
    y: f32,
}

impl Layout {
    fn page(&mut self) -> &mut Content {
        self.pages.last_mut().expect("a page is open")
    }

    fn new_page(&mut self) {
        self.pages.push(Content::new());
        self.y = TOP;
    }

    /// Starts a new page unless `height` more points fit on this one.
    fn room(&mut self, height: f32) -> bool {
        if self.y - height < BOTTOM {
            self.new_page();
            return false;
        }
        true
    }

    fn text(&mut self, x: f32, y: f32, font: Font, size: f32, color: [f32; 3], text: &[u8]) {
        let c = self.page();
        c.set_fill_rgb(color[0], color[1], color[2]);
        c.begin_text();
        c.set_font(font.name(), size);
        c.next_line(x, y);
        c.show(Str(text));
        c.end_text();
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        let c = self.page();
        c.set_fill_gray(gray);
        c.rect(x, y, w, h);
        c.fill_nonzero();
    }

    fn rule(&mut self, y: f32, w: f32) {
        let c = self.page();
        c.set_stroke_gray(RULE);
        c.set_line_width(0.5);
        c.move_to(MARGIN, y);
        c.line_to(MARGIN + w, y);
        c.stroke();
    }

    /// A wrapped paragraph; `lead` is bold text in its own color before the first word.
    fn paragraph(&mut self, lead: Option<(&[u8], [f32; 3])>, text: &str, size: f32, indent: f32) {
        let line_h = size * 1.4;
        let lead_w = lead.map_or(0.0, |(l, _)| width(l, Font::Bold, size) + size * 0.3);
        let lines = wrap(
            &encode(text),
            Font::Regular,
            size,
            WIDTH - indent - lead_w,
            WIDTH - indent,
        );
        for (i, line) in lines.iter().enumerate() {
            self.room(line_h);
            self.y -= line_h;
            let mut x = MARGIN + indent;
            if i == 0
                && let Some((l, color)) = lead
            {
                self.text(x, self.y, Font::Bold, size, color, l);
                x += lead_w;
            }
            self.text(x, self.y, Font::Regular, size, [INK; 3], line);
        }
    }

    fn items(&mut self, items: &[Item]) {
        for item in items {
            let lead: Vec<u8> = if item.label.is_empty() {
                encode("\u{2022}")
            } else {
                encode(&format!("{}:", item.label))
            };
            let color = match item.label {
                "Warning" => AMBER,
                "" => [INK; 3],
                _ => BLUE,
            };
            self.paragraph(Some((&lead, color)), &item.text, BODY, 0.0);
            for path in &item.paths {
                self.room(SMALL * 1.4);
                self.y -= SMALL * 1.4;
                let shown = fit(&encode(path), Font::Regular, SMALL, WIDTH - 16.0, true);
                self.text(
                    MARGIN + 16.0,
                    self.y,
                    Font::Regular,
                    SMALL,
                    [DIM; 3],
                    &shown,
                );
            }
            self.y -= 3.0;
        }
    }

    fn table_header(&mut self, t: &Table, widths: &[f32]) {
        self.y -= ROW;
        self.rect(MARGIN, self.y - 4.0, widths.iter().sum(), ROW, HEAD_FILL);
        let mut x = MARGIN;
        for ((title, kind), w) in t.columns.iter().zip(widths) {
            let text = encode(title);
            let left = if *kind == Kind::Number {
                x + w - PAD - width(&text, Font::Bold, SMALL)
            } else {
                x + PAD
            };
            self.text(left, self.y, Font::Bold, SMALL, [INK; 3], &text);
            x += w;
        }
    }

    fn table(&mut self, t: &Table) {
        let natural: Vec<f32> = t
            .columns
            .iter()
            .enumerate()
            .map(|(i, (title, _))| {
                t.rows
                    .iter()
                    .map(|r| width(&encode(&r[i]), Font::Regular, SMALL))
                    .fold(width(&encode(title), Font::Bold, SMALL), f32::max)
                    + 2.0 * PAD
            })
            .collect();
        let numbers: f32 = t
            .columns
            .iter()
            .zip(&natural)
            .filter(|((_, k), _)| *k == Kind::Number)
            .map(|(_, w)| w)
            .sum();
        let others: f32 = natural.iter().sum::<f32>() - numbers;
        let has_path = t.columns.iter().any(|(_, k)| *k == Kind::Path);
        let scale = if others > 0.0 && (has_path || numbers + others > WIDTH) {
            (WIDTH - numbers) / others
        } else {
            1.0
        };
        let widths: Vec<f32> = t
            .columns
            .iter()
            .zip(&natural)
            .map(|((_, k), w)| if *k == Kind::Number { *w } else { w * scale })
            .collect();

        self.room(ROW * 3.0);
        self.table_header(t, &widths);
        for row in &t.rows {
            if !self.room(ROW) {
                self.table_header(t, &widths);
            }
            self.y -= ROW;
            let mut x = MARGIN;
            for ((value, (_, kind)), w) in row.iter().zip(&t.columns).zip(&widths) {
                let text = fit(
                    &encode(value),
                    Font::Regular,
                    SMALL,
                    w - 2.0 * PAD,
                    *kind == Kind::Path,
                );
                let left = if *kind == Kind::Number {
                    x + w - PAD - width(&text, Font::Regular, SMALL)
                } else {
                    x + PAD
                };
                self.text(left, self.y, Font::Regular, SMALL, [INK; 3], &text);
                x += w;
            }
            self.rule(self.y - 4.0, widths.iter().sum());
        }
        if t.total > t.rows.len() {
            self.y -= 3.0;
            self.paragraph(
                None,
                &format!(
                    "Showing {} of {}. Full data: --format json.",
                    fmt(t.rows.len() as u64),
                    fmt(t.total as u64)
                ),
                SMALL,
                0.0,
            );
        }
        self.y -= 6.0;
    }
}

/// The summary as an A4 PDF with the built-in Helvetica fonts, so nothing is embedded.
pub fn render(r: &Report) -> Vec<u8> {
    let Summary {
        title,
        facts,
        blocks,
    } = summarise(r);
    let mut l = Layout {
        pages: Vec::new(),
        y: TOP,
    };
    l.new_page();
    l.y -= 18.0;
    let heading = fit(&encode(&title), Font::Bold, 18.0, WIDTH, false);
    l.text(MARGIN, l.y, Font::Bold, 18.0, BLUE, &heading);
    l.y -= 4.0;
    l.paragraph(None, &facts.join(" \u{b7} "), SMALL, 0.0);
    for block in &blocks {
        match block {
            Block::Heading(h) => {
                l.room(40.0);
                l.y -= 26.0;
                l.text(MARGIN, l.y, Font::Bold, 13.0, BLUE, &encode(h));
                l.y -= 4.0;
            }
            Block::Text(t) => {
                l.paragraph(None, t, BODY, 0.0);
                l.y -= 4.0;
            }
            Block::Items(items) => l.items(items),
            Block::Table(t) => l.table(t),
        }
    }

    let count = l.pages.len();
    for (i, page) in l.pages.iter_mut().enumerate() {
        let number = encode(&format!("Page {} of {count}", i + 1));
        page.set_fill_gray(DIM);
        page.begin_text();
        page.set_font(Font::Regular.name(), 7.5);
        page.next_line(MARGIN, MARGIN);
        page.show(Str(&encode(CREDIT)));
        page.end_text();
        page.begin_text();
        page.set_font(Font::Regular.name(), 7.5);
        page.next_line(MARGIN + WIDTH - width(&number, Font::Regular, 7.5), MARGIN);
        page.show(Str(&number));
        page.end_text();
    }

    let mut pdf = Pdf::new();
    let catalog = Ref::new(1);
    let tree = Ref::new(2);
    let regular = Ref::new(3);
    let bold = Ref::new(4);
    let info = Ref::new(5);
    let page_ref = |i: usize| Ref::new(6 + 2 * i as i32);
    let content_ref = |i: usize| Ref::new(7 + 2 * i as i32);
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids((0..count).map(page_ref))
        .count(count as i32);
    pdf.document_info(info)
        .title(TextStr(&title))
        .producer(TextStr(&format!("{} {}", r.meta.tool, r.meta.version)));
    pdf.type1_font(regular)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(bold)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    for (i, content) in l.pages.into_iter().enumerate() {
        let mut page = pdf.page(page_ref(i));
        page.media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H));
        page.parent(tree);
        page.contents(content_ref(i));
        page.resources()
            .fonts()
            .pair(Font::Regular.name(), regular)
            .pair(Font::Bold.name(), bold);
        drop(page);
        pdf.stream(content_ref(i), &content.finish());
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_win_ansi_and_measures_helvetica() {
        assert_eq!(encode("a\u{b7}\u{2026}\u{4e2d}"), [b'a', 0xb7, 0x85, b'?']);
        assert_eq!(width(b"ii", Font::Regular, 10.0), 4.44);
        assert_eq!(width(b"W", Font::Bold, 1000.0), 944.0);
    }

    #[test]
    fn shortens_paths_from_the_start_and_text_from_the_end() {
        let path = b"src/deeply/nested/file.rs";
        let max = width(b"nested/file.rs", Font::Regular, 10.0);
        let short = fit(path, Font::Regular, 10.0, max, true);
        assert!(short.starts_with(&[0x85]) && short.ends_with(b"file.rs"));
        let text = fit(
            b"a long note that does not fit",
            Font::Regular,
            10.0,
            max,
            false,
        );
        assert!(text.starts_with(b"a l") && text.ends_with(&[0x85]));
    }

    #[test]
    fn wraps_on_spaces_and_splits_a_word_longer_than_a_line() {
        let w = width(b"aaaa", Font::Regular, 10.0);
        assert_eq!(
            wrap(b"aa aa aaaaaa", Font::Regular, 10.0, w + 1.0, w + 1.0),
            [
                b"aa".to_vec(),
                b"aa".to_vec(),
                b"aaaa".to_vec(),
                b"aa".to_vec()
            ]
        );
    }
}
