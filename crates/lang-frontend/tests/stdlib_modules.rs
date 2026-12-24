//! Embedded standard-library module resolution tests.

use lang_frontend::link::{link_modules, link_modules_with_std};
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
fn replacement_standard_modules_cannot_redeclare_builtin_types() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let conflicting = source(
        "position.bsl",
        "namespace std;\nexport Vector3;\nexport position;\nenum Bool { False = 0, True = 1 }\nconst position = 0;\n",
    );
    let resolution = resolve_modules_with_std("1.20.1", &root, &[conflicting], false);
    assert!(
        resolution.diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == codes::INVALID_ARGUMENT
                && diagnostic
                    .diagnostic
                    .message
                    .contains("built-in type `Bool`")
        }),
        "{:?}",
        resolution.diagnostics
    );

    let no_std_bool = source(
        "main.bsl",
        "namespace app;\nfn main() { let flag: Bool = Bool::True; if flag && false || true { }; let value = flag as Int; }\n",
    );
    let linked = link_modules_with_std("1.20.1", &no_std_bool, &[], false);
    assert!(
        linked
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.diagnostic.severity != Severity::Error),
        "{:?}",
        linked.diagnostics
    );
    let program = linked.linked.expect("linking should succeed");
    let analyzed = analyze_linked(&program.program, program.declaration_imports.clone());
    assert!(
        analyzed.diagnostics.is_empty(),
        "{:?}",
        analyzed.diagnostics
    );
}

#[test]
fn position_module_exports_vector3_and_runtime_position() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.position;
fn main() {
    let here = position();
    let copy: Vector3 = here;
    let sum = copy.x + copy.y + copy.z;
    let west = position_int("x");
}
"#,
    );
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    assert!(module_ids(&resolution).contains(&"std.position".to_owned()));
    let module = resolution
        .modules
        .iter()
        .find(|module| module.id.to_string() == "std.position")
        .unwrap_or_else(|| panic!("std.position must be loaded"));
    assert!(module.exports.contains("position"));
    assert!(module.type_exports.contains("Vector3"));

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

    let qualified = source(
        "main.bsl",
        "namespace app;\nfn main() { let here: std.position.Vector3 = std.position.position(); let z = here.z; }\n",
    );
    let linked = link_modules("1.20.1", &qualified, &[]);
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
        "namespace app;\nasync fn main() { await std.time.wait(1); }\n",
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

#[test]
fn math_and_array_modules_export_helpers_on_every_backend() {
    let root = source(
        "main.bsl",
        r"
namespace app;
use std.math;
use std.array;
fn main() {
    let numbers: Array<Int> = [3, 1, 2];
    let ordered = array_sorted_ascending(numbers);
    let total = array_sum(ordered) + clamp(gcd(12, 18), 0, 10) + pow(2, 3) + isqrt(9);
    let present = array_contains(numbers, 2);
    let index = array_index_of(numbers, 1);
}
",
    );
    for version in [
        "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1",
    ] {
        let resolution = resolve_modules(version, &root, &[]);
        assert!(
            resolution.diagnostics.is_empty(),
            "{version}: {:?}",
            resolution.diagnostics
        );
        let ids = module_ids(&resolution);
        assert!(ids.contains(&"std.math".to_owned()), "{version}: {ids:?}");
        assert!(ids.contains(&"std.array".to_owned()), "{version}: {ids:?}");
    }
    let math = resolution_modules(&root, "std.math");
    for name in ["abs", "min", "max", "clamp", "sign", "gcd", "pow", "isqrt"] {
        assert!(
            math.contains(name),
            "std.math should export `{name}`: {math:?}"
        );
    }
    let array = resolution_modules(&root, "std.array");
    for name in [
        "array_sum",
        "array_min",
        "array_max",
        "array_contains",
        "array_index_of",
        "array_reverse",
        "array_sorted_ascending",
        "array_sorted_descending",
    ] {
        assert!(
            array.contains(name),
            "std.array should export `{name}`: {array:?}"
        );
    }
}

