//! Compile-session coverage for profile selection and current backend targets.

use bsc_analyzer::{
    CompileFilesOutput, CompileOptions, Pack, ProfileId, SourceFile, compile,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
};
use std::collections::BTreeSet;

const CONDITIONAL_SOURCE: &str = "namespace conditional;
use std.exe;
fn main() {
#if BACKEND_1_20_1
    tellraw(@a, \"selected-one\");
#elif BACKEND_1_20_3
    tellraw(@a, \"selected-three\");
#elif BACKEND_1_20_4
    tellraw(@a, \"selected-four\");
#endif
}
";

fn compile_profile(source: &str, profile: ProfileId) -> CompileFilesOutput {
    compile_files_with_options(
        &[SourceFile {
            path: "<memory>".to_owned(),
            source: source.to_owned(),
        }],
        CompileOptions {
            profile,
            ..CompileOptions::default()
        },
    )
}

fn compile_target(
    source: &str,
    profile: ProfileId,
    target_version: &'static str,
) -> CompileFilesOutput {
    compile_files_with_options(
        &[SourceFile {
            path: "<memory>".to_owned(),
            source: source.to_owned(),
        }],
        CompileOptions {
            profile,
            target_version: Some(target_version),
            ..CompileOptions::default()
        },
    )
}

fn artifact_at<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

#[test]
fn source_compilation_uses_the_selected_profile() {
    const SOURCE: &str =
        "namespace profilepack;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    let baseline = compile_profile(SOURCE, ProfileId::V1_20_1);
    let preview = compile_profile(SOURCE, ProfileId::V1_20_3);
    assert!(
        baseline.diagnostics.is_empty(),
        "{:?}",
        baseline.diagnostics
    );
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    let baseline_pack = baseline
        .pack
        .unwrap_or_else(|| unreachable!("baseline pack"));
    let preview_pack = preview.pack.unwrap_or_else(|| unreachable!("preview pack"));
    assert_eq!(baseline_pack.profile, ProfileId::V1_20_1);
    assert_eq!(preview_pack.profile, ProfileId::V1_20_3);
    assert!(
        artifact_at(&baseline_pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("baseline manifest"))
            .contains("\"pack_format\": 15")
    );
    assert!(
        artifact_at(&preview_pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("preview manifest"))
            .contains("\"pack_format\": 26")
    );

    let baseline_paths: BTreeSet<&str> = baseline_pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    let preview_paths: BTreeSet<&str> = preview_pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert_eq!(baseline_paths, preview_paths);
    for artifact in &baseline_pack.files {
        if artifact.path == "pack.mcmeta" {
            continue;
        }
        assert_eq!(
            artifact.contents,
            artifact_at(&preview_pack, &artifact.path)
                .unwrap_or_else(|| unreachable!("missing preview artifact {}", artifact.path))
        );
    }
}

#[test]
fn source_validation_uses_the_selected_profile_vocabulary() {
    let source = "namespace profileblocks;\nuse std.exe;\nfn main() {\n    fill_relative(0, 0, 0, 1, 1, 1, \"minecraft:heavy_core\");\n}\n";
    let baseline = compile_profile(source, ProfileId::V1_20_1);
    assert!(!baseline.diagnostics.is_empty());
    assert!(baseline.pack.is_none());
    let preview = compile_profile(source, ProfileId::V1_20_3);
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert!(preview.pack.is_some());
}

#[test]
fn textual_ir_uses_the_profile_selected_for_emission() {
    const SOURCE: &str =
        "namespace profileir;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            profile: ProfileId::V1_20_1,
            ..CompileOptions::default()
        },
    )
    .ir
    .unwrap_or_else(|| unreachable!("IR output"));
    let output = compile_ir_files_with_options(
        &[SourceFile {
            path: "<memory>.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions {
            profile: ProfileId::V1_20_3,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("IR pack"));
    assert_eq!(pack.profile, ProfileId::V1_20_3);
    assert!(
        artifact_at(&pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("IR manifest"))
            .contains("\"pack_format\": 26")
    );
}

#[test]
fn compile_convenience_keeps_the_default_profile() {
    let output = compile("namespace defaultprofile;\nfn main() {}\n");
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("default pack"));
    assert_eq!(pack.profile, ProfileId::V1_20_1);
}

#[test]
fn conditional_compilation_uses_the_exact_target_version() {
    for (profile, version, selected) in [
        (ProfileId::V1_20_1, "1.20.1", "selected-one"),
        (ProfileId::V1_20_3, "1.20.3", "selected-three"),
        (ProfileId::V1_20_3, "1.20.4", "selected-four"),
    ] {
        let output = compile_target(CONDITIONAL_SOURCE, profile, version);
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output
            .pack
            .unwrap_or_else(|| unreachable!("pack for {version}"));
        let main = artifact_at(&pack, "data/conditional/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("main function for {version}"));
        assert!(main.contains(selected), "{version}: {main}");
        for other in ["selected-one", "selected-three", "selected-four"] {
            if other != selected {
                assert!(!main.contains(other), "{version}: {main}");
            }
        }
    }

    let defaulted = compile_profile(CONDITIONAL_SOURCE, ProfileId::V1_20_3);
    let pack = defaulted
        .pack
        .unwrap_or_else(|| unreachable!("canonical profile pack"));
    let main = artifact_at(&pack, "data/conditional/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("canonical main function"));
    assert!(main.contains("selected-three"), "{main}");
    assert!(!main.contains("selected-four"), "{main}");
}

#[test]
fn textual_ir_resolves_conditionals_for_the_selected_target() {
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: CONDITIONAL_SOURCE.to_owned(),
    }];
    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            profile: ProfileId::V1_20_3,
            target_version: Some("1.20.4"),
            ..CompileOptions::default()
        },
    )
    .ir
    .unwrap_or_else(|| unreachable!("conditional IR output"));
    assert!(ir.contains("selected-four"), "{ir}");
    assert!(!ir.contains("selected-three"), "{ir}");
    assert!(!ir.contains("selected-one"), "{ir}");
}
