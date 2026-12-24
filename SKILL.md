---
name: bsc
description: Use when writing, changing, or compiling backslash (.bsl) programs with bsc for Minecraft Java Edition data packs (default backend 1.20.1; 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1 previews). Covers Rust-like syntax and its differences, source modules, unit enums, structs, inherent impl methods, generics, traits and trait impls, casts, runtime recursion and failure feedback, explicit async functions and tasks, waits, target-conditional compilation, compile-time constants and JSON literals, execute matrices, hooks, selectors, NBT, commands, runtime queries, and the check/build workflow.
---

# bsc

`bsc` compiles the backslash language (`.bsl`) into vanilla Minecraft Java Edition data packs. The default backend is 1.20.1; 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1 are preview backends. Use this guide to write a program, validate it with `bsc check`, and produce a data pack with `bsc build`. This guide is self-contained; treat compiler diagnostics as the final check.

## Quick start

Save this as `hello.bsl`:

```bsl
namespace hello;

use std.exe;

const GREETING = "Hello from bsc";

hook tick(period = 20) {
    tellraw(@a, GREETING);
}

fn main() {}
```

Then run:

```text
bsc check hello.bsl
bsc build hello.bsl
```

`check` validates the file without writing a pack. `build` writes a data pack to `dist/hello/` by default; `-o <dir>` or `--output <dir>` chooses another output directory. `bsc build hello.bsl --level <save-directory-or-level.dat>` also installs the pack into that Minecraft save.

Tick and event hooks start automatically after the pack loads. `main` is required but is not started automatically: call it with `/function hello:main` from the server console or with operator permissions. A synchronous `main` finishes during that call; an `async fn main()` resumes on later ticks after it suspends.

The compiler emits only vanilla data-pack resources; Minecraft ignores bsc's hidden `.bsc-pack.json` metadata file in the pack root, which records ownership and the effective compile limits. A pack load or `/reload` resets hook state, in-progress async state, and spawned tasks. Run `bsc --help`, `bsc check --help`, and `bsc build --help` for the full current command-line interface.

## Backends and version-specific behavior

- The default backend is Minecraft Java Edition 1.20.1. It is verified and emits pack format 15.
- `--backend 1.20.2` selects a preview backend that emits pack format 18. `--backend 1.20.3` and `--backend 1.20.4` select preview backends that emit pack format 26. `--backend 1.20.5` and `--backend 1.20.6` select preview backends that emit pack format 41. `--backend 1.21` and `--backend 1.21.1` select preview backends that emit pack format 48. Preview backends compile and are available for testing, but their full feature verification is still in progress. `bsc build` reads `backslash.json`; it can supply `"backend": "<version>"` when `--backend` is absent, and an explicit `--backend` overrides it. `bsc check` and direct `bsc <file>` compilation ignore the config. Selecting a preview logs a warning unless logging is disabled with `--no-log`. Other version profiles are not selectable; an unsupported or planned backend fails as a usage error.
- The current selectable backends use the same source language, command-wrapper names, hook events, and sound sources described below. Preview backends do not expose commands or hook events added after 1.20.1, and the compiler does not generate function macros. For block IDs, the default 1.20.1 backend checks searches, fill, block predicates, and hook filters against a fixed table; the previews accept syntactically valid IDs without checking whether the block exists. No backend checks whether a block-state property belongs to the block, and the 1.20.1 fill and search paths do not reject malformed state syntax; the previews enforce generic `name=value` syntax. Use states valid for the selected Minecraft version.
- Explicit NBT paths and values, predicate JSON, and command-wrapper argument text are sent to Minecraft as written. The compiler does not translate them between versions. On the 1.20.5, 1.20.6, 1.21, and 1.21.1 previews, item stacks and item argument syntax are not converted to data components; use target-valid syntax. When using any preview backend, use field names, NBT values, and syntax valid for that version.
- The 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1 function files recognize macro-line and line-continuation syntax. The compiler rejects command text that would make a generated line start with `$` or end with a backslash.
- Textual `.bslir` version 3 records the exact backend target selected for the compile and the compile limits (`max_recursion_depth`, `max_concurrent_tasks`, `max_matrix_expansion`). Compiling `.bslir` uses the recorded limits unless a CLI value or, for `bsc build`, a valid `backslash.json` value overrides them; all three limits are configurable through the CLI and, for `bsc build`, `backslash.json`. The effective values are recorded in the pack's `.bsc-pack.json` `limits` object. Target-conditional branches are already resolved, so checking, building, or directly compiling it with another target is a compile error; select the recorded backend or recompile the source for the target you want. Version 2 targeted files and version 1 files without target metadata remain accepted silently as read-only legacy input; version 2 is still target-checked and version 1 is not.

## Target-conditional compilation

`#if`, `#elif`, `#else`, and `#endif` select source lines at compile time. Each directive must be the first non-whitespace text on its line; it applies to that line and cannot share a line with code. Directives can be nested and can appear between declarations, statements, or NBT entries. Conditions may use `BACKEND_<version>` symbols, `true`, `false`, `!`, `&&`, `||`, and parentheses.

A `BACKEND_<version>` condition uses the exact selected backend version with dots replaced by underscores. The selected version comes from `--backend`; for `bsc build` it can also come from `backslash.json` (default 1.20.1). `bsc check` and direct compilation do not read `backslash.json`. The condition is true only for that exact version: `1.20.3` and `1.20.4` are separate condition names even though they share a backend profile, `1.20.5` and `1.20.6` are separate condition names for their shared profile, and `1.21` and `1.21.1` are separate condition names for their shared profile; cover both in each pair with `||`.

Symbols exist for every backend version known to the compiler, including planned versions that cannot be selected yet; a `BACKEND_` symbol for an unknown version is a compile error.

Only the active branch is compiled. Inactive branches are skipped without parsing or type checking. Directive syntax and condition names are still checked inside inactive branches, and an unknown condition name is a compile error.

```bsl
namespace versioned;

use std.exe;

#if BACKEND_1_20_1
fn main() {
    tellraw(@a, "Running on 1.20.1");
}
#elif BACKEND_1_20_2
fn main() {
    tellraw(@a, "Running on 1.20.2");
}
#elif BACKEND_1_20_3 || BACKEND_1_20_4
fn main() {
    tellraw(@a, "Running on 1.20.3 or 1.20.4");
}
#elif BACKEND_1_20_5 || BACKEND_1_20_6
fn main() {
    tellraw(@a, "Running on 1.20.5 or 1.20.6");
}
#elif BACKEND_1_21 || BACKEND_1_21_1
fn main() {
    tellraw(@a, "Running on 1.21 or 1.21.1");
}
#else
fn main() {
    tellraw(@a, "Running on another backend");
}
#endif
```

## Rust comparison

If you know Rust, much surface syntax will look familiar. This is a much smaller, Minecraft-specific language, so transfer the shapes below and then apply the differences.

Rust-shaped forms:

- Function declarations and calls: `fn name(value: Int) -> Int { ... }`, `fn name() { ... }`, `pub fn`, and `name(1)`.
- Braces, `//` comments, and semicolons at statement boundaries.
- `let x = expression;` or `let x: Type = expression;`, assignment `x = expression;`, `if condition { ... } else { ... }`, and `while condition { ... }`. Runtime locals can be `Int`, `Bool`, a unit enum type, a struct type, an `Array<T>` type, or a `Task<T>` handle. `Bool` locals support `true`, `false`, `!`, `&&`, `||`, comparisons, and parentheses.
- Integer expressions with `+`, `-`, `*`, `/`, `%`, parentheses, and comparisons.
- Top-level `const`, `enum`, `struct`, `trait`, `impl`, and `use` declarations. Unit enums look like `enum Color { Red, Green = 5, Blue }`.
- Structs look like `struct Point { x: Int, y: Int }` with literals `Point { x: 1, y: 2 }`, field access `p.x`, field assignment `p.x = 3;`, and equality `p == q`.
- Inherent `impl Point { ... }` blocks with by-value `self` methods and associated functions: `fn shifted(self, dx: Int) -> Point { ... }` is called as `p.shifted(2)`, and `fn origin() -> Point { ... }` is called as `Point::origin()`. Generic structs, enums, functions, methods, impl blocks, traits, and trait impls use Rust-like type parameters such as `struct Box<T> { value: T }`, `impl<T> Box<T> { ... }`, `trait Show { fn show(self) -> Int; }`, and `fn identity<T>(value: T) -> T`.
- Arrays look like `Array<Int>`, with literals `[1, 2, 3]`, indexing `values[0]`, index assignment `values[0] = 9;`, and the non-mutating methods `len()`, `push(value)`, `concat(other)`, and `remove(index)`.

Important differences from Rust:

- The root source file starts with `namespace <name>;`, then its `use` declarations, then items. Exactly one `fn main()` or `async fn main()` is required in the root source; it has no parameters and no return value. Included module files must not declare `main`; see Source modules.
- Function parameters and return types are explicit and can be any value type: `Int`, `Bool`, a unit enum type, a struct type, an `Array<T>`, or a `Task<T>` handle. Write `-> Type` to return a value and omit it for a `Void` function. Template parameter types can also be `Selector`, `Text`, and `const Int`. Runtime locals use the same value types. There is no `String`, float, tuple, slice, reference, lifetime, ownership, or borrowing system and no trait objects (`dyn Trait`). Top-level functions, templates, generic functions, inherent methods, associated functions, trait methods, and trait impl methods may be overloaded by parameter signature; see Overloading. Generic type parameters are supported on structs, enums, functions, methods, impl blocks, traits, and trait impls, with explicit arguments or inference. Traits, trait impls, associated types, default methods, supertraits, and trait bounds are supported; there are no `where` clauses, generic associated types, or associated type defaults. Inherent `impl` blocks exist only for declared struct and enum types and take `self` by value; trait impls can also target built-in `Int`, `Bool`, and `Array<T>` types. Enums are unit-only: variants have no payloads, and an enum is a distinct nominal type, not an `Int` alias. Structs are plain records; recursive struct types are allowed only through `Array<T>` fields, while direct recursive containment is rejected. Arrays have the built-in methods `len`, `push`, `concat`, and `remove` and can receive trait methods through trait impls. Templates use compile-time value parameters and cannot be mixed with type generics.
- `if` and `while` conditions are `Bool` expressions. Comparisons from `<`, `<=`, `>`, `>=`, `==`, and `!=` produce `Bool`; combine them with `!`, `&&`, `||`, and parentheses. Selector predicates use `&&` and are a separate form.
- `if` and `while` are statements, not expressions. There is no `match`, `for`, `loop`, `break`, or `continue`. A `while` stops after 1000 iterations per entry.
- `return` is allowed in any function and inside any nested `if` or `while` block. In a function with a declared return type, `return value;` must match that type; in a `Void` function, use `return;`. Functions may perform commands and side effects and still return a value. Runtime recursion is supported up to `max_recursion_depth`; template and compile-time recursion remain rejected.
- There is no `mut`, and a new declaration cannot shadow a visible name. Runtime locals are assigned with `name = expression;`.
- Explicit casts use `as`, and only convert between `Int` and a unit enum (including `Bool`). There are no other `as` conversions.
- Text is not a Rust `String`. A double-quoted literal is a compile-time text value; `let msg = "...";` and `const NAME = "...";` can bind compile-time text. Runtime text exists only inside message expressions.
- A JSON object or array literal is written `json { ... }` or `json [ ... ]`. The `json` prefix is required; a bare `{ ... }` or `[ ... ]` is an NBT literal. JSON literal bodies use strict JSON, including `true`, `false`, and `null`.
- String literals allow only `\"` and `\\` escapes. Comments are `//` only. Integer literals are decimal and do not take underscores.
- `Int` is signed 32-bit. Arithmetic wraps, and `/` and `%` use floor semantics: `-7 / 2` is `-4`, and `-7 % 3` is `2`.
- User-defined methods and associated functions come from inherent `impl Type { ... }` blocks on declared struct and enum types and from trait impls `impl Trait for Type { ... }`, including generic types and generic methods, called as `value.method(...)` and `Type::name(...)`; explicit type arguments use turbofish syntax such as `value.method::<Bool>(...)` and `Type::<Int>::name(...)`. Built-in types and arrays cannot have inherent `impl` blocks, but traits can be implemented for `Int`, `Bool`, and `Array<T>`; the built-in array methods `len`, `push`, `concat`, and `remove` remain available alongside trait methods. There are no closures, macros, or `format!`. `select(@a, p => ...)` is a selector predicate, not a general closure.
- `async fn` declarations, `await`, `spawn`, `Task<T>`, `wait`, and `wait_until` are supported; see Async functions, tasks, and waits. Async functions are explicit: calling an async function requires `await` or `spawn`. Hooks and templates cannot be `async`, and async functions cannot be `pub`. There are no futures, `async` blocks, or `?` operators.
- `self` has two meanings. In selector positions (`execute as self`, `execute at self`, `select(self, ...)`) and template selector arguments inside `execute` blocks or event hooks, it is the current primary Minecraft entity. As the first parameter of a method in an inherent or trait impl, `self` is the by-value receiver value; inside the method body, value expressions use `self` for that receiver. Inside a method, use a real selector such as `@s` when you mean the executing entity.
- `use` imports standard-library modules (`std.exe`, `std.time`, `std.position`, `std.anchor`, and the generated `std.minecraft_*` constant modules) and user modules supplied with includes. Standard modules load automatically when referenced through `use` or a fully qualified name. `use ns.file;` imports every exported value and type name from a module, including every overload of an exported function; `ns.file.name` and `ns.file.Type` are fully qualified references. There are no selective imports, aliases, wildcards, or re-exports. See Source modules. `pub fn` exports a Minecraft function in its module's namespace; module visibility uses `export name;`, which exports that name from both the value and type namespaces. `pub` applies only to non-generic, non-template, synchronous top-level runtime functions; templates and generic functions use `export` instead, and methods cannot be `pub`.

## Program structure

- A source file begins with one `namespace` declaration. Namespaces use lowercase letters, digits, `_`, or `-` and start with a lowercase letter or `_`. The namespace becomes the data-pack namespace for that file's declarations and the prefix in `/function <namespace>:name`. Different modules in one compilation may use different namespaces; the root namespace remains the pack entry.
- `use` declarations come before the `const`, `enum`, `struct`, `trait`, `impl`, `fn`, `async fn`, `pub fn`, and `hook` items. They can import `std.exe`, `std.time`, `std.position`, `std.math`, `std.array`, `std.query`, `std.entity`, `std.team`, `std.effect`, `std.particle`, `std.sound`, `std.world`, `std.player`, `std.item`, `std.predicate`, `std.random`, `std.anchor`, a generated `std.minecraft_*` module, or any included user module, including one in another namespace. See Source modules.
- Then come any number of `const`, `enum`, `struct`, `trait`, `impl`, `fn`, `async fn`, `pub fn`, and `hook` items. `export name;` statements can appear anywhere among top-level items, including before `use`. `hook` is allowed only in the root source. Declaration order does not matter after the imports.
- Exactly one `fn main()` or `async fn main()` is required in the root source. It has no parameters and no return value. It can be empty. Included module files must not declare `main`.
- `fn`, `enum`, `struct`, `trait`, `impl`, `export`, and `hook` are top-level items and cannot be nested. User functions can call functions in the same file and, through imports or fully qualified names, functions exported by other included modules, including modules in other namespaces. Included files are modules, not separate programs.
- Use lowercase ASCII names that are not language keywords. `snake_case` for functions and variables and `UPPER_SNAKE_CASE` for constants is the common style. Function names beginning with `mc_` are reserved, and a declaration cannot shadow a visible name.
- `//` runs to the end of the line. There are no block comments.
- Semicolons end statements; `fn`, `enum`, `struct`, `trait`, `impl`, and `hook` declarations do not take a trailing semicolon. The examples show `;` after `if`, `while`, and `execute` blocks; use that style.

