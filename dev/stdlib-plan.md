# Standard library plan

This document tracks the standard library work for the backslash compiler. It records the current state, the version policy, the module plan, the gaps found in `examples/possession_wand.bsl`, and the compiler features that stay outside the standard library work.

The standard library is source written in backslash under `crates/lang-frontend/stdlib/`. `crates/lang-frontend/build.rs` embeds every `.bsl` file there as module `std.<file stem>`. Compiler-owned APIs (`std.anchor`, `wait` and `wait_until`, runtime queries, `tellraw`, `actionbar`, and `mc_*` command wrappers) are not part of this source tree.

## Current state

| File | Content |
| --- | --- |
| `exe.bsl` | `translate`, `fill_relative`, `play_sound`, `set_location_score`, `set_entity_score`, `set_global_score` |
| `position.bsl` | `struct Vector3`, `fn position()` |
| `time.bsl` | `const TICK = 1`, `const SECOND = 20` |
| `compat1201.bsl`, `compat_preview.bsl` | backend-specific helper for `translate` |
| `bool.bsl` | compiler-owned canonical `Bool` declaration, not an importable module |
| `minecraft_*.bsl` | generated vanilla registry constants |

The public `SKILL.md` and `res/web/docs/` are the user documentation.

## Language constraints

These constraints shape what a source-only standard library can express:

- Runtime values are `Int`, `Bool`, unit enums, structs, `Array<T>`, and `Task<T>`. `Text`, selectors, NBT, and JSON are compile-time values. There are no runtime strings, closures, `for` loops, or floating-point values.
- Constant initializers cannot call user functions. Only built-in array methods are accepted.
- Template functions may take compile-time parameters of type `Selector`, `Text`, and `const Int`. They cannot take NBT or `Bool` compile-time parameters.
- Generic functions cannot declare compile-time parameters, and template functions cannot declare type parameters.
- Score queries and setters (`entity_score("key")`, `set_global_score("key", value)`, and their location and entity forms) require a string literal key.
- All standard modules declare `namespace std`. Exported names enter the caller's scope, so export names must be unique across all standard modules.
- Runtime standard functions are instantiated privately per caller namespace and unreachable functions are pruned at link time.
- `--no-std` disables embedded standard modules and built-in standard APIs. Every module must remain optional and must not rely on compiler special cases.

## Version policy

Every standard module must compile for every selectable backend: 1.20.1 and the previews 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1. Version differences use three categories:

| Category | Implementation | Requirement |
| --- | --- | --- |
| Common API | One implementation, identical behavior on every backend | Must compile on every backend |
| Version-adaptive API | Same exported name, backend-specific implementation inside the module behind `#if` | Identical semantics, only generated commands differ |
| Version-limited API | Declaration and `export` both inside `#if` | Name exists only on supported backends; other backends report an unknown name |

Rules:

- `BACKEND_<version>` matches one exact version. Paired versions must be listed together, for example `#if BACKEND_1_20_5 || BACKEND_1_20_6 || BACKEND_1_21 || BACKEND_1_21_1`.
- Inactive `#if` branches are skipped without parsing or type checking, so a version-limited declaration is invisible on other backends.
- A name belongs to one category. A version-adaptive function may not change meaning between backends, and a version-limited function must not silently disappear at runtime because it is absent at compile time.
- Every module must compile on all backends. Version-limited APIs do not relax this requirement for the rest of the module.

## Module plan

### Phase 0: Baseline and probes

- Fix export naming and signature conventions.
- Add standard-library compile checks across all backends and runtime probes.
- Probe language and platform facts before writing modules:
  - integer `/` and `%` behavior for negative operands in generated commands;
  - 32-bit scoreboard overflow behavior;
  - whether generic functions can compare values of type parameter `T` with `==`;
  - whether `Array<T>` generic parameters support indexing and indexed assignment;
  - whether template `Selector`, `Text`, and `const Int` parameters work in command wrappers;
  - item NBT, item component, and equipment predicate syntax per backend;
  - command syntax for effect, particle, team, tag, and teleport wrappers per backend.

