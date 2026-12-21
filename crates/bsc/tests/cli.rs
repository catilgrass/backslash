//! Subprocess tests for the bsc command-line contract and pack publication.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for captured
// output streams; `is_empty` keeps the assertions readable and test-only.
#![allow(clippy::assert_is_empty)]

use serde_json::Value;
use std::collections::BTreeMap;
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

fn public_skill() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("SKILL.md")
}

fn run_bsc(cwd: Option<&Path>, args: &[&str], stdin: Option<&str>) -> Output {
    run_bsc_with_env(cwd, args, stdin, &[])
}

fn run_bsc_with_env(
    cwd: Option<&Path>,
    args: &[&str],
    stdin: Option<&str>,
    envs: &[(&str, &str)],
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bsc"));
    command.args(args);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(directory) = cwd {
        command.current_dir(directory);
    }
    for (key, value) in envs {
        command.env(key, value);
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

fn directory_snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, snapshot: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                visit(root, &path, snapshot);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                snapshot.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut snapshot = BTreeMap::new();
    visit(root, root, &mut snapshot);
    snapshot
}

#[test]
fn check_supports_human_and_json_summaries() {
    let source = repository_example();
    let human = run_bsc(None, &["check", &argument(&source)], None);
    assert!(human.status.success(), "{}", text(&human.stderr));
    assert!(text(&human.stdout).contains("Checked"));
    assert!(text(&human.stderr).contains("[INFO] checking"));

    let machine = run_bsc(
        None,
        &[
            "check",
            &argument(&source),
            "--message-format=json",
            "--no-log",
        ],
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
    let machine = run_bsc(
        None,
        &["check", &path, "--message-format", "json", "--no-log"],
        None,
    );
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
    let source = "namespace ns;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"h\u{e9}llo\");\n    raw { /return 1; };\n}\n";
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
    assert_eq!(&source.as_bytes()[start..end], b"/return 1;");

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
            "--no-log",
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
    assert_eq!(summary["artifacts"].as_array().map(Vec::len), Some(49));
    assert_eq!(summary["entry"], "data/say-some/functions/main.mcfunction");
    let expected_root = std::path::absolute(&out).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(summary["outputRoot"], argument(&expected_root));
    assert!(out.join("pack.mcmeta").is_file());
    assert!(out.join(".bsc-pack.json").is_file());
    let main_path = out.join("data/say-some/functions/main.mcfunction");
    let main_contents = fs::read_to_string(&main_path).unwrap();
    let body_path = out.join("data/say-some/functions/__bs/async/main/0.mcfunction");
    let body_contents = fs::read_to_string(&body_path).unwrap();
    assert!(body_contents.contains("tellraw @a {\"text\":\"hi\"}"));
    assert!(!main_contents.contains("manifest"));
    assert!(!body_contents.contains("manifest"));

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
fn optimize_is_a_boolean_flag_that_changes_the_built_pack() {
    let temp = TempDir::new("optimize");
    let source_path = temp.path().join("main.bsl");
    fs::write(
        &source_path,
        "\
namespace optimizecli;
use std.exe;
fn helper() { tellraw(@a, \"helper\"); }
fn unused() { tellraw(@a, \"unused\"); }
fn main() { helper(); }
",
    )
    .unwrap();
    let plain_out = temp.path().join("plain");
    let optimized_out = temp.path().join("optimized");
    let source = argument(&source_path);
    let plain = run_bsc(
        None,
        &["build", &source, "--out", &argument(&plain_out), "--no-log"],
        None,
    );
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let optimized = run_bsc(
        None,
        &[
            "build",
            &source,
            "--out",
            &argument(&optimized_out),
            "-O",
            "--no-log",
        ],
        None,
    );
    assert!(optimized.status.success(), "{}", text(&optimized.stderr));

    for name in ["helper", "unused"] {
        let relative = format!("data/optimizecli/functions/__bs/internal/{name}.mcfunction");
        assert!(plain_out.join(&relative).is_file());
        assert!(!optimized_out.join(&relative).is_file());
    }
    let main = fs::read_to_string(optimized_out.join("data/optimizecli/functions/main.mcfunction"))
        .unwrap();
    assert!(main.contains("tellraw @a {\"text\":\"helper\"}"));
    assert!(!main.contains("function optimizecli:__bs/internal/helper"));

    let help = run_bsc(None, &["build", "--help"], None);
    assert!(help.status.success());
    assert!(text(&help.stdout).contains("-O, --optimize"));
    assert!(text(&help.stdout).contains("--emit-ir"));
    let level = run_bsc(None, &["check", &source, "-O1", "--no-log"], None);
    assert_eq!(level.status.code(), Some(2));
    assert!(text(&level.stderr).contains("-O1"));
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
    assert_eq!(lines[0]["code"], "BSL3103");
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
    assert!(text(&top.stdout).contains("skill <COMMAND>"));
    let check = run_bsc(None, &["check", "--help"], None);
    assert!(check.status.success());
    assert!(text(&check.stdout).contains("Usage: bsc check"));
    let skill = run_bsc(None, &["skill", "--help"], None);
    assert!(skill.status.success());
    assert!(text(&skill.stdout).contains("Usage: bsc skill <COMMAND>"));
    let namespace = run_bsc(None, &["skill"], None);
    assert!(namespace.status.success());
    assert!(text(&namespace.stdout).contains("Usage: bsc skill <COMMAND>"));
    let install = run_bsc(None, &["skill", "install", "--help"], None);
    assert!(install.status.success());
    assert!(text(&install.stdout).contains("Usage: bsc skill install"));
    assert!(text(&install.stdout).contains("--project"));
    assert!(text(&install.stdout).contains("user's home directory"));
    let uninstall = run_bsc(None, &["skill", "uninstall", "--help"], None);
    assert!(uninstall.status.success());
    assert!(text(&uninstall.stdout).contains("Usage: bsc skill uninstall"));
    assert!(text(&uninstall.stdout).contains("--project"));
    assert!(text(&uninstall.stdout).contains("user's home directory"));
    let version = run_bsc(None, &["--version"], None);
    assert!(version.status.success());
    assert!(text(&version.stdout).starts_with("bsc "));
}

#[test]
fn skill_install_and_uninstall_manage_the_user_skill_by_default() {
    let home = TempDir::new("skill-home");
    let project = TempDir::new("skill-project");
    let home_text = home.path().to_string_lossy().into_owned();
    let envs = [
        ("HOME", home_text.as_str()),
        ("USERPROFILE", home_text.as_str()),
    ];
    let installed = home.path().join(".agents/skills/bsc/SKILL.md");
    let other = home.path().join(".agents/skills/changelog-entry/SKILL.md");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "other skill").unwrap();

    let install = run_bsc_with_env(Some(project.path()), &["skill", "install"], None, &envs);
    assert!(install.status.success(), "{}", text(&install.stderr));
    assert_eq!(
        fs::read_to_string(&installed).unwrap(),
        fs::read_to_string(public_skill()).unwrap()
    );
    assert!(!project.path().join(".agents/skills/bsc").exists());

    fs::write(home.path().join(".agents/skills/bsc/extra.txt"), "old").unwrap();
    let reinstall = run_bsc_with_env(Some(project.path()), &["skill", "install"], None, &envs);
    assert!(reinstall.status.success(), "{}", text(&reinstall.stderr));
    assert!(!home.path().join(".agents/skills/bsc/extra.txt").exists());
    assert!(other.is_file());
    assert!(!project.path().join(".agents/skills/bsc").exists());

    let uninstall = run_bsc_with_env(Some(project.path()), &["skill", "uninstall"], None, &envs);
    assert!(uninstall.status.success(), "{}", text(&uninstall.stderr));
    assert!(!home.path().join(".agents/skills/bsc").exists());
    assert!(other.is_file());

    let again = run_bsc_with_env(Some(project.path()), &["skill", "uninstall"], None, &envs);
    assert!(again.status.success(), "{}", text(&again.stderr));
}

#[test]
fn skill_install_and_uninstall_manage_the_project_skill_with_project() {
    let home = TempDir::new("skill-home");
    let project = TempDir::new("skill-project");
    let home_text = home.path().to_string_lossy().into_owned();
    let envs = [
        ("HOME", home_text.as_str()),
        ("USERPROFILE", home_text.as_str()),
    ];
    let user_installed = home.path().join(".agents/skills/bsc/SKILL.md");
    let installed = project.path().join(".agents/skills/bsc/SKILL.md");
    let other = project
        .path()
        .join(".agents/skills/changelog-entry/SKILL.md");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "other skill").unwrap();

    let user = run_bsc_with_env(Some(project.path()), &["skill", "install"], None, &envs);
    assert!(user.status.success(), "{}", text(&user.stderr));

    let install = run_bsc_with_env(
        Some(project.path()),
        &["skill", "install", "--project"],
        None,
        &envs,
    );
    assert!(install.status.success(), "{}", text(&install.stderr));
    assert_eq!(
        fs::read_to_string(&installed).unwrap(),
        fs::read_to_string(public_skill()).unwrap()
    );
    assert!(user_installed.is_file());

    fs::write(project.path().join(".agents/skills/bsc/extra.txt"), "old").unwrap();
    let reinstall = run_bsc_with_env(
        Some(project.path()),
        &["skill", "install", "--project"],
        None,
        &envs,
    );
    assert!(reinstall.status.success(), "{}", text(&reinstall.stderr));
    assert!(!project.path().join(".agents/skills/bsc/extra.txt").exists());
    assert!(other.is_file());

    let uninstall = run_bsc_with_env(
        Some(project.path()),
        &["skill", "uninstall", "--project"],
        None,
        &envs,
    );
    assert!(uninstall.status.success(), "{}", text(&uninstall.stderr));
    assert!(!project.path().join(".agents/skills/bsc").exists());
    assert!(other.is_file());
    assert!(user_installed.is_file());

    let again = run_bsc_with_env(
        Some(project.path()),
        &["skill", "uninstall", "--project"],
        None,
        &envs,
    );
    assert!(again.status.success(), "{}", text(&again.stderr));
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
        "namespace side; use std.exe; fn main() { raw { /return 1; }; }\n",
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

#[test]
fn direct_file_compilation_uses_hidden_compile_visibility_and_includes() {
    let temp = TempDir::new("direct");
    let root = "\
namespace smoke;
use std.exe;
fn helper() { raw { say internal; }; }
pub fn exported() { raw { say public; }; }
fn main() { helper(); exported(); }
";
    fs::write(temp.path().join("func.bsl"), root).unwrap();

    let built = run_bsc(Some(temp.path()), &["func.bsl", "--no-log"], None);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(text(&built.stdout).contains("Built data pack for `smoke`"));
    let default_root = temp.path().join("dist").join("smoke");
    assert!(default_root.join("pack.mcmeta").is_file());
    assert!(
        default_root
            .join("data/smoke/functions/__bs/internal/helper.mcfunction")
            .is_file()
    );
    assert!(
        default_root
            .join("data/smoke/functions/exported.mcfunction")
            .is_file()
    );
    let main_function =
        fs::read_to_string(default_root.join("data/smoke/functions/main.mcfunction")).unwrap();
    assert!(main_function.contains("function smoke:__bs/internal/helper\n"));
    assert!(main_function.contains("function smoke:exported\n"));

    fs::write(
        temp.path().join("func.bsl"),
        "\
namespace smoke;
use std.exe;
use smoke.lib;
fn helper() { raw { say internal; }; }
pub fn exported() { raw { say public; }; }
fn main() { helper(); exported(); greet(); }
",
    )
    .unwrap();
    fs::write(
        temp.path().join("lib.bsl"),
        "\
namespace smoke;
use std.exe;
export greet;
pub fn greet() { raw { say lib; }; }
",
    )
    .unwrap();

    let custom = run_bsc(
        Some(temp.path()),
        &[
            "func.bsl",
            "--output",
            "myout",
            "--include",
            "lib.bsl",
            "--no-log",
        ],
        None,
    );
    assert!(custom.status.success(), "{}", text(&custom.stderr));
    let custom_root = temp.path().join("myout");
    assert!(custom_root.join("pack.mcmeta").is_file());
    assert!(
        custom_root
            .join("data/smoke/functions/greet.mcfunction")
            .is_file()
    );
    assert!(
        custom_root
            .join("data/smoke/functions/__bs/internal/helper.mcfunction")
            .is_file()
    );
    assert!(
        !custom_root
            .join("data/smoke/functions/__bs/internal/__bs_m_smoke.func.helper.mcfunction")
            .exists()
    );
    let custom_main =
        fs::read_to_string(custom_root.join("data/smoke/functions/main.mcfunction")).unwrap();
    assert!(
        custom_main.contains("function smoke:__bs/internal/helper\n"),
        "{custom_main}"
    );
    assert!(
        custom_main.contains("function smoke:greet\n"),
        "{custom_main}"
    );
    assert!(!custom_root.join("data/libns").exists());
    let manifest: Value =
        serde_json::from_slice(&fs::read(custom_root.join(".bsc-pack.json")).unwrap()).unwrap();
    assert_eq!(manifest["namespace"], "smoke");
}

#[test]
fn build_reads_backslash_json_and_installs_into_a_level() {
    let temp = TempDir::new("build-config");
    fs::create_dir_all(temp.path().join("src")).unwrap();
    fs::write(
        temp.path().join("src/main.bsl"),
        "namespace app;\nuse std.exe;\nuse app.shared;\npub fn hello() { raw { say hello; }; }\nfn main() { hello(); shared(); }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("src/shared.bsl"),
        "namespace app;\nuse std.exe;\nexport shared;\npub fn shared() { raw { say shared; }; }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"includes\": [\"src/shared.bsl\"],\n  \"output\": \"out\"\n}\n",
    )
    .unwrap();
    let built = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let out = temp.path().join("out");
    assert!(out.join("pack.mcmeta").is_file());
    assert!(out.join("data/app/functions/hello.mcfunction").is_file());
    assert!(out.join("data/app/functions/shared.mcfunction").is_file());

    let world = temp.path().join("world");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"test").unwrap();
    let installed = run_bsc(
        Some(temp.path()),
        &["build", "--level", "world", "--no-log"],
        None,
    );
    assert!(installed.status.success(), "{}", text(&installed.stderr));
    let datapack = world.join("datapacks").join("app");
    assert!(datapack.join("pack.mcmeta").is_file());
    assert!(
        datapack
            .join("data/app/functions/shared.mcfunction")
            .is_file()
    );
    let manifest: Value =
        serde_json::from_slice(&fs::read(datapack.join(".bsc-pack.json")).unwrap()).unwrap();
    assert_eq!(manifest["namespace"], "app");

    let via_level_dat = run_bsc(
        Some(temp.path()),
        &["build", "--level", "world/level.dat", "--no-log"],
        None,
    );
    assert!(
        via_level_dat.status.success(),
        "{}",
        text(&via_level_dat.stderr)
    );
}

#[test]
fn build_config_backend_selects_the_pack_profile() {
    let temp = TempDir::new("build-config-backend");
    fs::create_dir_all(temp.path().join("src")).unwrap();
    fs::write(
        temp.path().join("src/main.bsl"),
        "namespace configprofile;\nfn main() {}\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"output\": \"out\",\n  \"backend\": \"1.20.3\"\n}\n",
    )
    .unwrap();
    let built = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let manifest = fs::read_to_string(temp.path().join("out/pack.mcmeta")).unwrap();
    assert!(manifest.contains("\"pack_format\": 26"));

    let overridden = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "--output",
            "baseline",
            "--backend",
            "1.20.1",
            "--no-log",
        ],
        None,
    );
    assert!(overridden.status.success(), "{}", text(&overridden.stderr));
    let baseline = fs::read_to_string(temp.path().join("baseline/pack.mcmeta")).unwrap();
    assert!(baseline.contains("\"pack_format\": 15"));

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"output\": \"out-1205\",\n  \"backend\": \"1.20.5\"\n}\n",
    )
    .unwrap();
    let built_1205 = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(built_1205.status.success(), "{}", text(&built_1205.stderr));
    let manifest_1205 = fs::read_to_string(temp.path().join("out-1205/pack.mcmeta")).unwrap();
    assert!(manifest_1205.contains("\"pack_format\": 41"));

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"output\": \"out-121\",\n  \"backend\": \"1.21\"\n}\n",
    )
    .unwrap();
    let built_121 = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(built_121.status.success(), "{}", text(&built_121.stderr));
    let manifest_121 = fs::read_to_string(temp.path().join("out-121/pack.mcmeta")).unwrap();
    assert!(manifest_121.contains("\"pack_format\": 48"));
    assert!(
        temp.path()
            .join("out-121/data/configprofile/function/main.mcfunction")
            .is_file()
    );
}

#[test]
fn conditional_branches_follow_cli_and_config_backends() {
    let temp = TempDir::new("conditional-backends");
    fs::create_dir_all(temp.path().join("src")).unwrap();
    fs::write(
        temp.path().join("src/main.bsl"),
        "namespace conditional;\nuse std.exe;\nfn main() {\n#if BACKEND_1_20_1\n    tellraw(@a, \"selected-one\");\n#elif BACKEND_1_20_3\n    tellraw(@a, \"selected-three\");\n#elif BACKEND_1_20_4\n    tellraw(@a, \"selected-four\");\n#endif\n}\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"output\": \"configured\",\n  \"backend\": \"1.20.3\"\n}\n",
    )
    .unwrap();

    let four = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "--output",
            "four",
            "--backend",
            "1.20.4",
            "--no-log",
        ],
        None,
    );
    assert!(four.status.success(), "{}", text(&four.stderr));
    let main_four = fs::read_to_string(
        temp.path()
            .join("four/data/conditional/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main_four.contains("selected-four"), "{main_four}");
    assert!(!main_four.contains("selected-three"), "{main_four}");
    assert!(!main_four.contains("selected-one"), "{main_four}");

    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(configured.status.success(), "{}", text(&configured.stderr));
    let main_three = fs::read_to_string(
        temp.path()
            .join("configured/data/conditional/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main_three.contains("selected-three"), "{main_three}");
    assert!(!main_three.contains("selected-four"), "{main_three}");
    assert!(!main_three.contains("selected-one"), "{main_three}");
}

#[test]
fn build_discovers_src_lib_bsl_when_no_config_exists() {
    let temp = TempDir::new("build-lib");
    fs::create_dir_all(temp.path().join("src")).unwrap();
    fs::write(
        temp.path().join("src/lib.bsl"),
        "namespace libapp;\nfn main() {}\n",
    )
    .unwrap();
    let built = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(temp.path().join("dist/libapp/pack.mcmeta").is_file());
}

#[test]
fn logging_flags_control_stderr_and_verbose_raises_levels() {
    let source = repository_example();
    let info = run_bsc(None, &["check", &argument(&source)], None);
    assert!(info.status.success());
    assert!(text(&info.stderr).contains("[INFO] checking"));

    let verbose = run_bsc(None, &["check", &argument(&source), "-v"], None);
    assert!(verbose.status.success());
    let verbose_stderr = text(&verbose.stderr);
    assert!(verbose_stderr.contains("[DEBUG] backend `1.20.1` selected"));
    assert!(verbose_stderr.contains("[TRACE] check source argument"));

    let quiet = run_bsc(None, &["check", &argument(&source), "--no-log"], None);
    assert!(quiet.status.success());
    assert!(quiet.stderr.is_empty());
}

#[test]
fn backend_flag_accepts_selectable_profiles_and_rejects_planned_ones() {
    let source = repository_example();
    for backend in [
        "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1",
    ] {
        let accepted = run_bsc(
            None,
            &[
                "check",
                &argument(&source),
                "--backend",
                backend,
                "--no-log",
            ],
            None,
        );
        assert!(
            accepted.status.success(),
            "{backend}: {}",
            text(&accepted.stderr)
        );
    }

    let temp = TempDir::new("backend-preview");
    let built = run_bsc(
        Some(temp.path()),
        &[
            "build",
            &argument(&source),
            "--backend",
            "1.20.4",
            "--output",
            "preview-pack",
            "--no-log",
        ],
        None,
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    let manifest = fs::read_to_string(temp.path().join("preview-pack/pack.mcmeta"))
        .unwrap_or_else(|error| panic!("missing preview manifest: {error}"));
    assert!(manifest.contains("\"pack_format\": 26"));

    let built_1202 = run_bsc(
        Some(temp.path()),
        &[
            "build",
            &argument(&source),
            "--backend",
            "1.20.2",
            "--output",
            "preview-pack-18",
            "--no-log",
        ],
        None,
    );
    assert!(built_1202.status.success(), "{}", text(&built_1202.stderr));
    let manifest_1202 = fs::read_to_string(temp.path().join("preview-pack-18/pack.mcmeta"))
        .unwrap_or_else(|error| panic!("missing 1.20.2 preview manifest: {error}"));
    assert!(manifest_1202.contains("\"pack_format\": 18"));

    let preview = run_bsc(
        None,
        &["check", &argument(&source), "--backend", "1.20.3"],
        None,
    );
    assert!(preview.status.success(), "{}", text(&preview.stderr));
    assert!(text(&preview.stderr).contains("[WARN] backend `1.20.3` is preview output"));

    let preview_1202 = run_bsc(
        None,
        &["check", &argument(&source), "--backend", "1.20.2"],
        None,
    );
    assert!(
        preview_1202.status.success(),
        "{}",
        text(&preview_1202.stderr)
    );
    assert!(
        text(&preview_1202.stderr).contains("[WARN] backend `1.20.2` is preview output"),
        "{}",
        text(&preview_1202.stderr)
    );
}

#[test]
fn preview_profiles_emit_expected_pack_formats_and_warn() {
    let source = repository_example();
    let temp = TempDir::new("backend-preview-selectable");
    for (backend, pack_format) in [
        ("1.20.5", "41"),
        ("1.20.6", "41"),
        ("1.21", "48"),
        ("1.21.1", "48"),
    ] {
        let output = format!("preview-{backend}");
        let built = run_bsc(
            Some(temp.path()),
            &[
                "build",
                &argument(&source),
                "--backend",
                backend,
                "--output",
                &output,
                "--no-log",
            ],
            None,
        );
        assert!(built.status.success(), "{}", text(&built.stderr));
        let manifest =
            fs::read_to_string(temp.path().join(format!("{output}/pack.mcmeta"))).unwrap();
        assert!(manifest.contains(&format!("\"pack_format\": {pack_format}")));
    }
    assert!(
        temp.path()
            .join("preview-1.20.5/data/say-some/functions/main.mcfunction")
            .is_file()
    );
    assert!(
        temp.path()
            .join("preview-1.21/data/say-some/function/main.mcfunction")
            .is_file()
    );

    let preview = run_bsc(
        None,
        &["check", &argument(&source), "--backend", "1.21"],
        None,
    );
    assert!(preview.status.success(), "{}", text(&preview.stderr));
    assert!(text(&preview.stderr).contains("[WARN] backend `1.21` is preview output"));
}

#[test]
fn planned_profiles_are_rejected_at_the_cli() {
    let source = repository_example();
    let source_arg = argument(&source);
    for backend in ["1.21.2", "1.21.5"] {
        for command in ["check", "build"] {
            let rejected = run_bsc(
                None,
                &[command, &source_arg, "--backend", backend, "--no-log"],
                None,
            );
            assert_eq!(rejected.status.code(), Some(2));
            assert!(
                text(&rejected.stderr)
                    .contains(&format!("unsupported Minecraft backend `{backend}`")),
                "{}",
                text(&rejected.stderr)
            );
        }
    }
}

#[test]
fn check_evaluates_conditionals_for_the_exact_target() {
    let temp = TempDir::new("conditional-check");
    fs::write(
        temp.path().join("main.bsl"),
        "namespace conditionalcheck;\n#if BACKEND_1_20_1\nfn main() {\n    let value = missing;\n}\n#elif BACKEND_1_20_4\nfn main() {}\n#endif\n",
    )
    .unwrap();

    let baseline = run_bsc(
        Some(temp.path()),
        &["check", "main.bsl", "--backend", "1.20.1", "--no-log"],
        None,
    );
    assert_eq!(baseline.status.code(), Some(1));
    assert!(
        text(&baseline.stderr).contains("missing"),
        "{}",
        text(&baseline.stderr)
    );

    let preview = run_bsc(
        Some(temp.path()),
        &["check", "main.bsl", "--backend", "1.20.4", "--no-log"],
        None,
    );
    assert!(preview.status.success(), "{}", text(&preview.stderr));
}

#[test]
fn include_diagnostics_carry_the_included_file_path() {
    let temp = TempDir::new("include-diagnostic");
    fs::write(
        temp.path().join("main.bsl"),
        "namespace app;\nfn main() {}\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("bad-lib.bsl"),
        "namespace app;\nfn helper() { missing(); }\n",
    )
    .unwrap();
    let result = run_bsc(
        Some(temp.path()),
        &["main.bsl", "--include", "bad-lib.bsl", "--no-log"],
        None,
    );
    assert_eq!(result.status.code(), Some(1));
    let stderr = text(&result.stderr);
    assert!(stderr.contains("error[BSL3006]"));
    assert!(stderr.contains("bad-lib.bsl"));
    assert!(stderr.contains("missing();"));
}

#[test]
fn check_supports_module_includes_and_reports_module_errors() {
    let temp = TempDir::new("check-include");
    fs::write(
        temp.path().join("main.bsl"),
        "namespace app;\nuse app.util;\nuse app.extra;\nfn main() { helper(); extra(); }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("util.bsl"),
        "namespace app;\nexport helper;\nfn helper() { let value = 1; }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("extra.bsl"),
        "namespace app;\nexport extra;\nfn extra() {}\n",
    )
    .unwrap();
    let checked = run_bsc(
        Some(temp.path()),
        &[
            "check",
            "main.bsl",
            "--include",
            "util.bsl",
            "--include",
            "extra.bsl",
            "--no-log",
        ],
        None,
    );
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    assert!(text(&checked.stdout).contains("Checked main.bsl: no errors"));

    fs::write(
        temp.path().join("util.bsl"),
        "namespace app;\nexport helper;\nfn helper() { missing(); }\n",
    )
    .unwrap();
    let failed = run_bsc(
        Some(temp.path()),
        &[
            "check",
            "main.bsl",
            "--include",
            "util.bsl",
            "--include",
            "extra.bsl",
            "--no-log",
        ],
        None,
    );
    assert_eq!(failed.status.code(), Some(1));
    let stderr = text(&failed.stderr);
    assert!(stderr.contains("error[BSL3006]"), "{stderr}");
    assert!(stderr.contains("util.bsl"), "{stderr}");
    assert!(stderr.contains("missing();"), "{stderr}");

    fs::write(temp.path().join("main.bslir"), "not valid IR\n").unwrap();
    let rejected = run_bsc(
        Some(temp.path()),
        &["check", "main.bslir", "--include", "util.bsl", "--no-log"],
        None,
    );
    assert_eq!(rejected.status.code(), Some(2));
    assert!(
        text(&rejected.stderr).contains("`--include` cannot be combined"),
        "{}",
        text(&rejected.stderr)
    );
}

#[test]
fn a_missing_bsl_file_is_treated_as_a_direct_compile_error() {
    let result = run_bsc(None, &["does-not-exist.bsl", "--no-log"], None);
    assert_eq!(result.status.code(), Some(2));
    assert!(text(&result.stderr).contains("failed to read"));
    assert!(!text(&result.stderr).contains("unknown command"));
}

#[test]
fn direct_compile_emit_ir_roundtrips_through_bslir_input() {
    let temp = TempDir::new("emit-ir-direct");
    fs::write(
        temp.path().join("fine.bsl"),
        "namespace fine;\nuse std.exe;\nfn main() { tellraw(@a, \"hi\"); }\n",
    )
    .unwrap();
    let emitted = run_bsc(
        Some(temp.path()),
        &["fine.bsl", "--emit-ir", "--output", "irout", "--no-log"],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    assert!(text(&emitted.stdout).contains("Emitted textual IR for `fine`"));
    let ir_dir = temp.path().join("irout");
    let ir_path = ir_dir.join("fine.bslir");
    let ir = fs::read_to_string(&ir_path).unwrap();
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.1\"\n"));
    assert!(ir.contains("program \"fine\" {"));
    assert!(ir.contains("tellraw selector=\"@a\" text=\"hi\""));
    assert_eq!(directory_snapshot(&ir_dir).len(), 1);

    let flag_first = run_bsc(
        Some(temp.path()),
        &["--emit-ir", "fine.bsl", "--output", "irbefore", "--no-log"],
        None,
    );
    assert!(flag_first.status.success(), "{}", text(&flag_first.stderr));
    assert!(temp.path().join("irbefore/fine.bslir").is_file());

    let machine = run_bsc(
        Some(temp.path()),
        &[
            "fine.bsl",
            "--emit-ir",
            "--output",
            "irjson",
            "--message-format",
            "json",
            "--no-log",
        ],
        None,
    );
    assert!(machine.status.success(), "{}", text(&machine.stderr));
    assert!(machine.stderr.is_empty());
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["command"], "build");
    assert_eq!(lines[0]["ok"], true);
    assert_eq!(lines[0]["artifacts"][0], "fine.bslir");
    assert!(lines[0].get("entry").is_none());
    let reported_root = Path::new(
        lines[0]["outputRoot"]
            .as_str()
            .unwrap_or_else(|| panic!("missing outputRoot")),
    );
    let expected_root = temp.path().join("irjson");
    assert_eq!(
        reported_root.canonicalize().unwrap(),
        expected_root.canonicalize().unwrap()
    );

    let direct = run_bsc(
        Some(temp.path()),
        &["fine.bsl", "--output", "pack-src", "--no-log"],
        None,
    );
    assert!(direct.status.success(), "{}", text(&direct.stderr));
    let rebuilt = run_bsc(
        Some(temp.path()),
        &["irout/fine.bslir", "--output", "pack-ir", "--no-log"],
        None,
    );
    assert!(rebuilt.status.success(), "{}", text(&rebuilt.stderr));
    assert_eq!(
        directory_snapshot(&temp.path().join("pack-src")),
        directory_snapshot(&temp.path().join("pack-ir"))
    );

    let check = run_bsc(
        Some(temp.path()),
        &["check", "irout/fine.bslir", "--no-log"],
        None,
    );
    assert!(check.status.success(), "{}", text(&check.stderr));
    assert!(text(&check.stdout).contains("Checked irout/fine.bslir"));
}

#[test]
fn target_bound_bslir_requires_the_matching_backend() {
    let temp = TempDir::new("bslir-target");
    fs::write(
        temp.path().join("versioned.bsl"),
        "namespace versionedir;\nuse std.exe;\nfn main() {\n#if BACKEND_1_20_4\n    tellraw(@a, \"four\");\n#else\n    tellraw(@a, \"other\");\n#endif\n}\n",
    )
    .unwrap();

    let emitted = run_bsc(
        Some(temp.path()),
        &[
            "versioned.bsl",
            "--emit-ir",
            "--backend",
            "1.20.4",
            "--output",
            "ir",
            "--no-log",
        ],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    let ir = fs::read_to_string(temp.path().join("ir/versioned.bslir")).unwrap();
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.4\"\n"), "{ir}");

    let mismatch = run_bsc(
        Some(temp.path()),
        &[
            "check",
            "ir/versioned.bslir",
            "--backend",
            "1.20.3",
            "--message-format",
            "json",
            "--no-log",
        ],
        None,
    );
    assert_eq!(mismatch.status.code(), Some(1));
    let lines = json_lines(&mismatch.stdout);
    assert_eq!(lines[0]["kind"], "diagnostic");
    assert_eq!(lines[0]["code"], "BSL2001");
    assert_eq!(lines[0]["phase"], "ir");
    let message = lines[0]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("missing mismatch message"));
    assert!(message.contains("1.20.4"), "{message}");
    assert!(message.contains("1.20.3"), "{message}");
    assert_eq!(lines.last().unwrap()["ok"], false);

    let build_mismatch = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/versioned.bslir",
            "--output",
            "wrong",
            "--no-log",
        ],
        None,
    );
    assert_eq!(build_mismatch.status.code(), Some(1));
    assert!(
        text(&build_mismatch.stderr).contains("BSL2001"),
        "{}",
        text(&build_mismatch.stderr)
    );
    assert!(text(&build_mismatch.stderr).contains("1.20.4"));
    assert!(!temp.path().join("wrong").exists());

    let matching = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/versioned.bslir",
            "--backend",
            "1.20.4",
            "--output",
            "pack",
            "--no-log",
        ],
        None,
    );
    assert!(matching.status.success(), "{}", text(&matching.stderr));
    let manifest = fs::read_to_string(temp.path().join("pack/pack.mcmeta")).unwrap();
    assert!(manifest.contains("\"pack_format\": 26"));
    let main = fs::read_to_string(
        temp.path()
            .join("pack/data/versionedir/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main.contains("four"), "{main}");

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"versioned.bsl\",\n  \"output\": \"config-ir\",\n  \"backend\": \"1.20.3\"\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--emit-ir", "--no-log"], None);
    assert!(configured.status.success(), "{}", text(&configured.stderr));
    let configured_ir = fs::read_to_string(temp.path().join("config-ir/versioned.bslir")).unwrap();
    assert!(
        configured_ir.starts_with("bslir 3\ntarget=\"1.20.3\"\n"),
        "{configured_ir}"
    );
}

