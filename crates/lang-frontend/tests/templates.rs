//! Template function analysis and argument checking.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so this allow is test-only.
#![allow(clippy::assert_is_empty)]

use lang_frontend::{
    ProfileId, SourceAnalysis, analyze_source, analyze_source_with_profile, codes,
};

fn diagnostic_codes(source: &str) -> Vec<&'static str> {
    analyze_source(source)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn function_names(result: SourceAnalysis) -> Vec<String> {
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("an analyzed source has a program"))
        .functions
        .into_iter()
        .map(|function| function.name)
        .collect()
}

#[test]
fn templates_are_specialized_and_not_emitted_as_source_functions() {
    let source = r#"
namespace templates;
use std.exe;

fn announce(target: Selector, message: Text, ignored: const Int) {
    tellraw(target, message);
}

fn scaled(value: Int, factor: const Int) -> Int {
    return value * factor;
}

fn main() {
    announce(@a, "hello", 3);
    let result = scaled(2, 5);
}
"#;
    let names = function_names(analyze_source(source));
    assert!(!names.iter().any(|name| name == "announce"));
    assert!(!names.iter().any(|name| name == "scaled"));
    assert!(
        names.iter().any(|name| name.starts_with("__bs_tpl_")),
        "{names:?}"
    );
}

#[test]
fn expression_calls_accept_compile_time_selector_arguments() {
    let source = r"
namespace tplsel;

fn count_targets(target: Selector) -> Int {
    return entity_count(target);
}

fn main() {
    let count = count_targets(@a);
}
";
    assert!(analyze_source(source).diagnostics.is_empty());
}

#[test]
fn templates_resolve_selector_arguments_from_hook_bindings() {
    let source = r#"
namespace tplhook;
use std.exe;

fn announce(target: Selector, message: Text) {
    tellraw(target, message);
}

hook player.hurt(player, _) {
    announce(player, "hurt");
}

fn main() {
}
"#;
    let result = analyze_source_with_profile(source, ProfileId::default());
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn compile_time_constants_feed_template_arguments() {
    let source = r#"
namespace tplconst;
use std.exe;

const ALL = @a;
const GREETING = "hello";
const COUNT = 3;

fn announce(target: Selector, message: Text, count: const Int) {
    tellraw(target, message);
}

fn scaled(value: Int, factor: const Int) -> Int {
    return value * factor;
}

fn main() {
    announce(ALL, GREETING, COUNT);
    let result = scaled(2, COUNT);
}
"#;
    assert!(analyze_source(source).diagnostics.is_empty());
}

#[test]
fn pub_templates_are_rejected() {
    let source = "
namespace tplpub;
pub fn announce(value: const Int) {
}
fn main() {
}";
    assert_eq!(diagnostic_codes(source), vec![codes::UNSUPPORTED]);
}

#[test]
fn recursive_template_instantiations_are_rejected() {
    let source = "
namespace tplrec;
fn recurse(value: const Int) {
    recurse(value);
}
fn main() {
    recurse(1);
}";
    assert_eq!(diagnostic_codes(source), vec![codes::RECURSION]);
}

#[test]
fn unused_recursive_templates_are_rejected() {
    let source = "
namespace tplrecunused;
fn recurse(value: const Int) {
    recurse(value);
}
fn main() {
}";
    assert_eq!(diagnostic_codes(source), vec![codes::RECURSION]);
}

#[test]
fn unused_expression_recursion_in_templates_is_rejected() {
    let source = "
namespace tplrecexpr;
fn recurse(value: const Int) -> Int {
    return recurse(value);
}
fn main() {
}";
    assert_eq!(diagnostic_codes(source), vec![codes::RECURSION]);
}

#[test]
fn templates_containing_await_are_rejected_without_instantiation() {
    let source = "
namespace tplawait;
use std.time;
fn pause(ticks: const Int) {
    await wait(ticks);
}
fn main() {
}";
    assert_eq!(diagnostic_codes(source), vec![codes::INVALID_AWAIT]);
}

#[test]
fn template_calls_check_arity_and_argument_kinds() {
    let source = "
namespace tplargs;
fn int_parameter(value: const Int) {
}
fn text_parameter(message: Text) {
}
fn main() {
    int_parameter();
    text_parameter(@a);
}";
    let diagnostics = diagnostic_codes(source);
    assert!(
        diagnostics.contains(&codes::INVALID_CALL),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics.contains(&codes::INVALID_ARGUMENT),
        "{diagnostics:?}"
    );
}
