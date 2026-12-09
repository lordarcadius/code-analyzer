use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use regex::Regex;

use crate::export::Format;
use crate::js;

/// The person's Documents folder.
/// - Linux: XDG_DOCUMENTS_DIR from user-dirs.dirs, the file `xdg-user-dir` reads.
/// - A missing file or key, or a value of $HOME itself (the XDG way of saying "none"), falls back to ~/Documents.
pub fn documents_dir(home: &Path, platform: &str, xdg_config_home: Option<&str>) -> PathBuf {
    let fallback = home.join("Documents");
    if platform != "linux" {
        return fallback;
    }
    let config = match xdg_config_home.filter(|c| !c.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home.join(".config"),
    };
    let Ok(bytes) = fs::read(config.join("user-dirs.dirs")) else {
        return fallback;
    };
    let text = String::from_utf8_lossy(&bytes);
    let key = Regex::new(r#"(?:^|[\n\r\x{2028}\x{2029}])XDG_DOCUMENTS_DIR="([^"]*)""#)
        .expect("a valid pattern");
    let Some(value) = key.captures(&text).map(|c| c[1].to_string()) else {
        return fallback;
    };
    let home_text = home.to_string_lossy();
    let dir = match value.strip_prefix("$HOME") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home_text}{rest}"),
        _ => value,
    };
    let dir = dir.trim_end_matches('/');
    if dir.starts_with('/') && dir != home_text.trim_end_matches('/') {
        PathBuf::from(dir)
    } else {
        fallback
    }
}

/// The folder's name made safe as a file name on every system, with the format's extension.
pub fn report_file_name(folder: &Path, extension: &str) -> String {
    let name: String = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if matches!(
                c,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f'
            ) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_end_matches(['.', ' ']);
    format!(
        "{}.{extension}",
        if name.is_empty() { "project" } else { name }
    )
}

pub fn default_report_path(folder: &Path, extension: &str) -> std::io::Result<PathBuf> {
    let home = std::env::home_dir().unwrap_or_default();
    let xdg_config_home = std::env::var("XDG_CONFIG_HOME").ok();
    js::resolve(
        &documents_dir(&home, std::env::consts::OS, xdg_config_home.as_deref())
            .join("CodeAnalyzer")
            .join(report_file_name(folder, extension)),
    )
}

#[derive(Debug, PartialEq)]
pub enum Dest {
    Stdout,
    File(PathBuf),
    /// `~/Documents/CodeAnalyzer/<folder name>.<format>`
    Default,
}

fn extension_format(path: &str) -> Option<Format> {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .and_then(Format::from_name)
}

/// Where each format goes.
/// - Formats come from --format, else the extension of -o, else HTML; `--json <file>` adds JSON.
/// - `-` is standard output, for one text format only.
/// - With several formats, -o is a base name that each format adds its extension to.
pub fn plan_outputs(
    formats: &[Format],
    output: Option<&str>,
    json: Option<&str>,
) -> Result<Vec<(Format, Dest)>, String> {
    let mut main: Vec<Format> = if formats.is_empty() {
        vec![output.and_then(extension_format).unwrap_or(Format::Html)]
    } else {
        formats.to_vec()
    };
    let several = main.len() > 1;
    if json.is_some() {
        main.retain(|&f| f != Format::Json);
    }
    let mut planned: Vec<(Format, Dest)> = match output {
        None => main.iter().map(|&f| (f, Dest::Default)).collect(),
        Some("-") => match main.as_slice() {
            [] => Vec::new(),
            [one] if one.is_text() => vec![(*one, Dest::Stdout)],
            _ => {
                let text: Vec<&str> = Format::ALL
                    .iter()
                    .filter(|f| f.is_text())
                    .map(|f| f.name())
                    .collect();
                return Err(format!(
                    "-o - writes one text format to standard output: {}.",
                    text.join(", ")
                ));
            }
        },
        Some(path) if !several => main.iter().map(|&f| (f, Dest::File(path.into()))).collect(),
        Some(path) => {
            let base = match extension_format(path) {
                Some(f) => &path[..path.len() - f.name().len() - 1],
                None => path,
            };
            main.iter()
                .map(|&f| (f, Dest::File(format!("{base}.{}", f.name()).into())))
                .collect()
        }
    };
    if let Some(json) = json {
        planned.push((
            Format::Json,
            if json == "-" {
                Dest::Stdout
            } else {
                Dest::File(json.into())
            },
        ));
    }
    if planned.iter().filter(|(_, d)| *d == Dest::Stdout).count() > 1 {
        return Err("Only one output can go to standard output (-).".into());
    }
    Ok(planned)
}

