# code-analyzer

Reads a folder of source code and reports lines of code, languages, folders, complexity, tests, duplication, TODOs, dependencies and git history, with a short list of what to look at first. It writes an offline HTML report, or JSON, Markdown, CSV, Excel or PDF. Everything runs on your computer. Nothing is sent anywhere, and the reports load nothing from the internet.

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
| `--format <list>` | Formats to write: `html`, `json`, `md`, `csv`, `xlsx`, `pdf` (a comma list, or repeat the option) |
| `-o, --output <file>` | Write the report to this file, or `-` for standard output |
| `--json <file>` | Also write the full data as JSON (`-` for standard output) |
| `--no-open` | Do not open the browser |
| `--open` | Open the browser even when not run in a terminal |
| `-q, --quiet` | Print only errors and the data sent to standard output |
| `--exclude <glob>` | Leave out matching paths (repeatable) |
| `--no-gitignore` | Do not follow `.gitignore` files |
| `--max-file-size <KB>` | Skip larger files (default 1024) |
| `--no-duplicates` | Skip the repeated-block search |
| `--no-git` | Skip git history |
| `--git-max-commits <n>` | Newest commits to read (default 10,000, 0 for all) |
| `--threads <n>` | Threads for reading files and git history (default 0, one per core) |

On very large trees (100,000 files or more), `--no-git` and `--no-duplicates` save most of the time and memory. For scale: an Android source tree of 1.1 million files needs about 2.5 GB of memory, or 1.6 GB with `--no-duplicates`.

### Formats

| Format | What it holds |
|---|---|
| `html` | The full report in one offline file. Long lists are cut (500 files, 300 TODO notes, 500 dependencies, 800 folders); the other formats below keep every row unless noted. |
| `json` | All the data, for scripts and AI agents. |
| `md` | A summary: what to look at first, then the top 10 rows of each section. |
| `csv` | One row per counted file: path, language, kind, code, comment, blank and total lines, complexity, whether it is a test, and commits. |
| `xlsx` | A Summary sheet and one sheet per list (files, folders, hotspots, repeated blocks, TODOs, dependencies, contributors and more), each with a filter, up to Excel's limit of 1,048,575 rows a sheet. Contributor emails are left out. |
| `pdf` | The same summary as Markdown, as pages to print or attach. |

Where the files go:

- Without `-o`, each format goes to `~/Documents/CodeAnalyzer/<folder name>.<format>`.
- Without `--format`, the extension of `-o` picks the format: `-o report.pdf` writes a PDF. Anything else writes HTML.
- With several formats, `-o` is a base name: `--format html,xlsx -o reports/my-app` writes `reports/my-app.html` and `reports/my-app.xlsx`.
- `-o -` writes one text format (`html`, `json`, `md` or `csv`) to standard output.
- Files the run writes are never counted, so a report saved inside the folder does not change the numbers.

CSV values are written as they are. A path that starts with `=`, `+`, `-` or `@` can run as a formula when the file is opened in a spreadsheet app; open the `xlsx` file instead if that matters.

### Use with AI agents

The tool runs without questions or prompts, so an agent such as Claude Code or Codex can run it directly:

```bash
code-analyzer . --format json -o - -q     # all the data as JSON on standard output
code-analyzer . --format md -o - -q       # a short summary, easy to paste into a prompt
code-analyzer . --format json -o - -q | jq '.insights'
```

- Standard output carries only the data. Progress and the summary go to standard error, and `-q` turns them off.
- The browser opens only when standard output is a terminal, so scripts and agents never open one. `--no-open` makes sure.
- Exit codes: `0` done, `1` failed (such as a missing folder or a file that cannot be written), `2` bad usage. Errors go to standard error and start with `code-analyzer:`.
- `insights` is the best place to start: each finding has a `severity` (`warn` or `info`), a `title`, a `detail` and the `paths` it is about.

## What the report shows

Overview with what to look at first, languages, folders, files, complexity, tests, duplication, TODOs, dependencies, git history, and what was skipped. Each section says in plain words what its numbers mean.

Every line is counted once:

- **Code**: a line with code on it, even when a comment follows the code.
- **Comments**: a line with only a comment.
- **Blank**: an empty line, or one with only spaces.
- **Lines** (total lines): code, comments and blank lines added up.

The language share counts programming and markup languages only, so JSON, XML resources and docs do not hide the code. Complexity counts decision points (`if`, loops, `case`, `catch`, `&&`, `||`) in each file from keywords: it is an estimate, not a parser.

The reports hold file paths and author names. Only the JSON output holds email addresses. Check a report before you share it outside your team.

### What is left out

So that the numbers describe the code people write, these are not counted. The Skipped section lists each one with its reason.

