---
name: bsc
description: Use when working in the bsc repository. Covers the repository map, compiler flow, build and test tasks, verification, code and documentation conventions, changelog, and release workflow.
---

# bsc

`bsc` compiles the backslash language into vanilla Minecraft Java Edition 1.20.1 data packs. Source passes through the language frontend, control-flow IR, and the Minecraft 1.20.1 backend. The CLI, language server, and editor extensions use the analyzed program and generated data-pack artifacts. All design and generated behavior stay within the pure vanilla Java Edition 1.20.1 data-pack platform.

This file is the repository-internal bsc skill. The public user-facing skill installed by `bsc skill install` is the repository-root `SKILL.md`.

## Repository

| Path | Content |
| --- | --- |
| `crates/lang-frontend` | Spans, lexer, parser, AST, semantic analysis, compile-time values, diagnostics, selectors, NBT, hooks, and the analyzed program |
| `crates/ir` | Control-flow IR, the optional IR optimizer, and `.bslir` encoding and decoding |
| `crates/lang-backend` | Minecraft Java Edition 1.20.1 emission, commands, functions, predicates, tags, runtime resources, hook providers, marker carriers, and the target-level optimizer |
| `crates/bsc-analyzer` | Compile sessions, diagnostics, in-memory pack artifacts, and read-only document queries |
| `crates/bsc` | CLI commands, usage documents, pack publication, world installation, and `bsc skill` |
| `crates/bsc-lsp` | Stdio Language Server Protocol adapter over `bsc-analyzer` |
| `vscode/` | VS Code extension: check and build commands, generated-pack opening, and the `bsc-lsp` client |
| `zed/` | Zed extension: Backslash language registration and `bsc-lsp` launch |
| `tree-sitter/` | Backslash grammar used by editor syntax highlighting |
| `res/` | Branding images and the root README's code-shelf source, render script, and PNG |
| `examples/` | Compiling reference programs |
| `tests/mc1201/` | Minecraft 1.20.1 probe input and runner |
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

1. `lang-frontend` turns source files into an analyzed program and diagnostics.
2. `ir` lowers analyzed functions into basic blocks and terms with explicit operations and effects.
3. `lang-backend` emits commands, functions, predicates, tags, and runtime resources for Minecraft Java Edition 1.20.1.
4. `bsc-analyzer` runs the stages, packages artifacts, and serves document queries to the CLI and `bsc-lsp`.

The workspace version lives in `[workspace.package] version` of `Cargo.toml`. The VS Code extension version lives in `vscode/package.json`.

## CLI and help

The CLI is a mingling shell. Commands live in `crates/bsc/src/cmd_*.rs`; `main.rs` wires setups, hooks, and help. Command usage lives in `crates/bsc/usage/*.help`. Keep those files aligned with every command, option, and behavior they describe, and keep the `#[metadata(...)]` command descriptions aligned with them. Each help file states the command usage, options, and current behavior that a user needs to choose and run the command.

The built-in command words are `check`, `build`, and `skill`; `__compile` is the hidden direct-file command. A first argument ending in `.bsl` or `.bslir` dispatches to `__compile`. An unknown first word dispatches to a sibling `bsc-<word>` executable when present. Add new built-in command words to `crates/bsc/src/external.rs`.

Command results use stdout; diagnostics, errors, and runtime logs use stderr. Machine modes write JSON Lines to stdout, and the JSON schema and exit codes are part of the interface. Keep argument parsing in the picker and route command results through the shared report renderer.

`bsc skill install` installs the public root `SKILL.md` to `.agents/skills/bsc/SKILL.md` under the user's home directory. `--project` targets `.agents/skills/bsc` in the current directory instead. `bsc skill uninstall` removes the same target and accepts `--project`. Do not run `bsc skill install --project` inside this repository; it would replace the repository-internal skill with the public one.

## Source and documentation

- Rust crates deny warnings, missing docs, `rust_2018_idioms`, and Clippy pedantic and nursery lints. Document public items and keep modules focused.
- Read the current files and commands before changing them. The tree is authoritative for paths, names, and behavior.
- Comments explain why the code is shaped this way and describe current behavior. Use the repository markers for escape hatches: `// SAFETY:`, `// UNWRAP:`, `// PANIC:`, and `// WORKAROUND:`.
- README files use the sections `## Introduction` and `## Boundaries`. Crate and area READMEs state what the component is, what it does, and what belongs elsewhere. The root README is a product overview with a centered hero, summary badges, feature highlights, and a dark rendered code preview; keep its claims and visuals current.
- Usage documents state each command and option directly and describe the current behavior that a user needs. README files and skills describe current content and the actions an agent should take.
- Documentation prose uses the paths and interfaces in this repository and states their current behavior.
- The root README's dark code preview is generated from `res/code-shelf/index.html` by `node res/code-shelf/render.mjs` (headless Chrome, Chromium, or Edge; `CHROME_PATH` overrides detection). Refresh the PNG when the page or its source example changes.
- Golden outputs are generated data. `run.ps1 golden-update` regenerates them; tests compare against the committed copies.
- Repository content is written in English with plain ASCII punctuation; reply to the user in the language they use.
- Compiler core crates stay independent of Node, editor APIs, and UI frameworks. Shared Rust dependency versions use `[workspace.dependencies]`; `dev/` and `vscode/` stay outside the root Cargo workspace.

## Language and runtime

New syntax and runtime behavior use general language primitives lowered by `lang-backend`. A dedicated primitive is justified when the same need appears in at least 8 of 10 scripts; otherwise compose existing primitives in scripts or libraries.

A requested behavior that needs a Minecraft command uses a general typed language primitive lowered by the backend. Scripts use typed primitives; the legacy `raw(...)` builtin remains available in compiler tests that exercise that surface.

Examples under `examples/` compile through the normal compiler and remain raw-free. Use descriptive names without round numbers.

Runtime behavior that depends on Minecraft commands is verified on an unmodified Minecraft Java Edition 1.20.1 server. Record the server version, pack digest, probe commands, and relevant log output. VS Code editor behavior is verified through the Extension Host runner used by `run.ps1 extension-check --host`.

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
