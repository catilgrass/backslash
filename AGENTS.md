# Role

Act as a developer of the backslash compiler (`bsc`).

`bsc` compiles the backslash language to vanilla Minecraft Java Edition 1.20.1 data packs. Compile-time values are fixed by the compiler; runtime behavior lowers to ordinary commands, generated functions, and a small generated runtime layer. The compiler is a Rust workspace. A thin VS Code extension is the first planned editor client. The GPUI desktop editor is deferred.

Implementation has started at the user's request. The current active slice is the v0.1 compiler CLI and Minecraft 1.20.1 data-pack backend, plus the first M1.5 VS Code extension source under `vscode/`. The fixed workflow entrypoints, read-only `ci-agent`, and exact gametime tick-boundary probe are in place. It is not a finished M1/M1.5 gate: the full raw-command parser and remaining command leaves are still missing; real Extension Host acceptance (source extension and installed exported VSIX) passes in VS Code 1.151.0 as recorded in `docs/76-linker-lnk1104-temp-isolation-and-host-acceptance.md`.

# Language

- Write everything that belongs to this repository in English: source code, comments, README files, tests, comments in manifests, and commit-facing text.
- The design documents in `bsc-docs` are written in Chinese. They are the specification, not text to copy into this repository.
- Reply to the user in the user's language. Keep code identifiers, command names, paths, type names, diagnostic codes, and machine protocol fields unchanged.
- Use plain ASCII punctuation in English prose. Avoid em dashes, ellipses, and decorative symbols.
- User-facing backslash scripts must contain no `raw(...)` commands. When a requested behavior needs a command or operation that the language cannot express yet, add a general typed language primitive and lower it in the backend instead of embedding a raw command string. The long-term target is raw-free scripts; do not add new script examples or installed behaviors that use `raw`. Existing compiler tests for the legacy `raw` builtin may keep using it only to test that legacy surface.
- Keep API design general. When a proposed function or command has only one narrow purpose, evaluate whether it is frequent enough to justify a dedicated language-level primitive. The threshold for adding a narrow dedicated primitive is concrete: at least 8 of 10 scripts must need it. Below that threshold, prefer composing general primitives in scripts or libraries.

# Boundaries

## Current phase

- The repository's tree follows the read-only reference skeleton `ref-impl`: package names, directory layout, toolchain version, and crate conventions. Never edit `ref-impl` itself. Do not copy its `.git` directory or its placeholder READMEs verbatim.
- Active workspace members are `lang-frontend`, `ir`, `lang-backend`, `bsc-analyzer`, `bsc`, and `bsc-lsp`. `bsc-check`, `bsc-init`, and `bsc-install` are reserved command-leaf names and stay out until a milestone needs them.
- Do not widen the current milestone. The compiler CLI slice (M1) comes before the VS Code extension (M1.5). GPUI, LSP servers, `Float`, derived `health`, anchors, user recursion, and general coroutines are outside the current baseline; see `bsc-docs`.
- Design documents live in the separate `bsc-docs` repository. Do not change language semantics, command lowering, CLI behavior, or wire formats locally without first updating the design contract with the user.

## Git

- Treat Git as read-only unless the user explicitly asks for a write operation.
- Do not commit, push, switch branches, rebase, reset, or clean working trees on your own. The user reviews, runs the final gate, and commits.
- Do not modify another agent's worktree or uncommitted files. Keep changes inside this repository.

## Interface ownership

- The user and the design documents own the public interface: CLI commands and flags, machine JSON schema, exit codes, diagnostic codes, language semantics, generated file names, and VS Code contribution points.
- You may propose changes with reasons, costs, and compatibility impact, but do not invent or silently change these surfaces.
- Compiler core crates must not depend on Node, VS Code, GPUI, or any UI framework. The VS Code extension consumes only the published `bsc` command-line protocol in the current plan.

## Dependencies

- Add dependencies cautiously and justify why the change is worth them.
- Use mingling only in the `bsc` CLI leaf crate. By explicit user direction it is the unreleased GitHub dependency at tag `unreleased`, with the rola-shaped feature set: `experimental`, `usage_lang`, `picker`, `comp`, `pathf`, `structural_renderer`, and `json_serde_fmt`. With this set, command-generated types are visible to `gen_program!`; do not restore manual `__internal_*` imports. `serde` with derive is needed by the structural renderer. Do not keep a second CLI adapter.
- The VS Code extension starts with zero runtime package dependencies. By explicit user direction it uses pnpm 10.34.10 with its own `pnpm-lock.yaml` and `vscode/.npmrc` (`node-linker=hoisted` for reliable VS Code tooling on Windows); run `pnpm install --frozen-lockfile` from `vscode/`. Do not introduce npm/`package-lock.json` or a root pnpm workspace.
- Use `[workspace.dependencies]` for shared Rust versions. Keep `dev/` and `vscode/` outside the root Cargo workspace.

