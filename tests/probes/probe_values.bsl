namespace probe;
use std.exe;

enum ProbeColor { Red, Green = 5, Blue }

struct ProbePoint {
    x: Int,
    y: Int,
}

struct ProbePair {
    left: ProbePoint,
    right: ProbePoint,
    aligned: Bool,
}

fn identity_value(n: Int) -> Int {
    return n;
}

fn enum_probe_value() -> Int {
    let color = ProbeColor::Blue;
    let tuned = identity_value(5) as ProbeColor;
    let numeric = color as Int;
    let computed = 0;
    if tuned == ProbeColor::Green && color > ProbeColor::Red {
        computed = numeric + 3;
    };
    return computed;
}

fn struct_probe_value() -> Int {
    let p = ProbePoint { x: 3, y: 4 };
    let q = p;
    q.x = 10;
    let pair = ProbePair { left: p, right: q, aligned: true };
    pair.right.y = p.x + 1;
    let pair_copy = pair;
    pair_copy.left.x = 9;
    let copy = ProbePoint { x: 0, y: 0 };
    copy = pair.left;
    copy.x = 7;
    let same = pair == ProbePair { left: p, right: q, aligned: true };
    let different = pair != pair_copy;
    let copy_ok = copy != pair.left && pair.left == p && pair_copy.left.x == 9;
    let replacement = ProbePoint { x: 5, y: 6 };
    pair.left = replacement;
    let replaced = pair.left == replacement && pair.left != p;
    let result = 0;
    if same && different && copy_ok && replaced && pair.left.x == 5 && pair.right.x == 10 && pair.right.y == 4 && copy.x == 7 {
        result = p.x * 10 + p.y + q.x + pair.right.y + copy.x + pair_copy.left.x + replacement.y;
    };
    return result;
}

fn bool_probe_value() -> Int {
    let x = 2;
    let flag = x < 5 && !(x == 0);
    let result = 0;
    if flag { result = 40; };
    let count = 0;
    let keep = true;
    while keep && count < 3 {
        count = count + 1;
        if count == 3 { keep = false; };
    };
    return result + count;
}

fn main() {
    raw {
        scoreboard objectives add bsc.probe dummy;
        scoreboard players set #marker_found bsc.probe 0;
        scoreboard players set #marker_removed bsc.probe 0;
        data modify storage bsc:probe value set value {int: 7, flag: 1b, text: "hello", nested: {a: 1, b: [10, 20, 30]}, list: {head: {value: 11, next: {value: 22, next: {value: 33, next: {}}}}}};
        data modify storage bsc:probe copy set from storage bsc:probe value;
        data modify storage bsc:probe copy.nested.b[1] set value 99;
        execute store result score #copy_read bsc.probe run data get storage bsc:probe copy.nested.b[1];
        execute store result score #source_index bsc.probe run data get storage bsc:probe value.nested.b[1];
        data modify storage bsc:probe cursor set from storage bsc:probe copy.list.head;
        data modify storage bsc:probe cursor set from storage bsc:probe cursor.next;
        execute store result score #walk_value bsc.probe run data get storage bsc:probe cursor.value;
        data modify storage bsc:probe copy.nested.b append value 40;
        execute store result score #append_read bsc.probe run data get storage bsc:probe copy.nested.b[3];
        data remove storage bsc:probe copy.flag;
        execute unless data storage bsc:probe copy.flag run scoreboard players set #remove_ok bsc.probe 1;
        execute store result storage bsc:probe stored int 1 run scoreboard players get #copy_read bsc.probe;
        execute store result score #roundtrip bsc.probe run data get storage bsc:probe stored;
        data modify storage bsc:probe text_copy set from storage bsc:probe value.text;
        summon minecraft:marker 0 100 0 {Tags:["bsc-probe-marker"]};
        execute if entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] run scoreboard players set #marker_found bsc.probe 1;
        execute store result score #marker_y bsc.probe run data get entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] Pos[1];
        kill @e[type=minecraft:marker,tag=bsc-probe-marker];
        execute unless entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] run scoreboard players set #marker_removed bsc.probe 1;
        scoreboard players set #done bsc.probe 1;
    };
    let computed = bool_probe_value();
    set_global_score("bool_probe_result", computed);
    raw {
        execute store result score #bool_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.bool_probe_result;
    };
    let enum_computed = enum_probe_value();
    set_global_score("enum_probe_result", enum_computed);
    raw {
        execute store result score #enum_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.enum_probe_result;
    };
    let struct_computed = struct_probe_value();
    set_global_score("struct_probe_result", struct_computed);
    raw {
        execute store result score #struct_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.struct_probe_result;
    };
}
