//! Safe publication of an in-memory pack into an owned output directory.

use bsc_analyzer::Pack;
use serde_json::Value;
use std::fs;
use std::fs::OpenOptions;
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};

const MANIFEST_NAME: &str = ".bsc-pack.json";
const MANIFEST_SCHEMA: u32 = 1;

/// Atomically replaces an owned pack directory, or creates a new one.
///
/// A non-empty existing directory is accepted only when its manifest identifies
/// it as a bsc pack for the same namespace. The new file set is written in a
/// sibling staging directory first; the previous directory is kept as a backup
/// until the swap succeeds.
pub fn publish_pack(target: &Path, pack: &Pack) -> Result<PathBuf, String> {
    let namespace = &pack.namespace;
    if target.as_os_str().is_empty() {
        return Err("output directory must not be empty".to_owned());
    }
    let target = std::path::absolute(target).map_err(|error| {
        format!(
            "cannot resolve output directory `{}`: {error}",
            target.display()
        )
    })?;
    let parent = target
        .parent()
        .ok_or_else(|| format!("output directory `{}` has no parent", target.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "cannot create parent directory `{}`: {error}",
            parent.display()
        )
    })?;
    ensure_replaceable(&target, namespace)?;

    let staging = create_unique_dir(parent, "bsc-staging")?;
    if let Err(error) = write_staging(&staging, pack) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    let backup = if target.exists() {
        let backup = unique_path(parent, "bsc-backup");
        if let Err(error) = fs::rename(&target, &backup) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "cannot move existing output directory `{}` aside: {error}",
                target.display()
            ));
        }
        Some(backup)
    } else {
        None
    };
    if let Err(error) = fs::rename(&staging, &target) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, &target);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!(
            "cannot publish output directory `{}`: {error}",
            target.display()
        ));
    }
    if let Some(backup) = backup
        && let Err(error) = fs::remove_dir_all(&backup)
    {
        eprintln!(
            "warning: published new output but could not remove old backup `{}`: {error}",
            backup.display()
        );
    }
    Ok(target)
}

/// Atomically writes one textual IR file inside an output directory.
///
/// The directory is created when needed, and other files in it are preserved.
/// Only the named `.bslir` file is replaced. The target file uses a temporary
/// sibling plus a backup swap so a failed write leaves the previous IR intact.
pub fn publish_ir_file(target: &Path, file_name: &str, contents: &str) -> Result<PathBuf, String> {
    if target.as_os_str().is_empty() {
        return Err("output directory must not be empty".to_owned());
    }
    if !safe_file_name(file_name) {
        return Err(format!("generated IR file name `{file_name}` is not safe"));
    }
    let target = std::path::absolute(target).map_err(|error| {
        format!(
            "cannot resolve output directory `{}`: {error}",
            target.display()
        )
    })?;
    if target.exists() {
        if !target.is_dir() {
            return Err(format!(
                "output path `{}` exists and is not a directory",
                target.display()
            ));
        }
    } else {
        fs::create_dir_all(&target).map_err(|error| {
            format!(
                "cannot create output directory `{}`: {error}",
                target.display()
            )
        })?;
    }
    let destination = target.join(file_name);
    if destination.is_dir() {
        return Err(format!(
            "output file `{}` exists and is a directory",
            destination.display()
        ));
    }
    let staging = write_unique_file(&target, "bsc-ir", contents)?;
    let backup = if destination.exists() {
        let backup = unique_path(&target, "bsc-backup");
        if let Err(error) = fs::rename(&destination, &backup) {
            let _ = fs::remove_file(&staging);
            return Err(format!(
                "cannot move existing IR file `{}` aside: {error}",
                destination.display()
            ));
        }
        Some(backup)
    } else {
        None
    };
    if let Err(error) = fs::rename(&staging, &destination) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, &destination);
        }
        let _ = fs::remove_file(&staging);
        return Err(format!(
            "cannot publish IR file `{}`: {error}",
            destination.display()
        ));
    }
    if let Some(backup) = backup
        && let Err(error) = fs::remove_file(&backup)
    {
        eprintln!(
            "warning: published new IR but could not remove old backup `{}`: {error}",
            backup.display()
        );
    }
    Ok(destination)
}

