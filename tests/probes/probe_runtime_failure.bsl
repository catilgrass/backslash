namespace probe;

enum ProbeColor { Red, Green = 5, Blue }

fn depth_probe(n: Int) -> Int {
    if n <= 0 { return 0; };
    return 1 + depth_probe(n - 1);
}

fn overflow_forever(n: Int) -> Int {
    return overflow_forever(n + 1);
}

fn fact(n: Int) -> Int {
    if n <= 1 { return 1; };
    return n * fact(n - 1);
}

pub fn depth_ok() {
    raw {
        scoreboard objectives add bsc.probe dummy;
        scoreboard players set #depth_ok bsc.probe 0;
        scoreboard players set #depth_fail_after bsc.probe 0;
    };
    let value = depth_probe(6);
    if value == 6 {
        raw { scoreboard players set #depth_ok bsc.probe 1; };
    };
}

pub fn depth_fail() {
    raw {
        scoreboard players set #depth_fail_ran bsc.probe 1;
        scoreboard players set #depth_fail_after bsc.probe 0;
    };
    let value = depth_probe(7);
    raw { scoreboard players set #depth_fail_after bsc.probe 777; };
}

pub fn fail_recursion() {
    raw {
        scoreboard players set #fail_recursion_ran bsc.probe 1;
        scoreboard players set #fail_recursion_after bsc.probe 0;
    };
    let value = overflow_forever(0);
    raw { scoreboard players set #fail_recursion_after bsc.probe 777; };
}

pub fn fail_array() {
    raw {
        scoreboard players set #fail_array_ran bsc.probe 1;
        scoreboard players set #fail_array_after bsc.probe 0;
    };
    let values = [1, 2];
    let index = 4;
    let value = values[index];
    raw { scoreboard players set #fail_array_after bsc.probe 777; };
}

pub fn fail_enum() {
    raw {
        scoreboard players set #fail_enum_ran bsc.probe 1;
        scoreboard players set #fail_enum_after bsc.probe 0;
    };
    let raw_value = 9;
    let color = raw_value as ProbeColor;
    raw { scoreboard players set #fail_enum_after bsc.probe 777; };
}

pub fn recovery() {
    raw {
        scoreboard players set #recovery bsc.probe 0;
    };
    let value = fact(4);
    if value == 24 {
        raw { scoreboard players set #recovery bsc.probe 1; };
    };
}

fn main() {}
