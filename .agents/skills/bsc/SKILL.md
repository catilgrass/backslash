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
| `crates/lang-frontend/stdlib/` | Embedded standard `std.*` sources, including generated `minecraft_*.bsl` vanilla registry constant tables discovered by `build.rs` |
| `crates/ir` | Control-flow IR, the optional IR optimizer, and `.bslir` encoding and decoding |
| `crates/mc-profile` | Static Minecraft version profiles: accepted versions, pack manifests, layouts, function/text/NBT facts, command roots, hook providers, budgets, and verification status |
| `crates/bsc-config` | Shared strict loader for the optional `backslash.json` build configuration |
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
| `tests/probes/` | Multi-target runtime-value carrier probe source and runner (`run_probe.py --all` uses the cached jars) |
| `dev/` | Repository task workspace and task shims behind `run.ps1` and `run.sh` |
| `dev/vanilla/` | EULA-gated vanilla Minecraft registry extractor (`gen_consts.py`, `config.json`) that generates `stdlib/minecraft_*.bsl` and the compiler's `src/vanilla_blocks.rs` validation table |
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
| `golden-check` | Compare fixed inputs against committed goldens and check determinism |
| `golden-update` | Regenerate the committed golden directories |
| `extension-check` | Run VS Code tests: `--unit` for pnpm unit tests, `--host` for the Extension Host |
| `export` | Build the ignored `build/` hand-off tree: release binaries, VSIX, Zed extension, README, and LICENSE |
| `changelog` | Run the changelog editor |
| `ci-agent` | Read-only gate: `fmt-check`, `check`, `test`, `golden-check`, and `extension-check --unit` |
| `vanilla-consts` | Deploy/check root `eula.txt`, then generate `stdlib/minecraft_*.bsl` for every selectable backend (including previews) and the 1.20.1 block-validation table |

`run.ps1 ci-agent` is the final gate. Each task writes its report to `.cache/backslash/reports/<run-id>/report.txt`; task scratch data lives under `.cache/backslash/tmp/<run-id>/`.

Before hand-off, run the final gate on the finished tree and report the exact commands, exit codes, report paths, and anything not run. Clean only task run directories you created.

`run.ps1 golden-update` regenerates files under `crates/bsc-analyzer/tests/golden/`.

`run.ps1 extension-check --host` builds debug `bsc` and `bsc-lsp` and runs the VS Code Extension Host tests through `VSCODE_EXECUTABLE` or a standard VS Code installation.

`run.ps1 export` builds release `bsc` and `bsc-lsp` into `build/bin/`, packages the VS Code extension into `build/vscode/backslash.vsix`, copies the Zed extension into `build/zed/`, and copies `README.md` and `LICENSE` into `build/`.

`vanilla-consts` requires a manually signed root `eula.txt` (ignored by Git). On first run it deploys `eula=false` and stops; after the developer sets `eula=true` it uses Python `dev/vanilla/gen_consts.py` with `dev/vanilla/config.json` (endpoints, backend versions with minimum Java majors, and registry-to-module mapping) to download the official server jars from the Mojang manifest, run the built-in `--reports` data generator, write numeric registry protocol-ID modules into `crates/lang-frontend/stdlib/minecraft_*.bsl`, and write the generated 1.20.1 block-name validation table into `crates/lang-frontend/src/vanilla_blocks.rs`. Game files and reports stay under `.cache/backslash/vanilla/`; `--java <path>` selects a Java 21 runtime for the 1.20.5+ previews. `crates/lang-frontend/build.rs` discovers every `stdlib/*.bsl` file, so generated modules are embedded automatically. Generator unit tests run with `python -m unittest discover -s dev/vanilla`.

## Compiler flow

1. `mc-profile` supplies the static target record for the selected backend.
2. `lang-frontend` applies target-conditional preprocessing for the exact selected backend version, resolves and links source modules (including embedded standard sources unless `--no-std` is set), then analyzes the linked program with per-declaration standard-library imports and the selected std policy using profile-owned command, hook, vocabulary, and validation facts. Private intrinsics remain available only while analyzing `std` definitions, including std templates expanded at a caller site.
3. `ir` lowers analyzed functions into basic blocks and terms with explicit operations and effects. Source compilation inlines template specializations unconditionally, splits namespace programs, instantiates standard runtime functions per non-std caller namespace, prunes unreachable module runtime functions, and validates the resulting bundle before optional optimization; generated specializations never reach `.bslir` or pack output, even when `--optimize` is off.
4. `lang-backend` emits commands, functions, predicates, tags, and runtime resources for the selected profile.
5. `bsc-analyzer` runs the stages, exposes module-aware source compilation (`compile_source_modules*`) alongside the legacy independent-program `compile_files*` entry points, compiles `.bslir` through the same bundle validation and backend path, packages artifacts, and serves document queries to the CLI and `bsc-lsp`.

