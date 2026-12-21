#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

mod vanilla;

const TASKS: [&str; 12] = [
    "fmt",
    "fmt-check",
    "check",
    "test",
    "compile",
    "golden-check",
    "golden-update",
    "extension-check",
    "export",
    "changelog",
    "ci-agent",
    "vanilla-consts",
];

struct Step {
    name: String,
    command: String,
    exit_code: i32,
    stdout: String,
    stderr: String,
}

struct Session {
    root: PathBuf,
    task: String,
    args: Vec<String>,
    run_id: String,
    started_unix_ms: u128,
    steps: Vec<Step>,
    writes: Vec<String>,
}

impl Session {
    fn new(task: &str, args: &[String]) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .map_or_else(
                || env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                Path::to_path_buf,
            );
        let now = now_ms();
        let mut run_id = format!("{task}-{now}-{}", std::process::id());
        let reports = root.join(".cache").join("backslash").join("reports");
        if reports.join(&run_id).exists() {
            run_id.push_str("-retry");
        }
        Self {
            root,
            task: task.to_owned(),
            args: args.to_vec(),
            run_id,
            started_unix_ms: now,
            steps: Vec::new(),
            writes: Vec::new(),
        }
    }

    fn tmp_dir(&self) -> PathBuf {
        self.root
            .join(".cache")
            .join("backslash")
            .join("tmp")
            .join(&self.run_id)
    }

    fn report_dir(&self) -> PathBuf {
        self.root
            .join(".cache")
            .join("backslash")
            .join("reports")
            .join(&self.run_id)
    }

    fn run(&mut self, name: &str, program: &OsStr, args: &[String]) -> i32 {
        let command = format_command(program, args);
        // A shared system TEMP can reject MSVC link.exe's lnk{GUID}.tmp file
        // even when ordinary writes succeed; isolate it per task run instead.
        let temp_dir = self.tmp_dir().join("process-temp");
        let result = fs::create_dir_all(&temp_dir).and_then(|()| {
            Command::new(program)
                .args(args)
                .current_dir(&self.root)
                .env("TEMP", &temp_dir)
                .env("TMP", &temp_dir)
                .env("TMPDIR", &temp_dir)
                .output()
        });
        let (exit_code, stdout, stderr) = match result {
            Ok(output) => (
                output.status.code().unwrap_or(1),
                String::from_utf8_lossy(&output.stdout).into_owned(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ),
            Err(error) => (
                2,
                String::new(),
                format!("cannot start `{command}`: {error}\n"),
            ),
        };
        print!("{stdout}");
        eprint!("{stderr}");
        self.steps.push(Step {
            name: name.to_owned(),
            command,
            exit_code,
            stdout,
            stderr,
        });
        exit_code
    }

    fn cargo(&mut self, name: &str, args: &[&str]) -> i32 {
        let program = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        self.run(name, &program, &owned)
    }

    fn cargo_streaming(&mut self, name: &str, args: &[&str]) -> i32 {
        let program = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        self.run_streaming(name, &program, &owned)
    }

    fn run_streaming(&mut self, name: &str, program: &OsStr, args: &[String]) -> i32 {
        let command = format_command(program, args);
        // A shared system TEMP can reject MSVC link.exe's lnk{GUID}.tmp file
        // even when ordinary writes succeed; isolate it per task run instead.
        let temp_dir = self.tmp_dir().join("process-temp");
        let result = fs::create_dir_all(&temp_dir).and_then(|()| {
            let mut child = Command::new(program);
            child
                .args(args)
                .current_dir(&self.root)
                .env("TEMP", &temp_dir)
                .env("TMP", &temp_dir)
                .env("TMPDIR", &temp_dir)
                // Piped output disables child TTY detection, so request color
                // explicitly for cargo and pnpm while still teeing the output.
                .env("CARGO_TERM_COLOR", "always")
                .env("FORCE_COLOR", "1")
                .env("CLICOLOR_FORCE", "1")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut spawned = child.spawn()?;
            let Some(stdout) = spawned.stdout.take() else {
                let _ = spawned.kill();
                let _ = spawned.wait();
                return Err(io::Error::other("child stdout was not piped"));
            };
            let Some(stderr) = spawned.stderr.take() else {
                let _ = spawned.kill();
                let _ = spawned.wait();
                return Err(io::Error::other("child stderr was not piped"));
            };
            let stdout_handle = thread::spawn(move || pump_output(stdout, OutputStream::Stdout));
            let stderr_handle = thread::spawn(move || pump_output(stderr, OutputStream::Stderr));
            let status = spawned.wait()?;
            let stdout = stdout_handle
                .join()
                .map_err(|_| io::Error::other("stdout reader panicked"))??;
            let stderr = stderr_handle
                .join()
                .map_err(|_| io::Error::other("stderr reader panicked"))??;
            Ok((status.code().unwrap_or(1), stdout, stderr))
        });
        let (exit_code, stdout, stderr) = match result {
            Ok(result) => result,
            Err(error) => {
                let message = format!("cannot run `{command}`: {error}\n");
                eprint!("{message}");
                (2, Vec::new(), message.into_bytes())
            }
        };
        self.steps.push(Step {
            name: name.to_owned(),
            command,
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        });
        exit_code
    }

    fn bsc_binary(&self) -> PathBuf {
        self.root
            .join("target")
            .join("debug")
            .join(format!("bsc{}", env::consts::EXE_SUFFIX))
    }

    fn build_bsc(&mut self) -> i32 {
        self.cargo(
            "build bsc",
            &["build", "-p", "bsc", "--bin", "bsc", "--offline"],
        )
    }

    fn write_report(&self, exit_code: i32) -> Result<PathBuf, String> {
        let directory = self.report_dir();
        fs::create_dir_all(&directory)
            .map_err(|error| format!("cannot create report directory: {error}"))?;
        let mut text = String::new();
        writeln!(text, "task: {}", self.task).expect("writing to String cannot fail");
        writeln!(text, "args: {:?}", self.args).expect("writing to String cannot fail");
        writeln!(text, "cwd: {}", self.root.display()).expect("writing to String cannot fail");
        writeln!(text, "run_id: {}", self.run_id).expect("writing to String cannot fail");
        writeln!(text, "started_unix_ms: {}", self.started_unix_ms)
            .expect("writing to String cannot fail");
        writeln!(text, "finished_unix_ms: {}", now_ms()).expect("writing to String cannot fail");
        writeln!(text, "exit_code: {exit_code}").expect("writing to String cannot fail");
        for path in &self.writes {
            writeln!(text, "write: {path}").expect("writing to String cannot fail");
        }
        for step in &self.steps {
            writeln!(text, "\n=== step: {} ===", step.name).expect("writing to String cannot fail");
            writeln!(text, "command: {}", step.command).expect("writing to String cannot fail");
            writeln!(text, "exit_code: {}", step.exit_code).expect("writing to String cannot fail");
            writeln!(text, "--- stdout ---\n{}", step.stdout)
                .expect("writing to String cannot fail");
            writeln!(text, "--- stderr ---\n{}", step.stderr)
                .expect("writing to String cannot fail");
        }
        let path = directory.join("report.txt");
        fs::write(&path, text).map_err(|error| format!("cannot write report: {error}"))?;
        Ok(path)
    }
}

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let Some((task, rest)) = arguments.split_first() else {
        print_help();
        return;
    };
    if matches!(task.as_str(), "-h" | "--help") {
        print_help();
        return;
    }
    if !TASKS.contains(&task.as_str()) {
        eprintln!("error: unknown task `{task}`");
        print_help();
        std::process::exit(2);
    }
    if rest
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        print_task_help(task);
        return;
    }
    let mut session = Session::new(task, rest);
    let code = dispatch(&mut session, rest);
    let report = session.write_report(code);
    let code = match report {
        Ok(path) => {
            println!("report: {}", path.display());
            code
        }
        Err(error) => {
            eprintln!("error: {error}");
            if code == 0 { 2 } else { code }
        }
    };
    std::process::exit(code);
}

