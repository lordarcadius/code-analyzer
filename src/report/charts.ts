import { compact, esc } from "./format";

/** Four house hues, blue, orange, aqua and violet: in any order, magenta lands too close to a neighbour to tell apart. */
export const SLOT_COUNT = 4;
const FOCUSABLE_MAX_SLOTS = 40;

export interface Part {
  label: string;
  value: number;
  cls: string;
  tip: string;
}

/** Gives the first SLOT_COUNT names fixed colour classes c1..c4; every other name shares "cother". */
export function colourClasses(names: string[]): (name: string) => string {
  const slots = new Map(names.slice(0, SLOT_COUNT).map((n, i) => [n, `c${i + 1}`]));
  return (name) => slots.get(name) ?? "cother";
}

/** Legend entries with an optional figure after the name, printed in ink beside the coloured dot. */
export function legend(items: { label: string; cls: string; value?: string }[]): string {
  const entries = items.map((i) => `<span><span class="dot ${i.cls}"></span>${esc(i.label)}${i.value ? `<span class="v">${esc(i.value)}</span>` : ""}</span>`);
  return `<div class="legend">${entries.join("")}</div>`;
}

/** One bar split into parts of a whole; figures live in the legend and the tooltips, never inside the bar. */
export function shareBar(parts: Part[], ariaLabel: string): string {
  const blocks = parts
    .filter((p) => p.value > 0)
    .map((p) => `<div class="${p.cls}" style="flex:${p.value} 1 0" data-tip="${esc(p.tip)}" tabindex="0" aria-label="${esc(p.tip)}"></div>`)
    .join("");
  return `<div class="share" role="img" aria-label="${esc(ariaLabel)}">${blocks}</div>`;
}

export function mixBar(parts: Part[]): string {
  const blocks = parts
    .filter((p) => p.value > 0)
    .map((p) => `<div class="${p.cls}" style="flex:${p.value} 1 0" data-tip="${esc(p.tip)}"></div>`)
    .join("");
  return `<div class="mix">${blocks}</div>`;
}

/** Ranked bars in one hue: the name and its figure on one line, the bar under them, scaled to the largest value. */
export function rankedBars(rows: { label: string; value: number; display: string; tip: string }[]): string {
  const max = Math.max(1, ...rows.map((r) => r.value));
  const cells = rows
    .map(
      (r) =>
        `<div class="hrow" data-tip="${esc(r.tip)}"><div class="hlabel"><span class="name" title="${esc(r.label)}">${esc(r.label)}</span><span class="fig">${esc(r.display)}</span></div>` +
        `<div class="hbar" style="width:${((r.value / max) * 100).toFixed(2)}%"></div></div>`,
    )
    .join("");
  return `<div class="hbars">${cells}</div>`;
}

function niceStep(raw: number): number {
  const p = 10 ** Math.floor(Math.log10(raw));
  const f = raw / p;
  return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p;
}

/**
 * Column chart in one hue with hairline gridlines at round ticks.
 * - The whole slot is the hover target, so thin columns stay easy to hit.
 * - A "minor" label hides on phones, so the labels left there do not overlap.
 */
export function columns(bins: { label: string; value: number; tip: string; showLabel: boolean; minor?: boolean }[]): string {
  const max = Math.max(1, ...bins.map((b) => b.value));
  const step = niceStep(max / 4);
  const top = Math.ceil(max / step) * step;
  const grid: string[] = [];
  for (let t = 0; t <= top; t += step) {
    const y = 100 - (t / top) * 100;
    grid.push(`<div class="gridline${t === 0 ? " base" : ""}" style="top:${y}%"><span>${compact(t)}</span></div>`);
  }
  const focusable = bins.length <= FOCUSABLE_MAX_SLOTS ? ' tabindex="0"' : "";
  const slots = bins
    .map((b) => {
      let h = (b.value / top) * 100;
      if (b.value > 0 && h < 0.5) h = 0.5;
      return `<div class="slot" data-tip="${esc(b.tip)}" aria-label="${esc(b.tip)}"${focusable}><div class="col" style="height:${h.toFixed(2)}%"></div></div>`;
    })
    .join("");
  const labels = bins.map((b) => (b.showLabel ? `<span${b.minor ? ' class="minor"' : ""}>${esc(b.label)}</span>` : "<span></span>")).join("");
  return `<div class="cols">${grid.join("")}<div class="plot">${slots}</div></div><div class="xlabels">${labels}</div>`;
}
