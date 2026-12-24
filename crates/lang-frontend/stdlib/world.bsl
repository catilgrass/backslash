namespace std;

export set_block;
export fill;
export set_time;
export set_weather;

fn set_block(x: const Int, y: const Int, z: const Int, block: Text) {
    mc_setblock(x, y, z, block);
}

fn fill(
    x1: const Int,
    y1: const Int,
    z1: const Int,
    x2: const Int,
    y2: const Int,
    z2: const Int,
    block: Text
) {
    mc_fill(x1, y1, z1, x2, y2, z2, block);
}

// `value` is a named time such as `"day"` or `"night"`, or an integer tick
// value as compile-time text.
fn set_time(value: Text) {
    mc_time("set", value);
}

// `kind` is `"clear"`, `"rain"`, or `"thunder"`.
fn set_weather(kind: Text) {
    mc_weather(kind);
}
