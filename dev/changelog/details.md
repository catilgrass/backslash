# Changelog

User-visible changes to the bsc compiler and its editor clients.

# 0.2.0 (Unreleased)

## Bugfix

### 1. [`crates`] [`bsc`] Use the backend configured in backslash.json

`bsc build` now compiles with the `backend` value from `backslash.json` instead of validating it and then using the default 1.20.1 profile. A command-line `--backend` still overrides the configured value.

### 2. [`crates`] [`lang-frontend`] Reject function-macro line syntax in preview commands

Under the 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1 preview profiles, function files treat a line starting with `$` as a macro line and a trailing backslash as a line continuation. The compiler now rejects raw commands that would start such a line and raw or `mc_*` command text that would end with a backslash. The default 1.20.1 behavior is unchanged.

### 3. [`zed`] Keep identifiers that contain keywords intact in Zed highlighting

The tree-sitter grammar no longer gives keyword tokens higher lexical precedence than the full identifier match. Identifiers such as `block.interact` and `return_value` are highlighted as one identifier instead of having their keyword prefix colored as a keyword.

## Feature

### 1. **\[BREAKING!\]** [`crates`] [`bsc`] Install the bsc skill at user level by default

`bsc skill install` now installs the skill in `.agents/skills/bsc` under the user's home directory. Pass `--project` to install `.agents/skills/bsc` in the current directory instead. `bsc skill uninstall` follows the same default and accepts `--project`.

### 2. **\[BREAKING!\]** [`crates`] [`bsc`] [`lang-frontend`] [`bsc-analyzer`] Compile source files as modules with exports and per-file imports

Every `.bsl` source file is now a module. The root source given to `bsc`, `bsc check`, or `bsc build` must still contain one `fn main()` and all hooks; files loaded with `--include` (repeatable for check, build, and direct compilation) or `backslash.json` `includes` are modules that may declare their own namespaces and must not declare `main` or hooks. The old multi-file include model, where each included file was a complete program with its own namespace and `main`, is no longer accepted.

Modules can expose top-level functions, templates, and constants with `export name;`. `use ns.file;` imports every exported name from an included file, and `ns.file.name` is a fully qualified reference for functions, templates, constants, and selector constants. Import names cannot conflict with local top-level declarations or with each other. `pub` still only controls the Minecraft function output, so a function used from another file must also be exported. Standard-library `use` declarations are file-local, and exported templates can be called from other modules.

`bsc check` now accepts repeatable `--include <file>` options. `bsc build` and direct compilation use the same module loading for their existing include options, and `.bslir` input still rejects `--include`. Module file names must end in `.bsl` with a valid lowercase file stem; modules may declare different namespaces, and cross-namespace imports and runtime calls are supported. The new module diagnostics are BSL3024 through BSL3027. Files that only needed the previous include behavior must be rewritten as modules: remove their `main`/hooks, keep their declared namespace, and export/import the names they use.

### 3. **\[BREAKING!\]** [`crates`] [`ir`] [`bsc-analyzer`] [`bsc`] Emit textual IR as version 3 with compile limits metadata

Textual `.bslir` output is now version 3. A version 3 document keeps the `target="<version>"` header field and adds a `limits` line recording `max_recursion_depth`, `max_concurrent_tasks`, and `max_matrix_expansion`; source compilation records the current defaults `64`, `64`, and `4096`. Version 2 targeted input and version 1 targetless input remain readable and re-encode in their original format, but they do not carry limits metadata; regenerate version 2 files from source to obtain version 3 output. `max_recursion_depth` drives runtime recursion guards and failure feedback, and `max_matrix_expansion` bounds compile-time execute matrix expansion in source and `.bslir` input.

### 4. **\[BREAKING!\]** [`crates`] [`ir`] [`bsc-analyzer`] [`bsc`] Record the exact backend target in textual IR

Textual `.bslir` version 2 now includes a `target="<version>"` header field naming the exact backend that resolved its target-conditional branches. Checking or building version 2 IR with a different backend is a compile error, including between 1.20.3 and 1.20.4, so IR can no longer be reused across targets by silently carrying another target's branches. Version 1 `.bslir` files without target metadata remain accepted as legacy input. Regenerate IR from source when switching targets, or select the backend recorded in the IR.

### 5. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`bsc-analyzer`] [`bsc-lsp`] Add function, method, and trait method overloading with deterministic public names

Top-level functions, templates, generic functions, inherent methods, associated functions, trait methods, and trait impl methods can now share a name when their parameter signatures differ. Calls resolve by argument count, parameter type and compile-time category, generic type arguments and bounds, and the actual argument values; there are no implicit conversions and the return type never selects an overload. Duplicate signatures and ambiguous calls are compile errors. Module `export` and `use` cover every overload of a function, while same-named imports from different modules still conflict.

`pub` functions keep their unsuffixed Minecraft name when a namespace has one `pub` function with that source name, even when private, template, or generic functions share the name. When two or more `pub` functions in one namespace share a source name, all of them use the deterministic name `<source>__<readable>_<hash16>` derived from the canonical parameter types, and adding a second same-named `pub` overload changes the existing public names. Only non-generic, non-template, synchronous top-level runtime functions may be `pub`.

