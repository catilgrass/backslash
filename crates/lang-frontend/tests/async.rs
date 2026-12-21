//! Explicit `async fn`, `Task<T>`, `spawn`, `await`, and `wait_until` tests.

use lang_frontend::link::{link_modules, link_modules_with_std};
use lang_frontend::modules::{ModuleSource, resolve_modules};
use lang_frontend::{
    AnalyzedProgram, AnalyzedStmt, CheckedType, ProfileId, Severity, analyze_linked,
    analyze_source, codes,
};

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn analyze_ok(text: &str) -> AnalyzedProgram {
    let result = analyze_source(text);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("analysis should produce a program"))
}

fn diagnostic_codes(text: &str) -> Vec<&'static str> {
    analyze_source(text)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn find_function<'a>(
    program: &'a AnalyzedProgram,
    name: &str,
) -> &'a lang_frontend::AnalyzedFunction {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| unreachable!("missing function {name}"))
}

fn has_statement(program: &AnalyzedProgram, predicate: impl Fn(&AnalyzedStmt) -> bool) -> bool {
    program
        .functions
        .iter()
        .any(|function| function.statements.iter().any(&predicate))
}

#[test]
#[allow(clippy::too_many_lines)]
fn explicit_async_functions_compile_across_declaration_forms() {
    let program = analyze_ok(
        r"
namespace forms;
use std.time;
struct Boxed { x: Int }
impl Boxed {
    async fn read(self) -> Int { await wait(1); return self.x; }
    async fn make(v: Int) -> Boxed { return Boxed { x: v }; }
}
trait Fetch {
    async fn fetch(self) -> Int;
}
impl Fetch for Int {
    async fn fetch(self) -> Int { return self; }
}
async fn work(x: Int) -> Int {
    await wait(1);
    return x + 1;
}
async fn pick(x: Int) -> Int {
    return x;
}
async fn pick(x: Bool) -> Int {
    if x {
        return 1;
    };
    return 2;
}
async fn ident<T>(value: T) -> T {
    return value;
}
fn sync_spawn() -> Task<Int> {
    let t = spawn work(1);
    return t;
}
async fn main() {
    let b = await Boxed::make(3);
    let read = await b.read();
    let fetched = await 4.fetch();
    let direct = await work(read + fetched);
    let t = spawn work(direct);
    let copied = t;
    let waited = await copied;
    let generic = await ident::<Int>(waited);
    let picked = await pick(true);
    let flag = true;
    await wait_until(flag);
    t.cancel();
}
",
    );
    assert!(find_function(&program, "work").is_async);
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name.starts_with("pick.__bs_ov_") && function.is_async)
    );
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name.contains("__bs_method_") && function.is_async),
        "{:?}",
        program
            .functions
            .iter()
            .map(|function| (&function.name, function.is_async))
            .collect::<Vec<_>>()
    );
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name.starts_with("__bs_generic_") && function.is_async),
        "{:?}",
        program
            .functions
            .iter()
            .map(|function| (&function.name, function.is_async))
            .collect::<Vec<_>>()
    );
    let sync_spawn = find_function(&program, "sync_spawn");
    assert!(!sync_spawn.is_async);
    assert!(matches!(
        sync_spawn.statements.first(),
        Some(AnalyzedStmt::Spawn { .. })
    ));
    assert_eq!(
        sync_spawn.local_types.first(),
        Some(&CheckedType::Task(Some(Box::new(CheckedType::Int))))
    );
    let main = find_function(&program, "main");
    assert!(main.is_async);
    assert!(has_statement(&program, |statement| matches!(
        statement,
        AnalyzedStmt::AwaitCall { .. }
    )));
    assert!(has_statement(&program, |statement| matches!(
        statement,
        AnalyzedStmt::AwaitTask { .. }
    )));
    assert!(has_statement(&program, |statement| matches!(
        statement,
        AnalyzedStmt::WaitUntil { .. }
    )));
    assert!(has_statement(&program, |statement| matches!(
        statement,
        AnalyzedStmt::TaskCancel { .. }
    )));
}

