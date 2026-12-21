//! Analyzer, backend, and IR coverage for explicit async functions and tasks.

use bsc_analyzer::{
    CompileOptions, DocumentSymbolKind, Pack, SemanticTokenKind, SourceFile, analyze_document,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
    compile_source_modules, semantic_tokens, signature_help,
};
use ir::Limits;

const TASK_SOURCE: &str = r"
namespace probe;
use std.time;
struct Pair { x: Int, y: Int }
async fn compute(n: Int) -> Pair {
    let flag = n > 1;
    await wait_until(flag);
    let t = spawn child(n);
    let v = await t;
    return Pair { x: v, y: n };
}
async fn child(n: Int) -> Int {
    await wait(2);
    return n + 1;
}
async fn main() {
    let p = await compute(2);
    let t = spawn child(p.x);
    t.cancel();
    let total = await child(p.y);
}
";

const MEMBER_SOURCE: &str = r"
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
async fn ident<T>(value: T) -> T {
    return value;
}
async fn main() {
    let counter = Counter { value: 1 };
    let bumped = await counter.bump(2);
    let start = spawn Counter::start(bumped.value);
    let produced = await true.produce();
    let a = await choose(1);
    let b = await choose(false);
    let same = await ident::<Int>(a);
}
";

fn source_file(source: &str) -> SourceFile {
    SourceFile {
        path: "main.bsl".to_owned(),
        source: source.to_owned(),
    }
}

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