The workspace version lives in `[workspace.package] version` of `Cargo.toml`. The VS Code extension version lives in `vscode/package.json`.

## Backend profiles

- `crates/mc-profile` is a leaf crate shared by the frontend, backend, analyzer, CLI, and language server. Version facts live in its profile records rather than in scattered conditionals or unioned compatibility tables. IR instructions stay target-neutral; `.bslir` v3 records the exact target that selected target-dependent source and the effective compile limits as document metadata.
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
  3. Keep `bsc` output deterministic and update goldens for intentional target-sensitive or standard-source changes. Source-module templates can add internal helper functions compared with the legacy independent-program path; byte-for-byte legacy/source output equality is not a requirement.
  4. Probe runtime behavior on an unmodified vanilla server matching the target. Record server version, pack digest, commands, and logs in `bsc-docs`.
  5. Keep a profile at `Preview` until verification covers its advertised feature set, then record the probe evidence and promote it.
- Adding or changing version strings in `mc-profile` automatically changes the known target-conditional symbols; there is no second condition table to update. Keep the public skill examples and tests aligned when those symbols become user-visible.
- Current protocol limits:
  - `.bslir` v3 requires one top-level `target="<exact version>"` line and one `limits max_recursion_depth=<n> max_concurrent_tasks=<n> max_matrix_expansion=<n>` line before program blocks. Version 2 requires the target line and has no limits line; version 1 is targetless. Compiling v2 or v3 IR for another selected target, including another version in the same profile, is a `BSL2001` diagnostic with phase `ir` and no pack; the diagnostic points at the target field. IR input still skips the frontend's capability checks: exact target equality proves provenance, not that hand-edited IR uses supported capabilities. `ir::bslir::decode` returns a `Document`; `Document::into_programs_for_target` enforces the check, `Document::limits` exposes v3 metadata, and `Document::encode` preserves the decoded format version (v1/v2 are never silently upgraded to v3). The free `bslir::encode` always writes v3 with default limits; `bslir::encode_with_limits` writes explicit limits. The analyzer rejects a profile/target pair where the target does not belong to the profile before analysis; the CLI still selects the target explicitly via `--backend` or config and does not infer it from IR.
  - A targeted `.bslir` bundle may contain either legacy independent programs, each with its own `main`, or one module bundle whose first/root program owns the only `main` and all hooks while remaining namespace programs omit `main`. `ir::validate_bundle` enforces that shape and checks every call target; source bundles use the module-bundle shape. Function records and calls may carry optional `public_name`; call expressions extend to four arguments for a target namespace and public name, while old two-argument call expressions remain readable.
  - Function files in macro-enabled profiles (1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, and 1.21.1) treat a line starting with `$` as a macro line and a trailing backslash as a line continuation. The frontend rejects raw commands and `mc_*` command text that would produce either form under those profiles; 1.20.1 behavior is unchanged. `.bslir` input bypasses this frontend check, so hand-edited IR remains trusted input.
  - Block validation is policy-driven but incomplete: 1.20.1 checks block IDs against the generated vanilla block-name table in `crates/lang-frontend/src/vanilla_blocks.rs`, while previews accept syntactically valid IDs. Generic block-state syntax is checked inconsistently across call paths, and no profile checks whether a state property belongs to the block. Do not describe compile-time block-state validation as complete.
  - `bsc-lsp` reads the optional `backend`, `source`, and `includes` from the applicable workspace-folder `backslash.json`, or from its process directory when no workspace folder applies. Missing configuration uses 1.20.1. Unreadable, malformed, or unsupported configuration logs to stderr, sends a `window/showMessage` warning, and falls back appropriately. Configuration is read per request. The server resolves the configured source (or `src/main.bsl`/`src/lib.bsl`) and includes relative to that directory, overlays open document text, and analyzes each open document as the root or an included module of that graph. Open diagnostics are republished for related open documents on open, change, and close, and for all open documents on `workspace/didChangeWatchedFiles`; the VS Code extension watches `backslash.json` and `.bsl` files. Module-graph document queries resolve cross-module imports and qualified references, cross-file definitions/references/rename, imported names in completion, signature help, and source-backed standard-library hover/completion/signature data. Formatting preserves every conditional branch. Single-source document entry points accept `DocumentTarget`; module-graph entry points take `DocumentGraph` plus `DocumentTarget`. Compiler-owned standard APIs without source declarations keep documented fallbacks.
  - `tests/mc1201` validates 1.20.1 server feedback wording. A new target needs a feedback-aware runner or a separate probe runner. `tests/probes/run_probe.py` runs the runtime-value carrier probe on every selectable target.

