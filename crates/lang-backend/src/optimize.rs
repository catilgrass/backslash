//! Target-level optimization passes over emitted data-pack artifacts.
//!
//! The pass only rewrites generated block and coroutine-state functions. Entry
//! functions, hook dispatchers, user functions, and tag/advancement resources
//! are kept untouched so external callers and data-pack metadata stay stable.

use crate::Pack;
use std::collections::{BTreeMap, BTreeSet};

const MAX_ROUNDS: usize = 128;
const GENERATED_PREFIXES: [&str; 2] = ["__bs/blocks/", "__bs/state/"];

/// Applies the target-level cleanup passes to an emitted pack.
pub fn optimize_pack(pack: &mut Pack, raw_functions: &BTreeSet<String>) {
    let functions = mc_profile::profile(pack.profile).layout.functions;
    let mut lines_by_file: Vec<Vec<String>> = pack
        .files
        .iter()
        .map(|artifact| {
            if artifact.path.ends_with(".mcfunction") {
                artifact
                    .contents
                    .lines()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            }
        })
        .collect();
    let (function_ids, generated_ids) = collect_functions(pack, raw_functions, functions);
    let mut removed = BTreeSet::new();
    for _ in 0..MAX_ROUNDS {
        let mut changed = false;
        changed |= flatten_aliases(
            &function_ids,
            &generated_ids,
            &mut lines_by_file,
            &mut removed,
        );
        changed |= inline_single_line_functions(
            &function_ids,
            &generated_ids,
            &mut lines_by_file,
            &mut removed,
        );
        changed |= drop_calls_to_empty(
            &function_ids,
            &generated_ids,
            &mut lines_by_file,
            &mut removed,
        );
        changed |= remove_unreferenced_generated(
            &function_ids,
            &generated_ids,
            &mut lines_by_file,
            &mut removed,
        );
        if !changed {
            break;
        }
    }
    peephole_lines(&function_ids, &generated_ids, &mut lines_by_file);
    for (index, artifact) in pack.files.iter_mut().enumerate() {
        if artifact.path.ends_with(".mcfunction") {
            let lines = &lines_by_file[index];
            if lines.is_empty() {
                artifact.contents.clear();
            } else {
                artifact.contents = format!("{}\n", lines.join("\n"));
            }
        }
    }
    let mut index = 0;
    pack.files.retain(|_| {
        let keep = !removed.contains(&index);
        index += 1;
        keep
    });
}

fn collect_functions(
    pack: &Pack,
    raw_functions: &BTreeSet<String>,
    functions: &str,
) -> (BTreeMap<String, usize>, BTreeSet<String>) {
    let mut function_ids = BTreeMap::new();
    let mut generated_ids = BTreeSet::new();
    for (index, artifact) in pack.files.iter().enumerate() {
        if !artifact.path.ends_with(".mcfunction") {
            continue;
        }
        let Some(id) = function_id_from_path(&artifact.path, functions) else {
            continue;
        };
        if is_generated_id(&id) && !raw_function_owns_id(&id, raw_functions) {
            generated_ids.insert(id.clone());
        }
        function_ids.insert(id, index);
    }
    (function_ids, generated_ids)
}

fn raw_function_owns_id(id: &str, raw_functions: &BTreeSet<String>) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    if let Some(rest) = path.strip_prefix("__bs/blocks/") {
        if let Some((name, _index)) = rest.rsplit_once('/') {
            return raw_functions.contains(&format!("{namespace}:{name}"));
        }
    } else if path.starts_with("__bs/state/main/") {
        return raw_functions.contains(&format!("{namespace}:main"));
    }
    false
}

fn function_id_from_path(path: &str, functions: &str) -> Option<String> {
    let rest = path.strip_prefix("data/")?;
    let mut segments = rest.splitn(3, '/');
    let namespace = segments.next()?;
    let directory = segments.next()?;
    if directory != functions {
        return None;
    }
    let file = segments.next()?;
    let relative = file.strip_suffix(".mcfunction")?;
    Some(format!("{namespace}:{relative}"))
}