fn ensure_replaceable(target: &Path, namespace: &str) -> Result<(), String> {
    if !target.exists() {
        return Ok(());
    }
    if !target.is_dir() {
        return Err(format!(
            "output path `{}` exists and is not a directory",
            target.display()
        ));
    }
    let mut entries = fs::read_dir(target).map_err(|error| {
        format!(
            "cannot inspect output directory `{}`: {error}",
            target.display()
        )
    })?;
    if entries.next().is_none() {
        return Ok(());
    }
    let manifest_path = target.join(MANIFEST_NAME);
    let bytes = fs::read(&manifest_path).map_err(|_| {
        format!(
            "refusing to overwrite non-empty output directory `{}`: it is not a pack owned by bsc",
            target.display()
        )
    })?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|_| {
        format!(
            "refusing to overwrite non-empty output directory `{}`: its ownership manifest is invalid",
            target.display()
        )
    })?;
    let owned = manifest.get("schema").and_then(Value::as_u64) == Some(u64::from(MANIFEST_SCHEMA))
        && manifest.get("generator").and_then(Value::as_str) == Some("bsc")
        && manifest.get("namespace").and_then(Value::as_str) == Some(namespace);
    if !owned {
        return Err(format!(
            "refusing to overwrite non-empty output directory `{}`: it is not a pack owned by bsc for namespace `{namespace}`",
            target.display()
        ));
    }
    Ok(())
}

fn write_staging(staging: &Path, pack: &Pack) -> Result<(), String> {
    let namespace = &pack.namespace;
    for artifact in &pack.files {
        if !safe_relative_path(&artifact.path) {
            return Err(format!(
                "generated artifact path `{}` is not safe",
                artifact.path
            ));
        }
        let destination = staging.join(&artifact.path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("cannot create `{}` in staging: {error}", parent.display())
            })?;
        }
        fs::write(&destination, artifact.contents.as_bytes()).map_err(|error| {
            format!(
                "cannot write `{}` in staging: {error}",
                destination.display()
            )
        })?;
    }
    let manifest = format!(
        "{{\"schema\":{MANIFEST_SCHEMA},\"generator\":\"bsc\",\"namespace\":\"{namespace}\",\"limits\":{{\"max_recursion_depth\":{},\"max_concurrent_tasks\":{},\"max_matrix_expansion\":{}}}}}\n",
        pack.limits.max_recursion_depth,
        pack.limits.max_concurrent_tasks,
        pack.limits.max_matrix_expansion
    );
    fs::write(staging.join(MANIFEST_NAME), manifest)
        .map_err(|error| format!("cannot write the pack ownership manifest: {error}"))?;
    Ok(())
}

fn safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !Path::new(path).is_absolute()
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn safe_file_name(file_name: &str) -> bool {
    let mut components = Path::new(file_name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn write_unique_file(parent: &Path, prefix: &str, contents: &str) -> Result<PathBuf, String> {
    for attempt in 0..1_000_u32 {
        let candidate = parent.join(format!(".{prefix}-{}-{attempt}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                if let Err(error) = file.write_all(contents.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(&candidate);
                    return Err(format!(
                        "cannot write staging IR file `{}`: {error}",
                        candidate.display()
                    ));
                }
                return Ok(candidate);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "cannot create staging IR file `{}`: {error}",
                    candidate.display()
                ));
            }
        }
    }
    Err("cannot allocate a unique staging IR file".to_owned())
}

fn create_unique_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    for attempt in 0..1_000_u32 {
        let candidate = parent.join(format!(".{prefix}-{}-{attempt}", std::process::id()));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "cannot create staging directory `{}`: {error}",
                    candidate.display()
                ));
            }
        }
    }
    Err("cannot allocate a unique staging directory".to_owned())
}

fn unique_path(parent: &Path, prefix: &str) -> PathBuf {
    let fallback = parent.join(format!(".{prefix}-{}-fallback", std::process::id()));
    for attempt in 0..1_000_u32 {
        let candidate = parent.join(format!(".{prefix}-{}-{attempt}", std::process::id()));
        if !candidate.exists() {
            return candidate;
        }
    }
    fallback
}
