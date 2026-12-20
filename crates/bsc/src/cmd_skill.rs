//! The `bsc skill` commands: install and remove the user or project skill.

use mingling::{
    Grouped,
    consts::UNMATCHED,
    macros::{chain, command, dispatcher, help, metadata, renderer},
    metadata::Description,
    picker::{EntryPicker, PickerArg, value::Flag},
    prelude::RenderResult,
    res::{ResCurrentDir, ResHomeDir},
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Next;
use crate::report::RunReport;
use crate::runner::usage_error;
use crate::usage;

/// The root skill source embedded in the CLI.
const EMBEDDED_SKILL: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../SKILL.md"));

/// Flag that selects the project-local skill directory instead of the user-level one.
const ARG_PROJECT: PickerArg<'static, Flag> = PickerArg::new(&["project"], None, false);

dispatcher!("skill", EntrySkill);

/// Describes the `skill` namespace for generated command metadata.
#[metadata(EntrySkill)]
pub fn desc_skill() -> Description {
    Description::from("Install or remove the bsc skill for the current user or a project")
}

/// Renders `bsc skill --help`.
#[help]
pub fn help_skill(_prev: EntrySkill) -> RenderResult {
    skill_help()
}

/// Renders the skill namespace help.
#[derive(Grouped)]
pub struct ResultSkillHelp;

/// Renders help for `bsc skill` when no subcommand is given.
#[chain]
pub fn handle_skill(_: EntrySkill) -> Next {
    ResultSkillHelp.into()
}

/// Renders the skill namespace help result.
#[renderer]
pub fn render_skill_help(_: ResultSkillHelp) -> RenderResult {
    skill_help()
}

fn skill_help() -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc", include_str!("../usage/skill.help"))
    )
    .into()
}

/// Describes `bsc skill install` for generated command metadata.
#[metadata(EntrySkillInstall)]
pub fn desc_skill_install() -> Description {
    Description::from("Install the bsc skill for the current user")
}

/// Renders `bsc skill install --help`.
#[help]
pub fn help_skill_install(_prev: EntrySkillInstall) -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc skill", include_str!("../usage/skill-install.help"))
    )
    .into()
}

/// Raw arguments after `bsc skill install`.
#[command(node = "skill.install", entry = EntrySkillInstall)]
pub fn skill_install(args: EntrySkillInstall, cwd: &ResCurrentDir, home: &ResHomeDir) -> Next {
    let picked = args
        .pick_or_default(ARG_PROJECT)
        .pick(&UNMATCHED)
        .to_result();
    let (project, unmatched) = match picked {
        Ok(picked) => picked,
        Err(next) => return next,
    };
    if !unmatched.is_empty() {
        let unexpected = unmatched
            .iter()
            .map(|argument| argument.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return usage_error(
            "skill install",
            &format!("unexpected argument(s): {unexpected}"),
        )
        .into();
    }
    let root: &Path = if project.bool() {
        cwd.as_ref()
    } else {
        home.as_ref()
    };
    match install_into(root) {
        Ok(path) => RunReport {
            exit_code: 0,
            stdout: vec![format!("Installed the bsc skill at {}", path.display())],
            stderr: Vec::new(),
        }
        .into(),
        Err(error) => {
            RunReport::host_error(format!("cannot install the bsc skill: {error}")).into()
        }
    }
}

/// Describes `bsc skill uninstall` for generated command metadata.
#[metadata(EntrySkillUninstall)]
pub fn desc_skill_uninstall() -> Description {
    Description::from("Remove the bsc skill for the current user")
}

/// Renders `bsc skill uninstall --help`.
#[help]
pub fn help_skill_uninstall(_prev: EntrySkillUninstall) -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc skill", include_str!("../usage/skill-uninstall.help"))
    )
    .into()
}

