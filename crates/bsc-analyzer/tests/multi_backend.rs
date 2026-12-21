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
#elif BACKEND_1_20_5
    tellraw(@a, \"selected-five\");
#elif BACKEND_1_20_6
    tellraw(@a, \"selected-six\");
#elif BACKEND_1_21
    tellraw(@a, \"selected-release\");
#elif BACKEND_1_21_1
    tellraw(@a, \"selected-patch\");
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
fn preview_1202_compiles_with_pack_format_18() {
    const SOURCE: &str =
        "namespace preview1202;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    let baseline = compile_profile(SOURCE, ProfileId::V1_20_1);
    let preview = compile_profile(SOURCE, ProfileId::V1_20_2);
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
    assert_eq!(preview_pack.profile, ProfileId::V1_20_2);
    assert!(
        artifact_at(&preview_pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("preview manifest"))
            .contains("\"pack_format\": 18")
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

    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            profile: ProfileId::V1_20_2,
            ..CompileOptions::default()
        },
    )
    .ir
    .unwrap_or_else(|| unreachable!("IR output"));
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.2\"\n"), "{ir}");
}

#[test]
fn preview_1205_compiles_with_pack_format_41_and_exact_targets() {
    const SOURCE: &str =
        "namespace preview1205;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    let baseline = compile_profile(SOURCE, ProfileId::V1_20_1);
    let preview = compile_profile(SOURCE, ProfileId::V1_20_5);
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
    assert_eq!(preview_pack.profile, ProfileId::V1_20_5);
    assert!(
        artifact_at(&preview_pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("preview manifest"))
            .contains("\"pack_format\": 41")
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

    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    for version in ["1.20.5", "1.20.6"] {
        let ir = compile_files_to_ir_with_options(
            &files,
            CompileOptions {
                profile: ProfileId::V1_20_5,
                target_version: Some(version),
                ..CompileOptions::default()
            },
        )
        .ir
        .unwrap_or_else(|| unreachable!("IR output for {version}"));
        assert!(
            ir.starts_with(&format!("bslir 3\ntarget=\"{version}\"\n")),
            "{ir}"
        );
    }
}

#[test]
fn preview_121_compiles_with_pack_format_48_and_exact_targets() {
    const SOURCE: &str =
        "namespace preview121;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hi\");\n}\n";
    let preview = compile_profile(SOURCE, ProfileId::V1_21);
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    let pack = preview.pack.unwrap_or_else(|| unreachable!("preview pack"));
    assert_eq!(pack.profile, ProfileId::V1_21);
    assert!(
        artifact_at(&pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("preview manifest"))
            .contains("\"pack_format\": 48")
    );
    assert_eq!(pack.entry, "data/preview121/function/main.mcfunction");
    assert!(artifact_at(&pack, &pack.entry).is_some());
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("/functions/")
                || artifact.path.contains("tags/functions/")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );

    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    for version in ["1.21", "1.21.1"] {
        let ir = compile_files_to_ir_with_options(
            &files,
            CompileOptions {
                profile: ProfileId::V1_21,
                target_version: Some(version),
                ..CompileOptions::default()
            },
        )
        .ir
        .unwrap_or_else(|| unreachable!("IR output for {version}"));
        assert!(
            ir.starts_with(&format!("bslir 3\ntarget=\"{version}\"\n")),
            "{ir}"
        );
    }
}

#[test]
fn preview_hook_and_nbt_predicate_keep_the_generated_shapes() {
    const SOURCE: &str = r#"namespace previewhook;
use std.exe;
const PATTERN = { CustomName: '"diamond"' };
hook block.interact("minecraft:chest", player, _) {
    if block_nbt_matches(PATTERN) > 0 {
        tellraw(self, "matched");
    };
}
fn main() {}
"#;
    for (profile, advancement_dir, predicate_dir, pack_format) in [
        (ProfileId::V1_20_5, "advancements", "predicates", 41),
        (ProfileId::V1_21, "advancement", "predicate", 48),
    ] {
        let output = compile_profile(SOURCE, profile);
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.unwrap_or_else(|| unreachable!("hook pack"));
        assert!(
            artifact_at(&pack, "pack.mcmeta")
                .unwrap_or_else(|| unreachable!("hook manifest"))
                .contains(&format!("\"pack_format\": {pack_format}"))
        );
        let advancement_path = format!("data/previewhook/{advancement_dir}/__bs/hooks/0.json");
        assert_eq!(
            artifact_at(&pack, &advancement_path)
                .unwrap_or_else(|| unreachable!("hook advancement")),
            "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:item_used_on_block\",\"conditions\":{\"location\":[{\"condition\":\"minecraft:location_check\",\"predicate\":{\"block\":{\"blocks\":[\"minecraft:chest\"]}}}]}}},\"rewards\":{\"function\":\"previewhook:__bs/hooks/0\"}}\n"
        );
        let predicate_path = format!("data/previewhook/{predicate_dir}/__bs/predicate_0.json");
        assert_eq!(
            artifact_at(&pack, &predicate_path).unwrap_or_else(|| unreachable!("block predicate")),
            "{\"condition\":\"minecraft:location_check\",\"predicate\":{\"block\":{\"nbt\":\"{CustomName:'\\\"diamond\\\"'}\"}}}\n"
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
    let preview_1202 = compile_profile(source, ProfileId::V1_20_2);
    assert!(
        preview_1202.diagnostics.is_empty(),
        "{:?}",
        preview_1202.diagnostics
    );
    assert!(preview_1202.pack.is_some());
    let preview_1205 = compile_profile(source, ProfileId::V1_20_5);
    assert!(
        preview_1205.diagnostics.is_empty(),
        "{:?}",
        preview_1205.diagnostics
    );
    assert!(preview_1205.pack.is_some());
    let preview_121 = compile_profile(source, ProfileId::V1_21);
    assert!(
        preview_121.diagnostics.is_empty(),
        "{:?}",
        preview_121.diagnostics
    );
    assert!(preview_121.pack.is_some());
}

#[test]
fn textual_ir_input_requires_the_recorded_exact_target() {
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
    .unwrap_or_else(|| unreachable!("IR output"));
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.4\"\n"), "{ir}");

    let matching = compile_ir_files_with_options(
        &[SourceFile {
            path: "<memory>.bslir".to_owned(),
            source: ir.clone(),
        }],
        CompileOptions {
            profile: ProfileId::V1_20_3,
            target_version: Some("1.20.4"),
            ..CompileOptions::default()
        },
    );
    assert!(
        matching.diagnostics.is_empty(),
        "{:?}",
        matching.diagnostics
    );
    let pack = matching.pack.unwrap_or_else(|| unreachable!("IR pack"));
    assert_eq!(pack.profile, ProfileId::V1_20_3);
    assert!(
        artifact_at(&pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("IR manifest"))
            .contains("\"pack_format\": 26")
    );
    let main = artifact_at(&pack, "data/conditional/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("IR main function"));
    assert!(main.contains("selected-four"), "{main}");

    let target_offset = ir
        .find("target=")
        .unwrap_or_else(|| unreachable!("target field"));
    for (profile, selected) in [
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_1, "1.20.1"),
    ] {
        let output = compile_ir_files_with_options(
            &[SourceFile {
                path: "<memory>.bslir".to_owned(),
                source: ir.clone(),
            }],
            CompileOptions {
                profile,
                target_version: Some(selected),
                ..CompileOptions::default()
            },
        );
        assert!(output.pack.is_none());
        assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
        let diagnostic = &output.diagnostics[0].diagnostic;
        assert_eq!(diagnostic.code, "BSL2001");
        assert_eq!(diagnostic.phase, "ir");
        assert_eq!(diagnostic.span.start, target_offset);
        assert!(
            diagnostic.message.contains("1.20.4"),
            "{}",
            diagnostic.message
        );
        assert!(
            diagnostic.message.contains(selected),
            "{}",
            diagnostic.message
        );
        assert!(
            diagnostic
                .notes
                .iter()
                .any(|note| note.contains("--backend 1.20.4")),
            "{:?}",
            diagnostic.notes
        );
    }
}

#[test]
fn legacy_targetless_ir_is_accepted_for_another_target() {
    const SOURCE: &str =
        "namespace legacyir;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"legacy\");\n}\n";
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("IR output"));
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.1\"\n"), "{ir}");

    let mut lines = ir.lines();
    assert_eq!(lines.next(), Some("bslir 3"));
    assert_eq!(lines.next(), Some("target=\"1.20.1\""));
    assert_eq!(
        lines.next(),
        Some("limits max_recursion_depth=64 max_concurrent_tasks=64 max_matrix_expansion=4096")
    );
    let mut legacy = String::from("bslir 1\n");
    for line in lines {
        legacy.push_str(line);
        legacy.push('\n');
    }

    let output = compile_ir_files_with_options(
        &[SourceFile {
            path: "<memory>.bslir".to_owned(),
            source: legacy,
        }],
        CompileOptions {
            profile: ProfileId::V1_20_3,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .unwrap_or_else(|| unreachable!("legacy IR pack"));
    assert_eq!(pack.profile, ProfileId::V1_20_3);
    assert!(
        artifact_at(&pack, "pack.mcmeta")
            .unwrap_or_else(|| unreachable!("legacy IR manifest"))
            .contains("\"pack_format\": 26")
    );
}

#[test]
fn version_2_targeted_ir_remains_readable_without_limits() {
    const SOURCE: &str =
        "namespace v2ir;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"v2\");\n}\n";
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("IR output"));
    let v2 = ir
        .replacen("bslir 3\n", "bslir 2\n", 1)
        .lines()
        .filter(|line| !line.starts_with("limits "))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert!(v2.starts_with("bslir 2\ntarget=\"1.20.1\"\n"), "{v2}");
    let rebuilt = compile_ir_files_with_options(
        &[SourceFile {
            path: "<memory>.bslir".to_owned(),
            source: v2,
        }],
        CompileOptions::default(),
    );
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, direct.pack);
}