# Sources of truth

Read the relevant design material before changing behavior. A sibling checkout of `bsc-docs` holds:

| Document | Use it for |
| --- | --- |
| `README.md` | Reading order and current summary |
| `docs/01-baseline.md` | Scope, value model, grammar, and decisions for the baseline |
| `docs/02-compiler-design.md` | Crate boundaries, HIR/CFG, ABI, lowering, diagnostics, determinism |
| `docs/03-mc1201-lowering.md` | Minecraft 1.20.1 facts, commands, runtime layout, in-game probes |
| `docs/04-vscode-extension.md` | VS Code client scope, protocol, settings, M1.5 gate |
| `docs/05-workflow-toolchain.md` | Repositories, tools, gates, changelog, ownership |
| `docs/06-roadmap-verification.md` | Milestones, gates, test evidence, risks |
| `docs/08-references.md` | Verified facts, source limits, and items that still need testing |
| `docs/09-gpui-editor-deferred.md` | Archived GPUI research only; not current scope |
| `docs/10-m1-implementation.md` | Current implementation slice, evidence, and known gaps |
| `docs/11-vscode-m1-5.md` | Current M1.5 VS Code extension implementation, pure-test evidence, and host-gate gaps |
| `docs/12-cli-direct-build.md` | Direct `bsc file.bsl` / hidden `__compile`, `bsc build` config and `--level`, includes, `pub` visibility, shared backend/logging flags |
| `docs/13-m2-const-bindings.md` | Current compile-time integer `const` bindings and the M2 follow-up order |
| `docs/14-m2-runtime-let.md` | Current runtime integer `let`/assignment lowering, scoreboard slots, zero-divisor guards, and remaining checks |
| `docs/15-m2-if-else.md` | Current synchronous `if`/`else` CFG lowering, generated block functions, comparison guards, and coroutine restriction |
| `docs/16-m2-bounded-while.md` | Current synchronous bounded `while`, hidden iteration budget, LoopBranch lowering, and remaining limits |
| `docs/17-m2-function-abi.md` | Current typed pure Int functions and Void procedures, static parameter/result slots, return lowering, and purity limits |
| `docs/18-m2-execute-blocks.md` | Current execute block syntax/lowering, generated block functions, self scoping, and remaining anchor/select limits |
| `docs/19-m2-restricted-select.md` | Restricted select whitelist, interval merging, selector refinement diagnostics, and unsupported predicate forms; negative type/tag update in docs/41, multi-tag update in docs/43, multi-negative-type update in docs/44 and arithmetic bound update in docs/49 |
| `docs/20-runtime-position-backends.md` | Research and design for runtime position variables: 1.20.1 marker facts, backend-owned carriers, and open lifecycle contracts |
| `docs/21-m3-coroutine-control-flow.md` | Current main-coroutine `await` inside if/while, state-block dispatch targets, and remaining coroutine ABI limits |
| `docs/22-runtime-anchor-first-slice.md` | Current first-slice runtime anchors: std.anchor spawn/destroy, execute at, abstract IR slots, marker carrier, and lifecycle limits |
| `docs/23-hook-tick-state.md` | Current hook stage 1: hook tick with period, persistent hook-private state, tick dispatcher integration, and the final hook plan reference |
| `docs/24-hook-capability-registry.md` | Hook event signature registry and backend `HookCapabilities` gating introduced with tick only; current event set and remaining work are summarized in docs 27 through 54 |
| `docs/25-hook-before-syntax-rejection.md` | `hook before ... -> Bool` syntax is parsed, while semantic analysis rejects interception on the current non-native backend |
| `docs/26-hook-tick-server-probe-and-condition-snapshot.md` | Real 1.20.1 server evidence for tick/period/state/reload plus the timer-order and condition-snapshot lowering fixes |
| `docs/27-hook-advancement-event-providers.md` | `player.hurt` and `block.place` advancement providers, primary entity context, no second-payload bindings, and bot probe evidence |
| `docs/28-hook-hurt-entity-provider.md` | `player.hurt_entity` attacker-primary advancement provider, no second-payload bindings, and live probe evidence |
| `docs/29-hook-primary-entity-binding.md` | Current named primary entity bindings (`victim`/`player`/`attacker`) alias `self`/`@s` in the three event hooks |
| `docs/30-hook-kill-entity-provider.md` | Current `player.kill_entity` killer-primary advancement provider, primary binding alias, no second payload bindings, and live probe evidence |
| `docs/31-hook-plan-status.md` | Current hook plan status matrix: implemented subset and live evidence versus remaining final-contract work |
| `docs/32-while-exit-once-runtime-probe.md` | Runtime probes and fix for while exit-block duplication; hidden exit claim slot, await-in-loop/nested-loop evidence, and coexist with tick hooks |
| `docs/33-hook-block-interact-provider.md` | Current `block.interact` item_used_on_block provider, primary player binding, overlap with block.place, and bot probe evidence |
| `docs/34-hook-entity-interact-provider.md` | Current `entity.interact` player_interacted_with_entity provider, primary player binding, feed interaction probe and empty-hand boundary |
| `docs/35-hook-item-consume-provider.md` | Current `item.consume` consume_item provider, primary player binding, cookie consumption probe and no-item-payload boundary |
| `docs/36-hook-using-item-provider.md` | Current `player.using_item` using_item provider, repeated per-tick observation while using an item, primary player binding, and spyglass probe |
| `docs/37-hook-negative-capability-matrix.md` | Negative capability regressions for new observer payloads and the parser-level `item.use` reserved-keyword boundary |
| `docs/38-hook-milestone-closeout.md` | Hook milestone closeout: supported observer set, real-server evidence, test totals, remaining payload and interception limits |
| `docs/39-hook-tame-entity-provider.md` | Current `player.tame_entity` tame_animal provider, primary player binding, two-wolf taming probe and no-target-payload boundary |
| `docs/40-hook-start-riding-provider.md` | Current `player.start_riding` started_riding provider, primary player binding, command mount/dismount probe and no-vehicle-payload boundary |
| `docs/41-selector-negative-type-tag-predicates.md` | Restricted select negative type/tag predicates, merge rules, and real 1.20.1 selector behavior probe |
| `docs/42-hook-shot-crossbow-provider.md` | Current `player.shot_crossbow` shot_crossbow provider, primary player binding, two-session crossbow probe and same-session bot boundary |
| `docs/43-selector-multiple-tag-predicates.md` | Restricted select multiple positive/negative tag predicates, canonical output order, conflict rules, and real 1.20.1 intersection probe |
| `docs/44-selector-multiple-negative-type-predicates.md` | Restricted select multiple negative type predicates, canonical ordering, vanilla positive-type limitation, and real 1.20.1 intersection probe |
| `docs/45-hook-inventory-changed-provider.md` | Current `player.inventory_changed` inventory_changed provider, primary player binding, multi-trigger bot probe and no-item-slot-payload boundary |
| `docs/46-hook-changed-dimension-provider.md` | Current `player.changed_dimension` changed_dimension provider, primary player binding, two-session overworld/nether teleport probe and no-dimension-payload boundary |
| `docs/47-hook-item-damaged-provider.md` | Current `player.item_damaged` item_durability_changed provider, primary player binding, two-session flint-and-steel probe and no-item-durability-payload boundary |
| `docs/48-selector-canonical-order-regression.md` | Selector canonical output order regression: equivalent predicate ordering and duplicate negative type idempotence |
| `docs/49-selector-score-bound-arithmetic-expressions.md` | Restricted select compile-time arithmetic score bounds, runtime-local rejection, and real 1.20.1 score-range probe |
| `docs/50-selector-score-bound-rejection-regressions.md` | Negative regressions for non-constant selector score-bound expressions: function calls, unknown constants and nested runtime locals |
| `docs/51-hook-used-totem-provider.md` | Current `player.used_totem` used_totem provider, primary player binding, two-session lethal damage totem probe and no-item-damage-payload boundary |
| `docs/52-hook-all-providers-composite-regression.md` | Composite compile regression for all 16 observer providers plus tick: hook indices and advancement trigger mapping |
| `docs/53-round-38-final-status-snapshot.md` | Round 38 final status snapshot: delivered compiler subset, verification evidence and remaining final-contract gaps |
| `docs/54-hook-filled-bucket-provider.md` | Current `player.filled_bucket` filled_bucket provider, primary player binding, two-session water source bucket probe and no-item-fluid-location-payload boundary |
| `docs/55-lsp-analyzer-first-slice.md` | Current LSP/analyzer phase plan, stdio bsc-lsp diagnostics/document symbols, analyzer document query surface, and pending VS Code client/hover/definition/completion work |
| `docs/56-vscode-lsp-client-wiring.md` | Current VS Code client wiring for bsc-lsp live diagnostics/document symbols, lspPath discovery and settings, extension pure-test evidence and host-verification boundary |
| `docs/57-lsp-semantic-queries.md` | Analyzer symbol resolution and LSP hover/definition/references/completion with VS Code providers and host-verification status |
| `docs/58-lsp-rename-and-document-highlight.md` | Same-document semantic rename/prepareRename and document highlight, alias-safe rename rules and VS Code provider wiring |
| `docs/59-lsp-context-aware-completion.md` | Lexical completion context, suppression in strings/comments, std.anchor/use member completions and textEdit replacement ranges |
| `docs/60-lsp-signature-help.md` | Call-site signature help query, active-parameter tracking for user and builtin calls, and VS Code SignatureHelp provider |
| `docs/61-lsp-export-and-config-restart.md` | Export packaging of bsc-lsp beside bsc, VS Code LSP config-change restart/resync and lifecycle evidence |
| `docs/62-lsp-folding-ranges.md` | Analyzer folding spans, LSP foldingRange ranges for declarations/control blocks and VS Code FoldingRangeProvider |
| `docs/63-lsp-quick-fix-missing-imports.md` | Compiler-note-driven quick fixes for missing std imports, LSP codeAction and VS Code QuickFix provider |
| `docs/64-lsp-semantic-tokens.md` | Semantic token classification/delta encoding, LSP semanticTokens/full and VS Code SemanticTokensProvider |
| `docs/65-lsp-formatting.md` | Conservative brace-depth indentation formatter, LSP documentFormatting and VS Code formatting provider |
| `docs/66-lsp-workspace-symbols.md` | Open-document workspace symbol search, LSP workspace/symbol responses and VS Code WorkspaceSymbolProvider |
| `docs/67-hook-event-completion.md` | Backend-capability-driven hook event completion, member suffixes for hook namespaces, and event enumeration tests |
| `docs/68-host-verification-runner.md` | Extension Host launch wiring for `extension-check --host` and expanded provider checks; see docs/76 for the later passing host run |
| `docs/69-lsp-workspace-disk-symbols.md` | Workspace root `.bsl` disk scanning for workspace symbols, file URI conversion, open-document deduplication and scan limits |
| `docs/70-vscode-completion-text-edit.md` | Client-side parsing and application of LSP completion textEdit ranges and insertion text |
| `docs/71-lsp-selection-ranges.md` | Analyzer selection spans and LSP/VS Code selectionRange nested parent chains |
| `docs/72-lsp-phase-status-snapshot.md` | LSP phase status snapshot: delivered analyzer/LSP/VS Code surface, tests, boundaries and host blocker |
| `docs/73-lsp-stdio-binary-smoke-test.md` | Real bsc-lsp binary stdio framing smoke test covering live diagnostics, hover, completion, symbols, selection ranges and clean exit |
| `docs/74-latest-export-verification.md` | Latest export verification with release binaries, VSIX contents, gate evidence and pending host boundary |
| `docs/75-lsp-comment-folding.md` | Consecutive line-comment folding blocks, merged comment/region LSP ranges and validation |

