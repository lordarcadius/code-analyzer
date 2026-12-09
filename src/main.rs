mod aggregate;
mod analyze;
mod count;
mod dependencies;
mod duplicates;
mod git;
mod js;
mod languages;
mod output;
mod report;
mod scan;
#[cfg(test)]
mod test_support;
mod types;

use std::collections::VecDeque;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::analyze::{AnalyzeOptions, analyze};
use crate::output::{default_report_path, open_in_browser};
use crate::report::format::{fmt, pct};
use crate::report::render_html;
use crate::types::GitResult;

const USAGE: &str = "Usage: code-analyzer [folder] [options]

Analyses the source code in [folder] (default: the current folder), writes an offline HTML report
and opens it in your web browser.

Options:
  -o, --output <file>        Report file (default: ~/Documents/CodeAnalyzer/<folder name>.html)
      --no-open              Do not open the report in a browser
      --open                 Open the report even when not run in a terminal
      --json <file>          Also write the raw data as JSON
      --exclude <glob>       Leave out matching paths, relative to the folder (repeatable)
      --no-gitignore         Do not follow .gitignore files
      --no-duplicates        Skip the repeated-block search (saves memory on very large trees)
      --no-git               Skip git history insights
      --git-max-commits <n>  Newest commits to read (default: 10000, 0 for all)
      --max-file-size <KB>   Skip files larger than this (default: 1024)
  -h, --help                 Show this help
  -v, --version              Show the version";

struct OptionSpec {
    name: &'static str,
    short: Option<char>,
    takes_value: bool,
}

const OPTIONS: [OptionSpec; 12] = [
    OptionSpec {
        name: "output",
        short: Some('o'),
        takes_value: true,
    },
    OptionSpec {
        name: "open",
        short: None,
        takes_value: false,
    },
    OptionSpec {
        name: "no-open",
        short: None,
        takes_value: false,
    },
    OptionSpec {
        name: "json",
        short: None,
        takes_value: true,
    },
    OptionSpec {
        name: "exclude",
        short: None,
        takes_value: true,
    },
    OptionSpec {
        name: "no-gitignore",
        short: None,
        takes_value: false,
    },
    OptionSpec {
        name: "no-duplicates",
        short: None,
        takes_value: false,
    },
    OptionSpec {
        name: "no-git",
        short: None,
        takes_value: false,
    },
    OptionSpec {
        name: "git-max-commits",
        short: None,
        takes_value: true,
    },
    OptionSpec {
        name: "max-file-size",
        short: None,
        takes_value: true,
    },
    OptionSpec {
        name: "help",
        short: Some('h'),
        takes_value: false,
    },
    OptionSpec {
        name: "version",
        short: Some('v'),
        takes_value: false,
    },
];

fn spec(name: &str) -> Option<&'static OptionSpec> {
    OPTIONS.iter().find(|o| o.name == name)
}

fn long_for_short(short: char) -> String {
    OPTIONS
        .iter()
        .find(|o| o.short == Some(short))
        .map_or_else(|| short.to_string(), |o| o.name.to_string())
}

fn takes_value(name: &str) -> bool {
    spec(name).is_some_and(|o| o.takes_value)
}

struct OptionToken {
    name: String,
    raw: String,
    value: Option<String>,
    inline: bool,
}

enum Token {
    Option(OptionToken),
    /// The index of the argument.
    Positional(usize),
}

/// Splits arguments the way `util.parseArgs` in Bun does.
/// - A string option takes the next argument as its value, whatever it is; strict checks reject it later.
/// - Letters of a short group report their bare letter in errors.
fn tokenize(args: &[String]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest: VecDeque<(usize, String)> = args.iter().cloned().enumerate().collect();
    while let Some((index, arg)) = rest.pop_front() {
        let chars: Vec<char> = arg.chars().collect();
        let short_like = chars.len() >= 2 && chars[0] == '-' && chars[1] != '-';
        if arg == "--" {
            tokens.extend(rest.drain(..).map(|(i, _)| Token::Positional(i)));
            break;
        }
        if short_like && chars.len() == 2 {
            let name = long_for_short(chars[1]);
            let value = if takes_value(&name) {
                rest.pop_front().map(|(_, v)| v)
            } else {
                None
            };
            tokens.push(Token::Option(OptionToken {
                name,
                raw: arg,
                value,
                inline: false,
            }));
        } else if short_like && !takes_value(&long_for_short(chars[1])) {
            for (i, &c) in chars.iter().enumerate().skip(1) {
                let name = long_for_short(c);
                if takes_value(&name) && i < chars.len() - 1 {
                    tokens.push(Token::Option(OptionToken {
                        name,
                        raw: c.to_string(),
                        value: Some(chars[i + 1..].iter().collect()),
                        inline: true,
                    }));
                    break;
                }
                let value = if takes_value(&name) {
                    rest.pop_front().map(|(_, v)| v)
                } else {
                    None
                };
                tokens.push(Token::Option(OptionToken {
                    name,
                    raw: c.to_string(),
                    value,
                    inline: false,
                }));
            }
        } else if short_like {
            tokens.push(Token::Option(OptionToken {
                name: long_for_short(chars[1]),
                raw: format!("-{}", chars[1]),
                value: Some(chars[2..].iter().collect()),
                inline: true,
            }));
        } else if chars.len() > 2 && arg.starts_with("--") {
            match arg.char_indices().skip(3).find(|&(_, c)| c == '=') {
                None => {
                    let name = arg[2..].to_string();
                    let value = if takes_value(&name) {
                        rest.pop_front().map(|(_, v)| v)
                    } else {
                        None
                    };
                    tokens.push(Token::Option(OptionToken {
                        name,
                        raw: arg,
                        value,
                        inline: false,
                    }));
                }
                Some((eq, _)) => {
                    let name = arg[2..eq].to_string();
                    tokens.push(Token::Option(OptionToken {
                        raw: format!("--{name}"),
                        value: Some(arg[eq + 1..].to_string()),
                        name,
                        inline: true,
                    }));
                }
            }
        } else {
            tokens.push(Token::Positional(index));
        }
    }
    tokens
}