Textual IR version 3 now records optional `public_name` and `overload_group` fields and round-trips them, while older IR remains readable. Editor completion lists each visible overload separately, signature help shows every overload with the active signature and parameter, and hover, definitions, references, and rename select the matching overload. `pub` function details append `[public: <namespace>:<name>]`.

### 6. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Replace raw calls with raw blocks and proc injection

`raw` and `proc` are now reserved statement keywords and require no import. `raw { ... };` emits validated backend commands. Command items are separated by `;` outside quoted strings and bracketed structures, may start with an optional `/` that the compiler removes, may span lines, and support compile-time `{{ expression }}` interpolation of `Selector`, `Text`, and `Int` values. A text interpolation uses the selected target's text-component encoding; selectors and integers are rendered as command text. Raw command text keeps the existing empty-command, comment, control-character, `return`/`function` root, and preview macro-line restrictions, and literal `{{` or backslashes use `\{{` and `\\` escaping.

`proc { ... };` injects literal backend text at the generated function position without parsing, interpolation, or target validation. Its content ends at the first unescaped `}`, with `\}` and `\\` for a literal brace or backslash. Raw blocks and standalone proc statements end with `};`; a raw block may contain nested proc items without an extra separator. Proc content is an optimization barrier, and functions referenced only from proc text can be pruned by module pruning or optimization.

Raw and proc statements are effectful and may appear in any function body. The old `raw("...")` and `std.exe.raw` forms are removed and now fail to parse. Version 2 textual IR records proc content as `proc text="..."` operations.

### 7. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc`] Support cross-namespace calls, linked standard-library sources, and --no-std

Modules may now declare different namespaces and call exported runtime functions across namespaces with `use` or qualified names. Argument and result slots use the target namespace; public functions in different namespaces may share a source name. The root namespace remains the pack entry, only the root may declare `main` and hooks, and template recursion remains forbidden across the whole linked call graph.

Referenced embedded standard-library source modules are now loaded automatically for the selected target. `std.exe.translate`, `std.exe.fill_relative`, `std.exe.play_sound`, `std.exe.set_location_score`, `std.exe.set_entity_score`, `std.exe.set_global_score`, `std.time.TICK`, and `std.time.SECOND` come from embedded BSL sources. `tellraw`, `actionbar`, `wait`, anchor construction, runtime queries, and `mc_*` wrappers remain compiler-owned for now. The migrated `std.exe` functions are now exports of `std.exe`, so `use std.exe` imports their names; local declarations and bindings cannot reuse those names. Calls to source-backed command APIs are template-expanded and can produce different internal block helpers and temporaries than the former builtins. While embedded standard modules are enabled, the `std` namespace is reserved for them; the root source cannot use `namespace std`. `--no-std` disables embedded standard sources and built-in standard APIs for check, build, and direct compilation; explicit modules declaring `namespace std;` supplied with `--include` replace them. Even with replacement modules, the special forms `wait` and anchor construction remain unavailable under `--no-std`. `--no-std` is rejected for `.bslir` input and is not read from `backslash.json`.

Module runtime functions are now pruned at link time. A module function is emitted only when reachable from the root `main`, hooks, `pub` functions, retained root-file functions, or their callees. `export` alone does not keep a function in the pack, and functions referenced only by `proc` content or opaque raw command text are not tracked. Functions called directly by external `/function` commands must be `pub` or otherwise reachable. Unreachable module functions no longer appear in data packs or emitted `.bslir`. Standard runtime functions used from a non-std namespace are instantiated privately once per caller namespace. Bundles now record target namespaces and public names for calls; existing v1 and v2 IR remain readable.

### 8. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] [`bsc-lsp`] Add explicit async functions, tasks, waits, and cancellation

Functions are now explicitly asynchronous with `async fn`. The old implicit coroutine rule and the restriction that only `main` could contain `await` are removed. Calling an async function requires `await` or `spawn`; `await` runs the call immediately until its first suspension or completion, while `spawn` starts it and returns a copyable `Task<T>` handle. Task handles can be awaited repeatedly, stored in locals, structs, and arrays, and cancelled cooperatively with `handle.cancel()`. Async declarations work for top-level, exported module, generic, method, associated, trait, and overloaded functions; hooks and templates cannot be `async`, async functions cannot be `pub`, and `execute` blocks can call only synchronous functions.

`await wait(ticks)` and the new `await wait_until(condition)` suspend any async function; `wait_until` reevaluates a runtime `Bool` condition each tick and resumes in the tick it becomes true. A generated tick scheduling phase runs before user tick hooks, resumes active `main` first and then ready tasks by spawn slot order, snapshots readiness each tick so tasks spawned mid-tick resume on the next tick, captures and restores the spawn execution context, and leaves no scheduler resources when a program has no async work. A pack load and `/reload` reset in-progress async state and spawned tasks. Under `--no-std`, `spawn`, `await`, `Task`, and `Bool` remain available while `wait` and `wait_until` stay unavailable.