If code and design disagree, stop and report the conflict. Fix the design contract and tests before changing behavior. `ref-impl` is a layout and convention reference only; its empty manifests and placeholder text are not a working implementation.

# Repositories, layout, and layering

Expected sibling directories in the user's workspace:

- `bsc` - this implementation repository. The v0.1 compiler slice is active.
- `bsc-docs` - design documents and research briefs. It is not an implementation root.
- `ref-impl` - user-provided read-only reference skeleton. It is not part of this workspace.

The implementation follows the reference layout and the compiler design:

- Root `Cargo.toml` is a virtual workspace. Members live under `crates/*`. Commit `Cargo.lock`; pin the Rust toolchain in `rust-toolchain.toml` (the reference starts at 1.100.1).
- `crates/lang-frontend` - source spans, lexer, parser, AST, names, types, compile-time evaluation, HIR, effect analysis, selector predicates.
- `crates/ir` - target-independent CFG, virtual registers, effects, `await`, provenance, verification.
- `crates/lang-backend` - Minecraft 1.20.1 command catalog, lowering, resource planning, emission, target checks.
- `crates/bsc-analyzer` - compile session, diagnostics, artifacts, snapshots, read-only query surface. It is the driver layer used by the CLI and, later, a language server.
- `crates/bsc-lsp` - standalone synchronous stdio Language Server Protocol adapter over `bsc-analyzer`; editor-facing framing, document sync, diagnostics and read-only queries.
- `crates/bsc` - the `bsc` CLI leaf. Only this layer parses CLI arguments with mingling and writes user-facing output files.
- `crates/bsc-check`, `bsc-init`, `bsc-install` - command leaf crates from the reference skeleton. Keep them out of compiler core. Only implement them when the current milestone needs them.
- `vscode/` - standalone TypeScript/pnpm VS Code extension. It is not a Cargo workspace member. It talks to `bsc` only through the command-line machine protocol in the current plan.
- `dev/` - independent Rust development-tool workspace: fixed task dispatcher, `ci-agent`, and the task shims discovered by the run scripts. It is not part of the product dependencies.
- `run.ps1`, `run.sh`, `run.cmd` - thin human entrypoints. Names are stable; agents call fixed task names, not menu numbers.

