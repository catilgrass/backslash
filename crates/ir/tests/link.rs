//! IR bundle validation and link-time structure tests.

use ir::{Block, Function, Hook, Operation, Program, Terminator, validate_bundle};
use std::collections::{BTreeMap, BTreeSet};

fn function(name: &str, public: bool) -> Function {
    Function {
        name: name.to_owned(),
        public_name: None,
        overload_group: None,
        public,
        is_async: false,
        local_count: 0,
        parameter_count: 0,
        parameter_types: Vec::new(),
        anchor_count: 0,
        return_type: None,
        local_types: Vec::new(),
        blocks: vec![Block {
            operations: Vec::new(),
            terminator: Terminator::Return,
        }],
    }
}

fn program(namespace: &str, functions: Vec<Function>, hooks: Vec<Hook>) -> Program {
    Program {
        namespace: namespace.to_owned(),
        functions,
        hooks,
        entity_score_keys: BTreeSet::new(),
        location_score_keys: BTreeSet::new(),
        global_score_keys: BTreeSet::new(),
        predicate_conditions: Vec::new(),
        structs: BTreeMap::new(),
    }
}

fn hook() -> Hook {
    Hook {
        event: "tick".to_owned(),
        period: 20,
        block_filter: None,
        dimension_filter: None,
        stat: None,
        payloads: Vec::new(),
        states: Vec::new(),
        function: function("__bs_hook_0", false),
    }
}

fn assert_error(programs: &[Program], expected: &str) {
    let error = validate_bundle(programs).expect_err("the bundle should be rejected");
    assert!(
        error.message.contains(expected),
        "expected `{expected}` in `{}`",
        error.message
    );
}

#[test]
fn rejects_empty_bundles() {
    assert_error(&[], "at least one program");
}

#[test]
fn accepts_legacy_independent_programs_with_shared_function_names() {
    let programs = [
        program("first", vec![function("main", false)], Vec::new()),
        program("second", vec![function("main", false)], Vec::new()),
    ];
    validate_bundle(&programs).expect("legacy independent bundles remain valid");
}

#[test]
fn accepts_a_root_program_with_module_programs_without_main() {
    let programs = [
        program("app", vec![function("main", false)], Vec::new()),
        program(
            "lib",
            vec![function("__bs_m_lib.util.entry", false)],
            Vec::new(),
        ),
    ];
    validate_bundle(&programs).expect("a root plus module namespaces is valid");
}

#[test]
fn rejects_missing_and_misplaced_main_in_module_bundles() {
    assert_error(
        &[
            program("app", vec![function("helper", false)], Vec::new()),
            program("lib", vec![function("module", false)], Vec::new()),
        ],
        "exactly one main function",
    );
    assert_error(
        &[
            program("app", vec![function("helper", false)], Vec::new()),
            program("lib", vec![function("main", false)], Vec::new()),
            program("other", vec![function("module", false)], Vec::new()),
        ],
        "first program in a module bundle",
    );
    assert_error(
        &[
            program("app", vec![function("main", false)], Vec::new()),
            program("lib", vec![function("main", false)], Vec::new()),
            program("other", vec![function("module", false)], Vec::new()),
        ],
        "exactly one main function",
    );
}

#[test]
fn rejects_hooks_outside_the_root_program() {
    let programs = [
        program("app", vec![function("main", false)], Vec::new()),
        program("lib", vec![function("module", false)], vec![hook()]),
    ];
    assert_error(
        &programs,
        "only the first program in a module bundle may declare hooks",
    );
}

#[test]
fn validates_cross_namespace_call_targets() {
    let mut caller = function("main", false);
    caller.blocks[0].operations.push(Operation::Call {
        function: "missing".to_owned(),
        namespace: "lib".to_owned(),
        public_name: None,
        arguments: Vec::new(),
    });
    assert_error(
        &[
            program("app", vec![caller.clone()], Vec::new()),
            program(
                "lib",
                vec![function("__bs_m_lib.util.present", false)],
                Vec::new(),
            ),
        ],
        "unknown function `missing` in namespace `lib`",
    );

    caller.blocks[0].operations[0] = Operation::Call {
        function: "__bs_m_lib.util.present".to_owned(),
        namespace: "lib".to_owned(),
        public_name: None,
        arguments: Vec::new(),
    };
    validate_bundle(&[
        program("app", vec![caller], Vec::new()),
        program(
            "lib",
            vec![function("__bs_m_lib.util.present", false)],
            Vec::new(),
        ),
    ])
    .expect("a resolved cross-namespace call is valid");
}
