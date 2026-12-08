import { compact, esc, ratio } from "./format";

export const SLOT_COUNT = 5;
const INSIDE_LABEL_MIN_SHARE = 0.07;
const FOCUSABLE_MAX_SLOTS = 40;

export interface Part {
  label: string;
  value: number;
  cls: string;
  tip: string;
}

/** Gives the first SLOT_COUNT names fixed colour classes c1..c5; every other name shares "cother". */
export function colourClasses(names: string[]): (name: string) => string {
  const slots = new Map(names.slice(0, SLOT_COUNT).map((n, i) => [n, `c${i + 1}`]));
  return (name) => slots.get(name) ?? "cother";
}

export function legend(items: { label: string; cls: string }[]): string {
  return `<div class="legend">${items.map((i) => `<span><span class="swatch ${i.cls}"></span>${esc(i.label)}</span>`).join("")}</div>`;
}

/** Tall bar of one whole split into parts; a part's share is printed inside only when the block is wide enough. */
export function segmentedBar(parts: Part[], total: number, ariaLabel: string): string {
  const blocks = parts
    .filter((p) => p.value > 0)
    .map((p) => {
      const share = ratio(p.value, total);
      const text = share >= INSIDE_LABEL_MIN_SHARE ? `${Math.round(share * 100)}%` : "";
      return `<div class="${p.cls}" style="flex:${p.value} 1 0" data-tip="${esc(p.tip)}" tabindex="0" aria-label="${esc(p.tip)}">${text}</div>`;
    })
    .join("");
  return `<div class="segbar" role="img" aria-label="${esc(ariaLabel)}">${blocks}</div>`;
}

export function thinBar(parts: Part[]): string {
  const blocks = parts
    .filter((p) => p.value > 0)
    .map((p) => `<div class="${p.cls}" style="flex:${p.value} 1 0" data-tip="${esc(p.tip)}"></div>`)
    .join("");
  return `<div class="thinbar">${blocks}</div>`;
}

/** Ranked horizontal bars in one hue from a shared baseline, value printed at the tip. */
export function rankedBars(rows: { label: string; value: number; display: string; tip: string }[]): string {
  const max = Math.max(1, ...rows.map((r) => r.value));
  const cells = rows
    .map(
      (r) =>
        `<div class="name" title="${esc(r.label)}">${esc(r.label)}</div>` +
        `<div class="track" data-tip="${esc(r.tip)}"><div class="bar" style="width:${((r.value / max) * 100).toFixed(2)}%"></div></div>` +
        `<div class="val">${esc(r.display)}</div>`,
    )
    .join("");
  return `<div class="bars">${cells}</div>`;
}

function niceStep(raw: number): number {
  const p = 10 ** Math.floor(Math.log10(raw));
  const f = raw / p;
  return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p;
}

/**
 * Column chart in one hue with hairline gridlines at round ticks.
 * - The whole slot is the hover target, so thin columns stay easy to hit.
 * - `caps` prints each value on its column; use it only for a few columns.
 */
export function columns(bins: { label: string; value: number; tip: string; showLabel: boolean }[], caps: boolean): string {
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
      const cap = caps ? `<span class="cap">${compact(b.value)}</span>` : "";
      return `<div class="slot" data-tip="${esc(b.tip)}" aria-label="${esc(b.tip)}"${focusable}><div class="col" style="height:${h.toFixed(2)}%">${cap}</div></div>`;
    })
    .join("");
  const labels = bins.map((b) => `<span>${b.showLabel ? esc(b.label) : ""}</span>`).join("");
  return `<div class="cols">${grid.join("")}<div class="plot">${slots}</div></div><div class="xlabels">${labels}</div>`;
}