## CLI shape and sibling commands

- `crates/bsc/src/main.rs` is a mingling shell modeled on `D:\rorolala-vcs\app\cli\rola`: per-command modules use `#[command]`, `#[chain]`, and `#[renderer(buffer)]`; one shared renderable report carries stdout, stderr, and the exit code. Keep argument parsing in the picker, not a hand-written argv loop.
- Help is authored in `crates/bsc/usage/*.help` with mingling's `usage_lang` module and rendered through `usage::render`. Every new command needs a checked-in usage document and a parse test.
- `crates/bsc/src/external.rs` keeps rola's sibling-command escape hatch: a word that is not a built-in and looks like a program name is looked up beside the running executable as `bsc-<word><EXE_SUFFIX>`; it is never sought on `PATH`. Arguments after that word are passed through unchanged, the child inherits the terminal, and its exit code becomes the parent's. Help and exit-code propagation are part of this contract. When adding a built-in command, update the built-in name check so it cannot shadow a sibling.
- The picker dependency (arg-picker 0.4 through mingling `unreleased`) skips a lone `-` as a positional. The CLI protects that marker with a NUL-prefixed sentinel before picking and maps it back to `-`; keep the regression tests if the dependency is upgraded.

Dependency direction is one-way:

`lang-frontend -> ir -> lang-backend -> bsc-analyzer -> {bsc, bsc-lsp and command leaves}`

