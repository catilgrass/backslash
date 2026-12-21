# Language Tour

Placeholder page for the core language surface. Backslash keeps compile-time values and runtime behavior in separate stages.

## A small program

```bsl
namespace tour;
use std.exe;

fn doubled(value: Int) -> Int {
    return value + value;
}

hook tick(period = 20) {
    if entity_count(select(@a, p => p.gamemode != "spectator")) > 0 {
        tellraw(@a, "backslash"); // runs once per second
    }
}

fn main() {}
```

A compiled function keeps the same shape in Minecraft commands:

```mcfunction
# dist/tour/data/tour/functions/main.mcfunction
execute unless score #main.state bs.tour.state matches 0 run return 0
tellraw @a {"text":"backslash"}
```

## Forms to know

| Form | Example |
| --- | --- |
| Namespace | `namespace tour;` |
| Hook | `hook tick(period = 20)` |
| Pure function | `fn doubled(value: Int) -> Int` |
| Selector | `select(@a, p => p.gamemode != "spectator")` |
| Control flow | `if ... { ... }` |

> [!Important]
> `async fn` declares suspendable functions. Hooks and templates cannot be `async`; call an async function with `await` or start it with `spawn`.

> [!Warning]
> This page is a placeholder; details will follow the shipped language behavior.