#[test]
fn emit_ir_bundles_included_sources_in_one_file() {
    let temp = TempDir::new("emit-ir-includes");
    fs::write(
        temp.path().join("root.bsl"),
        "namespace app;\nuse std.exe;\nuse app.lib;\nfn main() { tellraw(@a, \"root\"); greet(); }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("lib.bsl"),
        "namespace app;\nuse std.exe;\nexport greet;\nfn greet() { tellraw(@a, \"lib\"); }\n",
    )
    .unwrap();
    let emitted = run_bsc(
        Some(temp.path()),
        &[
            "root.bsl",
            "--include",
            "lib.bsl",
            "--emit-ir",
            "--output",
            "ir",
            "--no-log",
        ],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    assert!(temp.path().join("ir/root.bslir").is_file());
    assert_eq!(directory_snapshot(&temp.path().join("ir")).len(), 1);
    let ir = fs::read_to_string(temp.path().join("ir/root.bslir")).unwrap();
    assert_eq!(ir.matches("program \"").count(), 1);
    assert!(ir.contains("program \"app\" {"));
    assert!(ir.contains("__bs_m_app.lib.greet"));

    let direct = run_bsc(
        Some(temp.path()),
        &[
            "root.bsl",
            "--include",
            "lib.bsl",
            "--output",
            "pack-src",
            "--no-log",
        ],
        None,
    );
    assert!(direct.status.success(), "{}", text(&direct.stderr));
    let rebuilt = run_bsc(
        Some(temp.path()),
        &["build", "ir/root.bslir", "--output", "pack-ir", "--no-log"],
        None,
    );
    assert!(rebuilt.status.success(), "{}", text(&rebuilt.stderr));
    assert_eq!(
        directory_snapshot(&temp.path().join("pack-src")),
        directory_snapshot(&temp.path().join("pack-ir"))
    );
}

#[test]
fn build_emit_ir_uses_discovered_source_stem_in_default_output() {
    let temp = TempDir::new("emit-ir-build");
    fs::create_dir_all(temp.path().join("src")).unwrap();
    fs::write(
        temp.path().join("src/main.bsl"),
        "namespace app;\nuse std.exe;\nfn main() { tellraw(@a, \"hi\"); }\n",
    )
    .unwrap();
    let built = run_bsc(Some(temp.path()), &["build", "--emit-ir", "--no-log"], None);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(text(&built.stdout).contains("Emitted textual IR for `app`"));
    let output = temp.path().join("dist/app");
    assert!(output.join("main.bslir").is_file());
    assert!(!output.join("pack.mcmeta").exists());
    assert!(!output.join(".bsc-pack.json").exists());
}

#[test]
fn emit_ir_and_bslir_input_reject_invalid_flag_combinations() {
    let temp = TempDir::new("emit-ir-invalid");
    fs::write(
        temp.path().join("fine.bsl"),
        "namespace fine;\nfn main() {}\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("lib.bsl"),
        "namespace lib;\nfn main() {}\n",
    )
    .unwrap();
    let emitted = run_bsc(
        Some(temp.path()),
        &["fine.bsl", "--emit-ir", "--output", "ir", "--no-log"],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));

    let check = run_bsc(
        Some(temp.path()),
        &["check", "fine.bsl", "--emit-ir", "--no-log"],
        None,
    );
    assert_eq!(check.status.code(), Some(2));
    assert!(text(&check.stderr).contains("only valid with direct compilation"));

    let ir_emit = run_bsc(
        Some(temp.path()),
        &["ir/fine.bslir", "--emit-ir", "--output", "out", "--no-log"],
        None,
    );
    assert_eq!(ir_emit.status.code(), Some(2));
    assert!(text(&ir_emit.stderr).contains("requires a `.bsl` source"));

    let include = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/fine.bslir",
            "--include",
            "lib.bsl",
            "--output",
            "out",
            "--no-log",
        ],
        None,
    );
    assert_eq!(include.status.code(), Some(2));
    assert!(text(&include.stderr).contains("`--include` cannot be combined"));

    let no_std_check = run_bsc(
        Some(temp.path()),
        &["check", "ir/fine.bslir", "--no-std", "--no-log"],
        None,
    );
    assert_eq!(no_std_check.status.code(), Some(2));
    assert!(text(&no_std_check.stderr).contains("`--no-std` cannot be combined"));

    let no_std_build = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/fine.bslir",
            "--no-std",
            "--output",
            "out",
            "--no-log",
        ],
        None,
    );
    assert_eq!(no_std_build.status.code(), Some(2));
    assert!(text(&no_std_build.stderr).contains("`--no-std` cannot be combined"));

    let no_std_direct = run_bsc(
        Some(temp.path()),
        &["ir/fine.bslir", "--no-std", "--output", "out", "--no-log"],
        None,
    );
    assert_eq!(no_std_direct.status.code(), Some(2));
    assert!(text(&no_std_direct.stderr).contains("`--no-std` cannot be combined"));

    let level = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "fine.bsl",
            "--emit-ir",
            "--level",
            "world",
            "--no-log",
        ],
        None,
    );
    assert_eq!(level.status.code(), Some(2));
    assert!(text(&level.stderr).contains("`--level` cannot be combined"));
    assert!(!temp.path().join("out").exists());
}