fn dispatch(session: &mut Session, args: &[String]) -> i32 {
    match session.task.as_str() {
        "fmt" => no_args(session, args, |session| {
            session.cargo("cargo fmt", &["fmt", "--all"])
        }),
        "fmt-check" => no_args(session, args, |session| {
            session.cargo("cargo fmt --check", &["fmt", "--all", "--", "--check"])
        }),
        "check" => no_args(session, args, |session| {
            session.cargo(
                "cargo clippy",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--offline",
                    "--",
                    "-D",
                    "warnings",
                ],
            )
        }),
        "test" => no_args(session, args, |session| {
            session.cargo("cargo test", &["test", "--workspace", "--offline"])
        }),
        "compile" => compile_task(session, args),
        "golden-check" => no_args(session, args, |session| golden_task(session, false)),
        "golden-update" => no_args(session, args, |session| golden_task(session, true)),
        "extension-check" => extension_check(session, args),
        "export" => no_args(session, args, export_task),
        "changelog" => changelog_task(session, args),
        "ci-agent" => no_args(session, args, ci_agent),
        "vanilla-consts" => vanilla::vanilla_consts_task(session, args),
        _ => 2,
    }
}

fn no_args(session: &mut Session, args: &[String], task: fn(&mut Session) -> i32) -> i32 {
    if !args.is_empty() {
        eprintln!(
            "error: task `{}` takes no arguments; run `bsc-dev {} --help`",
            session.task, session.task
        );
        return 2;
    }
    task(session)
}