fn compile(source: &str) -> Pack {
    let output = compile_files_with_options(&[source_file(source)], CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    output.pack.unwrap_or_else(|| unreachable!("missing pack"))
}

#[test]
fn async_pack_emits_scheduler_wait_condition_files_and_failure_helpers() {
    for optimize in [false, true] {
        let output = compile_files_with_options(
            &[source_file(TASK_SOURCE)],
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
        assert_eq!(
            artifact(&pack, "data/minecraft/tags/functions/tick.json"),
            Some("{\"values\":[\"probe:__bs/tick\"]}\n")
        );
        let load = artifact(&pack, "data/minecraft/tags/functions/load.json")
            .unwrap_or_else(|| unreachable!("missing load tag"));
        assert!(load.contains("probe:__bs/init"), "{load}");
        let tick = artifact(&pack, "data/probe/functions/__bs/tick.mcfunction")
            .unwrap_or_else(|| unreachable!("missing tick dispatcher"));
        assert_eq!(tick, "function probe:__bs/task/scheduler\n");
        let scheduler = artifact(&pack, "data/probe/functions/__bs/task/scheduler.mcfunction")
            .unwrap_or_else(|| unreachable!("missing scheduler"));
        assert!(scheduler.contains("mains.probe"), "{scheduler}");
        let wait_condition = artifact(
            &pack,
            "data/probe/functions/__bs/async/compute/wait/0.mcfunction",
        )
        .unwrap_or_else(|| unreachable!("missing wait condition"));
        assert!(
            wait_condition.contains("scoreboard players set #__bs_cond bs.__tasks 1"),
            "{wait_condition}"
        );
        assert!(
            wait_condition.contains("scoreboard players set #compute.__tmp.0 bs.probe.vars 1"),
            "{wait_condition}"
        );
        let dispatch = artifact(
            &pack,
            "data/probe/functions/__bs/task/wait_condition_dispatch.mcfunction",
        )
        .unwrap_or_else(|| unreachable!("missing wait condition dispatch"));
        assert!(
            dispatch.contains("function probe:__bs/async/compute/wait/0"),
            "{dispatch}"
        );
        assert!(
            artifact(
                &pack,
                "data/probe/functions/__bs/fail/task_limit.mcfunction"
            )
            .is_some_and(|contents| contents.contains("[bsc] runtime failure: task-limit")),
            "missing task-limit helper"
        );
        assert!(
            artifact(
                &pack,
                "data/probe/functions/__bs/fail/task_cancelled.mcfunction"
            )
            .is_some_and(|contents| contents.contains("[bsc] runtime failure: task-cancelled")),
            "missing task-cancelled helper"
        );
        assert!(
            artifact(&pack, "data/probe/functions/__bs/task/shape/1.mcfunction").is_some(),
            "aggregate async result should emit a task shape walker"
        );
        let compute = artifact(
            &pack,
            "data/probe/functions/__bs/async/compute/1.mcfunction",
        )
        .unwrap_or_else(|| unreachable!("missing compute body"));
        assert!(
            compute.contains("function probe:__bs/task/alloc"),
            "{compute}"
        );
        assert!(
            compute.contains("matches 64.. run function probe:__bs/fail/task_limit"),
            "{compute}"
        );
        let main = artifact(&pack, "data/probe/functions/__bs/async/main/1.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main body"));
        assert!(
            main.contains("function probe:__bs/task/request_cancel"),
            "{main}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn max_concurrent_tasks_controls_spawn_guard_pool_and_metadata() {
    let files = [source_file(TASK_SOURCE)];
    let default_pack = compile_files_with_options(&files, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(default_pack.limits.max_concurrent_tasks, 64);
    let default_alloc = artifact(
        &default_pack,
        "data/probe/functions/__bs/task/alloc.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing alloc"));
    assert!(default_alloc.contains("matches 96 run"), "{default_alloc}");
    assert!(!default_alloc.contains("matches 97 run"), "{default_alloc}");

    let limited = compile_files_with_options(
        &files,
        CompileOptions {
            max_concurrent_tasks: Some(3),
            ..CompileOptions::default()
        },
    );
    assert!(limited.diagnostics.is_empty(), "{:?}", limited.diagnostics);
    let limited_pack = limited.pack.unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(limited_pack.limits.max_concurrent_tasks, 3);
    let limited_alloc = artifact(
        &limited_pack,
        "data/probe/functions/__bs/task/alloc.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing alloc"));
    assert!(limited_alloc.contains("matches 64 run"), "{limited_alloc}");
    assert!(!limited_alloc.contains("matches 65 run"), "{limited_alloc}");
    let limited_main = artifact(
        &limited_pack,
        "data/probe/functions/__bs/async/main/1.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing main"));
    assert!(
        limited_main.contains("matches 3.. run function probe:__bs/fail/task_limit"),
        "{limited_main}"
    );

    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            max_concurrent_tasks: Some(3),
            ..CompileOptions::default()
        },
    )
    .ir
    .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(
        ir.contains(
            "limits max_recursion_depth=64 max_concurrent_tasks=3 max_matrix_expansion=4096"
        ),
        "{ir}"
    );
    assert!(ir.contains("async=true"), "{ir}");
    assert!(ir.contains("task_cancel "), "{ir}");
    assert!(ir.contains("wait_until "), "{ir}");
    assert!(ir.contains("spawn slot="), "{ir}");
    assert!(ir.contains("await_task "), "{ir}");
    assert!(ir.contains("await_call "), "{ir}");
    assert!(ir.contains("type_task("), "{ir}");

    let recorded = compile_ir_files_with_options(
        &[SourceFile {
            path: "bundle.bslir".to_owned(),
            source: ir.clone(),
        }],
        CompileOptions::default(),
    );
    assert!(
        recorded.diagnostics.is_empty(),
        "{:?}",
        recorded.diagnostics
    );
    let recorded_pack = recorded
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(recorded_pack.limits.max_concurrent_tasks, 3);
    let recorded_main = artifact(
        &recorded_pack,
        "data/probe/functions/__bs/async/main/1.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing main"));
    assert!(
        recorded_main.contains("matches 3.. run function probe:__bs/fail/task_limit"),
        "{recorded_main}"
    );

    let overridden = compile_ir_files_with_options(
        &[SourceFile {
            path: "bundle.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions {
            max_concurrent_tasks: Some(5),
            ..CompileOptions::default()
        },
    );
    assert!(
        overridden.diagnostics.is_empty(),
        "{:?}",
        overridden.diagnostics
    );
    let overridden_pack = overridden
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(overridden_pack.limits.max_concurrent_tasks, 5);
    assert_eq!(
        overridden_pack.limits,
        Limits {
            max_concurrent_tasks: 5,
            ..Limits::default()
        }
    );
    let overridden_main = artifact(
        &overridden_pack,
        "data/probe/functions/__bs/async/main/1.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing main"));
    assert!(
        overridden_main.contains("matches 5.. run function probe:__bs/fail/task_limit"),
        "{overridden_main}"
    );
}

