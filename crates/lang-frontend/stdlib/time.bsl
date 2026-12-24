namespace std;

export TICK;
export SECOND;
export MINUTE;
export HOUR;
export DAY_CYCLE;
export elapsed_since;
export has_elapsed;
export deadline_after;
export deadline_reached;

const TICK = 1;
const SECOND = 20;
const MINUTE = 1200;
const HOUR = 72000;
const DAY_CYCLE = 24000;

// Deadline helpers use `game_time()`, which advances one tick per game tick.
// `DAY_CYCLE` is the 24000-tick day and night cycle; `HOUR` is an hour of
// real time.

// Returns the ticks elapsed since `start`.
fn elapsed_since(start: Int) -> Int {
    return game_time() - start;
}

// Returns true when at least `duration` ticks have passed since `start`.
fn has_elapsed(start: Int, duration: Int) -> Bool {
    return game_time() - start >= duration;
}

// Returns the game time after `duration` ticks.
fn deadline_after(duration: Int) -> Int {
    return game_time() + duration;
}

// Returns true when `game_time()` has reached `deadline`.
fn deadline_reached(deadline: Int) -> Bool {
    return game_time() >= deadline;
}
