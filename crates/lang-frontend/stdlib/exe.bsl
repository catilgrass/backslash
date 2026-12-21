namespace std;

#if BACKEND_1_20_1
use std.compat1201;
#else
use std.compat_preview;
#endif

export translate;
export fill_relative;
export play_sound;
export set_location_score;
export set_entity_score;
export set_global_score;

fn translate(x: const Int, y: const Int, z: const Int) {
    translate_impl(x, y, z);
}

fn fill_relative(
    x1: const Int,
    y1: const Int,
    z1: const Int,
    x2: const Int,
    y2: const Int,
    z2: const Int,
    block: Text
) {
    __bs_intrinsic_fill_relative(x1, y1, z1, x2, y2, z2, block);
}

fn play_sound(
    target: Selector,
    sound: Text,
    source: Text,
    volume: const Int,
    pitch: const Int
) {
    __bs_intrinsic_play_sound(target, sound, source, volume, pitch);
}

fn set_location_score(key: Text, value: Int) {
    __bs_intrinsic_set_location_score(key, value);
}

fn set_entity_score(key: Text, value: Int) {
    __bs_intrinsic_set_entity_score(key, value);
}

fn set_global_score(key: Text, value: Int) {
    __bs_intrinsic_set_global_score(key, value);
}