## Target-conditional compilation

- Source files may use line-based `#if`, `#elif`, `#else`, and `#endif` directives. `lang-frontend::conditional` replaces directive lines and inactive branch lines with spaces before lexing, preserving byte offsets and line endings. Inactive branch code is not lexed or parsed; directive syntax and condition names are still validated when their enclosing branch is inactive.
- Conditions support `BACKEND_<version>` for every registered version, `true`, `false`, `!`, `&&`, `||`, and parentheses. Only the exact selected version is true. Unknown conditions use `BSL3005`, directive syntax errors use `BSL2001`, and both use diagnostic phase `conditional`; conditional compilation adds no diagnostic codes.
- The CLI and build config pass the exact selected version through `CompileOptions.target_version`. A library compile that omits `target_version` uses the selected profile's canonical version. Source conditionals are resolved before IR emission; emitted v3 `.bslir` records that exact target and IR input validates it.
- Read-only document queries take a `DocumentTarget` (profile plus exact version) and preprocess target-conditional source for it; default-target single-source entry points use 1.20.1. Module-graph entry points take a `DocumentGraph` (root plus includes) and analyze each document in that graph. `bsc-lsp` derives the target and graph from the workspace configuration. `format_indentation` deliberately formats the full original source and preserves all conditional branches.
- Editor highlighting uses the `conditional_keyword` token in `tree-sitter`, the Zed query in `zed/languages/backslash/highlights.scm`, and the VS Code TextMate grammar. After changing the grammar, regenerate with `npx --yes tree-sitter-cli@0.25.10 generate` in `tree-sitter/`, remove the generated `parser.exp`, `parser.lib`, and `parser.obj` artifacts, and validate with `tree-sitter parse` and `tree-sitter query`. Commit the grammar changes, then point `[grammars.backslash].rev` in `zed/extension.toml` at a commit that contains them.
- Frontend tests cover exact-version branches, boolean expressions, nesting, structural errors, unknown conditions, span preservation, directives inside statements and NBT entries, and byte-length preservation. Analyzer tests cover compiler options (including invalid profile/target pairs), target-bound `.bslir` acceptance and mismatch, legacy v1 input, document queries for default and explicit targets, module-graph diagnostics/hover/definition/completion/signature/rename, source-derived standard-library documents, and editor behavior; CLI tests cover backend flag and config selection, emitted target headers, and mismatch diagnostics. `bsc-lsp` tests cover workspace-config target selection, invalid-backend fallback, watched-file refreshes, multiple workspace folders, module-context diagnostics, cross-file navigation and rename, and dependent-document refreshes.

## Modules

