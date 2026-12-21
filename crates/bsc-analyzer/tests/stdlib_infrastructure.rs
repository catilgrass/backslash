//! End-to-end tests for cross-namespace modules and embedded standard modules.

#![allow(clippy::needless_raw_string_hashes)]

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, compile_ir_files, compile_source_modules,
    compile_source_modules_to_ir, compile_source_modules_with_options,
};

fn source(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

fn has_file(pack: &Pack, path: &str) -> bool {
    artifact(pack, path).is_some()
}

#[test]
fn cross_namespace_calls_use_target_slots_and_public_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use lib.util;
fn main() {
    let seed = 5;
    let value = lib.util.compute(seed);
    lib.util.show(value);
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
use std.exe;
export compute;
export show;
export unused;
fn helper(value: Int) -> Int { return value + 1; }
fn compute(value: Int) -> Int { return helper(value); }
pub fn show(value: Int) { tellraw(@a, "value: " + value); }
fn unused() {}
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function lib:__bs/internal/__bs_m_lib.util.compute\n"),
        "{main}"
    );
    assert!(main.contains("function lib:show\n"), "{main}");
    assert!(
        main.contains(
            "scoreboard players operation #__bs_m_lib.util.compute.__local.0 bs.lib.vars = #main.__local.0 bs.app.vars"
        ),
        "{main}"
    );
    assert!(
        main.contains(
            "scoreboard players operation #__bs_m_lib.util.show.__local.0 bs.lib.vars = #main.__local.1 bs.app.vars"
        ),
        "{main}"
    );
    assert!(
        main.contains("= #__bs_m_lib.util.compute.__result bs.lib.vars"),
        "{main}"
    );

    assert!(has_file(pack, "data/lib/functions/show.mcfunction"));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.compute.mcfunction"
    ));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.helper.mcfunction"
    ));
    assert!(!has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.show.mcfunction"
    ));
    assert!(!has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.unused.mcfunction"
    ));
    let show = artifact(pack, "data/lib/functions/show.mcfunction")
        .expect("public module function should be emitted");
    assert!(show.contains("tellraw @a"), "{show}");

    let ir = compile_source_modules_to_ir(&root, std::slice::from_ref(&util));
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let rebuilt = compile_ir_files(&[SourceFile {
        path: "bundle.bslir".to_owned(),
        source: ir.ir.expect("cross-namespace IR bundle"),
    }]);
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, output.pack);
}

#[test]
#[allow(clippy::too_many_lines)]
fn link_time_pruning_keeps_roots_and_drops_unreachable_module_functions() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
use lib.other;
fn root_helper() { raw { say root helper; }; }
fn root_unused() { raw { say root unused; }; }
pub fn root_pub() { raw { say root pub; }; }
fn main() {
    root_used();
    lib_used();
}
hook tick {
    lib.other.hook_used();
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export root_used;
export unused_export;
fn root_used() { raw { say root used; }; }
fn unused_export() { raw { say unused export; }; }
fn private_unused() { raw { say private unused; }; }
pub fn module_pub() { raw { say module pub; }; }
"#,
    );
    let other = source(
        "other.bsl",
        r#"
namespace lib;
export lib_used;
export hook_used;
fn lib_used() { raw { say lib used; }; }
fn hook_used() { raw { say hook used; }; }
pub fn lib_pub() { raw { say lib pub; }; }
fn never_used() { raw { say lib never; }; }
"#,
    );

    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            &[util.clone(), other.clone()],
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);

        for path in [
            "data/app/functions/main.mcfunction",
            "data/app/functions/root_pub.mcfunction",
            "data/app/functions/module_pub.mcfunction",
            "data/app/functions/__bs/internal/root_helper.mcfunction",
            "data/app/functions/__bs/internal/root_unused.mcfunction",
            "data/app/functions/__bs/internal/__bs_m_app.util.root_used.mcfunction",
            "data/lib/functions/__bs/internal/__bs_m_lib.other.lib_used.mcfunction",
            "data/lib/functions/__bs/internal/__bs_m_lib.other.hook_used.mcfunction",
            "data/lib/functions/lib_pub.mcfunction",
        ] {
            assert!(
                has_file(pack, path),
                "optimize={optimize}: missing retained function {path}"
            );
        }
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.unused_export.mcfunction"
            ),
            "optimize={optimize}: exported but unreachable module function was emitted"
        );
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.private_unused.mcfunction"
            ),
            "optimize={optimize}: unreachable private module function was emitted"
        );
        assert!(
            !has_file(
                pack,
                "data/lib/functions/__bs/internal/__bs_m_lib.other.never_used.mcfunction"
            ),
            "optimize={optimize}: unreachable cross-namespace function was emitted"
        );
        assert!(
            pack.files.iter().any(|artifact| {
                artifact
                    .contents
                    .contains("function lib:__bs/internal/__bs_m_lib.other.hook_used\n")
            }),
            "optimize={optimize}: the hook must call its cross-namespace target"
        );
    }

    let ir = compile_source_modules_to_ir(&root, &[util, other]);
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let ir = ir.ir.expect("IR should be emitted");
    assert!(!ir.contains("unused_export"));
    assert!(!ir.contains("private_unused"));
    assert!(!ir.contains("never_used"));
}

