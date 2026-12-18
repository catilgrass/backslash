<p align="center">
  <img src="res/logo.png" alt="bsc logo" width="100%">
</p>

> Status: implementation active. The first compiler CLI slice (v0.1) builds and checks real Minecraft Java Edition 1.20.1 data packs. The M1.5 thin VS Code extension source and candidate VSIX exist; real Extension Host acceptance has not been run.

## Introduction

`bsc` is the compiler and toolchain for **backslash**, a small staged language that compiles to vanilla Minecraft Java Edition 1.20.1 data packs. Compile-time values and checks are resolved by the compiler; runtime behavior lowers to ordinary commands, generated functions, and a generated runtime layer. Minecraft selectors, NBT paths, and commands remain explicit rather than being hidden behind a general-purpose object model.

The design baseline, language decisions, Minecraft 1.20.1 lowering rules, VS Code extension plan, workflow, and verification gates live in the separate `bsc-docs` repository. The first implementation target is the compiler CLI vertical slice. A thin VS Code extension follows as M1.5. The GPUI desktop editor is deferred.

The active workspace contains `crates/lang-frontend`, `crates/ir`, `crates/lang-backend`, `crates/bsc-analyzer`, and the `crates/bsc` CLI. The supported source form is `namespace`, `use std.time` / `use std.exe` or fully qualified names, compile-time integer `const NAME = expr;` bindings, `fn main()` plus typed pure `Int` functions and `Void` helper procedures with `Int` parameters (and `pub` controlling their exported path), runtime integer `let`/assignment lowered to scoreboard slots, synchronous `if`/`else` with integer comparisons, bounded synchronous `while` loops, `execute as`/`positioned` blocks lowered to generated functions, restricted `select` selector refinement, literal `tellraw`, raw commands, compile-time integer expressions and linear `await wait(n)` in `main`. `cargo build` builds `target/debug/bsc.exe`; `bsc file.bsl` compiles directly to `dist/<namespace>/` (or `-o/--output <dir>`), `bsc build [source]` discovers `backslash.json` or `src/main.bsl`/`src/lib.bsl`, and `-i/--include <file>` merges additional namespaces into one pack. `--level` installs a build into a saved world. `--message-format` accepts `human` (the default) or `json`; stdin is selected with `-` and the required logical path `--stdin-filename`. Human diagnostics use annotate-snippets; `--backend <version>` defaults to and currently only accepts `1.20.1`; stderr logging defaults to info with `--no-log` / `-v` / `--verbose` controls.

Repository tasks are reached through `run.ps1`, `run.sh`, `run.cmd`, or `cargo dev <task>`. The independent `dev/` workspace implements `fmt`, `fmt-check`, `check`, `test`, `compile`, `golden-check`, `golden-update`, `extension-check`, `export`, and the read-only `ci-agent`. The M1.5 VS Code extension lives in `vscode/` and uses pnpm 10.34.10 with `pnpm-lock.yaml`; `extension-check --unit` runs its pure pnpm tests, while `--host` remains `UNVERIFIED_ENV` without a real Extension Host installation. `run export` rebuilds the ignored `build/` hand-off tree with `build/bin/bsc(.exe)`, `build/vscode/backslash.vsix`, `build/README.md`, and `build/LICENSE`; it is an explicit distribution task and is not part of `ci-agent`. Task reports are written under the ignored `.cache/backslash/reports/<run-id>/` directory.

## Boundary

`bsc` does not aim to be a general-purpose programming language, an interpreter, a cross-version compatibility layer, or a hidden abstraction over Minecraft commands. It does not include a GUI editor in the current plan. Unsupported or unprovable constructs must fail with diagnostics rather than silently degrade.

The `bsc-docs` repository is authoritative for language semantics, command lowering, client protocols, and acceptance criteria. The `ref-impl` directory is a read-only reference skeleton for package names, layout, toolchain, and crate conventions. `ref-impl` itself is never modified. Agents working in this repository must read [AGENTS.md](AGENTS.md) before making changes.