#[test]
fn malformed_bslir_input_reports_diagnostics() {
    let temp = TempDir::new("bad-bslir");
    fs::write(
        temp.path().join("bad.bslir"),
        "bslir 2\ntarget=\"1.20.1\"\n\nprogram \"bad\" {\n",
    )
    .unwrap();
    let machine = run_bsc(
        Some(temp.path()),
        &["bad.bslir", "--message-format", "json", "--no-log"],
        None,
    );
    assert_eq!(machine.status.code(), Some(1));
    assert!(machine.stderr.is_empty());
    let lines = json_lines(&machine.stdout);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["kind"], "diagnostic");
    assert_eq!(lines[0]["code"], "BSL2001");
    assert_eq!(lines[0]["phase"], "ir");
    assert_eq!(lines[0]["path"], "bad.bslir");
    assert!(
        lines[0]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("missing message"))
            .starts_with("invalid .bslir: ")
    );
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(lines[1]["errorCount"], 1);
    assert!(!temp.path().join("dist").exists());

    let human = run_bsc(Some(temp.path()), &["bad.bslir", "--no-log"], None);
    assert_eq!(human.status.code(), Some(1));
    assert!(text(&human.stderr).contains("error[BSL2001]"));
    assert!(text(&human.stderr).contains("invalid .bslir"));

    let check = run_bsc(Some(temp.path()), &["check", "bad.bslir", "--no-log"], None);
    assert_eq!(check.status.code(), Some(1));
    assert!(text(&check.stderr).contains("error[BSL2001]"));
}