fn is_generated_id(id: &str) -> bool {
    let Some((_namespace, path)) = id.split_once(':') else {
        return false;
    };
    GENERATED_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

enum CallShape<'a> {
    Bare,
    Prefixed(&'a str),
}

struct CallLine<'a> {
    shape: CallShape<'a>,
    id: &'a str,
}

fn parse_call_line(line: &str) -> Option<CallLine<'_>> {
    if let Some(id) = line.strip_prefix("function ")
        && !id.is_empty()
        && !id.chars().any(char::is_whitespace)
    {
        return Some(CallLine {
            shape: CallShape::Bare,
            id,
        });
    }
    let marker = " run function ";
    let (prefix, id) = line.rsplit_once(marker)?;
    if prefix.starts_with("execute ") && !id.is_empty() && !id.chars().any(char::is_whitespace) {
        return Some(CallLine {
            shape: CallShape::Prefixed(prefix),
            id,
        });
    }
    None
}

fn replace_function_id(line: &str, from: &str, to: &str) -> Option<String> {
    let call = parse_call_line(line)?;
    if call.id != from {
        return None;
    }
    Some(match call.shape {
        CallShape::Bare => format!("function {to}"),
        CallShape::Prefixed(prefix) => format!("{prefix} run function {to}"),
    })
}

fn flatten_aliases(
    function_ids: &BTreeMap<String, usize>,
    generated_ids: &BTreeSet<String>,
    lines_by_file: &mut [Vec<String>],
    removed: &mut BTreeSet<usize>,
) -> bool {
    let mut changed = false;
    for id in generated_ids {
        let Some(&index) = function_ids.get(id) else {
            continue;
        };
        if removed.contains(&index) {
            continue;
        }
        let target = {
            let lines = &lines_by_file[index];
            if lines.len() != 1 {
                continue;
            }
            let Some(call) = parse_call_line(&lines[0]) else {
                continue;
            };
            if !matches!(call.shape, CallShape::Bare) || call.id == id {
                continue;
            }
            call.id.to_owned()
        };
        for lines in lines_by_file.iter_mut() {
            for line in lines.iter_mut() {
                if let Some(rewritten) = replace_function_id(line, id, &target) {
                    *line = rewritten;
                }
            }
        }
        lines_by_file[index].clear();
        removed.insert(index);
        changed = true;
    }
    changed
}

fn inline_single_line_functions(
    function_ids: &BTreeMap<String, usize>,
    generated_ids: &BTreeSet<String>,
    lines_by_file: &mut [Vec<String>],
    removed: &mut BTreeSet<usize>,
) -> bool {
    let mut changed = false;
    for id in generated_ids {
        let Some(&index) = function_ids.get(id) else {
            continue;
        };
        if removed.contains(&index) {
            continue;
        }
        let body = lines_by_file[index].clone();
        if body.len() != 1 {
            continue;
        }
        let body_line = &body[0];
        if body_line.split_whitespace().any(|word| word == "return") {
            continue;
        }
        if let Some(call) = parse_call_line(body_line)
            && call.id == id
        {
            continue;
        }
        // Every textual mention must be a parseable call site before the body
        // can be distributed into all of its callers.
        let mut occurrences = 0_usize;
        let mut parseable = 0_usize;
        for lines in lines_by_file.iter() {
            for line in lines {
                if line.split_whitespace().any(|word| word == id.as_str()) {
                    occurrences += 1;
                    if parse_call_line(line).is_some_and(|call| call.id == id.as_str()) {
                        parseable += 1;
                    }
                }
            }
        }
        if occurrences == 0 || occurrences != parseable {
            continue;
        }
        let mut old_bytes = body_line.len() + 1;
        let mut new_bytes = 0_usize;
        for lines in lines_by_file.iter() {
            for line in lines {
                let Some(call) = parse_call_line(line) else {
                    continue;
                };
                if call.id != id.as_str() {
                    continue;
                }
                old_bytes += line.len() + 1;
                new_bytes += inline_line(&call, body_line).len() + 1;
            }
        }
        // Distribute one-line bodies only when the pack does not grow in bytes;
        // large bodies shared by many branch paths stay in their own function.
        if new_bytes > old_bytes {
            continue;
        }
        for lines in lines_by_file.iter_mut() {
            for line in lines.iter_mut() {
                let Some(call) = parse_call_line(line) else {
                    continue;
                };
                if call.id != id.as_str() {
                    continue;
                }
                *line = inline_line(&call, body_line);
            }
        }
        lines_by_file[index].clear();
        removed.insert(index);
        changed = true;
    }
    changed
}