#[test]
fn embedded_standard_sources_compile_translate_and_time_constants() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.exe;
use std.time;
fn main() {
    translate(0, 1, 2);
    set_global_score("ticks", TICK + SECOND);
}
"#,
    );
    for options in [
        CompileOptions::default(),
        CompileOptions {
            profile: ProfileId::V1_20_2,
            target_version: Some("1.20.2"),
            ..CompileOptions::default()
        },
    ] {
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
            "{:?}",
            pack.files
                .iter()
                .map(|artifact| artifact.path.as_str())
                .collect::<Vec<_>>()
        );
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/"))
        );
    }

    let qualified = source(
        "main.bsl",
        r#"
namespace app;
fn main() {
    std.exe.translate(0, 1, 2);
    let ticks = std.time.TICK;
}
"#,
    );
    let output = compile_source_modules(&qualified, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn no_std_disables_builtins_and_accepts_source_replacements() {
    let builtin = source(
        "main.bsl",
        "namespace app;\nfn main() { std.exe.translate(0, 1, 2); }\n",
    );
    let disabled = compile_source_modules_with_options(
        &builtin,
        &[],
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(disabled.pack.is_none());
    assert!(!disabled.diagnostics.is_empty());

    for text in [
        "namespace app;\nfn main() { let place = std.anchor.spawn(1, 64, 0); }\n",
        "namespace app;\nfn main() { await std.time.wait(10); }\n",
    ] {
        let special = source("main.bsl", text);
        let output = compile_source_modules_with_options(
            &special,
            &[],
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        );
        assert!(output.pack.is_none());
        assert!(!output.diagnostics.is_empty());
    }

    let root = source(
        "main.bsl",
        "namespace app;\nuse std.custom;\nfn main() { shift(0, 1, 2); }\n",
    );
    let replacement = source(
        "custom.bsl",
        r#"
namespace std;
export shift;
fn shift(x: const Int, y: const Int, z: const Int) {
    __bs_intrinsic_translate(x, y, z);
}
"#,
    );
    let replaced = compile_source_modules_with_options(
        &root,
        std::slice::from_ref(&replacement),
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        replaced.diagnostics.is_empty(),
        "{:?}",
        replaced.diagnostics
    );
    let pack = replaced.pack.as_ref().expect("pack should be emitted");
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );

    let bad = source(
        "main.bsl",
        "namespace app;\nfn main() { __bs_intrinsic_translate(0, 1, 2); }\n",
    );
    let rejected = compile_source_modules(&bad, &[]);
    assert!(rejected.pack.is_none());
    assert!(!rejected.diagnostics.is_empty());
}

#[test]
fn fully_qualified_wait_compiles_with_standard_time_constants() {
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { await std.time.wait(2 * std.time.TICK + std.time.SECOND); }\n",
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );
}

#[test]
fn no_std_wait_diagnostic_names_the_disabled_special_form() {
    let replacement = source(
        "time.bsl",
        "namespace std;\nexport TICK;\nconst TICK = 7;\n",
    );
    let unqualified = source(
        "main.bsl",
        "namespace app;\nuse std.time;\nfn main() { await wait(TICK); }\n",
    );
    let qualified = source(
        "main.bsl",
        "namespace app;\nfn main() { await std.time.wait(1); }\n",
    );
    let outputs = [
        compile_source_modules_with_options(
            &unqualified,
            std::slice::from_ref(&replacement),
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        ),
        compile_source_modules_with_options(
            &qualified,
            &[],
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        ),
    ];
    for output in outputs {
        assert!(output.pack.is_none());
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|item| {
                item.diagnostic.code == "BSL3006" && item.diagnostic.message.contains("wait")
            })
            .unwrap_or_else(|| panic!("missing wait diagnostic: {:?}", output.diagnostics));
        assert!(
            diagnostic
                .diagnostic
                .notes
                .iter()
                .any(|note| note.contains("--no-std") && note.contains("special form")),
            "{diagnostic:?}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn replacement_standard_runtime_functions_are_instanced_per_namespace() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.rt;
use lib.util;
fn main() {
    let seed = add(4);
    bump(seed);
    bump(2);
    lib.util.run();
}
"#,
    );
    let lib = source(
        "util.bsl",
        r#"
namespace lib;
use std.rt;
export run;
pub fn run() {
    let value = add(1);
    bump(value);
}
"#,
    );
    let standard = source(
        "rt.bsl",
        r#"
namespace std;
export add;
export bump;
export unused;
fn helper() { raw { say std helper; }; }
fn add(value: Int) -> Int { return value + 1; }
fn bump(value: Int) {
    let seen = entity_score("hits");
    if value > seen {
        execute { helper(); };
    };
}
fn unused() {}
"#,
    );
    let output = compile_source_modules_with_options(
        &root,
        &[lib, standard],
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("unused"))
    );

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function app:__bs/internal/__bs_std_app_rt.bump\n"),
        "{main}"
    );
    assert!(
        main.contains("function app:__bs/internal/__bs_std_app_rt.add\n"),
        "{main}"
    );
    let lib_run = artifact(pack, "data/lib/functions/run.mcfunction")
        .expect("public module function should be emitted");
    assert!(
        lib_run.contains("function lib:__bs/internal/__bs_std_lib_rt.bump\n"),
        "{lib_run}"
    );
    assert!(
        lib_run.contains("function lib:__bs/internal/__bs_std_lib_rt.add\n"),
        "{lib_run}"
    );

    for path in [
        "data/app/functions/__bs/internal/__bs_std_app_rt.add.mcfunction",
        "data/app/functions/__bs/internal/__bs_std_app_rt.bump.mcfunction",
        "data/app/functions/__bs/internal/__bs_std_app_rt.helper.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.add.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.bump.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.helper.mcfunction",
    ] {
        assert!(
            has_file(pack, path),
            "missing per-namespace standard instance {path}"
        );
    }
    assert!(
        pack.files.iter().any(|artifact| artifact
            .contents
            .contains("scoreboard objectives add bs.app.u.hits dummy")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        pack.files.iter().any(|artifact| artifact
            .contents
            .contains("scoreboard objectives add bs.lib.u.hits dummy")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn standard_runtime_functions_called_from_hooks_are_instanced() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse std.rt;\nfn main() {}\nhook tick { bump(5); }\n",
    );
    let standard = source(
        "rt.bsl",
        r"
namespace std;
export bump;
fn bump(value: Int) {
    if value > 0 {
        raw { say positive; };
    };
}
",
    );
    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            std::slice::from_ref(&standard),
            CompileOptions {
                no_std: true,
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/"))
        );
        assert!(has_file(
            pack,
            "data/app/functions/__bs/internal/__bs_std_app_rt.bump.mcfunction"
        ));
        assert!(
            pack.files.iter().any(|artifact| {
                artifact
                    .contents
                    .contains("function app:__bs/internal/__bs_std_app_rt.bump\n")
            }),
            "optimize={optimize}: the hook must call the instantiated std function"
        );
    }
}

