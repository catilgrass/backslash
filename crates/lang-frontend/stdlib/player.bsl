namespace std;

export set_gamemode;
export add_experience;
export add_levels;
export set_experience;
export set_levels;
export show_title;
export show_subtitle;
export show_actionbar;
export clear_title;
export reset_title;
export set_title_times;

// `mode` is `survival`, `creative`, `adventure`, or `spectator`.
fn set_gamemode(target: Selector, mode: Text) {
    mc_gamemode(mode, target);
}

fn add_experience(target: Selector, points: const Int) {
    mc_experience("add", target, points);
}

fn add_levels(target: Selector, levels: const Int) {
    mc_experience("add", target, levels, "levels");
}

fn set_experience(target: Selector, points: const Int) {
    mc_experience("set", target, points);
}

fn set_levels(target: Selector, levels: const Int) {
    mc_experience("set", target, levels, "levels");
}

// Title text is a compile-time text value encoded as the selected target's
// text component. Use the show helpers for title, subtitle, and actionbar
// messages.
fn show_title(target: Selector, message: Text) {
    raw {
        title {{ target }} title {{ message }};
    };
}

fn show_subtitle(target: Selector, message: Text) {
    raw {
        title {{ target }} subtitle {{ message }};
    };
}

fn show_actionbar(target: Selector, message: Text) {
    raw {
        title {{ target }} actionbar {{ message }};
    };
}

fn clear_title(target: Selector) {
    mc_title(target, "clear");
}

fn reset_title(target: Selector) {
    mc_title(target, "reset");
}

fn set_title_times(target: Selector, fade_in: const Int, stay: const Int, fade_out: const Int) {
    mc_title(target, "times", fade_in, stay, fade_out);
}
