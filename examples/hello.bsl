namespace say-some;
use std.time;
use std.exe;

fn main() {
    tellraw(@a, "hi");
    await wait(2 * SECOND);
    tellraw(@a, "bye");
}
