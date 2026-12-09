#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::thread;

const EXPORT_LINE: &str = r#"export PATH="$HOME/.local/bin:$PATH""#;

fn asset() -> String {
    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    format!("code-analyzer-{os}-{arch}.tar.gz")
}

fn sha256(path: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .or_else(|_| {
            Command::new("shasum")
                .args(["-a", "256"])
                .arg(path)
                .output()
        })
        .expect("sha256sum or shasum runs");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("a checksum")
        .to_string()
}

fn write_release(dir: &Path, archive: &Path, sum: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::copy(archive, dir.join(asset())).unwrap();
    fs::write(dir.join("SHA256SUMS"), format!("{sum}  {}\n", asset())).unwrap();
}

/// Answers GET requests with files under `root`, as a release download host would.
fn serve(stream: TcpStream, root: &Path) {
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|n| n > 0) && header != "\r\n" {
        header.clear();
    }
    let path = request
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .trim_start_matches('/');
    let body = if path.contains("..") {
        None
    } else {
        fs::read(root.join(path)).ok()
    };
    let (status, body) = match body {
        Some(body) => ("200 OK", body),
        None => ("404 Not Found", b"Not Found".to_vec()),
    };
    let mut stream = &stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(&body);
}

/// The base URL of a local server holding three releases: good, tampered (wrong checksum) and no-archive.
fn server() -> &'static str {
    static URL: OnceLock<String> = OnceLock::new();
    URL.get_or_init(|| {
        let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("install-test");
        let _ = fs::remove_dir_all(&work);
        let stage = work.join("stage");
        fs::create_dir_all(&stage).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_code-analyzer"),
            stage.join("code-analyzer"),
        )
        .unwrap();
        let archive = stage.join(asset());
        assert!(
            Command::new("tar")
                .arg("-czf")
                .arg(&archive)
                .arg("-C")
                .arg(&stage)
                .arg("code-analyzer")
                .status()
                .unwrap()
                .success()
        );
        let sum = sha256(&archive);

        let served = work.join("served");
        write_release(&served.join("good"), &archive, &sum);
        write_release(&served.join("tampered"), &archive, &"0".repeat(64));
        fs::create_dir_all(served.join("no-archive")).unwrap();
        fs::write(
            served.join("no-archive/SHA256SUMS"),
            format!("{sum}  {}\n", asset()),
        )
        .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let served = served.clone();
                thread::spawn(move || serve(stream, &served));
            }
        });
        url
    })
}

struct Install {
    code: i32,
    out: String,
    err: String,
    home: PathBuf,
    bin: PathBuf,
    _home_dir: Option<tempfile::TempDir>,
}

fn install(env: &[(&str, &str)], home: Option<&Path>) -> Install {
    let home_dir = home.is_none().then(|| {
        tempfile::Builder::new()
            .prefix("code-analyzer-test-")
            .tempdir()
            .unwrap()
    });
    let home = home.map_or_else(
        || home_dir.as_ref().unwrap().path().to_path_buf(),
        Path::to_path_buf,
    );
    let mut cmd = Command::new("sh");
    cmd.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("SHELL", "/bin/bash")
        .env("CODE_ANALYZER_BASE_URL", format!("{}good", server()));
    for (key, value) in env {
        cmd.env(key, value);
    }
    let out = cmd.output().expect("install.sh runs");
    Install {
        code: out.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
        bin: home.join(".local/bin/code-analyzer"),
        home,
        _home_dir: home_dir,
    }
}

fn count(file: &Path, line: &str) -> usize {
    fs::read_to_string(file).map_or(0, |text| text.split('\n').filter(|l| *l == line).count())
}

#[test]
fn installs_the_binary_and_adds_it_to_path_once_however_often_it_runs() {
    let rc = if cfg!(target_os = "macos") {
        ".bash_profile"
    } else {
        ".bashrc"
    };
    let first = install(&[], None);
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(first.out.contains(&format!(
        "Installed code-analyzer {} to {}",
        env!("CARGO_PKG_VERSION"),
        first.bin.display()
    )));
    assert!(
        first
            .out
            .contains("Try it: cd <project> && code-analyzer\n")
    );
    let version = Command::new(&first.bin).arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        concat!(env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(count(&first.home.join(rc), EXPORT_LINE), 1);

    let second = install(&[], Some(&first.home));
    assert_eq!(second.code, 0, "{}", second.err);
    assert!(second.out.contains("already adds"));
    assert_eq!(count(&first.home.join(rc), EXPORT_LINE), 1);
}

#[test]
fn adds_path_to_the_config_file_of_each_shell() {
    for (shell, rc, line) in [
        ("/bin/zsh", ".zshrc", EXPORT_LINE),
        (
            "/usr/bin/fish",
            ".config/fish/config.fish",
            r#"fish_add_path "$HOME/.local/bin""#,
        ),
        ("/bin/dash", ".profile", EXPORT_LINE),
    ] {
        let r = install(&[("SHELL", shell)], None);
        assert_eq!(r.code, 0, "{shell}: {}", r.err);
        assert_eq!(count(&r.home.join(rc), line), 1, "{shell}");
    }
}

#[test]
fn leaves_shell_config_alone_when_asked_or_when_the_folder_is_on_path() {
    let opt_out = install(&[("CODE_ANALYZER_NO_MODIFY_PATH", "1")], None);
    assert_eq!(opt_out.code, 0, "{}", opt_out.err);
    assert!(opt_out.out.contains("is not on your PATH"));
    assert!(!opt_out.home.join(".bashrc").exists() && !opt_out.home.join(".bash_profile").exists());

    let home = tempfile::Builder::new()
        .prefix("code-analyzer-test-")
        .tempdir()
        .unwrap();
    let path = format!("{}:/usr/bin:/bin", home.path().join(".local/bin").display());
    let on_path = install(&[("PATH", &path)], Some(home.path()));
    assert_eq!(on_path.code, 0, "{}", on_path.err);
    assert!(!home.path().join(".bashrc").exists() && !home.path().join(".bash_profile").exists());
}

#[test]
fn refuses_a_download_whose_checksum_does_not_match() {
    let r = install(
        &[("CODE_ANALYZER_BASE_URL", &format!("{}tampered", server()))],
        None,
    );
    assert_ne!(r.code, 0);
    assert!(
        r.err
            .contains(&format!("checksum mismatch for {}", asset())),
        "{}",
        r.err
    );
    assert!(!r.bin.exists());
}

#[test]
fn fails_clearly_when_the_release_or_the_archive_is_missing() {
    let no_release = install(
        &[("CODE_ANALYZER_BASE_URL", &format!("{}v9.9.9", server()))],
        None,
    );
    assert_ne!(no_release.code, 0);
    assert!(
        no_release.err.contains("could not download"),
        "{}",
        no_release.err
    );
    assert!(no_release.err.contains("Check the version"));
    assert!(!no_release.bin.exists());

    let no_archive = install(
        &[("CODE_ANALYZER_BASE_URL", &format!("{}no-archive", server()))],
        None,
    );
    assert_ne!(no_archive.code, 0);
    assert!(
        no_archive.err.contains(&format!(
            "could not download {}no-archive/{}",
            server(),
            asset()
        )),
        "{}",
        no_archive.err
    );
    assert!(!no_archive.bin.exists());
}
