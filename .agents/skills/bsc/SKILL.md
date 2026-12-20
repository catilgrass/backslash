---
name: bsc
description: Use when working in the bsc repository. Covers the repository map, compiler flow, build and test tasks, verification, code and documentation conventions, changelog, and release workflow.
---

# bsc

`bsc` compiles the backslash language into vanilla Minecraft Java Edition data packs for a selected backend profile. Source passes through the language frontend, control-flow IR, and the profile-driven Minecraft backend. The CLI, language server, and editor extensions use the analyzed program and generated data-pack artifacts. All design and generated behavior stay within the pure vanilla Java Edition data-pack platform for the selected target.

This file is the repository-internal bsc skill. The public user-facing skill installed by `bsc skill install` is the repository-root `SKILL.md`.

## Repository

| Path | Content |
| --- | --- |
| `crates/lang-frontend` | Spans, target-conditional preprocessing, lexer, parser, AST, semantic analysis, compile-time values, diagnostics, selectors, NBT, hooks, and the analyzed program |
| `crates/ir` | Control-flow IR, the optional IR optimizer, and `.bslir` encoding and decoding |
| `crates/mc-profile` | Static Minecraft version profiles: accepted versions, pack manifests, layouts, function/text/NBT facts, command roots, hook providers, budgets, and verification status |
| `crates/lang-backend` | Profile-driven Minecraft emission, commands, functions, predicates, tags, runtime resources, hook providers, marker carriers, and the target-level optimizer |
| `crates/bsc-analyzer` | Compile sessions with a selected backend profile, diagnostics, in-memory pack artifacts, and read-only document queries |
| `crates/bsc` | CLI commands, usage documents, pack publication, world installation, and `bsc skill` |
| `crates/bsc-lsp` | Stdio Language Server Protocol adapter over `bsc-analyzer` |
| `vscode/` | VS Code extension: check and build commands, generated-pack opening, and the `bsc-lsp` client |
| `zed/` | Zed extension: Backslash language registration and `bsc-lsp` launch |
| `tree-sitter/` | Backslash grammar used by editor syntax highlighting |
| `res/` | Branding images and the root README's code-shelf source, render script, and PNG |
| `examples/` | Compiling reference programs |
| `tests/mc1201/` | Minecraft state-machine probe input and runner; its current log validation is specific to 1.20.1 |
| `dev/` | Repository task workspace and task shims behind `run.ps1` and `run.sh` |
| `dev/packaging/` | Windows MSI source and Linux package configuration |
| `.github/` | GitHub Actions CI and release workflow |
| `.agents/skills/changelog-entry/` | Changelog editor skill |
| `.agents/skills/bsc/` | Repository-internal bsc skill |
| `SKILL.md` | Public external bsc skill installed by `bsc skill install` |

## Branches

- `master` is the main line and the release branch. Release tags are created from it.
- `next` is the integration branch for the next version. Prepare each upcoming version there and merge it into `master` for release.
- Use `fix/` branches for fixes and `wip/` branches for work in progress.
- History does not need to be linear. Merge commits are allowed; rebasing is not required.

## Build and test

Run tasks through `run.ps1 <task>` on Windows, `./run.sh <task>` on Unix, or `cargo dev <task>`.

| Task | Action |
| --- | --- |
| `fmt` | Format Rust sources |
| `fmt-check` | Check Rust formatting |
| `check` | Run workspace Clippy with warnings denied |
| `test` | Run workspace Rust tests |
| `compile` | Build `bsc` and compile a source to an isolated pack |
| `golden-check` | Compare fixed input against committed goldens and check determinism |
| `golden-update` | Regenerate the committed golden directory |
| `extension-check` | Run VS Code tests: `--unit` for pnpm unit tests, `--host` for the Extension Host |
| `export` | Build the ignored `build/` hand-off tree: release binaries, VSIX, Zed extension, README, and LICENSE |
| `changelog` | Run the changelog editor |
| `ci-agent` | Read-only gate: `fmt-check`, `check`, `test`, `golden-check`, and `extension-check --unit` |

