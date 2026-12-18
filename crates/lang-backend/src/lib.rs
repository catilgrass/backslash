#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! v0.1 lowers a linear IR program into the smallest practical Minecraft Java
//! Edition 1.20.1 data pack. All names are derived from the validated namespace;
//! generated files never contain timestamps or environment-dependent text.

use ir::{Block, Operation, Program, Terminator};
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
    /// Data-pack namespace.
    pub namespace: String,
    /// Generated files in deterministic order.
    pub files: Vec<Artifact>,
    /// Pack-relative path of the main function file.
    pub entry: String,
}

/// Lowers and renders a validated IR program.
///
/// # Panics
///
/// Panics only for structurally invalid IR that bypassed [`Program::validate`].
/// v0.1 lowering always produces valid linear programs. Callers should call
/// `validate` first; this function does not read files or external state.
#[must_use]
pub fn emit(program: &Program) -> Pack {
    let namespace = program.namespace.as_str();
    let objective = format!("bs.{namespace}.state");
    let main_path = format!("data/{namespace}/functions/main.mcfunction");
    let mut files = vec![Artifact {
        path: "pack.mcmeta".to_owned(),
        contents: pack_meta(namespace),
    }];

    if program.is_coroutine() {
        let mut main_lines = vec![
            format!("execute unless score #main.state {objective} matches 0 run return 0"),
            format!("scoreboard players set #main.state {objective} -1"),
        ];
        let entry = program.entry();
        append_operations(&mut main_lines, &entry.operations);
        append_terminator(&mut main_lines, entry, &objective);
        files.push(file(&main_path, lines_to_text(&main_lines)));
        files.push(file(
            &format!("data/{namespace}/functions/__bs/init.mcfunction"),
            lines_to_text(&init_lines(&objective)),
        ));
        files.push(file(
            &format!("data/{namespace}/functions/__bs/runtime.mcfunction"),
            lines_to_text(&runtime_lines(program, &objective, namespace)),
        ));
        for (index, block) in program.blocks.iter().enumerate().skip(1) {
            let mut lines = Vec::new();
            append_operations(&mut lines, &block.operations);
            append_terminator(&mut lines, block, &objective);
            files.push(file(
                &format!("data/{namespace}/functions/__bs/state/main/{index}.mcfunction"),
                lines_to_text(&lines),
            ));
        }
        files.push(file(
            "data/minecraft/tags/functions/load.json",
            tag_json(&format!("{namespace}:__bs/init")),
        ));
        files.push(file(
            "data/minecraft/tags/functions/tick.json",
            tag_json(&format!("{namespace}:__bs/runtime")),
        ));
    } else {
        let mut lines = Vec::new();
        append_operations(&mut lines, &program.entry().operations);
        // A non-coroutine program has only the entry block. Any other blocks in
        // hand-written IR are unreachable and are not emitted.
        files.push(file(&main_path, lines_to_text(&lines)));
    }

    Pack {
        namespace: namespace.to_owned(),
        files,
        entry: main_path,
    }
}

/// Returns whether `ticks` is in the v0.1 wait range.
#[must_use]
pub const fn is_valid_wait(ticks: u32) -> bool {
    ticks >= 1 && ticks <= MAX_TICKS
}

fn pack_meta(namespace: &str) -> String {
    format!(
        "{{\n  \"pack\": {{\n    \"pack_format\": {PACK_FORMAT},\n    \"description\": \"{PACK_DESCRIPTION}: {namespace}\"\n  }}\n}}\n"
    )
}

fn tag_json(function_id: &str) -> String {
    format!("{{\"values\":[\"{function_id}\"]}}\n")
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

fn runtime_lines(program: &Program, objective: &str, namespace: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "execute store result score #bs.now {objective} run time query gametime"
    )];
    for index in 1..program.blocks.len() {
        lines.push(format!(
            "execute if score #main.state {objective} matches {index} if score #main.due {objective} <= #bs.now {objective} run function {namespace}:__bs/state/main/{index}"
        ));
    }
    lines
}

fn append_operations(lines: &mut Vec<String>, operations: &[Operation]) {
    for operation in operations {
        match operation {
            Operation::Tellraw { selector, text } => {
                lines.push(format!(
                    "tellraw {selector} {{\"text\":{}}}",
                    json_string(text)
                ));
            }
            Operation::Raw { command } => lines.push(command.clone()),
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
