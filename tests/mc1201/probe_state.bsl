namespace probe;
use std.time;

fn main() {
    raw {
        scoreboard players add #started bs.probe.state 1;
        execute store result score #start_tick bs.probe.state run time query gametime;
    };
    await wait(40);
    raw {
        scoreboard players operation #resumed_tick bs.probe.state = #bs.now bs.probe.state;
        scoreboard players operation #due_at_resume bs.probe.state = #main.due bs.probe.state;
        scoreboard players set #resumed bs.probe.state 7;
    };
}
