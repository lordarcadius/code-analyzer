import { expect, test } from "bun:test";
import { countLines, splitLines } from "../src/count";
import { LANGUAGE_BY_NAME } from "../src/languages";

function count(text: string, language: string) {
  const r = countLines(splitLines(text), LANGUAGE_BY_NAME.get(language)!);
  return { code: r.code, comment: r.comment, blank: r.blank };
}

test("a block comment spanning lines counts as comment lines", () => {
  const text = "/*\n * about\n */\nconst x = 1; /* trailing */\n";
  expect(count(text, "JavaScript")).toEqual({ code: 1, comment: 3, blank: 0 });
});

test("comment markers inside strings are code", () => {
  expect(count('const u = "http://example.com";\nconst v = "/* no */";\n', "JavaScript")).toEqual({ code: 2, comment: 0, blank: 0 });
});

test("a JS template literal can span lines", () => {
  expect(count("const t = `\n// not a comment\n`;\n", "JavaScript")).toEqual({ code: 3, comment: 0, blank: 0 });
});

test("Python hash comments and docstrings", () => {
  const text = '# comment\nx = 1  # trailing\n\ndef f():\n    """Docstring\n    # still docstring\n    """\n    return x\n';
  expect(count(text, "Python")).toEqual({ code: 6, comment: 1, blank: 1 });
});

test("shell comments need whitespace before the hash", () => {
  const text = '#!/bin/bash\n# comment\necho $# args\necho "#not a comment"\n';
  expect(count(text, "Shell")).toEqual({ code: 2, comment: 2, blank: 0 });
});

test("HTML comments", () => {
  expect(count("<!-- one\ntwo -->\n<p>Hi</p> <!-- note -->\n", "HTML")).toEqual({ code: 1, comment: 2, blank: 0 });
});

test("nested Rust block comments", () => {
  const text = "/* outer /* inner */ still comment */\nfn main() {}\n/* a\n/* b */\nc */\n";
  expect(count(text, "Rust")).toEqual({ code: 1, comment: 4, blank: 0 });
});

test("a line with code and a comment counts as code", () => {
  expect(count("int x = 1; // set x\n", "C")).toEqual({ code: 1, comment: 0, blank: 0 });
});

test("CRLF line endings", () => {
  expect(count("a = 1\r\n\r\n# c\r\n", "Python")).toEqual({ code: 1, comment: 1, blank: 1 });
});

test("a missing final newline still counts the last line", () => {
  expect(splitLines("a = 1\nb = 2")).toEqual(["a = 1", "b = 2"]);
  expect(splitLines("a = 1\n")).toEqual(["a = 1"]);
  expect(splitLines("")).toEqual([]);
  expect(count("a = 1\nb = 2", "Python")).toEqual({ code: 2, comment: 0, blank: 0 });
});

test("a whitespace-only line inside a block comment is blank", () => {
  expect(count("/*\n   \n*/\n", "C")).toEqual({ code: 0, comment: 2, blank: 1 });
});
