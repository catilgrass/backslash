namespace probe;
use std.time;

async fn main() {
    raw {
        scoreboard players add #started bs.probe.state 1;
        execute store result score #start_tick bs.probe.state run time query gametime;
        scoreboard players set #main_active bs.probe.state 1;
    };
    await wait(40);
    raw {
        execute store result score #resumed_tick bs.probe.state run time query gametime;
        execute store result score #due_at_resume bs.probe.state run data get storage bs:__tasks current.frames[0].due;
        scoreboard players set #resumed bs.probe.state 7;
        scoreboard players set #main_active bs.probe.state 0;
    };
}
