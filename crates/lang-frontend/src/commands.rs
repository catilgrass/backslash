//! Vanilla Minecraft command roots exposed through generated `mc_*` wrappers.
//!
//! Each backend profile owns the roots that can run from one of its data-pack
//! functions. The helpers here only interpret those profile records.

use mc_profile::CommandProfile;

/// Returns the command root encoded in a `mc_<root>` function name.
#[must_use]
pub fn wrapper_root(function_name: &str) -> Option<&str> {
    function_name.strip_prefix("mc_")
}

/// Returns whether a command root is exposed by the selected backend.
#[must_use]
pub fn is_data_pack_command(commands: &CommandProfile, root: &str) -> bool {
    commands.exposed_roots.contains(&root)
}

/// Returns whether a command root is known but deliberately unavailable.
#[must_use]
pub fn is_unavailable_command(commands: &CommandProfile, root: &str) -> bool {
    commands.unavailable_roots.contains(&root)
}

/// Returns the wrapper function names for the selected backend in stable order.
pub fn wrapper_names(commands: &CommandProfile) -> impl Iterator<Item = String> + '_ {
    commands
        .exposed_roots
        .iter()
        .map(|root| format!("mc_{root}"))
}

#[cfg(test)]
mod tests {
    use super::wrapper_root;

    #[test]
    fn wrapper_names_expose_the_command_root() {
        assert_eq!(wrapper_root("mc_time"), Some("time"));
        assert_eq!(wrapper_root("mc_return"), Some("return"));
        assert_eq!(wrapper_root("tellraw"), None);
    }
}