- Dependency, build and cache folders, such as `node_modules`, `vendor`, `build`, `dist`, `target`, `.gradle`, `.dart_tool`, `generated` and `__snapshots__`.
- Paths your `.gitignore` files ignore, including the ignore files of a repository around the folder, `.git/info/exclude` and your global git excludes file. `--no-gitignore` turns these off.
- Files `.gitattributes` marks `linguist-generated` or `linguist-vendored`.
- Generated files known by name: lock files, minified files, generated Dart code (`.g.dart`, `.freezed.dart`), protobuf output, `*.generated.*`, `*.Designer.cs`, source maps and test snapshots.
- Binary files, files larger than `--max-file-size`, and assets such as images, fonts, media, archives and documents.

### Speed and memory

Files are read on every core, and git history is read at the same time. Git runs as up to one process per core, at most 8, each reading its own range of at least 25 commits (`--threads` sets the number of cores used for both). If any of them fails, for example when a small machine runs out of memory, one git process reads the history again. The repeated-block search stops when a tree has more than 50 million lines of programming code to compare, and says so in the report (`duplication.searched` is `false` and `duplication.reason` says why); identical files are still found.

## JSON fields

Field names are in camelCase, and the order of fields stays the same between runs. `schemaVersion` goes up whenever a field is removed, renamed or changes meaning.

| Field | Holds |
|---|---|
| `schemaVersion` | `2` |
| `meta` | The tool and version, the folder (`root`, `name`), `generatedAt`, `durationMs` and the options that change what is counted |
| `insights` | What to look at first: `severity` (`warn` or `info`), `section`, `title`, `detail`, `paths` |
| `totals` | `files`, `lines`, `code`, `comment`, `blank` for every counted file |
| `sourceCode` | Code lines in programming and markup languages, the base of each language's `share` |
| `languages` | Per language: `name`, `category` (`programming`, `markup`, `data` or `docs`), `files`, line counts and `share` (`null` for data and docs) |
| `tree` | Folders as a tree: `name`, `path`, `files`, `lines`, `code`, code lines per language, `children` |
| `files` | Every counted file: `path`, `language`, `category`, line counts, `complexity`, `isTest` |
| `tests` | Test and other files and code lines, in total and `byLanguage` |
| `complexity` | `per1k` (decision points per 1,000 code lines), the `top` files, and `hotspots` (complexity times commits) |
| `duplication` | `analysedLines`, `duplicatedLines`, repeated `blocks` with their locations, `identicalGroups`, and `searched` and `reason` |
| `markers` | `counts` of TODO, FIXME, HACK and XXX, and every note in `items` with its path and line |
| `dependencies` | `manifests`, each `dependencies` entry with its manifest, ecosystem, version and scope, and build `tooling` |
| `git` | `ok: false` with a `reason`, or `ok: true` with `stats`: branch, commit counts, first and last commit (Unix seconds), `contributors`, `monthly`, `churn` |
| `skipped` | What was not counted: excluded folders, gitignored, binary, too large, generated, unreadable, unrecognised and asset files |

Changes from schema 1 (code-analyzer 0.2):

- New: `schemaVersion`, `insights`, `duplication.reason` and `skipped.assets`.
- Removed: `categories`, `sizeHistogram`, the `bytes` fields, `languages[].complexity` and `complexity.total`.
- `skipped.unrecognised` no longer lists images, fonts, media, archives and documents; they are in `skipped.assets`.
- `git.stats.churn` lists counted files only.
- More files are left out as generated (see [What is left out](#what-is-left-out)), so counts can be lower than before.

## Development

You need [Rust](https://rustup.rs). `rust-toolchain.toml` names the toolchain (stable, with clippy and rustfmt); run `rustup toolchain install` in this folder to get it. The installer puts `cargo` at `~/.cargo/bin/cargo`; if your shell cannot find `cargo`, add `~/.cargo/bin` to your `PATH` or call it by that full path.

Run from source, without installing:

```bash
cargo run -- ~/code/my-app
cd ~/code/my-app && cargo run --manifest-path /path/to/code-analyzer/Cargo.toml
```

Check and build:

```bash
cargo test                                 # tests, including the binary and install.sh
cargo clippy --all-targets -- -D warnings
cargo fmt                                  # CI runs cargo fmt --check
cargo build --release                      # target/release/code-analyzer for this machine
./target/release/code-analyzer ~/code/my-app
```

The Linux release builds are static musl binaries. To build one: `rustup target add x86_64-unknown-linux-musl`, then `cargo build --release --target x86_64-unknown-linux-musl`.

## Releasing

1. Set the new `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` takes it, and commit both files.
2. Tag the commit and push the tag: `git tag v0.2.0 && git push origin v0.2.0`.

The `release` workflow checks the tag against `Cargo.toml`, runs the format, lint and test checks, builds and tests each system on its own runner, signs the macOS builds ad hoc, installs each build with the real installer, and then publishes the GitHub release.

To try all of it without publishing, run the workflow by hand: `gh workflow run release.yml --ref <branch>`, or **Run workflow** on the Actions tab. That run stops before the publish step.
