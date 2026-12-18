#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! v0.1 lowers linear IR functions into the smallest practical Minecraft Java
//! Edition 1.20.1 data pack. All names are derived from validated namespaces
//! and function names; generated files never contain timestamps or
//! environment-dependent text.

use ir::{Block, Function, Operation, Program, Terminator};
use std::fmt::Write as _;

const PACK_FORMAT: u32 = 15;
const PACK_DESCRIPTION: &str = "backslash data pack";
const MAX_TICKS: u32 = 1_000_000;

/// One generated file, keyed by a slash-separated path relative to the pack root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Artifact {
    /// Pack-relative output path.
    pub path: String,
    /// Complete UTF-8 file contents.
    pub contents: String,
}

/// In-memory data pack produced by the backend.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pack {
    /// Data-pack namespace of the root source file.
    pub namespace: String,
    /// All namespaces included in this pack, in source order.
    pub namespaces: Vec<String>,
    /// Generated files in deterministic order.
    pub files: Vec<Artifact>,
    /// Pack-relative path of the root main function file.
    pub entry: String,
}

/// Lowers and renders one validated IR program.
///
/// # Panics
///
/// Panics only for structurally invalid IR that bypassed [`Program::validate`].
/// Callers should call `validate` first; this function does not read files or
/// external state.
#[must_use]
pub fn emit(program: &Program) -> Pack {
    emit_many(std::slice::from_ref(program))
}

/// Lowers and renders all included namespace programs into one data pack.
///
/// `main` is always exported as the namespace entry. Other functions are
/// exported at `namespace:name` only when marked `pub`; private functions live
/// under `namespace:__bs/internal/name`. An empty program list yields an empty
/// pack and is rejected earlier by the analyzer.
#[must_use]
pub fn emit_many(programs: &[Program]) -> Pack {
    let Some(first) = programs.first() else {
        return Pack {
            namespace: String::new(),
            namespaces: Vec::new(),
            files: Vec::new(),
            entry: String::new(),
        };
    };
    let mut files = vec![Artifact {
        path: "pack.mcmeta".to_owned(),
        contents: pack_meta(&first.namespace),
    }];
    let mut namespaces = Vec::new();
    let mut load = Vec::new();
    let mut tick = Vec::new();
    let mut entry = String::new();
    for program in programs {
        namespaces.push(program.namespace.clone());
        if program.namespace == first.namespace {
            entry = function_path(&program.namespace, program.main_function());
        }
        emit_namespace(program, &mut files, &mut load, &mut tick);
    }
    if !load.is_empty() {
        files.push(file(
            "data/minecraft/tags/functions/load.json",
            tag_json(&load),
        ));
    }
    if !tick.is_empty() {
        files.push(file(
            "data/minecraft/tags/functions/tick.json",
            tag_json(&tick),
        ));
    }
    Pack {
        namespace: first.namespace.clone(),
        namespaces,
        files,
        entry,
    }
}

/// Returns whether `ticks` is in the v0.1 wait range.
#[must_use]
pub const fn is_valid_wait(ticks: u32) -> bool {
    ticks >= 1 && ticks <= MAX_TICKS
}

fn emit_namespace(
    program: &Program,
    files: &mut Vec<Artifact>,
    load: &mut Vec<String>,
    tick: &mut Vec<String>,
) {
    let namespace = program.namespace.as_str();
    let objective = format!("bs.{namespace}.state");
    let main = program.main_function();
    let coroutine = main.is_coroutine();
    for function in &program.functions {
        let path = function_path(namespace, function);
        let is_main = function.name == "main";
        if is_main && coroutine {
            let mut main_lines = vec![
                format!("execute unless score #main.state {objective} matches 0 run return 0"),
                format!("scoreboard players set #main.state {objective} -1"),
            ];
            append_operations(&mut main_lines, program, &function.entry().operations);
            append_terminator(&mut main_lines, function.entry(), &objective);
            files.push(file(&path, lines_to_text(&main_lines)));
            files.push(file(
                &format!("data/{namespace}/functions/__bs/init.mcfunction"),
                lines_to_text(&init_lines(&objective)),
            ));
            files.push(file(
                &format!("data/{namespace}/functions/__bs/runtime.mcfunction"),
                lines_to_text(&runtime_lines(function, &objective, namespace)),
            ));
            for (index, block) in function.blocks.iter().enumerate().skip(1) {
                let mut lines = Vec::new();
                append_operations(&mut lines, program, &block.operations);
                append_terminator(&mut lines, block, &objective);
                files.push(file(
                    &format!("data/{namespace}/functions/__bs/state/main/{index}.mcfunction"),
                    lines_to_text(&lines),
                ));
            }
            load.push(format!("{namespace}:__bs/init"));
            tick.push(format!("{namespace}:__bs/runtime"));
        } else {
            let mut lines = Vec::new();
            append_operations(&mut lines, program, &function.entry().operations);
            files.push(file(&path, lines_to_text(&lines)));
        }
    }
}