Task handles use runtime reference counts: completed results and task records are released when the last handle drops, and finished tasks do not count against concurrency. `max_concurrent_tasks` (default 64) is configurable with `"max_concurrent_tasks"` in `backslash.json` or `--max-concurrent-tasks <n>` on check, build, and direct compilation, and is recorded in version 3 `.bslir` and pack limits. Exceeding it reports `[bsc] runtime failure: task-limit`; cancelling a suspended task reports `task-cancelled` once per root cause, and failures cancel the task chain and propagate cancellation to waiters without duplicate reports.

Version 3 `.bslir` records async functions, spawn, cancellation, `wait_until`, and await operations and round-trips them while older IR remains readable. Analyzer and editor support covers async declarations, `Task`, `spawn`, `wait_until`, signature help, document queries, and highlighting. Existing sources that rely on `await` must declare the containing function `async fn` and explicitly `await` or `spawn` async calls; examples and probes are migrated.

### 9. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-lsp`] Add top-level structs with NBT-backed runtime values

Top-level structs are now supported. Declare records with `struct Point { x: Int, y: Int }`, construct them with `Point { x: 1, y: 2 }`, read and assign fields with `p.x` and `p.x = 3;`, and compare equal struct types with `==` and `!=`. Fields may be `Int`, `Bool`, a unit enum, another struct, or an `Array<T>`; struct values copy on assignment. Structs use the type namespace for module export and import and qualified type names such as `ns.file.Point`, and `struct` is now a reserved keyword.

Struct values are runtime locals, compile-time `const` values, and function parameters and return values copied by value. Struct equality is structural over scalar fields and supports only `==` and `!=`; arithmetic and ordered comparisons are compile errors. Textual IR version 3 records struct operations and round-trips through `.bslir` and optimization. `bsc-lsp` reports struct declarations and fields with struct and field symbol kinds, completes the `struct` keyword, and rejects it in rename.

### 10. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-lsp`] Add unit enums, explicit as casts, and dual-namespace module types

Top-level C-style unit enums are now supported: `enum Color { Red, Green = 5, Blue }`. Variants have no payload, discriminants start at 0, increment in declaration order, may use explicit compile-time `Int` values, and must be unique. `Enum::Variant` is the only variant syntax, and enum values compare only with the same enum type, ordered by discriminant. `enum` is now a reserved keyword.

`as` is the explicit cast syntax and converts only between `Int` and a unit enum. `Enum as Int` always works; `Int as Enum` accepts only declared discriminants, rejecting a compile-time invalid literal and reporting a runtime failure for an invalid runtime value. `Bool` is a built-in unit enum with `Bool::False = 0` and `Bool::True = 1`; `true`/`false` and `Bool::True`/`Bool::False` are equivalent and remain available under `--no-std`. Runtime enum and `Bool` values use the existing scoreboard slots.

Value and type names now live in separate module namespaces. `export name;` exports that name from both namespaces, `use` imports both while checking conflicts separately, local annotations accept enum types, and qualified references support `ns.file.Type` and `ns.file.Enum::Variant`. Textual IR version 3 records casts as `enum_cast(expr, [...])`, compacting to a literal when the target discriminant is valid. `bsc-lsp` reports enum declarations and variants as `DocumentSymbolKind::Enum` and `EnumMember`, completes the `enum` keyword, and rejects keywords in rename.

### 11. [`crates`] [`bsc`] Select preview Minecraft 1.20.2 through 1.21.1 backends

`bsc --backend 1.20.2`, `--backend 1.20.3`, `--backend 1.20.4`, `--backend 1.20.5`, `--backend 1.20.6`, `--backend 1.21`, and `--backend 1.21.1` now select preview backends. 1.20.2 emits pack format 18; 1.20.3 and 1.20.4 emit pack format 26; 1.20.5 and 1.20.6 emit pack format 41; 1.21 and 1.21.1 emit pack format 48 and use singular `function`, `tags/function`, `advancement`, and `predicate` resource directories. The default remains 1.20.1, and its generated output is unchanged. Preview backends use the current command, hook, and text surface; explicit NBT paths and values, predicate JSON, and command text are sent as written and are not translated between versions. The 1.20.5, 1.20.6, 1.21, and 1.21.1 previews do not convert item stacks or item arguments to data components. Selecting a preview logs a warning unless logging is disabled. Additional version profiles are registered in the compiler but are not selectable yet.

### 12. [`crates`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] Analyze project modules in the language server

`bsc-lsp` now loads the workspace project's `source` and `includes` from `backslash.json`, or discovers `src/main.bsl` and `src/lib.bsl`, and analyzes open documents as the root or an included module. Included module files are analyzed with their project role instead of as independent roots, and each open document receives diagnostics for its own source in that graph.

Cross-file navigation now works for imported and fully qualified declarations. Hover, definitions, references, rename, completion of imported names, and signature help resolve through the module graph. Hover, completion, and signatures for source-backed standard-library APIs use the embedded source declarations. The VS Code extension watches `backslash.json` and `.bsl` files, and open diagnostics are refreshed when a related module changes.

### 13. [`crates`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] Use the workspace target in bsc-lsp