## Source modules

Every source file, including the root, has a module identity `<namespace>.<file stem>`. The file path must end in `.bsl`, and its stem must use lowercase ASCII letters, digits, `_`, or `-` and start with a letter or `_`. For example, `app/util.bsl` with `namespace app;` is module `app.util`. The source given directly to `bsc`, `bsc check`, or `bsc build` is the root module. Extra files loaded with `--include` (repeatable for check, build, and direct compilation) or with `backslash.json` `includes` (for build) are included modules.

The root module is the compilation entry. Only the root may declare `main` and hooks. Included module files contain top-level constants, unit enums, structs, traits, inherent and trait `impl` blocks, functions, templates, `pub fn`, and `export` items, and may declare different namespaces. The root namespace is the pack entry namespace; functions declared in each namespace are emitted under that namespace. The same source function name may exist in different namespaces. Within one namespace, several `pub` functions may share a source name when their parameter signatures differ; they resolve as overloads and receive deterministic suffixed Minecraft names (see Overloading). Two `pub` functions with the same source name and parameter signature in one namespace are a duplicate signature (BSL3009).

Top-level declarations are private to their module unless exported. Export a function, template, constant, enum type, struct type, or trait type with a separate top-level statement, which can appear anywhere among top-level items:

```bsl
export announce;
export LIMIT;
export Color;
```

Only functions, templates, constants, enum types, struct types, and trait types can be exported; `main`, hooks, and impl blocks cannot be exported by name. Generic struct types, enum types, traits, and functions are exported the same way. Exporting an overloaded function name exports all of its overloads, including overloads declared in the same module. Methods and associated functions become available with their type once that type is visible; trait `.method(...)` calls additionally require the trait itself to be exported and imported with `use` (qualified trait names work in bounds and trait impl headers). There are no per-member visibility modifiers. The compiler keeps value and type namespaces separate: a constant or function and an enum, struct, or trait type may share the same name. `export name;` exports that name from both namespaces, and `use` imports both. Exporting the same name twice is a warning (BSL3024) and is deduplicated. `export` controls source-module visibility only. `pub fn` still controls whether a function is emitted as a Minecraft function in its namespace; a `pub fn` is not available to another source module unless it is also exported.

`use ns.file;` at the top of a file imports every name exported by that module, so you can use the names unqualified. There are no selective imports, aliases, wildcard imports, or re-exports. User modules must already be loaded in the compilation with `--include` or build includes; standard modules are loaded automatically. The root is also a module with identity `<namespace>.<root file stem>`; included files can import exported root names the same way, including across namespaces.

An exported name can also be referenced without `use`. Values use `ns.file.name`, types use `ns.file.Type`, and enum variants use `Enum::Variant` or `ns.file.Enum::Variant`. Value references work for functions, templates, constants, and selector constants wherever that kind of name is accepted, including selector positions such as `execute as`, `execute at`, and `entity_count`. Type references work in local type annotations, struct field types and struct literals, trait declarations and bounds, `impl` targets, trait impl headers, generic type arguments, associated type projections, and `as` casts. Generic types, functions, and associated calls use qualified names such as `ns.file.Box<Int>`, `ns.file.wrap_box(1)`, and `ns.file.Box::<Int>::new(1)`. Trait types can be referenced with qualified names such as `ns.file.Show` in bounds and impl headers. Associated functions use `Type::name(...)` or `ns.file.Type::name(...)`; method calls use the receiver value and are available once the receiver's type is visible.

Imported value names conflict with local top-level value declarations and with each other (BSL3026); imported type names similarly conflict in the type namespace. Cross-module imports of the same name still conflict even when the imported functions have different parameter signatures; modules do not merge overload sets. Unknown modules are BSL3002, duplicate module identities are BSL3025, and invalid module file names are BSL3027. Two `pub` functions with the same source name and parameter signature in one namespace are BSL3009; the same source name with different parameter signatures is allowed as an overloaded public group, and the same source name in different namespaces is allowed. As with any visible top-level name, local variables, parameters, local constants, hook bindings, and hook state cannot shadow imported names. Import cycles are allowed. Runtime function recursion is allowed across namespaces; template recursion remains rejected.

Standard-library imports are file-local. An included module that uses `tellraw` or another `std.exe` name unqualified needs its own `use std.exe;`; it does not inherit the root's imports. Fully qualified standard names need no import. Referenced standard modules are loaded automatically for that file. The names that `std.exe` exports are imported by `use std.exe`; local declarations and bindings cannot reuse those names.

### Position module

`std.position` exports `struct Vector3 { x: Int, y: Int, z: Int }` and `fn position() -> Vector3`, which returns the floor of the current execution position on each axis. `Vector3` methods are `add(other)`, `sub(other)`, `scale(factor)`, `distance_squared(other)`, and `manhattan_distance(other)`. Arithmetic follows 32-bit score semantics, including wrapping overflow; `distance_squared` also wraps when a coordinate difference exceeds 46340 in absolute value because the squared term no longer fits in 32 bits. Use it after `use std.position;`:

```bsl
use std.position;
fn main() {
    let here: Vector3 = position();
    let origin = Vector3 { x: 0, y: 0, z: 0 };
    let copy = Vector3 { x: here.x, y: here.y, z: here.z };
    let doubled = copy.scale(2);
    let moved = doubled.add(Vector3 { x: 1, y: 0, z: -1 });
    let offset = moved.sub(here);
    let sum = offset.x + offset.y + offset.z;
    let squared = here.distance_squared(origin);
    let manhattan = here.manhattan_distance(origin);
}
```

Without the import, write the qualified names directly: `let here: std.position.Vector3 = std.position.position();`. The `position_int("x" | "y" | "z")` query remains available as a language-level expression and needs no import.

### Math module

`std.math` exports runtime `Int` helpers: `abs(value)`, `min(left, right)`, `max(left, right)`, `clamp(value, low, high)`, `sign(value)`, `gcd(left, right)`, `pow(base, exponent)`, and `isqrt(value)`. `clamp` requires `low <= high`. `pow` raises to a non-negative exponent and returns 0 for a negative exponent. `isqrt` returns the floor of the square root and returns 0 for negative input. `gcd` uses the absolute values and returns 0 for `gcd(0, 0)`. Arithmetic follows 32-bit score semantics, including wrapping overflow; values whose absolute value is not representable are undefined for `gcd`. Integer `/` and `%` already use floor division and floor remainder, so no separate floor helpers exist.

```bsl
namespace mathdemo;
use std.math;
fn main() {
    let limited = clamp(12, 0, 10);
    let divisor = gcd(12, 18);
    let power = pow(2, 10);
    let root = isqrt(1000);
}
```

### Array module

`std.array` exports free functions over arrays. Arrays keep value semantics, so every function returns a new array and never changes its argument. `array_sum(values)`, `array_min(values)`, and `array_max(values)` take `Array<Int>`; empty input returns 0. `array_reverse(values)`, `array_sorted_ascending(values)`, and `array_sorted_descending(values)` take `Array<Int>` and return a new `Array<Int>`. `array_contains(values, target)` returns `Bool` and `array_index_of(values, target)` returns the first index or -1; both are generic over element type and require a type that supports `==`, such as `Int`, `Bool`, a unit enum, a struct, or an array.

```bsl
namespace arraydemo;
use std.array;
fn main() {
    let numbers: Array<Int> = [3, 1, 4, 1, 5];
    let ordered = array_sorted_ascending(numbers);
    let total = array_sum(ordered);
    let found = array_contains(numbers, 4);
    let index = array_index_of(numbers, 1);
}
```

### Time module

`std.time` exports tick constants `TICK = 1`, `SECOND = 20`, `MINUTE = 1200`, `HOUR = 72000`, and `DAY_CYCLE = 24000` (one day and night cycle). It also exports runtime deadline helpers built on `game_time()`: `elapsed_since(start) -> Int` returns the ticks since `start`, `has_elapsed(start, duration) -> Bool` reports whether `duration` ticks have passed, `deadline_after(duration) -> Int` returns the game time after `duration` ticks, and `deadline_reached(deadline) -> Bool` reports whether the current game time has reached `deadline`. The module is also the import that unlocks `wait(ticks)` and `wait_until(condition)` in async functions.

```bsl
namespace timedemo;
use std.time;
fn main() {
    let start = game_time();
    let deadline = deadline_after(MINUTE);
    let late = has_elapsed(start, SECOND);
    let ready = deadline_reached(deadline);
}
```

### Query module

`std.query` exports `exists(selector) -> Bool`, a template over `entity_count(selector)` that returns true when the selector matches at least one entity. The selector is a compile-time argument, so use a selector literal, `select(...)`, a selector constant, or a hook entity binding.

```bsl
namespace querydemo;
use std.query;
fn main() {
    let any_player = exists(@a);
    let any_tagged = exists(select(@e, p => p.tag == "marked"));
}
```

### Command wrapper modules

These modules provide typed templates over the `mc_*` command wrappers. Every argument is compile-time: selectors are selector literals, `select(...)`, selector constants, `self`, or hook bindings; integer coordinates and counts are `const Int`; text arguments are string or compile-time text values. Runtime locals and runtime query results cannot be passed. Wrapper text is validated by the command wrapper rules, not the full Minecraft grammar, so use identifiers, effect names, particle names, block strings, and values valid for the selected backend.

- `std.entity`: `tag_add(target, tag)`, `tag_remove(target, tag)`, `teleport_to(target, destination)`, `teleport_to_position(target, x, y, z)`, `kill_entity(target)`, `summon_here(entity)`, `summon_at(entity, pos)`, and `summon_at_position(entity, x, y, z)`. `destination` is a selector; `pos` is compile-time text such as `"~ ~1 ~"`; `x`, `y`, and `z` are absolute `const Int` coordinates.
- `std.team`: `ensure(name)` adds the team when missing and sets `collisionRule never` and `seeFriendlyInvisibles false`; `join(name, target)` and `leave(target)` manage membership; `set_collision_rule(name, rule)` accepts `always`, `never`, `pushOtherTeams`, or `pushOwnTeam`; `show_friendly_invisibles(name)` and `hide_friendly_invisibles(name)` toggle friendly invisibility.
- `std.effect`: `INFINITE` is `1000000`; `give(target, effect, seconds, amplifier)` and `give_hidden(target, effect, seconds, amplifier)` apply an effect (`seconds` and `amplifier` are `const Int`); `clear(target, effect)` clears one effect and `clear_all(target)` clears every effect.
- `std.particle`: `spawn_here(name, count)`, `spawn_at(name, pos, count)`, and `spawn_area(name, pos, delta, speed, count)`. `name`, `pos`, `delta`, and `speed` are compile-time text, for example `"minecraft:portal"`, `"~ ~1 ~"`, `"0.5 1 0.5"`, and `"0.2"`; `count` is `const Int`.
- `std.sound`: `play_at(target, sound, source, pos, volume, pitch)`, `play_at_here(target, sound, source, volume, pitch)`, `stop(target, sound)`, and `stop_all(target)`. `source`, `pos`, `volume`, and `pitch` are compile-time text, for example `"master"`, `"~ ~ ~"`, `"1"`, and `"0.8"`.
- `std.world`: `set_block(x, y, z, block)` and `fill(x1, y1, z1, x2, y2, z2, block)` use absolute `const Int` coordinates and a compile-time block string; `set_time(value)` accepts `"day"`, `"night"`, or tick text; `set_weather(kind)` accepts `"clear"`, `"rain"`, or `"thunder"`.
- `std.player`: `set_gamemode(target, mode)` accepts `"survival"`, `"creative"`, `"adventure"`, or `"spectator"`; `add_experience(target, points)` and `set_experience(target, points)` use `const Int` points, while `add_levels(target, levels)` and `set_levels(target, levels)` use `const Int` levels; `show_title(target, message)`, `show_subtitle(target, message)`, and `show_actionbar(target, message)` encode the compile-time `message` as a text component; `clear_title(target)`, `reset_title(target)`, and `set_title_times(target, fade_in, stay, fade_out)` use `const Int` tick values.

```bsl
namespace commanddemo;
use std.entity;
use std.team;
use std.effect;
use std.particle;
use std.sound;
use std.world;
fn main() {
    tag_add(@a, "marked");
    ensure("red");
    join("red", @a);
    give(@a, "minecraft:speed", 30, 1);
    give_hidden(@a, "minecraft:speed", INFINITE, 0);
    spawn_area("minecraft:portal", "~ ~1 ~", "0.5 1 0.5", "0.2", 70);
    play_at_here(@a, "minecraft:entity.player.levelup", "master", "1", "1");
    set_block(1, 64, 1, "minecraft:stone");
    set_weather("clear");
}
```

### Item module

`std.item` builds item stack arguments for item commands. `give_stack(target, stack)` and `give_stack(target, stack, count)` pass a complete target-valid item argument with count 1 or a compile-time `Int` count. `give_custom(target, item, data)` and `give_custom(target, item, count, data)` add custom data `data` to the item `item`; `data` is compile-time text holding an NBT compound such as `"{Probe:1b}"`. On 1.20.1 through 1.20.4 the generated stack uses the NBT suffix form `item{data}`; on 1.20.5 and later it uses the data component form `item[minecraft:custom_data=data]`. All arguments are compile-time.

```bsl
namespace itemdemo;
use std.item;
fn main() {
    give_custom(@s, "minecraft:stick", "{Wand:1b}");
    give_custom(@s, "minecraft:stick", 2, "{Wand:1b}");
    give_stack(@s, "minecraft:stick", 1);
}
```

### Predicate module

`std.predicate` builds entity predicates for the current entity's main hand and returns `Bool`. `holding_item(item)` matches when the main hand holds `item`. `holding_custom(item, data)` additionally requires the custom data compound `data` such as `"{Probe:1b}"`. On 1.20.1 through 1.20.4 the predicate uses the item `nbt` field; on 1.20.5 and later it uses `predicates` with `minecraft:custom_data`. The item and data text must be valid JSON string content for the selected backend, and `predicate_matches` validates the assembled JSON at compile time. Runtime predicate behavior still follows the selected backend.

```bsl
namespace predicatedemo;
use std.predicate;
fn main() {
    let plain = holding_item("minecraft:stick");
    let wand = holding_custom("minecraft:stick", "{Wand:1b}");
}
```

### Random module

`std.random` exports `chance(probability) -> Bool`, where `probability` is compile-time text holding a JSON number from 0 through 1, for example `"0.25"`. Each call evaluates a `minecraft:random_chance` predicate. There is no integer-range random helper: the `random` command is not exposed by the command wrappers, and selectors have no `sort` or `limit` support.

```bsl
namespace randomdemo;
use std.random;
fn main() {
    if chance("0.25") {
        let lucky = 1;
    };
}
```

### Vanilla constant modules