#[test]
fn a_missing_bslir_file_is_treated_as_a_direct_compile_error() {
    let result = run_bsc(None, &["does-not-exist.bslir", "--no-log"], None);
    assert_eq!(result.status.code(), Some(2));
    assert!(text(&result.stderr).contains("failed to read"));
    assert!(!text(&result.stderr).contains("unknown command"));
}

#[test]
fn cross_namespace_includes_build_public_module_functions() {
    let temp = TempDir::new("cross-namespace-includes");
    fs::write(
        temp.path().join("app.bsl"),
        "namespace app;\nuse lib.util;\nfn main() { show(3); }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("util.bsl"),
        "namespace lib;\nuse std.exe;\nexport show;\npub fn show(value: Int) { tellraw(@a, \"value: \" + value); }\n",
    )
    .unwrap();
    let build = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "app.bsl",
            "--include",
            "util.bsl",
            "--output",
            "out",
            "--no-log",
        ],
        None,
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    let out = temp.path().join("out");
    let snapshot = directory_snapshot(&out);
    assert!(out.join("data/app/functions/main.mcfunction").is_file());
    assert!(out.join("data/lib/functions/show.mcfunction").is_file());
    assert!(
        snapshot
            .values()
            .any(|contents| { String::from_utf8_lossy(contents).contains("function lib:show\n") }),
        "the root must call the public module function in its own namespace"
    );
    assert!(!out.join("data/std").exists());
}

