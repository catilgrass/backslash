// ---
// name: Hello
// description: The smallest backslash program: send two chat messages with a short wait between them.
// category: basics
// labels: ["basics", "tellraw"]
// ---

namespace say-some;
use std.time;
use std.exe;

async fn main() {
    tellraw(@a, "hi");
    await wait(2 * SECOND);
    tellraw(@a, "bye");
}