#[test]
fn position_time_and_query_modules_export_helpers_on_every_backend() {
    let root = source(
        "main.bsl",
        r"
namespace app;
use std.position;
use std.time;
use std.query;
fn main() {
    let here: Vector3 = position();
    let moved = here.add(Vector3 { x: 1, y: 2, z: 3 });
    let ticks = TICK + SECOND + MINUTE + HOUR + DAY_CYCLE;
    let elapsed = elapsed_since(game_time());
    let ready = has_elapsed(game_time(), SECOND);
    let deadline = deadline_after(SECOND);
    let reached = deadline_reached(deadline);
    let present = exists(@a);
}
",
    );
    for version in [
        "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1",
    ] {
        let resolution = resolve_modules(version, &root, &[]);
        assert!(
            resolution.diagnostics.is_empty(),
            "{version}: {:?}",
            resolution.diagnostics
        );
        let ids = module_ids(&resolution);
        assert!(
            ids.contains(&"std.position".to_owned()),
            "{version}: {ids:?}"
        );
        assert!(ids.contains(&"std.time".to_owned()), "{version}: {ids:?}");
        assert!(ids.contains(&"std.query".to_owned()), "{version}: {ids:?}");
    }
    let time = resolution_modules(&root, "std.time");
    for name in [
        "TICK",
        "SECOND",
        "MINUTE",
        "HOUR",
        "DAY_CYCLE",
        "elapsed_since",
        "has_elapsed",
        "deadline_after",
        "deadline_reached",
    ] {
        assert!(
            time.contains(name),
            "std.time should export `{name}`: {time:?}"
        );
    }
    let query = resolution_modules(&root, "std.query");
    assert!(
        query.contains("exists"),
        "std.query should export `exists`: {query:?}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn command_modules_export_helpers_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.entity;
use std.team;
use std.effect;
use std.particle;
use std.sound;
use std.world;
use std.player;
fn main() {
    tag_add(@a, "marked");
    ensure("red");
    give(@a, "minecraft:speed", 30, 1);
    spawn_here("minecraft:portal", 10);
    play_at(@a, "minecraft:entity.player.levelup", "master", "~ ~ ~", "1", "1");
    set_block(1, 2, 3, "minecraft:stone");
    summon_here("minecraft:marker");
    set_gamemode(@a, "creative");
    add_experience(@a, 5);
    show_title(@a, "Hello");
}
"#,
    );
    for version in [
        "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1",
    ] {
        let resolution = resolve_modules(version, &root, &[]);
        assert!(
            resolution.diagnostics.is_empty(),
            "{version}: {:?}",
            resolution.diagnostics
        );
        let ids = module_ids(&resolution);
        for module in [
            "std.entity",
            "std.team",
            "std.effect",
            "std.particle",
            "std.sound",
            "std.world",
            "std.player",
        ] {
            assert!(
                ids.contains(&module.to_owned()),
                "{version}: missing {module}: {ids:?}"
            );
        }
    }
    let expected: [(&str, &[&str]); 7] = [
        (
            "std.entity",
            &[
                "tag_add",
                "tag_remove",
                "teleport_to",
                "teleport_to_position",
                "kill_entity",
                "summon_here",
                "summon_at",
                "summon_at_position",
            ],
        ),
        (
            "std.team",
            &[
                "ensure",
                "join",
                "leave",
                "set_collision_rule",
                "show_friendly_invisibles",
                "hide_friendly_invisibles",
            ],
        ),
        (
            "std.effect",
            &["INFINITE", "give", "give_hidden", "clear", "clear_all"],
        ),
        ("std.particle", &["spawn_here", "spawn_at", "spawn_area"]),
        (
            "std.sound",
            &["play_at", "play_at_here", "stop", "stop_all"],
        ),
        (
            "std.world",
            &["set_block", "fill", "set_time", "set_weather"],
        ),
        (
            "std.player",
            &[
                "set_gamemode",
                "add_experience",
                "add_levels",
                "set_experience",
                "set_levels",
                "show_title",
                "show_subtitle",
                "show_actionbar",
                "clear_title",
                "reset_title",
                "set_title_times",
            ],
        ),
    ];
    for (module, names) in expected {
        let exports = resolution_modules(&root, module);
        for name in names {
            assert!(
                exports.contains(*name),
                "{module} should export `{name}`: {exports:?}"
            );
        }
    }
}

#[test]
#[allow(clippy::literal_string_with_formatting_args)]
fn item_predicate_random_modules_export_helpers_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.item;
use std.predicate;
use std.random;
fn main() {
    give_stack(@s, "minecraft:stick");
    give_stack(@s, "minecraft:stick", 2);
    give_custom(@s, "minecraft:stick", "{Probe:1b}");
    give_custom(@s, "minecraft:stick", 2, "{Probe:1b}");
    let plain = holding_item("minecraft:stick");
    let custom = holding_custom("minecraft:stick", "{Probe:1b}");
    let lucky = chance("0.25");
}
"#,
    );
    for version in [
        "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1",
    ] {
        let resolution = resolve_modules(version, &root, &[]);
        assert!(
            resolution.diagnostics.is_empty(),
            "{version}: {:?}",
            resolution.diagnostics
        );
        let ids = module_ids(&resolution);
        for module in ["std.item", "std.predicate", "std.random"] {
            assert!(
                ids.contains(&module.to_owned()),
                "{version}: missing {module}: {ids:?}"
            );
        }
    }
    for (module, names) in [
        ("std.item", vec!["give_stack", "give_custom"]),
        ("std.predicate", vec!["holding_item", "holding_custom"]),
        ("std.random", vec!["chance"]),
    ] {
        let exports = resolution_modules(&root, module);
        for name in names {
            assert!(
                exports.contains(name),
                "{module} should export `{name}`: {exports:?}"
            );
        }
    }
}

