//! Analyzer, IR, and backend coverage for unit enums and `as` casts.

use bsc_analyzer::{
    CompileOptions, ProfileId, SourceFile, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options,
};

const SOURCE: &str = "\
namespace enumpack;
use std.exe;
const BLUE = Color::Blue;
enum Color { Red, Green = 5, Blue }
fn identity(value: Int) -> Int {
    return value;
}
fn main() {
    let color = BLUE;
    let tuned = identity(5) as Color;
    let numeric = color as Int;
    let flag = tuned == Color::Green && numeric == 6;
    if flag { tellraw(@a, \"enum\"); };
}
";

fn source_file() -> SourceFile {
    SourceFile {
        path: "main.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }
}

#[test]
fn enum_values_compile_across_selectable_targets() {
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        let output = compile_files_with_options(
            &[source_file()],
            CompileOptions {
                profile,
                target_version: Some(version),
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        assert!(output.pack.is_some(), "{version}: missing pack");
    }
}

#[test]
fn enum_cast_and_enum_values_roundtrip_through_textual_ir_and_optimization() {
    let files = [source_file()];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/enumpack/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(main.contents.contains("matches 5"), "{}", main.contents);
    assert!(main.contents.contains("matches 6"), "{}", main.contents);
    assert!(
        main.contents
            .contains("function enumpack:__bs/fail/enum_cast"),
        "{}",
        main.contents
    );
    let fail = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/enumpack/functions/__bs/fail/enum_cast.mcfunction")
        .unwrap_or_else(|| unreachable!("missing enum cast failure helper"));
    assert!(
        fail.contents
            .contains("say [bsc] runtime failure: enum-cast"),
        "{}",
        fail.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("enum_cast("), "{ir}");
    let rebuilt = compile_ir_files_with_options(
        &[SourceFile {
            path: "main.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions::default(),
    );
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, Some(pack));

    let optimized = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    assert!(optimized.pack.is_some());
}
