//! Subprocess tests for the bsc command-line contract and pack publication.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for captured
// output streams; `is_empty` keeps the assertions readable and test-only.
#![allow(clippy::assert_is_empty)]

use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bsc-cli-test-{}-{name}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path)
            .unwrap_or_else(|error| panic!("cannot create {}: {error}", path.display()));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repository_example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("hello.bsl")
}

fn run_bsc(cwd: Option<&Path>, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bsc"));
    command.args(args);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(directory) = cwd {
        command.current_dir(directory);
    }
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command
        .spawn()
        .unwrap_or_else(|error| panic!("cannot spawn bsc: {error}"));
    if let Some(input) = stdin {
        let mut pipe = child
            .stdin
            .take()
            .unwrap_or_else(|| panic!("missing child stdin"));
        pipe.write_all(input.as_bytes())
            .unwrap_or_else(|error| panic!("cannot write stdin: {error}"));
    }
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("cannot wait for bsc: {error}"))
}

fn text(output: &[u8]) -> String {
    String::from_utf8_lossy(output).into_owned()
}

fn json_lines(output: &[u8]) -> Vec<Value> {
    text(output)
        .lines()
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|error| panic!("invalid JSON line `{line}`: {error}"))
        })
        .collect()
}

fn argument(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn check_supports_human_and_json_summaries() {
    let source = repository_example();
    let human = run_bsc(None, &["check", &argument(&source)], None);
    assert!(human.status.success(), "{}", text(&human.stderr));
    assert!(text(&human.stdout).contains("Checked"));
    assert!(human.stderr.is_empty());

    let machine = run_bsc(
        None,
        &["check", &argument(&source), "--message-format=json"],
        None,
    );
    assert!(machine.status.success(), "{}", text(&machine.stderr));
    assert!(machine.stderr.is_empty());
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["schema"], 1);
    assert_eq!(lines[0]["kind"], "summary");
    assert_eq!(lines[0]["command"], "check");
    assert_eq!(lines[0]["ok"], true);
    assert_eq!(lines[0]["errorCount"], 0);
    assert_eq!(lines[0]["warningCount"], 0);
}

#[test]
fn diagnostics_use_byte_spans_and_precede_the_summary() {
    let temp = TempDir::new("diagnostics");
    let source_path = temp.path().join("bad.bsl");
    let source = "namespace ns;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    fs::write(&source_path, source).unwrap();
    let path = argument(&source_path);
    let machine = run_bsc(None, &["check", &path, "--message-format", "json"], None);
    assert_eq!(machine.status.code(), Some(1));
    assert!(machine.stderr.is_empty());
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["kind"], "diagnostic");
    assert_eq!(lines[0]["code"], "BSL3006");
    assert_eq!(lines[0]["severity"], "error");
    assert_eq!(lines[0]["path"], path);
    assert_eq!(lines[0]["phase"], "name");
    let start = lines[0]["span"]["start"]
        .as_u64()
        .unwrap_or_else(|| panic!("missing byte start"));
    let end = lines[0]["span"]["end"]
        .as_u64()
        .unwrap_or_else(|| panic!("missing byte end"));
    let slice = &source.as_bytes()[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()];
    assert_eq!(slice, b"tellraw");
    assert_eq!(lines[1]["kind"], "summary");
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(lines[1]["errorCount"], 1);

    let human = run_bsc(None, &["check", &path], None);
    assert_eq!(human.status.code(), Some(1));
    assert!(human.stdout.is_empty());
    assert!(text(&human.stderr).contains("error[BSL3006]"));
}

#[test]
fn stdin_uses_the_logical_filename_and_byte_offsets() {
    let source = "namespace ns;\nuse std.exe;\nfn main() {\n    raw(\"h\u{e9}llo\");\n    raw(\"/bad\");\n}\n";
    let machine = run_bsc(
        None,
        &[
            "check",
            "-",
            "--stdin-filename",
            "virtual.bsl",
            "--message-format=json",
        ],
        Some(source),
    );
    assert_eq!(machine.status.code(), Some(1));
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines[0]["path"], "virtual.bsl");
    assert_eq!(lines[0]["code"], "BSL3104");
    let start = usize::try_from(
        lines[0]["span"]["start"]
            .as_u64()
            .unwrap_or_else(|| panic!("missing start")),
    )
    .unwrap();
    let end = usize::try_from(
        lines[0]["span"]["end"]
            .as_u64()
            .unwrap_or_else(|| panic!("missing end")),
    )
    .unwrap();
    assert_eq!(&source.as_bytes()[start..end], b"\"/bad\"");

    let valid = "namespace ns; fn main() {}\n";
    let ok = run_bsc(
        None,
        &[
            "check",
            "-",
            "--stdin-filename",
            "virtual.bsl",
            "--message-format=json",
        ],
        Some(valid),
    );
    assert!(ok.status.success());
    assert_eq!(json_lines(&ok.stdout).len(), 1);

    let missing_name = run_bsc(None, &["check", "-"], Some(valid));
    assert_eq!(missing_name.status.code(), Some(2));
    assert!(missing_name.stdout.is_empty());
    assert!(text(&missing_name.stderr).contains("--stdin-filename"));
}