fn resolution_modules(root: &ModuleSource, module_id: &str) -> std::collections::BTreeSet<String> {
    let resolution = resolve_modules("1.20.1", root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    resolution
        .modules
        .iter()
        .find(|module| module.id.to_string() == module_id)
        .unwrap_or_else(|| panic!("{module_id} must be loaded"))
        .exports
        .clone()
}

fn module_constant_expr(
    target: &str,
    root: &ModuleSource,
    module: &ModuleSource,
    name: &str,
) -> lang_frontend::ConstExpr {
    let linked = link_modules_with_std(target, root, std::slice::from_ref(module), false);
    assert!(
        linked
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.diagnostic.severity != Severity::Error),
        "{target}: {:?}",
        linked.diagnostics
    );
    let program = linked.linked.expect("linking should succeed");
    program
        .program
        .constants
        .iter()
        .find(|constant| constant.name.text.rsplit('.').next() == Some(name))
        .expect("constant must exist")
        .value
        .clone()
}

fn module_int_constant(
    target: &str,
    root: &ModuleSource,
    module: &ModuleSource,
    name: &str,
) -> i32 {
    match module_constant_expr(target, root, module, name) {
        lang_frontend::ConstExpr::Int(lang_frontend::IntExpr::Literal { value, .. }) => value,
        other => panic!("constant must be an integer literal, got {other:?}"),
    }
}

fn module_text_constant(
    target: &str,
    root: &ModuleSource,
    module: &ModuleSource,
    name: &str,
) -> String {
    match module_constant_expr(target, root, module, name) {
        lang_frontend::ConstExpr::Text(lang_frontend::TextExpr::Literal { value, .. }) => value,
        other => panic!("constant must be a text literal, got {other:?}"),
    }
}

#[test]
fn generated_vanilla_constant_modules_follow_target_conditionals() {
    let module = source(
        "minecraft_items.bsl",
        r#"// Generated by `cargo dev vanilla-consts` from vanilla Minecraft data.
namespace std;

export ITEMS_COMMON;
const ITEMS_COMMON = "minecraft:common";
export ITEMS_COMMON_ID;
const ITEMS_COMMON_ID = 5;

// minecraft:speed; versions 1.20.1-1.20.2, 1.21-1.21.1
#if BACKEND_1_20_1 || BACKEND_1_20_2
export ITEMS_SPEED;
const ITEMS_SPEED = "minecraft:speed";
export ITEMS_SPEED_ID;
const ITEMS_SPEED_ID = 1;
#elif BACKEND_1_21 || BACKEND_1_21_1
export ITEMS_SPEED;
const ITEMS_SPEED = "minecraft:speed";
export ITEMS_SPEED_ID;
const ITEMS_SPEED_ID = 0;
#endif

// minecraft:new_item; versions 1.21-1.21.1
#if BACKEND_1_21 || BACKEND_1_21_1
export ITEMS_NEW_ITEM;
const ITEMS_NEW_ITEM = "minecraft:new_item";
export ITEMS_NEW_ITEM_ID;
const ITEMS_NEW_ITEM_ID = 99;
#endif
"#,
    );
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { let speed = std.minecraft_items.ITEMS_SPEED_ID; let common_id = std.minecraft_items.ITEMS_COMMON_ID; }\n",
    );
    assert_eq!(
        module_text_constant("1.20.1", &root, &module, "ITEMS_SPEED"),
        "minecraft:speed"
    );
    assert_eq!(
        module_int_constant("1.20.1", &root, &module, "ITEMS_SPEED_ID"),
        1
    );
    assert_eq!(
        module_int_constant("1.21.1", &root, &module, "ITEMS_SPEED_ID"),
        0
    );

    let missing = source(
        "main.bsl",
        "namespace app;\nfn main() { let item = std.minecraft_items.ITEMS_NEW_ITEM_ID; }\n",
    );
    let absent = link_modules_with_std("1.20.1", &missing, std::slice::from_ref(&module), false);
    let absent_has_errors = absent.linked.as_ref().is_some_and(|program| {
        !analyze_linked(&program.program, program.declaration_imports.clone())
            .diagnostics
            .is_empty()
    }) || absent
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.diagnostic.severity == Severity::Error);
    assert!(absent_has_errors);
    assert_eq!(
        module_int_constant("1.21.1", &missing, &module, "ITEMS_NEW_ITEM_ID"),
        99
    );
    assert_eq!(
        module_text_constant("1.21.1", &missing, &module, "ITEMS_NEW_ITEM"),
        "minecraft:new_item"
    );
}