`run.ps1 ci-agent` is the final gate. Each task writes its report to `.cache/backslash/reports/<run-id>/report.txt`; task scratch data lives under `.cache/backslash/tmp/<run-id>/`.

Before hand-off, run the final gate on the finished tree and report the exact commands, exit codes, report paths, and anything not run. Clean only task run directories you created.

`run.ps1 golden-update` regenerates files under `crates/bsc-analyzer/tests/golden/`.

`run.ps1 extension-check --host` builds debug `bsc` and `bsc-lsp` and runs the VS Code Extension Host tests through `VSCODE_EXECUTABLE` or a standard VS Code installation.

`run.ps1 export` builds release `bsc` and `bsc-lsp` into `build/bin/`, packages the VS Code extension into `build/vscode/backslash.vsix`, copies the Zed extension into `build/zed/`, and copies `README.md` and `LICENSE` into `build/`.

## Compiler flow

1. `mc-profile` supplies the static target record for the selected backend.
2. `lang-frontend` applies target-conditional preprocessing for the exact selected backend version, resolves and links source modules, then analyzes the linked program with per-declaration standard-library imports using profile-owned command, hook, vocabulary, and validation facts.
3. `ir` lowers analyzed functions into basic blocks and terms with explicit operations and effects. Source compilation then runs a mandatory template-specialization inline pass before validation; generated specializations never reach `.bslir` or pack output, even when `--optimize` is off.
4. `lang-backend` emits commands, functions, predicates, tags, and runtime resources for the selected profile.
5. `bsc-analyzer` runs the stages, exposes module-aware source compilation (`compile_source_modules*`) alongside the legacy independent-program `compile_files*` entry points used by current multi-namespace tests, packages artifacts, and serves document queries to the CLI and `bsc-lsp`.

The workspace version lives in `[workspace.package] version` of `Cargo.toml`. The VS Code extension version lives in `vscode/package.json`.

## Backend profiles

- `crates/mc-profile` is a leaf crate shared by the frontend, backend, analyzer, CLI, and language server. Version facts live in its profile records rather than in scattered conditionals or unioned compatibility tables. IR instructions stay target-neutral; `.bslir` v2 records the exact target that selected target-dependent source as document metadata.
- A profile has a `ProfileStatus`:
  - `Planned`: metadata is registered, but the CLI rejects the version.
  - `Preview`: selectable and statically tested, but the backend is not fully server-verified. The CLI logs a preview warning unless logging is disabled.
  - `Verified`: selectable with recorded server-probe evidence.
- 1.20.1 is the default and verified profile. 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1 are selectable previews. The remaining registered profiles are planned. `--backend` selects one target per invocation; `backslash.json` accepts `backend`, and the CLI value overrides it. The selected target is recorded in `Pack.profile`. The previews reuse the shared 1.20.1 command roots and hook providers; they do not expose commands or hook events added after 1.20.1 or generate function macros. Pack formats are 18 for 1.20.2, 26 for 1.20.3/1.20.4, 41 for 1.20.5/1.20.6, and 48 for 1.21/1.21.1; 1.21 is the first selectable singular-layout profile. The 1.20.5 and later previews do not model item data components; explicit item NBT paths, NBT values, and command argument syntax are not translated.
- Each registered version string also supplies a target-conditional symbol `BACKEND_<version>` with dots replaced by underscores. Conditions compare against the exact selected version; aliases that share a profile remain distinct symbols.
- Profile records cover pack manifests, resource layouts, function capabilities, text encoding, NBT/item models, block and sound vocabularies, command roots, hook providers, budgets, and verification metadata. `lang-backend` currently asserts that a target is selectable; it encodes the existing text, score, and entity NBT component parts through profile-selected JSON or SNBT encoders. All selectable profiles still use JSON, and SNBT-text profiles remain planned.
- When adding or promoting a profile:
  1. Update `crates/mc-profile/src/data.rs`, the profile invariants, and `crates/bsc/usage/*.help`. The usage test checks the selectable backend descriptions and statuses.
  2. Fill the implemented command roots, hook providers, and vocabulary. Planned profiles intentionally have empty command and hook tables.
  3. Keep 1.20.1 output byte-identical and update goldens only for intentional target-specific changes.
  4. Probe runtime behavior on an unmodified vanilla server matching the target. Record server version, pack digest, commands, and logs in `bsc-docs`.
  5. Keep a profile at `Preview` until verification covers its advertised feature set, then record the probe evidence and promote it.
