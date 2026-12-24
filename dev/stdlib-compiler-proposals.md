# Standard library compiler proposals

These proposals cover compiler and language capabilities that block further standard library work. They are drafts: none of them changes the public interface until the user confirms the design. Each section records the current gap, options, compatibility impact, cost, and the decisions needed before implementation.

The source facts referenced here were checked in the repository:

- Template compile-time parameter types are `Selector`, `Text`, and `const Int`.
- `entity_score`, `location_score`, `global_score` and their setters parse a string literal key.
- `select(...)` predicates have no `limit` or `sort` clause.
- `predicate_matches` accepts compile-time predicate JSON text, and template bodies can assemble it from `Text` parameters.
- Command roots come from profile tables; `random` is not exposed by any selectable profile.
- Compile-time values in templates cannot be returned or bound across module boundaries as compile-time text.

## B1: NBT compile-time parameters or typed entity NBT write

### Gap

Templates cannot take NBT arguments. Commands such as `mc_data` accept NBT constants, but a standard helper cannot be written as `merge_entity_nbt(target, compound)` because there is no compile-time parameter type for NBT. `examples/possession_wand.bsl` writes entity NBT through six `raw` blocks for this reason.

### Options

1. Add `Nbt` as a template compile-time parameter type. A template specialization receives the canonical SNBT text of the constant and can pass it to `mc_*` wrappers or typed NBT statements.
2. Add a typed statement such as `set_entity_nbt` or `merge_entity_nbt` that accepts an NBT constant and a selector argument. This keeps the command surface typed but does not help other command wrappers.
3. Leave the compiler unchanged and keep using `raw` plus `mc_data` at call sites.

### Compatibility and cost

Option 1 changes template parameter checking, specialization key identity, document queries, signature help, and call-site argument classification. Option 2 adds a compiler-owned command surface and backend emission. Both must be validated on all eight selectable backends because NBT paths and fields are version-specific.

### Decisions needed

- Whether NBT template parameters are part of the public language or stay internal to standard modules.
- Whether the typed write form is needed in addition to the parameter type.
- How NBT values are printed and compared in diagnostics.

## B2: Compile-time `Text` score keys and Bool state

### Gap

`entity_score("key")`, `location_score("key")`, `global_score("key")`, and their setters require a string literal key at parse time. Standard modules cannot provide state helpers such as `flag_set(key: Text, value: Bool)`, so programs repeat literal keys and compare integers with `> 0`. The `possession_wand` example stores global integer flags with fixed keys and conflicts when two players use the wand at once.

### Options

1. Accept any compile-time text value as the score key, including text constants and template `Text` parameters. Because templates expand at the caller, the key can be resolved per specialization.
2. Keep literal-only queries and add compiler-owned Bool state helpers with fixed internal storage. This avoids exposing dynamic keys but limits standard modules.
3. Do nothing; document manual key literals as the current convention.

### Compatibility and cost

Option 1 requires parsing keys as general compile-time expressions instead of literal fields, collecting resolved keys after template specialization, and updating IR, LSP queries, and diagnostics. The key character rules stay the same. Option 2 is smaller but adds semantic surface. Either way, a following standard-library phase could add `std.state` helpers with per-entity and global flags.

### Decisions needed

- Whether score keys may come from text constants, template `Text` parameters, or both.
- Whether key resolution happens during analysis or after template expansion.
- Whether a Bool state form is part of the compiler or built in a standard module.

## B3: Selector `limit` and `sort`

### Gap

`select(...)` accepts conjunction predicates but has no `limit` or `sort`. Single-target commands need raw selectors such as `@e[tag=possession_follower,limit=1]`. Finding the first matching entity needs a global scoreboard flag and an `execute as` loop. `std.entity.teleport_to` can only take a selector that already resolves to the intended target.

### Options

1. Add compile-time clauses to `select`, for example `select(@e, p => ..., limit = 1, sort = nearest)`.
2. Add a compiler-owned single-target query or helper with fixed semantics.
3. Keep raw selectors as the escape hatch.

### Compatibility and cost

Option 1 touches selector AST, parser, semantic validation, execute matrices, entity count, template arguments, and backend selector rendering. Vanilla selector arguments such as `limit`, `sort`, and `distance` are stable across the selectable versions, but the chosen syntax must fit the existing `select` grammar. The current `select` predicate supports only specific comparisons, so the clause grammar needs a concrete design.

### Decisions needed

- Clause syntax and whether values must be compile-time constants.
- Supported sort modes and how `nearest` is positioned.
- Whether the clause is valid in every selector position or only in `execute` and command arguments.

## B4: Effect queries and compile-time text results

### Gap

Programs check effect presence by writing predicate JSON, as `examples/possession_wand.bsl` does with `HAS_INVISIBILITY`. `std.predicate` can now assemble JSON from compile-time text, but templates cannot return compile-time text, so a reusable predicate builder cannot be separated from `predicate_matches`. `std.text` is deferred for the same reason.

### Options