#[test]
fn async_declaration_and_call_rules_are_enforced() {
    assert_eq!(
        diagnostic_codes("namespace ns; use std.time; fn f() { await wait(1); } fn main() {}"),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn work() {} fn main() { work(); }"),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn work() {} fn main() { execute { work(); }; }"),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} async fn main() { execute { spawn work(); }; }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { execute { await wait(1); }; }"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { let i = 0; while await wait(1) { i = 1; }; }"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} async fn main() { while spawn work() { let x = 1; }; }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} hook tick { let x = await work(); } fn main() {}"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async hook tick {} fn main() {}"),
        vec![codes::SYNTAX]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} fn tpl(s: Selector) { spawn work(); } fn main() {}"
        ),
        vec![codes::UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} fn tpl(s: Selector) { await work(); } fn main() {}"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn tpl(s: Selector) {} async fn main() {}"),
        Vec::<&str>::new()
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn tpl(s: Selector) {} async fn main() { await wait(1); }"),
        vec![codes::UNKNOWN_CALL]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; pub async fn main() {}"),
        vec![codes::UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn main() { spawn main(); }"),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn main() { await main(); }"),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn work() {} async fn main(x: Int) {}"),
        vec![codes::INVALID_RETURN]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn work() {} async fn main() -> Int { return 1; }"),
        vec![codes::INVALID_RETURN]
    );
}

#[test]
fn task_types_cancel_and_wait_until_rules_are_enforced() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let t: Task = spawn main(); }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } async fn main() { let t = spawn work(); if t == t { let x = 1; }; }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } struct Pair { task: Task<Int>, n: Int } async fn main() { let p = Pair { task: spawn work(), n: 1 }; let q = p; if p == q { let x = 1; }; }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } async fn main() { let t: Task<Bool> = spawn work(); }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } async fn main() { let t = spawn work(); t.cancel(1); }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } async fn main() { let t = spawn work(); t.cancel::<Int>(); }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() -> Int { return 1; } async fn main() { let t = spawn work(); let v = t.cancel(); }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; struct P { x: Int } fn main() { let p = P { x: 1 }; p.cancel(); }"
        ),
        vec![codes::UNKNOWN_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { let flag = true; await wait_until(flag); await wait_until(1 == 2); }"
        ),
        Vec::<&str>::new()
    );
    assert_eq!(
        diagnostic_codes("namespace ns; use std.time; async fn main() { await wait_until(3); }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { await wait_until(); await wait_until(true, false); }"
        ),
        vec![codes::INVALID_CALL, codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { let x = await wait_until(true); }"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; use std.time; fn main() { wait_until(true); }"),
        vec![codes::INVALID_CALL]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; use std.time; fn main() { await wait_until(true); }"),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} async fn main() { let t = spawn work(); let v = await t; }"
        ),
        vec![codes::INVALID_AWAIT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; async fn work() {} async fn main() { let v = await work(); }"
        ),
        vec![codes::INVALID_AWAIT]
    );
}

#[test]
fn async_functions_can_be_exported_and_called_across_modules() {
    let root = source(
        "main.bsl",
        r"
namespace app;
use lib.util;
async fn main() {
    let direct = await lib.util.compute(2);
    let t = spawn lib.util.compute(direct);
    let result = await t;
}
",
    );
    let util = source(
        "util.bsl",
        r"
namespace lib;
export compute;
export helper;
async fn helper(value: Int) -> Int { return value + 1; }
async fn compute(value: Int) -> Int { return await helper(value); }
",
    );
    let linked = link_modules("1.20.1", &root, std::slice::from_ref(&util));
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
    let analyzed = analyzed.analyzed.expect("analysis should succeed");
    assert!(
        analyzed
            .functions
            .iter()
            .any(|function| function.name.ends_with("compute") && function.is_async),
        "{:?}",
        analyzed
            .functions
            .iter()
            .map(|function| (&function.name, function.is_async))
            .collect::<Vec<_>>()
    );
    assert!(
        analyzed
            .functions
            .iter()
            .any(|function| function.name.ends_with("helper") && function.is_async)
    );
}

#[test]
fn async_exported_module_rejects_pub_and_async_marker_conflicts() {
    let root = source("main.bsl", "namespace app;\nuse lib.util;\nfn main() {}\n");
    let public_async = source("util.bsl", "namespace lib;\npub async fn compute() {}\n");
    let linked = link_modules("1.20.1", &root, std::slice::from_ref(&public_async));
    let failed = linked
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.diagnostic.code == codes::UNSUPPORTED)
        || linked.linked.is_some_and(|program| {
            analyze_linked(&program.program, program.declaration_imports.clone())
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == codes::UNSUPPORTED)
        });
    assert!(failed, "{:?}", linked.diagnostics);

    let mismatch = analyze_source(
        "namespace ns;\ntrait Fetch { fn fetch(self) -> Int; }\nimpl Fetch for Int { async fn fetch(self) -> Int { return self; } }\nfn main() {}\n",
    );
    assert!(
        mismatch
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
        "{:?}",
        mismatch.diagnostics
    );
}

