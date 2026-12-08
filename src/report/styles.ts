const LIGHT = [
  "color-scheme: light", "--page: #f9f9f9", "--surface: #ffffff", "--ink: #191919", "--ink-2: #666666",
  "--grid: #e7e7e7", "--axis: #c2c2c2", "--ring: rgba(11, 11, 11, 0.10)", "--hover: rgba(11, 11, 11, 0.04)",
  "--s1: #257de0", "--s2: #f47230", "--s3: #00b894", "--s4: #f2a600", "--s5: #ee7fac",
  "--other: #d6d6d6", "--other-ink: #0b0b0b",
].join("; ");

const DARK = [
  "color-scheme: dark", "--page: #0b0b0b", "--surface: #191919", "--ink: #efefef", "--ink-2: #9c9c9c",
  "--grid: #303030", "--axis: #474747", "--ring: rgba(255, 255, 255, 0.10)", "--hover: rgba(255, 255, 255, 0.05)",
  "--s1: #338ced", "--s2: #e76624", "--s3: #00a888", "--s4: #d28e05", "--s5: #e24d8b",
  "--other: #454545", "--other-ink: #ffffff",
].join("; ");

export const STYLES = `
:root { ${LIGHT}; }
@media (prefers-color-scheme: dark) { :root { ${DARK}; } }
* { box-sizing: border-box; }
[hidden] { display: none !important; }
body {
  margin: 0;
  background: var(--page);
  color: var(--ink);
  font: 14px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif;
}
header.top { padding: 32px 32px 8px; max-width: 1240px; margin: 0 auto; }
header.top h1 { margin: 0 0 4px; font-size: 24px; font-weight: 600; }
header.top p { margin: 0; color: var(--ink-2); }
nav.sections {
  position: sticky; top: 0; z-index: 5;
  background: var(--page);
  border-bottom: 1px solid var(--grid);
}
nav.sections ul {
  list-style: none; margin: 0 auto; padding: 8px 32px; max-width: 1240px;
  display: flex; flex-wrap: wrap; gap: 4px 16px;
}
nav.sections a { color: var(--ink-2); text-decoration: none; }
nav.sections a:hover { color: var(--ink); }
main { max-width: 1240px; margin: 0 auto; padding: 16px 32px 64px; }
section { margin-top: 32px; scroll-margin-top: 56px; }
section > h2 { font-size: 18px; font-weight: 600; margin: 0 0 4px; }
section > p.sub { margin: 0 0 12px; color: var(--ink-2); }
.card {
  background: var(--surface);
  border-radius: 8px;
  box-shadow: 0 0 0 1px var(--ring);
  padding: 20px;
  margin-top: 12px;
  overflow-x: auto;
}
.card h3 { margin: 0 0 12px; font-size: 14px; font-weight: 600; }
.card p.note { color: var(--ink-2); margin: 8px 0 0; }
.grid2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(420px, 1fr)); gap: 12px; }
.grid2 > .card { margin-top: 0; }
.tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 12px; }
.tile { background: var(--surface); border-radius: 8px; box-shadow: 0 0 0 1px var(--ring); padding: 16px; }
.tile .label { color: var(--ink-2); font-size: 13px; }
.tile .value { font-size: 24px; font-weight: 600; margin-top: 2px; }
.tile .detail { color: var(--ink-2); font-size: 12px; margin-top: 2px; }
.muted { color: var(--ink-2); }
code, .mono { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12.5px; }

table { border-collapse: collapse; width: 100%; font-variant-numeric: tabular-nums; }
th, td { text-align: left; padding: 6px 10px; border-bottom: 1px solid var(--grid); vertical-align: top; }
th { font-weight: 600; color: var(--ink-2); font-size: 12.5px; white-space: nowrap; position: sticky; top: 0; background: var(--surface); }
td.num, th.num { text-align: right; white-space: nowrap; }
td.path { word-break: break-all; }
td.nowrap { white-space: nowrap; }
tbody tr:hover { background: var(--hover); }
th button { all: unset; cursor: pointer; }
th button:focus-visible { outline: 2px solid var(--s1); outline-offset: 2px; }
th[aria-sort="ascending"] button::after { content: " \\2191"; }
th[aria-sort="descending"] button::after { content: " \\2193"; }
.scroll { max-height: 560px; overflow: auto; }
.filters { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
.filters input, .filters select {
  font: inherit; color: var(--ink); background: var(--surface);
  border: 1px solid var(--axis); border-radius: 6px; padding: 6px 10px;
}
.filters input { min-width: 260px; }

.swatch { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 6px; vertical-align: baseline; }
.legend { display: flex; flex-wrap: wrap; gap: 4px 16px; margin-top: 10px; color: var(--ink-2); font-size: 13px; }
.segbar { display: flex; gap: 2px; height: 28px; }
.segbar > div {
  border-radius: 4px; color: #ffffff; font-size: 12px; font-weight: 600;
  display: flex; align-items: center; padding-left: 8px; white-space: nowrap; min-width: 2px;
}
.thinbar { display: flex; gap: 2px; height: 8px; min-width: 120px; }
.thinbar > div { border-radius: 4px; min-width: 2px; }
.c1 { background: var(--s1); }
.c2 { background: var(--s2); }
.c3 { background: var(--s3); }
.c4 { background: var(--s4); color: #0b0b0b !important; }
.c5 { background: var(--s5); }
.cother { background: var(--other); color: var(--other-ink) !important; }

.bars { display: grid; grid-template-columns: minmax(80px, max-content) 1fr max-content; gap: 6px 12px; align-items: center; }
.bars .name { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 260px; }
.bars .track { border-left: 1px solid var(--axis); height: 20px; display: flex; align-items: center; }
.bars .bar { height: 12px; background: var(--s1); border-radius: 0 4px 4px 0; min-width: 1px; }
.bars .val { text-align: right; color: var(--ink-2); font-variant-numeric: tabular-nums; }

.cols { position: relative; height: 200px; margin: 20px 0 0 48px; }
.cols .gridline { position: absolute; left: 0; right: 0; border-top: 1px solid var(--grid); }
.cols .gridline.base { border-top-color: var(--axis); }
.cols .gridline span { position: absolute; right: 100%; transform: translateY(-50%); padding-right: 8px; color: var(--ink-2); font-size: 11px; font-variant-numeric: tabular-nums; }
.cols .plot { position: absolute; inset: 0; display: flex; gap: 2px; align-items: stretch; }
.cols .slot { flex: 1 1 0; display: flex; flex-direction: column; justify-content: flex-end; align-items: center; min-width: 0; }
.cols .slot:hover { background: var(--hover); }
.cols .col { position: relative; width: 100%; max-width: 24px; background: var(--s1); border-radius: 4px 4px 0 0; }
.cols .cap { position: absolute; bottom: 100%; left: 50%; transform: translateX(-50%); padding-bottom: 2px; font-size: 11px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }
.xlabels { display: flex; gap: 2px; margin-left: 48px; margin-top: 4px; height: 18px; }
.xlabels span { flex: 1 1 0; min-width: 0; text-align: center; font-size: 11px; color: var(--ink-2); white-space: nowrap; overflow: visible; }

.tree td.name { white-space: nowrap; }
.tree button.toggle { all: unset; cursor: pointer; width: 16px; display: inline-block; color: var(--ink-2); }
.tree button.toggle::before { content: "\\25B8"; }
.tree button.toggle[aria-expanded="true"]::before { content: "\\25BE"; }
.tree button.toggle:focus-visible { outline: 2px solid var(--s1); }
.tree .spacer { display: inline-block; width: 16px; }

details summary { cursor: pointer; color: var(--ink-2); margin-top: 12px; }
#tip {
  position: fixed; z-index: 10; pointer-events: none;
  background: var(--ink); color: var(--surface);
  padding: 6px 8px; border-radius: 6px; font-size: 12px; max-width: 360px;
}
footer { color: var(--ink-2); text-align: center; padding: 24px; font-size: 12px; }
`;