1. Add compiler-owned runtime queries such as `has_effect("minecraft:invisibility")` and effect amplifier or duration queries. This removes the need for JSON in common cases and stays version-adaptive inside the backend.
2. Allow pure compile-time functions that return `Text` or predicate JSON, usable in `const`, `predicate_matches`, and command arguments. This enables `std.text` and typed predicate builders.
3. Keep building predicate JSON inside templates that call `predicate_matches` directly, as `std.predicate` does now.

### Compatibility and cost

Option 1 adds query syntax and backend emission that must match entity predicate behavior across versions. Option 2 is a larger language change because compile-time evaluation currently cannot call user functions. Option 3 is already available and should remain the fallback.

### Decisions needed

- Which effect queries are needed beyond presence.
- Whether pure compile-time functions are in scope for the language, and how recursion and dependency cycles are rejected.
- Whether `std.text` waits for option 2 or only exposes command-specific helpers.

## B5: Expose the `random` command on supporting profiles

### Gap

`std.random` currently provides only `chance(probability)` through `minecraft:random_chance`. Integer-range random cannot be expressed: the `random` command root is absent from every profile command table, and selectors have no sort or limit. The plan for `std.random` recorded this conclusion.

### Options

1. Verify per backend when the `random` command exists and add it to the supporting profile command tables, then expose it through `mc_random`.
2. Add dedicated compiler-owned random queries or storage helpers.
3. Keep only `chance` until B3 or a verified command root exists.

### Compatibility and cost

Option 1 needs server verification of the command syntax and version boundary, profile data updates, command wrapper tests, and version-limited `std.random` exports so 1.20.1 does not see unsupported helpers. Option 2 is a larger compiler feature. Option 3 requires no work.

### Decisions needed

- Whether exposing vanilla commands added after 1.20.1 is allowed for preview profiles, given the current preview command policy.
- Which random forms are high value: integer range, pick from list, or random entity.

## Recommended order

1. B2 (`Text` score keys) because it unlocks `std.state` and reduces literal duplication across programs.
2. B1 (NBT template parameters) because it unlocks entity NBT helpers and removes raw command blocks from examples.
3. B3 (selector `limit` and `sort`) because single-target commands are common.
4. B4 (effect queries and compile-time text results) after deciding whether compile-time functions belong in the language.
5. B5 (random command exposure) only after server verification and an explicit preview command policy decision.

## Decision checklist

These are the decisions needed before implementation. Recommended answers are proposals only; no item is approved until the user confirms it.

### Global

- G1: Is the recommended order B2, B1, B3, B4, B5 accepted, or should the order change?
- G2: Should each approved item ship as its own change with tests, documentation, and a changelog entry, or as one combined change?

### B1: NBT compile-time parameters

- B1.1: Should NBT become a public template compile-time parameter type, or stay restricted to internal standard-library use? Recommended: public template parameter type.
- B1.2: Is a separate typed entity NBT write or merge primitive also required, or is NBT parameter support plus existing `mc_*` wrappers sufficient? Recommended: parameter support only.
- B1.3: Confirm that NBT values are passed by value as compile-time constants and are not mutable at runtime. Recommended: yes.

### B2: Compile-time `Text` score keys

- B2.1: Which compile-time text sources may supply a score key: string literals only, text constants, template `Text` parameters, or all three? Recommended: literals, text constants, and template `Text` parameters.
- B2.2: Confirm that keys must resolve to one static string per specialization and that runtime text cannot be a key. Recommended: yes.
- B2.3: Should Bool state helpers be built in a standard module such as `std.state` after B2 lands, or as compiler-owned state forms? Recommended: standard module helpers.
- B2.4: Existing literal-key syntax remains valid with unchanged generated names. Recommended: yes.

### B3: Selector `limit` and `sort`

- B3.1: Is the clause syntax `select(@e, p => ..., limit = 1, sort = nearest)` accepted? Recommended: yes.
- B3.2: Should `limit` accept only compile-time `Int` values and `sort` accept `nearest`, `furthest`, `random`, and `arbitrary`? Recommended: yes.
- B3.3: Should the clauses be valid in every selector position or only in command arguments and `execute` clauses? Recommended: every selector position, including `entity_count` and template selector arguments.
- B3.4: Are other selector arguments out of scope for this proposal? Recommended: out of scope.

### B4: Effect queries and compile-time text results

- B4.1: Which effect queries are needed: presence only, or presence plus amplifier and duration? Recommended: presence first, with amplifier and duration only if requested.
- B4.2: Are pure compile-time functions that return `Text` in scope for the language? Recommended: defer; keep building predicate JSON inside templates that call `predicate_matches`.
- B4.3: Should `std.text` wait for B4.2, or expose only command-specific helpers now? Recommended: wait until B4.2 is decided.

### B5: `random` command exposure

- B5.1: Does the current preview policy, which hides commands added after 1.20.1, remain in force? Recommended: keep the policy.
- B5.2: If the policy changes, which random forms are needed first: integer range, pick from list, or random entity? Recommended: integer range first.
- B5.3: Any `random` support requires per-backend server verification before profile facts are added. Recommended: required.
