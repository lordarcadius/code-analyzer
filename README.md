# code-analyzer

A command-line tool that reads a folder of source code and writes one self-contained HTML report: lines of code, language share, folders, largest and most complex files, tests, duplication, TODO markers, dependencies and git history. Everything is worked out locally. No AI and no network is used, and the report loads nothing from the internet.

## Install

macOS and Linux:

```bash
curl -fsSL https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.ps1 | iex
```

The installer downloads the build for your system from the latest release, checks it against the release's `SHA256SUMS`, and installs it without sudo or admin rights:

- **macOS and Linux:** into `~/.local/bin`. If that folder is not on your `PATH`, it adds one line to your shell config (`~/.zshrc`, `~/.bashrc`, `~/.bash_profile` on macOS, fish's `config.fish`, or `~/.profile`) and says which file it changed.
- **Windows:** into `%LOCALAPPDATA%\Programs\code-analyzer`, and adds that folder to your user `PATH`.

The binary needs nothing else at run time, except `git` for the git section.

Installer settings, as environment variables:

| Variable | Effect |
|---|---|
| `CODE_ANALYZER_VERSION=0.2.0` | Install that release instead of the latest |
| `CODE_ANALYZER_INSTALL_DIR=<dir>` | Install into another folder |
| `CODE_ANALYZER_NO_MODIFY_PATH=1` | Leave shell config files and the user `PATH` alone |

For example, `curl -fsSL <install.sh URL> | CODE_ANALYZER_VERSION=0.2.0 sh`, or in PowerShell `$env:CODE_ANALYZER_VERSION = '0.2.0'` before the install command.

- **Update:** run the install command again.
- **Uninstall:** delete `~/.local/bin/code-analyzer` (or the Windows folder above), and the line marked "Added by the code-analyzer installer" in your shell config.

**Supported systems:** Linux x64 and arm64 with glibc (Alpine and other musl systems are not supported yet), macOS on Intel and Apple silicon, and Windows x64. Windows on ARM runs the x64 build under emulation.

**Manual download:** take the archive for your system from the [Releases page](https://github.com/lordarcadius/code-analyzer/releases), check it with `sha256sum -c SHA256SUMS --ignore-missing` (`shasum -a 256 -c SHA256SUMS --ignore-missing` on macOS), unpack it and put the binary on your `PATH`. The archives are 40 to 55 MB, and the binary inside is 90 to 115 MB because it carries the Bun runtime. The binaries are not signed by a developer certificate. A file downloaded in a browser may be blocked: on macOS, run `xattr -d com.apple.quarantine code-analyzer`. On Windows, SmartScreen may warn the first time. The installer avoids both.

The checksum catches a broken or incomplete download. It does not prove who built the file, because it comes from the same release.

## Quick start

```bash
cd ~/code/my-app
code-analyzer --open
```

This writes `code-analyzer-report.html` in the current folder and opens it in your browser.

## Usage

```text
code-analyzer [folder] [options]

Analyses [folder], or the current folder when none is given.

  -o, --output <file>        Report file (default: ./code-analyzer-report.html)
      --open                 Open the report in the default browser
      --json <file>          Also write the raw data as JSON
      --exclude <glob>       Leave out matching paths, relative to the folder (repeatable)
      --no-gitignore         Do not follow .gitignore files
      --no-duplicates        Skip the repeated-block search (saves memory on very large trees)
      --no-git               Skip git history insights
      --git-max-commits <n>  Newest commits to read (default: 10000, 0 for all)
      --max-file-size <KB>   Skip files larger than this (default: 1024)
  -h, --help                 Show this help
  -v, --version              Show the version
```

Exit codes: `0` success, `1` the folder is missing or cannot be read, `2` bad usage.

Examples:

```bash
code-analyzer ~/code/my-app --open
code-analyzer . -o /tmp/report.html --json /tmp/report.json --exclude 'docs/**' --exclude '**/*.pb.go'
```

The report contains file paths, and the git section contains author names and email addresses. Check it before you share it outside your team.

### Large trees

Most projects take a few seconds. Two steps grow with the size of the tree, and each has a flag to skip it:

- **Git history** (`--no-git`): git counts the lines of every file each commit changes. A history that imports hundreds of thousands of files in a few commits makes `git log` slow and memory-hungry, however few commits are read.
- **Repeated blocks** (`--no-duplicates`): memory grows with the number of code lines. Identical files are still grouped.

Measured on a 188,000-file Android vendor tree (76 million lines):

| Run | Time | Peak memory |
|---|---|---|
| All steps | 3 min 23 s | 3.9 GB (the `git log` process) |
| `--no-git` | 1 min 18 s | 2.7 GB |
| `--no-git --no-duplicates` | 1 min 1 s | 0.7 GB |

For comparison, an Android app with 10,000 files and 2 million lines takes about 6 seconds and 300 MB with all steps on.

## What the report shows

1. **Summary**: files, lines, code, comments, blank lines, languages, test share, duplication, markers, dependencies, commits and contributors.
2. **Languages**: share of source code, languages ranked by code lines, a table of every language, and code lines by category.
3. **Directories**: a folder tree sorted by code lines, with the language mix of each folder.
4. **Files**: the largest files, files by size, and a table of all files you can filter and sort (up to 5,000 rows; the JSON output has all of them).
5. **Complexity**: total and per 1,000 code lines, the most complex files, and hotspots.
6. **Tests**: test code against other code, per language.
7. **Duplication**: identical files and repeated blocks.
8. **TODO/FIXME**: every marker with its file and line.
9. **Dependencies**: packages from manifest files, and the build, package and CI tools found.
10. **Git**: branch, commits, contributors, commits per month and the most changed files.
11. **Skipped**: what was left out and why.

## What is counted

**Languages.** About 115 languages are recognised by file name (`Makefile`, `Dockerfile`, `CMakeLists.txt`, `Jenkinsfile`, `BUILD` and others), then by extension, then by the `#!` line of files without an extension. Extensions shared by more than one language get one fixed answer: `.h` is a C/C++ header, `.m` is Objective-C, `.pl` is Perl and `.v` is Verilog.

**Categories.** Each language is programming, markup and styles (HTML, CSS, templates), data and config (JSON, YAML, TOML, XML, Protocol Buffers and similar) or docs (Markdown, text). The language share counts only programming and markup, so a large JSON fixture or Android XML resources do not hide the code. Every category is still listed with its own totals.

**Lines.** Each line is code, comment or blank:

- a line with any code on it is code, even when it also has a comment;
- a line with only comments is a comment line;
- an empty or whitespace-only line is blank.

Strings are tracked, so `"http://..."` is not read as a comment. Block comments that nest (Rust, Swift, Kotlin, Haskell and others) are handled. Docstrings count as code. This is a fast heuristic, not a parser: a JavaScript regex containing `/*`, shell heredocs and nested string interpolation can be counted slightly differently from tools such as `cloc` or `tokei`.

**Complexity.** For programming languages, the decision points in code are counted per file: `if`, loops, `case`, `catch`, `&&`, `||`, ternaries, and the equivalents in each language (`elif`, `when`, `rescue`, `and`, `or`). Keywords in comments and strings are ignored. This is per file, not per function. Hotspots rank files by complexity times the number of commits that changed them.

**Tests.** A file is a test when its path contains a `test/`, `tests/`, `__tests__/` or `androidTest/` folder, or its name looks like `*.test.*`, `*.spec.*`, `*_test.go`, `*_test.py`, `test_*.py`, `*Test.java`, `*Test.kt` or `*_spec.rb`.

**Duplication.** Programming files are compared line by line after trimming. Blank, comment, import and brace-only lines are ignored. A run of 6 or more matching lines found more than once is a repeated block. Files with identical content are grouped separately and are not reported again as blocks.

**Markers.** `TODO`, `FIXME`, `HACK` and `XXX` in comments, when the marker starts the comment or is followed by `:` or `(`. A sentence such as "moves the TODO step" is not counted.

**Dependencies.** Read from `package.json`, `requirements*.txt`, `pyproject.toml` (PEP 621 and Poetry), `go.mod`, `Cargo.toml`, `pom.xml`, `build.gradle(.kts)`, `gradle/*.versions.toml`, `Gemfile`, `composer.json`, `pubspec.yaml` and `*.csproj`. Versions are shown as written. Nothing is looked up online, so there are no update or vulnerability checks.

**Git.** Runs when the folder is inside a git repository. It reads the newest 10,000 commits that touch the folder (change this with `--git-max-commits`), without merge commits and without following renames. Paths are relative to the folder, so a scan of a subfolder lines up with the files on disk. Authors are grouped by email, and `.mailmap` is respected.

## What is skipped

- **Folders always left out**: `.git`, `.repo`, `node_modules`, `bower_components`, `vendor`, `dist`, `build`, `out`, `target`, `.gradle`, `.idea`, `.venv`, `venv`, `__pycache__`, `.next`, `.nuxt`, `coverage`, `Pods`, `DerivedData`, `.dart_tool` and `.cxx`, at any depth.
- **Ignored paths**: everything matched by the `.gitignore` files inside the folder (turn off with `--no-gitignore`) and by `--exclude`.
- **Symlinks**: never followed, so the scan stays inside the folder and cannot loop.
- **Binary files**: any file with a NUL byte in its first 8 KB.
- **Large files**: files over `--max-file-size` (1 MB by default).
- **Generated files**:
  - lockfiles (`package-lock.json`, `yarn.lock`, `bun.lock`, `Cargo.lock`, `go.sum`, `poetry.lock` and similar);
  - `*.min.js` and `*.min.css`;
  - files with `@generated`, `DO NOT EDIT`, `DO NOT MODIFY` or "auto-generated" in their first 5 lines;
  - files whose lines average more than 500 characters.
- **Unrecognised files**: listed by extension with a count.
- **The report itself**, when it is written inside the folder being scanned.

## Build from source

You need [Bun](https://bun.sh) 1.4 or later.

```bash
bun install
bun run build                       # dist/code-analyzer for this machine
cp dist/code-analyzer ~/.local/bin/
```

`bun run build:all` builds every supported system into `dist/<os>-<arch>/` and writes the release files to `dist/release/`: an archive per system, `install.sh`, `install.ps1` and `SHA256SUMS`. It needs `tar` and `zip`, and the first run downloads the Bun runtime for each system.

## Development

```bash
bun test               # unit and end-to-end tests, including the compiled binary and install.sh
bun run typecheck      # tsc --noEmit
bun run dev -- <folder>
```

## Releasing

1. Set the new `version` in `package.json` and commit it.
2. Tag the commit and push the tag:

   ```bash
   git tag v0.2.0
   git push origin v0.2.0
   ```

The `release` workflow then checks that the tag matches `package.json`, runs the type check and tests, and builds every system. A Mac runner signs the two macOS builds ad hoc with `codesign`: the Intel build compiled on Linux keeps a signature that no longer matches the file, so macOS archives from CI differ from a local `build:all`. Next, it installs each build with the real installer on Linux (x64 and arm64), macOS (Apple silicon and Intel) and Windows, and runs it on a sample project. Only when all of that passes does it publish the GitHub release with the archives, `SHA256SUMS` and both install scripts.