Generated standard modules expose vanilla resource locations as compile-time text constants and numeric registry protocol IDs. Each entry exports `<PREFIX><NAME>` as a text constant holding the resource location and `<PREFIX><NAME>_ID` as an `Int` constant holding the selected backend version's numeric registry protocol ID; the prefix comes from the category module, such as `ITEMS_`, `BLOCKS_`, `ENTITIES_`, `SOUNDS_`, or `PARTICLES_`. The main modules are `std.minecraft_items`, `std.minecraft_blocks`, `std.minecraft_entities`, `std.minecraft_sounds`, `std.minecraft_particles`, and `std.minecraft_effects`; other `std.minecraft_*` modules cover additional registries such as enchantments, potions, attributes, fluids, game events, instruments, and villagers. For example, `std.minecraft_items.ITEMS_DIAMOND_SWORD` is `"minecraft:diamond_sword"` and `std.minecraft_items.ITEMS_DIAMOND_SWORD_ID` is the numeric item registry ID; `std.minecraft_effects.EFFECTS_SPEED_ID` matches the numeric `Id` used in player `ActiveEffects` NBT. Constant names are uppercase ASCII with underscores, so `minecraft:block.note_block.bell` becomes `std.minecraft_sounds.SOUNDS_BLOCK_NOTE_BLOCK_BELL` and `std.minecraft_sounds.SOUNDS_BLOCK_NOTE_BLOCK_BELL_ID`. A name that does not exist in the selected backend is unavailable (BSL3005); `bsc check --backend <version>` checks it against that exact version. Use the modules fully qualified or import them with `use std.minecraft_items;` and use the exported names unqualified.

Module runtime functions are pruned at link time. A module function is emitted only when reachable from the root `main`, hooks, a `pub fn`, or a function the root file would emit by default. Exporting a function alone does not keep it in the pack. Cross-namespace calls and template expansions count as references; functions referenced only by `proc` or opaque raw command text do not. Functions called directly by external `/function` commands must be `pub` or otherwise reachable. Root-file functions keep their existing default emission behavior.

`util.bsl`:

```bsl
namespace app;

use std.exe;

export announce;
export LIMIT;

const LIMIT = 3;

fn announce(message: Text) {
    tellraw(@a, "module: " + message);
}
```

`main.bsl` (the root):

```bsl
namespace app;

use std.exe;
use app.util;

fn main() {
    announce("ready");
    let count = LIMIT;
    tellraw(@a, "value: " + count);
}
```

Compile them with `bsc check main.bsl --include util.bsl` or `bsc build main.bsl --include util.bsl`. Repeat `--include` for more module files. The root here is `main.bsl`, module `app.main`.

Modules do not have to use the root namespace. A file `util.bsl` containing `namespace lib;` is module `lib.util`; a root can import it with `use lib.util;` or call its exported names as `lib.util.name`, and its functions are emitted in the `lib` namespace. Only the root module may declare `main` and hooks.

## Values, variables, and text

- `Int` is the integer type used in arithmetic and comparisons. `Void` denotes no return value. Integer expressions use decimal literals, constants, runtime locals, function parameters, function calls, and runtime queries. They support unary `-` and binary `+`, `-`, `*`, `/`, `%`, parentheses, and Rust-like precedence. There are no bitwise or boolean operators in integer expressions.
- `Bool` is the boolean type for conditions, runtime locals, parameters, and return values. Its literal values are `true` and `false`. Comparisons from `<`, `<=`, `>`, `>=`, `==`, and `!=` between two expressions of the same type produce `Bool`; `!`, `&&`, `||`, and parentheses combine `Bool` expressions. `if` and `while` conditions must be `Bool`, and there is no implicit conversion between `Int` and `Bool`. Comparisons bind tighter than `&&`, which binds tighter than `||`; `!` negates the condition that follows it. `else if` is allowed.
- `const NAME = value;` or `const NAME: Type = value;` declares a compile-time constant. A type annotation is for value constants and accepts `Int`, `Bool`, a declared enum or struct type, or `Array<T>` (including nested arrays); selector, NBT, and text constants stay unannotated. The value may be an `Int` or `Bool` expression, an enum value or enum cast, a selector (`@a` or `select(...)`), an NBT literal, a compile-time text expression, a struct literal, or an `Array<T>` literal. `const` can appear at top level or inside a function or hook.
- Compile-time aggregate constants are evaluated during compilation. A struct literal works with or without an annotation, as in `const ORIGIN = Point { x: 1, y: 2 };`, while an array literal needs an `Array<T>` annotation, as in `const VALUES: Array<Int> = [1, 2];`; an unannotated `const` starting with `[` or `{` keeps its NBT literal meaning. Constant initializers can build struct and array literals, read fields and indexes, apply `len()`, `push()`, `concat()`, and `remove()`, compare aggregates with `==` and `!=`, and combine `Bool` comparisons and conditions. User function calls and methods other than the built-in array methods are rejected, and constants that depend on themselves are compile errors. Scalar field paths of a struct constant, such as `ORIGIN.x`, can be read from later constants and runtime expressions; a whole struct or array compile-time constant still cannot be assigned to a runtime local, passed to a function, returned, placed in a scalar position, or interpolated into raw commands; create a runtime aggregate with `let` or a literal instead. Compile-time aggregates create no runtime storage or array helpers. Type mismatches, unknown fields, and out-of-bounds indexes are compile errors.
- `let name = expression;` declares a runtime value with an inferred type (`Int`, `Bool`, a unit enum, a struct type, or an `Array<T>` type). `let name: Type = expression;` annotates it; `Int`, `Bool`, declared enum and struct types, and `Array<T>` (including nested arrays) are accepted. Assign to it with `name = <same-type expression>;`. There is no `mut` and no shadowing. Names are block-scoped.
- Array literals use `[element, ...]` in runtime value expressions and array constants. A bare `[ ... ]` in an unannotated `const` initializer or an ordinary function-call argument is still an NBT list literal, not a language array value; with an `Array<T>` annotation, `const VALUES: Array<Int> = [1, 2];` is a compile-time array constant. Array method arguments such as `values.concat([6, 7])` are value expressions, so `[ ... ]` there is an array literal. See Arrays.
- `let name = <compile-time text expression>;` and `const NAME = <compile-time text expression>;` bind compile-time text. The initializer starts with a string literal or a `json` object/array literal; further `+` operands may be compile-time text or compile-time integers. A text constant may be used as a complete text argument to `tellraw`, `actionbar`, or an `mc_*` wrapper, as the `predicate_matches` argument, or after a string or JSON literal in a text expression. Text bindings and text constants are compile-time values only: they cannot contain runtime values, cannot be stored as runtime strings, and cannot be reassigned.
- `json { ... }` and `json [ ... ]` are explicit compile-time JSON literals. The body is strict JSON: object keys and strings are double-quoted, and comments and trailing commas are rejected. JSON escapes such as `\"`, `\\`, `\n`, and `\uXXXX` work inside the literal, and the original formatting is preserved.
- Use the `json` prefix. A bare `{ ... }` or `[ ... ]` is an NBT literal, not JSON. JSON literals are compile-time text, not NBT values, and can be used in the text positions above, including text constants, text bindings, text concatenations, and the `predicate_matches` argument. JSON arrays are text data, not a language array type.
- For a message with runtime values, start the message expression with a text literal, either a double-quoted string or a `json` object/array literal, for example `tellraw(@a, "Count: " + count);`. After that first literal, compile-time text locals, text constants, and runtime values can be joined with `+`; runtime values are limited to `Int` expressions and `entity_nbt_text("path")`, so cast a `Bool` or enum value with `as Int` when needed and compute an `Int` for struct or array data first. For example, `tellraw(@a, "Players: " + label + count);` is valid when `label` is compile-time text. A runtime message cannot be stored in a text binding or constant: `let msg = "Count: " + count;` is a compile error.
- String literals use double quotes. The only escapes are `\"` and `\\`; other escapes such as `\n` are rejected.
- `let place = anchor.spawn(x, y, z);` declares a runtime position handle. See the context section.
- NBT values and constants use their own syntax; see the NBT section.

JSON literals are useful for predicate JSON:

```bsl
namespace axecheck;

use std.exe;

const MAINHAND_GOLDEN_AXE = json {
    "condition": "minecraft:entity_properties",
    "entity": "this",
    "predicate": {
        "equipment": {
            "mainhand": {
                "items": ["minecraft:golden_axe"]
            }
        }
    }
};

hook player.hurt_entity(player, _) {
    if predicate_matches(MAINHAND_GOLDEN_AXE) > 0 {
        tellraw(player, "Holding a golden axe");
    };
}

fn main() {}
```

The predicate JSON is resolved at compile time, and its formatting is preserved in the generated predicate file. No runtime string value or score slot is created for the constant.

### Enums and casts

Declare a unit enum at top level with variants separated by commas:

```bsl
namespace enums;

const BLUE = Color::Blue;
const GREEN_NUMBER = Color::Green as Int;

enum Color {
    Red,
    Green = 5,
    Blue,
}

fn main() {
    let color = BLUE;
    let same = color == Color::Blue;
    let ordered = color > Color::Green;
    let number = color as Int;
    let tuned = number as Color;
    let flag = Bool::True == true;
}
```

- An enum variant has no payload. Discriminants start at 0 and increment in declaration order; `Green = 5` sets an explicit compile-time `Int` discriminant, so `Blue` is 6. Variant names and discriminant values must be unique. A trailing comma is allowed. An enum declaration may declare generic type parameters such as `enum Option<T> { None, Some }`; see Generics.
- An enum is a nominal type, not an `Int` alias. Variants are accessed only as `Enum::Variant`; importing a module does not make variant names available unqualified. Enum values compare only with the same enum type, using `==`, `!=`, `<`, `<=`, `>`, or `>=` ordered by discriminant. Arithmetic and unary `-` require `Int`; cast with `as Int` first.
- `as` is the only cast syntax and converts only between `Int` and a unit enum. `enumValue as Int` is always valid. `intValue as Enum` is valid only for a declared discriminant: a compile-time invalid literal, including one in a `let` initializer, is a compile error, while an invalid runtime value reports the `enum-cast` runtime failure. Identity casts such as `Int as Int` and direct enum-to-enum casts, including `Color as Color` or `Bool as Bool`, are rejected; convert between enum types through `Int`.
- `Bool` is a built-in unit enum with `Bool::False = 0` and `Bool::True = 1`. `true` and `false` are equivalent to `Bool::True` and `Bool::False`, and both spellings work without any import, including under `--no-std`. The same cast rules apply: `true as Int` is 1 and `0 as Bool` is `false`.
- Enum values and `Bool` use the same runtime scoreboard slots as `Int`. Compile-time enum constants fold and keep their enum type, so `const BLUE = Color::Blue;` is an enum value while `const GREEN_NUMBER = Color::Green as Int;` is an `Int`.
- To use an enum from another module, export the enum type name with `export name;`, then import the module with `use ns.file;` or qualify the type as `ns.file.Type`. A qualified enum variant is `ns.file.Enum::Variant`.

### Structs

Declare a struct at top level with named fields and their types. A trailing comma is allowed, and at least one field is required:

```bsl
namespace structs;

struct Point {
    x: Int,
    y: Int,
}

struct Segment {
    start: Point,
    end: Point,
    aligned: Bool,
}

fn main() {
    let a = Point { x: 1, y: 2 };
    let b = Point { x: 3, y: 4 };
    let segment = Segment { start: a, end: b, aligned: true };
    let copy = segment;
    copy.start.x = 10;
    let joined = Point { x: segment.start.x, y: copy.start.y };
    let same = joined == Point { x: 1, y: 4 };
    let changed = segment != copy;
    let total = joined.x + joined.y;
}
```

- A struct value is created with `Name { field: value, ... }`. Every field must appear exactly once; missing, unknown, and duplicate fields are compile errors, and field value types must match the declared field types. Fields may be `Int`, `Bool`, a unit enum type, another struct type, or an `Array<T>` type. A struct declaration may declare generic type parameters such as `struct Box<T> { value: T }`; a generic struct literal can write explicit arguments as `Box::<Int> { value: 1 }` or infer them, as described in Generics.
- Structs are nominal. A struct that directly or indirectly contains itself through plain struct fields is rejected because its value would be infinite; recursion through `Array<T>` fields is supported, for example `struct Tree { children: Array<Tree>, value: Int }` and `struct Tree<T> { children: Array<Tree<T>>, value: T }`. Recursive values are finite trees that copy by value and compare recursively with `==` and `!=`.
- Field access uses dot paths such as `p.x` and `segment.start.x`. A path ending at a struct field is a struct value; a path ending at a scalar field is a scalar value usable where that scalar type is accepted.
- `let q = p;` copies a struct value, and `q = p;` copies a struct value into an existing struct local; later field assignments to `q` do not change `p`. Assign fields with `p.x = value;`, nested fields with `pair.left.y = value;`, and a whole nested struct with `pair.left = point;`. Field assignments require the same field type.
- Struct equality supports only `==` and `!=` between two values of the same struct type. Equality compares every field, including nested struct fields and array fields; ordered comparisons (`<`, `<=`, `>`, `>=`), arithmetic, and mixing a struct with a scalar are compile errors.
- Struct values can be function parameters and return values: declare a parameter as `p: Point` and a return type as `-> Point`. Passing or returning a struct copies it by value, so assigning a field on the parameter or returned value does not change the caller's struct. A struct constant is written `const ORIGIN = Point { x: 1, y: 2 };` or with a type annotation, and is evaluated at compile time. Scalar field paths such as `ORIGIN.x` can be used in later constants and runtime expressions. A whole struct constant cannot be assigned to a runtime local, passed to a function, or returned, and structs do not convert implicitly to or from `Int`; see Values, variables, and text and Compile-time versus runtime.
- Structs participate in the type namespace like enums: export a struct type with `export name;`, import it with `use ns.file;`, or qualify it as `ns.file.Point` in annotations, struct literals, `impl` blocks, associated calls, and `Array<ns.file.Point>`.

### Methods and associated functions

An inherent `impl Type { ... }` block adds methods and associated functions to a declared struct or enum type. The block is a top-level item and does not take a semicolon:

```bsl
namespace methods;

struct Point {
    x: Int,
    y: Int,
}

enum Color {
    Red,
    Green = 5,
    Blue,
}

impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }

    fn shifted(self, dx: Int, dy: Int) -> Point {
        self.x = self.x + dx;
        self.y = self.y + dy;
        return self;
    }

    fn touch(self) {
        self.x = self.x + 1;
    }
}

impl Color {
    fn primary() -> Color {
        return Color::Red;
    }

    fn code(self) -> Int {
        return self as Int;
    }
}

fn main() {
    let p = Point::origin();
    let q = p.shifted(2, 3);
    let chained = Point::origin().shifted(1, 1);
    let copy = p;
    copy.touch();
    let color = Color::primary();
    let number = color.code();
    let moved = q.shifted(-1, -1);
    p = moved.shifted(1, 0);
}
```