### Phase 1: Numeric and collection helpers

`std.math` (runtime `Int` functions): `abs`, `min`, `max`, `clamp`, `sign`, `gcd`, `pow`, `isqrt`, and floor division and modulo only if the probe shows that native operators differ. Overflow follows native scoreboard behavior and is documented.

`std.array` (free functions over arrays, since arrays cannot have `impl` blocks; they return new arrays and keep value semantics): `array_sum`, `array_min`, `array_max`, `array_contains`, `array_index_of`, `array_reverse`, `array_sorted_ascending`, `array_sorted_descending`. Generic element support depends on the Phase 0 probe; otherwise the functions cover `Array<Int>`.

### Phase 2: Position, time, and queries

`std.position`: add vector helpers on `Vector3` (`add`, `sub`, `scale`, and documented distance helpers, including the 32-bit overflow limit).

`std.time`: add `MINUTE = 1200`, `HOUR = 72000`, and `DAY_CYCLE = 24000`, plus small deadline helpers built on `game_time()`. Do not duplicate compiler-owned `wait` and `wait_until`.

`std.query`: `exists(selector) -> Bool` as a template over `entity_count`.

### Phase 3: Command wrappers

Keep `std.exe` unchanged and add thin modules over `mc_*` with compile-time validation and version adaptation:

- `std.entity`: `tag_add`, `tag_remove`, `teleport_to`, and other version-stable wrappers.
- `std.team`: `ensure`, `join`, `leave`, and fixed team-property helpers.
- `std.effect`: `give`, `clear`, and the infinite duration constant.
- `std.particle`: `spawn_here` and related helpers. Decimal arguments use compile-time `Text`.
- `std.sound`: position-based play and stop helpers.
- `std.world`: `set_block`, `fill`, `set_time`, `set_weather`.

### Phase 4: Version-sensitive and deferred modules

- `std.item` and `std.predicate`: version-adaptive and version-limited helpers for item data and equipment predicates. The custom-data mapping and the predicate shape must be verified per backend.
- `std.random`: feasibility conclusion first. 1.20.1 has no `/random`, and `random_chance` predicates cannot be built from arbitrary compile-time arguments, so only fixed shapes can be offered unless compiler support is added.
- `std.text`: compile-time message construction helpers, evaluated after the other phases.

### Phase 5: Documentation and release

- Add a standard library reference page under `res/web/docs/` and refresh the sidebar with the `docs-sidebar` skill.
- Update the public `SKILL.md`, rebuild `bsc`, and validate with fresh subagents that have no repository access.
- Update `.agents/skills/bsc/SKILL.md` when repository structure or workflows change.
- Record user-visible changes with the `changelog-entry` skill.

## Gaps found in `examples/possession_wand.bsl`

The example has 13 `raw` blocks and many `mc_*` calls. Its gaps fall into three groups.

### Covered by source-only standard modules

1. Entity tag operations (`tag @s add/remove`) can be wrapped by `std.entity.tag_add` and `tag_remove`.
2. Team setup and membership (`team add`, `modify`, `join`, `leave`) can be wrapped by `std.team`.
3. Effect operations and effect duration constants can be wrapped by `std.effect`.
4. Particle commands need decimal arguments, so a helper takes compile-time `Text`.
5. Teleport helpers can be added to `std.entity`, subject to the selector limit gap below.
6. `entity_count(...) == 0` checks can use `std.query.exists`.

### Requires compiler or language support

1. NBT writing: `data merge entity` has no typed primitive, and templates cannot take NBT parameters, so a generic entity NBT merge helper cannot be written in backslash source.
2. Score keys must be string literals, so `std.state` cannot provide parameterized flag helpers. The example also stores global flags that conflict when two players use the wand at once.
3. Selectors have no `limit` or `sort`, so single-target commands fall back to raw selectors, and finding the first match uses a global scoreboard flag as an early exit.
4. Compile-time predicate JSON cannot be built from parameters because constant initializers cannot call user functions and JSON cannot interpolate values. Predicates such as equipment with NBT or effect presence remain handwritten.

