/** Tokens from the house dashboard theme, light then dark, as plain custom properties. */
const LIGHT = [
  "color-scheme: light",
  "--surface: oklch(0.964 0.003 255)", "--surface-raised: #ffffff", "--surface-sunken: oklch(0.946 0.004 255)",
  "--hover: oklch(0.94 0.005 255)", "--active: oklch(0.922 0.006 255)",
  "--line: oklch(0.915 0.005 255)", "--rule: oklch(0.94 0.004 255)", "--control: oklch(0.88 0.006 255)",
  "--ink: oklch(0.2 0.008 255)", "--ink-dim: oklch(0.42 0.01 255)", "--ink-faint: oklch(0.5 0.01 255)",
  "--accent: oklch(0.55 0.19 257)", "--data: oklch(0.505 0.18 257)",
  "--pill-neutral: oklch(0.95 0.004 255)", "--pill-neutral-ink: oklch(0.4 0.01 255)",
  "--pill-data: oklch(0.955 0.02 255)", "--pill-data-ink: oklch(0.45 0.16 257)",
  "--chart-blue: oklch(0.57 0.12 255)", "--chart-orange: oklch(0.64 0.12 50)", "--chart-aqua: oklch(0.6 0.105 178)",
  "--chart-violet: oklch(0.54 0.12 295)", "--chart-neutral: oklch(0.8 0.01 255)",
  "--shadow-card: 0 1px 2px 0 rgb(15 23 42 / 0.05), 0 2px 8px -2px rgb(15 23 42 / 0.08)",
  "--shadow-pop: 0 12px 32px -8px rgb(0 0 0 / 0.18)",
].join("; ");

const DARK = [
  "color-scheme: dark",
  "--surface: oklch(0.145 0.003 255)", "--surface-raised: oklch(0.185 0.004 255)", "--surface-sunken: oklch(0.215 0.005 255)",
  "--hover: oklch(0.225 0.005 255)", "--active: oklch(0.26 0.006 255)",
  "--line: oklch(0.26 0.005 255)", "--rule: oklch(0.225 0.004 255)", "--control: oklch(0.31 0.006 255)",
  "--ink: oklch(0.94 0.003 255)", "--ink-dim: oklch(0.78 0.005 255)", "--ink-faint: oklch(0.67 0.006 255)",
  "--accent: oklch(0.56 0.19 257)", "--data: oklch(0.74 0.13 252)",
  "--pill-neutral: oklch(0.25 0.005 255)", "--pill-neutral-ink: oklch(0.86 0.004 255)",
  "--pill-data: oklch(0.26 0.05 257)", "--pill-data-ink: oklch(0.86 0.07 252)",
  "--chart-blue: oklch(0.65 0.11 255)", "--chart-orange: oklch(0.66 0.11 55)", "--chart-aqua: oklch(0.65 0.1 178)",
  "--chart-violet: oklch(0.64 0.11 295)", "--chart-neutral: oklch(0.5 0.012 255)",
  "--shadow-card: 0 1px 2px 0 rgb(0 0 0 / 0.3), 0 2px 8px -2px rgb(0 0 0 / 0.3)",
  "--shadow-pop: 0 12px 32px -8px rgb(0 0 0 / 0.5)",
].join("; ");

