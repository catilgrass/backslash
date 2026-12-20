//! Declaration-scoped standard-library import plan tests.

use lang_frontend::{
    AnalyzeOutput, DeclarationImports, Program, analyze_linked, analyze_with_import_plan, codes,
    lex, parse,
};
use std::collections::BTreeSet;

fn program(source: &str) -> Program {
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    let parsed = parse(&lexed.tokens);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed.program
}

fn imports(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn has(output: &AnalyzeOutput, code: &str) -> bool {
    output
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == code)
}

#[test]
fn function_imports_apply_to_each_function() {
    let program = program(
        "namespace app;\nfn allowed() { tellraw(@a, \"allowed\"); }\nfn denied() { tellraw(@a, \"denied\"); }\nfn main() { allowed(); }\n",
    );
    let mut plan = DeclarationImports::default();
    plan.function_imports
        .insert("allowed".to_owned(), imports(&["std.exe"]));
    plan.function_imports
        .insert("denied".to_owned(), BTreeSet::new());
    let output = analyze_with_import_plan(&program, plan.clone());
    assert!(
        has(&output, codes::UNKNOWN_CALL),
        "{:?}",
        output.diagnostics
    );

    plan.function_imports
        .insert("denied".to_owned(), imports(&["std.exe"]));
    let output = analyze_with_import_plan(&program, plan);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn template_imports_apply_while_a_template_is_expanded() {
    let program = program(
        "namespace app;\nfn emit(value: const Int) { tellraw(@a, \"value: \" + value); }\nfn main() { emit(1); }\n",
    );
    let output = analyze_with_import_plan(&program, DeclarationImports::default());
    assert!(
        has(&output, codes::UNKNOWN_CALL),
        "{:?}",
        output.diagnostics
    );

    let mut plan = DeclarationImports::default();
    plan.template_imports
        .insert("emit".to_owned(), imports(&["std.exe"]));
    let output = analyze_with_import_plan(&program, plan);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn hook_imports_are_independent_of_function_imports() {
    let program = program(
        "namespace app;\nhook tick(period = 20) { tellraw(@a, \"tick\"); }\nfn main() {}\n",
    );
    let mut plan = DeclarationImports::default();
    plan.function_imports
        .insert("main".to_owned(), imports(&["std.exe"]));
    let output = analyze_with_import_plan(&program, plan.clone());
    assert!(
        has(&output, codes::UNKNOWN_CALL),
        "{:?}",
        output.diagnostics
    );

    plan.hook_imports = imports(&["std.exe"]);
    let output = analyze_with_import_plan(&program, plan);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn qualified_std_constants_work_without_declaration_imports() {
    let program = program(
        "namespace app;\nconst T = std.time.TICK;\nfn main() { let wait = T + std.time.SECOND; }\n",
    );
    let output = analyze_with_import_plan(&program, DeclarationImports::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn program_use_declarations_are_ignored_under_an_import_plan() {
    let program = program(
        "namespace app;\nuse std.exe;\nfn helper() { tellraw(@a, \"helper\"); }\nfn main() {}\n",
    );
    let output = analyze_with_import_plan(&program, DeclarationImports::default());
    assert!(
        has(&output, codes::UNKNOWN_CALL),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn linked_analysis_accepts_prevalidated_top_level_names() {
    let mut program = program("namespace app;\nconst limit = 2;\nfn helper() {}\nfn main() {}\n");
    for constant in &mut program.constants {
        if constant.name.text == "limit" {
            constant.name.text = "__bs_m_app.main.limit".to_owned();
        }
    }
    for function in &mut program.functions {
        if function.name.text == "helper" {
            function.name.text = "__bs_m_app.main.helper".to_owned();
        }
    }
    let output = analyze_linked(&program, DeclarationImports::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn linked_analysis_still_validates_local_names() {
    let program = program("namespace app;\nfn main() { const __bs_local = 1; }\n");
    let output = analyze_linked(&program, DeclarationImports::default());
    assert!(
        has(&output, codes::INVALID_CONSTANT_NAME),
        "{:?}",
        output.diagnostics
    );
}