`bsc-lsp` now reads `backend` from the workspace folder's `backslash.json`, or from its process directory when no workspace folder applies, and uses that profile's exact version for diagnostics and target-sensitive document queries. The target controls exact-version conditionals and profile-specific command-wrapper and hook completions. The default remains 1.20.1 when the file or backend is missing. Unreadable, malformed, or unsupported configuration logs to stderr, sends a `window/showMessage` warning, and falls back to 1.20.1.

Configuration is resolved for each request, so later queries observe the current backend. Open diagnostics are republished when a client sends `workspace/didChangeWatchedFiles`; the VS Code extension watches `backslash.json` and sends this notification. In a multi-folder server, a document uses the configuration of the deepest containing workspace folder.

### 14. [`crates`] [`lang-backend`] [`bsc-analyzer`] [`bsc`] Report runtime failures with fixed feedback and cleanup

Runtime failures now print one fixed line to chat and the server log, report each root cause once, stop the current synchronous entry (`main`, a hook, or a public function), and clear runtime call frames before later entries run again. The current messages are `[bsc] runtime failure: recursion-limit (max_recursion_depth=<n>)`, `[bsc] runtime failure: array-index`, `[bsc] runtime failure: enum-cast`, and `[bsc] runtime failure: internal`.

Recursion depth overflow, out-of-bounds runtime array reads, writes, and removals, and invalid runtime `Int as Enum` casts now use this shared feedback channel and cleanup path. The generated failure reporters live under internal functions, suppress duplicate reports from propagated failures, and reset state on the next entry.

### 15. [`crates`] [`lang-frontend`] Add command wrapper modules std.entity, std.team, std.effect, std.particle, std.sound, and std.world

The embedded standard library now provides typed command wrapper modules that compile on every selectable backend. `std.entity` covers tag add and remove, entity and position teleport, and entity kill. `std.team` covers team creation with standard collision and friendly-invisibility settings, membership, collision rules, and friendly invisibility toggles. `std.effect` covers effect give, hidden-particle give, clearing one effect, clearing all effects, and the `INFINITE` duration constant. `std.particle` covers spawning at the current position, at a compile-time position, and with a full area form. `std.sound` covers position-based play and stopping sounds. `std.world` covers absolute setblock and fill, time, and weather. All wrapper arguments are compile-time values, and both modules remain unavailable under `--no-std` like other embedded modules.

### 16. [`crates`] [`lang-frontend`] Add generated vanilla registry constant modules to the standard library

The standard library now provides generated `std.minecraft_items`, `std.minecraft_blocks`, `std.minecraft_entities`, `std.minecraft_sounds`, `std.minecraft_particles`, `std.minecraft_effects`, and other `std.minecraft_*` modules. Each module exports both a text constant holding the resource location and a `<PREFIX><NAME>_ID` integer constant holding the selected backend version's numeric vanilla registry protocol ID, such as `std.minecraft_items.ITEMS_DIAMOND_SWORD` (`"minecraft:diamond_sword"`) and `std.minecraft_items.ITEMS_DIAMOND_SWORD_ID`; names that do not exist in the selected backend are omitted through target conditionals and fail with BSL3005 when referenced. The modules embed automatically when present under `crates/lang-frontend/stdlib/` and are disabled with `--no-std`.

### 17. [`crates`] [`lang-frontend`] Add std.item, std.predicate, and std.random standard modules

The embedded standard library now includes three version-aware modules that compile on every selectable backend. `std.item` provides `give_stack` for complete item arguments and `give_custom` for custom item data, emitting the pre-1.20.5 NBT suffix on 1.20.1 through 1.20.4 and the `minecraft:custom_data` component form on 1.20.5 and later. `std.predicate` provides `holding_item` and `holding_custom` main-hand predicates, using the item `nbt` field before 1.20.5 and the component `predicates` map with `minecraft:custom_data` from 1.20.5 onward. `std.random` provides `chance(probability)` over a generated `minecraft:random_chance` predicate with a compile-time numeric probability text. All three remain unavailable under `--no-std`.

### 18. [`crates`] [`lang-frontend`] Add std.math and std.array standard modules

The embedded standard library now includes two new modules on every selectable backend. `std.math` provides runtime integer helpers `abs`, `min`, `max`, `clamp`, `sign`, `gcd`, `pow`, and `isqrt`. `std.array` provides free functions over arrays: `array_sum`, `array_min`, `array_max`, `array_contains`, `array_index_of`, `array_reverse`, `array_sorted_ascending`, and `array_sorted_descending`. Array helpers return new arrays and keep value semantics, and the equality-based search helpers are generic over element types that support `==`. Both modules are embedded sources and remain unavailable under `--no-std` like other standard modules.

### 19. [`crates`] [`lang-frontend`] Add std.player command wrappers and entity summon helpers

The embedded standard library adds a `std.player` module and extends `std.entity` on every selectable backend. `std.player` provides `set_gamemode`, experience and level changes with `add_experience`, `add_levels`, `set_experience`, and `set_levels`, title, subtitle, and actionbar messages with `show_title`, `show_subtitle`, and `show_actionbar`, plus `clear_title`, `reset_title`, and `set_title_times`. `std.entity` adds `summon_here`, `summon_at`, and `summon_at_position`. All arguments are compile-time values, and the title message helpers encode text as a text component for the selected backend.

