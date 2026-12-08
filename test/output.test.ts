import { afterAll, describe, expect, test } from "bun:test";
import { join } from "node:path";
import { documentsDir, linuxLaunches, reportFileName } from "../src/output";
import { cleanup, tempDir, writeTree } from "./helpers";

afterAll(cleanup);

describe("documentsDir", () => {
  function linuxHome(userDirs?: string) {
    const home = tempDir();
    if (userDirs !== undefined) writeTree(home, { ".config/user-dirs.dirs": userDirs });
    return home;
  }

  test("reads XDG_DOCUMENTS_DIR on Linux", () => {
    const home = linuxHome('XDG_DESKTOP_DIR="$HOME/Desktop"\nXDG_DOCUMENTS_DIR="$HOME/Dokumente"\n');
    expect(documentsDir(home, "linux", {})).toBe(join(home, "Dokumente"));
  });

  test("reads user-dirs.dirs from XDG_CONFIG_HOME", () => {
    const home = linuxHome();
    const config = join(home, "conf");
    writeTree(config, { "user-dirs.dirs": 'XDG_DOCUMENTS_DIR="/srv/docs/"\n' });
    expect(documentsDir(home, "linux", { XDG_CONFIG_HOME: config })).toBe("/srv/docs");
  });

  test("falls back to ~/Documents when the file, the key or a real folder is missing", () => {
    const noFile = linuxHome();
    expect(documentsDir(noFile, "linux", {})).toBe(join(noFile, "Documents"));
    const noKey = linuxHome('XDG_DESKTOP_DIR="$HOME/Desktop"\n');
    expect(documentsDir(noKey, "linux", {})).toBe(join(noKey, "Documents"));
    const homeItself = linuxHome('XDG_DOCUMENTS_DIR="$HOME/"\n');
    expect(documentsDir(homeItself, "linux", {})).toBe(join(homeItself, "Documents"));
    const relative = linuxHome('XDG_DOCUMENTS_DIR="Documents"\n');
    expect(documentsDir(relative, "linux", {})).toBe(join(relative, "Documents"));
  });

  test("uses ~/Documents on macOS and Windows", () => {
    const home = linuxHome('XDG_DOCUMENTS_DIR="$HOME/Elsewhere"\n');
    expect(documentsDir(home, "darwin", {})).toBe(join(home, "Documents"));
    expect(documentsDir(home, "win32", {})).toBe(join(home, "Documents"));
  });
});

test("reportFileName makes the folder name safe as a file name", () => {
  expect(reportFileName("/home/me/PrimeClock")).toBe("PrimeClock.html");
  expect(reportFileName("/home/me/PrimeClock/")).toBe("PrimeClock.html");
  expect(reportFileName("/tmp/a:b?c")).toBe("a-b-c.html");
  expect(reportFileName("/tmp/name. ")).toBe("name.html");
  expect(reportFileName("/")).toBe("project.html");
});

describe("linuxLaunches", () => {
  const URL = "file:///tmp/r.html";
  const installed = (names: string[]) => (bin: string) => (names.includes(bin) ? `/usr/bin/${bin}` : null);

  test("tries the default web browser first, then known browsers, then xdg-open", () => {
    const launches = linuxLaunches(URL, "google-chrome.desktop\n", installed(["gtk-launch", "google-chrome", "firefox", "xdg-open"]));
    expect(launches).toEqual([
      { cmd: ["/usr/bin/gtk-launch", "google-chrome.desktop", URL], wait: true },
      { cmd: ["/usr/bin/google-chrome", URL], wait: false },
      { cmd: ["/usr/bin/firefox", URL], wait: false },
      { cmd: ["/usr/bin/xdg-open", URL], wait: true },
    ]);
  });

  test("skips the default browser when none is set", () => {
    const launches = linuxLaunches(URL, "", installed(["gtk-launch", "firefox", "xdg-open"]));
    expect(launches.map((l) => l.cmd[0])).toEqual(["/usr/bin/firefox", "/usr/bin/xdg-open"]);
  });
});