- Adding or changing version strings in `mc-profile` automatically changes the known target-conditional symbols; there is no second condition table to update. Keep the public skill examples and tests aligned when those symbols become user-visible.
- Current protocol limits:
  - `.bslir` v2 requires one top-level `target="<exact version>"` line before program blocks. Compiling v2 IR for another selected target, including another version in the same profile, is a `BSL2001` diagnostic with phase `ir` and no pack; the diagnostic points at the target field. Version 1 targetless IR remains accepted as legacy and is not target-checked. IR input still skips the frontend's capability checks: exact target equality proves provenance, not that hand-edited IR uses supported capabilities. `ir::bslir::decode` returns a `Document`; `Document::into_programs_for_target` enforces the check, and `Document::encode` preserves the decoded format version (v1 is never silently upgraded to v2). The free `bslir::encode` always writes v2 and requires the validated exact target. The analyzer rejects a profile/target pair where the target does not belong to the profile before analysis; the CLI still selects the target explicitly via `--backend` or config and does not infer it from IR.
  - Function files in macro-enabled profiles (1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1) treat a line starting with `$` as a macro line and a trailing backslash as a line continuation. The frontend rejects raw commands and `mc_*` command text that would produce either form under those profiles; 1.20.1 behavior is unchanged. `.bslir` input bypasses this frontend check, so hand-edited IR remains trusted input.
  - Block validation is policy-driven but incomplete: 1.20.1 checks block IDs against the builtin block table, while previews accept syntactically valid IDs. Generic block-state syntax is checked inconsistently across call paths, and no profile checks whether a state property belongs to the block. Do not describe compile-time block-state validation as complete.
  - `bsc-lsp` still uses the default profile for completions and document queries. Document queries evaluate target-conditional sources for the default 1.20.1 backend, and formatting preserves every conditional branch. Active-backend editor selection is not implemented.
  - `tests/mc1201` validates 1.20.1 server feedback wording. A new target needs a feedback-aware runner or a separate probe runner.

## Target-conditional compilation

- Source files may use line-based `#if`, `#elif`, `#else`, and `#endif` directives. `lang-frontend::conditional` replaces directive lines and inactive branch lines with spaces before lexing, preserving byte offsets and line endings. Inactive branch code is not lexed or parsed; directive syntax and condition names are still validated when their enclosing branch is inactive.
- Conditions support `BACKEND_<version>` for every registered version, `true`, `false`, `!`, `&&`, `||`, and parentheses. Only the exact selected version is true. Unknown conditions use `BSL3005`, directive syntax errors use `BSL2001`, and both use diagnostic phase `conditional`; conditional compilation adds no diagnostic codes.
- The CLI and build config pass the exact selected version through `CompileOptions.target_version`. A library compile that omits `target_version` uses the selected profile's canonical version. Source conditionals are resolved before IR emission; emitted v2 `.bslir` records that exact target and IR input validates it.
- `bsc-lsp` and the read-only document queries use the default 1.20.1 target. `format_indentation` deliberately formats the full original source and preserves all conditional branches.
- Editor highlighting uses the `conditional_keyword` token in `tree-sitter`, the Zed query in `zed/languages/backslash/highlights.scm`, and the VS Code TextMate grammar. After changing the grammar, regenerate with `npx --yes tree-sitter-cli@0.25.10 generate` in `tree-sitter/`, remove the generated `parser.exp`, `parser.lib`, and `parser.obj` artifacts, and validate with `tree-sitter parse` and `tree-sitter query`. Commit the grammar changes, then point `[grammars.backslash].rev` in `zed/extension.toml` at a commit that contains them.
- Frontend tests cover exact-version branches, boolean expressions, nesting, structural errors, unknown conditions, span preservation, directives inside statements and NBT entries, and byte-length preservation. Analyzer tests cover compiler options (including invalid profile/target pairs), target-bound `.bslir` acceptance and mismatch, legacy v1 input, document queries, and default-target editor behavior; CLI tests cover backend flag and config selection, emitted target headers, and mismatch diagnostics.

