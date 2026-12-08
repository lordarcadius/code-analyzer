import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, isAbsolute, join } from "node:path";
import { pathToFileURL } from "node:url";

const KNOWN_BROWSERS = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "brave-browser", "firefox"];
const UNSAFE_NAME_CHARS = /[<>:"/\\|?*\x00-\x1f]/g;

/**
 * The person's Documents folder.
 * - Linux: XDG_DOCUMENTS_DIR from user-dirs.dirs, the file `xdg-user-dir` reads.
 * - A missing file or key, or a value of $HOME itself (the XDG way of saying "none"), falls back to ~/Documents.
 */
export function documentsDir(home = homedir(), platform: string = process.platform, env: Record<string, string | undefined> = process.env): string {
  const fallback = join(home, "Documents");
  if (platform !== "linux") return fallback;
  let text: string;
  try {
    text = readFileSync(join(env.XDG_CONFIG_HOME || join(home, ".config"), "user-dirs.dirs"), "utf8");
  } catch {
    return fallback;
  }
  const value = /^XDG_DOCUMENTS_DIR="([^"]*)"/m.exec(text)?.[1];
  if (value === undefined) return fallback;
  const dir = value.replace(/^\$HOME(?=\/|$)/, home).replace(/\/+$/, "");
  return isAbsolute(dir) && dir !== home.replace(/\/+$/, "") ? dir : fallback;
}

/** The folder's name made safe as a file name on every system. */
export function reportFileName(folder: string): string {
  const name = basename(folder).replace(UNSAFE_NAME_CHARS, "-").replace(/[. ]+$/, "");
  return `${name || "project"}.html`;
}

export function defaultReportPath(folder: string): string {
  return join(documentsDir(), "CodeAnalyzer", reportFileName(folder));
}

export interface Launch {
  cmd: string[];
  /** Wait for the exit code; false for a browser run directly, which may run until its window closes. */
  wait: boolean;
}

/**
 * Linux commands to try in order.
 * - The default web browser (the http handler, not the .html handler, which can be any app) through gtk-launch, then its binary.
 * - Then known browsers, and xdg-open last.
 */
export function linuxLaunches(url: string, defaultBrowser: string, which: (bin: string) => string | null): Launch[] {
  const launches: Launch[] = [];
  const id = defaultBrowser.trim();
  if (id.endsWith(".desktop")) {
    const gtkLaunch = which("gtk-launch");
    if (gtkLaunch) launches.push({ cmd: [gtkLaunch, id, url], wait: true });
    const bin = which(id.slice(0, -".desktop".length));
    if (bin) launches.push({ cmd: [bin, url], wait: false });
  }
  for (const name of KNOWN_BROWSERS) {
    const bin = which(name);
    if (bin && !launches.some((l) => l.cmd[0] === bin)) launches.push({ cmd: [bin, url], wait: false });
  }
  const xdgOpen = which("xdg-open");
  if (xdgOpen) launches.push({ cmd: [xdgOpen, url], wait: true });
  return launches;
}

async function linuxDefaultBrowser(): Promise<string> {
  try {
    const proc = Bun.spawn(["xdg-settings", "get", "default-web-browser"], { stdout: "pipe", stderr: "ignore", stdin: "ignore" });
    const out = await new Response(proc.stdout).text();
    return (await proc.exited) === 0 ? out : "";
  } catch {
    return "";
  }
}

/** Starts the command in its own session, so the browser outlives the terminal. */
function launch({ cmd, wait }: Launch): Promise<boolean> {
  return new Promise((resolve) => {
    const child = spawn(cmd[0]!, cmd.slice(1), { stdio: "ignore", detached: true });
    child.once("error", () => resolve(false));
    if (wait) {
      child.once("exit", (code) => resolve(code === 0));
    } else {
      child.once("spawn", () => {
        child.unref();
        resolve(true);
      });
    }
  });
}

/** Opens the file in a web browser; false when there is no display or nothing could be started. */
export async function openInBrowser(path: string): Promise<boolean> {
  let launches: Launch[];
  if (process.platform === "darwin") {
    launches = [{ cmd: ["open", path], wait: true }];
  } else if (process.platform === "win32") {
    launches = [{ cmd: ["rundll32", "url.dll,FileProtocolHandler", path], wait: false }];
  } else {
    if (!process.env.DISPLAY && !process.env.WAYLAND_DISPLAY) return false;
    launches = linuxLaunches(pathToFileURL(path).href, await linuxDefaultBrowser(), (bin) => Bun.which(bin));
  }
  for (const l of launches) if (await launch(l)) return true;
  return false;
}