- Design 185 module infrastructure is implemented: cross-namespace source modules, embedded standard sources with auto-loading, private std intrinsics, link-time module pruning, and cross-namespace runtime calls. The first phase-4 migration batch also moves the template-expressible `std.exe` command wrappers into embedded source modules. Complete migration of the public standard API remains later work.
- `lang-frontend::modules::{resolve_modules, resolve_modules_with_std}` preprocesses each source for the exact target, parses with `parse_module`, assigns `<namespace>.<file stem>` identities (the file must end in `.bsl` and have a valid lowercase stem), enforces exactly one root with one `main`, and validates exports and imports. `resolve_modules` keeps embedded standard modules enabled; `resolve_modules_with_std(..., embedded_std)` is the source-compile entry that also implements `--no-std`. Referenced embedded `std.<file>` sources from `crates/lang-frontend/stdlib/*.bsl` are loaded recursively after exact-target preprocessing. User modules are always explicit; unqualified names are never pre-imported. Import cycles are allowed; unknown modules, duplicate imports, ambiguous imported names, and imported/local conflicts are errors.
- Embedded standard sources currently provide `std.time` (`TICK`/`SECOND`), `std.exe` (`translate`, `fill_relative`, `play_sound`, `set_location_score`, `set_entity_score`, `set_global_score`), target-conditioned `std.compat1201`/`std.compat_preview` dependencies, and generated `std.minecraft_*` registry constant modules when present. Generated modules export each resource location as a string constant `<PREFIX><NAME>` and its numeric registry protocol ID as `<PREFIX><NAME>_ID`, with the module category as the prefix (`ITEMS_`, `BLOCKS_`, and so on); entries absent from a target version are omitted through `#if BACKEND_<version>` conditionals, and per-entry comments annotate version and block-state intervals. `crates/lang-frontend/build.rs` scans `stdlib/*.bsl`; do not add a static Rust list for generated modules. `tellraw`, `actionbar`, `wait`, anchor construction, runtime queries, and `mc_*` command wrappers remain compiler-owned for now. The root source cannot use `std`; while embedded modules are enabled, user-included `namespace std` modules are rejected, while `--no-std` permits explicit namespace std replacement modules. Standard modules cannot declare `pub`, `main`, or hooks. `use std.<file>` and fully qualified `std.<file>.*` references trigger auto-loading.
- Private intrinsics are gated by the analyzer's `definition_namespace`, set for each source function and saved/restored per template specialization, so std templates can use intrinsics while generated code remains in the caller namespace. The one-segment intrinsic names are `__bs_intrinsic_translate`, `__bs_intrinsic_fill_relative`, `__bs_intrinsic_play_sound`, `__bs_intrinsic_set_location_score`, `__bs_intrinsic_set_entity_score`, and `__bs_intrinsic_set_global_score`; they route to the same statement checks as the remaining builtin implementations. In prevalidated linked source mode the migrated builtin names are skipped in builtin lookup so exported source templates win; legacy independent-program analysis still uses the builtins. Source wrappers preserve literal-only sound, block, and score-key arguments through template binding metadata, and validation diagnostics map to the caller argument span. `allow_builtin_std` gates the remaining builtin standard APIs, including `tellraw`/`actionbar`, std constants, `wait`, and anchor special forms; language runtime queries and `mc_*` command wrappers remain language-level. Under `--no-std`, these special forms remain unavailable even when replacement modules are supplied. Do not expose intrinsic names or signatures in the public skill.
- `lang_frontend::link::link_modules_with_std` links all module namespaces into one canonical `Program`. Root-source declarations keep their source names; non-root module declarations canonicalize as `__bs_m_<namespace>.<stem>.<name>`, with `public_name` preserving module public output names. It resolves imports and `ns.file.name` references across namespaces, rejects unimported or unexported names, checks local shadowing and same-namespace public duplicates, qualifies standard constants, and returns `DeclarationImports`, a source map, and display names. Migrated standard wrappers resolve as source exports; `is_imported_std_builtin` keeps only the remaining unqualified `std.exe`/`std.time` builtins (`tellraw`, `actionbar`, `wait`). Global recursion checks cover hooks and cross-namespace calls. `DeclarationImports` carries standard-library imports per linked function, template, and root hook; `analyze_with_import_plan` and `analyze_with_profile_and_import_plan` still run semantic analysis with those declaration-scoped sets. Linked programs use `analyze_linked`, `analyze_linked_with_profile`, or `analyze_linked_with_std`, with local declaration validation active; `function_name_diagnostic` and `constant_name_diagnostic` are the shared source-name validators.
- Fully qualified selector positions parse as `SelectorValue::Qualified(Path)` for execute clauses and `entity_count`; the linker rewrites valid references to canonical selector bindings. `crates/lang-frontend/tests/stdlib_modules.rs`, `linking.rs`, `modules.rs`, and `import_plans.rs` cover resolving, linking, std auto-load, target-conditioned standard sources, and cross-namespace calls.
- `bsc-analyzer::compile_source_modules*` links, analyzes with `analyze_linked_with_std`, maps diagnostics through the source map, inlines templates, then calls `ir::split_namespaces`, `ir::instantiate_std_functions`, `ir::prune_module_functions`, and `ir::validate_bundle` before optional optimization. Standard runtime functions are instantiated per non-std namespace as private generated `__bs_std_<namespace>_<name>` functions; same-namespace calls share an instance, functions with no callers are never cloned, and the std program is removed. Calls from hooks are included in instancing, and call/execute-block targets plus score and predicate resources are remapped. Pruning roots are root-file functions (names not starting with `__bs`), `pub` functions, and hook call targets; export alone is not a root and proc content is not analyzed. For multi-namespace bundles, `-O` uses `ir::optimize_bundle` (function-body optimization without cross-program function pruning); legacy independent programs and single-namespace programs retain full per-program optimization. Tests live in `crates/bsc-analyzer/tests/stdlib_infrastructure.rs` and `crates/ir/tests/link.rs`.
- Source CLI compilation (`check`, `build`, and `__compile`) uses `compile_source_modules*` and accepts the global `--no-std`; `.bslir` input rejects both `--include` and `--no-std`. `bsc check --include` accepts repeatable `-i/--include`. `crates/bsc/src/args.rs` extracts include options before picker parsing (`take_include_options`) because arg-picker's Vec grammar does not merge repeated flag groups; keep that path when extending include handling. Include values continue until the next flag-like token, so the positional source should come first as the usage documents. `crates/bsc/tests/cli.rs` covers repeated check includes, module diagnostics paths, module packs, cross-namespace builds, `--no-std` check/build/direct runs, and invalid `.bslir` source options.
- `ir::bslir` serializes the resulting module bundle, including optional function public names and cross-namespace call targets. Existing v1, v2, and v3 inputs remain readable, and legacy multi-program documents with shared function names still decode. The legacy independent-program `compile_files*`/`compile()` analyzer paths remain.
- Source-mode verification compiles every repository example in both unoptimized and optimized modes and checks determinism and pack structure (`crates/bsc-analyzer/tests/optimize.rs`). `crates/bsc-analyzer/tests/golden.rs` compares a fixture of the migrated standard wrappers against the committed source-directory golden under `crates/bsc-analyzer/tests/golden/stdlib/`. `golden-check` and `golden-update` cover both `examples/hello.bsl` and `crates/bsc-analyzer/tests/fixtures/stdlib_source.bsl`; the golden task reports the combined file count.
- Remaining Design 185 work: migrate APIs that depend on compiler-owned runtime text channels (`tellraw`, `actionbar`), special forms (`wait`, anchor construction), runtime queries, and `mc_*` command wrappers where applicable, and add new-version wrappers. The current embedded source set has no public standard runtime function; the standard runtime-instance mechanism is exercised by replacement std modules and IR-level tests. Source-backed wrappers expand as templates, so valid source programs can produce more internal block helpers and temporaries than the legacy builtin path; byte-for-byte legacy/source output equality is not a requirement. NbtPath/Position template and raw interpolation, and raw/proc grammar highlighting remain pending.