#[derive(Default)]
struct Values {
    output: Option<String>,
    json: Option<String>,
    exclude: Vec<String>,
    git_max_commits: Option<String>,
    max_file_size: Option<String>,
    flags: Vec<&'static str>,
}

/// The strict checks of `util.parseArgs`, with its error messages.
fn check(token: &OptionToken) -> Result<&'static OptionSpec, String> {
    let raw = &token.raw;
    let Some(spec) = spec(&token.name) else {
        return Err(format!(
            "Unknown option '{raw}'. To specify a positional argument starting with a '-', place it at the end of the command after '--', as in '-- \"{raw}\""
        ));
    };
    let short_and_long = format!(
        "{}--{}",
        spec.short.map(|s| format!("-{s}, ")).unwrap_or_default(),
        spec.name
    );
    match (&token.value, spec.takes_value) {
        (None, true) => {
            return Err(format!(
                "Option '{short_and_long} <value>' argument missing"
            ));
        }
        (Some(_), false) => {
            return Err(format!(
                "Option '{short_and_long}' does not take an argument"
            ));
        }
        _ => {}
    }
    if let Some(value) = &token.value
        && !token.inline
        && value.chars().count() > 1
        && value.starts_with('-')
    {
        let example = if raw.starts_with("--") {
            format!("'{raw}=-XYZ'")
        } else {
            format!("'--{}=-XYZ' or '{raw}-XYZ'", spec.name)
        };
        return Err(format!(
            "Option '{raw}' argument is ambiguous.\nDid you forget to specify the option argument for '{raw}'?\nTo specify an option argument starting with a dash use {example}."
        ));
    }
    Ok(spec)
}

struct RunOptions {
    folder: OsString,
    output: Option<String>,
    json: Option<String>,
    open: bool,
    excludes: Vec<String>,
    use_gitignore: bool,
    duplicates: bool,
    git: bool,
    git_max_commits: u64,
    max_file_size: u64,
}

enum Cli {
    Help,
    Version,
    Run(RunOptions),
}

fn positive_int(value: Option<&str>, fallback: u64, flag: &str) -> Result<u64, String> {
    match value {
        None => Ok(fallback),
        Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(v.parse().unwrap_or(u64::MAX))
        }
        Some(v) => Err(format!("{flag} needs a whole number, got \"{v}\"")),
    }
}

/// Options are read from the lossy UTF-8 form; the folder keeps its exact bytes.
fn parse(args: &[OsString], stdout_is_tty: bool) -> Result<Cli, String> {
    let lossy: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut values = Values::default();
    let mut positionals = Vec::new();
    for token in tokenize(&lossy) {
        let token = match token {
            Token::Positional(index) => {
                positionals.push(args[index].clone());
                continue;
            }
            Token::Option(t) => t,
        };
        let spec = check(&token)?;
        match (spec.name, token.value) {
            ("output", value) => values.output = value,
            ("json", value) => values.json = value,
            ("exclude", Some(value)) => values.exclude.push(value),
            ("git-max-commits", value) => values.git_max_commits = value,
            ("max-file-size", value) => values.max_file_size = value,
            (flag, _) => values.flags.push(flag),
        }
    }
    let flag = |name: &str| values.flags.contains(&name);
    if flag("help") {
        return Ok(Cli::Help);
    }
    if flag("version") {
        return Ok(Cli::Version);
    }
    if positionals.len() > 1 {
        return Err("Give at most one folder.".into());
    }
    let git_max_commits = positive_int(
        values.git_max_commits.as_deref(),
        10000,
        "--git-max-commits",
    )?;
    let max_file_size = positive_int(values.max_file_size.as_deref(), 1024, "--max-file-size")?
        .saturating_mul(1024);
    Ok(Cli::Run(RunOptions {
        folder: positionals.pop().unwrap_or_else(|| ".".into()),
        output: values.output.filter(|o| !o.is_empty()),
        json: values.json.filter(|j| !j.is_empty()),
        open: !flag("no-open") && (flag("open") || stdout_is_tty),
        excludes: values.exclude,
        use_gitignore: !flag("no-gitignore"),
        duplicates: !flag("no-duplicates"),
        git: !flag("no-git"),
        git_max_commits,
        max_file_size,
    }))
}

