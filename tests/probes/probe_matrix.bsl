namespace probe;

use std.exe;

const SEL_A = select(@e, p => p.tag == "matrix_sel_a");
const SEL_B = select(@e, p => p.tag == "matrix_sel_b");

fn main() {
    raw {
        scoreboard objectives add bsc.probe dummy;
        scoreboard players set #matrix_empty bsc.probe 0;
        kill @e[type=minecraft:marker,tag=matrix_sel_a];
        kill @e[type=minecraft:marker,tag=matrix_sel_b];
        summon minecraft:marker 0 200 0 {Tags:["matrix_sel_a"]};
        summon minecraft:marker 2 200 0 {Tags:["matrix_sel_b"]};
        setblock 0 250 0 minecraft:diamond_block;
        setblock 0 240 0 minecraft:diamond_block;
        setblock 1 240 0 minecraft:stone;
    };
    set_global_score("matrix_pos_seq", 0);
    execute positioned [2, 0, 2] [1, 0, 1] [0, 2, 0] {
        let x = position_int("x");
        let y = position_int("y");
        let z = position_int("z");
        let code = (x / 2) * 4 + y * 2 + (z / 2);
        set_global_score("matrix_pos_seq", global_score("matrix_pos_seq") * 8 + code);
    };
    set_global_score("matrix_dim_total", 0);
    set_global_score("matrix_dim_overworld", 0);
    execute in ["minecraft:the_nether", "minecraft:overworld", "minecraft:overworld"] positioned 0 250 0 {
        set_global_score("matrix_dim_total", global_score("matrix_dim_total") + 1);
        if block_matches("minecraft:diamond_block") == 1 {
            set_global_score("matrix_dim_overworld", global_score("matrix_dim_overworld") + 1);
        };
    };
    set_global_score("matrix_as_seq", 0);
    execute as [SEL_B, SEL_A, SEL_A] {
        execute at self {
            let x = position_int("x");
            set_global_score("matrix_as_seq", global_score("matrix_as_seq") * 10 + (x + 1));
        };
    };
    execute as [] {
        set_global_score("matrix_empty", 1);
    };
    execute positioned [] 0 0 {
        set_global_score("matrix_empty", 1);
    };
    execute positioned 0 240 0 {
        set_global_score("matrix_each_seq", 0);
        execute at each_block(["minecraft:stone", "minecraft:diamond_block"], 1) {
            let x = position_int("x");
            set_global_score("matrix_each_seq", global_score("matrix_each_seq") * 4 + (x + 1));
        };
        set_global_score("matrix_near_seq", 0);
        execute at nearest_block(["minecraft:stone", "minecraft:diamond_block"], [1, 2]) {
            let x = position_int("x");
            set_global_score("matrix_near_seq", global_score("matrix_near_seq") * 4 + (x + 1));
        };
        execute at target_block(["minecraft:stone", "minecraft:diamond_block"]) {
            set_global_score("matrix_target_ran", global_score("matrix_target_ran") + 1);
        };
    };
    raw {
        execute store result score #matrix_pos_seq bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_pos_seq;
        execute store result score #matrix_dim_total bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_dim_total;
        execute store result score #matrix_dim_overworld bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_dim_overworld;
        execute store result score #matrix_as_seq bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_as_seq;
        execute store result score #matrix_empty bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_empty;
        execute store result score #matrix_each_seq bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_each_seq;
        execute store result score #matrix_near_seq bsc.probe run scoreboard players get #__bs_global bs.probe.g.matrix_near_seq;
        kill @e[type=minecraft:marker,tag=matrix_sel_a];
        kill @e[type=minecraft:marker,tag=matrix_sel_b];
        setblock 0 250 0 minecraft:air;
        setblock 0 240 0 minecraft:air;
        setblock 1 240 0 minecraft:air;
    };
}