## Templates

- Functions whose signatures contain `Selector`, `Text`, or `const Int` parameters are templates. `ParamType` lives in `lang-frontend::ast`; ordinary functions have only `Int` parameters. Templates may mix compile-time parameters with runtime `Int` parameters, return `Int` or `Void`, and cannot be `pub`. `main` is never a template.
- The frontend evaluates compile-time call arguments in the caller's scope, then creates a private specialization `AnalyzedFunction` with a generated name using `TEMPLATE_FUNCTION_PREFIX` (`__bs_tpl_`). The specialization has only the runtime `Int` parameters; compile-time parameters are bound as local integer, selector, or text values while its body is analyzed. Each source call site gets its own specialization, so generated functions have one call reference and are eligible for inlining.
- Template body analysis happens at specialization time. Declaration-time checks cover syntax, `pub`, invalid `main`, `await` anywhere in a template body, and cycles in the template-to-template call graph; templates that fail these checks are marked invalid and calls to them are not expanded. Other body semantics are checked per specialization, so unused template bodies are not fully analyzed. Ordinary pure-function and procedure rules still apply.
- The analyzer tracks `definition_namespace` for each source function and saves and restores it while expanding a template. This keeps private intrinsics available to std templates while the generated specialization remains in the caller namespace; ordinary user templates cannot call intrinsics.
- Each specialization also records a `TemplateBinding` for every parameter with the immediate call-site argument span and whether a direct `Text` argument was a string literal. Standard-library wrappers use that metadata to preserve literal-only sound, block, and score-key arguments and to report validation at the caller; literalness does not propagate through nested template parameters. The metadata is saved and restored per specialization.
- `ir::inline_template_specializations` runs unconditionally from the source compile driver after IR lowering and before validation or optional optimization. It uses the normal IR inliner for generated functions and permits raw- and proc-containing targets; normal optimization still keeps those barriers. A source compile must not leave any `__bs_tpl_` function in IR or pack output.
- Template calls use the same argument syntax as other calls. Compile-time arguments support selector literals, selector constants, `select`, compile-time text values, and compile-time integer expressions; runtime locals and query results are rejected. Template calls returning `Int` are runtime expressions and cannot fill compile-time positions.
- Current scope: template parameter types are runtime `Int`, `Selector`, `Text`, and `const Int`; compile-time return values and `NbtPath`/`Position` parameter types are still pending. Exported templates can be imported or referenced by qualified name in linked modules; public templates remain rejected. Tests live in `crates/lang-frontend/tests/templates.rs` and `crates/bsc-analyzer/tests/templates.rs`.
- Document and signature-help queries display compile-time parameter types and accept a `DocumentTarget`; default entry points use 1.20.1.