- An inherent `impl Type { ... }` block may target a declared struct or enum, including an imported or qualified type such as `impl lib.util.Point { ... }`. Built-in types (`Int`, `Bool`, `Array<T>`) cannot have inherent `impl` blocks, but they can receive trait methods through trait impls such as `impl Show for Int { ... }`; see Traits. Generic targets use `impl<T> Box<T> { ... }` for all instantiations of a generic type or `impl Box<Int> { ... }` for one concrete instantiation; see Generics. Methods and associated functions may overload by parameter signature; see Overloading.
- Inside the block, declarations use the normal `fn` syntax. A method has `self` as its first parameter, written without a type annotation and without `&`, `mut`, or a reference. A declaration without `self` is an associated function.
- Methods are called with `value.method(argument, ...)`; associated functions are called with `Type::name(argument, ...)` or `ns.file.Type::name(argument, ...)`. A method can also be called explicitly as a function with the receiver as the first argument, such as `Point::shifted(p, 2, 3)`.
- `self` is passed by value. Methods and functions copy struct and array values, so modifying `self` or its fields only changes the method's copy; the caller's value is unchanged. To update a caller's value, return a new value and assign it, as in `p = p.shifted(2, 3);` or `p = moved.shifted(1, 0);`. Commands and other side effects inside a method still run normally, including in a `Void` method.
- Inside a method body, use `self.field`, `self.field = value;`, `self.values[index] = value;`, `self.nested.field = value;`, `self.other_method(...)`, and `self` as a value argument or return value. `self` is only available inside methods that declare a `self` receiver; using it in an associated function, ordinary function, or `main` is an error.
- Methods and associated functions follow the same function rules as ordinary functions: any value return type or `Void`, early `return`, runtime recursion up to `max_recursion_depth`, and no use in compile-time constant initializers. Method names must be lowercase ASCII, cannot be language keywords, and cannot be `main`, `mc_*`, or `__bs*`. Declarations inside `impl` or `trait` cannot be `pub`. Methods with the same name on one type may overload when their parameter signatures differ, including across generic and concrete impls and between inherent and trait methods. Duplicate signature checks run before generic specialization: repeating a name and normalized parameter signature inside the same impl block or trait declaration, or defining concrete methods with the same name and signature on one concrete type (including inherent and trait impls), is BSL3009. A generic impl method and a concrete impl method with overlapping parameter types can both be declared; a call that matches both is ambiguous (BSL3101). A method may declare its own type parameters in addition to the impl's, as in `fn map<U>(self, value: U) -> Box<U>`, but cannot shadow them. See Overloading.
- Calling an associated function with method syntax (`p.origin()`) or a method with associated-call syntax without the receiver argument is diagnosed. Arrays keep their built-in `len`, `push`, `concat`, and `remove` methods and cannot have inherent `impl` blocks; trait impls may add trait methods.

### Generics

Structs, enums, functions, methods, and `impl` blocks may declare type parameters with Rust-like angle brackets:

```bsl
namespace generics;

struct Box<T> {
    value: T,
}

impl<T> Box<T> {
    fn new(value: T) -> Box<T> {
        return Box { value: value };
    }

    fn get(self) -> T {
        return self.value;
    }
}

impl Box<Int> {
    fn map<U>(self, value: U) -> Box<U> {
        return Box { value: value };
    }
}

enum Option<T> {
    None,
    Some,
}

fn identity<T>(value: T) -> T {
    return value;
}

fn no_option<T>() -> Option<T> {
    return Option::None;
}

fn main() {
    let boxed = Box::new(4);
    let explicit = Box::<Int>::new(7);
    let mapped = boxed.map(true);
    let explicit_map = boxed.map::<Bool>(false);
    let value = identity(3);
    let flag = identity::<Bool>(true);
    let some: Option<Int> = Option::Some;
    let none: Option<Bool> = no_option();
    if boxed.get() == 4 && explicit.value == 7 && mapped.value && !explicit_map.value && value == 3 && flag && some == Option::Some && none == Option::<Bool>::None {
        let ok = 1;
    };
}
```

- Type arguments can be any value type, including nested applications such as `Box<Array<Int>>` or `Option<Point>`. `Name<Arg, ...>` is required wherever a generic type is named; a bare `Box` is an error. `Array<T>` is the built-in generic array type; user generic types use the same type syntax but are nominal and compile-time specialized.
- Generic types are monomorphic per concrete type arguments: `Box<Int>` and `Box<Bool>` are distinct types, and values of different instantiations cannot be assigned or compared. A generic struct's fields substitute the type parameters. Recursion through `Array<T>` fields works, as in `struct Tree<T> { children: Array<Tree<T>>, value: T }`, while direct containment such as `struct Node<T> { next: Node<T> }` is rejected. Generic enums remain unit enums: variants have no payloads, and comparisons and `as` casts follow the normal unit-enum rules for each concrete instantiation.
- A generic function or method may use its type parameters in parameters, return types, locals, struct literals, and enum types. The compiler specializes it automatically for each distinct set of concrete type arguments; there is no runtime type parameter or type reflection. Generic functions, methods, and associated functions follow the unified function model: they may contain commands, return any value type or `Void`, and copy struct and array arguments and results by value.
- Type arguments are inferred from call arguments, struct literal fields, the receiver's type for method calls, and an expected type supplied by an annotated local, a comparison with a known type, a function parameter, or a return type. If a type parameter cannot be inferred, write it explicitly with a turbofish: `identity::<Int>(1)`, `Box::<Int>::new(7)`, `boxed.map::<Bool>(false)`, or `Point::wrap::<Bool>(point, true)`. Generic struct literals and enum variants accept explicit arguments as `Box::<Int> { value: 7 }` and `Option::<Int>::Some`; otherwise their type arguments are inferred from the struct literal's field values or from the expected type, as in `let boxed = Box { value: 7 };`, `let some: Option<Int> = Option::Some;`, and `let none: Option<Bool> = no_option();`.
- An `impl<T> Box<T> { ... }` block specializes its methods for every matching instantiation; a concrete `impl Box<Int> { ... }` block adds methods only to that instantiation. Every impl type parameter must appear in the impl target, type parameters cannot be added to an impl for a non-generic type, and method type parameters cannot shadow impl type parameters. Methods on a generic type may overload by parameter signature across generic and concrete impls. Duplicate signature checks run before specialization: repeating a name and normalized signature in the same impl block or trait declaration is BSL3009, while overlapping methods in a generic impl and a concrete impl are diagnosed as BSL3101 at a call that matches both.
- Generic structs, enums, and functions can be exported with `export name;`, imported with `use`, or referenced with qualified names such as `lib.util.Box<Int>`, `lib.util.wrap_box(1)`, and `lib.util.Box::<Int>::new(1)`. Generic `impl` blocks may live in any included module where their target type is visible.
- Restrictions: type parameters must be unique on a declaration and cannot reuse built-in type names (`Int`, `Bool`, `Void`, `Selector`, `Text`, `Array`, `Task`). Generic functions cannot be `pub`, `main` cannot declare type parameters, and generic functions and methods cannot mix with template parameters (`Selector`, `Text`, `const Int`). Trait bounds such as `T: Show` are supported and may appear on functions, methods, structs, enums, traits, and impls; see Traits. `where` clauses are not supported. Generic functions, methods, and trait methods may call themselves recursively within `max_recursion_depth` once their type arguments are fixed; a recursive generic specialization that keeps creating new type arguments is rejected (BSL3010). Generic functions and methods cannot be used in compile-time constant initializers.

### Traits

Traits declare shared methods and associated types. A trait is a top-level item; a method with a body is a default method, and a trailing `;` declares a required signature:

```bsl
namespace traits;

trait Output {
    type Item;
    fn show(self) -> Self::Item;
    fn twice(self) -> Self::Item {
        return self.show();
    }
}

trait Labeled: Output {
    fn label(self) -> Int;
}

struct Point {
    x: Int,
    y: Int,
}

impl Output for Point {
    type Item = Int;
    fn show(self) -> Self::Item {
        return self.x + self.y;
    }
}

impl Labeled for Point {
    fn label(self) -> Int {
        return self.show() + 10;
    }
}

impl Output for Int {
    type Item = Int;
    fn show(self) -> Int {
        return self * 2;
    }
}

trait Factory {
    fn build(value: Int) -> Self;
}

impl Factory for Point {
    fn build(value: Int) -> Self {
        return Point { x: value, y: value + 1 };
    }
}

fn show_via<T: Output>(value: T) -> T::Item {
    return value.show();
}

fn main() {
    let p = Point { x: 2, y: 3 };
    let a = p.show();
    let b = p.twice();
    let c = p.label();
    let built = Point::build(4);
    let n = 5;
    let d = n.show();
    let e = show_via(p);
    if a + b + c + built.x + built.y + d + e == 5 + 5 + 15 + 4 + 5 + 10 + 5 {
        let ok = 1;
    };
}
```

- Trait declarations support generic parameters (`trait Convert<U>`), supertraits (`trait Labeled: Output`), associated types (`type Item;`), required methods ending in `;`, default methods with a body, and both `self` methods and associated functions (`fn build(value: Int) -> Self;`). Members of a trait are written with `fn` and no `pub`; default methods call other trait methods through `self.method(...)`.
- A trait impl is written `impl Trait for Type { ... }`; generic impls use `impl<T: Output> Output for Box<T> { ... }`. It must define every required method and associated type (`type Item = Int;`), may override a default method, and must match declared method signatures exactly; missing associated types or methods, extra methods that the trait does not declare, or mismatched signatures are errors (BSL3102). A trait impl can target declared structs and enums and built-in `Int`, `Bool`, and `Array<T>` (including `impl<T> Trait for Array<T>`); inherent `impl` blocks remain limited to declared struct and enum types.
- Bounds use Rust-like `T: Trait` syntax on generic functions, methods, structs, enums, traits, and impls; multiple bounds use `+`, as in `fn f<T: Output + Labeled>(value: T)`. Instantiating a generic type or calling a generic function with a type that lacks a required impl is a compile error (BSL3102); an unknown trait name in a bound is BSL3005. Trait methods are dispatched statically for each concrete type; there are no trait objects, `dyn Trait`, `where` clauses, generic associated types (`type Item<T>`), or associated type defaults.
- Associated type projections use `Self::Item` inside a trait or trait impl, `T::Item` for a bounded type parameter, or `<T as Trait>::Item`. They are valid in parameter types, return types, locals, and associated type definitions such as `type Item = T::Item;`.
- Traits live in the type namespace. Export a trait with `export Show;` and import it with `use lib.items;`; importing the exported trait enables `.method(...)` calls in that module. Qualified names such as `lib.items.Show` work in bounds and trait impl headers but do not by themselves enable `.method(...)` calls. A `value.method(...)` call without an imported trait fails (BSL3006); explicit associated calls `Type::method(value, ...)` still resolve through the type's impls.
- A trait method and an inherent method with the same name on the same type may overload when their signatures differ; the same name and parameter signature conflicts (BSL3009). Trait declarations and trait impls may overload methods when parameter signatures differ, and duplicate signatures are BSL3009. Trait method calls resolve against matching overloads; duplicate or overlapping impls for the same trait and type (including `impl<T> Trait for Box<T>` together with `impl Trait for Box<Int>`) are rejected (BSL3102), and a supertrait must also be implemented for the same type.
- Restrictions: traits, trait methods, and trait impl methods cannot take template compile-time parameters (`Selector`, `Text`, `const Int`), trait and impl methods cannot be `pub`, and expanding recursive generic specializations are rejected (BSL3010). Trait methods may recurse within `max_recursion_depth` and cannot be used in compile-time constant initializers.

### Arrays

Arrays use the built-in generic type `Array<T>` with a dynamic length. The element type `T` can be `Int`, `Bool`, a unit enum, a struct, or another `Array<U>`.

```bsl
namespace arrays;

struct Item {
    id: Int,
    weight: Int,
}

fn main() {
    let values: Array<Int> = [3, 1, 4];
    let pushed = values.push(5);
    let joined = pushed.concat([6, 7]);
    let removed = joined.remove(1);
    let count = removed.len();
    let first = removed[0];
    removed[0] = 9;
    let grid: Array<Array<Int>> = [[1, 2], [3, 4]];
    let cell = grid[1][0];
    let empty: Array<Int> = [];
    let items = [Item { id: 1, weight: 2 }];
    let extra = items.push(Item { id: 3, weight: 4 });
    let same = removed == [9, 4, 5, 6, 7];
    let total = 0;
    let index = 0;
    while index < removed.len() {
        total = total + removed[index];
        index = index + 1;
    };
}
```

- Array literals are written `[value, value, ...]`; a trailing comma is allowed. Every element must have the same type. An empty literal `[]` takes its element type from an expected `Array<T>` context, such as an annotated local `let empty: Array<Int> = [];`, an annotated constant `const EMPTY: Array<Int> = [];`, a struct field, or an array method argument; where no expected element type exists it is a compile error.
- Index reads use `values[index]`, where the index is an `Int` expression and indexing starts at 0. Index reads, index assignment, and `remove` require `0 <= index < len`; on a runtime array an out-of-bounds index reports the `array-index` runtime failure, while in a constant initializer it is a compile error. Indexing a non-array value or using a non-`Int` index is a compile error.
- Indexed assignment writes an existing element: `values[index] = value;`. For an array field of a struct, write `bag.tags[0] = 7;` or `bag.items[1] = Item { id: 3, weight: 4 };`. Indexed assignment never grows an array; use `push`. Nested indexed assignment such as `grid[0][0] = 1;` and field assignment through an array element such as `items[0].id = 5;` are not supported yet; assign the whole element instead with `items[0] = Item { id: 5, weight: 4 };`.
- Array methods are built in and return new arrays without mutating the receiver: `len()` returns the length as `Int`; `push(value)` appends one element; `concat(other)` appends all elements of another array of the same type; `remove(index)` returns the array without the element at `index`. Wrong argument counts, wrong element or array types, non-`Int` `remove` indexes, and unknown methods are compile errors. Arrays cannot have user `impl` blocks.
- Arrays have value semantics: `let copy = values;` creates an independent copy, and changing `copy[0]` or reassigning `copy` does not change `values`. Struct copies also copy their array fields.
- Traverse arrays with `while` and an index counter, as in the example. There is no `for` loop, iterator, slice, in-place push/pop, sorting, or array length type parameter.
- Arrays and structs containing arrays support `==` and `!=` between values of the same type, comparing lengths and elements in order. Ordered comparisons (`<`, `<=`, `>`, `>=`) and arithmetic on arrays are compile errors.
- Structs can have `Array<T>` fields. Read a field array with `bag.tags`, read an element field with `bag.items[0].id`, and pass a field array to methods such as `bag.tags.push(8)`. Assigning a whole struct or array copies it. A recursive struct such as `Tree` is constructed from leaves with `children: []` and nested by putting child structs in the array literal; cyclic object graphs are impossible.
- Arrays can be function parameters and return values: declare `values: Array<Int>` or `-> Array<Int>`. Passing or returning an array copies it by value, so mutating the parameter or returned value does not change the caller's array. Because `[ ... ]` in an ordinary function-call argument is still an NBT list literal, bind an array literal to an annotated local before passing it, as in `let base: Array<Int> = [1, 2]; take(base);`.
- An array constant requires an `Array<T>` annotation, as in `const VALUES: Array<Int> = [1, 2];`, and is evaluated at compile time. Compile-time expressions over array constants support indexing, `len()`, `push()`, `concat()`, `remove()`, and structural `==` and `!=`; the result can feed later constants, such as `const FIRST = VALUES[0];` and `const MORE = VALUES.push(3);`. A whole array constant cannot be assigned to a runtime local or indexed at runtime (use a scalar constant); compile-time arrays can be consumed as execute matrices in list positions, but there is no general array broadcast or matrix value in ordinary expressions. Inside an unannotated `const` initializer or an ordinary function-call argument, `[ ... ]` keeps its NBT list literal meaning; array method arguments such as `concat([6, 7])` or `push([1, 2])` accept array literals in both runtime and constant expressions.
- Arrays participate in the type namespace: export/import/qualify a struct or enum type used as an element type, as in `Array<Point>` or `Array<ns.file.Point>`.