export const STYLES = `
:root { ${LIGHT}; }
@media (prefers-color-scheme: dark) { :root { ${DARK}; } }
:root {
  --font-sans: "Inter", ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  --font-code: "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace;
}
* { box-sizing: border-box; }
[hidden] { display: none !important; }
html { -webkit-text-size-adjust: 100%; scrollbar-width: thin; scrollbar-color: color-mix(in srgb, var(--ink) 22%, transparent) transparent; }
body {
  margin: 0; background: var(--surface); color: var(--ink);
  font-family: var(--font-sans); font-size: 14px; line-height: 20px;
  -webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale;
}
::selection { background: color-mix(in srgb, var(--data) 22%, transparent); }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.code { font-family: var(--font-code); font-feature-settings: "calt" 0; font-size: 12.5px; }
.num, .tile .value, .legend .v, .fig { font-variant-numeric: tabular-nums; }
.sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }

.side {
  position: sticky; top: 0; z-index: 20;
  display: flex; align-items: center; gap: 12px; height: 52px; padding: 0 12px;
  background: var(--surface-raised); border-bottom: 1px solid var(--line);
  overflow-x: auto; scrollbar-width: none;
}
.brand { display: flex; flex-direction: column; min-width: 0; flex-shrink: 0; max-width: 180px; }
.brand-name { font-size: 15px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.brand-tag { display: none; font-size: 12px; color: var(--ink-faint); }
.side ul { display: flex; gap: 2px; list-style: none; margin: 0; padding: 0; }
.side a {
  display: flex; align-items: center; height: 32px; padding: 0 10px; border-radius: 10px;
  color: var(--ink-dim); text-decoration: none; white-space: nowrap; font-size: 13px;
  transition: background-color 150ms, color 150ms;
}
.side a:hover { background: var(--hover); color: var(--ink); }
.side a[aria-current] { background: var(--active); color: var(--ink); font-weight: 500; }
.canvas { min-width: 0; flex: 1; }
main { padding: 16px 16px 48px; }
@media (min-width: 640px) { main { padding: 16px 24px 48px; } }
@media (min-width: 1024px) {
  .shell { display: flex; }
  .side {
    flex-direction: column; align-items: stretch; gap: 0; width: 248px; height: 100vh; flex-shrink: 0;
    padding: 0 8px 16px; border-bottom: 0; overflow-x: hidden; overflow-y: auto;
  }
  .brand { justify-content: center; height: 64px; max-width: none; padding: 0 10px; }
  .brand-tag { display: block; }
  .side ul { flex-direction: column; margin-top: 8px; }
  .side a { height: 36px; font-size: 14px; }
  main { padding: 16px 32px 40px; }
}

.page-head h1 { margin: 0; font-size: 20px; line-height: 28px; font-weight: 600; letter-spacing: -0.015em; overflow-wrap: break-word; }
.page-head .subtitle { margin: 4px 0 0; color: var(--ink-dim); overflow-wrap: break-word; }
.page-head .sep { margin: 0 8px; color: var(--ink-faint); }
@media (min-width: 640px) { .page-head h1 { font-size: 24px; line-height: 32px; } }

section { margin-top: 32px; scroll-margin-top: 68px; }
#overview { margin-top: 20px; }
@media (min-width: 1024px) { section { scroll-margin-top: 16px; } }
.section-head { margin-bottom: 12px; }
.section-head h2 { margin: 0; font-size: 15px; line-height: 22px; font-weight: 600; }
.section-head p { margin: 2px 0 0; color: var(--ink-dim); max-width: 72ch; }
.stack { display: grid; gap: 16px; min-width: 0; }
.grid2 { display: grid; gap: 16px; grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr)); }

.card { min-width: 0; padding: 16px; border-radius: 16px; background: var(--surface-raised); box-shadow: var(--shadow-card); }
@media (min-width: 640px) { .card { padding: 20px; } }
.card-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 12px; }
.card-head h3 { margin: 0; font-size: 15px; line-height: 22px; font-weight: 600; }
.card-head .meta { display: flex; flex-wrap: wrap; gap: 6px; font-size: 13px; color: var(--ink-dim); }
.gap { height: 20px; }
.caption { margin: 12px 0 0; font-size: 12px; line-height: 16px; color: var(--ink-faint); max-width: 70ch; }
.empty { margin: 0; color: var(--ink-dim); }
.dim { color: var(--ink-dim); }
.more { color: var(--ink-faint); }

.tiles { display: grid; gap: 12px; grid-template-columns: repeat(2, minmax(0, 1fr)); }
@media (min-width: 640px) { .tiles.six { grid-template-columns: repeat(3, minmax(0, 1fr)); } .tiles.four { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
@media (min-width: 1280px) { .tiles.six { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
.tile { min-width: 0; padding: 14px 16px; border-radius: 16px; background: var(--surface-raised); box-shadow: var(--shadow-card); }
.tile .label { font-size: 13px; font-weight: 500; color: var(--ink-dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.tile .value { margin-top: 4px; font-size: 20px; line-height: 32px; font-weight: 600; letter-spacing: -0.02em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.tile .note { margin-top: 2px; font-size: 12px; line-height: 16px; color: var(--ink-faint); }
@media (min-width: 640px) { .tile .value { font-size: 26px; } }

.pill {
  display: inline-flex; align-items: center; height: 22px; padding: 0 8px; border-radius: 999px;
  background: var(--pill-neutral); color: var(--pill-neutral-ink); font-size: 12px; font-weight: 500; white-space: nowrap;
}
.pill.data { background: var(--pill-data); color: var(--pill-data-ink); }
.pills { display: flex; flex-wrap: wrap; gap: 6px; }

.scroll { max-height: 560px; overflow: auto; }
.scroll-x { overflow-x: auto; }
table { width: 100%; border-collapse: collapse; font-size: 13px; }
table.wide { min-width: 640px; }
th {
  position: sticky; top: 0; z-index: 1; padding: 0 12px 10px; background: var(--surface-raised);
  text-align: left; font-size: 12px; font-weight: 400; color: var(--ink-dim); white-space: nowrap;
}
th[title] { cursor: help; }
td { padding: 8px 12px; border-top: 1px solid var(--rule); vertical-align: top; }
th:first-child, td:first-child { padding-left: 0; }
th:last-child, td:last-child { padding-right: 0; }
th.num, td.num { text-align: right; white-space: nowrap; }
.nowrap { white-space: nowrap; }
td.path { overflow-wrap: break-word; }
tbody tr { transition: background-color 150ms; }
tbody tr:hover { background: var(--hover); }
th button { all: unset; cursor: pointer; border-radius: 6px; }
th button:hover { color: var(--ink); }
th button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
th[aria-sort="ascending"] button::after { content: " \\2191"; }
th[aria-sort="descending"] button::after { content: " \\2193"; }

.filters { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
.filters input, .filters select {
  height: 36px; padding: 0 12px; border: 1px solid var(--control); border-radius: 10px;
  background: var(--surface-raised); color: var(--ink); font: inherit;
}
.filters input { flex: 1 1 240px; max-width: 360px; }
.filters select {
  appearance: none; padding-inline-end: 2rem; background-repeat: no-repeat; background-position: right 0.5rem center; background-size: 1rem;
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' fill='none' stroke='%23767b81' stroke-width='1.5' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m4 6 4 4 4-4'/%3E%3C/svg%3E");
}
.filters select option { background: var(--surface-raised); color: var(--ink); }

.c1 { background: var(--chart-blue); }
.c2 { background: var(--chart-orange); }
.c3 { background: var(--chart-aqua); }
.c4 { background: var(--chart-violet); }
.cother { background: var(--chart-neutral); }
.lcode { background: var(--chart-blue); }
.lcomment { background: var(--ink-faint); }
.lblank { background: var(--chart-neutral); }
.dot { display: inline-block; flex-shrink: 0; width: 8px; height: 8px; border-radius: 999px; margin-right: 8px; vertical-align: 1px; }

.share { display: flex; gap: 2px; height: 14px; }
.share > div { min-width: 2px; transition: opacity 150ms; }
.share > div:first-child { border-radius: 7px 0 0 7px; }
.share > div:last-child { border-radius: 0 7px 7px 0; }
.share > div:only-child { border-radius: 7px; }
.share:hover > div { opacity: 0.4; }
.share > div:hover, .share > div:focus-visible { opacity: 1; }
.legend { display: flex; flex-wrap: wrap; gap: 6px 16px; margin-top: 12px; font-size: 13px; color: var(--ink-dim); }
.legend > span { display: inline-flex; align-items: center; }
.legend .v { margin-left: 6px; color: var(--ink); }
.mix { display: flex; gap: 2px; height: 6px; min-width: 120px; margin-top: 7px; }
.mix > div { min-width: 2px; }
.mix > div:first-child { border-radius: 3px 0 0 3px; }
.mix > div:last-child { border-radius: 0 3px 3px 0; }
.mix > div:only-child { border-radius: 3px; }

.hrow { padding: 6px 0; }
.hlabel { display: flex; justify-content: space-between; gap: 12px; font-size: 13px; }
.hlabel .name { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.hbar { height: 8px; margin-top: 6px; border-radius: 4px; background: var(--chart-blue); min-width: 2px; }

.cols { position: relative; height: 200px; margin: 8px 0 0 40px; }
.cols .gridline { position: absolute; left: 0; right: 0; border-top: 1px solid var(--rule); }
.cols .gridline.base { border-top-color: var(--line); }
.cols .gridline span { position: absolute; right: 100%; transform: translateY(-50%); padding-right: 8px; color: var(--ink-faint); font-size: 11px; font-variant-numeric: tabular-nums; }
.cols .plot { position: absolute; inset: 0; display: flex; align-items: stretch; }
.cols .slot { flex: 1 1 0; display: flex; flex-direction: column; justify-content: flex-end; align-items: center; min-width: 0; border-radius: 8px 8px 0 0; }
.cols .slot:hover, .cols .slot:focus-visible { background: color-mix(in srgb, var(--ink) 6%, transparent); }
.cols .col { width: 70%; min-width: 1px; max-width: 24px; background: var(--chart-blue); border-radius: 3px 3px 0 0; }
.xlabels { display: flex; margin: 6px 0 0 40px; height: 16px; }
@media (max-width: 639px) { .xlabels .minor { visibility: hidden; } }
.xlabels span { flex: 1 1 0; min-width: 0; text-align: center; font-size: 11px; color: var(--ink-faint); white-space: nowrap; overflow: visible; }

.tree td.name { white-space: nowrap; }
.tree button.toggle { all: unset; cursor: pointer; display: inline-block; width: 16px; color: var(--ink-faint); text-align: center; }
.tree button.toggle::before { content: "\\25B8"; display: inline-block; transition: transform 150ms; }
.tree button.toggle[aria-expanded="true"]::before { transform: rotate(90deg); }
.tree button.toggle:hover { color: var(--ink); }
.tree button.toggle:focus-visible { outline: 2px solid var(--accent); border-radius: 4px; }
.tree .spacer { display: inline-block; width: 16px; }

details > summary { cursor: pointer; list-style: none; }
details > summary::-webkit-details-marker { display: none; }
details > summary::before {
  content: ""; display: inline-block; width: 6px; height: 6px; margin: 0 10px 2px 2px;
  border-right: 1.5px solid var(--ink-faint); border-bottom: 1.5px solid var(--ink-faint);
  transform: rotate(-45deg); transition: transform 150ms;
}
details[open] > summary::before { transform: rotate(45deg); }
details.quiet > summary { margin-top: 12px; font-size: 13px; color: var(--ink-dim); }
details.quiet > summary:hover { color: var(--ink); }
details.quiet[open] > summary { margin-bottom: 8px; }
details.fold > summary { font-size: 15px; font-weight: 600; }
.fold-part { margin-top: 20px; }
.fold-part h3 { margin: 0 0 8px; font-size: 13px; font-weight: 600; }

#tip {
  position: fixed; z-index: 30; pointer-events: none; max-width: 360px; padding: 8px 10px;
  border: 1px solid var(--line); border-radius: 10px; background: var(--surface-raised); box-shadow: var(--shadow-pop);
  color: var(--ink); font-size: 12px; line-height: 16px;
}
footer { margin-top: 40px; color: var(--ink-faint); font-size: 12px; }
@media (prefers-reduced-motion: reduce) { * { transition-duration: 0ms !important; } }
`;