#[test]
fn no_std_uses_embedded_sources_or_explicit_replacements() {
    let temp = TempDir::new("no-std-cli");
    fs::write(
        temp.path().join("main.bsl"),
        "namespace app;\nuse std.time;\nfn main() { let ticks = TICK; }\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("time.bsl"),
        "namespace std;\nexport TICK;\nconst TICK = 7;\n",
    )
    .unwrap();

    let embedded = run_bsc(Some(temp.path()), &["check", "main.bsl", "--no-log"], None);
    assert!(embedded.status.success(), "{}", text(&embedded.stderr));

    let missing = run_bsc(
        Some(temp.path()),
        &["check", "main.bsl", "--no-std", "--no-log"],
        None,
    );
    assert_eq!(missing.status.code(), Some(1));
    assert!(text(&missing.stderr).contains("std.time"));

    let replacement = run_bsc(
        Some(temp.path()),
        &[
            "check",
            "main.bsl",
            "--no-std",
            "--include",
            "time.bsl",
            "--no-log",
        ],
        None,
    );
    assert!(
        replacement.status.success(),
        "{}",
        text(&replacement.stderr)
    );

    let build = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "main.bsl",
            "--no-std",
            "--include",
            "time.bsl",
            "--output",
            "out",
            "--no-log",
        ],
        None,
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    assert!(temp.path().join("out/pack.mcmeta").is_file());

    let direct = run_bsc(
        Some(temp.path()),
        &[
            "main.bsl",
            "--no-std",
            "--include",
            "time.bsl",
            "--output",
            "direct",
            "--no-log",
        ],
        None,
    );
    assert!(direct.status.success(), "{}", text(&direct.stderr));
    assert!(temp.path().join("direct/pack.mcmeta").is_file());

    fs::write(
        temp.path().join("qualified.bsl"),
        "namespace app;\nfn main() { let ticks = std.time.TICK; }\n",
    )
    .unwrap();
    let qualified = run_bsc(
        Some(temp.path()),
        &["check", "qualified.bsl", "--no-std", "--no-log"],
        None,
    );
    assert_eq!(qualified.status.code(), Some(1));
    assert!(!qualified.status.success());
}