### Compile-time versus runtime

The compiler needs to know the shape of the data pack before it emits commands. These positions are compile-time: `namespace` and `use` names, `const` initial values, enum discriminants, selector predicates, hook event names and filters, hook periods, stat thresholds, `wait` ticks, `mc_*` wrapper arguments, raw command interpolation, NBT literals and paths, `execute positioned` coordinates and matrix list operands (including `Array<Int>` constants), and anchor spawn coordinates. Template arguments for compile-time parameters must also be compile-time values, and inside a template those compile-time parameters can be used in these positions. Constant initializers additionally evaluate compile-time struct and array aggregates, including field and index reads, non-mutating array methods, and structural `==` and `!=`; see Values, variables, and text. A scalar field path of a struct constant, such as `ORIGIN.x`, can also be read in a runtime expression, while a whole aggregate constant cannot be used as a runtime value.

Runtime values come from `let` locals (including `Bool`, enum, struct, and array locals and struct fields), function parameters of any value type (including template runtime parameters and `self`), hook payloads, query expressions, function and method call results, and template call results. They can be used in expressions, conditions, message text, score writes, and command effect arguments where noted. A runtime value cannot be placed in a compile-time position. `bsc check` reports these mismatches.

Compile-time struct and array constants:

```bsl
namespace constants;

struct Point {
    x: Int,
    y: Int,
}

const ORIGIN = Point { x: 1, y: 2 };
const POINTS: Array<Point> = [Point { x: 3, y: 4 }, ORIGIN];
const SAME: Bool = POINTS[0] == Point { x: 3, y: 4 };
const TOTAL: Int = ORIGIN.x + POINTS[1].y + POINTS.len();

fn main() {
    let origin_x = ORIGIN.x;
    let total = TOTAL;
}
```

## Functions and control flow

- `fn name(parameter: Type, ...) -> Type { ... }` defines a function that returns a value of any value type: `Int`, `Bool`, a unit enum type, a struct type, or an `Array<T>` type. It may issue commands, use an `execute` block, create or destroy anchors, and still return a value; there is no pure/procedure split.
- `fn name(parameter: Type, ...) { ... }` defines a `Void` function with no return value.
- Parameters and return types require explicit type annotations; template parameter types are described below. Struct and array arguments and results are copied by value: changing a parameter or a returned value does not change the caller's copy.
- User functions can call other user functions in the same file before or after their declaration. Runtime functions may recurse directly or mutually within `max_recursion_depth`; see Runtime recursion and failures. A function may declare type parameters, as in `fn identity<T>(value: T) -> T { return value; }`, and is called with inferred arguments or a turbofish such as `identity::<Int>(1)`; see Generics.
- `return value;` returns from a value-returning function, and `return;` returns from a `Void` function. `return` may appear inside `if` or `while` at any nesting depth. A value-returning function must return a matching value on every path; use a local accumulator if you prefer a single exit.
- `pub fn name()` on a no-argument top-level runtime function exports it as the Minecraft function `<namespace>:name`, callable with `/function`. `pub` applies only to non-generic, non-template, synchronous top-level runtime functions; `pub` is rejected on templates and generic functions (BSL2002) and on methods (BSL2001). When two or more `pub` functions share a source name in one namespace, all of them use deterministic suffixed Minecraft names; see Overloading. `main` is always exported. `pub` is not module visibility; use `export name;` to make a function available to other source modules.
- `main` is `fn main()` or `async fn main()` with no parameters and no return value. It is the required entry point but must be started manually with `/function <namespace>:main`, and only one instance may be active in a namespace at a time. A synchronous `main` finishes during the call; an async `main` suspends and resumes on later ticks.
- `if <condition> { ... } else if <condition> { ... } else { ... };` chooses a branch. `while <condition> { ... };` repeats until the condition is false or 1000 iterations have run in that entry, whichever comes first. There is no `break`, `continue`, `for`, or `match`.
- Blocks introduce scopes. A declaration in a nested block cannot reuse a visible name.

This complete program shows a side-effecting function returning `Int`, an early return inside `if`, a struct parameter and return, calls, and `main`:

```bsl
namespace helpers;

use std.exe;

struct Point {
    x: Int,
    y: Int,
}

fn doubled(value: Int) -> Int {
    tellraw(@a, "doubling " + value);
    if value < 0 {
        return 0;
    };
    return value * 2;
}

fn shift(point: Point, dx: Int) -> Point {
    return Point { x: point.x + dx, y: point.y };
}

fn main() {
    let moved = shift(Point { x: 1, y: 2 }, 21);
    let answer = doubled(moved.x - 1);
}
```

`doubled` issues a command and returns `Int`, and `shift` takes and returns a struct by value. Call `/function helpers:main` to run this program. Without a hook, nothing runs until you call `main`.

### Async functions, tasks, and waits

- `async fn name(...) -> Type { ... }` and `async fn name(...) { ... }` declare suspendable functions. Their bodies use the same statements and value types as synchronous functions and may contain `await`, `spawn`, `wait`, and `wait_until`. Async functions may be top-level functions, exported module functions, methods, associated functions, generic functions, trait methods, and overload members. A hook cannot be declared `async`, and a template cannot be `async`. An `async fn` cannot be `pub`; use `export name;` to make it available to other source modules. A trait declaration's `async` marker must match its implementation.
- Every call to an async function must be `await`ed or `spawn`ed; calling one as an ordinary statement or value is rejected. `await f(args)` runs `f` immediately in the current task chain until it first suspends or finishes, and returns its result when it finishes. `await` is allowed only inside an `async fn` and not inside an `execute` block, a `while` condition, or a template body. Any runtime type may be awaited or spawned, including `Bool`, enums, structs, arrays, and `Task<T>`.
- `spawn f(args)` starts `f` immediately in the current task chain until its first suspension or completion and returns a `Task<T>` handle, where `T` is the async function's return type (a `Void` async function produces a `Task` handle). The task may already be complete when `spawn` returns. `spawn` is allowed in synchronous and async functions, methods, hooks, and `main`, but not in an `execute` block or a template body.
- `Task<T>` is a built-in type and needs no import. Handles can be copied, stored in locals, structs, and arrays, and passed to functions; copies share one task identity. `Task` handles and aggregates containing them do not support `==` or `!=`. `await handle` waits until the task completes and returns its result; awaiting an already completed task again returns the same result. A completed result and task frames are released when the last handle is dropped.
- `handle.cancel();` requests cooperative cancellation of a running or suspended task. Cancellation takes effect at the task's next suspension point (`await` or a wait); a running synchronous segment is not interrupted. Cancelling a completed or already cancelled task does nothing.
- `await wait(<compile-time ticks>);` or `await std.time.wait(<compile-time ticks>);` suspends the current async function for 1 through 1,000,000 game ticks. The unqualified spelling requires `use std.time;`; the fully qualified spelling loads the standard module automatically. `std.time` provides `TICK` (1), `SECOND` (20), `MINUTE` (1200), `HOUR` (72000), and `DAY_CYCLE` (24000) plus runtime deadline helpers. `await wait_until(<Bool expression>);` suspends until the condition first evaluates to true. The condition is a runtime `Bool` expression reevaluated on every tick and may call functions or read runtime values. Both `wait` and `wait_until` require the standard library (`use std.time;` or a fully qualified `std.time` call) and are unavailable under `--no-std`; `spawn`, `await`, `Task<T>`, and `Bool` remain available under `--no-std`.
- A synchronous hook or `main` can call `spawn`, and an async function can be called from a hook with `spawn`, but hook bodies themselves cannot use `await` or be declared `async`. An `execute` block can call only synchronous functions: it cannot contain `await`, `spawn`, or a call to an async function.
- Async scheduling uses a generated tick phase that runs before user tick hooks and is omitted when the program has no async functions or tasks. When a tick makes a wait or task ready, it resumes in that same tick: the active `main` resumes first, then ready tasks in ascending spawn slot order. Readiness is snapshotted at the start of the scheduling phase, so a task spawned or made ready during a tick resumes on the next tick, except for the immediate synchronous part of `spawn` itself. `spawn` captures the current execution context (executor, position, and dimension) and restores it whenever the task resumes; with no context it uses the default context. A pack load or `/reload` resets in-progress async state, spawned tasks, and the active task count; tasks do not persist across reloads.
- `max_concurrent_tasks` (default 64) bounds active started spawn tasks; `main` and finished tasks whose results are still retained by handles do not count. Exceeding the limit reports the `task-limit` runtime failure. A runtime failure cancels the failing task chain and propagates cancellation to tasks waiting on it; a root failure reports `[bsc] runtime failure: <category>` once, and propagated cancellation is not reported again. `max_concurrent_tasks` is a compile option: set `"max_concurrent_tasks": <positive integer>` in `backslash.json` or pass `--max-concurrent-tasks <n>` to `check`, `build`, or direct compilation; CLI overrides config, and config overrides the default. `.bslir` compilation uses recorded limits unless overridden by CLI or, for `build`, `backslash.json`.

```bsl
namespace async_demo;

use std.exe;
use std.time;

async fn produce(value: Int) -> Int {
    await wait(2);
    return value * 2;
}

async fn main() {
    let task = spawn produce(4);
    let result = await produce(3);
    await wait_until(result == 6);
    let spawned = await task;
    tellraw(@a, "done");
}
```

### Overloading

Top-level functions, templates, generic functions, inherent methods, associated functions, trait methods, and trait impl methods may share a name when their parameter signatures differ. Each overload is a separate declaration and must have a distinct parameter signature; the return type is not part of the signature and does not participate in resolution.

```bsl
namespace overloads;

use std.exe;

fn show(value: Int) -> Int {
    return value;
}

fn show(value: Bool) -> Int {
    if value {
        return 1;
    }
    return 0;
}

fn show(value: Int, label: Text) -> Int {
    tellraw(@a, label);
    return value;
}

fn main() {
    let a = show(5);
    let b = show(true);
    let c = show(5, "count");
}
```

- Overload candidates are selected by argument count, parameter type and compile-time category (`Selector`, `Text`, `const Int` versus runtime value types), generic type arguments and trait bounds, and match of the actual argument expressions. There are no implicit conversions: `Int` and `Bool` are distinct, enums are nominal, and struct and array types must match exactly. The return type never selects an overload. There is no overload priority rule: `fn f(value: Int)` and `fn f(value: const Int)` can coexist at the same arity, but an integer literal or compile-time constant matches both (BSL3101 ambiguity); only a runtime `Int` local uniquely matches the `Int` overload, so avoid mixing runtime `Int` and `const Int` overloads at the same arity.
- The same rules apply to methods and associated functions. For example, `Point::shifted(self, dx: Int)` and `Point::shifted(self, dx: Int, dy: Int)` can coexist on one type; method calls resolve using the receiver's type and the remaining arguments. A trait method and an inherent method with the same name on one type may coexist when their signatures differ; trait method calls still require the trait to be exported and imported with `use` when called with method syntax.
- Template functions participate in overload sets. A call with compile-time arguments such as a string or selector resolves to a template candidate, while a call with runtime values resolves to an ordinary or generic candidate. Generic functions and generic methods resolve by inferring type arguments and checking trait bounds; bounds must be satisfied for a candidate to match.
- Two declarations with the same name and the same parameter signature are a duplicate signature (BSL3009). For generic declarations, signatures are compared after normalizing type parameters and bounds, before generic specialization: duplicate signatures within one generic impl, one concrete impl, or one trait declaration are BSL3009. A generic impl method and a concrete impl method with overlapping parameter types can both be declared (for example `impl<T> Box<T> { fn pick(self, value: T) }` and `impl Box<Int> { fn pick(self, value: Int) }`); a call that matches both, such as `b.pick(2)` on `Box<Int>`, is ambiguous (BSL3101).
- A call with no candidate for the given arity or type-argument count, or that matches more than one overload, fails with BSL3101. A call whose arity matches but whose argument types fit no candidate fails with BSL3102. Diagnostic notes list the candidate or matching overloads.
- Module `export name;` exports every overload of that function, and `use` imports the whole overload set. Two modules importing the same exported name still conflict (BSL3026); overload sets are not merged across modules.
- `pub` applies only to non-generic, non-template, synchronous top-level runtime functions; templates, generic functions, and methods cannot be `pub`. Only eligible `pub` functions count toward a public overload group: when a namespace has exactly one `pub` function with a source name, its Minecraft function keeps the unsuffixed name `<namespace>:<name>`, even if same-named private, template, or generic functions exist. When two or more `pub` functions in one namespace share a source name, every one of them uses the suffixed name `<source>__<readable>_<hash16>`:
    - `<readable>` is `void` for a parameterless function, otherwise the parameter tokens joined by `_`: `int`, `bool`, `e_<enum>`, `s_<struct>`, `array_<inner>`, `selector`, `text`, `const_int`. For user types, the readable token uses only the declared type name with any module prefix removed, lowercased, with characters outside `a`-`z`, `0`-`9`, and `_` replaced by `_`: `Point` becomes `s_point`, `Color` becomes `e_color`, `Box<Int>` becomes `s_box_int_`, `Array<Point>` becomes `array_s_point`, and `Box<Box<Int>>` becomes `s_box_box_int__`. The readable part is truncated to 64 bytes.
    - `<hash16>` is 16 lowercase hexadecimal digits of FNV-1a 64-bit (offset `0xcbf29ce484222325`, prime `0x00000100000001b3`) over `pub|` followed by the parameter tokens in order, each `v:<canonical type>`, joined by `;` with no trailing `;`. Parameter names do not participate, and declaration order and function bodies do not affect the hash.
    - Canonical type names keep original case and full module qualification: `Int`, `Bool`, `Array<T>`, and generic instantiations such as `Box<Int>`. A type declared in the root module uses its simple name (`Point`, `Color`). A type declared in an included module uses `__bs_m_<namespace>.<file stem>.<TypeName>` even when the function is in that same module (for example `__bs_m_typelib.types.Point`, `__bs_m_typelib.types.Box<Int>`, `__bs_m_modpubcontent.modpub.LocalPoint`); standard-library types use the same form (for example `__bs_m_std.position.Vector3`). The hash always uses the complete canonical names and full parameter list; readable truncation does not affect it.
    - Examples of the computed suffix: a one-parameter `pub fn value(input: Int)` gives `value__int_eb52fb1a066a8e71` (hash input `pub|v:Int`); `pub fn value(input: Bool)` gives `value__bool_0c777efd7de64320` (`pub|v:Bool`); `pub fn value()` gives `value__void_6c46090e2730d788` (`pub|`); `pub fn value(input: Box<Int>)` with a root-module `Box` gives `value__s_box_int__bdad64634b90e57a` (`pub|v:Box<Int>`); `pub fn qualified(input: Point)` where `Point` is declared in included module `typelib` file `types` gives `qualified__s_point_880ac27bc75fefc2` (`pub|v:__bs_m_typelib.types.Point`). A lone `pub fn only(input: Int)` keeps `only`, and a lone `pub fn value(input: Bool)` keeps `value` even when a private `fn value(input: Int)` exists. Source calls still write `value(1)` and `value(true)`, and the generated pack contains `data/overloads/functions/<public-name>.mcfunction`.
    - Adding a second `pub` overload for an existing name changes the public Minecraft name of the existing function; this is a breaking change for external `/function` callers. Editor hover and completion show the mapped public name as `[public: <namespace>:<name>]`.

