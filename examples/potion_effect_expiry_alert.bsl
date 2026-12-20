// ---
// name: Potion Effect Expiry Alert
// description: Track each player's active potion effects independently and warn when an effect reaches its final ten seconds.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace potionexpiry;

use std.exe;

// A vanilla player stores active effects in ActiveEffects entries with a
// numeric Id and a remaining Duration. This example maps the registry Ids to
// their resource locations and tracks each effect independently per player.
//
// State 0: not armed. State 1: a countdown above 200 ticks was observed.
// State 2: the final-ten-seconds notice was already sent.
// The stored deadline is game_time + duration. It stays constant while the
// same effect instance counts down and changes when the effect is refreshed or
// replaced, so a new short instance cannot inherit an armed state from an older
// longer one.
fn effect_transition(duration: Int, now: Int, previous_state: Int, deadline: Int) -> Int {
    let next = 0;
    if duration > 0 {
        let current_deadline = now + duration;
        let same_instance = 0;
        if deadline > 0 {
            if current_deadline + 2 >= deadline {
                if current_deadline - 2 <= deadline {
                    same_instance = 1;
                };
            };
        };
        if duration > 200 {
            next = 1;
        } else {
            if previous_state == 1 {
                if same_instance == 1 {
                    next = 3;
                };
            } else {
                if previous_state == 2 {
                    if same_instance == 1 {
                        next = 2;
                    };
                };
            };
        };
    };
    return next;
}