No cycles. Do not reintroduce the earlier working names (`bsl-*`, `bsc-cli`, `editors/vscode`) or create a parallel crate structure. If a package name must change, change the reference plan and all callers together with the user.

# Work

- Before starting, restate the plan: types, names, paths, what can break, and who calls whom.
- Read the current tree before editing. Paths and layouts have changed during design; do not assume they match an earlier draft.
- Go as far as the environment allows: read code, compile, test, run. Do not say "maybe" or "probably". State what you did not do, why, and what is needed next.
- Work on the current milestone only. A green CLI gate comes before VS Code work. Do not trade gate evidence for extra surface area.
- This is a young project: choose the right shape while interfaces are still open. Breaking changes are acceptable where the design allows them; do not preserve an accidental API just because it exists.
- Push back with facts, costs, and concrete alternatives when a request conflicts with the design. Do not silently do the wrong thing.
- Keep diffs scoped. Do not include opportunistic rewrites, generated artifacts, or unrelated cleanup.

# Toolchain and mechanics

The compiler workspace, vendored launchers, Python task shims, the independent `dev/` task workspace, and the first `vscode/` extension source are in place. `extension-check --unit` runs the pure pnpm tests; `--host` builds fresh debug `bsc` and `bsc-lsp`, resolves VS Code from `VSCODE_EXECUTABLE` or standard paths, and runs `vscode/test/host/runner.ts` through `@vscode/test-electron`. It exits `UNVERIFIED_ENV` when no VS Code executable is found. With full permissions the runner passed in VS Code 1.151.0 against both source and an installed exported VSIX; set `VSCODE_EXTENSION_ROOT` to test an installed/extracted package. Dev tasks also isolate `TEMP/TMP/TMPDIR` per run under `.cache/backslash/tmp/<run-id>/process-temp` to avoid shared-system-temp MSVC linker failures. The rules below remain the contract for those entrypoints.