#[derive(Debug, PartialEq)]
pub struct Launch {
    pub cmd: Vec<String>,
    /// Wait for the exit code; false for a browser run directly, which may run until its window closes.
    pub wait: bool,
}

#[cfg(all(unix, not(target_os = "macos")))]
const KNOWN_BROWSERS: [&str; 7] = [
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "microsoft-edge",
    "brave-browser",
    "firefox",
];

/// Linux commands to try in order.
/// - The default web browser (the http handler, not the .html handler, which can be any app) through gtk-launch, then its binary.
/// - Then known browsers, and xdg-open last.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn linux_launches(
    url: &str,
    default_browser: &str,
    which: impl Fn(&str) -> Option<String>,
) -> Vec<Launch> {
    let mut launches = Vec::new();
    let id = js::trim(default_browser);
    if let Some(name) = id.strip_suffix(".desktop") {
        if let Some(gtk_launch) = which("gtk-launch") {
            launches.push(Launch {
                cmd: vec![gtk_launch, id.into(), url.into()],
                wait: true,
            });
        }
        if let Some(bin) = which(name) {
            launches.push(Launch {
                cmd: vec![bin, url.into()],
                wait: false,
            });
        }
    }
    for name in KNOWN_BROWSERS {
        if let Some(bin) = which(name)
            && !launches.iter().any(|l| l.cmd[0] == bin)
        {
            launches.push(Launch {
                cmd: vec![bin, url.into()],
                wait: false,
            });
        }
    }
    if let Some(xdg_open) = which("xdg-open") {
        launches.push(Launch {
            cmd: vec![xdg_open, url.into()],
            wait: true,
        });
    }
    launches
}

/// The first executable called `bin` on PATH.
#[cfg(all(unix, not(target_os = "macos")))]
fn which(bin: &str) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(bin))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_default_browser() -> String {
    match Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        _ => String::new(),
    }
}