### 20. [`crates`] [`lang-frontend`] Allow strings and JSON as compile-time constants

`const NAME = <compile-time text>;` now binds compile-time strings and JSON text at file or local scope. JSON object and array literals use the explicit `json { ... }` and `json [ ... ]` syntax; their bodies are strict JSON, preserve source formatting, and remain separate from bare NBT literals. Text constants can be supplied as the JSON argument to `predicate_matches`, as complete message or command arguments, and after a string or JSON literal in concatenations. They emit no runtime string storage and reject runtime values. Initializers follow the existing text expression grammar, so concatenations must start with a string or JSON literal.

### 21. [`crates`] [`lang-frontend`] Conditionally compile source for the selected backend version

Source files can select lines with `#if`, `#elif`, `#else`, and `#endif` using exact backend version symbols such as `BACKEND_1_20_1`. Conditions support `!`, `&&`, `||`, parentheses, and `true` or `false`. The selected `--backend` or `backslash.json` version chooses the active branch; inactive branches are skipped before lexing, while directive syntax and condition names are still validated.

The compiler reports unknown condition names and malformed directives, and the selected branch is resolved before textual `.bslir` emission and is not re-evaluated from IR. Programs without conditional directives keep their existing output.

### 22. [`crates`] [`lang-frontend`] Extend std.position and std.time and add std.query.exists

`std.position` now provides `Vector3` methods `add`, `sub`, `scale`, `distance_squared`, and `manhattan_distance`. `std.time` adds `MINUTE`, `HOUR`, and `DAY_CYCLE` constants plus runtime deadline helpers `elapsed_since`, `has_elapsed`, `deadline_after`, and `deadline_reached` built on `game_time()`. The new `std.query` module exports `exists(selector)`, a template over `entity_count` that returns `Bool`. All three modules compile on every selectable backend and are unavailable under `--no-std` like other embedded modules.

### 23. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Add generic types, functions, methods, and impl blocks

Structs, enums, functions, methods, and inherent `impl` blocks can now declare Rust-like type parameters such as `struct Box<T> { value: T }`, `enum Option<T> { None, Some }`, `fn identity<T>(value: T) -> T`, `impl<T> Box<T> { ... }`, `impl Box<Int> { ... }`, and `fn map<U>(self, value: U) -> Box<U>`. Generic types are nominal and monomorphized per concrete type arguments. Call, method, associated-call, struct-literal, and enum-variant type arguments are inferred from arguments, fields, receivers, and expected types, or written explicitly with turbofish syntax such as `identity::<Int>(1)`, `Box::<Int>::new(1)`, `value.method::<Bool>(false)`, and `Option::<Int>::Some`. Generic types, functions, and methods can be exported and used across modules with `use` or qualified names. Recursion through arrays remains supported for generic structs, including `Array<Tree<T>>`, while direct recursive containment is rejected.

Generic `pub` functions, `main` type parameters, generic templates, and expanding recursive generic specializations remain unavailable. Function and method overloading is covered by a separate feature entry. Document queries, definitions, hover, and signature help now show type parameters and resolve generic type references and generic impl methods.

### 24. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Add the std.position module and canonical Bool declaration

The standard library now provides `std.position`, exporting `struct Vector3 { x: Int, y: Int, z: Int }` and `fn position() -> Vector3`. `position()` returns the floor of the current execution position on each axis; use it after `use std.position;` or fully qualified as `std.position.position()`. The language-level `position_int("x" | "y" | "z")` query remains available and requires no import.

`Bool` keeps its built-in unit-enum identity with `False = 0` and `True = 1`, stays available without imports and under `--no-std`, and now has a canonical standard-library declaration backing editor queries and documentation. Redeclaring built-in type names such as `Bool` in source modules, including replacement `std` modules, is rejected as a conflict.

### 25. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Evaluate struct and array constants at compile time

Constant declarations now accept an optional type annotation, as in `const ORIGIN: Point = Point { x: 0, y: 0 };` and `const SIZES: Array<Int> = [2, 3];`. Annotated constants and constants built from value expressions evaluate struct literals, array literals, field and index reads, `Bool` conditions and comparisons, `as` casts, and the `len()`, `push()`, `concat()`, and `remove()` array methods at compile time. Scalar results of a compile-time aggregate can be read from later constants, such as `ORIGIN.x` and `SIZES[0]`, and scalar fields of struct constants can be read in runtime expressions, such as `ORIGIN.x`, while a whole aggregate constant cannot be used as a runtime value or in raw interpolation. Unannotated `const` initializers starting with `[` or `{` keep their existing NBT literal meaning, and aggregate constants generate no runtime storage or array helpers. Unknown fields, out-of-bounds indexes, type mismatches, and constant cycles are compile errors. Document queries resolve constant annotations and compile-time field and array element types.

### 26. [`crates`] [`lang-frontend`] [`bsc-analyzer`] [`bsc`] Add inherent impl methods and associated functions for structs and enums