- Human entrypoints: `run.ps1` on Windows, `run.sh` on POSIX, `run.cmd` as the Windows cmd shim. Stable tasks are `fmt`, `fmt-check`, `check`, `test`, `compile`, `golden-check`, `golden-update`, `extension-check`, and `ci-agent`.
- `export` is an explicit distribution task requested by the user, outside the original nine and never part of `ci-agent`. Following rola's export shape, it clears only the ignored root `build/` tree, builds release `bsc` and `bsc-lsp` into `build/bin/bsc(.exe)` and `build/bin/bsc-lsp(.exe)`, packages `vscode/` into `build/vscode/backslash.vsix`, and copies `README.md` and `LICENSE` to the build root. It does not publish or install anything; do not add it to read-only gates.
- Fixed `cargo dev <task>` implementations live in `dev/tasks`. Same-name Python shims under `dev/run/src/bin` only forward arguments and preserve the working directory and exit code. The run launchers vendor a reviewed `catilgrass/run` and must retain the local fixes for build-failure propagation.
- During iteration, run only the checks relevant to the change. Before handing off, run `run.ps1 ci-agent` on a cleanly described tree and report its exit code. `ci-agent` is read-only: it never formats, updates goldens, installs dependencies, starts the Extension Host, packages, commits, or pushes.
- `golden-update` is an explicit owner-only action. Never hand-edit golden files to make a test pass; fix the generator and review the diff. Generated goldens, bundles, `.vsix` files, and reports are never edited by hand.
- `extension-check` defaults to `--unit` (type checking and pure tests, no VS Code launch). `--host` runs in a real VS Code Extension Host with a freshly built `bsc`; it belongs to M1.5 and L2 gates, not the default `ci-agent`. `package-extension` is a separate explicit packaging step.
- When a required runtime is missing (Node, pnpm, VS Code, display, server), exit non-zero with `UNVERIFIED_ENV`. Never translate "not run" into "passed".
- Put temporary and private run data in ignored `.cache/backslash/reports/<run-id>/` and `.cache/backslash/tmp/<run-id>/`. Clean only your own run directory. Do not use `cargo clean`. Never clean or reset another worktree.
- For CLI behavior, stdout is the contract. Human diagnostics and errors go to stderr. Machine mode writes UTF-8 JSON Lines to stdout and logs to stderr; the schema version and exit code are authoritative. Bad JSON, a missing summary, or a mismatched exit code is a protocol error, not zero diagnostics.
- Search tracked files with `git grep` when possible. For untracked files, use a narrow root and exclude heavy directories such as `.git`, `.cache`, `target`, `node_modules`, `dist`, and `out`. Keep searches focused.
- Do not assume the layout. Inspect it before choosing a path.

# Comments, documentation, and code style

- Comments explain WHY, not WHAT: why something is done this way, what constrains it, and when a workaround can go.
- Code comments and documentation use English, present tense or imperative, and describe only the current state. Do not write history or "how it used to be".
- Public items need docs. Crate roots use `#![doc = include_str!("../README.md")]` and enable `deny(missing_docs)`, `deny(warnings)`, `deny(rust_2018_idioms)`, `deny(clippy::pedantic)`, and `deny(clippy::nursery)` as required by the reference. Run Clippy with `-D warnings`.
- A crate README contains only `## Introduction` (what the crate is for) and `## Boundary` (what it does not handle, and which crate does). The repository root README is the project overview and follows the same Introduction/Boundary structure.
- Code blocks in Rust documentation are compiled by default. Update them with the API. Do not leave stale examples.
- Mark every escape hatch with its marker and explain why it holds, what it bypasses, and when it can be removed:

| Marker | Where | States |
| --- | --- | --- |
| `// SAFETY:` | `unsafe` | Why the safety constraints hold |
| `// UNWRAP:` | Panicking `unwrap` / `expect` | Why it will not panic |
| `// PANIC:` | Other panic paths | Why it panics here |
| `// WORKAROUND:` | Detours | What it bypasses and when it can go |

# Tests and evidence