#[test]
fn recorded_ir_targets_are_checked_without_registry_lookup() {
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: "namespace recordedtarget;\nfn main() {}\n".to_owned(),
    }];
    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("IR output"));
    for recorded in ["1.21", "9.9"] {
        let source = ir.replacen("target=\"1.20.1\"", &format!("target=\"{recorded}\""), 1);
        let output = compile_ir_files_with_options(
            &[SourceFile {
                path: "<memory>.bslir".to_owned(),
                source,
            }],
            CompileOptions::default(),
        );
        assert!(output.pack.is_none());
        assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
        let diagnostic = &output.diagnostics[0].diagnostic;
        assert_eq!(diagnostic.code, "BSL2001");
        assert!(
            diagnostic.message.contains(recorded),
            "{}",
            diagnostic.message
        );
        assert!(
            diagnostic.message.contains("1.20.1"),
            "{}",
            diagnostic.message
        );
    }
}

#[test]
fn invalid_profile_target_pair_is_rejected_before_analysis() {
    let files = [SourceFile {
        path: "<memory>.bsl".to_owned(),
        source: "namespace invalidtarget;\nfn main() {}\n".to_owned(),
    }];
    let options = CompileOptions {
        profile: ProfileId::V1_20_1,
        target_version: Some("1.20.4"),
        ..CompileOptions::default()
    };
    let output = compile_files_with_options(&files, options);
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
    let diagnostic = &output.diagnostics[0].diagnostic;
    assert_eq!(diagnostic.code, "BSL9001");
    assert_eq!(diagnostic.phase, "internal");
    assert!(diagnostic.message.contains("1.20.4"));
    assert!(diagnostic.message.contains("V1_20_1"));
    let lowered = compile_files_to_ir_with_options(&files, options);
    assert!(lowered.ir.is_none());
    assert_eq!(lowered.diagnostics.len(), 1);
    assert_eq!(lowered.diagnostics[0].diagnostic.code, "BSL9001");
    let valid_ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("IR output"));
    let ir_output = compile_ir_files_with_options(
        &[SourceFile {
            path: "<memory>.bslir".to_owned(),
            source: valid_ir,
        }],
        options,
    );
    assert!(ir_output.pack.is_none());
    assert_eq!(ir_output.diagnostics.len(), 1);
    assert_eq!(ir_output.diagnostics[0].diagnostic.code, "BSL9001");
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
        (ProfileId::V1_20_5, "1.20.5", "selected-five"),
        (ProfileId::V1_20_5, "1.20.6", "selected-six"),
        (ProfileId::V1_21, "1.21", "selected-release"),
        (ProfileId::V1_21, "1.21.1", "selected-patch"),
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
        let main = artifact_at(&pack, &pack.entry)
            .unwrap_or_else(|| unreachable!("main function for {version}"));
        assert!(main.contains(selected), "{version}: {main}");
        for other in [
            "selected-one",
            "selected-three",
            "selected-four",
            "selected-five",
            "selected-six",
            "selected-release",
            "selected-patch",
        ] {
            if other != selected {
                assert!(!main.contains(other), "{version}: {main}");
            }
        }
    }

    let defaulted = compile_profile(CONDITIONAL_SOURCE, ProfileId::V1_20_3);
    let pack = defaulted
        .pack
        .unwrap_or_else(|| unreachable!("canonical profile pack"));
    let main =
        artifact_at(&pack, &pack.entry).unwrap_or_else(|| unreachable!("canonical main function"));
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
    assert!(ir.starts_with("bslir 3\ntarget=\"1.20.4\"\n"), "{ir}");
    assert!(ir.contains("selected-four"), "{ir}");
    assert!(!ir.contains("selected-three"), "{ir}");
    assert!(!ir.contains("selected-one"), "{ir}");
}