fn compile_task(session: &mut Session, args: &[String]) -> i32 {
    let mut source: Option<String> = None;
    let mut output: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--out" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("error: `--out` requires a value");
                    return 2;
                };
                output = Some(value.clone());
            }
            value if value.starts_with('-') => {
                eprintln!("error: unknown compile option `{value}`");
                return 2;
            }
            value if source.is_none() => source = Some(value.to_owned()),
            value => {
                eprintln!("error: unexpected extra source argument `{value}`");
                return 2;
            }
        }
        index += 1;
    }
    let code = session.build_bsc();
    if code != 0 {
        return code;
    }
    let source = source.unwrap_or_else(|| "examples/hello.bsl".to_owned());
    let output = output.unwrap_or_else(|| {
        session
            .tmp_dir()
            .join("pack")
            .to_string_lossy()
            .into_owned()
    });
    let bsc = session.bsc_binary();
    let code = session.run(
        "bsc build",
        bsc.as_os_str(),
        &[
            "build".to_owned(),
            source,
            "--out".to_owned(),
            output.clone(),
            "--message-format=json".to_owned(),
        ],
    );
    if code == 0 {
        session.writes.push(output);
    }
    code
}

fn golden_task(session: &mut Session, update: bool) -> i32 {
    let code = session.build_bsc();
    if code != 0 {
        return code;
    }
    let golden_root = session
        .root
        .join("crates")
        .join("bsc-analyzer")
        .join("tests")
        .join("golden");
    let cases = [
        (
            "hello",
            session.root.join("examples").join("hello.bsl"),
            golden_root.join("hello"),
        ),
        (
            "stdlib",
            session
                .root
                .join("crates")
                .join("bsc-analyzer")
                .join("tests")
                .join("fixtures")
                .join("stdlib_source.bsl"),
            golden_root.join("stdlib"),
        ),
    ];
    if update {
        for (name, source, expected) in &cases {
            let pack = session.tmp_dir().join(format!("pack-{name}"));
            let code = build_pack(session, source, &pack);
            if code != 0 {
                return code;
            }
            match update_golden(expected, &pack, &session.run_id) {
                Ok(write) => {
                    session.writes.push(write.display().to_string());
                    println!("updated golden directory: {}", write.display());
                }
                Err(error) => {
                    eprintln!("error: could not update golden `{name}`: {error}");
                    return 2;
                }
            }
        }
        return 0;
    }
    let mut files = 0;
    for (name, source, expected) in &cases {
        let first = session.tmp_dir().join(format!("{name}-a"));
        let second = session.tmp_dir().join(format!("{name}-b"));
        let code = build_pack(session, source, &first);
        if code != 0 {
            return code;
        }
        let code = build_pack(session, source, &second);
        if code != 0 {
            return code;
        }
        for (label, actual) in [("golden", &first), ("determinism", &second)] {
            if let Err(error) = compare_directories(expected, actual) {
                eprintln!("error: {name} {label} mismatch: {error}");
                return 1;
            }
        }
        files += match files_under(expected, false) {
            Ok(files) => files.len(),
            Err(error) => {
                eprintln!("error: {name} golden cannot be listed: {error}");
                return 2;
            }
        };
    }
    println!(
        "golden-check: {files} files match across {} fixtures and builds are byte-identical",
        cases.len()
    );
    0
}

