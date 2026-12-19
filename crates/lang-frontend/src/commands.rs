//! Vanilla Minecraft command roots exposed through generated `mc_*` wrappers.
//!
//! The list contains commands that can run from a 1.20.1 data-pack function at
//! permission level 2 and therefore can be useful in compiled data packs. The
//! administrator and server-session commands that require permission level 3
//! or 4, or are not available on a dedicated server, are listed separately for
//! diagnostics.

/// Command roots exposed as `mc_<root>(...)` wrapper calls.
pub const COMMAND_ROOTS: &[&str] = &[
    "advancement",
    "attribute",
    "bossbar",
    "clear",
    "clone",
    "damage",
    "data",
    "datapack",
    "defaultgamemode",
    "difficulty",
    "effect",
    "enchant",
    "execute",
    "experience",
    "fill",
    "fillbiome",
    "forceload",
    "function",
    "gamemode",
    "gamerule",
    "give",
    "help",
    "item",
    "kill",
    "list",
    "locate",
    "loot",
    "me",
    "msg",
    "particle",
    "place",
    "playsound",
    "recipe",
    "reload",
    "return",
    "ride",
    "say",
    "schedule",
    "scoreboard",
    "seed",
    "setblock",
    "setworldspawn",
    "spawnpoint",
    "spectate",
    "spreadplayers",
    "stopsound",
    "summon",
    "tag",
    "team",
    "teammsg",
    "teleport",
    "tell",
    "tellraw",
    "time",
    "title",
    "tm",
    "tp",
    "trigger",
    "w",
    "weather",
    "worldborder",
    "xp",
];

/// Command roots intentionally not exposed to data-pack functions.
pub const UNAVAILABLE_ROOTS: &[&str] = &[
    "ban",
    "ban-ip",
    "banlist",
    "debug",
    "deop",
    "jfr",
    "kick",
    "op",
    "pardon",
    "pardon-ip",
    "perf",
    "publish",
    "save-all",
    "save-off",
    "save-on",
    "setidletimeout",
    "stop",
    "whitelist",
];

/// Returns the command root encoded in a `mc_<root>` function name.
#[must_use]
pub fn wrapper_root(function_name: &str) -> Option<&str> {
    function_name.strip_prefix("mc_")
}

/// Returns whether a command root can be used from a 1.20.1 data-pack function.
#[must_use]
pub fn is_data_pack_command(root: &str) -> bool {
    COMMAND_ROOTS.contains(&root)
}

/// Returns whether a command root is known but deliberately unavailable.
#[must_use]
pub fn is_unavailable_command(root: &str) -> bool {
    UNAVAILABLE_ROOTS.contains(&root)
}

/// Returns the wrapper function names in stable order.
pub fn wrapper_names() -> impl Iterator<Item = String> {
    COMMAND_ROOTS.iter().map(|root| format!("mc_{root}"))
}

#[cfg(test)]
mod tests {
    use super::{COMMAND_ROOTS, UNAVAILABLE_ROOTS, is_unavailable_command, wrapper_root};

    #[test]
    fn command_roots_are_sorted_unique_and_valid_identifiers() {
        assert!(COMMAND_ROOTS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(UNAVAILABLE_ROOTS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(COMMAND_ROOTS.iter().all(|root| {
            !root.is_empty()
                && root
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        }));
        assert!(
            COMMAND_ROOTS
                .iter()
                .all(|root| !is_unavailable_command(root))
        );
    }

    #[test]
    fn wrapper_names_expose_the_command_root() {
        assert_eq!(wrapper_root("mc_time"), Some("time"));
        assert_eq!(wrapper_root("mc_return"), Some("return"));
        assert_eq!(wrapper_root("tellraw"), None);
    }
}
