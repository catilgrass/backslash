namespace std;

export play_at;
export play_at_here;
export stop;
export stop_all;

// Plays `sound` for `target` at the compile-time position `pos` written as
// `"x y z"`. `source` is a sound category such as `"master"`. Volume and pitch
// are compile-time text such as `"1"` or `"0.8"`.
fn play_at(
    target: Selector,
    sound: Text,
    source: Text,
    pos: Text,
    volume: Text,
    pitch: Text
) {
    mc_playsound(sound, source, target, pos, volume, pitch);
}

// Same as `play_at` at the current position.
fn play_at_here(target: Selector, sound: Text, source: Text, volume: Text, pitch: Text) {
    mc_playsound(sound, source, target, "~ ~ ~", volume, pitch);
}

// Stops `sound` for `target` in every sound category.
fn stop(target: Selector, sound: Text) {
    mc_stopsound(target, "*", sound);
}

// Stops every sound for `target`.
fn stop_all(target: Selector) {
    mc_stopsound(target);
}