#[test]
fn no_std_keeps_async_primitives_and_disables_wait_primitives() {
    let working = source(
        "main.bsl",
        "namespace app;\nasync fn work() -> Int { return 1; }\nasync fn main() { let t = spawn work(); let v = await t; }\n",
    );
    let linked = link_modules_with_std("1.20.1", &working, &[], false);
    assert!(
        linked
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.diagnostic.severity != Severity::Error),
        "{:?}",
        linked.diagnostics
    );
    let program = linked.linked.expect("linking should succeed");
    let analyzed = lang_frontend::analyze_linked_with_std(
        &program.program,
        ProfileId::V1_20_1,
        program.declaration_imports.clone(),
        false,
    );
    assert!(
        analyzed.diagnostics.is_empty(),
        "{:?}",
        analyzed.diagnostics
    );

    for (name, text) in [
        (
            "wait",
            "namespace app;\nasync fn main() { await wait(1); }\n",
        ),
        (
            "wait_until",
            "namespace app;\nasync fn main() { await wait_until(true); }\n",
        ),
    ] {
        let disabled = source("main.bsl", text);
        let linked = link_modules_with_std("1.20.1", &disabled, &[], false);
        let error = linked.linked.as_ref().is_none_or(|program| {
            !lang_frontend::analyze_linked_with_std(
                &program.program,
                ProfileId::V1_20_1,
                program.declaration_imports.clone(),
                false,
            )
            .diagnostics
            .is_empty()
        });
        let module_error = linked
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.diagnostic.severity == Severity::Error);
        assert!(
            error || module_error,
            "{name} should be unavailable under --no-std"
        );
    }
}

#[test]
fn wait_until_condition_runtime_bool_shapes_are_accepted() {
    let program = analyze_ok(
        r"
namespace waits;
use std.time;
fn check(value: Int) -> Bool {
    return value > 2;
}
async fn main() {
    let a = 1;
    let flag = a < 3;
    await wait_until(flag);
    await wait_until(check(a));
    await wait_until(!flag || a == 1);
    await wait_until(true);
}
",
    );
    let wait_count = find_function(&program, "main")
        .statements
        .iter()
        .filter(|statement| matches!(statement, AnalyzedStmt::WaitUntil { .. }))
        .count();
    assert_eq!(wait_count, 4);
}

#[test]
fn async_methods_generics_traits_and_overloads_keep_task_types() {
    let program = analyze_ok(
        r"
namespace members;
use std.time;
struct Counter { value: Int }
impl Counter {
    async fn bump(self, amount: Int) -> Counter {
        await wait(1);
        return Counter { value: self.value + amount };
    }
    async fn start(value: Int) -> Task<Int> {
        let inner = spawn Counter::bump(Counter { value: value }, 1);
        let updated = await inner;
        return spawn Counter::read(updated);
    }
    async fn read(self) -> Int {
        return self.value;
    }
}
trait Produce {
    async fn produce(self) -> Int;
}
impl Produce for Bool {
    async fn produce(self) -> Int {
        if self {
            return 1;
        };
        return 0;
    }
}
async fn choose(value: Int) -> Int {
    return value;
}
async fn choose(value: Bool) -> Int {
    if value {
        return 10;
    };
    return 20;
}
async fn main() {
    let counter = Counter { value: 1 };
    let bumped = await counter.bump(2);
    let total = await bumped.read();
    let start = spawn Counter::start(total);
    let produced = await true.produce();
    let a = await choose(1);
    let b = await choose(false);
    let result = await Counter::read(bumped);
}
",
    );
    let main = find_function(&program, "main");
    assert!(
        main.statements
            .iter()
            .any(|statement| matches!(statement, AnalyzedStmt::AwaitCall { .. }))
    );
    assert!(
        main.statements
            .iter()
            .any(|statement| matches!(statement, AnalyzedStmt::Spawn { .. }))
    );
    assert!(
        program
            .functions
            .iter()
            .any(|function| { function.name.contains("__bs_method_") && function.is_async })
    );
    assert!(
        program
            .functions
            .iter()
            .any(|function| { function.name.starts_with("choose.__bs_ov_") && function.is_async })
    );
}

#[test]
fn async_source_module_links_without_implicit_coroutine_rules() {
    let root = source(
        "main.bsl",
        "namespace app;\nasync fn main() { await helper(); }\nasync fn helper() {}\n",
    );
    let resolution = resolve_modules("1.20.1", &root, &[]);
    assert!(
        resolution.diagnostics.is_empty(),
        "{:?}",
        resolution.diagnostics
    );
}
