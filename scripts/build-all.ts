import { cp, mkdir, readdir, rm } from "node:fs/promises";
import { join } from "node:path";

const TARGETS = ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "windows-x64"];
const root = join(import.meta.dir, "..");
const release = join(root, "dist", "release");

function run(cmd: string[], failure: string) {
  const proc = Bun.spawnSync(cmd, { cwd: root, stdout: "inherit", stderr: "inherit" });
  if (proc.exitCode !== 0) {
    console.error(failure);
    process.exit(1);
  }
}

if (!Bun.which("zip")) {
  console.error("zip is needed to package the Windows build. Install it and run this again.");
  process.exit(1);
}

await rm(release, { recursive: true, force: true });
await mkdir(release, { recursive: true });

for (const target of TARGETS) {
  const windows = target.startsWith("windows");
  const dir = join("dist", target);
  const name = windows ? "code-analyzer.exe" : "code-analyzer";
  const archive = join(release, `code-analyzer-${target}${windows ? ".zip" : ".tar.gz"}`);
  console.log(`Building ${join(dir, name)}`);
  run(
    [
      process.execPath, "build", "src/cli.ts", "--compile", "--minify",
      "--no-compile-autoload-dotenv", "--no-compile-autoload-bunfig",
      `--target=bun-${target}`, "--outfile", join(dir, name),
    ],
    `Build for ${target} failed.`,
  );
  run(windows ? ["zip", "-j", "-q", archive, join(dir, name)] : ["tar", "-czf", archive, "-C", dir, name], `Packaging ${target} failed.`);
}

for (const script of ["install.sh", "install.ps1"]) await cp(join(root, script), join(release, script));

let sums = "";
for (const name of (await readdir(release)).sort()) {
  const hash = new Bun.CryptoHasher("sha256").update(await Bun.file(join(release, name)).bytes()).digest("hex");
  sums += `${hash}  ${name}\n`;
}
await Bun.write(join(release, "SHA256SUMS"), sums);
console.log(`Release assets are in ${join("dist", "release")}`);
