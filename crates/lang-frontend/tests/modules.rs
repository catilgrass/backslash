//! Module graph resolution tests.

use lang_frontend::modules::{ModuleDiagnostic, ModuleResolution, ModuleSource, resolve_modules};
use lang_frontend::{Severity, codes};

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn resolve(root: &ModuleSource, includes: &[ModuleSource]) -> ModuleResolution {
    resolve_modules("1.20.1", root, includes)
}

fn diagnostics_with_code<'a>(
    resolution: &'a ModuleResolution,
    code: &str,
) -> Vec<&'a ModuleDiagnostic> {
    resolution
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.diagnostic.code == code)
        .collect()
}

#[test]
fn resolves_identities_exports_and_imported_names() {
    let root = source("main.bsl", "namespace app;\nuse app.util;\nfn main() {}\n");
    let util = source(
        "util.bsl",
        "namespace app;\nexport helper;\nexport limit;\nconst limit = 2;\nfn helper() {}\n",
    );
    let resolution = resolve(&root, &[util]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    assert_eq!(resolution.modules.len(), 2);

    let root = &resolution.modules[0];
    let util = &resolution.modules[1];
    assert!(root.root);
    assert!(!util.root);
    assert_eq!(root.id.to_string(), "app.main");
    assert_eq!(util.id.to_string(), "app.util");
    assert_eq!(root.imports, vec![util.id.clone()]);
    assert_eq!(root.imported_names.get("helper"), Some(&util.id));
    assert_eq!(root.imported_names.get("limit"), Some(&util.id));
    assert_eq!(
        util.exports.iter().cloned().collect::<Vec<_>>(),
        vec!["helper".to_owned(), "limit".to_owned()]
    );
}

#[test]
fn deduplicates_repeated_exports_with_a_warning() {
    let root = source(
        "main.bsl",
        "namespace app;\nexport helper;\nexport helper;\nfn helper() {}\nfn main() {}\n",
    );
    let resolution = resolve(&root, &[]);
    assert_eq!(resolution.modules.len(), 1);
    assert_eq!(resolution.diagnostics.len(), 1);
    let diagnostic = &resolution.diagnostics[0];
    assert_eq!(diagnostic.path, "main.bsl");
    assert_eq!(diagnostic.diagnostic.code, codes::DUPLICATE_EXPORT);
    assert_eq!(diagnostic.diagnostic.severity, Severity::Warning);
    assert_eq!(
        resolution.modules[0]
            .exports
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        vec!["helper".to_owned()]
    );
}

#[test]
fn rejects_unknown_and_main_exports() {
    let root = source(
        "main.bsl",
        "namespace app;\nexport missing;\nexport main;\nfn main() {}\n",
    );
    let resolution = resolve(&root, &[]);
    let errors = diagnostics_with_code(&resolution, codes::UNKNOWN_NAME);
    assert_eq!(errors.len(), 2);
    assert!(
        errors
            .iter()
            .all(|diagnostic| diagnostic.path == "main.bsl")
    );
}

#[test]
fn rejects_main_and_hooks_in_module_files() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let module = source(
        "module.bsl",
        "namespace app;\nfn main() {}\nhook tick(period = 20) {}\n",
    );
    let resolution = resolve(&root, &[module]);
    let errors = diagnostics_with_code(&resolution, codes::ONLY_MAIN);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path, "module.bsl");
    let hooks = diagnostics_with_code(&resolution, codes::INVALID_HOOK);
    assert_eq!(hooks.len(), 1);
    assert_eq!(hooks[0].path, "module.bsl");
}

#[test]
fn rejects_a_root_without_main() {
    let root = source("main.bsl", "namespace app;\nfn helper() {}\n");
    let resolution = resolve(&root, &[]);
    assert_eq!(
        diagnostics_with_code(&resolution, codes::ONLY_MAIN).len(),
        1
    );
}

#[test]
fn rejects_duplicate_module_ids() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let first = source("lib/util.bsl", "namespace app;\nfn a() {}\n");
    let second = source("util.bsl", "namespace app;\nfn b() {}\n");
    let resolution = resolve(&root, &[first, second]);
    assert!(resolution.modules.is_empty());
    let errors = diagnostics_with_code(&resolution, codes::DUPLICATE_MODULE);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path, "util.bsl");
}

