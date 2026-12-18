namespace probe;
use std.time;
use std.exe;

fn main() {
    raw("scoreboard players add #started bs.probe.state 1");
    await wait(40);
    raw("scoreboard players set #resumed bs.probe.state 7");
}