fn build_pack(session: &mut Session, source: &Path, output: &Path) -> i32 {
    let bsc = session.bsc_binary();
    session.run(
        "bsc build",
        bsc.as_os_str(),
        &[
            "build".to_owned(),
            source.to_string_lossy().into_owned(),
            "--out".to_owned(),
            output.to_string_lossy().into_owned(),
            "--message-format=json".to_owned(),
        ],
    )
}

fn update_golden(expected: &Path, pack: &Path, run_id: &str) -> Result<PathBuf, String> {
    let name = expected
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "golden directory has no name".to_owned())?;
    let parent = expected
        .parent()
        .ok_or_else(|| "golden directory has no parent".to_owned())?;
    let staging = parent.join(format!(".{name}-staging-{run_id}"));
    let backup = parent.join(format!(".{name}-backup-{run_id}"));
    if staging.exists() || backup.exists() {
        return Err("golden staging or backup path already exists".to_owned());
    }
    fs::create_dir_all(&staging)
        .map_err(|error| format!("cannot create golden staging: {error}"))?;
    copy_pack_files(pack, &staging).inspect_err(|_error| {
        let _ = fs::remove_dir_all(&staging);
    })?;
    if expected.exists() {
        fs::rename(expected, &backup).map_err(|error| {
            let _ = fs::remove_dir_all(&staging);
            format!("cannot move old golden aside: {error}")
        })?;
    }
    if let Err(error) = fs::rename(&staging, expected) {
        if backup.exists() {
            let _ = fs::rename(&backup, expected);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("cannot install new golden: {error}"));
    }
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(expected.to_path_buf())
}

fn copy_pack_files(pack: &Path, target: &Path) -> Result<(), String> {
    for relative in files_under(pack, true)? {
        let destination = target.join(&relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        fs::copy(pack.join(&relative), &destination)
            .map_err(|error| format!("cannot copy {}: {error}", relative.to_string_lossy()))?;
    }
    Ok(())
}

fn compare_directories(expected: &Path, actual: &Path) -> Result<(), String> {
    let expected_files = files_under(expected, false)?;
    let actual_files = files_under(actual, true)?;
    if expected_files != actual_files {
        let missing: Vec<_> = expected_files.difference(&actual_files).collect();
        let extra: Vec<_> = actual_files.difference(&expected_files).collect();
        return Err(format!(
            "path sets differ; missing={missing:?} extra={extra:?}"
        ));
    }
    for relative in expected_files {
        let left = fs::read(expected.join(&relative)).map_err(|error| {
            format!(
                "cannot read expected {}: {error}",
                relative.to_string_lossy()
            )
        })?;
        let right = fs::read(actual.join(&relative)).map_err(|error| {
            format!("cannot read actual {}: {error}", relative.to_string_lossy())
        })?;
        if left != right {
            return Err(format!("content differs at {}", relative.to_string_lossy()));
        }
    }
    Ok(())
}

fn files_under(root: &Path, skip_manifest: bool) -> Result<BTreeSet<PathBuf>, String> {
    let mut files = BTreeSet::new();
    collect_files(root, root, skip_manifest, &mut files)?;
    Ok(files)
}

fn collect_files(
    root: &Path,
    directory: &Path,
    skip_manifest: bool,
    files: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("cannot read directory {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read directory entry: {error}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, skip_manifest, files)?;
        } else if !(skip_manifest && entry.file_name() == OsStr::new(".bsc-pack.json")) {
            files.insert(
                path.strip_prefix(root)
                    .map_or_else(|_| path.clone(), Path::to_path_buf),
            );
        }
    }
    Ok(())
}