#[test]
fn cross_namespace_template_calls_inline_and_keep_runtime_helpers() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let value = add(4, 2); }\n",
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
export add;
fn helper(value: Int) -> Int { return value + 1; }
fn add(value: Int, extra: const Int) -> Int {
    return helper(value) + extra;
}
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        has_file(
            pack,
            "data/lib/functions/__bs/internal/__bs_m_lib.util.helper.mcfunction"
        ),
        "a template expansion must keep its cross-namespace helper reachable"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("__bs_tpl_")),
        "template specializations must not be emitted"
    );
    assert!(
        pack.files.iter().any(|artifact| {
            artifact
                .contents
                .contains("function lib:__bs/internal/__bs_m_lib.util.helper\n")
        }),
        "the inlined template must call the lib helper"
    );
}

#[test]
fn cross_namespace_function_recursion_is_rejected() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use lib.util;
export root_fn;
fn root_fn() { lib.util.lib_fn(); }
fn main() { lib.util.lib_fn(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
use app.main;
export lib_fn;
fn lib_fn() { root_fn(); }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|item| item.diagnostic.code == "BSL3010"
                && item.diagnostic.message.contains("recursive function calls")),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn proc_content_does_not_retain_hidden_module_functions() {
    let root = source(
        "main.bsl",
        r"
namespace app;
fn main() {
    proc {
        function app:__bs/internal/__bs_m_app.util.hidden
    };
}
",
    );
    let util = source("util.bsl", "namespace app;\nfn hidden() {}\n");
    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            std::slice::from_ref(&util),
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(pack.files.iter().any(|artifact| {
            artifact
                .contents
                .contains("function app:__bs/internal/__bs_m_app.util.hidden")
        }));
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.hidden.mcfunction"
            ),
            "optimize={optimize}: proc text must not retain a hidden module function"
        );
    }
}

#[test]
fn unqualified_standard_names_require_use() {
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { translate(0, 1, 2); let ticks = TICK; }\n",
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.pack.is_none());
    assert!(!output.diagnostics.is_empty());
}

#[test]
fn modules_can_call_public_root_functions_and_share_public_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
export root_public;
pub fn root_public() { raw { say root public; }; }
pub fn show() { raw { say root show; }; }
fn main() {
    lib.util.call_root();
    lib.util.show();
}
"#,
    );
    let lib = source(
        "util.bsl",
        r#"
namespace lib;
use app.main;
export call_root;
export show;
fn call_root() { root_public(); }
pub fn show() { raw { say lib show; }; }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&lib));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(has_file(pack, "data/app/functions/root_public.mcfunction"));
    assert!(has_file(pack, "data/app/functions/show.mcfunction"));
    assert!(has_file(pack, "data/lib/functions/show.mcfunction"));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.call_root.mcfunction"
    ));

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function lib:__bs/internal/__bs_m_lib.util.call_root\n"),
        "{main}"
    );
    assert!(main.contains("function lib:show\n"), "{main}");
    assert!(
        pack.files
            .iter()
            .any(|artifact| { artifact.contents.contains("function app:root_public\n") }),
        "a module must call a public root function through its public id"
    );
}