## Modules

- Design 185 defines the target module model. Source modules are wired through source compilation and the CLI; cross-namespace execution, standard-library source modules, and link-time pruning remain later work. `lang-frontend::modules::resolve_modules` takes the root source and explicitly supplied includes and resolves their declarations for one exact target.
- The resolver preprocesses each source for the exact target, parses with `parse_with_module_items`, assigns `<namespace>.<file stem>` module IDs (the file must end in `.bsl` and have a valid lowercase stem), and enforces exactly one root with one `main`; included modules may not declare `main` or hooks. It validates top-level `export` names, treats repeated exports as a warning and deduplicates them, and resolves user-module `use` imports. Existing `std.time`, `std.exe`, and `std.anchor` imports remain built-ins in this layer.
- `use` only resolves modules already present in the compilation. Unknown modules, duplicate imports, ambiguous imported names, and imported names conflicting with local top-level declarations are errors. Import cycles are allowed. The resolver does not analyze function bodies or produce output.
- `DeclarationImports` carries standard-library imports per linked function, template, and root hook. `analyze_with_import_plan` and `analyze_with_profile_and_import_plan` run semantic analysis with those declaration-scoped sets; in this mode Program-level `use` declarations are ignored, and top-level constants must use fully qualified standard-library names. Tests live in `crates/lang-frontend/tests/import_plans.rs`.
- Linked programs use `analyze_linked` or `analyze_linked_with_profile`. These expect the linker to have validated module rules and source-level top-level declaration names, so compiler-internal top-level names are accepted; local declaration validation remains active. `function_name_diagnostic` and `constant_name_diagnostic` are the shared source-name validators for single-file and linked analysis.
- `lang_frontend::link::link_modules` merges same-namespace modules into one `Program`. A single-module link preserves all source declaration names so single-source output stays compatible. With multiple modules it keeps public functions and root `main`, canonicalizes other top-level declarations as `__bs_m_<namespace>.<stem>.<name>`, resolves imported and `ns.file.name` references, rejects references to unimported public functions, checks local shadowing and duplicate/module source names, qualifies top-level standard-library constants, and returns `DeclarationImports`, a source map, and canonical-to-source display names. `LinkedProgram::locate` and `map_diagnostic` map global semantic spans back to a module.
- Fully qualified selector positions parse as `SelectorValue::Qualified(Path)` for execute clauses and `entity_count`; the linker rewrites valid references to canonical selector bindings. `crates/lang-frontend/tests/linking.rs` covers linked functions, constants, templates, std import scoping, public visibility, duplicate names, local shadowing, and cross-namespace rejection.
- `bsc-analyzer::compile_source_modules*` links the root and includes, analyzes with `analyze_linked_with_profile`, maps semantic diagnostics through the linked source map, substitutes canonical internal names in diagnostic messages/notes with their source spellings, preserves module-resolution warnings while still producing packs/IR, and runs template inlining, validation, and optional optimization like the legacy source path. Tests live in `crates/bsc-analyzer/tests/source_modules.rs`.
- CLI source compilation (`bsc check`, `bsc build`, and `__compile`) uses `compile_source_modules*`, so every `.bsl` source is a module including a one-file compilation. `.bslir` input still takes the independent-program IR path and rejects `--include`. `bsc check --include` accepts repeatable `-i/--include`. `crates/bsc/src/args.rs` extracts include options before picker parsing (`take_include_options`) because arg-picker's Vec grammar does not merge repeated flag groups; keep that path when extending include handling. Include values continue until the next flag-like token, so the positional source should come first as the usage documents. Old complete-program include fixtures were migrated to module files. `crates/bsc/tests/cli.rs` covers repeated check includes, module diagnostics paths, module packs, and module-aware `--emit-ir`.
- Cross-namespace modules currently fail with BSL2002 from the linker. A `use` names a module ID that includes the declared namespace, so an included file that declares a different namespace may first produce `UNKNOWN_IMPORT` (BSL3002) when the root import uses the root namespace's expected name; importing the file's real module ID reaches the linker check. Raw/proc block support is implemented; see the Raw and proc section. Cross-namespace runtime calls, standard-library source modules, link-time pruning, and editor module awareness belong to the later standard-library infrastructure work. The legacy independent-program `compile_files*`/`compile()` analyzer paths remain until a later migration.