/// Pack-relative path of a function file.
fn function_path(namespace: &str, function: &Function) -> String {
    let name = if function.name == "main" || function.public {
        function.name.clone()
    } else {
        format!("__bs/internal/{}", function.name)
    };
    format!("data/{namespace}/functions/{name}.mcfunction")
}

/// Minecraft function id of a function.
fn function_id(namespace: &str, function: &Function) -> String {
    let name = if function.name == "main" || function.public {
        function.name.clone()
    } else {
        format!("__bs/internal/{}", function.name)
    };
    format!("{namespace}:{name}")
}

fn pack_meta(namespace: &str) -> String {
    format!(
        "{{\n  \"pack\": {{\n    \"pack_format\": {PACK_FORMAT},\n    \"description\": \"{PACK_DESCRIPTION}: {namespace}\"\n  }}\n}}\n"
    )
}

fn tag_json(values: &[String]) -> String {
    let values = values
        .iter()
        .map(|value| format!("\"{value}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"values\":[{values}]}}\n")
}

fn file(path: &str, contents: String) -> Artifact {
    Artifact {
        path: path.to_owned(),
        contents,
    }
}

fn lines_to_text(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn init_lines(objective: &str) -> [String; 3] {
    [
        format!("scoreboard objectives add {objective} dummy"),
        format!("scoreboard players set #main.state {objective} 0"),
        format!("scoreboard players set #main.due {objective} 0"),
    ]
}

fn runtime_lines(main: &Function, objective: &str, namespace: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "execute store result score #bs.now {objective} run time query gametime"
    )];
    for index in 1..main.blocks.len() {
        lines.push(format!(
            "execute if score #main.state {objective} matches {index} if score #main.due {objective} <= #bs.now {objective} run function {namespace}:__bs/state/main/{index}"
        ));
    }
    lines
}

fn append_operations(lines: &mut Vec<String>, program: &Program, operations: &[Operation]) {
    for operation in operations {
        match operation {
            Operation::Tellraw { selector, text } => {
                lines.push(format!(
                    "tellraw {selector} {{\"text\":{}}}",
                    json_string(text)
                ));
            }
            Operation::Raw { command } => lines.push(command.clone()),
            Operation::Call { function } => {
                if let Some(target) = program
                    .functions
                    .iter()
                    .find(|candidate| &candidate.name == function)
                {
                    lines.push(format!(
                        "function {}",
                        function_id(&program.namespace, target)
                    ));
                }
            }
        }
    }
}

fn append_terminator(lines: &mut Vec<String>, block: &Block, objective: &str) {
    match block.terminator {
        Terminator::Return => {
            lines.push(format!("scoreboard players set #main.state {objective} 0"));
            lines.push(format!("scoreboard players set #main.due {objective} 0"));
        }
        Terminator::Suspend { ticks, next } => {
            append_suspend(lines, objective, ticks, next);
        }
    }
}

fn append_suspend(lines: &mut Vec<String>, objective: &str, ticks: u32, next: usize) {
    let latest_start = 2_147_483_647_u32.saturating_sub(ticks);
    let valid_range = format!("0..{latest_start}");
    lines.push(format!(
        "execute store result score #bs.now {objective} run time query gametime"
    ));
    lines.push(format!(
        "execute unless score #bs.now {objective} matches {valid_range} run scoreboard players set #main.state {objective} 0"
    ));
    lines.push(format!(
        "execute unless score #bs.now {objective} matches {valid_range} run scoreboard players set #main.due {objective} 0"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players operation #main.due {objective} = #bs.now {objective}"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players add #main.due {objective} {ticks}"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players set #main.state {objective} {next}"
    ));
}

fn json_string(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if other.is_control() => {
                let _ = write!(&mut output, "\\u{:04x}", u32::from(other));
            }
            other => output.push(other),
        }
    }
    output.push('"');
    output
}