## Raw and proc

- `raw { ... };` and `proc { ... };` are reserved statement keywords and need no import. A raw block contains command items terminated by `;` and nested `proc` items; both raw blocks and standalone proc statements end with `};`. Command scanning respects quotes and bracket nesting, accepts and strips an optional leading `/`, normalizes line breaks to spaces, and runs the existing raw safety checks. Raw escapes are `\{{` for literal `{{` and `\\` for a literal backslash. The old `raw(...)` and `std.exe.raw` call form is removed and parses as a syntax error.
- Raw interpolation `{{ expression }}` evaluates compile-time Selector, Text, and Int values from constants, compile-time text bindings, and template compile-time parameters. Text is rendered with the selected profile's text-component encoding; runtime locals, runtime bindings, `self`, and NBT values are rejected. The NbtPath and Position parameter types and their interpolation remain pending from the template phase.
- `proc { ... };` injects decoded literal text using `\}` and `\\` escapes and skips BSL lexing, target checks, and interpolation. Interior source line breaks, indentation, and spaces are preserved. It lowers to IR `Operation::Proc`, is serialized as `proc text=...` in BSLIR v3, emits literal function lines, and is treated as a raw-like optimization barrier by both optimizers. It deliberately does not set `has_opaque_function_calls`, and link-time module pruning does not analyze proc content, so functions referenced only from proc text can be pruned. Nested proc items inside a raw block need no extra semicolon.
- Linker rewriting and document queries walk raw interpolation expressions. Raw/proc tests live in `crates/lang-frontend/tests/raw_proc.rs`, `crates/ir/tests/raw_proc.rs`, `crates/bsc-analyzer/tests/raw_proc.rs`, and the document-query tests. The old raw validator/appearance tests were removed after their relevant guard cases moved into the raw/proc test files.
- LSP keyword completions include `raw` and `proc`, but the tree-sitter/TextMate grammars and semantic-token classifier do not yet highlight raw or proc blocks. Document queries still resolve interpolation occurrences, and formatting leaves raw block bodies untouched.

## CLI and help

The CLI is a mingling shell. Commands live in `crates/bsc/src/cmd_*.rs`; `main.rs` wires setups, hooks, and help. Command usage lives in `crates/bsc/usage/*.help`. Keep those files aligned with every command, option, and behavior they describe, and keep the `#[metadata(...)]` command descriptions aligned with them. Each help file states the command usage, options, and current behavior that a user needs to choose and run the command.

The built-in command words are `check`, `build`, and `skill`; `__compile` is the hidden direct-file command. A first argument ending in `.bsl` or `.bslir` dispatches to `__compile`. An unknown first word dispatches to a sibling `bsc-<word>` executable when present. Add new built-in command words to `crates/bsc/src/external.rs`.

Command results use stdout; diagnostics, errors, and runtime logs use stderr. Machine modes write JSON Lines to stdout, and the JSON schema and exit codes are part of the interface. Keep argument parsing in the picker, except for the include-option extraction in `args.rs` that works around repeated flag groups, and route command results through the shared report renderer. Source `check`, `build`, and `__compile` accept repeatable `--include` and the global `--no-std`; `.bslir` input rejects both, and `backslash.json` has no `noStd` field.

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