## Templates

- Functions whose signatures contain `Selector`, `Text`, or `const Int` parameters are templates. `ParamType` lives in `lang-frontend::ast`; ordinary functions have only `Int` parameters. Templates may mix compile-time parameters with runtime `Int` parameters, return `Int` or `Void`, and cannot be `pub`. `main` is never a template.
- The frontend evaluates compile-time call arguments in the caller's scope, then creates a private specialization `AnalyzedFunction` with a generated name using `TEMPLATE_FUNCTION_PREFIX` (`__bs_tpl_`). The specialization has only the runtime `Int` parameters; compile-time parameters are bound as local integer, selector, or text values while its body is analyzed. Each source call site gets its own specialization, so generated functions have one call reference and are eligible for inlining.
- Template body analysis happens at specialization time. Declaration-time checks cover syntax, `pub`, invalid `main`, `await` anywhere in a template body, and cycles in the template-to-template call graph; templates that fail these checks are marked invalid and calls to them are not expanded. Other body semantics are checked per specialization, so unused template bodies are not fully analyzed. Ordinary pure-function and procedure rules still apply.
- `ir::inline_template_specializations` runs unconditionally from the source compile driver after IR lowering and before validation or optional optimization. It uses the normal IR inliner for generated functions and permits raw- and proc-containing targets; normal optimization still keeps those barriers. A source compile must not leave any `__bs_tpl_` function in IR or pack output.
- Template calls use the same argument syntax as other calls. Compile-time arguments support selector literals, selector constants, `select`, compile-time text values, and compile-time integer expressions; runtime locals and query results are rejected. Template calls returning `Int` are runtime expressions and cannot fill compile-time positions.
- Current scope: template parameter types are runtime `Int`, `Selector`, `Text`, and `const Int`; compile-time return values and `NbtPath`/`Position` parameter types are still pending. Exported templates can be imported or referenced by qualified name in linked modules; public templates remain rejected. Tests live in `crates/lang-frontend/tests/templates.rs` and `crates/bsc-analyzer/tests/templates.rs`.
- Document and signature-help queries display compile-time parameter types and still use the default target for source queries.

## Raw and proc

- `raw { ... };` and `proc { ... };` are reserved statement keywords and need no import. A raw block contains command items terminated by `;` and nested `proc` items; both raw blocks and standalone proc statements end with `};`. Command scanning respects quotes and bracket nesting, accepts and strips an optional leading `/`, normalizes line breaks to spaces, and runs the existing raw safety checks. Raw escapes are `\{{` for literal `{{` and `\\` for a literal backslash. The old `raw(...)` and `std.exe.raw` call form is removed and parses as a syntax error.
- Raw interpolation `{{ expression }}` evaluates compile-time Selector, Text, and Int values from constants, compile-time text bindings, and template compile-time parameters. Text is rendered with the selected profile's text-component encoding; runtime locals, runtime bindings, `self`, and NBT values are rejected. The NbtPath and Position parameter types and their interpolation remain pending from the template phase.
- `proc { ... };` injects decoded literal text using `\}` and `\\` escapes and skips BSL lexing, target checks, and interpolation. Interior source line breaks, indentation, and spaces are preserved. It lowers to IR `Operation::Proc`, is serialized as `proc text=...` in BSLIR v2, emits literal function lines, and is treated as a raw-like optimization barrier by both optimizers. It deliberately does not set `has_opaque_function_calls`, so functions referenced only from proc text can be pruned. Nested proc items inside a raw block need no extra semicolon.
- Linker rewriting and document queries walk raw interpolation expressions. Raw/proc tests live in `crates/lang-frontend/tests/raw_proc.rs`, `crates/ir/tests/raw_proc.rs`, `crates/bsc-analyzer/tests/raw_proc.rs`, and the document-query tests. The old raw validator/appearance tests were removed after their relevant guard cases moved into the raw/proc test files.
- LSP keyword completions include `raw` and `proc`, but the tree-sitter/TextMate grammars and semantic-token classifier do not yet highlight raw or proc blocks. Document queries still resolve interpolation occurrences, and formatting leaves raw block bodies untouched.

