import { expect, test } from "bun:test";
import { detectByName, detectByShebang } from "../src/languages";

test("detects languages by extension, ignoring case", () => {
  expect(detectByName("src/app.ts")?.name).toBe("TypeScript");
  expect(detectByName("src/App.TSX")?.name).toBe("TypeScript");
  expect(detectByName("a/B.KT")?.name).toBe("Kotlin");
  expect(detectByName("tool.py")?.name).toBe("Python");
  expect(detectByName("run.sh")?.name).toBe("Shell");
  expect(detectByName("Main.java")?.name).toBe("Java");
  expect(detectByName("app/build.gradle.kts")?.name).toBe("Kotlin");
  expect(detectByName("include/x.h")?.name).toBe("C/C++ Header");
  expect(detectByName("res/layout/main.xml")?.name).toBe("XML");
});

test("detects languages by exact file name before extension", () => {
  expect(detectByName("Makefile")?.name).toBe("Makefile");
  expect(detectByName("docker/Dockerfile")?.name).toBe("Dockerfile");
  expect(detectByName("Dockerfile.dev")?.name).toBe("Dockerfile");
  expect(detectByName("CMakeLists.txt")?.name).toBe("CMake");
  expect(detectByName("Jenkinsfile")?.name).toBe("Groovy");
  expect(detectByName("Gemfile")?.name).toBe("Ruby");
  expect(detectByName("home/.bashrc")?.name).toBe("Shell");
});

test("detects languages by shebang", () => {
  expect(detectByShebang("#!/bin/bash")?.name).toBe("Shell");
  expect(detectByShebang("#!/usr/bin/env python3")?.name).toBe("Python");
  expect(detectByShebang("#!/usr/bin/python3.11")?.name).toBe("Python");
  expect(detectByShebang("#!/usr/bin/env -S node --no-warnings")?.name).toBe("JavaScript");
  expect(detectByShebang("#!/bin/unknown-tool")).toBeUndefined();
  expect(detectByShebang("echo hi")).toBeUndefined();
});

test("returns nothing for unknown files", () => {
  expect(detectByName("photo.png")).toBeUndefined();
  expect(detectByName("LICENSE")).toBeUndefined();
});
