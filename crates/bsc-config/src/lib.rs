#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! Loader for the shared `backslash.json` configuration file.

use serde::Deserialize;
use std::fs;
use std::path::Path;

/// Build configuration read from `backslash.json`.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BackslashConfig {
    /// Explicit source path, or `None` to let the build caller discover one.
    pub source: Option<String>,
    /// Additional module source paths supplied by the configuration.
    #[serde(default, alias = "include")]
    pub includes: Vec<String>,
    /// Explicit output path for generated files.
    #[serde(default, alias = "out")]
    pub output: Option<String>,
    /// Save directory or `level.dat` path for pack installation.
    pub level: Option<String>,
    /// Backend version string, or `None` for the client default.
    pub backend: Option<String>,
    /// Positive maximum active call-frame depth, or `None` for the default.
    pub max_recursion_depth: Option<u32>,
    /// Positive maximum concurrent active spawned tasks, or `None` for the
    /// default.
    pub max_concurrent_tasks: Option<u32>,
    /// Positive maximum number of results produced by one `execute` matrix,
    /// or `None` for the default.
    pub max_matrix_expansion: Option<u32>,
}

/// Reads the optional `backslash.json` in `current_dir`.
///
/// A missing file returns [`BackslashConfig::default`].
///
/// # Errors
///
/// Returns a human-readable message when the file exists but cannot be read,
/// is not valid UTF-8, or does not match the configuration schema.
pub fn load(current_dir: &Path) -> Result<BackslashConfig, String> {
    let path = current_dir.join("backslash.json");
    if !path.exists() {
        return Ok(BackslashConfig::default());
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("`{}` is not valid UTF-8: {error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("cannot parse `{}`: {error}", path.display()))?;
    for field in [
        "max_recursion_depth",
        "max_concurrent_tasks",
        "max_matrix_expansion",
    ] {
        if let Some(limit) = value.get(field) {
            let valid = limit
                .as_u64()
                .is_some_and(|limit| limit > 0 && u32::try_from(limit).is_ok());
            if !valid {
                return Err(format!(
                    "`{}` field `{field}` must be a positive integer",
                    path.display()
                ));
            }
        }
    }
    let config: BackslashConfig = serde_json::from_value(value)
        .map_err(|error| format!("cannot parse `{}`: {error}", path.display()))?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::{BackslashConfig, load};
    use std::fs;
    use std::path::PathBuf;

    fn temporary_directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("bsc-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn missing_file_uses_defaults() {
        let directory = temporary_directory("missing");
        assert_eq!(load(&directory).unwrap(), BackslashConfig::default());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn aliases_and_known_fields_load() {
        let directory = temporary_directory("fields");
        fs::write(
            directory.join("backslash.json"),
            r#"{
                "source": "src/main.bsl",
                "include": ["src/helpers.bsl"],
                "out": "dist",
                "level": "worlds/demo",
                "backend": "1.20.4",
                "max_recursion_depth": 12,
                "max_concurrent_tasks": 16,
                "max_matrix_expansion": 2048
            }"#,
        )
        .unwrap();
        let config = load(&directory).unwrap();
        assert_eq!(config.source.as_deref(), Some("src/main.bsl"));
        assert_eq!(config.includes, vec!["src/helpers.bsl"]);
        assert_eq!(config.output.as_deref(), Some("dist"));
        assert_eq!(config.level.as_deref(), Some("worlds/demo"));
        assert_eq!(config.backend.as_deref(), Some("1.20.4"));
        assert_eq!(config.max_recursion_depth, Some(12));
        assert_eq!(config.max_concurrent_tasks, Some(16));
        assert_eq!(config.max_matrix_expansion, Some(2048));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn non_positive_recursion_depth_is_rejected() {
        let directory = temporary_directory("depth");
        let path = directory.join("backslash.json");
        fs::write(&path, r#"{"max_recursion_depth": 0}"#).unwrap();
        assert!(
            load(&directory)
                .unwrap_err()
                .contains("`max_recursion_depth` must be a positive integer")
        );
        for depth in ["-1", "null", r#""12""#, "1.5", "true"] {
            fs::write(&path, format!(r#"{{"max_recursion_depth": {depth}}}"#)).unwrap();
            assert!(
                load(&directory)
                    .unwrap_err()
                    .contains("`max_recursion_depth` must be a positive integer"),
                "{depth}"
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn non_positive_concurrent_tasks_is_rejected() {
        let directory = temporary_directory("tasks");
        let path = directory.join("backslash.json");
        for limit in ["0", "-1", "null", r#""12""#, "1.5", "true", "4294967296"] {
            fs::write(&path, format!(r#"{{"max_concurrent_tasks": {limit}}}"#)).unwrap();
            assert!(
                load(&directory)
                    .unwrap_err()
                    .contains("`max_concurrent_tasks` must be a positive integer"),
                "{limit}"
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn non_positive_matrix_expansion_is_rejected() {
        let directory = temporary_directory("matrix");
        let path = directory.join("backslash.json");
        for limit in ["0", "-1", "null", r#""12""#, "1.5", "true", "4294967296"] {
            fs::write(&path, format!(r#"{{"max_matrix_expansion": {limit}}}"#)).unwrap();
            assert!(
                load(&directory)
                    .unwrap_err()
                    .contains("`max_matrix_expansion` must be a positive integer"),
                "{limit}"
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unknown_fields_and_malformed_json_are_errors() {
        let directory = temporary_directory("errors");
        let path = directory.join("backslash.json");
        fs::write(&path, r#"{"unknown": 1}"#).unwrap();
        assert!(load(&directory).unwrap_err().contains("cannot parse"));
        fs::write(&path, "{").unwrap();
        assert!(load(&directory).unwrap_err().contains("cannot parse"));
        fs::remove_dir_all(directory).unwrap();
    }
}
