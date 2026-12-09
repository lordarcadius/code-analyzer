use super::format::{compact, esc};
use crate::js;

/// Four house hues, blue, orange, aqua and violet: in any order, magenta lands too close to a neighbour to tell apart.
pub const SLOT_COUNT: usize = 4;
const SLOT_CLASSES: [&str; SLOT_COUNT] = ["c1", "c2", "c3", "c4"];
const FOCUSABLE_MAX_SLOTS: usize = 40;

pub struct Part {
    pub label: &'static str,
    pub value: u64,
    pub cls: &'static str,
    pub tip: String,
}

pub struct LegendItem {
    pub label: &'static str,
    pub cls: &'static str,
    pub value: Option<String>,
}

pub struct RankedRow {
    pub label: String,
    pub value: u64,
    pub display: String,
    pub tip: String,
}

pub struct Bin {
    pub label: String,
    pub value: u64,
    pub tip: String,
    pub show_label: bool,
    /// Hidden on phones, so the labels left there do not overlap.
    pub minor: bool,
}

/// The first SLOT_COUNT names get fixed colour classes c1..c4; every other name shares "cother".
pub fn colour_class(slot_names: &[&str], name: &str) -> &'static str {
    slot_names
        .iter()
        .take(SLOT_COUNT)
        .position(|n| *n == name)
        .map_or("cother", |i| SLOT_CLASSES[i])
}

/// Legend entries with an optional figure after the name, printed in ink beside the coloured dot.
pub fn legend(items: &[LegendItem]) -> String {
    let entries: String = items
        .iter()
        .map(|i| {
            let value = i
                .value
                .as_deref()
                .filter(|v| !v.is_empty())
                .map(|v| format!(r#"<span class="v">{}</span>"#, esc(v)))
                .unwrap_or_default();
            format!(
                r#"<span><span class="dot {}"></span>{}{value}</span>"#,
                i.cls,
                esc(i.label)
            )
        })
        .collect();
    format!(r#"<div class="legend">{entries}</div>"#)
}

/// One bar split into parts of a whole; figures live in the legend and the tooltips, never inside the bar.
pub fn share_bar(parts: &[Part], aria_label: &str) -> String {
    let blocks: String = parts
        .iter()
        .filter(|p| p.value > 0)
        .map(|p| format!(r#"<div class="{}" style="flex:{} 1 0" data-tip="{tip}" tabindex="0" aria-label="{tip}"></div>"#, p.cls, p.value, tip = esc(&p.tip)))
        .collect();
    format!(
        r#"<div class="share" role="img" aria-label="{}">{blocks}</div>"#,
        esc(aria_label)
    )
}

pub fn mix_bar(parts: &[Part]) -> String {
    let blocks: String = parts
        .iter()
        .filter(|p| p.value > 0)
        .map(|p| {
            format!(
                r#"<div class="{}" style="flex:{} 1 0" data-tip="{}"></div>"#,
                p.cls,
                p.value,
                esc(&p.tip)
            )
        })
        .collect();
    format!(r#"<div class="mix">{blocks}</div>"#)
}

/// Ranked bars in one hue: the name and its figure on one line, the bar under them, scaled to the largest value.
pub fn ranked_bars(rows: &[RankedRow]) -> String {
    let max = rows.iter().map(|r| r.value).max().unwrap_or(0).max(1) as f64;
    let cells: String = rows
        .iter()
        .map(|r| {
            format!(
                r#"<div class="hrow" data-tip="{}"><div class="hlabel"><span class="name" title="{label}">{label}</span><span class="fig">{}</span></div><div class="hbar" style="width:{}%"></div></div>"#,
                esc(&r.tip),
                esc(&r.display),
                js::to_fixed(r.value as f64 / max * 100.0, 2),
                label = esc(&r.label),
            )
        })
        .collect();
    format!(r#"<div class="hbars">{cells}</div>"#)
}

fn nice_step(raw: f64) -> f64 {
    let p = 10f64.powi(raw.log10().floor() as i32);
    let f = raw / p;
    (if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 5.0 {
        5.0
    } else {
        10.0
    }) * p
}

/// Column chart in one hue with hairline gridlines at round ticks.
/// - The whole slot is the hover target, so thin columns stay easy to hit.
pub fn columns(bins: &[Bin]) -> String {
    let max = bins.iter().map(|b| b.value).max().unwrap_or(0).max(1) as f64;
    let step = nice_step(max / 4.0);
    let top = (max / step).ceil() * step;
    let mut grid = String::new();
    let mut t = 0.0;
    while t <= top {
        let y = 100.0 - (t / top) * 100.0;
        let base = if t == 0.0 { " base" } else { "" };
        grid.push_str(&format!(
            r#"<div class="gridline{base}" style="top:{}%"><span>{}</span></div>"#,
            js::number(y),
            compact(t)
        ));
        t += step;
    }
    let focusable = if bins.len() <= FOCUSABLE_MAX_SLOTS {
        r#" tabindex="0""#
    } else {
        ""
    };
    let slots: String = bins
        .iter()
        .map(|b| {
            let mut h = (b.value as f64 / top) * 100.0;
            if b.value > 0 && h < 0.5 {
                h = 0.5;
            }
            format!(r#"<div class="slot" data-tip="{tip}" aria-label="{tip}"{focusable}><div class="col" style="height:{}%"></div></div>"#, js::to_fixed(h, 2), tip = esc(&b.tip))
        })
        .collect();
    let labels: String = bins
        .iter()
        .map(|b| match (b.show_label, b.minor) {
            (true, true) => format!(r#"<span class="minor">{}</span>"#, esc(&b.label)),
            (true, false) => format!("<span>{}</span>", esc(&b.label)),
            (false, _) => "<span></span>".into(),
        })
        .collect();
    format!(
        r#"<div class="cols">{grid}<div class="plot">{slots}</div></div><div class="xlabels">{labels}</div>"#
    )
}
