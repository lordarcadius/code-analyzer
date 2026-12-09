use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_code-analyzer");

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn fixture() -> PathBuf {
    root().join("test/fixtures/sample")
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn run_in(cwd: &Path, args: &[&str], env: &[(&str, &Path)]) -> Run {
    let mut cmd = Command::new(BIN);
    cmd.args(args).current_dir(cwd);
    for (key, value) in env {
        cmd.env(key, value);
    }
    let out = cmd.output().expect("the binary runs");
    Run {
        code: out.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn run(args: &[&str]) -> Run {
    run_in(root(), args, &[])
}

fn temp_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("code-analyzer-test-")
        .tempdir()
        .expect("a temporary folder")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("the JSON report exists"))
        .expect("valid JSON")
}

fn names(values: &Value, key: &str) -> Vec<String> {
    let mut names: Vec<String> = values
        .as_array()
        .expect("an array")
        .iter()
        .map(|v| v[key].as_str().expect("a name").to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn analyses_the_sample_project_and_writes_the_html_and_json_reports() {
    let out = temp_dir();
    let html = out.path().join("report.html");
    let json = out.path().join("report.json");
    let fixture = fixture();
    let r = run(&[
        fixture.to_str().unwrap(),
        "-o",
        html.to_str().unwrap(),
        "--json",
        json.to_str().unwrap(),
        "--no-git",
    ]);
    assert_eq!(r.code, 0);
    assert!(r.out.contains(&format!("Report: {}", html.display())));
    let page = fs::read_to_string(&html).expect("the HTML report exists");
    assert!(page.contains("<title>sample: code report</title>"));
    assert!(page.contains("<h1>sample</h1>"));

    let report = read_json(&json);
    assert_eq!(report["meta"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        names(&report["languages"], "name"),
        [
            "CSS",
            "HTML",
            "JSON",
            "Java",
            "JavaScript",
            "Markdown",
            "Python",
            "Shell",
            "Text",
            "TypeScript"
        ]
    );
    let deploy = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "scripts/deploy")
        .expect("scripts/deploy is counted");
    assert_eq!(deploy["language"], "Shell");
    assert_eq!(
        report["markers"]["counts"],
        serde_json::json!({ "TODO": 1, "FIXME": 1, "HACK": 1, "XXX": 0 })
    );
    assert_eq!(
        names(&report["dependencies"]["dependencies"], "name"),
        ["left-pad", "requests", "rich", "typescript"]
    );
    assert_eq!(report["tests"]["testFiles"], 1);
    assert_eq!(
        report["git"],
        serde_json::json!({ "ok": false, "reason": "turned off with --no-git" })
    );
}

#[test]
fn no_duplicates_turns_off_the_repeated_block_search() {
    let out = temp_dir();
    let json = out.path().join("report.json");
    let fixture = fixture();
    let html = out.path().join("report.html");
    let r = run(&[
        fixture.to_str().unwrap(),
        "-o",
        html.to_str().unwrap(),
        "--json",
        json.to_str().unwrap(),
        "--no-git",
        "--no-duplicates",
    ]);
    assert_eq!(r.code, 0);
    assert_eq!(read_json(&json)["duplication"]["searched"], false);
}

#[test]
fn analyses_the_current_folder_when_no_folder_is_given() {
    let out = temp_dir();
    let json = out.path().join("report.json");
    let html = out.path().join("report.html");
    let r = run_in(
        &fixture(),
        &[
            "-o",
            html.to_str().unwrap(),
            "--json",
            json.to_str().unwrap(),
            "--no-git",
        ],
        &[],
    );
    assert_eq!(r.code, 0);
    assert_eq!(read_json(&json)["meta"]["name"], "sample");
}

#[test]
fn without_o_writes_the_report_to_documents_and_overwrites_it_on_the_next_run() {
    let home = temp_dir();
    let config = home.path().join(".config");
    let env = [
        ("HOME", home.path()),
        ("USERPROFILE", home.path()),
        ("XDG_CONFIG_HOME", config.as_path()),
    ];
    let report = home
        .path()
        .join("Documents")
        .join("CodeAnalyzer")
        .join("sample.html");
    let fixture = fixture();
    let first = run_in(root(), &[fixture.to_str().unwrap(), "--no-git"], &env);
    assert_eq!(first.code, 0);
    assert!(first.out.contains(&format!("Report: {}", report.display())));
    let second = run_in(
        root(),
        &[fixture.to_str().unwrap(), "--no-git", "--no-open"],
        &env,
    );
    assert_eq!(second.code, 0);
    assert!(
        second
            .out
            .contains(&format!("Report: {}", report.display()))
    );
    assert!(
        fs::read_to_string(&report)
            .unwrap()
            .contains("<h1>sample</h1>")
    );
}

#[test]
fn prints_the_version_and_help() {
    let version = run(&["--version"]);
    assert_eq!(
        (version.code, version.out.as_str()),
        (0, concat!(env!("CARGO_PKG_VERSION"), "\n"))
    );
    let help = run(&["--help"]);
    assert_eq!(help.code, 0);
    assert!(help.out.contains("Usage: code-analyzer [folder]"));
}

#[test]
fn exits_1_for_a_missing_folder_and_2_for_bad_usage() {
    let missing = temp_dir().path().join("missing");
    let fixture = fixture();
    let fixture = fixture.to_str().unwrap();
    assert_eq!(run(&[missing.to_str().unwrap()]).code, 1);
    assert_eq!(run(&[fixture, fixture]).code, 2);
    assert_eq!(run(&[fixture, "--no-such-flag"]).code, 2);
    assert_eq!(run(&[fixture, "--git-max-commits", "many"]).code, 2);
}

#[test]
fn o_dash_writes_the_data_to_stdout_and_the_summary_to_stderr() {
    let cwd = temp_dir();
    let fixture = fixture();
    let r = run_in(
        cwd.path(),
        &[
            fixture.to_str().unwrap(),
            "--no-git",
            "--format",
            "md",
            "-o",
            "-",
        ],
        &[],
    );
    assert_eq!(r.code, 0);
    assert!(r.out.starts_with("# sample: code report\n"));
    assert!(!r.out.contains("Analysed"));
    assert!(r.err.contains("Analysed 11 files"));
    assert_eq!(fs::read_dir(cwd.path()).unwrap().count(), 0);

    let quiet = run(&[
        fixture.to_str().unwrap(),
        "--no-git",
        "-q",
        "--json",
        "-",
        "--no-open",
        "-o",
        cwd.path().join("r.html").to_str().unwrap(),
    ]);
    assert_eq!(quiet.code, 0);
    assert_eq!(quiet.err, "");
    let report: Value = serde_json::from_str(&quiet.out).expect("only JSON on stdout");
    assert_eq!(report["schemaVersion"], 2);
}

#[test]
fn writes_each_format_from_a_base_name_and_never_counts_its_own_reports() {
    let project = temp_dir();
    fs::write(project.path().join("a.ts"), "let a = 1;\n").unwrap();
    let base = project.path().join("report");
    let args = [
        project.path().to_str().unwrap(),
        "--no-git",
        "--no-open",
        "--format",
        "html,json,md,csv,xlsx,pdf",
        "-o",
        base.to_str().unwrap(),
    ];
    for _ in 0..2 {
        let r = run(&args);
        assert_eq!(r.code, 0);
        for (label, ext) in [
            ("Report", "html"),
            ("JSON", "json"),
            ("Markdown", "md"),
            ("CSV", "csv"),
            ("Excel", "xlsx"),
            ("PDF", "pdf"),
        ] {
            let path = project.path().join(format!("report.{ext}"));
            assert!(
                r.out.contains(&format!("{label}: {}", path.display())),
                "{label}"
            );
            assert!(path.is_file());
        }
        let report = read_json(&project.path().join("report.json"));
        assert_eq!(report["totals"]["files"], 1);
    }
    let csv = fs::read_to_string(project.path().join("report.csv")).unwrap();
    assert_eq!(
        csv,
        "path,language,kind,code_lines,comment_lines,blank_lines,total_lines,complexity,is_test,commits\r\na.ts,TypeScript,programming,1,0,0,1,0,false,\r\n"
    );
    let xlsx = fs::read(project.path().join("report.xlsx")).unwrap();
    assert!(xlsx.starts_with(b"PK"));
    assert!(xlsx.windows(15).any(|w| w == b"xl/workbook.xml"));
    let pdf = fs::read(project.path().join("report.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.trim_ascii_end().ends_with(b"%%EOF"));
}

#[test]
fn refuses_binary_or_several_formats_on_stdout() {
    let fixture = fixture();
    let fixture = fixture.to_str().unwrap();
    assert_eq!(run(&[fixture, "--format", "html,md", "-o", "-"]).code, 2);
    assert_eq!(run(&[fixture, "-o", "-", "--json", "-"]).code, 2);
    assert_eq!(run(&[fixture, "--format", "docx"]).code, 2);
}
