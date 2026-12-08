import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { copyFile, mkdir } from "node:fs/promises";
import { join, resolve } from "node:path";
import pkg from "../package.json";
import { cleanup, tempDir } from "./helpers";

const ROOT = resolve(import.meta.dir, "..");
const ASSET = `code-analyzer-${process.platform}-${process.arch}.tar.gz`;
const EXPORT_LINE = 'export PATH="$HOME/.local/bin:$PATH"';
let served = "";
let server: ReturnType<typeof Bun.serve>;

async function writeRelease(dir: string, archive: string, sum: string) {
  await mkdir(dir, { recursive: true });
  await copyFile(archive, join(dir, ASSET));
  await Bun.write(join(dir, "SHA256SUMS"), `${sum}  ${ASSET}\n`);
}

describe.skipIf(process.platform === "win32")("install.sh", () => {
  beforeAll(async () => {
    const stage = tempDir();
    const build = Bun.spawnSync(
      [process.execPath, "build", "src/cli.ts", "--compile", "--minify", "--no-compile-autoload-dotenv", "--no-compile-autoload-bunfig", "--outfile", join(stage, "code-analyzer")],
      { cwd: ROOT, stdout: "pipe", stderr: "pipe" },
    );
    if (build.exitCode !== 0) throw new Error(`build failed: ${build.stderr.toString()}`);
    const archive = join(stage, ASSET);
    if (Bun.spawnSync(["tar", "-czf", archive, "-C", stage, "code-analyzer"]).exitCode !== 0) throw new Error("tar failed");
    const sum = new Bun.CryptoHasher("sha256").update(await Bun.file(archive).bytes()).digest("hex");

    served = tempDir();
    await writeRelease(join(served, "good"), archive, sum);
    await writeRelease(join(served, "tampered"), archive, "0".repeat(64));
    await mkdir(join(served, "no-archive"));
    await Bun.write(join(served, "no-archive", "SHA256SUMS"), `${sum}  ${ASSET}\n`);

    server = Bun.serve({
      port: 0,
      async fetch(req) {
        const file = Bun.file(join(served, decodeURIComponent(new URL(req.url).pathname)));
        return (await file.exists()) ? new Response(file) : new Response("Not Found", { status: 404 });
      },
    });
  }, 120_000);

  afterAll(() => {
    server?.stop(true);
    cleanup();
  });

  // Async on purpose: spawnSync would block the event loop, and with it the server the script downloads from.
  async function install(env: Record<string, string> = {}) {
    const home = env.HOME ?? tempDir();
    const proc = Bun.spawn(["sh", join(ROOT, "install.sh")], {
      env: { PATH: "/usr/bin:/bin", HOME: home, SHELL: "/bin/bash", CODE_ANALYZER_BASE_URL: `${server.url}good`, ...env },
      stdout: "pipe",
      stderr: "pipe",
    });
    const [out, err, code] = await Promise.all([new Response(proc.stdout).text(), new Response(proc.stderr).text(), proc.exited]);
    return { code, out, err, home, bin: join(home, ".local/bin/code-analyzer") };
  }

  async function count(file: string, line: string) {
    if (!existsSync(file)) return 0;
    return (await Bun.file(file).text()).split("\n").filter((l) => l === line).length;
  }

  test("installs the binary and adds it to PATH once, however often it runs", async () => {
    const rc = process.platform === "darwin" ? ".bash_profile" : ".bashrc";
    const first = await install();
    expect(first.code).toBe(0);
    expect(first.out).toContain(`Installed code-analyzer ${pkg.version} to ${first.bin}`);
    expect(first.out).toContain("Try it: cd <project> && code-analyzer --open");
    expect(Bun.spawnSync([first.bin, "--version"]).stdout.toString()).toBe(`${pkg.version}\n`);
    expect(await count(join(first.home, rc), EXPORT_LINE)).toBe(1);

    const second = await install({ HOME: first.home });
    expect(second.code).toBe(0);
    expect(second.out).toContain("already adds");
    expect(await count(join(first.home, rc), EXPORT_LINE)).toBe(1);
  }, 60_000);

  test.each([
    ["/bin/zsh", ".zshrc", EXPORT_LINE],
    ["/usr/bin/fish", ".config/fish/config.fish", 'fish_add_path "$HOME/.local/bin"'],
    ["/bin/dash", ".profile", EXPORT_LINE],
  ])("with SHELL=%s it adds PATH to %s", async (shell, rc, line) => {
    const r = await install({ SHELL: shell });
    expect(r.code).toBe(0);
    expect(await count(join(r.home, rc), line)).toBe(1);
  }, 60_000);

  test("leaves shell config alone with CODE_ANALYZER_NO_MODIFY_PATH=1 or when the folder is on PATH", async () => {
    const optOut = await install({ CODE_ANALYZER_NO_MODIFY_PATH: "1" });
    expect(optOut.code).toBe(0);
    expect(optOut.out).toContain("is not on your PATH");
    expect(existsSync(join(optOut.home, ".bashrc")) || existsSync(join(optOut.home, ".bash_profile"))).toBe(false);

    const home = tempDir();
    const onPath = await install({ HOME: home, PATH: `${join(home, ".local/bin")}:/usr/bin:/bin` });
    expect(onPath.code).toBe(0);
    expect(existsSync(join(home, ".bashrc")) || existsSync(join(home, ".bash_profile"))).toBe(false);
  }, 60_000);

  test("refuses a download whose checksum does not match", async () => {
    const r = await install({ CODE_ANALYZER_BASE_URL: `${server.url}tampered` });
    expect(r.code).not.toBe(0);
    expect(r.err).toContain(`checksum mismatch for ${ASSET}`);
    expect(existsSync(r.bin)).toBe(false);
  }, 60_000);

  test("fails clearly when the release or the archive is missing", async () => {
    const noRelease = await install({ CODE_ANALYZER_BASE_URL: `${server.url}v9.9.9` });
    expect(noRelease.code).not.toBe(0);
    expect(noRelease.err).toContain("could not download");
    expect(noRelease.err).toContain("Check the version");
    expect(existsSync(noRelease.bin)).toBe(false);

    const noArchive = await install({ CODE_ANALYZER_BASE_URL: `${server.url}no-archive` });
    expect(noArchive.code).not.toBe(0);
    expect(noArchive.err).toContain(`could not download ${server.url}no-archive/${ASSET}`);
    expect(existsSync(noArchive.bin)).toBe(false);
  }, 60_000);
});