Declared struct and enum types now support top-level inherent `impl Type { ... }` blocks with by-value `self` methods and associated functions. A declaration with `self` as its first parameter is a method called as `value.method(...)`; a declaration without `self` is an associated function called as `Type::name(...)` or `ns.file.Type::name(...)`. Methods can also be called explicitly with the receiver as the first argument, such as `Type::method(value, ...)`. Methods and associated functions follow the function rules: they may contain commands and side effects, return any value type or `Void`, use early `return`, and may recurse within the configured depth limit. An `impl` block may target a declared, imported, or qualified struct or enum type and may appear in any included module once the type is visible.

The `self` receiver is copied by value. Assigning to `self`, its fields, or its nested fields and array elements changes only the method's copy; the caller's value is unchanged. To update the caller's value, return a new value and reassign it, as in `p = p.shifted(2, 3);`. Struct and array arguments and results copy by value through the existing runtime value paths. Inside a method body, `self` is a value expression for the receiver, while selector positions such as `execute as self` and `execute at self` keep their current primary-entity meaning.

Impl methods are private runtime functions and cannot be written `pub`. Built-in types and arrays cannot have inherent impl blocks, method and associated calls are rejected in compile-time constant initializers, compile-time/template method parameters are not supported yet, and duplicate method signatures on one type are compile errors. Traits, trait impls, associated types, and default methods are covered by a separate feature entry, and function and method overloading is covered by another feature entry. Document queries, definitions/references, hover, and signature help now resolve inherent methods and associated functions locally and across module graphs.

### 27. [`crates`] [`lang-frontend`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] [`zed`] Add traits, associated types, default methods, and trait bounds

Traits are now top-level items: `trait Show { type Item; fn show(self) -> Self::Item; fn twice(self) -> Self::Item { return self.show(); } }`. Traits support generic parameters, supertraits, associated types, required methods, default methods, and associated functions. Implement a trait with `impl Show for Point { type Item = Int; fn show(self) -> Self::Item { ... } }`, including generic impls such as `impl<T: Show> Show for Box<T>`; trait impls may target declared structs and enums and built-in `Int`, `Bool`, and `Array<T>` types. Associated types can be projected with `Self::Item`, `T::Item`, and `<T as Trait>::Item`. Trait bounds such as `T: Show` and `T: Show + Labeled` apply to generic functions, methods, structs, enums, traits, and impls, and calls dispatch statically per concrete type. Missing members, signature mismatches, extra impl methods, unknown trait bounds, supertrait violations, duplicate or overlapping impls, and inherent/trait method name conflicts are diagnosed.

Traits live in the type namespace and can be exported and imported like other types. Importing an exported trait with `use` enables `.method(...)` calls in that module; qualified trait names are accepted in bounds and impl headers. Explicit associated calls such as `Type::method(value)` continue to resolve through the type's impls. Document queries resolve traits, associated types, trait impl headers and methods, bounds, and projections locally and across module graphs; `bsc-lsp` reports trait declarations and associated types with trait and type-parameter symbol kinds, completes the `trait`, `impl`, and `for` keywords, and rejects the new keywords in rename. Tree-sitter, Zed, and VS Code highlighting classify the new and existing declaration keywords (`trait`, `enum`, `struct`, `impl`, `for`, `raw`, `proc`), `::`, and built-in type names (`Int`, `Bool`, `Void`, `Array`, `Selector`, `Text`, `NbtPath`, `Position`, `Self`). Trait objects, `where` clauses, generic associated types, associated type defaults, and compile-time parameters on trait or impl methods remain unsupported.

### 28. [`crates`] [`lang-frontend`] [`ir`] [`bsc-analyzer`] Add compile-time template functions

Functions can now declare compile-time parameters with the `Selector`, `Text`, and `const Int` types, optionally mixed with runtime parameters of any value type. A function with at least one compile-time parameter is a template: calls specialize its compile-time arguments and inline the body at the call site instead of creating a separate Minecraft function. Templates return any runtime value type or `Void` and can be called from ordinary functions, hooks, and execute blocks.

Compile-time arguments accept selector values, compile-time text values, and compile-time integer expressions; runtime locals and query results are rejected. Templates cannot be `pub`, recursive, or contain `await` or `spawn`, and template calls returning a runtime value are runtime values rather than compile-time constants.

### 29. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Add runtime arrays with indexing and non-mutating methods

`Array<T>` is now a built-in runtime type with elements of `Int`, `Bool`, a unit enum, a struct, or another array. Array literals use `[value, ...]`, empty literals require an `Array<T>` annotation, index reads use `values[index]`, and indexed assignment writes an existing element with `values[index] = value;` or `bag.items[index] = value;` for a struct array field. `len()` returns the length, while `push(value)`, `concat(other)`, and `remove(index)` return new arrays and never mutate the receiver. Arrays and structs containing arrays compare with structural `==` and `!=`; ordered comparisons are rejected. Structs may declare array fields, array values copy on assignment, and out-of-bounds reads, writes, and removals report a runtime failure that stops the current synchronous entry.