## CLI and help

The CLI is a mingling shell. Commands live in `crates/bsc/src/cmd_*.rs`; `main.rs` wires setups, hooks, and help. Command usage lives in `crates/bsc/usage/*.help`. Keep those files aligned with every command, option, and behavior they describe, and keep the `#[metadata(...)]` command descriptions aligned with them. Each help file states the command usage, options, and current behavior that a user needs to choose and run the command.

The built-in command words are `check`, `build`, and `skill`; `__compile` is the hidden direct-file command. A first argument ending in `.bsl` or `.bslir` dispatches to `__compile`. An unknown first word dispatches to a sibling `bsc-<word>` executable when present. Add new built-in command words to `crates/bsc/src/external.rs`.

Command results use stdout; diagnostics, errors, and runtime logs use stderr. Machine modes write JSON Lines to stdout, and the JSON schema and exit codes are part of the interface. Keep argument parsing in the picker, except for the include-option extraction in `args.rs` that works around repeated flag groups, and route command results through the shared report renderer. Source `check`, `build`, and `__compile` accept repeatable `--include`.

`bsc skill install` installs the public root `SKILL.md` to `.agents/skills/bsc/SKILL.md` under the user's home directory. `--project` targets `.agents/skills/bsc` in the current directory instead. `bsc skill uninstall` removes the same target and accepts `--project`. Do not run `bsc skill install --project` inside this repository; it would replace the repository-internal skill with the public one.

## Source and documentation

- Rust crates deny warnings, missing docs, `rust_2018_idioms`, and Clippy pedantic and nursery lints. Document public items and keep modules focused.
- Read the current files and commands before changing them. The tree is authoritative for paths, names, and behavior.
- Comments explain why the code is shaped this way and describe current behavior. Use the repository markers for escape hatches: `// SAFETY:`, `// UNWRAP:`, `// PANIC:`, and `// WORKAROUND:`.
- README files use the sections `## Introduction` and `## Boundaries`. Crate and area READMEs state what the component is, what it does, and what belongs elsewhere. The root README is a product overview with a centered hero, summary badges, feature highlights, and a dark rendered code preview; keep its claims and visuals current.
- Usage documents state each command and option directly and describe the current behavior that a user needs. README files and skills describe current content and the actions an agent should take.
- Documentation prose uses the paths and interfaces in this repository and states their current behavior.
- The root README's dark code preview is generated from `res/code-shelf/index.html` by `node res/code-shelf/render.mjs` (headless Chrome, Chromium, or Edge; `CHROME_PATH` overrides detection). Refresh the PNG when the page or its source example changes.
- The docs site lives under `res/web/docs/` (docsify with local scripts and a low-saturation theme). `res/web/docs/_sidebar.md` is generated from the pages; use the `docs-sidebar` skill to refresh it after adding, renaming, or removing pages. Serve the site with `./run.sh http-preview`.
- The web site also contains the examples gallery and viewer under `res/web/examples/` and the download page under `res/web/download/`. Every `examples/*.bsl` file starts with a `// ---` comment frontmatter block (`name`, `description`, `category`, `labels` as a JSON string array). Run `./run.sh setup-web-page` (the Pages workflow runs it before deploying) to regenerate the ignored `res/web/examples/generated/` and `res/web/download/generated/` data from `examples/` and `v*` git tags; the script fails if any example frontmatter is missing or malformed.
- Golden outputs are generated data. `run.ps1 golden-update` regenerates them; tests compare against the committed copies.
- Repository content is written in English with plain ASCII punctuation; reply to the user in the language they use.
- Compiler core crates stay independent of Node, editor APIs, and UI frameworks. Shared Rust dependency versions use `[workspace.dependencies]`; `dev/` and `vscode/` stay outside the root Cargo workspace.

