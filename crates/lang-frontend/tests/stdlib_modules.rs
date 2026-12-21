//! Embedded standard-library module resolution tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::{
    ModuleResolution, ModuleSource, resolve_modules, resolve_modules_with_std,
};
use lang_frontend::{Severity, analyze_linked, codes};

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn module_ids(resolution: &ModuleResolution) -> Vec<String> {
    resolution
        .modules
        .iter()
        .map(|module| module.id.to_string())
        .collect()
}

fn has_code(resolution: &ModuleResolution, code: &str) -> bool {
    resolution
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.diagnostic.code == code)
}

#[test]
fn auto_links_standard_modules_and_selects_target_variants() {
    let root = source(
        "main.bsl",
        r"
namespace app;
use std.exe;
use std.time;
fn main() {
    translate(0, 1, 2);
    let ticks = TICK + SECOND;
}
",
    );
    let first = resolve_modules("1.20.1", &root, &[]);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let first_ids = module_ids(&first);
    assert!(first_ids.contains(&"std.exe".to_owned()), "{first_ids:?}");
    assert!(first_ids.contains(&"std.time".to_owned()), "{first_ids:?}");
    assert!(
        first_ids.contains(&"std.compat1201".to_owned()),
        "{first_ids:?}"
    );
    assert!(
        !first_ids.contains(&"std.compat_preview".to_owned()),
        "{first_ids:?}"
    );

    let preview = resolve_modules("1.20.2", &root, &[]);
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    let preview_ids = module_ids(&preview);
    assert!(
        preview_ids.contains(&"std.compat_preview".to_owned()),
        "{preview_ids:?}"
    );
    assert!(
        !preview_ids.contains(&"std.compat1201".to_owned()),
        "{preview_ids:?}"
    );

    let qualified = source(
        "main.bsl",
        r"
namespace app;
fn main() {
    std.exe.translate(0, 1, 2);
    let ticks = std.time.SECOND;
}
",
    );
    let loaded = resolve_modules("1.20.1", &qualified, &[]);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    let loaded_ids = module_ids(&loaded);
    assert!(loaded_ids.contains(&"std.exe".to_owned()), "{loaded_ids:?}");
    assert!(
        loaded_ids.contains(&"std.time".to_owned()),
        "{loaded_ids:?}"
    );
    assert!(
        loaded_ids.contains(&"std.compat1201".to_owned()),
        "{loaded_ids:?}"
    );
}

#[test]
fn no_std_disables_embedded_modules_and_accepts_explicit_replacements() {
    let root = source("main.bsl", "namespace app;\nuse std.time;\nfn main() {}\n");
    let embedded = resolve_modules("1.20.1", &root, &[]);
    assert!(
        embedded.diagnostics.is_empty(),
        "{:?}",
        embedded.diagnostics
    );
    assert!(module_ids(&embedded).contains(&"std.time".to_owned()));

    let disabled = resolve_modules_with_std("1.20.1", &root, &[], false);
    assert!(
        has_code(&disabled, codes::UNKNOWN_IMPORT),
        "{:?}",
        disabled.diagnostics
    );
    assert!(!module_ids(&disabled).contains(&"std.time".to_owned()));

    let replacement = source(
        "time.bsl",
        "namespace std;\nexport TICK;\nconst TICK = 7;\n",
    );
    let replaced =
        resolve_modules_with_std("1.20.1", &root, std::slice::from_ref(&replacement), false);
    assert!(
        replaced.diagnostics.is_empty(),
        "{:?}",
        replaced.diagnostics
    );
    let ids = module_ids(&replaced);
    assert_eq!(ids, vec!["app.main".to_owned(), "std.time".to_owned()]);
    assert!(replaced.modules[0].imported_names.contains_key("TICK"));

    let mixed = resolve_modules("1.20.1", &root, std::slice::from_ref(&replacement));
    assert!(
        has_code(&mixed, codes::INVALID_NAMESPACE),
        "{:?}",
        mixed.diagnostics
    );

    let disabled_qualified = source(
        "main.bsl",
        "namespace app;\nfn main() { let ticks = std.time.SECOND; }\n",
    );
    let skipped = resolve_modules_with_std("1.20.1", &disabled_qualified, &[], false);
    let skipped_ids = module_ids(&skipped);
    assert_eq!(skipped_ids, vec!["app.main".to_owned()]);
    let loaded = resolve_modules("1.20.1", &disabled_qualified, &[]);
    assert!(module_ids(&loaded).contains(&"std.time".to_owned()));
}