Arrays are runtime locals, compile-time `const` values, and function parameters and return values with an `Array<T>` annotation copied by value; ordinary function-call arguments and unannotated `const` initializers keep the existing NBT list meaning for `[...]`. Nested indexed assignments and field assignment through array elements are not available yet. Textual IR version 3 records arrays as `array(...)`, `array_read`, `array_len`, `value_compare`, `set_index`, and comparison shapes, round-trips through `.bslir`, and generates per-namespace helpers under `__bs/array/` backed by NBT list storage. Document queries resolve `Array<T>` annotations, array element field accesses, and array method occurrences.

### 30. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Add runtime Bool locals and compound Bool conditions

Programs can now declare runtime `Bool` locals with `let flag = expression;` or `let flag: Bool = expression;`; `Int` locals also accept `let name: Int = ...;`. Conditions for `if` and `while` accept `Bool` expressions built from `true`, `false`, comparisons (`<`, `<=`, `>`, `>=`, `==`, `!=`), `!`, `&&`, `||`, and parentheses. Comparisons and boolean locals use the existing scoreboard slots as 0/1 values, and existing comparison conditions remain valid.

There is no implicit conversion between `Int` and `Bool`, so using an `Int` as a condition, a `Bool` in an integer position, or assigning a value of the wrong scalar type is a compile error. Structs, arrays, and traits are not part of this change.

### 31. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Support recursive structs through array fields

A struct can now recurse through an `Array<T>` field, as in `struct Tree { children: Array<Tree>, value: Int }`. Direct or indirect containment through plain struct fields is still rejected. Recursive values are finite trees that copy by value and support `==` and `!=` recursively. Textual IR version 3 records recursive comparison shapes as `shape_named_struct` and `shape_struct_ref`, and generated `__bs/array/` comparison helpers save recursive frames so nested array and struct comparisons remain correct. Document queries resolve fields of recursive struct types.

### 32. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Unify functions and pass structs and arrays by value

Functions now use one model: every function can issue commands and side effects, return any runtime value type or no value, and take parameters of any value type (`Int`, `Bool`, a unit enum, a struct, or `Array<T>`). `return` may appear at any depth inside `if` and `while`, and `return;` ends a `Void` function early. Struct and array parameters and results are copied by value across calls, including recursive structs carried through arrays and template runtime parameters; calls pass scalar values through the existing scoreboard slots and aggregate values through typed NBT storage slots, copying results back to the caller. Textual `.bslir` version 3 records parameter types and return types and reads older records with `Int` defaults.

### 33. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] Add compile-time execute matrices with configurable expansion limits

Execute statements now accept compile-time list operands for `as`, `at`, `in`, each `positioned` coordinate, and the block and radius arguments of `nearest_block`, `each_block`, and `target_block`. Selector lists hold selectors, selector constants, `self`, or `select(...)` expressions; text lists hold compile-time text expressions; integer lists hold compile-time `Int` expressions, inline integer lists, or `const Array<Int>` constants. Runtime arrays, runtime locals, and non-`Int` arrays remain compile errors.

Each matrix list is sorted and deduplicated before expansion: integers sort numerically and resolved selectors, dimensions, and block IDs sort by code point order. Multiple list operands expand as a Cartesian product in written clause order from outside to inside, with the `positioned` coordinates acting as separate x, y, and z axes and block searches using block then radius. Sorting and deduplication apply only to matrix consumption, so ordinary `const` and runtime arrays keep their order. Empty lists expand to zero invocations, while expansion above the configured limit reports BSL3102 instead of truncating silently.

Set the limit with `"max_matrix_expansion"` in `backslash.json` or `--max-matrix-expansion <n>` on `bsc check`, `bsc build`, and direct compilation. Values must be positive integers; the default is 4096, and CLI values override config, which overrides the default or recorded `.bslir` value. Version 3 `.bslir` records `execute_matrix` operations with ordered branches and round-trips them, and compiling `.bslir` checks the effective limit. Generated packs emit each matrix branch as an independent execute invocation with its own depth and failure guard in expansion order, so a runtime failure in one branch stops later branches, and non-matrix execute output is unchanged. The effective limit is published in the pack manifest `limits` object.

### 34. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] Allow runtime recursion with a configurable call-depth limit

Runtime functions can now call themselves directly and mutually, including methods, associated functions, generic specializations, and trait methods, within a configured maximum active call-frame depth. Template functions and compile-time evaluation still reject recursion, and a recursive generic specialization that keeps creating new type arguments remains a compile error (BSL3010).

Set the depth limit with `"max_recursion_depth"` in `backslash.json` or `--max-recursion-depth <n>` on `bsc check`, `bsc build`, and direct compilation. Values must be positive integers; the CLI overrides config, config overrides the default 64, and `bsc check` and direct compilation use the CLI value or default. Version 3 `.bslir` records and uses the effective limit unless an explicit CLI or config value overrides it, and generated pack metadata records the effective limits. Recursion uses explicit NBT-backed call frames, preserves aggregate values, works across `execute` blocks, and remains intact under the optimizer.

### 35. [`vscode`] [`zed`] Distinguish JSON and NBT keys from values in editor highlighting

The Backslash grammars now parse JSON objects, NBT compounds, lists, and single-quoted NBT strings. Keys in JSON and NBT objects use the property scope, while string, numeric, and identifier values keep their value scopes. The `json` literal prefix is highlighted as a keyword in both editors.