### Runtime recursion and failures

- Runtime functions may call themselves directly or mutually, including across modules and through methods, associated functions, generic specializations, and trait methods. Each active call in the chain consumes one call-frame slot, bounded by `max_recursion_depth` (default 64). Calls made from `execute` blocks count toward the depth. A call that would exceed the limit reports `recursion-limit` and stops the current synchronous entry.
- Template functions still cannot be recursive, directly or mutually, and compile-time constant evaluation cannot recurse. A recursive generic specialization that keeps producing new type arguments is rejected with BSL3010.
- Runtime failures print a fixed single-line message to chat and the server log: `[bsc] runtime failure: <detail>`. Current categories are:
    - `[bsc] runtime failure: recursion-limit (max_recursion_depth=<n>)` when the call-frame limit is exceeded.
    - `[bsc] runtime failure: array-index` for an out-of-bounds runtime array index read, assignment, or `remove`.
    - `[bsc] runtime failure: enum-cast` for an invalid runtime `Int as Enum` conversion.
    - `[bsc] runtime failure: task-limit` when a `spawn` would exceed `max_concurrent_tasks`.
    - `[bsc] runtime failure: task-cancelled` when a task is cooperatively cancelled at a suspension point.
    - `[bsc] runtime failure: internal` for an internal runtime failure.
- A root failure is reported once per failure chain; later failure checks in the same chain are suppressed. In a task chain, a failure cancels the failing task and propagates cancellation to tasks waiting on it without reporting the propagated cancellation again. After reporting, generated code stops the current synchronous entry (`main`, a hook, or a `pub fn` invoked by Minecraft), stops or cancels the current task chain, and clears runtime call frames. Later calls to `main`, hooks, or public functions start fresh, and a failure in one entry does not prevent later entries from running.
- `max_recursion_depth` is a compile option. Set it in `backslash.json` as `"max_recursion_depth": <positive integer>` (1 through 4294967295) or with `--max-recursion-depth <n>` on `check`, `build`, and direct compilation. For `bsc build`, the CLI value overrides a valid `backslash.json` value, which overrides the default 64; `check` and direct compilation use the CLI value or the default. Non-positive, non-integer, out-of-range, or null values are rejected, and a malformed `backslash.json` still fails even when the CLI supplies a valid value. Compiling `.bslir` uses its recorded limit unless a CLI value overrides it; `bsc build` also applies a valid `backslash.json` value, while direct compilation ignores the config. The effective `max_recursion_depth` and the other limits are recorded in the pack's `.bsc-pack.json` `limits` object.

### Template functions

- A function with at least one compile-time parameter is a template. The compile-time parameter types are `Selector`, `Text`, and `const Int`; runtime parameters of any value type (`Int`, `Bool`, a unit enum, a struct, or `Array<T>`) can be mixed with them. Example: `fn announce(target: Selector, message: Text, times: const Int) { ... }` or `fn shift(point: Point, dx: const Int) -> Point { ... }`. A function with only runtime parameters is ordinary. Runtime struct and array arguments are copied by value like ordinary parameters. Templates cannot declare type parameters, and generic functions cannot declare compile-time parameters.
- A compile-time argument must be a compile-time value. A `Selector` argument accepts selector syntax valid in that call position (`@a`, `select(...)`, a selector constant, or a hook entity binding). A `Text` argument accepts a compile-time text value such as a string or JSON literal, a text constant, or a compile-time text expression. A `const Int` argument accepts a compile-time integer expression. Runtime locals and runtime query results cannot fill compile-time parameters.
- Template calls are specialized for their compile-time arguments and expanded into the caller; they do not create a Minecraft function named after the template. The compiler may still split generated control flow into internal helper functions, so expanded commands are not guaranteed to appear directly in the caller's `.mcfunction` file. Templates may return any runtime value type or `Void`, and may contain commands and side effects. A returned value is a runtime value, and the call cannot be used as a compile-time value in `const`, selector predicates, `wait`, or command-wrapper arguments. A template returning a value follows the same return and type rules as an ordinary function.
- Templates cannot be `pub`, cannot call themselves recursively, cannot be declared `async`, and cannot contain `await` or `spawn`. They can be called from ordinary functions, hooks, `execute` blocks, and other source files (including the root) when exported with `export`. Compile-time parameters can be used in compile-time positions inside the template body, including raw-block interpolation.
- Templates may overload other templates, generic functions, and ordinary functions with the same name. Overload resolution uses the compile-time category of each argument and the runtime types of the rest; see Overloading.

```bsl
namespace templates;

use std.exe;

fn announce(target: Selector, message: Text) {
    tellraw(target, message);
}

fn scaled(value: Int, factor: const Int) -> Int {
    return value * factor;
}

struct Point {
    x: Int,
    y: Int,
}

fn shifted(point: Point, dx: const Int) -> Point {
    return Point { x: point.x + dx, y: point.y };
}

fn main() {
    announce(@a, "hello");
    let result = scaled(2, 5);
    let moved = shifted(Point { x: 1, y: 2 }, 3);
}
```

## Selectors

Minecraft target selection uses selector literals or `select`.

- Selector literals are exactly `@a`, `@e`, `@p`, `@r`, and `@s`. They do not accept selector arguments such as `@a[tag=x]`; use `select` for filtering.
- `select(base, binder => predicate)` filters a base selector. `base` must be `@a`, `@e`, `@p`, `@r`, `@s`, or `self`. The binder is an ordinary identifier, commonly `p`.
- A predicate is a conjunction (`&&`) of one or more of these forms:
    - `p.type == "minecraft:zombie"` or `p.type != "minecraft:zombie"`
    - `p.tag == "name"` or `p.tag != "name"`
    - `p.gamemode == "survival"|"creative"|"adventure"|"spectator"` or the same with `!=`
    - `p.nbt == "{...}"`
    - `p.distance <= N` or `p.distance >= N`
    - `p.scores.<objective> <op> N` or `p.entity_score.<key> <op> N`
- Selector rules:
    - There is no `||` and no general negation of a predicate. Use `&&` and the supported `!=` forms.
    - `distance` supports only `<=` and `>=`. Score comparisons support `<`, `<=`, `>`, `>=`, and `==`; `!=` on a score predicate is rejected.
    - Values in predicates must be compile-time expressions. Runtime locals and runtime queries cannot be used in selector predicates.
    - A selector may contain only one `gamemode` predicate. `p.nbt` supports only `==`. Type, tag, and gamemode string values must be valid.
    - `p.scores.<objective>` reads an existing vanilla scoreboard objective. `p.entity_score.<key>` reads a key managed by `entity_score` and `set_entity_score`.
    - `p.distance` is measured from the current execution position, so set the execution position with `execute` when needed.
- Selectors may be stored in `const`. Both the bare selector and `select` forms are allowed:

    ```text
    const ALL = @a;
    const ACTIVE = select(@a, p => p.gamemode != "spectator");
    ```

- A selector constant can be used in `execute as`/`at`, as the first argument of `tellraw`, `actionbar`, or `play_sound`, in `entity_count`, and in `mc_*` wrapper arguments. It cannot be used as the base of another `select`.
- `entity_count(selector)` returns the number of matched entities as an `Int`.

The `select` predicate is not a Rust closure and the binder is not a runtime value. It is a compile-time description of a selector.

Here is a complete program that uses a selector constant:

```bsl
namespace serverstats;

use std.exe;

const ACTIVE = select(@a, p => p.gamemode != "spectator");

hook tick(period = 20) {
    tellraw(ACTIVE, "Active players: " + entity_count(ACTIVE));
}

fn main() {}
```

## Context and execute

Commands and runtime queries act on an execution context: a primary entity (`@s`), a position, a rotation, and a dimension. The `execute` statement sets that context in a block.

- `execute as <selector> { ... };` sets the primary entity.
- `execute at <selector|self|anchor> { ... };` sets position, rotation, and dimension from the target.
- `execute positioned <x> <y> <z> { ... };` sets an absolute position from compile-time `Int` coordinates. There is no relative `~` or caret syntax here.
- `execute in "<dimension>" { ... };` sets the dimension, for example `"minecraft:overworld"`.
- `execute at nearest_block("<block>", <radius>) { ... };` moves to the nearest matching block within radius 1 through 16.
- `execute at each_block("<block-or-#tag>", <radius>) { ... };` runs the body at every matching block in range.
- `execute at target_block("<block>") { ... };` moves to the first matching block along the current view ray.
- The regular `as`, `at`, `positioned`, and `in` clauses can be combined, except that `at` and `positioned` cannot both appear. The three block-search forms cannot be combined with `as`, `in`, `positioned`, or another `at`; nest another `execute` to add context.
- Block-search arguments accept a block ID, an optional block-state string, or a `#namespace:path` block tag. `nearest_block` and `each_block` require a compile-time radius from 1 through 16.
- List operands make an execute matrix. Any compile-time operand of `as`, `at`, `in`, each `positioned` coordinate, or a block-search block or radius can be written `[value, ...]`. Selector lists hold selectors, `self`, selector constants, or `select(...)` expressions. Text lists for `in` and block search hold compile-time text expressions (string literals, text constants, or `+` concatenation); a single non-list text operand is still a string literal. Integer coordinate and radius lists hold compile-time `Int` expressions, an inline `[ ... ]` integer list, or an `Array<Int>` constant such as `const XS: Array<Int> = [2, 0, 2];`. Elements must be homogeneous compile-time values; runtime arrays, runtime locals, and non-`Int` arrays such as `Array<Bool>` are compile errors. There is no general list type for selectors or text outside these operand positions.
- Matrix consumption deduplicates and sorts each list before expansion. Integers sort numerically; resolved selectors, dimensions, and block IDs sort by Unicode code point order of their compiled text. Spellings that resolve to the same selector, text, or block value collapse. Sorting and deduplication affect only the matrix; ordinary `const` arrays and runtime arrays keep their definition and value order, so `XS[0]` above remains 2.
- Multiple list operands expand as a Cartesian product in written clause order from outside to inside: earlier clauses vary outermost and later clauses vary fastest. The three `positioned` coordinates act as separate x, y, and z axes in that order, and a block search uses block then radius. Empty `[]` is valid and expands to zero invocations, so the body does not run. Each expanded branch is emitted and guarded independently in expansion order; a runtime failure in one branch stops later branches of the same statement. Expansion uses ordinary `execute` commands on every backend and never function macros.
- Expansion is limited by `max_matrix_expansion` (default 4096), counted after deduplication and sorting. Exceeding the limit is a compile-time `BSL3102` error rather than silent truncation. Set it in `backslash.json` as `"max_matrix_expansion": <positive integer>` (1 through 4294967295) or with `--max-matrix-expansion <n>` on `check`, `build`, and direct compilation. For `bsc build`, the CLI value overrides a valid `backslash.json` value, which overrides the default; `check` and direct compilation use the CLI value or the default. Compiling `.bslir` uses its recorded limit unless a CLI value or, for `bsc build`, a valid `backslash.json` value overrides it. The effective limit is recorded in `.bsc-pack.json` and `.bslir` v3.
- For example, this statement expands 16 branches: selector outermost (`@a`, then `@e`), x coordinate next (`0`, then `2`), z coordinate next (`0`, then `1`), and dimension innermost (`minecraft:overworld`, then `minecraft:the_nether`):

    ```bsl
    namespace matrix;
    use std.exe;
    fn main() {
        const XS: Array<Int> = [2, 0, 2];
        execute as [@e, @a] positioned XS 0 [0, 1] in ["minecraft:the_nether", "minecraft:overworld"] {
            tellraw(@s, "branch");
        };
    }
    ```

- `self` is the current primary entity. It is available in event hooks and inside `execute` blocks, but not in a tick hook outside `execute`. `@s` is the same target as a selector.
- Tick hooks have no primary entity. Event hooks provide the primary player, but position-dependent work should set position explicitly, for example `execute at self { ... };`. Stat hooks run from the tick dispatcher, so set position explicitly as well.
- An `execute` body has its own runtime scope. It cannot read runtime locals, function parameters, hook state, or anchor handles declared outside it. Compile-time constants, selector constants, and compile-time text locals remain visible. Recompute runtime values inside the body or use selectors and queries.
- An `execute` block can appear in any function body, and it cannot contain `await` or `spawn`, or call an async function. Only synchronous functions can be called from `execute`. `return` cannot leave an `execute` block.
- Runtime anchors provide positions that are created during execution:

    ```text
    let place = anchor.spawn(x, y, z);
    execute at place { ... };
    anchor.destroy(place);
    ```

    The three coordinates are compile-time `Int` expressions. An anchor handle is only for `execute at` and `anchor.destroy`; it is not an `Int`, cannot be assigned, and cannot be passed to functions. `use std.anchor;` provides `anchor.spawn` and `anchor.destroy`.

- A primary-entity query such as `entity_nbt_int("...")` or `entity_score("...")` operates on `@s`. Use it inside an event hook or `execute as` block. A position query such as `block_matches(...)`, `position_int(...)`, or `block_nbt_int(...)` uses the current execution position; use `execute at` or a block search to set it.

This complete program sets entity and position context in `main`:

```bsl
namespace greeting;

use std.exe;

fn main() {
    execute as @a at @s {
        tellraw(self, "Hello, player");
    };
}
```

Run `/function greeting:main` to execute it.

## Runtime commands and queries

Commands are statements. The `std.exe` command functions require `use std.exe;` when used unqualified; fully qualified `std.exe.<name>` calls load the module automatically. Runtime queries are expressions and need no import. Runtime queries are values at runtime, so they cannot replace compile-time arguments.

### Queries

| Expression                                                    | Result | Meaning                                                                                                                         |
| ------------------------------------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------- |
| `entity_count(selector)`                                      | `Int`  | Number of entities matched by the selector.                                                                                     |
| `entity_score("key")`                                         | `Int`  | Managed score for the current entity (`@s`).                                                                                    |
| `location_score("key")`                                       | `Int`  | Managed score for the current execution position.                                                                               |
| `global_score("key")`                                         | `Int`  | Managed global score.                                                                                                           |
| `entity_nbt_int("path")`                                      | `Int`  | Integer NBT at `path` on the current entity; missing paths read 0.                                                              |
| `entity_nbt_text("path")`                                     | text   | Text NBT at `path` on the current entity; usable in message expressions.                                                        |
| `block_nbt_int("path")`                                       | `Int`  | Integer NBT in the block at the current position.                                                                               |
| `block_nbt_matches(compound)`                                 | `Int`  | 1 if the block at the current position matches the NBT compound, otherwise 0.                                                   |
| `block_matches("block[state]")`                               | `Int`  | 1 if the block at the current position matches, otherwise 0.                                                                    |
| `position_int("x")`, `position_int("y")`, `position_int("z")` | `Int`  | Floor of the current execution position on that axis. `std.position.position()` returns the three axes together as a `Vector3`. |
| `predicate_matches(predicate)`                                | `Int`  | 1 if the compile-time Minecraft predicate JSON matches, otherwise 0.                                                            |
| `game_time()`                                                 | `Int`  | Current game time in ticks.                                                                                                     |
| `gamerule_int("rule")`                                        | `Int`  | Current value of a numeric game rule.                                                                                           |
| `player.health`                                               | `Int`  | Current primary player's health snapshot. Only in event hooks or `execute` blocks.                                              |
| `player.y`                                                    | `Int`  | Current primary player's Y-coordinate snapshot. Only in event hooks or `execute` blocks.                                        |