#[test]
fn build_writes_owned_pack_files_and_summary() {
    let temp = TempDir::new("build");
    let out = temp.path().join("pack");
    let source = repository_example();
    let out_text = argument(&out);
    let machine = run_bsc(
        None,
        &[
            "build",
            &argument(&source),
            "--out",
            &out_text,
            "--message-format=json",
        ],
        None,
    );
    assert!(machine.status.success(), "{}", text(&machine.stderr));
    assert!(machine.stderr.is_empty());
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines.len(), 1);
    let summary = &lines[0];
    assert_eq!(summary["kind"], "summary");
    assert_eq!(summary["command"], "build");
    assert_eq!(summary["ok"], true);
    assert_eq!(summary["artifacts"].as_array().map(Vec::len), Some(7));
    assert_eq!(summary["entry"], "data/say-some/functions/main.mcfunction");
    let expected_root = std::path::absolute(&out).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(summary["outputRoot"], argument(&expected_root));
    assert!(out.join("pack.mcmeta").is_file());
    assert!(out.join(".bsc-pack.json").is_file());
    let main_path = out.join("data/say-some/functions/main.mcfunction");
    let main_contents = fs::read_to_string(&main_path).unwrap();
    assert!(main_contents.contains("tellraw @a {\"text\":\"hi\"}"));
    assert!(!main_contents.contains("manifest"));

    // A generated file is replaced by a rebuild, while foreign files are
    // rejected by the ownership check in a separate test.
    fs::write(&main_path, "stale\n").unwrap();
    let rebuilt = run_bsc(
        None,
        &[
            "build",
            &argument(&source),
            "--out",
            &out_text,
            "--message-format=json",
        ],
        None,
    );
    assert!(rebuilt.status.success(), "{}", text(&rebuilt.stderr));
    assert_eq!(fs::read_to_string(&main_path).unwrap(), main_contents);
}

#[test]
fn failed_build_preserves_the_previous_pack() {
    let temp = TempDir::new("preserve");
    let source_path = temp.path().join("main.bsl");
    let out = temp.path().join("pack");
    fs::write(
        &source_path,
        fs::read_to_string(repository_example()).unwrap(),
    )
    .unwrap();
    let source_arg = argument(&source_path);
    let out_arg = argument(&out);
    let first = run_bsc(None, &["build", &source_arg, "--out", &out_arg], None);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let main_path = out.join("data/say-some/functions/main.mcfunction");
    let before = fs::read_to_string(&main_path).unwrap();
    fs::write(
        &source_path,
        "namespace ns; use std.time; fn main() { await wait(0); }\n",
    )
    .unwrap();
    let second = run_bsc(
        None,
        &[
            "build",
            &source_arg,
            "--out",
            &out_arg,
            "--message-format=json",
        ],
        None,
    );
    assert_eq!(second.status.code(), Some(1));
    let lines = json_lines(&second.stdout);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["code"], "BSL3202");
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(fs::read_to_string(&main_path).unwrap(), before);
    assert!(out.join(".bsc-pack.json").is_file());
}

#[test]
fn build_refuses_a_non_owned_non_empty_directory() {
    let temp = TempDir::new("not-owned");
    let out = temp.path().join("pack");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("keep.txt"), "precious").unwrap();
    let out_arg = argument(&out);
    let result = run_bsc(
        None,
        &[
            "build",
            &argument(&repository_example()),
            "--out",
            &out_arg,
            "--message-format=json",
        ],
        None,
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert!(text(&result.stderr).contains("refusing"));
    assert_eq!(
        fs::read_to_string(out.join("keep.txt")).unwrap(),
        "precious"
    );
    assert!(!out.join("pack.mcmeta").exists());
}