fn extension_check(session: &mut Session, args: &[String]) -> i32 {
    if args.iter().any(|arg| arg != "--unit" && arg != "--host") || args.len() > 1 {
        eprintln!("error: extension-check accepts only `--unit` or `--host`");
        return 2;
    }
    let host_mode = args.iter().any(|arg| arg == "--host");
    let extension = session.root.join("vscode");
    if !extension.join("package.json").is_file() || !extension.join("node_modules").is_dir() {
        eprintln!(
            "UNVERIFIED_ENV: vscode/package.json or vscode/node_modules is missing; run `pnpm install --frozen-lockfile` in vscode/ first."
        );
        return 2;
    }
    if host_mode {
        let code = session.cargo(
            "cargo build bsc",
            &["build", "--offline", "-p", "bsc", "--bin", "bsc"],
        );
        if code != 0 {
            return code;
        }
        let code = session.cargo(
            "cargo build bsc-lsp",
            &["build", "--offline", "-p", "bsc-lsp", "--bin", "bsc-lsp"],
        );
        if code != 0 {
            return code;
        }
        return session.run(
            "pnpm run test:host",
            &pnpm_program(),
            &[
                "--dir".to_owned(),
                "vscode".to_owned(),
                "run".to_owned(),
                "test:host".to_owned(),
            ],
        );
    }
    session.run(
        "pnpm run test:unit",
        &pnpm_program(),
        &[
            "--dir".to_owned(),
            "vscode".to_owned(),
            "run".to_owned(),
            "test:unit".to_owned(),
        ],
    )
}

fn pnpm_program() -> OsString {
    if cfg!(windows) {
        OsString::from("pnpm.cmd")
    } else {
        OsString::from("pnpm")
    }
}

fn copy_export(source: &Path, destination: &Path) -> Result<(), String> {
    fs::copy(source, destination).map(|_| ()).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            source.display(),
            destination.display()
        )
    })
}

fn copy_export_tree(source: &Path, destination: &Path, skip: &[&str]) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| {
        format!(
            "cannot create export directory {}: {error}",
            destination.display()
        )
    })?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read directory entry: {error}"))?;
        let name = entry.file_name();
        if skip.iter().any(|skipped| name == OsStr::new(skipped)) {
            continue;
        }
        let source_path = entry.path();
        let destination_path = destination.join(&name);
        if source_path.is_dir() {
            copy_export_tree(&source_path, &destination_path, skip)?;
        } else {
            copy_export(&source_path, &destination_path)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum OutputStream {
    Stdout,
    Stderr,
}

fn pump_output<R: Read>(mut reader: R, stream: OutputStream) -> io::Result<Vec<u8>> {
    let mut captured = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let chunk = &buffer[..count];
        captured.extend_from_slice(chunk);
        match stream {
            OutputStream::Stdout => {
                let mut output = io::stdout().lock();
                let _ = output.write_all(chunk);
                let _ = output.flush();
            }
            OutputStream::Stderr => {
                let mut output = io::stderr().lock();
                let _ = output.write_all(chunk);
                let _ = output.flush();
            }
        }
    }
    Ok(captured)
}

