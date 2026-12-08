import { expect, test } from "bun:test";
import { countLines, splitLines } from "../src/count";
import { LANGUAGE_BY_NAME } from "../src/languages";

function run(text: string, language: string) {
  return countLines(splitLines(text), LANGUAGE_BY_NAME.get(language)!);
}

test("counts decision points in JavaScript", () => {
  const text = [
    "if (a && b) {",
    "  for (const x of y) { while (z) {} }",
    "} else if (c || d) {",
    "  switch (e) { case 1: break; case 2: break; }",
    "}",
    "try {} catch (err) {}",
    "const v = a ? 1 : 2;",
  ].join("\n");
  expect(run(text, "JavaScript").complexity).toBe(10);
});

test("ignores keywords in comments and strings", () => {
  expect(run('// if for while && ||\nconst s = "if && ||";\n/* case catch */\n', "JavaScript").complexity).toBe(0);
});

test("ignores optional chaining, nullish operators and optional types", () => {
  expect(run("const v = a?.b ?? c;\ntype T = { x?: string };\n", "TypeScript").complexity).toBe(0);
});

test("ignores identifiers that contain keywords", () => {
  expect(run("const iffy = format(forEach, whileLoop);\n", "JavaScript").complexity).toBe(0);
});

test("counts decision points in Python", () => {
  expect(run("if a and b:\n    pass\nelif c or d:\n    pass\nfor x in y:\n    pass\n", "Python").complexity).toBe(5);
});

test("finds markers that start a comment or are followed by a colon or bracket", () => {
  const text = ["// TODO: fix this", "/* HACK */", "/**", " * XXX: remove", " */"].join("\n");
  expect(run(text, "JavaScript").markers).toEqual([
    { line: 1, kind: "TODO", text: "TODO: fix this" },
    { line: 2, kind: "HACK", text: "HACK" },
    { line: 4, kind: "XXX", text: "XXX: remove" },
  ]);
  expect(run("x = 1 # FIXME(vipul) later\n", "Python").markers).toEqual([{ line: 1, kind: "FIXME", text: "FIXME(vipul) later" }]);
});

test("does not report markers in strings, identifiers or prose", () => {
  const text = 'const s = "TODO: not here";\nconst TODO_LIST = 1;\n// moves the TODO step forward\n';
  expect(run(text, "JavaScript").markers).toEqual([]);
});