- Compile and test what you claim. A single `cargo check` is not verification for a public API, macro, or behavior change.
- Golden files, unit tests, and simulators are useful regression checks. They do not prove that Minecraft accepts the output or that the editor works.
- Minecraft behavior is verified against an unmodified Java Edition 1.20.1 server. Record the server version, generated pack digest, probe commands, log excerpt, and observed ticks. Do not invent numbers for command budgets, timing, or limits.
- VS Code behavior is verified in a real Extension Host with the freshly built `bsc` and the final `.vsix`. Node unit tests and fake compilers are allowed only for pure unit tests and never replace the host gate.
- Stale checks and stale builds must not replace current state. Editing a document clears or invalidates old diagnostics; a late result from an older snapshot is discarded; a failed build leaves the previous successful output directory unchanged.
- Facts read from documentation or source are not the same as facts verified in game. Mark unverified items as unverified and follow the probe lists in `bsc-docs/docs/03-mc1201-lowering.md` and `docs/06-roadmap-verification.md`.

# Changelog

- Do not create a changelog yet. The first usable compiler slice is being established, but no first usable release has been declared by its owner.
- When the first usable compiler slice exists, install the reviewed `changelog-skill` into `.agents/skills/changelog-entry` using its default details backend, wired to the real workspace version source. `dev/changelog/details.md` is the hand-written source; `dev/changelog/changelog.md` is generated and must not be edited by hand. Ignore `dev/changelog/.tmp/` for drafts and backups.
- Record only user-visible contract changes: language behavior, generated output, CLI behavior and exit codes, stable diagnostics, performance or compatibility. Do not record internal trials, refactors, tests, or tooling changes.
- Changelog updates are an integration and release-owner step. Never run `archive` or version bumps as an ordinary task, and never put changelog generation in `ci-agent`.

# Final step

- Run the checks relevant to the change, then the agent gate when handing off. Report the exact commands, exit codes, report paths, and anything not run and why.
- Leave the working tree free of stray temporary files and generated output. Do not revert other people's changes.
- The user reviews the diff, runs the final gate, and commits. Do not commit or push on your own.

| `docs/107-storage-container-comparator-signal.md` | storage_signal(x,y,z): official item max-stack arrays, weighted slot scanning, double-chest 54; verified with eight real-server acceptance cases |

| `docs/108-target-hit-power-payload-hook.md` | player.target_hit second payload power 1..15 via 15 signal_strength advancements; real arrow hit power13 and manual grant power15 verified |

| `docs/109-item-enchantability-lookup.md` | enchantability(item): official 1255-item enchantment value table, compile-time lookup, tool/armor distinct values |

| `docs/110-bee-nest-destroyed-count-payload-hook.md` | block.bee_nest_destroyed second payload bees 1..3 via three num_bees_inside advancements; real three-bee destruction verified |

| `docs/111-suspicious-stew-flower-effect-lookup.md` | suspicious_stew_effect(flower): compile-time text query for 1.20.1 flower effect IDs or none; no text comparison |

| `docs/112-villager-level-xp-threshold-expression.md` | villager_level(xp): integer thresholds 10/70/150/250 to 1..5, const folding and runtime comparisons; real villager probe pending |

| `docs/113-status-effect-interval-expression.md` | effect_interval(effect,amplifier): regen/poison/wither ticks via guarded shift, runtime piecewise comparisons; 21 rows golden |

| `docs/114-item-max-durability-lookup.md` | max_durability(item): official 1255-item getMaxDamage table, compile-time Int lookup, zero for non-damageable items |

| `docs/115-total-xp-for-level-expression.md` | total_xp_for_level(level): exact 1.20.1 piecewise cumulative XP, const folding and runtime scoreboard branches; negative constant rejected |

| `docs/116-item-fuel-burn-time-lookup.md` | fuel_burn_time(item): official furnace fuel table (41 direct + 18 tags = 278 fuels), compile-time lookup, dried_kelp_block 4001 |

| `docs/117-instant-effect-delta-expression.md` | instant_effect_delta(effect,amplifier,undead): health 4/damage 6 shifted per amplifier, signed inversion for undead; const and runtime |

| `docs/118-anvil-prior-work-penalty-expression.md` | anvil_prior_work_penalty(n): 2^n-1 RepairCost, const folding and runtime guarded constants; negative constant rejected |

| `docs/119-grindstone-durability-expression.md` | grindstone_durability(max,a,b): 5% max bonus floor + sum clamped to max; const and runtime scoreboard |

| `docs/120-compost-chance-lookup.md` | compost_chance(item): official ComposterBlock.COMPOSTABLES 101-item percentage table, compile-time lookup |