#[test]
fn async_members_generics_traits_and_overloads_compile() {
    for optimize in [false, true] {
        let output = compile_files_with_options(
            &[source_file(MEMBER_SOURCE)],
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
        assert_eq!(
            artifact(&pack, "data/minecraft/tags/functions/tick.json"),
            Some("{\"values\":[\"members:__bs/tick\"]}\n")
        );
        assert!(
            pack.files
                .iter()
                .any(|file| file.path.starts_with("data/members/functions/__bs/async/")),
            "missing async block files"
        );
    }
}

#[test]
fn sync_hook_can_spawn_an_async_task() {
    let source = r"
namespace hookprobe;
async fn work(n: Int) -> Int { return n + 1; }
hook tick {
    let t = spawn work(2);
}
fn main() {}
";
    let pack = compile(source);
    assert_eq!(
        artifact(&pack, "data/minecraft/tags/functions/tick.json"),
        Some("{\"values\":[\"hookprobe:__bs/tick\"]}\n")
    );
    let hook = artifact(
        &pack,
        "data/hookprobe/functions/__bs/internal/__bs_hook_0.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing hook body"));
    assert!(
        hook.contains("function hookprobe:__bs/task/alloc"),
        "{hook}"
    );
    assert!(
        hook.contains("function hookprobe:__bs/task/prepare_segment"),
        "{hook}"
    );
    assert!(
        hook.contains("function hookprobe:__bs/task/drive"),
        "{hook}"
    );
    assert!(
        hook.contains("function hookprobe:__bs/task/release_handle"),
        "hook must release its spawned task handle: {hook}"
    );
    let output =
        compile_files_to_ir_with_options(&[source_file(source)], CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let ir = output.ir.unwrap_or_else(|| unreachable!("missing IR"));
    let start = ir
        .find("\"__bs_hook_0\"")
        .unwrap_or_else(|| unreachable!("missing hook IR"));
    let end = ir[start..]
        .find("\n    }")
        .map_or(ir.len(), |offset| start + offset);
    let hook_ir = &ir[start..end];
    assert!(
        hook_ir.contains("type_task(type_int())"),
        "hook local types must keep Task slots: {hook_ir}"
    );
}

#[test]
fn async_module_exports_compile_across_namespaces() {
    let root = source_file(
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
    let util = SourceFile {
        path: "util.bsl".to_owned(),
        source: r"
namespace lib;
export compute;
export helper;
async fn helper(value: Int) -> Int { return value + 1; }
async fn compute(value: Int) -> Int { return await helper(value); }
"
        .to_owned(),
    };
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert_eq!(
        artifact(pack, "data/minecraft/tags/functions/tick.json"),
        Some("{\"values\":[\"app:__bs/tick\"]}\n")
    );
    let scheduler = artifact(pack, "data/app/functions/__bs/task/scheduler.mcfunction")
        .unwrap_or_else(|| unreachable!("missing scheduler"));
    assert!(scheduler.contains("mains.app"), "{scheduler}");
    let load_dispatch = artifact(
        pack,
        "data/app/functions/__bs/task/load_dispatch.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing task load dispatch"));
    assert!(
        load_dispatch.contains("function lib:__bs/async/__bs_m_lib.util.compute/load"),
        "{load_dispatch}"
    );
    assert!(
        artifact(
            pack,
            "data/lib/functions/__bs/async/__bs_m_lib.util.compute/0.mcfunction"
        )
        .is_some(),
        "{:?}",
        pack.files.iter().map(|file| &file.path).collect::<Vec<_>>()
    );
    assert!(
        pack.files
            .iter()
            .any(|file| file.path.contains("functions/__bs/task/")
                && file
                    .contents
                    .contains("lib:__bs/async/__bs_m_lib.util.compute")),
        "{:?}",
        pack.files.iter().map(|file| &file.path).collect::<Vec<_>>()
    );
}

const DOCUMENT_SOURCE: &str = r"namespace docasync;
use std.time;
struct Boxed { value: Int }
impl Boxed {
    async fn read(self) -> Int { return self.value; }
    async fn make(value: Int) -> Boxed { return Boxed { value: value }; }
}
async fn work(x: Int) -> Int {
    await wait(1);
    return x;
}
async fn main() {
    let t: Task<Int> = spawn work(1);
    let v = await t;
    await wait_until(v > 0);
    let b = await Boxed::make(v);
    let r = await b.read();
    t.cancel();
}
";

#[test]
#[allow(clippy::too_many_lines)]
fn document_queries_describe_async_task_and_wait_until_syntax() {
    let analysis = analyze_document(DOCUMENT_SOURCE);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let definition = |name: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name)
            .unwrap_or_else(|| unreachable!("missing definition {name}"))
    };
    assert_eq!(definition("work").detail, "async fn work(x: Int) -> Int");
    assert_eq!(definition("main").detail, "async fn main() -> Void");
    assert_eq!(definition("t").detail, "let t: Task<Int>");
    assert_eq!(definition("work").kind, DocumentSymbolKind::Function);

    let wait_until = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.detail.as_deref() == Some("builtin wait_until(condition)"))
        .unwrap_or_else(|| unreachable!("missing wait_until occurrence"));
    assert_eq!(
        &DOCUMENT_SOURCE[wait_until.span.start..wait_until.span.end],
        "wait_until"
    );
    assert!(
        analysis
            .occurrences
            .iter()
            .any(|occurrence| occurrence.detail.as_deref() == Some("builtin type Task")),
        "missing Task occurrence: {:?}",
        analysis.occurrences
    );
    assert!(
        analysis.occurrences.iter().any(|occurrence| {
            occurrence
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("async fn Boxed::read"))
        }),
        "missing async method occurrence: {:?}",
        analysis
            .occurrences
            .iter()
            .map(|occurrence| &occurrence.detail)
            .collect::<Vec<_>>()
    );

    let tokens = semantic_tokens(DOCUMENT_SOURCE);
    let kinds_for = |needle: &str| {
        tokens
            .iter()
            .filter(|token| &DOCUMENT_SOURCE[token.span.start..token.span.end] == needle)
            .map(|token| token.kind)
            .collect::<Vec<_>>()
    };
    assert!(
        kinds_for("async")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Keyword),
        "{:?}",
        kinds_for("async")
    );
    assert_ne!(kinds_for("async"), Vec::<SemanticTokenKind>::new());
    assert!(
        kinds_for("spawn")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Keyword)
    );
    assert_ne!(kinds_for("spawn"), Vec::<SemanticTokenKind>::new());
    assert!(
        kinds_for("Task")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Keyword),
        "{:?}",
        kinds_for("Task")
    );
    assert_ne!(kinds_for("Task"), Vec::<SemanticTokenKind>::new());
    assert!(
        kinds_for("wait_until")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Function),
        "{:?}",
        kinds_for("wait_until")
    );

    let wait_offset = DOCUMENT_SOURCE.find("wait_until(v").unwrap() + "wait_until(".len();
    let wait_help = signature_help(DOCUMENT_SOURCE, wait_offset)
        .unwrap_or_else(|| unreachable!("missing wait_until signature help"));
    assert!(
        wait_help.label.contains("wait_until(condition)"),
        "{}",
        wait_help.label
    );
    let spawn_offset = DOCUMENT_SOURCE.find("spawn work(").unwrap() + "spawn work(".len();
    let spawn_help = signature_help(DOCUMENT_SOURCE, spawn_offset)
        .unwrap_or_else(|| unreachable!("missing spawn signature help"));
    assert_eq!(spawn_help.label, "async fn work(x: Int) -> Int");
    let read_offset = DOCUMENT_SOURCE.find("b.read(").unwrap() + "b.read(".len();
    let read_help = signature_help(DOCUMENT_SOURCE, read_offset)
        .unwrap_or_else(|| unreachable!("missing async method signature help"));
    assert_eq!(read_help.label, "async fn Boxed::read(self) -> Int");
}