#[test]
#[allow(clippy::too_many_lines)]
fn max_recursion_depth_flows_through_config_cli_ir_and_manifest() {
    let temp = TempDir::new("recursion-depth");
    let source = "namespace depthpack;\nuse std.exe;\nfn down(n: Int) -> Int { if n <= 0 { return 0; }; return 1 + down(n - 1); }\nfn main() { let x = down(4); set_global_score(\"depth\", x); }\n";
    fs::write(temp.path().join("depth.bsl"), source).unwrap();

    let emitted = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "depth.bsl",
            "--max-recursion-depth",
            "11",
            "--emit-ir",
            "--output",
            "ir",
            "--no-log",
        ],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    let ir = fs::read_to_string(temp.path().join("ir/depth.bslir")).unwrap();
    assert!(
        ir.contains(
            "limits max_recursion_depth=11 max_concurrent_tasks=64 max_matrix_expansion=4096\n"
        ),
        "{ir}"
    );

    let built = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "depth.bsl",
            "--max-recursion-depth",
            "9",
            "--output",
            "pack",
            "--no-log",
        ],
        None,
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("pack/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_recursion_depth"], 9);
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 64);
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 4096);
    let helper = fs::read_to_string(
        temp.path()
            .join("pack/data/depthpack/functions/__bs/fail/recursion_limit.mcfunction"),
    )
    .unwrap();
    assert!(helper.contains("max_recursion_depth=9"), "{helper}");
    let main = fs::read_to_string(
        temp.path()
            .join("pack/data/depthpack/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main.contains("matches 9.."), "{main}");

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"depth.bsl\",\n  \"output\": \"configured\",\n  \"max_recursion_depth\": 13\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(configured.status.success(), "{}", text(&configured.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("configured/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_recursion_depth"], 13);
    let helper = fs::read_to_string(
        temp.path()
            .join("configured/data/depthpack/functions/__bs/fail/recursion_limit.mcfunction"),
    )
    .unwrap();
    assert!(helper.contains("max_recursion_depth=13"), "{helper}");

    let overridden = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "depth.bsl",
            "--output",
            "override",
            "--max-recursion-depth",
            "7",
            "--no-log",
        ],
        None,
    );
    assert!(overridden.status.success(), "{}", text(&overridden.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("override/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_recursion_depth"], 7);
    let main = fs::read_to_string(
        temp.path()
            .join("override/data/depthpack/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main.contains("matches 7.."), "{main}");

    fs::remove_file(temp.path().join("backslash.json")).unwrap();
    let from_ir = run_bsc(
        Some(temp.path()),
        &["build", "ir/depth.bslir", "--output", "from-ir", "--no-log"],
        None,
    );
    assert!(from_ir.status.success(), "{}", text(&from_ir.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("from-ir/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_recursion_depth"], 11);
    let overridden_ir = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/depth.bslir",
            "--max-recursion-depth",
            "4",
            "--output",
            "from-ir-override",
            "--no-log",
        ],
        None,
    );
    assert!(
        overridden_ir.status.success(),
        "{}",
        text(&overridden_ir.stderr)
    );
    let manifest: Value = serde_json::from_slice(
        &fs::read(temp.path().join("from-ir-override/.bsc-pack.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["limits"]["max_recursion_depth"], 4);
    let main = fs::read_to_string(
        temp.path()
            .join("from-ir-override/data/depthpack/functions/main.mcfunction"),
    )
    .unwrap();
    assert!(main.contains("matches 4.."), "{main}");
}

#[test]
fn invalid_max_recursion_depth_values_are_rejected() {
    let temp = TempDir::new("recursion-depth-invalid");
    fs::write(
        temp.path().join("depth.bsl"),
        "namespace depthbad;\nfn main() {}\n",
    )
    .unwrap();
    for value in ["0", "abc", "1.5"] {
        let build = run_bsc(
            Some(temp.path()),
            &[
                "build",
                "depth.bsl",
                "--max-recursion-depth",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(build.status.code(), Some(2), "{value}");
        let stderr = text(&build.stderr);
        assert!(
            stderr.contains("`--max-recursion-depth` expects a positive integer"),
            "{stderr}"
        );
        let check = run_bsc(
            Some(temp.path()),
            &[
                "check",
                "depth.bsl",
                "--max-recursion-depth",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(check.status.code(), Some(2), "{value}");
        let direct = run_bsc(
            Some(temp.path()),
            &["depth.bsl", "--max-recursion-depth", value, "--no-log"],
            None,
        );
        assert_eq!(direct.status.code(), Some(2), "{value}");
    }
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"depth.bsl\",\n  \"max_recursion_depth\": 0\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert_eq!(configured.status.code(), Some(2));
    assert!(
        text(&configured.stderr).contains("`max_recursion_depth` must be a positive integer"),
        "{}",
        text(&configured.stderr)
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn max_concurrent_tasks_flows_through_config_cli_ir_and_manifest() {
    let temp = TempDir::new("concurrent-tasks");
    let source = "namespace taskscli;\nasync fn work() -> Int { return 1; }\nasync fn main() { let t = spawn work(); let v = await t; }\n";
    fs::write(temp.path().join("tasks.bsl"), source).unwrap();

    let emitted = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "tasks.bsl",
            "--max-concurrent-tasks",
            "3",
            "--emit-ir",
            "--output",
            "ir",
            "--no-log",
        ],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    let ir = fs::read_to_string(temp.path().join("ir/tasks.bslir")).unwrap();
    assert!(
        ir.contains(
            "limits max_recursion_depth=64 max_concurrent_tasks=3 max_matrix_expansion=4096\n"
        ),
        "{ir}"
    );
    assert!(ir.contains("spawn slot="), "{ir}");

    let built = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "tasks.bsl",
            "--max-concurrent-tasks",
            "5",
            "--output",
            "pack",
            "--no-log",
        ],
        None,
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("pack/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 5);
    assert_eq!(manifest["limits"]["max_recursion_depth"], 64);
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 4096);
    let snapshot = directory_snapshot(&temp.path().join("pack"));
    let functions: String = snapshot
        .iter()
        .filter(|(path, _)| path.ends_with(".mcfunction"))
        .map(|(_, contents)| String::from_utf8_lossy(contents).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        functions.contains("matches 5.. run function taskscli:__bs/fail/task_limit"),
        "{functions}"
    );

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"tasks.bsl\",\n  \"output\": \"configured\",\n  \"max_concurrent_tasks\": 7\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(configured.status.success(), "{}", text(&configured.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("configured/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 7);
    let snapshot = directory_snapshot(&temp.path().join("configured"));
    let functions: String = snapshot
        .iter()
        .filter(|(path, _)| path.ends_with(".mcfunction"))
        .map(|(_, contents)| String::from_utf8_lossy(contents).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        functions.contains("matches 7.. run function taskscli:__bs/fail/task_limit"),
        "{functions}"
    );

    let overridden = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "tasks.bsl",
            "--max-concurrent-tasks",
            "9",
            "--output",
            "override",
            "--no-log",
        ],
        None,
    );
    assert!(overridden.status.success(), "{}", text(&overridden.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("override/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 9);

    fs::remove_file(temp.path().join("backslash.json")).unwrap();
    let from_ir = run_bsc(
        Some(temp.path()),
        &["build", "ir/tasks.bslir", "--output", "from-ir", "--no-log"],
        None,
    );
    assert!(from_ir.status.success(), "{}", text(&from_ir.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("from-ir/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 3);
    let overridden_ir = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/tasks.bslir",
            "--max-concurrent-tasks",
            "4",
            "--output",
            "from-ir-override",
            "--no-log",
        ],
        None,
    );
    assert!(
        overridden_ir.status.success(),
        "{}",
        text(&overridden_ir.stderr)
    );
    let manifest: Value = serde_json::from_slice(
        &fs::read(temp.path().join("from-ir-override/.bsc-pack.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["limits"]["max_concurrent_tasks"], 4);
    let snapshot = directory_snapshot(&temp.path().join("from-ir-override"));
    let functions: String = snapshot
        .iter()
        .filter(|(path, _)| path.ends_with(".mcfunction"))
        .map(|(_, contents)| String::from_utf8_lossy(contents).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        functions.contains("matches 4.. run function taskscli:__bs/fail/task_limit"),
        "{functions}"
    );
}

#[test]
fn invalid_max_concurrent_tasks_values_are_rejected() {
    let temp = TempDir::new("concurrent-tasks-invalid");
    fs::write(
        temp.path().join("tasks.bsl"),
        "namespace tasksbad;\nasync fn main() {}\n",
    )
    .unwrap();
    for value in ["0", "abc", "1.5"] {
        let build = run_bsc(
            Some(temp.path()),
            &[
                "build",
                "tasks.bsl",
                "--max-concurrent-tasks",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(build.status.code(), Some(2), "{value}");
        let stderr = text(&build.stderr);
        assert!(
            stderr.contains("`--max-concurrent-tasks` expects a positive integer"),
            "{stderr}"
        );
        let check = run_bsc(
            Some(temp.path()),
            &[
                "check",
                "tasks.bsl",
                "--max-concurrent-tasks",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(check.status.code(), Some(2), "{value}");
        let direct = run_bsc(
            Some(temp.path()),
            &["tasks.bsl", "--max-concurrent-tasks", value, "--no-log"],
            None,
        );
        assert_eq!(direct.status.code(), Some(2), "{value}");
    }
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"tasks.bsl\",\n  \"max_concurrent_tasks\": 0\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert_eq!(configured.status.code(), Some(2));
    assert!(
        text(&configured.stderr).contains("`max_concurrent_tasks` must be a positive integer"),
        "{}",
        text(&configured.stderr)
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn max_matrix_expansion_flows_through_config_cli_ir_and_manifest() {
    let temp = TempDir::new("matrix-expansion");
    fs::write(
        temp.path().join("matrix.bsl"),
        "namespace matrixcli;\nfn main() {\n    execute as [@e, @a] positioned [0, 1] 0 0 { raw { say hi; }; };\n}\n",
    )
    .unwrap();

    let emitted = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "matrix.bsl",
            "--max-matrix-expansion",
            "4",
            "--emit-ir",
            "--output",
            "ir",
            "--no-log",
        ],
        None,
    );
    assert!(emitted.status.success(), "{}", text(&emitted.stderr));
    let ir = fs::read_to_string(temp.path().join("ir/matrix.bslir")).unwrap();
    assert!(
        ir.contains(
            "limits max_recursion_depth=64 max_concurrent_tasks=64 max_matrix_expansion=4\n"
        ),
        "{ir}"
    );
    assert!(ir.contains("execute_matrix "), "{ir}");

    let built = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "matrix.bsl",
            "--max-matrix-expansion",
            "4",
            "--output",
            "pack",
            "--no-log",
        ],
        None,
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("pack/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 4);
    assert_eq!(manifest["limits"]["max_recursion_depth"], 64);

    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"matrix.bsl\",\n  \"output\": \"configured\",\n  \"max_matrix_expansion\": 5\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert!(configured.status.success(), "{}", text(&configured.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("configured/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 5);

    let overridden = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "matrix.bsl",
            "--max-matrix-expansion",
            "6",
            "--output",
            "override",
            "--no-log",
        ],
        None,
    );
    assert!(overridden.status.success(), "{}", text(&overridden.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("override/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 6);

    let limited = run_bsc(
        Some(temp.path()),
        &[
            "check",
            "matrix.bsl",
            "--max-matrix-expansion",
            "3",
            "--no-log",
        ],
        None,
    );
    assert_eq!(limited.status.code(), Some(1));
    let stderr = text(&limited.stderr);
    assert!(stderr.contains("error[BSL3102]"), "{stderr}");
    assert!(stderr.contains("max_matrix_expansion=3"), "{stderr}");

    fs::remove_file(temp.path().join("backslash.json")).unwrap();
    let from_ir = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/matrix.bslir",
            "--output",
            "from-ir",
            "--no-log",
        ],
        None,
    );
    assert!(from_ir.status.success(), "{}", text(&from_ir.stderr));
    let manifest: Value =
        serde_json::from_slice(&fs::read(temp.path().join("from-ir/.bsc-pack.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 4);

    let overridden_ir = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/matrix.bslir",
            "--max-matrix-expansion",
            "5",
            "--output",
            "from-ir-override",
            "--no-log",
        ],
        None,
    );
    assert!(
        overridden_ir.status.success(),
        "{}",
        text(&overridden_ir.stderr)
    );
    let manifest: Value = serde_json::from_slice(
        &fs::read(temp.path().join("from-ir-override/.bsc-pack.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["limits"]["max_matrix_expansion"], 5);

    let limited_ir = run_bsc(
        Some(temp.path()),
        &[
            "build",
            "ir/matrix.bslir",
            "--max-matrix-expansion",
            "3",
            "--output",
            "from-ir-limited",
            "--no-log",
        ],
        None,
    );
    assert_eq!(limited_ir.status.code(), Some(1));
    let stderr = text(&limited_ir.stderr);
    assert!(stderr.contains("error[BSL3102]"), "{stderr}");
    assert!(stderr.contains("max_matrix_expansion=3"), "{stderr}");
}

#[test]
fn invalid_max_matrix_expansion_values_are_rejected() {
    let temp = TempDir::new("matrix-expansion-invalid");
    fs::write(
        temp.path().join("matrix.bsl"),
        "namespace matrixbad;\nfn main() {}\n",
    )
    .unwrap();
    for value in ["0", "abc", "1.5"] {
        let build = run_bsc(
            Some(temp.path()),
            &[
                "build",
                "matrix.bsl",
                "--max-matrix-expansion",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(build.status.code(), Some(2), "{value}");
        let stderr = text(&build.stderr);
        assert!(
            stderr.contains("`--max-matrix-expansion` expects a positive integer"),
            "{stderr}"
        );
        let check = run_bsc(
            Some(temp.path()),
            &[
                "check",
                "matrix.bsl",
                "--max-matrix-expansion",
                value,
                "--no-log",
            ],
            None,
        );
        assert_eq!(check.status.code(), Some(2), "{value}");
        let direct = run_bsc(
            Some(temp.path()),
            &["matrix.bsl", "--max-matrix-expansion", value, "--no-log"],
            None,
        );
        assert_eq!(direct.status.code(), Some(2), "{value}");
    }
    fs::write(
        temp.path().join("backslash.json"),
        "{\n  \"source\": \"matrix.bsl\",\n  \"max_matrix_expansion\": 0\n}\n",
    )
    .unwrap();
    let configured = run_bsc(Some(temp.path()), &["build", "--no-log"], None);
    assert_eq!(configured.status.code(), Some(2));
    assert!(
        text(&configured.stderr).contains("`max_matrix_expansion` must be a positive integer"),
        "{}",
        text(&configured.stderr)
    );
}