/// Raw arguments after `bsc skill uninstall`.
#[command(node = "skill.uninstall", entry = EntrySkillUninstall)]
pub fn skill_uninstall(args: EntrySkillUninstall, cwd: &ResCurrentDir, home: &ResHomeDir) -> Next {
    let picked = args
        .pick_or_default(ARG_PROJECT)
        .pick(&UNMATCHED)
        .to_result();
    let (project, unmatched) = match picked {
        Ok(picked) => picked,
        Err(next) => return next,
    };
    if !unmatched.is_empty() {
        let unexpected = unmatched
            .iter()
            .map(|argument| argument.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return usage_error(
            "skill uninstall",
            &format!("unexpected argument(s): {unexpected}"),
        )
        .into();
    }
    let root: &Path = if project.bool() {
        cwd.as_ref()
    } else {
        home.as_ref()
    };
    match uninstall_from(root) {
        Ok(Some(path)) => RunReport {
            exit_code: 0,
            stdout: vec![format!("Removed the bsc skill from {}", path.display())],
            stderr: Vec::new(),
        }
        .into(),
        Ok(None) => RunReport {
            exit_code: 0,
            stdout: vec![format!(
                "No bsc skill is installed at {}",
                skill_directory(root).display()
            )],
            stderr: Vec::new(),
        }
        .into(),
        Err(error) => RunReport::host_error(format!("cannot remove the bsc skill: {error}")).into(),
    }
}

fn skill_directory(root: &Path) -> PathBuf {
    root.join(".agents").join("skills").join("bsc")
}

fn install_into(root: &Path) -> io::Result<PathBuf> {
    let directory = skill_directory(root);
    remove_if_present(&directory)?;
    fs::create_dir_all(&directory)?;
    let path = directory.join("SKILL.md");
    fs::write(&path, EMBEDDED_SKILL)?;
    Ok(path)
}

fn uninstall_from(root: &Path) -> io::Result<Option<PathBuf>> {
    let directory = skill_directory(root);
    if remove_if_present(&directory)? {
        Ok(Some(directory))
    } else {
        Ok(None)
    }
}

fn remove_if_present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::{EMBEDDED_SKILL, install_into, uninstall_from};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "bsc-skill-test-{}-{name}-{nonce}",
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

    #[test]
    fn install_writes_the_embedded_skill() {
        let temp = TempDir::new("install");
        let path = install_into(temp.path())
            .unwrap_or_else(|error| panic!("cannot install skill: {error}"));
        let installed = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read installed skill: {error}"));
        assert_eq!(installed, EMBEDDED_SKILL);
    }

    #[test]
    fn the_embedded_skill_avoids_repository_internals() {
        for marker in [
            "mingling",
            "crates/",
            ".agents/",
            "AGENTS.md",
            "run.ps1",
            "run.sh",
            "bsc-lsp",
            "dev/changelog",
        ] {
            assert!(
                !EMBEDDED_SKILL.contains(marker),
                "public bsc skill contains repository-only text `{marker}`"
            );
        }
    }

    #[test]
    fn uninstall_removes_only_the_bsc_skill() {
        let temp = TempDir::new("uninstall");
        install_into(temp.path()).unwrap_or_else(|error| panic!("cannot install skill: {error}"));
        let other = temp.path().join(".agents/skills/changelog-entry/SKILL.md");
        fs::create_dir_all(other.parent().unwrap_or_else(|| unreachable!()))
            .unwrap_or_else(|error| panic!("cannot create other skill directory: {error}"));
        fs::write(&other, "other skill")
            .unwrap_or_else(|error| panic!("cannot write other skill: {error}"));

        assert!(
            uninstall_from(temp.path())
                .unwrap_or_else(|error| panic!("cannot uninstall skill: {error}"))
                .is_some()
        );
        assert!(!temp.path().join(".agents/skills/bsc").exists());
        assert!(other.is_file());
        assert!(
            uninstall_from(temp.path())
                .unwrap_or_else(|error| panic!("cannot uninstall skill again: {error}"))
                .is_none()
        );
    }
}