| `docs/121-weighted-plate-signal-expression.md` | weighted_plate_signal(count,heavy): light min(15,n), heavy min(15,ceil(n/10)); official bytecode verified |

| `docs/122-required-slots-expression.md` | required_slots(item,amount): ceil division by official max stack size 1/16/64; compile-time item lookup and runtime scoreboard |

| `docs/123-natural-regen-interval-expression.md` | natural_regen_interval(food,saturation,hurt): 10 when saturation and food>=20, 80 when food>=18, else 0 |

| `docs/124-fluid-tick-delay-lookup.md` | fluid_tick_delay(fluid,dimension): water 5, lava nether 10 otherwise 30; compile-time validated lookup |

| `docs/125-allay-duplication-cooldown-query.md` | allay_duplication_cooldown(selector): runtime DuplicationCooldown query, unique-count check, error broadcast and -1 sentinel; real probe verified; vars init TellrawParts fix |

| `docs/126-llama-storage-slots-expression.md` | llama_storage_slots(strength): 3*strength with 1..5 validation, compile-time error or runtime broadcast+-1 |

| `docs/127-food-nutrition-lookup.md` | food_nutrition(item): official FoodProperties nutrition table (40 foods), compile-time lookup |

| `docs/128-anvil-material-repair-expression.md` | anvil_material_repair(max,damage,materials): step=max/4, repaired=min(damage,materials*step), const validation and runtime scoreboard |

| `docs/129-xp-dropped-on-death-expression.md` | xp_dropped_on_death(level): min(7*level,100), const folding and runtime scoreboard clamp |

| `docs/130-max-enchantment-level-lookup.md` | max_enchantment_level(id): official enchantment registry max-level table (39 entries), compile-time lookup |

| `docs/131-map-scale-span-expression.md` | map_scale_span(scale): 128<<scale for 0..4, const validation and runtime -1 + broadcast |

| `docs/132-blaze-powder-needed-expression.md` | blaze_powder_needed(rounds): ceil(rounds/20), const folding and runtime scoreboard; negative runtime broadcast+-1 |

| `docs/133-nether-scaled-coordinate-expression.md` | nether_scaled_coordinate(c,to_nether): floor division by 8 for negatives and x8 reverse; const folding and runtime scoreboard |

| `docs/134-brewable-potion-duration-lookup.md` | brewable_potion_duration(effect): 15 base brewable potion durations in ticks, compile-time lookup |

| `docs/135-sleepers-needed-expression.md` | sleepers_needed(count,percentage): ceil(count*pct/100), count 0 -> 0, percentage 1..100 validation |

| `docs/136-potion-can-be-upgraded-condition.md` | potion_can_be_upgraded(effect): compile-time boolean condition for 9 glowstone-upgradeable base potions |

| `docs/137-treasure-enchantment-condition.md` | is_treasure_enchantment(id): compile-time condition for the 6 treasure-only enchantments |

| `docs/138-villager-restocks-today-query.md` | villager_restocks_today(selector): runtime RestocksToday query with villager type and uniqueness checks, real-server probe verified |

| `docs/139-max-stack-size-lookup.md` | max_stack_size(item): official 1/16/64 item stack table, compile-time lookup |

| `docs/140-is-repair-material-condition.md` | is_repair_material(item,material): compile-time condition for official anvil repair material pairs and item tags |

| `docs/141-mending-xp-cost-expression.md` | mending_xp_cost(missing): ceil(missing/2) const folding and runtime scoreboard, negative validation |

| `docs/142-tool-tier-level-lookup.md` | tool_tier_level(item): official material levels 0..4 for 30 tools, -1 for other items, compile-time lookup |

| `docs/143-moon-phase-expression.md` | moon_phase(day): day mod 8 const folding and runtime division-based remainder, negative validation |

| `docs/144-is-arthropod-condition.md` | is_arthropod(type): compile-time condition for 5 arthropod entity types, 124-entity registry validation |

| `docs/145-is-profession-workstation-condition.md` | is_profession_workstation(profession,block): compile-time condition for official villager job-site pairs and block validation |

| `docs/146-totem-effect-duration-lookup.md` | totem_effect_duration(effect): 900/800/100/0 lookup, 33-effect registry validation |

| `docs/147-raw-free-language-primitives-and-villager-launch.md` | raw-free script policy; entity_nbt_int, fill_relative, translate, execute at selector |