#[allow(clippy::too_many_lines)]
fn export_task(session: &mut Session) -> i32 {
    let root = session.root.clone();
    let build = root.join("build");
    if build.exists()
        && let Err(error) = fs::remove_dir_all(&build)
    {
        eprintln!("error: cannot clear export directory: {error}");
        return 2;
    }
    if let Err(error) = fs::create_dir_all(build.join("bin"))
        .and_then(|()| fs::create_dir_all(build.join("vscode")))
    {
        eprintln!("error: cannot create export directories: {error}");
        return 2;
    }
    let code = session.cargo_streaming(
        "cargo build --release bsc",
        &[
            "build",
            "--release",
            "-p",
            "bsc",
            "--bin",
            "bsc",
            "--offline",
        ],
    );
    if code != 0 {
        return code;
    }
    let code = session.cargo_streaming(
        "cargo build --release bsc-lsp",
        &[
            "build",
            "--release",
            "-p",
            "bsc-lsp",
            "--bin",
            "bsc-lsp",
            "--offline",
        ],
    );
    if code != 0 {
        return code;
    }
    for stem in ["bsc", "bsc-lsp"] {
        let binary_name = format!("{stem}{}", env::consts::EXE_SUFFIX);
        let binary_source = root.join("target").join("release").join(&binary_name);
        let binary_destination = build.join("bin").join(&binary_name);
        if let Err(error) = copy_export(&binary_source, &binary_destination) {
            eprintln!("error: {error}");
            return 2;
        }
        session
            .writes
            .push(binary_destination.display().to_string());
    }

    let vsix_source_dir = root.join("vscode").join("build").join("vsix");
    if vsix_source_dir.exists()
        && let Err(error) = fs::remove_dir_all(&vsix_source_dir)
    {
        eprintln!("error: cannot clear old VSIX staging: {error}");
        return 2;
    }
    let code = session.run_streaming(
        "pnpm run package",
        &pnpm_program(),
        &[
            "--dir".to_owned(),
            "vscode".to_owned(),
            "run".to_owned(),
            "package".to_owned(),
        ],
    );
    if code != 0 {
        return code;
    }
    let vsix_entry = fs::read_dir(&vsix_source_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension() == Some(OsStr::new("vsix")));
    let Some(vsix_source) = vsix_entry else {
        eprintln!("error: pnpm run package did not produce a VSIX");
        return 2;
    };
    let vsix_destination = build.join("vscode").join("backslash.vsix");
    if let Err(error) = copy_export(&vsix_source, &vsix_destination) {
        eprintln!("error: {error}");
        return 2;
    }
    session.writes.push(vsix_destination.display().to_string());
    let zed_destination = build.join("zed");
    if let Err(error) = copy_export_tree(
        &root.join("zed"),
        &zed_destination,
        &["target", "extension.wasm", "grammars"],
    ) {
        eprintln!("error: {error}");
        return 2;
    }
    session.writes.push(zed_destination.display().to_string());
    for file in ["README.md", "LICENSE"] {
        let destination = build.join(file);
        if let Err(error) = copy_export(&root.join(file), &destination) {
            eprintln!("error: {error}");
            return 2;
        }
        session.writes.push(destination.display().to_string());
    }
    println!("exported {}", build.display());
    0
}

fn changelog_task(session: &mut Session, args: &[String]) -> i32 {
    let temp = session.root.join("dev/changelog/.tmp");
    if let Err(error) = fs::create_dir_all(&temp) {
        eprintln!(
            "error: cannot create changelog workspace {}: {error}",
            temp.display()
        );
        return 2;
    }
    let python = env::var_os("PYTHON").unwrap_or_else(|| OsString::from("python"));
    let script = session
        .root
        .join(".agents/skills/changelog-entry/scripts/changelog.py");
    let mut arguments = vec![script.to_string_lossy().into_owned()];
    arguments.extend(args.iter().cloned());
    session.run("changelog", &python, &arguments)
}