`player.health` and `player.y` require a primary player. They are integer snapshots, so do not rely on fractional precision; use NBT predicates when exact fractional health matters. `predicate_matches` takes a compile-time predicate JSON object or array, including one written as a `json` literal or held in a text constant. Its conditions are evaluated by Minecraft, so valid predicate JSON for the selected backend is required (1.20.1 by default). The query returns 0 or 1.

### Runtime commands

| Statement                                               | Effect                                                                                                                                              |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tellraw(selector, text)`                               | Sends a chat message to the selector. `text` may be a string literal, a JSON literal, a compile-time text binding, or a runtime message expression. |
| `actionbar(selector, text)`                             | Shows action-bar text to the selector, with the same text rules.                                                                                    |
| `play_sound(selector, sound_id, source, volume, pitch)` | Plays a sound for the selector. `sound_id` and `source` are string literals; `volume` and `pitch` are compile-time `Int`s.                          |
| `fill_relative(x1, y1, z1, x2, y2, z2, block)`          | Fills a cuboid relative to the current position. All coordinates are compile-time `Int`s; `block` is a block ID or block-state string.              |
| `translate(dx, dy, dz)`                                 | Teleports the primary entity by a relative offset. The offsets are compile-time `Int`s.                                                             |
| `set_entity_score("key", value)`                        | Sets the managed score for the current entity.                                                                                                      |
| `set_location_score("key", value)`                      | Sets the managed score for the current position.                                                                                                    |
| `set_global_score("key", value)`                        | Sets the managed global score.                                                                                                                      |
| `await wait(ticks)` or `await std.time.wait(ticks)`     | Suspends the current async function for 1 through 1,000,000 ticks. The unqualified form requires `std.time`.                                        |
| `await wait_until(condition)`                           | Suspends the current async function until the runtime `Bool` condition is true, reevaluated each tick. Requires `std.time`.                         |

The valid sound source names are `master`, `music`, `record`, `weather`, `block`, `hostile`, `neutral`, `player`, `ambient`, and `voice`.

Managed scores use string keys made of lowercase letters, digits, and `_`. `entity_score`, `location_score`, and `global_score` read those scores; the matching `set_` functions write them. They start at 0 and persist in scoreboard data rather than being reset by reloads. Use them for per-entity, per-position, and global persistent state. The entity and location forms need an entity or position context, respectively. `p.entity_score.<key>` in a selector reads the same keys; `p.scores.<objective>` reads a normal vanilla scoreboard objective.

`state` in a hook is different. It is described under Hooks.

## Hooks

Hooks are top-level event declarations, not functions you can call. They are registered automatically in the generated pack and run after their event occurs.

- `hook tick { ... }` runs every tick. `hook tick(period = <compile-time Int>) { ... }` runs every N ticks; N must be from 1 through 1,000,000. Tick hooks begin firing on the first tick after the pack loads; later firings are separated by the period. Tick hooks have no primary entity.
- `hook stat("<namespace:path>", reaches = <compile-time Int>, player) { ... }` watches a per-player statistic and triggers when it reaches the threshold. Add `rearm = true` before the binding to re-arm after the statistic drops below the threshold: `hook stat("minecraft:time_since_rest", reaches = 72000, rearm = true, player) { ... }`. The default is one-shot. The last parameter is the only binding and is the primary player; use a name or `_`.
- Other hooks have the form `hook <event>(<primary>, <payload>) { ... }` with exactly two bindings. The first binding is the event's primary player and can be named. The second binding must be `_` because only one event currently exposes a second payload:
    - `hook player.target_hit(player, power)` exposes `power` as a second `Int` binding (the signal strength, 1 through 15).
- Two event types accept filters before their bindings:
    - `hook block.interact("minecraft:chest", player, _)` accepts an optional compile-time block-ID string as its first argument. The filter accepts an ID only, not tags or block states.
    - `hook player.changed_dimension(from = "minecraft:overworld", to = "minecraft:the_nether", player, _)` accepts optional `from` and `to` dimension IDs.
- The supported event hooks are:

```text
block.bee_nest_destroyed  block.interact  block.place
entity.interact  item.consume
player.bred_animals  player.brewed_potion  player.changed_dimension
player.channeled_lightning  player.constructed_beacon  player.effects_changed
player.enchanted_item  player.fall_from_height  player.filled_bucket
player.hurt  player.hurt_entity  player.inventory_changed  player.item_damaged
player.kill_entity  player.levitation  player.lightning_strike
player.ride_entity_in_lava  player.shot_crossbow  player.slept_in_bed
player.start_riding  player.tame_entity  player.target_hit
player.traded_with_villager  player.used_ender_eye  player.used_totem
player.using_item
```

- The available `player.mined_*` events are: `player.mined_stone`, `player.mined_cobblestone`, `player.mined_deepslate`, `player.mined_dirt`, `player.mined_grass_block`, `player.mined_sand`, `player.mined_gravel`, `player.mined_oak_log`, `player.mined_iron_ore`, `player.mined_coal_ore`, `player.mined_copper_ore`, `player.mined_gold_ore`, `player.mined_diamond_ore`, `player.mined_redstone_ore`, `player.mined_emerald_ore`, `player.mined_lapis_ore`, `player.mined_netherrack`, `player.mined_granite`, `player.mined_diorite`, `player.mined_andesite`, `player.mined_tuff`, `player.mined_basalt`, `player.mined_blackstone`, `player.mined_end_stone`, and `player.mined_obsidian`.
- Event hooks observe after the event. They cannot cancel or modify it. Some events can fire repeatedly for one action (for example `player.using_item`, `player.levitation`, and `player.ride_entity_in_lava`); use `state` or per-entity scores to guard one-time behavior.
- `state name = <compile-time Int>;` is allowed only at the start of a hook body. It is private to that hook, shared by all invocations of that hook (not per player or per entity), and reset to its initial value on a pack load or `/reload`. Use `entity_score` for per-player persistent state. A state variable is a runtime local and is not visible inside an `execute` block.
- In a non-tick hook, `self` and a named primary binding refer to the primary player. Execution position is not guaranteed to be the player's position; use `execute at self` when you need position-based operations. In a tick hook, use `execute as select(...) at @s` to establish entity and position context.
- Hook bodies are synchronous: they cannot be declared `async` or use `await`, but they can call `spawn` to start background tasks. Hook state and spawned tasks reset on load or `/reload`.
- There are no join, leave, death, or item-use hooks. There is no event cancellation hook.

This complete program records a per-player best hit and reports it through the hook payload:

```bsl
namespace targetbest;

use std.exe;

hook player.target_hit(player, power) {
    let best = entity_score("best_hit");
    if power > best {
        set_entity_score("best_hit", power);
        tellraw(player, "New best hit: " + power + "/15");
    } else {
        tellraw(player, "Best hit: " + best + "/15");
    };
}

fn main() {}
```

`entity_score("best_hit")` starts at 0 for each player and persists. The hook provides `power` as a runtime `Int`.

## NBT

NBT literals use a JSON-like SNBT form. They can be stored in `const` and passed to `block_nbt_matches` and `mc_*` command wrappers. Runtime values cannot appear inside an NBT literal. A bare `{ ... }` or `[ ... ]` is NBT; for compile-time JSON text, use the explicit `json { ... }` or `json [ ... ]` form described above.

- Compounds use `{ key: value, ... }`, lists use `[...]`, and typed arrays use `[B; ...]`, `[I; ...]`, or `[L; ...]`.
- Bare compound keys must be identifiers. Quote a key that is a language keyword, for example `"before"`, `"true"`, or `"let"`.
- NBT scalars may have suffixes: `b` for byte, `s` for short, `L` for long, `f` for float, `d` for double. Plain integers are allowed.
- Strings inside NBT may be single- or double-quoted. They are NBT data, not general string variables or compile-time text constants.
- Comments inside literals are `//`. Trailing commas are allowed.
- `const NAME = { ... };` creates an NBT constant. NBT constants can be used inline or by name.

NBT queries:

- `entity_nbt_int("path")` and `entity_nbt_text("path")` read the current entity's NBT at a path. `block_nbt_int("path")` reads the current block entity's NBT.
- `block_nbt_matches(compound)` returns 1 when the block at the current position matches the compound pattern, otherwise 0.
- A path string uses ordinary NBT path syntax with compound keys, list indexes, and simple filters, for example `Inventory[{Slot:0b}].id`.
- Explicit NBT paths and values are target-specific. The compiler does not rename fields or canonicalize values for another version. Use paths and values valid for the selected backend.

The typed language has no NBT write primitive. To change block, item, or entity data, use the command wrappers, for example `mc_data` or `mc_item`. In a command-wrapper argument, an NBT constant can be appended to an item text token with `+`, for example `"minecraft:diamond_sword" + SWORD_NBT`. The compiler inserts the compound into the command argument. This appends the pre-1.20.5 bare-compound form; the 1.20.5, 1.20.6, 1.21, and 1.21.1 previews do not convert it to item-component syntax. For item arguments on those previews, write a target-valid literal argument instead.

Block NBT functions act on the current execution position. Use `execute at target_block("minecraft:chest")` or `execute at nearest_block("minecraft:chest", 5)` to move to the intended block before querying it.

This complete program shows a block-interaction hook with a block filter, `target_block`, and a named NBT constant:

```bsl
namespace chestwatch;

use std.exe;

const DIAMOND_CHEST = { CustomName: '{"text":"diamond"}' };

hook block.interact("minecraft:chest", player, _) {
    execute at target_block("minecraft:chest") {
        if block_nbt_matches(DIAMOND_CHEST) > 0 {
            tellraw(self, "That is the diamond chest");
        };
    };
}

fn main() {}
```

The block filter limits the hook to chest interactions. Since the event carries no block position, `execute at target_block("minecraft:chest")` positions the query at the chest in the player's view.

The example's `CustomName: '{"text":"diamond"}'` is the 1.20.1 canonical form. Newer versions can store the same simple name differently, for example as the NBT string `"diamond"` in 1.20.5 and 1.21; bsc sends explicit NBT values as written.

## Minecraft command wrappers

Every supported Minecraft command root has a function named `mc_<command>`. These wrappers need no import and are an escape hatch for commands not covered by the typed primitives.

- All arguments are compile-time: text, `Int`s, selectors, selector constants, `select(...)`, `self`, and NBT literals or constants. Runtime locals and runtime query results cannot be passed to a wrapper.
- Text arguments are inserted as plain command tokens, not automatically quoted. Include any quotes the vanilla command needs.
- The compiler validates the command root and basic token structure, not the full Minecraft command grammar. Use valid syntax for the selected backend (1.20.1 by default).
- On preview backends, command text must not make a generated function line start with `$` or end with a backslash; those forms are macro-line and line-continuation syntax. The compiler rejects such command text.
- The `mc_` prefix is reserved for function names.
- For example, these are valid statements inside a function or hook:

    ```text
    mc_time("set", "day");
    mc_weather("clear");
    mc_give(@a, "minecraft:stone", 64);
    ```

The available roots are:

```text
advancement attribute bossbar clear clone damage data datapack defaultgamemode
difficulty effect enchant execute experience fill fillbiome forceload function
gamemode gamerule give help item kill list locate loot me msg particle place
playsound recipe reload return ride say schedule scoreboard seed setblock
setworldspawn spawnpoint spectate spreadplayers stopsound summon tag team
teammsg teleport tell tellraw time title tm tp trigger w weather worldborder xp
```

Commands that require operator permissions beyond data-pack execution are not available.

## Raw blocks and proc

`raw` and `proc` are statement keywords, need no import, and cannot be used as names. They are effectful statements and may appear in any function body.

### Raw blocks

`raw { ... };` contains command items and optional nested `proc` items and may span lines. Each command item ends with `;`. A command item may start with an optional `/`; the compiler removes one leading `/` because generated function files do not use it. A `;` ends a command only outside quoted strings, JSON/SNBT quoted text, bracketed selector/NBT/JSON structures, and `{{ ... }}` interpolations. Line breaks in command text become spaces.

Raw commands are validated before emission. A command cannot be empty, cannot be a comment, cannot start with `/` after the optional slash is removed, cannot contain control characters, and cannot use `return` or `function` as command roots, including after `execute ... run`. On preview backends, raw command text must also satisfy the macro-line and line-continuation restrictions described for command wrappers. Otherwise the command text is sent to Minecraft as written; raw blocks do not parse full Minecraft command grammar.

Raw command text supports compile-time interpolation:

- `{{ expression }}` inserts a compile-time `Selector`, `Text`, or `Int` value. It can reference scalar `const` names, compile-time text bindings, and template compile-time parameters. Runtime locals and parameters, runtime bindings, `self`, runtime query results, NBT values, and struct or array constants are rejected.
- A `Selector` inserts its selector text, a `Text` value inserts the selected target's text-component encoding (JSON on current selectable targets), and an `Int` inserts its decimal value.
- Write a literal `{{` as `\{{` and a literal backslash as `\\` in raw command text. Other backslashes stay as written. Interpolated text is not interpolated again.

This template emits raw commands with compile-time selector and text interpolation:

```bsl
namespace rawdemo;

fn announce(target: Selector, message: Text) {
    raw {
        /tellraw {{target}} {{message}};
        /say {{ 1 + 2 }};
    };
}

fn main() {
    announce(@a, "hello");
}
```

Template calls are specialized and inlined at the call site. The `Text` interpolation above inserts the target's text component, for example `{"text":"hello"}` on 1.20.1.

### Proc blocks

`proc { ... };` inserts literal backend text into the generated function at that point. Proc content is not parsed as BSL, is not target-checked, and is not interpolated. It ends at the first unescaped `}`, not at a nested BSL structure. Inside proc text, `\}` writes a literal `}` and `\\` writes a literal backslash; other backslashes stay as written. The source line breaks, indentation, and spaces between `{` and the closing `}` are part of the injected text, so keep multi-line proc layout deliberate. For exactly one line without surrounding spaces, write it as `proc {say literal-line};`. Use proc when you intentionally need backend text that the compiler must not validate or rewrite; its correctness for the selected target is your responsibility.

Proc statements are optimization barriers. Because proc content is not analyzed for function references, a function referenced only from proc text can be removed by optimization. Keep such a function through an ordinary BSL reference or `pub fn`.

Inside a raw block, a `proc` item injects text at that position and needs no extra `;`:

```bsl
raw {
    /say before;
    proc {say literal-line}
    /say after;
};
```

A standalone proc statement ends with `};`:

```bsl
proc {
    say literal-line
};
```

The older `raw("...")` function and `std.exe.raw` form no longer exist. Use `raw { ... };` for validated command text, or `proc { ... };` for literal backend text.

## CLI and pack installation

The common commands are `bsc check <file>` and `bsc build <file>`. The full option list is available through `bsc --help`, `bsc check --help`, and `bsc build --help`.

