import type { LanguageDef, MarkerKind } from "./types";

export const BLANK = 0;
export const CODE = 1;
export const COMMENT = 2;

export interface CountResult {
  code: number;
  comment: number;
  blank: number;
  complexity: number;
  /** Per line: BLANK, CODE or COMMENT. */
  kinds: Uint8Array;
  markers: { line: number; kind: MarkerKind; text: string }[];
}

type OpenerKind = "line" | "block" | "string" | "mstring";

interface Opener {
  open: string;
  close: string;
  kind: OpenerKind;
}

interface Compiled {
  openers: Opener[];
  firstChars: Set<string>;
  keywords: Set<string>;
  operators: string[];
  ternary: boolean;
  nested: boolean;
  commentNeedsSpace: boolean;
}

const MARKER = /\b(TODO|FIXME|HACK|XXX)\b/;
const MARKER_LEAD = /^[\s*#/!;-]*$/;
const MARKER_FOLLOW = /^\s*[:(]/;
const MAX_MARKER_TEXT = 160;

/** A marker counts when it opens the comment or is followed by ":" or "(", so prose such as "a TODO step" is not reported. */
function findMarker(text: string): { kind: MarkerKind; text: string } | null {
  const m = MARKER.exec(text);
  if (!m) return null;
  const after = text.slice(m.index + m[1]!.length);
  if (!MARKER_LEAD.test(text.slice(0, m.index)) && !MARKER_FOLLOW.test(after)) return null;
  return { kind: m[1] as MarkerKind, text: `${m[1]}${after}`.trim().slice(0, MAX_MARKER_TEXT) };
}

const compiledCache = new Map<string, Compiled>();

function compile(lang: LanguageDef): Compiled {
  const cached = compiledCache.get(lang.name);
  if (cached) return cached;
  const openers: Opener[] = [
    ...(lang.lineComments ?? []).map((open): Opener => ({ open, close: "", kind: "line" })),
    ...(lang.blockComments ?? []).map(([open, close]): Opener => ({ open, close, kind: "block" })),
    ...(lang.strings ?? []).map((open): Opener => ({ open, close: open, kind: "string" })),
    ...(lang.multilineStrings ?? []).map((open): Opener => ({ open, close: open, kind: "mstring" })),
  ].sort((a, b) => b.open.length - a.open.length);
  const compiled: Compiled = {
    openers,
    firstChars: new Set(openers.map((o) => o.open[0]!)),
    keywords: new Set(lang.keywords ?? []),
    operators: lang.operators ?? [],
    ternary: lang.ternary ?? false,
    nested: lang.nestedComments ?? false,
    commentNeedsSpace: lang.commentNeedsSpace ?? false,
  };
  compiledCache.set(lang.name, compiled);
  return compiled;
}

function isSpace(ch: string | undefined): boolean {
  return ch === " " || ch === "\t" || ch === "\f" || ch === "\v" || ch === "\r";
}

function isIdentStart(c: number): boolean {
  return (c >= 97 && c <= 122) || (c >= 65 && c <= 90) || c === 95 || c === 36;
}

function isIdentPart(c: number): boolean {
  return isIdentStart(c) || (c >= 48 && c <= 57);
}

/**
 * Classifies each line as code, comment or blank with a small state machine.
 * - Tracks line comments, block comments (optionally nested) and strings, so comment markers inside strings are ignored.
 * - Single-line strings left open are closed at the end of the line; multiline strings carry over.
 * - Counts decision keywords and operators found in code, and TODO-style markers found in comments.
 */
export function countLines(lines: string[], lang: LanguageDef): CountResult {
  const c = compile(lang);
  const kinds = new Uint8Array(lines.length);
  const markers: CountResult["markers"] = [];
  let code = 0;
  let comment = 0;
  let blank = 0;
  let complexity = 0;

  let mode: "normal" | "block" | "string" = "normal";
  let multiline = false;
  let open = "";
  let close = "";
  let depth = 0;

  for (let li = 0; li < lines.length; li++) {
    const line = lines[li]!;
    if (line.trim() === "") {
      kinds[li] = BLANK;
      blank++;
      if (mode === "string" && !multiline) mode = "normal";
      continue;
    }
    let hasCode = false;
    let hasComment = false;
    let commentText = "";
    const n = line.length;
    let i = 0;

    while (i < n) {
      if (mode === "block") {
        hasComment = true;
        const start = i;
        let end = n;
        while (i < n) {
          if (c.nested && line.startsWith(open, i)) {
            depth++;
            i += open.length;
          } else if (line.startsWith(close, i)) {
            depth--;
            i += close.length;
            if (depth === 0) {
              mode = "normal";
              end = i - close.length;
              break;
            }
          } else {
            i++;
          }
        }
        commentText += " " + line.slice(start, end);
        continue;
      }

      if (mode === "string") {
        hasCode = true;
        while (i < n) {
          if (line[i] === "\\") {
            i += 2;
          } else if (line.startsWith(close, i)) {
            i += close.length;
            mode = "normal";
            break;
          } else {
            i++;
          }
        }
        continue;
      }

      const ch = line[i]!;
      if (isSpace(ch)) {
        i++;
        continue;
      }

      if (c.firstChars.has(ch)) {
        const opener = c.openers.find((o) => line.startsWith(o.open, i));
        const skipComment = opener?.kind === "line" && c.commentNeedsSpace && i > 0 && !isSpace(line[i - 1]);
        if (opener && !skipComment) {
          if (opener.kind === "line") {
            hasComment = true;
            commentText += " " + line.slice(i + opener.open.length);
            break;
          }
          i += opener.open.length;
          open = opener.open;
          close = opener.close;
          if (opener.kind === "block") {
            mode = "block";
            depth = 1;
            hasComment = true;
          } else {
            mode = "string";
            multiline = opener.kind === "mstring";
            hasCode = true;
          }
          continue;
        }
      }

      hasCode = true;
      const cc = line.charCodeAt(i);
      if (isIdentStart(cc)) {
        let j = i + 1;
        while (j < n && isIdentPart(line.charCodeAt(j))) j++;
        if (c.keywords.has(line.slice(i, j))) complexity++;
        i = j;
        continue;
      }
      const op = c.operators.find((o) => line.startsWith(o, i));
      if (op) {
        complexity++;
        i += op.length;
        continue;
      }
      if (c.ternary && ch === "?" && isSpace(line[i - 1]) && isSpace(line[i + 1])) complexity++;
      i++;
    }

    if (mode === "string" && !multiline) mode = "normal";

    if (hasCode) {
      kinds[li] = CODE;
      code++;
    } else {
      kinds[li] = COMMENT;
      comment++;
    }

    if (hasComment) {
      const marker = findMarker(commentText);
      if (marker) markers.push({ line: li + 1, ...marker });
    }
  }

  return { code, comment, blank, complexity, kinds, markers };
}

/** Splits text into lines, accepting LF and CRLF, without a phantom line after a final newline. */
export function splitLines(text: string): string[] {
  if (text === "") return [];
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i]!;
    if (l.endsWith("\r")) lines[i] = l.slice(0, -1);
  }
  return lines;
}