type Check = (&'static str, fn(&mut Session) -> i32);

fn ci_agent(session: &mut Session) -> i32 {
    let before = match snapshot(&session.root) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("error: cannot snapshot working tree: {error}");
            return 2;
        }
    };
    let checks: [Check; 4] = [
        ("fmt-check", |session| {
            session.cargo("cargo fmt --check", &["fmt", "--all", "--", "--check"])
        }),
        ("check", |session| {
            session.cargo(
                "cargo clippy",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--offline",
                    "--",
                    "-D",
                    "warnings",
                ],
            )
        }),
        ("test", |session| {
            session.cargo("cargo test", &["test", "--workspace", "--offline"])
        }),
        ("golden-check", |session| golden_task(session, false)),
    ];
    let mut failed = None;
    for (name, check) in checks {
        let code = check(session);
        if code != 0 && failed.is_none() {
            failed = Some(code);
            eprintln!("ci-agent: first failing step: {name} (exit {code})");
            break;
        }
    }
    if let Some(code) = failed {
        return code;
    }
    if session.root.join("vscode").is_dir() {
        let code = extension_check(session, &["--unit".to_owned()]);
        if code != 0 {
            eprintln!("ci-agent: first failing step: extension-check --unit (exit {code})");
            return code;
        }
    }
    let after = match snapshot(&session.root) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("error: cannot snapshot working tree after checks: {error}");
            return 2;
        }
    };
    if before != after {
        let mut changed: BTreeSet<PathBuf> = BTreeSet::new();
        for (path, value) in &before {
            if after.get(path) != Some(value) {
                changed.insert(path.clone());
            }
        }
        for path in after.keys() {
            if !before.contains_key(path) {
                changed.insert(path.clone());
            }
        }
        eprintln!("error: read-only gate observed working-tree changes:");
        for path in changed {
            eprintln!("  {}", path.display());
        }
        return 1;
    }
    println!("ci-agent: fmt-check, check, test, golden-check passed; working tree unchanged");
    0
}

fn snapshot(root: &Path) -> Result<BTreeMap<PathBuf, (u64, u64)>, String> {
    let mut files = BTreeMap::new();
    snapshot_directory(root, root, &mut files)?;
    Ok(files)
}

fn snapshot_directory(
    root: &Path,
    directory: &Path,
    files: &mut BTreeMap<PathBuf, (u64, u64)>,
) -> Result<(), String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read directory entry: {error}"))?;
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if matches!(
                name.to_str(),
                Some(".git" | ".cache" | "target" | "build" | "node_modules" | "dist" | "out")
            ) {
                continue;
            }
            snapshot_directory(root, &path, files)?;
        } else {
            let bytes = fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let relative = path
                .strip_prefix(root)
                .map_or_else(|_| path.clone(), Path::to_path_buf);
            files.insert(relative, (bytes.len() as u64, hash_bytes(&bytes)));
        }
    }
    Ok(())
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn format_command(program: &OsStr, args: &[String]) -> String {
    std::iter::once(program.to_string_lossy().into_owned())
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn print_help() {
    println!(
        "Usage: cargo dev <task> [arguments]\n\nTasks:\n  fmt              Format Rust sources\n  fmt-check        Check Rust formatting\n  check            Run Clippy for the workspace with warnings denied\n  test             Run Rust workspace tests\n  compile          Build bsc and compile a source to an isolated pack\n  golden-check     Compare inputs with the committed goldens\n  golden-update    Regenerate the committed goldens\n  extension-check  Run VS Code tests: --unit or --host\n  export           Build the hand-off tree under build/\n  changelog        Run the changelog editor\n  ci-agent         Run the read-only gate\n  vanilla-consts   Generate vanilla Minecraft constant modules"
    );
}

fn print_task_help(task: &str) {
    match task {
        "compile" => println!(
            "Usage: cargo dev compile [source] [--out <dir>]\nDefaults: examples/hello.bsl and an isolated .cache/backslash/tmp/<run-id>/pack directory."
        ),
        "extension-check" => println!(
            "Usage: cargo dev extension-check [--unit|--host]\n--unit runs the VS Code extension's pnpm tests. --host runs the VS Code Extension Host tests."
        ),
        "export" => {
            println!("Usage: cargo dev export\nBuilds the release hand-off tree under build/.");
        }
        "changelog" => {
            println!("Usage: cargo dev changelog <arguments>\nRuns the changelog editor.");
        }
        "vanilla-consts" => println!(
            "Usage: cargo dev vanilla-consts [--java <path>] [--offline] [--force]\nDeploys the root eula.txt with eula=false when missing and stops until it is signed with eula=true. Then extracts vanilla registry protocol IDs for all selectable backend versions through the Minecraft data generator, writes crates/lang-frontend/stdlib/minecraft_*.bsl, and refreshes the generated 1.20.1 block-validation table in crates/lang-frontend/src/vanilla_blocks.rs."
        ),
        _ => println!("Usage: cargo dev {task}\nThis task takes no arguments."),
    }
}