## Language and runtime

New syntax and runtime behavior use general language primitives lowered by `lang-backend`. A dedicated primitive is justified when the same need appears in at least 8 of 10 scripts; otherwise compose existing primitives in scripts or libraries.

A requested behavior that needs a Minecraft command uses a general typed language primitive lowered by the backend. Scripts use typed primitives; raw and proc blocks are the low-level escape hatches.

Examples under `examples/` compile through the normal compiler and remain free of raw and proc blocks; the golden test enforces this. Use descriptive names without round numbers.

Runtime behavior that depends on Minecraft commands is verified on an unmodified Minecraft Java Edition server of the selected target version. Record the server version, pack digest, probe commands, and relevant log output. VS Code editor behavior is verified through the Extension Host runner used by `run.ps1 extension-check --host`.

## Dependencies and packaging

The `bsc` CLI leaf crate uses mingling for command parsing, metadata, and help. Keep mingling in that crate and use the existing shared CLI adapter.

The VS Code extension has no runtime package dependencies and uses pnpm with its own lockfile. Dependency changes are deliberate and use the workspace dependency table for shared Rust versions.

## Changelog and release

Load the `changelog-entry` skill when a change affects shipped behavior. Its hand-written source is `dev/changelog/details.md`; `dev/changelog/changelog.md` is generated from it. Run the editor through `run.ps1 changelog <command>` or `./run.sh changelog <command>`; drafts and backups live under the ignored `dev/changelog/.tmp/`.

Archive the newest `(Unreleased)` section with the changelog editor when preparing a release. The archived section and the generated summary are committed before the release tag.

The GitHub Actions workflow runs the check matrix on pushes and pull requests. The editor package job also runs the VS Code extension unit tests. The Pages workflow runs the `ci-agent` gate on pushes to `master` and deploys `res/web/` with the logo assets, README, and LICENSE to GitHub Pages from the `_site` artifact. A tag push also builds and publishes a GitHub release; the tag version, with an optional leading `v`, must match `Cargo.toml`, `vscode/package.json`, `zed/extension.toml`, and `zed/Cargo.toml`. The release body is the archived version section of `dev/changelog/changelog.md`, with its detail links made absolute on GitHub. The release publishes `backslash-<version>.vsix`, `backslash-zed-extension-<version>.zip`, `backslash-treesitter-<version>.zip`, `backslash-<version>.msi`, and the static musl packages `backslash-musl-<version>.deb`, `backslash-musl-<version>.rpm`, and `backslash-musl-<version>.pkg.tar.zst`. Branch pushes build and upload the same packages as workflow artifacts without creating a release. The Windows package uses WiX 5.0.2 from `dev/packaging/windows/backslash.wxs`; the Linux packages use nFPM 2.48.0 from `dev/packaging/linux/nfpm.yaml`.

## Maintaining the skills

This file is the repository-internal bsc skill. Update it when the repository structure, development workflow, verification, or other maintenance details change.

The repository-root `SKILL.md` is a separate public skill for external users. It must remain self-contained for users who do not have this repository and must not mention repository files, source layout, crates, compiler internals, repository build or test tasks, contribution or release workflows, or other internal details. It teaches an agent to write and compile backslash programs without reading source.

Keep the two skills separate. Never run `bsc skill install --project` in this repository: it would replace this internal skill with the public one. Test the public skill outside the repository or with a user-level install. The public skill is embedded in the `bsc` binary at build time, so rebuild `bsc` after editing it before installing or evaluating the updated skill. See `AGENTS.md` for the full maintenance and validation rules.