fn inline_line(call: &CallLine<'_>, body_line: &str) -> String {
    match call.shape {
        CallShape::Bare => body_line.to_owned(),
        CallShape::Prefixed(prefix) => body_line.strip_prefix("execute ").map_or_else(
            || format!("{prefix} run {body_line}"),
            |rest| format!("{prefix} {rest}"),
        ),
    }
}

fn drop_calls_to_empty(
    function_ids: &BTreeMap<String, usize>,
    generated_ids: &BTreeSet<String>,
    lines_by_file: &mut [Vec<String>],
    removed: &mut BTreeSet<usize>,
) -> bool {
    let empty_ids: BTreeSet<String> = generated_ids
        .iter()
        .filter(|id| {
            function_ids
                .get(*id)
                .is_some_and(|index| !removed.contains(index) && lines_by_file[*index].is_empty())
        })
        .cloned()
        .collect();
    if empty_ids.is_empty() {
        return false;
    }
    let mut changed = false;
    for lines in lines_by_file.iter_mut() {
        let before = lines.len();
        lines.retain(|line| {
            let Some(call) = parse_call_line(line) else {
                return true;
            };
            !empty_ids.contains(call.id)
        });
        changed |= lines.len() != before;
    }
    for id in &empty_ids {
        if let Some(&index) = function_ids.get(id)
            && !removed.contains(&index)
            && lines_by_file[index].is_empty()
        {
            lines_by_file[index].clear();
            removed.insert(index);
            changed = true;
        }
    }
    changed
}

fn remove_unreferenced_generated(
    function_ids: &BTreeMap<String, usize>,
    generated_ids: &BTreeSet<String>,
    lines_by_file: &mut [Vec<String>],
    removed: &mut BTreeSet<usize>,
) -> bool {
    let mut referenced = BTreeSet::new();
    for lines in &*lines_by_file {
        for line in lines {
            if let Some(call) = parse_call_line(line) {
                referenced.insert(call.id.to_owned());
            }
        }
    }
    let mut changed = false;
    for id in generated_ids {
        if referenced.contains(id) {
            continue;
        }
        if let Some(&index) = function_ids.get(id)
            && removed.insert(index)
        {
            lines_by_file[index].clear();
            changed = true;
        }
    }
    changed
}

fn peephole_lines(
    function_ids: &BTreeMap<String, usize>,
    generated_ids: &BTreeSet<String>,
    lines_by_file: &mut [Vec<String>],
) {
    let generated_indices: BTreeSet<usize> = function_ids
        .iter()
        .filter(|(id, _)| generated_ids.contains(*id))
        .map(|(_, index)| *index)
        .collect();
    for index in generated_indices {
        let Some(lines) = lines_by_file.get_mut(index) else {
            continue;
        };
        lines.retain(|line| !is_self_copy(line));
    }
}

fn is_self_copy(line: &str) -> bool {
    let tokens = line.split_whitespace().collect::<Vec<_>>();
    tokens.len() == 8
        && tokens[0] == "scoreboard"
        && tokens[1] == "players"
        && tokens[2] == "operation"
        && tokens[5] == "="
        && tokens[3] == tokens[6]
        && tokens[4] == tokens[7]
}

#[cfg(test)]
mod tests {
    use super::function_id_from_path;

    #[test]
    fn function_paths_use_the_profile_function_directory() {
        assert_eq!(
            function_id_from_path("data/demo/function/main.mcfunction", "function"),
            Some("demo:main".to_owned())
        );
        assert_eq!(
            function_id_from_path("data/demo/functions/main.mcfunction", "functions"),
            Some("demo:main".to_owned())
        );
        assert_eq!(
            function_id_from_path("data/demo/functions/main.mcfunction", "function"),
            None
        );
        assert_eq!(
            function_id_from_path("data/demo/function/main.mcfunction", "functions"),
            None
        );
    }
}