- `bsc check <file>` accepts a `.bsl` or `.bslir` file and reports diagnostics without writing a pack. For a `.bsl` source it accepts repeatable `-i <module.bsl>` or `--include <module.bsl>` options to load included modules, plus `--no-std`, `--max-recursion-depth <n>`, `--max-concurrent-tasks <n>`, and `--max-matrix-expansion <n>`. `--include` and `--no-std` are rejected with `.bslir` input.
- `bsc build <file>` writes a data pack. The default output is `dist/<namespace>/`. Use `-o <dir>` or `--output <dir>` to choose another directory.
- `bsc <file>` is direct compilation of a `.bsl` or `.bslir` file. It writes a pack by default (or textual IR with `--emit-ir`) to the same default or custom output. It accepts `--output`, repeatable `--include`, `--no-std`, `--max-recursion-depth`, `--max-concurrent-tasks`, `--max-matrix-expansion`, `--backend`, `--optimize`, `--emit-ir`, `--message-format`, and logging options, ignores `backslash.json`, and has no `--level` installation mode.
- `bsc build <file> --level <save-directory-or-level.dat>` installs the pack into a Minecraft save after building.
- `bsc build <file> -i <module.bsl>` or `bsc build <file> --include <module.bsl>` loads another source module into the same build. The option is repeatable. Included files may declare different namespaces but must not declare `main` or hooks. `backslash.json` `includes` supplies module files in the same way; `bsc check` uses explicit `--include` only. Passing `--include` or `--no-std` with `.bslir` input is a usage error.
- `--no-std` disables embedded standard modules and built-in standard APIs for source compilation. `std.*` names then resolve only from explicitly included modules that declare `namespace std;`. Replacement std modules cannot declare `pub`, `main`, or hooks. Even with replacement modules, the standard wait primitives (`await wait` and `await wait_until`) and anchor construction remain unavailable under `--no-std`; `spawn`, `await`, `Task<T>`, and built-in `Bool` remain language primitives. `--no-std` is a CLI option for source compilation, is not read from `backslash.json`, and is rejected with `.bslir` input.
- `--backend <version>` selects the target used by check, build, or direct compilation. Without it, `bsc build` can take the target from `backslash.json`; all other cases use the default 1.20.1. A CLI value overrides the config.
- `--emit-ir` writes textual IR to `<output>/<source-stem>.bslir` instead of a data pack for build or direct compilation. It requires a `.bsl` source and cannot be applied to `.bslir` input. The emitted bundle contains every linked namespace; source modules are not recorded in it. Version 3 records the selected exact target and the effective compile limits from the default, `backslash.json` (for `bsc build`), or the three `--max-*` CLI options; compile it with the same backend. Compiling `.bslir` records the effective limits in `.bsc-pack.json` under `limits`.
- `--no-log` suppresses runtime logging, including preview warnings; diagnostics and errors are still reported.
- `bsc build` reads `backslash.json` from the working directory whether or not a source argument is given; explicit command-line options override valid config values. Without a source argument, it uses the config's `source`, then `src/main.bsl`, then `src/lib.bsl`. The file accepts `source`, `includes` (alias `include`), `output` (alias `out`), `level`, `backend`, `max_recursion_depth`, `max_concurrent_tasks`, and `max_matrix_expansion`; `includes` entries are module files and each limit must be a positive integer from 1 through 4294967295. It has no `no_std` field, and a malformed value fails even when a CLI option supplies a valid value. `bsc check` and direct compilation ignore it.
- `--message-format json` on check, build, or direct compilation emits JSON Lines for tooling. Run the help commands for the remaining options.
- `bsc build` and direct compilation exit successfully only when compilation succeeds. Errors include file locations. Fix errors reported by `bsc check` before building.

To run the pack, load it into a world (or use `--level`), run `/reload`, and start `main` with `/function <namespace>:main`. Hooks start automatically after the pack loads.

## Common errors

- Missing `fn main()`: the root source needs exactly one `fn main()` with no parameters and no return value. Included module files must not declare `main` (BSL3004) or hooks.
- A function from another file is not visible: load that file with `--include` (or build `includes`), make sure the defining module exports the name with `export name;`, then import it with `use ns.file;` or use `ns.file.name`. `pub fn` alone only emits a Minecraft function; calling a public function that is not exported fails with BSL3006.
- `export fn name() {}` is invalid: `export` is a separate top-level statement, `export name;`, not a modifier on a declaration.
- An included module in another namespace is not found: modules may declare any namespace, but `use` and fully qualified names must name the module's actual `<namespace>.<file stem>` identity rather than the root namespace. Its public functions are emitted in its own namespace.
- An included file declaring `namespace std` is rejected with BSL3001 unless `--no-std` is set; that namespace is reserved for embedded standard modules. The root source cannot use `namespace std` in either mode. Replacement std modules must be included explicitly with `--no-std --include`.
- A template declaration marked `pub`, a recursive template call, `await`, or `spawn` inside a template fails the check: templates cannot be `pub`, recurse, suspend, or spawn. Runtime function recursion is allowed up to `max_recursion_depth` and does not produce this error.
- A template's compile-time parameter cannot receive a runtime local or query result. A template call returning a runtime value cannot be used in a compile-time position such as a `const` initializer, selector predicate, `wait`, or command-wrapper argument.
- `.bslir` target mismatch: version 3 and version 2 `.bslir` record the exact backend target selected for their compile. Check, build, or directly compile it with that target (`--backend <version>`, or `backslash.json` for `bsc build`), or recompile the source for the target you want; legacy v1 IR is accepted without target checks or a warning.
- `tellraw`, `actionbar`, `play_sound`, `fill_relative`, `translate`, and the `set_*_score` functions are unavailable: add `use std.exe;` or use the fully qualified `std.exe.<name>` spelling.
- `wait` or `wait_until` is unavailable: add `use std.time;` or use `await std.time.wait(...)` or `await std.time.wait_until(...)`. Under `--no-std`, both waits remain unavailable even with a replacement `std.time` module.
- Standard APIs are unavailable with `--no-std`: embedded standard modules (including generated `std.minecraft_*` constant modules) and built-in standard APIs are disabled. Supply explicit modules declaring `namespace std;` with `--include`, or omit `--no-std`.
- `if 1 { ... }`, `let flag: Bool = 1;`, or `let color: Color = 0;` fails: conditions and typed locals require a value of the same type, with no implicit conversion from `Int`.
- `if (x > 0)` and `if a && b` are valid: parenthesized and combined `Bool` conditions are supported. Use `!` to negate a condition.
- Comparing an enum with an `Int`, or doing arithmetic on an enum, fails: compare two values of the same enum type, or cast the enum with `as Int` first.
- `Color::Red` is only a value expression; it is not an unqualified `Red` name, and another module must export `Color` before you can use its type or variants. `as` cannot convert directly between two enum types; convert to `Int` first.
- Duplicate enum variants or duplicate discriminants fail, and `Int as Enum` fails at compile time when the literal value is not a discriminant of that enum.
- A struct literal must list every declared field exactly once with matching value types: missing fields, unknown fields, duplicate fields, and wrong field types fail. A duplicate struct or field name also fails.
- Ordered comparisons, arithmetic, and mixed comparisons on structs fail: structs support only `==` and `!=` between two values of the same struct type.
- A generic type name requires type arguments: `let x: Box = ...;` fails with BSL3102; write `Box<Int>`. A generic struct literal or enum variant infers type arguments from its field values or the expected type, as in `let boxed = Box { value: 1 };` and `let some: Option<Int> = Option::Some;`. If the fields and context do not determine a type argument, such as `let h = Holder { value: Option::None };` where `struct Holder<T> { value: Option<T> }`, or `let none = no_option();`, the compiler reports BSL3102; add explicit type arguments such as `Box::<Int>::new(1)` or `Option::<Int>::None`.
- Type parameters must be unique and cannot be named `Int`, `Bool`, `Void`, `Selector`, `Text`, `Array`, or `Task`. Generic `pub fn`, `main<T>`, generic templates, and mixing a template's compile-time parameters with type parameters are rejected (BSL2002 for generic or template `pub fn` and generic/template mixing). Trait bounds `T: Show` are valid when `Show` is a known trait; an unknown trait in a bound is BSL3005, and a type that lacks the required impl is BSL3102. Generic functions, methods, impl blocks, and trait methods may recurse within `max_recursion_depth` once their type arguments are fixed; a recursive generic specialization that keeps creating new type arguments is rejected (BSL3010), and explicit type-argument counts and mismatched instantiations are compile errors.
- Matrix operand errors: using a runtime array or runtime local in an execute list, listing a non-`Int` array for a coordinate or radius, an invalid dimension/block/radius element, or expanding more than `max_matrix_expansion` results in BSL3102; empty `[]` is valid and emits zero invocations. Duplicate spellings that resolve to the same value are deduplicated before counting against the limit.
- Overload errors: two declarations with the same name and parameter signature fail with BSL3009 (for functions in one namespace, methods on one type, or trait methods). A call that matches more than one overload or no overload with the given arity or type-argument count fails with BSL3101; a call whose arity matches no parameter types fails with BSL3102. Adding a second `pub` overload for a name changes the Minecraft public names of the whole group to `<source>__<readable>_<hash16>`. `pub` on a template or generic function is rejected with BSL2002; `pub` on a method is rejected with BSL2001.
- Trait errors: a required trait method or associated type missing from `impl Trait for Type`, a method signature mismatch, a missing supertrait impl, or overlapping trait impls fail with BSL3102. Calling `.method(...)` when the trait is not exported and imported with `use` fails with BSL3006. A trait method and an inherent method with the same name and parameter signature on the same type conflict with BSL3009; different signatures overload normally.
- Methods on a generic type share one signature space across generic and concrete impls: declaring the same method name and parameter signature twice (BSL3009), or using `impl<T> Point` for a non-generic type or an impl parameter not used in the impl target, fails. Methods with the same name overload when their parameter signatures differ.
- Struct values can be passed as parameters and returned by value; mutating a parameter does not change the caller's copy. A whole struct constant such as `const P = Point { x: 1 };` is compile-time only: it cannot be assigned to a runtime local, passed to a function, returned, or used as a scalar; read a scalar field such as `P.x` instead. A struct that directly or indirectly contains itself through plain struct fields is rejected; recursion requires an `Array<T>` field, as in `struct Tree { children: Array<Tree>, value: Int }`. Recursive values compare with `==` and `!=` recursively.
- `const A = [1, 2];` without a type annotation is an NBT list constant, not a language array; write `const A: Array<Int> = [1, 2];` for a compile-time array constant. Array values can be function parameters and return values and are copied on pass and return; a whole array constant still cannot be assigned to a runtime local or indexed at runtime, so fold the element into a scalar constant instead. In an ordinary function-call argument, `[...]` is still NBT; bind an annotated local first when passing an array literal. In array method arguments such as `concat([6, 7])` it is an array literal. Empty array literals need an expected `Array<T>` context, and mixed element types fail.
- Indexing a non-array value, using a non-`Int` index, calling an unknown array method, or passing the wrong type to `push`/`concat`/`remove` fails at compile time.
- Out-of-bounds indexing, assignment, or `remove` on a runtime array reports the `array-index` runtime failure; in a constant initializer, out-of-bounds indexes and `remove` are compile errors. Indexed assignment does not extend arrays, and `<`, `<=`, `>`, or `>=` on arrays is a compile error.
- `let x = "text" + runtimeValue;` fails: compile-time text bindings cannot contain runtime values. Write the message expression directly in `tellraw` or `actionbar`.
- `const x = "text" + runtimeValue;` fails the same way: text constants are compile-time only.
- Using a text constant as an `Int`, selector, or NBT value fails; it is valid only in compile-time text positions.
- Parameters documented as string literals, such as sound IDs, score keys, block IDs, and selector predicate strings, still require literal strings; text constants are not accepted there.
- A bare `{ ... }` or `[ ... ]` is NBT, not JSON. `const JSON = {"a": true};` fails because NBT has no boolean type; write `const JSON = json { "a": true };` for JSON text. A `json` literal must contain a strict JSON object or array.
- A text concatenation used for a message, command argument, or text initializer must begin with a string literal or JSON literal. `tellraw(@a, PREFIX + "x")` and `const MESSAGE = PREFIX + "x";` fail; put a literal first or pass the constant alone.
- Runtime values in `const`, selector predicates, hook periods or filters, `wait` ticks, or `mc_*` arguments fail: those positions require compile-time values.
- A runtime local declared outside an `execute` block is not visible inside it. You cannot pass outer runtime locals in; recompute them using queries, compile-time constants, or the runtime context.
- `player.health` or `player.y` is unknown in `main` or a tick hook: these names require an event hook or an `execute` block with a player as `@s`.
- `self` is unknown in a tick hook: use `execute as <selector> at @s { ... };` and `self` inside.
- A second hook binding named something other than `_` is rejected: unless the event is `player.target_hit`, ignore the second binding with `_`.
- A selector literal with arguments fails: use `select`, not `@a[...]`. Selector predicates cannot use `||` or score `!=`.
- `raw("...")` and `std.exe.raw` fail to parse (BSL2001): raw and proc are statement keywords, and the old path form fails at its `raw` segment. Write `raw { ... };` for validated commands or `proc { ... };` for literal backend text.
- A runtime value in raw interpolation fails (BSL3102): `{{ ... }}` accepts only compile-time `Selector`, `Text`, and `Int` values. Use a typed primitive for runtime values.
- `return` or `function` as a raw command root fails (BSL3104). Use a typed function call or `proc { ... };` when you deliberately need that backend line.
- `let` with the same name as a visible variable fails: Backslash does not allow shadowing. Use assignment for runtime variables, or choose another name.
- `return;` in a value-returning function or `return value;` in a `Void` function fails; a value-returning function must return a matching value on every path. `return` inside `if` or `while` is allowed. Runtime functions may recurse up to `max_recursion_depth`; template and compile-time recursion are rejected. A runtime recursion overflow reports `[bsc] runtime failure: recursion-limit (max_recursion_depth=<n>)` once and stops the current synchronous entry.
- A `while` loop may stop after 1000 iterations. Use a tick hook for long-running behavior instead of a long loop.
- `state` is rejected outside the start of a hook body. It is also not per-player and resets on load/reload; use `entity_score` for persistent per-player data.
- `main` does nothing after loading a pack until it is called. Hooks in the same pack do run automatically.
- Hook events cannot be cancelled, and there are no join, leave, death, or item-use hooks.
- `mc_*` arguments are compile-time tokens, and text tokens are not auto-quoted. Use a typed primitive for runtime values.
- `await` outside an `async fn`, inside an `execute` block, inside a `while` condition, or inside a template fails; `async fn` cannot be `pub`, hooks cannot be `async`, and templates cannot contain `await` or `spawn`. Calling an async function without `await` or `spawn` fails, and `execute` blocks can call only synchronous functions.
- `Task<T>` handles cannot be compared with `==` or `!=`, and casting between task types or from `Int` is rejected. `cancel()` takes no arguments and returns nothing; `let x = handle.cancel();` fails. `wait_until` requires a `Bool` condition, and `await wait(...)` requires compile-time ticks.
- Cancelling a task that is suspended on a wait reports `[bsc] runtime failure: task-cancelled` when the scheduler resumes it at its next cancellation point. Dead tasks do not count against `max_concurrent_tasks`; exceeding that limit reports `[bsc] runtime failure: task-limit`.