#[test]
fn rejects_invalid_module_file_names() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let missing_extension = source("util", "namespace app;\nfn helper() {}\n");
    let invalid_stem = source("Bad.bsl", "namespace app;\nfn helper() {}\n");
    let resolution = resolve(&root, &[missing_extension, invalid_stem]);
    assert!(resolution.modules.is_empty());
    let errors = diagnostics_with_code(&resolution, codes::INVALID_MODULE);
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].path, "util");
    assert_eq!(errors[1].path, "Bad.bsl");
}

#[test]
fn rejects_unknown_and_duplicate_imports() {
    let unknown_root = source(
        "main.bsl",
        "namespace app;\nuse app.missing;\nfn main() {}\n",
    );
    let unknown = resolve(&unknown_root, &[]);
    let unknown_imports = diagnostics_with_code(&unknown, codes::UNKNOWN_IMPORT);
    assert_eq!(unknown_imports.len(), 1);
    assert!(
        unknown_imports[0]
            .diagnostic
            .notes
            .iter()
            .any(|note| note.contains("`<namespace>.<file stem>`"))
    );

    let duplicate_root = source(
        "main.bsl",
        "namespace app;\nuse app.util;\nuse app.util;\nfn main() {}\n",
    );
    let util = source(
        "util.bsl",
        "namespace app;\nexport helper;\nfn helper() {}\n",
    );
    let duplicate = resolve(&duplicate_root, &[util]);
    assert_eq!(
        diagnostics_with_code(&duplicate, codes::DUPLICATE_IMPORT).len(),
        1
    );
}

#[test]
fn rejects_ambiguous_imported_names() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse app.one;\nuse app.two;\nfn main() {}\n",
    );
    let one = source("one.bsl", "namespace app;\nexport value;\nfn value() {}\n");
    let two = source("two.bsl", "namespace app;\nexport value;\nfn value() {}\n");
    let resolution = resolve(&root, &[one, two]);
    let errors = diagnostics_with_code(&resolution, codes::IMPORT_CONFLICT);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].diagnostic.message.contains("ambiguous"));
}

#[test]
fn rejects_imported_names_that_conflict_with_local_declarations() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse app.util;\nconst helper = 1;\nfn main() {}\n",
    );
    let util = source(
        "util.bsl",
        "namespace app;\nexport helper;\nfn helper() {}\n",
    );
    let resolution = resolve(&root, &[util]);
    let errors = diagnostics_with_code(&resolution, codes::IMPORT_CONFLICT);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].diagnostic.message.contains("local declaration"));
}

#[test]
fn allows_import_cycles() {
    let root = source("main.bsl", "namespace app;\nuse app.a;\nfn main() {}\n");
    let a = source(
        "a.bsl",
        "namespace app;\nuse app.b;\nexport alpha;\nfn alpha() {}\n",
    );
    let b = source(
        "b.bsl",
        "namespace app;\nuse app.a;\nexport beta;\nfn beta() {}\n",
    );
    let resolution = resolve(&root, &[a, b]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
    assert_eq!(resolution.modules.len(), 3);
}

#[test]
fn applies_target_conditionals_before_module_resolution() {
    let root = source("main.bsl", "namespace app;\nuse app.util;\nfn main() {}\n");
    let util = source(
        "util.bsl",
        "namespace app;\n#if BACKEND_1_20_1\nexport helper;\nfn helper() {}\n#elif BACKEND_1_20_2\nexport other;\nfn other() {}\n#endif\n",
    );
    let first = resolve_modules("1.20.1", &root, std::slice::from_ref(&util));
    let second = resolve_modules("1.20.2", &root, std::slice::from_ref(&util));
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert!(second.diagnostics.is_empty(), "{:?}", second.diagnostics);
    assert!(first.modules[1].exports.contains("helper"));
    assert!(!first.modules[1].exports.contains("other"));
    assert!(second.modules[1].exports.contains("other"));
    assert!(!second.modules[1].exports.contains("helper"));
    assert!(first.modules[0].imported_names.contains_key("helper"));
    assert!(second.modules[0].imported_names.contains_key("other"));
}

#[test]
fn reports_parse_errors_without_resolving_modules() {
    let root = source("main.bsl", "namespace app;\nfn main() {}\n");
    let broken = source("util.bsl", "namespace app;\nfn broken(\n");
    let resolution = resolve(&root, &[broken]);
    assert!(resolution.modules.is_empty());
    assert!(!resolution.diagnostics.is_empty());
    assert!(
        resolution
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.path == "util.bsl")
    );
}
