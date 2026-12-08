# code-analyzer

Reads a folder of source code and writes one offline HTML report: lines of code, languages, folders, complexity, tests, duplication, TODOs, dependencies and git history. Everything runs on your computer. Nothing is sent anywhere, and the report loads nothing from the internet.

## Install

macOS and Linux:

```bash
curl -fsSL https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.ps1 | iex
```

The installer checks the download against `SHA256SUMS` and needs no sudo or admin rights. It puts the binary in `~/.local/bin` (on Windows, `%LOCALAPPDATA%\Programs\code-analyzer`) and adds that folder to your `PATH`. Set `CODE_ANALYZER_VERSION=0.2.0` to install a given release, or `CODE_ANALYZER_NO_MODIFY_PATH=1` to leave your shell config alone.

- **Update:** run the install command again.
- **Uninstall:** delete `~/.local/bin/code-analyzer` and the line marked "Added by the code-analyzer installer" in your shell config. On Windows, delete the folder above and remove it from your user `PATH`.

Builds exist for Linux x64 and arm64 (glibc), macOS on Intel and Apple silicon, and Windows x64. `git` is needed only for the git section.

## Usage

```bash
cd ~/code/my-app
code-analyzer
```

This writes `~/Documents/CodeAnalyzer/my-app.html` and opens it in your web browser. The next run for the same folder replaces that file.

| Option | Effect |
|---|---|
| `-o, --output <file>` | Write the report to another file |
| `--no-open` | Do not open the browser |
| `--open` | Open the browser even when not run in a terminal |
| `--json <file>` | Also write the raw data as JSON |
| `--exclude <glob>` | Leave out matching paths (repeatable) |
| `--no-gitignore` | Do not follow `.gitignore` files |
| `--no-git` | Skip git history |
| `--no-duplicates` | Skip the repeated-block search |
| `--git-max-commits <n>` | Newest commits to read (default 10,000, 0 for all) |
| `--max-file-size <KB>` | Skip larger files (default 1024) |

On very large trees (100,000 files or more), `--no-git` and `--no-duplicates` save most of the time and memory.

## What the report shows

Overview, languages, folders, files, complexity, tests, duplication, TODOs, dependencies, git history, and what was skipped.

Every line is counted once:

- **Code**: a line with code on it, even when a comment follows the code.
- **Comments**: a line with only a comment.
- **Blank**: an empty line, or one with only spaces.
- **Lines** (total lines): code, comments and blank lines added up.

The language share counts programming and markup languages only, so JSON, XML resources and docs do not hide the code. Complexity counts decision points (`if`, loops, `case`, `catch`, `&&`, `||`) in each file from keywords: it is an estimate, not a parser.

The report holds file paths and author names, but no email addresses (the `--json` file has them). Check it before you share it outside your team.

## Development

You need [Bun](https://bun.sh) 1.4 or later. Its installer puts it at `~/.bun/bin/bun`; if your shell cannot find `bun`, add `~/.bun/bin` to your `PATH` or call it by that full path.

Run from source, without installing:

```bash
bun install
bun run src/cli.ts ~/code/my-app                    # or: bun run dev ~/code/my-app
cd ~/code/my-app && bun run /path/to/code-analyzer/src/cli.ts
bun --watch run src/cli.ts ~/code/my-app --no-open  # rerun on every save, then reload the browser tab
```

Check and build:

```bash
bun test                # tests, including the compiled binary and install.sh
bun test --watch        # rerun the tests on every save
bun run typecheck
bun run build           # dist/code-analyzer for this machine
./dist/code-analyzer ~/code/my-app
bun run build:all       # every system, plus the release files in dist/release/
```

## Releasing

1. Set the new `version` in `package.json` and commit it.
2. Tag the commit and push the tag: `git tag v0.2.0 && git push origin v0.2.0`.

The `release` workflow checks the tag against `package.json`, runs the tests, builds every system, signs the macOS builds, installs each build with the real installer, and then publishes the GitHub release.

The macOS builds are signed ad hoc with `codesign` on a Mac runner, because the Intel build cross-compiled on Linux keeps a signature that no longer matches the file. So the macOS archives from CI differ from a local `bun run build:all`.
