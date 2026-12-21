//! Build script that discovers embedded standard-library modules.
//!
//! Every `.bsl` file under `stdlib/` becomes an embedded standard module named
//! `std.<file stem>`. Generated vanilla constant modules are written into that
//! directory by the repository task, so the Rust source list does not need to
//! be edited when they appear or disappear.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR")
            .unwrap_or_else(|| panic!("CARGO_MANIFEST_DIR is not set for lang-frontend")),
    );
    let stdlib = manifest_dir.join("stdlib");
    println!("cargo:rerun-if-changed={}", stdlib.display());

    let entries = fs::read_dir(&stdlib)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", stdlib.display()));
    let mut modules: Vec<(String, PathBuf)> = Vec::new();
    let mut canonical_bool: Option<PathBuf> = None;
    for entry in entries {
        let entry =
            entry.unwrap_or_else(|error| panic!("cannot read {}: {error}", stdlib.display()));
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("bsl") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if stem == "bool" {
            canonical_bool = Some(path);
            continue;
        }
        modules.push((stem.to_owned(), path));
    }
    modules.sort();

    let mut generated = String::from("&[\n");
    for (stem, path) in &modules {
        let relative = path
            .strip_prefix(&manifest_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        writeln!(
            generated,
            "    (\"std.{stem}\", include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{relative}\"))),"
        )
        .expect("writing to String cannot fail");
    }
    generated.push_str("]\n");
    assert!(
        canonical_bool.is_some(),
        "stdlib/bool.bsl must contain the canonical Bool declaration"
    );

    let out_dir = PathBuf::from(
        env::var_os("OUT_DIR").unwrap_or_else(|| panic!("OUT_DIR is not set for lang-frontend")),
    );
    let output = out_dir.join("embedded_standard_sources.rs");
    fs::write(&output, generated)
        .unwrap_or_else(|error| panic!("cannot write {}: {error}", output.display()));
}