#[test]
fn std_namespace_is_reserved_for_embedded_modules() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let reserved_root = source("main.bsl", "namespace std;\nfn main() {}\n");
    let reserved = resolve_modules("1.20.1", &reserved_root, &[]);
    assert!(
        has_code(&reserved, codes::INVALID_NAMESPACE),
        "{:?}",
        reserved.diagnostics
    );

    let replacement = source(
        "time.bsl",
        "namespace std;\nexport TICK;\nconst TICK = 7;\n",
    );
    let mixed = resolve_modules("1.20.1", &root, &[replacement]);
    assert!(
        has_code(&mixed, codes::INVALID_NAMESPACE),
        "{:?}",
        mixed.diagnostics
    );
}

#[test]
fn replacement_standard_modules_forbid_pub_functions() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let invalid = source("bad.bsl", "namespace std;\npub fn helper() {}\n");
    let resolution = resolve_modules_with_std("1.20.1", &root, &[invalid], false);
    assert!(
        resolution
            .diagnostics
            .iter()
            .any(
                |diagnostic| diagnostic.diagnostic.code == codes::UNSUPPORTED
                    && diagnostic
                        .diagnostic
                        .message
                        .contains("standard modules cannot declare `pub` functions")
            ),
        "{:?}",
        resolution.diagnostics
    );
}

#[test]
fn linked_standard_templates_can_use_private_intrinsics() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse std.exe;\nfn main() { translate(0, 1, 2); }\n",
    );
    let linked = link_modules("1.20.1", &root, &[]);
    assert!(
        linked
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.diagnostic.severity != Severity::Error),
        "{:?}",
        linked.diagnostics
    );
    let program = linked.linked.as_ref().expect("linking should succeed");
    let analyzed = analyze_linked(&program.program, program.declaration_imports.clone());
    assert!(
        analyzed.diagnostics.is_empty(),
        "{:?}",
        analyzed.diagnostics
    );
    assert!(analyzed.analyzed.is_some());
}

#[test]
fn unqualified_standard_names_do_not_trigger_auto_loading() {
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { translate(0, 1, 2); let ticks = TICK; }\n",
    );
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    assert_eq!(module_ids(&resolution), vec!["app.main".to_owned()]);
}

#[test]
fn fully_qualified_wait_auto_links_time_module() {
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { await std.time.wait(1); }\n",
    );
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    assert!(module_ids(&resolution).contains(&"std.time".to_owned()));
}

#[test]
fn std_exe_exports_command_wrappers() {
    let root = source("main.bsl", "namespace app;\nuse std.exe;\nfn main() {}\n");
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    let module = resolution
        .modules
        .iter()
        .find(|module| module.id.to_string() == "std.exe")
        .unwrap_or_else(|| panic!("std.exe must be loaded"));
    for name in [
        "translate",
        "fill_relative",
        "play_sound",
        "set_location_score",
        "set_entity_score",
        "set_global_score",
    ] {
        assert!(
            module.exports.contains(name),
            "std.exe should export `{name}`: {:?}",
            module.exports
        );
    }
}

#[test]
fn standard_exports_conflict_with_local_declarations() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse std.exe;\nfn fill_relative() {}\nfn main() {}\n",
    );
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        has_code(&resolution, codes::IMPORT_CONFLICT),
        "{:?}",
        resolution.diagnostics
    );
}