#[test]
fn build_defaults_to_dist_namespace_under_the_working_directory() {
    let temp = TempDir::new("default-out");
    let source = repository_example();
    let result = run_bsc(Some(temp.path()), &["build", &argument(&source)], None);
    assert!(result.status.success(), "{}", text(&result.stderr));
    let expected = temp.path().join("dist").join("say-some");
    assert!(expected.join("pack.mcmeta").is_file());
    assert!(
        !temp
            .path()
            .join("dist")
            .join("say-some")
            .join("manifest")
            .exists()
    );
}

#[test]
fn help_and_version_are_available_without_a_command() {
    let top = run_bsc(None, &["--help"], None);
    assert!(top.status.success());
    assert!(text(&top.stdout).contains("Usage: bsc <COMMAND>"));
    let check = run_bsc(None, &["check", "--help"], None);
    assert!(check.status.success());
    assert!(text(&check.stdout).contains("Usage: bsc check"));
    let version = run_bsc(None, &["--version"], None);
    assert!(version.status.success());
    assert!(text(&version.stdout).starts_with("bsc "));
}

#[test]
fn help_colors_only_when_the_terminal_environment_allows_it() {
    let plain = Command::new(env!("CARGO_BIN_EXE_bsc"))
        .arg("--help")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("CLICOLOR")
        .env_remove("NO_COLOR")
        .output()
        .unwrap_or_else(|error| panic!("cannot spawn bsc: {error}"));
    assert!(plain.status.success());
    assert!(
        !plain.stdout.contains(&0x1b),
        "captured stdout must not contain escape sequences"
    );

    let forced = Command::new(env!("CARGO_BIN_EXE_bsc"))
        .arg("--help")
        .env_remove("CLICOLOR")
        .env_remove("NO_COLOR")
        .env("CLICOLOR_FORCE", "1")
        .output()
        .unwrap_or_else(|error| panic!("cannot spawn bsc: {error}"));
    assert!(forced.status.success());
    let forced_text = text(&forced.stdout);
    assert!(forced_text.contains("\x1b[1mCommands:\x1b[0m"));
    assert!(forced_text.contains("\x1b[1;32mcheck\x1b[0m <SOURCE> [OPTIONS]"));

    let disabled = Command::new(env!("CARGO_BIN_EXE_bsc"))
        .arg("--help")
        .env_remove("CLICOLOR")
        .env_remove("CLICOLOR_FORCE")
        .env("NO_COLOR", "1")
        .output()
        .unwrap_or_else(|error| panic!("cannot spawn bsc: {error}"));
    assert!(disabled.status.success());
    assert!(
        !disabled.stdout.contains(&0x1b),
        "NO_COLOR must suppress styling"
    );
}

#[test]
fn sibling_bsc_programs_receive_arguments_help_and_exit_codes() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_bsc"));
    let directory = executable
        .parent()
        .unwrap_or_else(|| panic!("bsc executable has no parent"));
    let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let word = format!("forward-{}-{nonce}", std::process::id());
    let sibling = directory.join(format!("bsc-{word}{}", std::env::consts::EXE_SUFFIX));
    fs::copy(&executable, &sibling)
        .unwrap_or_else(|error| panic!("cannot copy bsc to {}: {error}", sibling.display()));

    let temp = TempDir::new("sidecar");
    let valid_source = temp.path().join("valid.bsl");
    fs::write(&valid_source, "namespace side; fn main() {}\n").unwrap();
    let valid_arg = argument(&valid_source);
    let result = run_bsc(
        None,
        &[&word, "check", &valid_arg, "--message-format=json"],
        None,
    );
    assert!(result.status.success(), "{}", text(&result.stderr));
    let lines = json_lines(&result.stdout);
    assert_eq!(lines[0]["command"], "check");
    assert_eq!(lines[0]["ok"], true);

    let help = run_bsc(None, &[&word, "check", "--help"], None);
    assert!(help.status.success(), "{}", text(&help.stderr));
    assert!(text(&help.stdout).contains("Usage: bsc check"));

    let invalid_source = temp.path().join("invalid.bsl");
    fs::write(
        &invalid_source,
        "namespace side; use std.exe; fn main() { raw(\"/bad\"); }\n",
    )
    .unwrap();
    let invalid_arg = argument(&invalid_source);
    let failure = run_bsc(
        None,
        &[&word, "check", &invalid_arg, "--message-format=json"],
        None,
    );
    assert_eq!(failure.status.code(), Some(1));
    assert_eq!(json_lines(&failure.stdout)[0]["code"], "BSL3104");

    let _ = fs::remove_file(&sibling);
}
