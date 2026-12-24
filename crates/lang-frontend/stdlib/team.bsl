namespace std;

export ensure;
export join;
export leave;
export set_collision_rule;
export show_friendly_invisibles;
export hide_friendly_invisibles;

// Creates the team when missing and applies the standard collision and
// friendly-invisibility settings. Repeating it is harmless.
fn ensure(name: Text) {
    mc_team("add", name);
    mc_team("modify", name, "collisionRule", "never");
    mc_team("modify", name, "seeFriendlyInvisibles", "false");
}

fn join(name: Text, target: Selector) {
    mc_team("join", name, target);
}

fn leave(target: Selector) {
    mc_team("leave", target);
}

// Rule values are `always`, `never`, `pushOtherTeams`, or `pushOwnTeam`.
fn set_collision_rule(name: Text, rule: Text) {
    mc_team("modify", name, "collisionRule", rule);
}

fn show_friendly_invisibles(name: Text) {
    mc_team("modify", name, "seeFriendlyInvisibles", "true");
}

fn hide_friendly_invisibles(name: Text) {
    mc_team("modify", name, "seeFriendlyInvisibles", "false");
}
