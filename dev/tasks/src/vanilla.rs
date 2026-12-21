//! Minecraft EULA deployment and vanilla constant-table generation task.
//!
//! The vanilla constant generator downloads and runs official Minecraft server
//! jars. The root `eula.txt` is deployed in the non-agreed state before any
//! download and must be signed manually with `eula=true`; the task stops while
//! it is missing or unsigned.

use super::Session;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const EULA_FILE_NAME: &str = "eula.txt";
const BLOCK_VOCABULARY_VERSION: &str = "1.20.1";
const EULA_TEMPLATE: &str = "\
# By changing the setting below to TRUE you are indicating your agreement to the Minecraft EULA (https://aka.ms/MinecraftEULA).
# Set `eula=true` to sign. The vanilla constant task stops until this file is signed.
eula=false
";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Result of checking the root Minecraft EULA file.
enum EulaStatus {
    /// The file was already signed with `eula=true`.
    Signed,
    /// The file existed with `eula=false`.
    NotSigned,
    /// The file was just created with `eula=false`.
    Deployed,
}

struct EulaCheck {
    status: EulaStatus,
    path: PathBuf,
}

struct VanillaOptions {
    java: Option<String>,
    offline: bool,
    force: bool,
}

fn parse_eula(text: &str) -> Result<bool, String> {
    let mut value = None;
    for line in text.lines() {
        let stripped = line.trim().trim_start_matches('\u{feff}');
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        let Some((key, raw)) = stripped.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("eula") {
            continue;
        }
        let raw = raw.trim();
        if raw.eq_ignore_ascii_case("true") {
            value = Some(true);
        } else if raw.eq_ignore_ascii_case("false") {
            value = Some(false);
        } else {
            return Err(format!(
                "invalid eula value `{raw}`; expected `true` or `false`"
            ));
        }
    }
    value.ok_or_else(|| {
        "no `eula=` setting found; set `eula=true` to sign or delete the file to redeploy it"
            .to_owned()
    })
}

fn ensure_eula(root: &Path) -> Result<EulaCheck, String> {
    let path = root.join(EULA_FILE_NAME);
    match fs::read_to_string(&path) {
        Ok(text) => match parse_eula(&text) {
            Ok(true) => Ok(EulaCheck {
                status: EulaStatus::Signed,
                path,
            }),
            Ok(false) => Ok(EulaCheck {
                status: EulaStatus::NotSigned,
                path,
            }),
            Err(message) => Err(format!("{}: {message}", path.display())),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::write(&path, EULA_TEMPLATE)
                .map_err(|error| format!("cannot deploy {}: {error}", path.display()))?;
            Ok(EulaCheck {
                status: EulaStatus::Deployed,
                path,
            })
        }
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn parse_options(args: &[String]) -> Result<VanillaOptions, String> {
    let mut options = VanillaOptions {
        java: None,
        offline: false,
        force: false,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--java" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err("`--java` requires a path".to_owned());
                };
                options.java = Some(value.clone());
            }
            "--offline" => options.offline = true,
            "--force" => options.force = true,
            value => return Err(format!("unknown vanilla-consts option `{value}`")),
        }
        index += 1;
    }
    Ok(options)
}

/// Runs the EULA-gated vanilla constant generation task.
pub fn vanilla_consts_task(session: &mut Session, args: &[String]) -> i32 {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("error: {message}; run `bsc-dev vanilla-consts --help`");
            return 2;
        }
    };
    let eula = match ensure_eula(&session.root) {
        Ok(eula) => eula,
        Err(message) => {
            eprintln!("error: {message}");
            return 2;
        }
    };
    if eula.status != EulaStatus::Signed {
        if eula.status == EulaStatus::Deployed {
            eprintln!(
                "Minecraft EULA file deployed in the non-agreed state: {}",
                eula.path.display()
            );
        } else {
            eprintln!("Minecraft EULA is not signed: {}", eula.path.display());
        }
        eprintln!(
            "Review https://aka.ms/MinecraftEULA and set `eula=true` in that file, then rerun `cargo dev vanilla-consts`."
        );
        return 1;
    }

    let python = env::var_os("PYTHON").unwrap_or_else(|| OsString::from("python"));
    let script = session
        .root
        .join("dev")
        .join("vanilla")
        .join("gen_consts.py");
    let output = session
        .root
        .join("crates")
        .join("lang-frontend")
        .join("stdlib");
    let block_vocabulary = session
        .root
        .join("crates")
        .join("lang-frontend")
        .join("src")
        .join("vanilla_blocks.rs");
    let cache = session
        .root
        .join(".cache")
        .join("backslash")
        .join("vanilla");
    let config = session.root.join("dev").join("vanilla").join("config.json");
    let mut script_args = vec![
        script.to_string_lossy().into_owned(),
        "--root".to_owned(),
        session.root.to_string_lossy().into_owned(),
        "--output".to_owned(),
        output.to_string_lossy().into_owned(),
        "--block-vocabulary-output".to_owned(),
        block_vocabulary.to_string_lossy().into_owned(),
        "--block-vocabulary-version".to_owned(),
        BLOCK_VOCABULARY_VERSION.to_owned(),
        "--cache".to_owned(),
        cache.to_string_lossy().into_owned(),
        "--config".to_owned(),
        config.to_string_lossy().into_owned(),
    ];
    if let Some(java) = options.java {
        script_args.push("--java".to_owned());
        script_args.push(java);
    }
    if options.offline {
        script_args.push("--offline".to_owned());
    }
    if options.force {
        script_args.push("--force".to_owned());
    }
    let code = session.run("vanilla constants", &python, &script_args);
    if code == 0 {
        session.writes.push(output.display().to_string());
        session
            .writes
            .push(block_vocabulary.display().to_string());
    }
    code
}

#[cfg(test)]
mod tests {
    use super::{EulaStatus, ensure_eula, parse_eula};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "bsc-dev-vanilla-{name}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("creating a temporary root must succeed");
        root
    }

    use std::path::PathBuf;

    #[test]
    fn eula_deploy_stops_in_the_non_agreed_state() {
        let root = temp_root("deploy");
        let check = ensure_eula(&root).expect("deploying the EULA must succeed");
        assert_eq!(check.status, EulaStatus::Deployed);
        let text = fs::read_to_string(root.join("eula.txt")).expect("eula.txt must exist");
        assert!(text.contains("eula=false"));
        let second = ensure_eula(&root).expect("reading the deployed EULA must succeed");
        assert_eq!(second.status, EulaStatus::NotSigned);
        fs::remove_dir_all(root).expect("removing the temporary root must succeed");
    }

    #[test]
    fn eula_signing_requires_true() {
        let root = temp_root("signed");
        fs::write(root.join("eula.txt"), "# comment\neula=true\n").expect("writing must succeed");
        let check = ensure_eula(&root).expect("reading a signed EULA must succeed");
        assert_eq!(check.status, EulaStatus::Signed);
        assert_eq!(parse_eula("eula=TRUE\n"), Ok(true));
        assert_eq!(parse_eula("eula=false\n"), Ok(false));
        assert!(parse_eula("eula=yes\n").is_err());
        assert!(parse_eula("# only comments\n").is_err());
        fs::remove_dir_all(root).expect("removing the temporary root must succeed");
    }

    #[test]
    fn config_covers_every_selectable_version() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("vanilla")
            .join("config.json");
        let text = fs::read_to_string(&path).expect("config.json must be readable");
        for version in mc_profile::selectable_versions() {
            let needle = format!("\"{version}\":");
            assert!(
                text.contains(&needle),
                "{} is missing selectable backend version {version}",
                path.display()
            );
        }
    }
}