// Only non-spectator players are observed. The five-tick local scan keeps the
// decision within ten ticks of the countdown crossing 200.
hook tick(period = 5) {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        let now = game_time();
        let duration = 0;
        let result = 0;
        // 1: speed.
        duration = entity_nbt_int("ActiveEffects[{Id:1}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_1_state"), entity_score("effect_1_deadline"));
            set_entity_score("effect_1_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_1_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:speed");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_1_state", result);
            };
        } else {
            set_entity_score("effect_1_state", 0);
            set_entity_score("effect_1_deadline", 0);
        };

        // 2: slowness.
        duration = entity_nbt_int("ActiveEffects[{Id:2}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_2_state"), entity_score("effect_2_deadline"));
            set_entity_score("effect_2_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_2_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:slowness");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_2_state", result);
            };
        } else {
            set_entity_score("effect_2_state", 0);
            set_entity_score("effect_2_deadline", 0);
        };

        // 3: haste.
        duration = entity_nbt_int("ActiveEffects[{Id:3}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_3_state"), entity_score("effect_3_deadline"));
            set_entity_score("effect_3_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_3_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:haste");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_3_state", result);
            };
        } else {
            set_entity_score("effect_3_state", 0);
            set_entity_score("effect_3_deadline", 0);
        };

        // 4: mining_fatigue.
        duration = entity_nbt_int("ActiveEffects[{Id:4}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_4_state"), entity_score("effect_4_deadline"));
            set_entity_score("effect_4_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_4_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:mining_fatigue");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_4_state", result);
            };
        } else {
            set_entity_score("effect_4_state", 0);
            set_entity_score("effect_4_deadline", 0);
        };

        // 5: strength.
        duration = entity_nbt_int("ActiveEffects[{Id:5}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_5_state"), entity_score("effect_5_deadline"));
            set_entity_score("effect_5_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_5_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:strength");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_5_state", result);
            };
        } else {
            set_entity_score("effect_5_state", 0);
            set_entity_score("effect_5_deadline", 0);
        };

        // 6: instant_health.
        duration = entity_nbt_int("ActiveEffects[{Id:6}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_6_state"), entity_score("effect_6_deadline"));
            set_entity_score("effect_6_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_6_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:instant_health");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_6_state", result);
            };
        } else {
            set_entity_score("effect_6_state", 0);
            set_entity_score("effect_6_deadline", 0);
        };

        // 7: instant_damage.
        duration = entity_nbt_int("ActiveEffects[{Id:7}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_7_state"), entity_score("effect_7_deadline"));
            set_entity_score("effect_7_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_7_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:instant_damage");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_7_state", result);
            };
        } else {
            set_entity_score("effect_7_state", 0);
            set_entity_score("effect_7_deadline", 0);
        };

        // 8: jump_boost.
        duration = entity_nbt_int("ActiveEffects[{Id:8}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_8_state"), entity_score("effect_8_deadline"));
            set_entity_score("effect_8_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_8_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:jump_boost");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_8_state", result);
            };
        } else {
            set_entity_score("effect_8_state", 0);
            set_entity_score("effect_8_deadline", 0);
        };

        // 9: nausea.
        duration = entity_nbt_int("ActiveEffects[{Id:9}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_9_state"), entity_score("effect_9_deadline"));
            set_entity_score("effect_9_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_9_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:nausea");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_9_state", result);
            };
        } else {
            set_entity_score("effect_9_state", 0);
            set_entity_score("effect_9_deadline", 0);
        };

        // 10: regeneration.
        duration = entity_nbt_int("ActiveEffects[{Id:10}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_10_state"), entity_score("effect_10_deadline"));
            set_entity_score("effect_10_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_10_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:regeneration");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_10_state", result);
            };
        } else {
            set_entity_score("effect_10_state", 0);
            set_entity_score("effect_10_deadline", 0);
        };

        // 11: resistance.
        duration = entity_nbt_int("ActiveEffects[{Id:11}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_11_state"), entity_score("effect_11_deadline"));
            set_entity_score("effect_11_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_11_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:resistance");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_11_state", result);
            };
        } else {
            set_entity_score("effect_11_state", 0);
            set_entity_score("effect_11_deadline", 0);
        };

        // 12: fire_resistance.
        duration = entity_nbt_int("ActiveEffects[{Id:12}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_12_state"), entity_score("effect_12_deadline"));
            set_entity_score("effect_12_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_12_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:fire_resistance");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_12_state", result);
            };
        } else {
            set_entity_score("effect_12_state", 0);
            set_entity_score("effect_12_deadline", 0);
        };

        // 13: water_breathing.
        duration = entity_nbt_int("ActiveEffects[{Id:13}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_13_state"), entity_score("effect_13_deadline"));
            set_entity_score("effect_13_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_13_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:water_breathing");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_13_state", result);
            };
        } else {
            set_entity_score("effect_13_state", 0);
            set_entity_score("effect_13_deadline", 0);
        };

        // 14: invisibility.
        duration = entity_nbt_int("ActiveEffects[{Id:14}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_14_state"), entity_score("effect_14_deadline"));
            set_entity_score("effect_14_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_14_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:invisibility");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_14_state", result);
            };
        } else {
            set_entity_score("effect_14_state", 0);
            set_entity_score("effect_14_deadline", 0);
        };

        // 15: blindness.
        duration = entity_nbt_int("ActiveEffects[{Id:15}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_15_state"), entity_score("effect_15_deadline"));
            set_entity_score("effect_15_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_15_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:blindness");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_15_state", result);
            };
        } else {
            set_entity_score("effect_15_state", 0);
            set_entity_score("effect_15_deadline", 0);
        };

        // 16: night_vision.
        duration = entity_nbt_int("ActiveEffects[{Id:16}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_16_state"), entity_score("effect_16_deadline"));
            set_entity_score("effect_16_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_16_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:night_vision");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_16_state", result);
            };
        } else {
            set_entity_score("effect_16_state", 0);
            set_entity_score("effect_16_deadline", 0);
        };

        // 17: hunger.
        duration = entity_nbt_int("ActiveEffects[{Id:17}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_17_state"), entity_score("effect_17_deadline"));
            set_entity_score("effect_17_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_17_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:hunger");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_17_state", result);
            };
        } else {
            set_entity_score("effect_17_state", 0);
            set_entity_score("effect_17_deadline", 0);
        };

        // 18: weakness.
        duration = entity_nbt_int("ActiveEffects[{Id:18}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_18_state"), entity_score("effect_18_deadline"));
            set_entity_score("effect_18_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_18_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:weakness");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_18_state", result);
            };
        } else {
            set_entity_score("effect_18_state", 0);
            set_entity_score("effect_18_deadline", 0);
        };

        // 19: poison.
        duration = entity_nbt_int("ActiveEffects[{Id:19}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_19_state"), entity_score("effect_19_deadline"));
            set_entity_score("effect_19_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_19_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:poison");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_19_state", result);
            };
        } else {
            set_entity_score("effect_19_state", 0);
            set_entity_score("effect_19_deadline", 0);
        };

        // 20: wither.
        duration = entity_nbt_int("ActiveEffects[{Id:20}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_20_state"), entity_score("effect_20_deadline"));
            set_entity_score("effect_20_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_20_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:wither");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_20_state", result);
            };
        } else {
            set_entity_score("effect_20_state", 0);
            set_entity_score("effect_20_deadline", 0);
        };

        // 21: health_boost.
        duration = entity_nbt_int("ActiveEffects[{Id:21}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_21_state"), entity_score("effect_21_deadline"));
            set_entity_score("effect_21_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_21_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:health_boost");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_21_state", result);
            };
        } else {
            set_entity_score("effect_21_state", 0);
            set_entity_score("effect_21_deadline", 0);
        };

        // 22: absorption.
        duration = entity_nbt_int("ActiveEffects[{Id:22}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_22_state"), entity_score("effect_22_deadline"));
            set_entity_score("effect_22_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_22_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:absorption");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_22_state", result);
            };
        } else {
            set_entity_score("effect_22_state", 0);
            set_entity_score("effect_22_deadline", 0);
        };

        // 23: saturation.
        duration = entity_nbt_int("ActiveEffects[{Id:23}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_23_state"), entity_score("effect_23_deadline"));
            set_entity_score("effect_23_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_23_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:saturation");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_23_state", result);
            };
        } else {
            set_entity_score("effect_23_state", 0);
            set_entity_score("effect_23_deadline", 0);
        };

        // 24: glowing.
        duration = entity_nbt_int("ActiveEffects[{Id:24}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_24_state"), entity_score("effect_24_deadline"));
            set_entity_score("effect_24_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_24_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:glowing");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_24_state", result);
            };
        } else {
            set_entity_score("effect_24_state", 0);
            set_entity_score("effect_24_deadline", 0);
        };

        // 25: levitation.
        duration = entity_nbt_int("ActiveEffects[{Id:25}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_25_state"), entity_score("effect_25_deadline"));
            set_entity_score("effect_25_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_25_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:levitation");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_25_state", result);
            };
        } else {
            set_entity_score("effect_25_state", 0);
            set_entity_score("effect_25_deadline", 0);
        };

        // 26: luck.
        duration = entity_nbt_int("ActiveEffects[{Id:26}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_26_state"), entity_score("effect_26_deadline"));
            set_entity_score("effect_26_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_26_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:luck");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_26_state", result);
            };
        } else {
            set_entity_score("effect_26_state", 0);
            set_entity_score("effect_26_deadline", 0);
        };

        // 27: unluck.
        duration = entity_nbt_int("ActiveEffects[{Id:27}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_27_state"), entity_score("effect_27_deadline"));
            set_entity_score("effect_27_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_27_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:unluck");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_27_state", result);
            };
        } else {
            set_entity_score("effect_27_state", 0);
            set_entity_score("effect_27_deadline", 0);
        };

        // 28: slow_falling.
        duration = entity_nbt_int("ActiveEffects[{Id:28}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_28_state"), entity_score("effect_28_deadline"));
            set_entity_score("effect_28_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_28_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:slow_falling");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_28_state", result);
            };
        } else {
            set_entity_score("effect_28_state", 0);
            set_entity_score("effect_28_deadline", 0);
        };

        // 29: conduit_power.
        duration = entity_nbt_int("ActiveEffects[{Id:29}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_29_state"), entity_score("effect_29_deadline"));
            set_entity_score("effect_29_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_29_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:conduit_power");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_29_state", result);
            };
        } else {
            set_entity_score("effect_29_state", 0);
            set_entity_score("effect_29_deadline", 0);
        };

        // 30: dolphins_grace.
        duration = entity_nbt_int("ActiveEffects[{Id:30}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_30_state"), entity_score("effect_30_deadline"));
            set_entity_score("effect_30_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_30_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:dolphins_grace");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_30_state", result);
            };
        } else {
            set_entity_score("effect_30_state", 0);
            set_entity_score("effect_30_deadline", 0);
        };

        // 31: bad_omen.
        duration = entity_nbt_int("ActiveEffects[{Id:31}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_31_state"), entity_score("effect_31_deadline"));
            set_entity_score("effect_31_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_31_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:bad_omen");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_31_state", result);
            };
        } else {
            set_entity_score("effect_31_state", 0);
            set_entity_score("effect_31_deadline", 0);
        };

        // 32: hero_of_the_village.
        duration = entity_nbt_int("ActiveEffects[{Id:32}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_32_state"), entity_score("effect_32_deadline"));
            set_entity_score("effect_32_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_32_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:hero_of_the_village");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_32_state", result);
            };
        } else {
            set_entity_score("effect_32_state", 0);
            set_entity_score("effect_32_deadline", 0);
        };

        // 33: darkness.
        duration = entity_nbt_int("ActiveEffects[{Id:33}].Duration");
        if duration > 0 {
            result = effect_transition(duration, now, entity_score("effect_33_state"), entity_score("effect_33_deadline"));
            set_entity_score("effect_33_deadline", now + duration);
            if result == 3 {
                set_entity_score("effect_33_state", 2);
                tellraw(self, "Potion effect expiring soon: minecraft:darkness");
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            } else {
                set_entity_score("effect_33_state", result);
            };
        } else {
            set_entity_score("effect_33_state", 0);
            set_entity_score("effect_33_deadline", 0);
        };
    };
}

fn main() {}