/// Starts the command in its own process group, so the browser outlives the terminal.
fn launch(l: &Launch) -> bool {
    let mut cmd = Command::new(&l.cmd[0]);
    cmd.args(&l.cmd[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    match cmd.spawn() {
        Err(_) => false,
        Ok(mut child) if l.wait => child.wait().is_ok_and(|s| s.success()),
        Ok(_) => true,
    }
}

/// Opens the file in a web browser; false when there is no display or nothing could be started.
pub fn open_in_browser(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    let launches = [Launch {
        cmd: vec!["open".into(), path.to_string_lossy().into_owned()],
        wait: true,
    }];
    #[cfg(windows)]
    let launches = [Launch {
        cmd: vec![
            "rundll32".into(),
            "url.dll,FileProtocolHandler".into(),
            path.to_string_lossy().into_owned(),
        ],
        wait: false,
    }];
    #[cfg(all(unix, not(target_os = "macos")))]
    let launches = {
        let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        if !set("DISPLAY") && !set("WAYLAND_DISPLAY") {
            return false;
        }
        linux_launches(&js::file_url(path), &linux_default_browser(), which)
    };
    launches.iter().any(launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{temp_dir, write_tree};

    fn linux_home(user_dirs: Option<&str>) -> tempfile::TempDir {
        let home = temp_dir();
        if let Some(text) = user_dirs {
            write_tree(home.path(), &[(".config/user-dirs.dirs", text)]);
        }
        home
    }

    #[test]
    #[cfg(unix)] // `$HOME/...` resolves only against a POSIX home path
    fn reads_xdg_documents_dir_on_linux() {
        let home = linux_home(Some(
            "XDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n",
        ));
        assert_eq!(
            documents_dir(home.path(), "linux", None),
            home.path().join("Dokumente")
        );
    }

    #[test]
    fn reads_user_dirs_dirs_from_xdg_config_home() {
        let home = linux_home(None);
        let config = home.path().join("conf");
        write_tree(
            &config,
            &[("user-dirs.dirs", "XDG_DOCUMENTS_DIR=\"/srv/docs/\"\n")],
        );
        assert_eq!(
            documents_dir(home.path(), "linux", config.to_str()),
            PathBuf::from("/srv/docs")
        );
    }

    #[test]
    fn falls_back_to_documents_when_the_file_the_key_or_a_real_folder_is_missing() {
        for user_dirs in [
            None,
            Some("XDG_DESKTOP_DIR=\"$HOME/Desktop\"\n"),
            Some("XDG_DOCUMENTS_DIR=\"$HOME/\"\n"),
            Some("XDG_DOCUMENTS_DIR=\"Documents\"\n"),
        ] {
            let home = linux_home(user_dirs);
            assert_eq!(
                documents_dir(home.path(), "linux", None),
                home.path().join("Documents"),
                "{user_dirs:?}"
            );
        }
    }

    #[test]
    fn uses_documents_on_macos_and_windows() {
        let home = linux_home(Some("XDG_DOCUMENTS_DIR=\"$HOME/Elsewhere\"\n"));
        assert_eq!(
            documents_dir(home.path(), "macos", None),
            home.path().join("Documents")
        );
        assert_eq!(
            documents_dir(home.path(), "windows", None),
            home.path().join("Documents")
        );
    }

    #[test]
    fn report_file_name_makes_the_folder_name_safe_as_a_file_name() {
        for (folder, name) in [
            ("/home/me/PrimeClock", "PrimeClock.html"),
            ("/home/me/PrimeClock/", "PrimeClock.html"),
            ("/tmp/a:b?c", "a-b-c.html"),
            ("/tmp/name. ", "name.html"),
            ("/", "project.html"),
        ] {
            assert_eq!(report_file_name(Path::new(folder), "html"), name);
        }
    }

    #[test]
    fn plans_outputs_from_format_output_and_json() {
        use Dest::{Default, File, Stdout};
        use Format::{Csv, Html, Json, Md};
        let file = |p: &str| File(PathBuf::from(p));
        let plan = |formats: &[Format], output: Option<&str>, json: Option<&str>| {
            plan_outputs(formats, output, json)
        };
        assert_eq!(plan(&[], None, None), Ok(vec![(Html, Default)]));
        assert_eq!(plan(&[], Some("r.md"), None), Ok(vec![(Md, file("r.md"))]));
        assert_eq!(
            plan(&[], Some("r.txt"), None),
            Ok(vec![(Html, file("r.txt"))])
        );
        assert_eq!(plan(&[], Some("-"), None), Ok(vec![(Html, Stdout)]));
        assert_eq!(plan(&[Json], Some("-"), None), Ok(vec![(Json, Stdout)]));
        assert_eq!(
            plan(&[Html, Csv], Some("out/r.html"), None),
            Ok(vec![(Html, file("out/r.html")), (Csv, file("out/r.csv"))])
        );
        assert_eq!(
            plan(&[Html, Md], Some("out/r"), None),
            Ok(vec![(Html, file("out/r.html")), (Md, file("out/r.md"))])
        );
        assert_eq!(
            plan(&[Md, Json], None, None),
            Ok(vec![(Md, Default), (Json, Default)])
        );
        assert_eq!(
            plan(&[], None, Some("d.json")),
            Ok(vec![(Html, Default), (Json, file("d.json"))])
        );
        assert_eq!(
            plan(&[Html, Json], Some("r.html"), Some("-")),
            Ok(vec![(Html, file("r.html")), (Json, Stdout)])
        );
        assert_eq!(
            plan(&[Json], Some("-"), Some("d.json")),
            Ok(vec![(Json, file("d.json"))])
        );
        assert!(plan(&[Html, Md], Some("-"), None).is_err());
        assert!(plan(&[Format::Xlsx], Some("-"), None).is_err());
        assert!(plan(&[], Some("-"), None).is_ok());
        assert_eq!(
            plan(&[], Some("-"), Some("-")),
            Err("Only one output can go to standard output (-).".into())
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    mod linux {
        use super::super::*;

        const URL: &str = "file:///tmp/r.html";

        fn installed(names: &'static [&'static str]) -> impl Fn(&str) -> Option<String> {
            move |bin| names.contains(&bin).then(|| format!("/usr/bin/{bin}"))
        }

        fn launch(cmd: &[&str], wait: bool) -> Launch {
            Launch {
                cmd: cmd.iter().map(|s| s.to_string()).collect(),
                wait,
            }
        }

        #[test]
        fn tries_the_default_web_browser_first_then_known_browsers_then_xdg_open() {
            let launches = linux_launches(
                URL,
                "google-chrome.desktop\n",
                installed(&["gtk-launch", "google-chrome", "firefox", "xdg-open"]),
            );
            assert_eq!(
                launches,
                [
                    launch(&["/usr/bin/gtk-launch", "google-chrome.desktop", URL], true),
                    launch(&["/usr/bin/google-chrome", URL], false),
                    launch(&["/usr/bin/firefox", URL], false),
                    launch(&["/usr/bin/xdg-open", URL], true),
                ]
            );
        }

        #[test]
        fn skips_the_default_browser_when_none_is_set() {
            let launches =
                linux_launches(URL, "", installed(&["gtk-launch", "firefox", "xdg-open"]));
            let first: Vec<&str> = launches.iter().map(|l| l.cmd[0].as_str()).collect();
            assert_eq!(first, ["/usr/bin/firefox", "/usr/bin/xdg-open"]);
        }
    }
}