### 36. [`vscode`] [`zed`] Highlight target-conditional directives in VS Code and Zed

VS Code and Zed recognize `#if`, `#elif`, `#else`, and `#endif` directives and highlight them as control keywords. The rest of a condition line is highlighted by each editor's existing rules; Zed's tree-sitter grammar also recognizes `!` as an operator.

# 0.1.0 (2026-12-20)

0.1.0 is the first release of bsc. It includes the backslash compiler, the `bsc` command-line interface, the `bsc-lsp` language server, and the VS Code and Zed extensions.

## Feature

### 1. [`crates`] [`bsc`] Compile and check backslash programs from the command line

`bsc` compiles `.bsl` sources and `.bslir` IR bundles into Minecraft Java Edition 1.20.1 data packs or textual IR. `bsc check` reports diagnostics for one source, `bsc build` discovers `backslash.json` or the default source files and writes a pack or `.bslir` file, and a direct `bsc <file>` invocation compiles one `.bsl` or `.bslir` file. The command suite supports include files, explicit output directories, installation into a save directory or `level.dat`, opt-in aggressive optimization, stdin snapshots, JSON Lines output, and runtime log controls.

### 2. [`crates`] [`bsc`] Install the bsc skill in a project

`bsc skill install` writes the bsc skill from the workspace-root `SKILL.md` to `.agents/skills/bsc/SKILL.md` in the current directory. It replaces the bsc skill directory and keeps other skills in place. `bsc skill uninstall` removes `.agents/skills/bsc`.

### 3. [`crates`] [`bsc-analyzer`] Run compiler sessions and document queries

`bsc-analyzer` runs one or more named source snapshots through the frontend, IR, and backend, returns located diagnostics and an in-memory multi-namespace pack artifact set, exports canonical `.bslir` text, and compiles `.bslir` input through the same IR and backend path. Its read-only document surface provides symbols, occurrences, hover, definitions, visible definitions, reference lookup, completion context, folding and comment-folding spans, formatting, selection spans, signature help, and semantic tokens.

### 4. [`crates`] [`bsc-lsp`] Serve the Backslash Language Server Protocol endpoint

`bsc-lsp` synchronizes full open documents over stdio, publishes diagnostics, and serves document and workspace symbols, hover, definitions, references, completion with server-provided text edits, signature help, folding ranges that include consecutive comments, code actions for missing std imports, semantic tokens, formatting, selection ranges, rename and prepareRename, and document highlights. Workspace symbols search open documents and `.bsl` files under the workspace root.

### 5. [`crates`] [`ir`] Lower programs to control-flow IR and textual `.bslir`

`ir` lowers analyzed functions to basic blocks with explicit operations, effects, and `await` suspend transitions and verifies the resulting structure. The optional optimizer removes unreachable blocks and functions, folds constant branches and integer expressions, merges straight-line blocks, and inlines private raw-free functions with one call site. The versioned `.bslir` text form supports inspection, `bsc --emit-ir`, and recompilation from `.bslir` input.

### 6. [`crates`] [`lang-backend`] Emit Minecraft Java Edition 1.20.1 data packs

`lang-backend` turns namespaced IR programs into a deterministic data pack with function paths, command rendering, objectives and fake players, generated coroutine runtime, tags, predicates, hook providers, and in-memory artifacts. Runtime anchors and block searches lower to generated marker carriers, and `target_block` uses a pure-vanilla eye-ray search. The optional target-level optimizer simplifies expression and comparison lowering, fuses position reads, updates scores immediately, reduces branch no-ops, aliases and inlines generated functions, and removes empty and unreferenced generated functions.

### 7. [`crates`] [`lang-frontend`] Compile the backslash language

`lang-frontend` lexes, parses, resolves, and type-checks source into an analyzed program. It covers compile-time integer, selector, and NBT constants; NBT literals and SNBT; typed pure `Int` functions and `Void` procedures; runtime `Int` locals and assignment; `if`/`else`, bounded `while`, and `await wait`; execute blocks with `as`, `positioned`, `at`, `in`, `at nearest_block`, `at each_block`, and `at target_block`; tick, statistic, and event hooks; selector predicates; text and command wrappers; runtime anchors; and block, entity, position, score, and NBT operations. Diagnostics carry stable `BSL` codes and source spans.

### 8. [`vscode`] Use bsc from VS Code

The VS Code extension provides `Backslash: Check Current File`, `Backslash: Build Data Pack`, and `Backslash: Open Generated Data Pack`. It starts `bsc-lsp` for trusted workspaces and exposes live diagnostics and editor language features through VS Code providers. It contributes Backslash syntax highlighting and settings for the `bsc` path, `bsc-lsp` path, language server enablement, and generated output directory.

### 9. [`zed`] Use bsc from Zed

The Zed extension registers the Backslash language for `.bsl` files and starts `bsc-lsp`. It resolves the server from the `lsp.bsc-lsp.binary.path` setting, then `PATH`, then beside `bsc` on `PATH`. Syntax highlighting uses the Backslash tree-sitter grammar.