fn write_file(path: &Path, contents: &str) -> io::Result<()> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, contents))
        .map_err(|err| js::path_error(err, "open", path))
}

fn run(args: &[OsString]) -> Result<u8, Box<dyn Error>> {
    let opts = match parse(args, io::stdout().is_terminal()) {
        Err(message) => {
            eprintln!("code-analyzer: {message}\n\n{USAGE}");
            return Ok(2);
        }
        Ok(Cli::Help) => {
            println!("{USAGE}");
            return Ok(0);
        }
        Ok(Cli::Version) => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        Ok(Cli::Run(opts)) => opts,
    };
    let folder = js::resolve(Path::new(&opts.folder))?;
    let output = match &opts.output {
        Some(path) => js::resolve(Path::new(path))?,
        None => default_report_path(&folder)?,
    };
    let json: Option<PathBuf> = opts
        .json
        .as_deref()
        .map(|path| js::resolve(Path::new(path)))
        .transpose()?;
    if !fs::metadata(&folder).is_ok_and(|m| m.is_dir()) {
        eprintln!("code-analyzer: {} is not a folder.", folder.display());
        return Ok(1);
    }

    let tty = io::stderr().is_terminal();
    let progress = |done: usize, total: usize| {
        eprint!(
            "\rReading files: {} of {}",
            fmt(done as u64),
            fmt(total as u64)
        )
    };
    let stage = |stage: &str| eprint!("\n{stage}...");
    let report = analyze(
        &AnalyzeOptions {
            root: folder,
            use_gitignore: opts.use_gitignore,
            excludes: opts.excludes,
            max_file_size: opts.max_file_size,
            duplicates: opts.duplicates,
            git: opts.git,
            git_max_commits: opts.git_max_commits,
            skip_paths: [Some(output.clone()), json.clone()]
                .into_iter()
                .flatten()
                .collect(),
            now_ms: None,
        },
        tty.then_some(&progress),
        tty.then_some(&stage),
    )?;
    if tty {
        eprintln!();
    }

    if let Err(err) = write_file(&output, &render_html(&report)) {
        eprintln!(
            "code-analyzer: could not write the report to {}: {err}. Choose another file with -o.",
            output.display()
        );
        return Ok(1);
    }
    if let Some(json) = &json {
        write_file(json, &js::stringify_pretty(&report))?;
    }

    let top: Vec<String> = report
        .languages
        .iter()
        .filter(|l| l.category.is_source())
        .take(5)
        .map(|l| format!("{} {}", l.name, pct(l.share.unwrap_or(0.0))))
        .collect();
    let t = &report.totals;
    println!(
        "Analysed {} files ({} lines, {} code) in {} s",
        fmt(t.files),
        fmt(t.lines),
        fmt(t.code),
        js::to_fixed(report.meta.duration_ms as f64 / 1000.0, 1)
    );
    if !top.is_empty() {
        println!("Languages: {}", top.join(", "));
    }
    if let GitResult::Skipped(reason) = &report.git
        && opts.git
    {
        println!("Git insights skipped: {reason}");
    }
    println!("Report: {}", output.display());
    if let Some(json) = &json {
        println!("JSON: {}", json.display());
    }
    if opts.open && !open_in_browser(&output) {
        eprintln!(
            "code-analyzer: could not open a browser. Open {} in a browser.",
            output.display()
        );
    }
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("code-analyzer: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Cli, String> {
        parse(&args.iter().map(OsString::from).collect::<Vec<_>>(), false)
    }

    fn error(args: &[&str]) -> String {
        match parse_args(args) {
            Err(message) => message,
            Ok(_) => panic!("{args:?} parsed"),
        }
    }

    fn run_opts(args: &[&str]) -> RunOptions {
        match parse_args(args) {
            Ok(Cli::Run(opts)) => opts,
            Ok(_) => panic!("{args:?} did not ask for a run"),
            Err(message) => panic!("{args:?}: {message}"),
        }
    }

    const HINT: &str = "To specify a positional argument starting with a '-', place it at the end of the command after '--', as in";

    #[test]
    fn usage_errors_match_node_parse_args() {
        assert_eq!(
            error(&["--no-such-flag"]),
            format!("Unknown option '--no-such-flag'. {HINT} '-- \"--no-such-flag\"")
        );
        assert_eq!(
            error(&["-x"]),
            format!("Unknown option '-x'. {HINT} '-- \"-x\"")
        );
        assert_eq!(
            error(&["-hx"]),
            format!("Unknown option 'x'. {HINT} '-- \"x\"")
        );
        assert_eq!(
            error(&["-h=1"]),
            format!("Unknown option '='. {HINT} '-- \"=\"")
        );
        assert_eq!(
            error(&["--=x"]),
            format!("Unknown option '--=x'. {HINT} '-- \"--=x\"")
        );
        assert_eq!(
            error(&["--help", "--bogus"]),
            format!("Unknown option '--bogus'. {HINT} '-- \"--bogus\"")
        );
        assert_eq!(
            error(&["-o"]),
            "Option '-o, --output <value>' argument missing"
        );
        assert_eq!(
            error(&["-ho"]),
            "Option '-o, --output <value>' argument missing"
        );
        assert_eq!(
            error(&["--json"]),
            "Option '--json <value>' argument missing"
        );
        assert_eq!(
            error(&["--open=yes"]),
            "Option '--open' does not take an argument"
        );
        assert_eq!(
            error(&["--version="]),
            "Option '-v, --version' does not take an argument"
        );
        assert_eq!(
            error(&["-o", "--json", "x"]),
            "Option '-o' argument is ambiguous.\nDid you forget to specify the option argument for '-o'?\nTo specify an option argument starting with a dash use '--output=-XYZ' or '-o-XYZ'."
        );
        assert_eq!(
            error(&["-ho", "-x"]),
            "Option 'o' argument is ambiguous.\nDid you forget to specify the option argument for 'o'?\nTo specify an option argument starting with a dash use '--output=-XYZ' or 'o-XYZ'."
        );
        assert_eq!(
            error(&["--exclude", "--no-git"]),
            "Option '--exclude' argument is ambiguous.\nDid you forget to specify the option argument for '--exclude'?\nTo specify an option argument starting with a dash use '--exclude=-XYZ'."
        );
        assert_eq!(error(&["a", "--", "b"]), "Give at most one folder.");
        assert_eq!(
            error(&["--git-max-commits=-1"]),
            "--git-max-commits needs a whole number, got \"-1\""
        );
        assert_eq!(
            error(&["--git-max-commits", "abc", "--max-file-size", "abc"]),
            "--git-max-commits needs a whole number, got \"abc\""
        );
        assert_eq!(
            error(&["--max-file-size", "1.5"]),
            "--max-file-size needs a whole number, got \"1.5\""
        );
    }

    #[test]
    fn reads_values_flags_and_positionals() {
        let opts = run_opts(&[
            "src",
            "-ox.html",
            "--json=",
            "--exclude",
            "a/**",
            "--exclude=b",
            "--no-git",
            "--open",
            "--max-file-size",
            "2",
        ]);
        assert_eq!(opts.folder, "src");
        assert_eq!(opts.output.as_deref(), Some("x.html"));
        assert_eq!(opts.json, None);
        assert_eq!(opts.excludes, ["a/**", "b"]);
        assert!(!opts.git && opts.open && opts.use_gitignore && opts.duplicates);
        assert_eq!((opts.git_max_commits, opts.max_file_size), (10000, 2048));

        assert_eq!(run_opts(&["--output", "-"]).output.as_deref(), Some("-"));
        assert_eq!(run_opts(&["--", "--help"]).folder, "--help");
        assert_eq!(run_opts(&["-"]).folder, "-");
        assert_eq!(run_opts(&["-o", ""]).output, None);
        assert!(!run_opts(&["--open", "--no-open"]).open);
        assert!(matches!(parse_args(&["-vh"]), Ok(Cli::Help)));
        assert!(matches!(parse_args(&["-ho="]), Ok(Cli::Help)));
        assert!(matches!(
            parse_args(&["--version", "a", "b"]),
            Ok(Cli::Version)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_exact_bytes_of_a_folder_that_is_not_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let folder = OsString::from_vec(b"p\xff".to_vec());
        let exclude = OsString::from_vec(b"x\xfe".to_vec());
        for args in [
            vec!["--exclude".into(), exclude, folder.clone()],
            vec!["--".into(), folder.clone()],
        ] {
            match parse(&args, false) {
                Ok(Cli::Run(opts)) => assert_eq!(opts.folder, folder),
                _ => panic!("{args:?} did not ask for a run"),
            }
        }
    }
}