### Cross-version gaps

The example is written for 1.20.1:

- `mc_give(@s, "minecraft:stick" + POSSESSION_WAND, 1)` uses the pre-1.20.5 item NBT suffix.
- The equipment predicate uses `"nbt": "{PossessionWand:1b}"`.
- Entity NBT fields in `data merge` must be checked per preview backend.

Covering all backends requires version-adaptive or version-limited `std.item` and `std.predicate` helpers, plus conditional branches in the example where the item data models differ.

## Separate compiler proposals

These items stay outside the standard library plan and need their own design and confirmation because they change language or compiler surfaces:

1. NBT compile-time template parameters or a typed entity NBT write primitive.
2. Compile-time `Text` keys for score queries and setters, and a `Bool` state form over scores.
3. Selector `limit` and `sort` support.
4. Compile-time predicate construction, or additional compiler-owned queries such as effect presence.

## Verification per module

- `bsc check --backend <version>` for every selectable backend.
- `run.ps1 test` and `run.ps1 golden-check` (determinism included).
- Runtime probes under `tests/probes/` for behavior that depends on generated commands.
- `--no-std` behavior and link-time pruning checks.
- Public `SKILL.md` updated with the shipped API.
- Final gate with `run.ps1 ci-agent`; report commands, exit codes, and report paths.

## Phase 4 evaluation

The phase 4 evaluation produced these results.

- Compiler profile facts place the item stack model boundary at 1.20.5: 1.20.1 through 1.20.4 use `CountAndTag`, and 1.20.5 through 1.21.1 use `DataComponents` with the component SNBT dialect.
- Compile-time text concatenation inside templates works with `Text` parameters, so item stack text and predicate JSON can be assembled from compile-time arguments. This was verified in generated output on 1.20.1 and 1.20.5 through 1.21.1.
- `std.item` is implemented. `give_stack` passes a complete item argument. `give_custom` emits the pre-1.20.5 NBT suffix on 1.20.1 through 1.20.4 and `[minecraft:custom_data=...]` on 1.20.5 and later, using the command item component syntax confirmed by the 1.20.5 release notes and command documentation.
- `std.predicate` is implemented. `holding_item` uses the unchanged main-hand `items` shape. `holding_custom` uses `nbt` on 1.20.1 through 1.20.4, and on 1.20.5 and later uses `predicates` with `minecraft:custom_data` holding the SNBT string, following the 1.20.5 component predicate structure. The generated JSON for both branches is checked by compiler tests, and `predicate_matches` validates the strict JSON at compile time.
- `std.random` is implemented for `chance(probability: Text) -> Bool` using a generated `minecraft:random_chance` predicate. Integer-range random is not implemented: the `random` command root is not exposed by any selectable profile, 1.20.1 has no `random` command, and `select(...)` has no `sort` or `limit`. Offering random ranges would need a profile command root or selector support, or a different compiler-owned proposal.
- `std.text` stays deferred until after the remaining phases.
- Runtime verification of the item stacks and predicates on real servers is still pending because no cached vanilla server jars are available under `.cache/backslash/vanilla/`; compile-time output and JSON validation passed on all eight selectable backends.

## Runtime probe status

`tests/probes/probe_stdlib.bsl` and the `stdlib` suite in `tests/probes/run_probe.py` cover the standard-library runtime surface: entity tags, teleport to position, summon helpers, teams, effects, block and fill helpers, time and weather, particles, sound helpers, player commands, item arguments, predicate builders, random chance, cleanup, and completion. The probe source passes `bsc check` on all eight selectable backends.

The suite is not executed yet: `.cache/backslash/vanilla/<version>/server.jar` is absent for every selectable target. When a server jar is cached, run `python tests/probes/run_probe.py --version <version> --suite stdlib` and record or fix any runtime findings, especially item component syntax on 1.20.5 and later and predicate behavior on real entities.
