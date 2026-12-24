# Standard Library

The embedded standard library is written in backslash under `crates/lang-frontend/stdlib/`. Every `.bsl` file there is compiled into a module named `std.<file stem>`. Standard modules load automatically when a source file imports them with `use std.<name>;` or references them with a qualified `std.<name>.*` path.

`--no-std` disables embedded standard modules and built-in standard APIs. In that mode `std.*` names resolve only from explicitly included modules that declare `namespace std;`. Replacement modules cannot declare `pub`, `main`, or hooks.

Standard-library source modules compile on every selectable backend: 1.20.1 and the previews 1.20.2 through 1.21.1. Version differences use target-conditional compilation. A version-adaptive API keeps one name and changes its generated output per backend; a version-limited API exists only on the backends that support it. `BACKEND_<version>` matches one exact version, so paired versions are listed together.

## Command and gameplay modules

| Module | Exports |
| --- | --- |
| `std.exe` | `translate`, `fill_relative`, `play_sound`, `set_location_score`, `set_entity_score`, `set_global_score` |
| `std.entity` | `tag_add`, `tag_remove`, `teleport_to`, `teleport_to_position`, `kill_entity`, `summon_here`, `summon_at`, `summon_at_position` |
| `std.team` | `ensure`, `join`, `leave`, `set_collision_rule`, `show_friendly_invisibles`, `hide_friendly_invisibles` |
| `std.effect` | `INFINITE`, `give`, `give_hidden`, `clear`, `clear_all` |
| `std.particle` | `spawn_here`, `spawn_at`, `spawn_area` |
| `std.sound` | `play_at`, `play_at_here`, `stop`, `stop_all` |
| `std.world` | `set_block`, `fill`, `set_time`, `set_weather` |
| `std.player` | `set_gamemode`, `add_experience`, `add_levels`, `set_experience`, `set_levels`, `show_title`, `show_subtitle`, `show_actionbar`, `clear_title`, `reset_title`, `set_title_times` |
| `std.item` | `give_stack`, `give_custom` |
| `std.predicate` | `holding_item`, `holding_custom` |
| `std.random` | `chance` |

These modules are templates over the `mc_*` command wrappers. Every argument is compile-time: selectors, `const Int` numbers, and compile-time text. Runtime locals and runtime query results cannot be passed. The command wrappers validate the command root and basic token structure, not the full Minecraft grammar, so identifiers and values must be valid for the selected backend.

### Item and predicate versions

`std.item.give_custom` and `std.predicate.holding_custom` adapt item data to the backend:

- 1.20.1 through 1.20.4 use the NBT suffix `item{data}` and the item predicate `nbt` field.
- 1.20.5 and later use the data component form `item[minecraft:custom_data=data]` and the component predicate map `predicates` with `minecraft:custom_data`.

The `data` argument is compile-time text holding an NBT compound such as `"{Wand:1b}"`. The item and data text must be valid JSON string content where it is embedded in predicate JSON.

## Values, math, and arrays

| Module | Exports |
| --- | --- |
| `std.math` | `abs`, `min`, `max`, `clamp`, `sign`, `gcd`, `pow`, `isqrt` |
| `std.array` | `array_sum`, `array_min`, `array_max`, `array_contains`, `array_index_of`, `array_reverse`, `array_sorted_ascending`, `array_sorted_descending` |
| `std.query` | `exists` |
| `std.time` | `TICK`, `SECOND`, `MINUTE`, `HOUR`, `DAY_CYCLE`, `elapsed_since`, `has_elapsed`, `deadline_after`, `deadline_reached` |
| `std.position` | `Vector3`, `position` |

- `std.math` functions operate on runtime `Int` values with 32-bit score semantics, including wrapping overflow. `clamp` requires `low <= high`; `pow` returns 0 for a negative exponent; `isqrt` returns 0 for negative input; `gcd(0, 0)` returns 0. Integer `/` and `%` already use floor division and floor remainder.
- `std.array` functions return new arrays and keep value semantics. `array_sum`, `array_min`, and `array_max` take `Array<Int>` and return 0 for empty input. `array_contains` and `array_index_of` are generic over element types that support `==`; `array_index_of` returns -1 when no element matches.
- `std.query.exists(selector)` is a template over `entity_count` and returns `Bool`.
- `std.time` constants are `TICK = 1`, `SECOND = 20`, `MINUTE = 1200`, `HOUR = 72000`, and `DAY_CYCLE = 24000`. The deadline helpers build on `game_time()`. The module import also unlocks `wait(ticks)` and `wait_until(condition)` in async functions.
- `std.position.position()` returns the floor of the current execution position as `Vector3 { x, y, z }`. `Vector3` has methods `add`, `sub`, `scale`, `distance_squared`, and `manhattan_distance`. `distance_squared` wraps when a coordinate difference exceeds 46340 in absolute value.

`std.random.chance(probability)` takes compile-time text holding a JSON number from 0 through 1 and evaluates a `minecraft:random_chance` predicate. There is no integer-range random helper because the `random` command is not exposed and selectors have no `sort` or `limit`.

## Vanilla constants

Generated modules expose vanilla registry entries as compile-time text constants and numeric protocol IDs. Each entry exports `<PREFIX><NAME>` as a text constant and `<PREFIX><NAME>_ID` as an `Int` constant. The main modules are `std.minecraft_items`, `std.minecraft_blocks`, `std.minecraft_entities`, `std.minecraft_sounds`, `std.minecraft_particles`, and `std.minecraft_effects`; other `std.minecraft_*` modules cover additional registries such as enchantments, potions, attributes, fluids, game events, instruments, and villagers. Entries unavailable on the selected backend are omitted and report `BSL3005`.

## Compiler-owned standard APIs

`std.anchor` (`anchor.spawn` and `anchor.destroy`), `wait`, `wait_until`, `tellraw`, `actionbar`, runtime queries such as `entity_count`, `position_int`, `entity_score`, and `game_time`, and the `mc_*` command wrappers remain compiler-owned. They need no source module except `std.anchor` and the `wait` forms that require `std.time`.

Example:

```bsl
namespace stdlibdemo;

use std.exe;
use std.entity;
use std.effect;
use std.math;
use std.time;

hook tick(period = SECOND) {
    execute as @a {
        if entity_score("healed") == 0 {
            give(@s, "minecraft:speed", 10, 0);
            set_entity_score("healed", 1);
        };
    };
}

fn main() {
    let limited = clamp(12, 0, 10);
    let ticks = MINUTE;
    tag_add(@a, "ready");
}
```
