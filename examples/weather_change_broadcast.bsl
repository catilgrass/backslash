// ---
// name: Weather Change Broadcast
// description: Map the world's current weather to clear, rain, or thunder with data-pack predicates and broadcast changes.
// category: ticks
// labels: ["predicates", "tellraw", "weather"]
// ---

namespace weatherbroadcast;

use std.exe;

const BROADCAST_RANGE = 2147483647;

// Map the world's current weather to 0 (clear), 1 (rain), or 2 (thunder).
// The vanilla weather_check predicates are compile-time data-pack predicates;
// thunder wins when rain and thunder are both active.
fn current_weather() -> Int {
    let thunder_check = "{\"condition\":\"minecraft:weather_check\",\"thundering\":true}";
    let rain_check = "{\"condition\":\"minecraft:weather_check\",\"raining\":true}";
    let current = 0;
    if predicate_matches(thunder_check) > 0 {
        current = 2;
    };
    if current == 0 {
        if predicate_matches(rain_check) > 0 {
            current = 1;
        };
    };
    return current;
}

// The distance predicate is evaluated in the current dimension, so only
// players physically in the Overworld receive the broadcast. Spectators are
// excluded even when they are in the Overworld.
fn broadcast_weather(weather_state: Int) {
    if weather_state == 0 {
        execute in "minecraft:overworld" {
            tellraw(select(@a, p => p.distance <= BROADCAST_RANGE && p.gamemode != "spectator"), "Weather update: clear");
        };
    };
    if weather_state == 1 {
        execute in "minecraft:overworld" {
            tellraw(select(@a, p => p.distance <= BROADCAST_RANGE && p.gamemode != "spectator"), "Weather update: rain");
        };
    };
    if weather_state == 2 {
        execute in "minecraft:overworld" {
            tellraw(select(@a, p => p.distance <= BROADCAST_RANGE && p.gamemode != "spectator"), "Weather update: thunder");
        };
    };
}

// Five-tick checks keep detection well inside the ten-tick ceiling without
// scanning blocks or entities. The state variables reset on load/reload, so
// the first observation establishes a silent baseline and later changes send
// one message to each eligible player.
hook tick(period = 5) {
    state observed_weather = 0;
    state initialized = 0;
    let current = current_weather();
    if initialized == 0 {
        observed_weather = current;
        initialized = 1;
    } else {
        if current != observed_weather {
            observed_weather = current;
            broadcast_weather(current);
        };
    };
}

fn main() {}
