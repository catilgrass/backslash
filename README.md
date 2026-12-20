<p align="center">
  <img src="res/logo.png" alt="bsc logo" width="100%">
</p>

## Introduction

`bsc` is the compiler and toolchain for **backslash**, a language that compiles to vanilla Minecraft Java Edition 1.20.1 data packs. The compiler resolves compile-time values, runs compile-time checks, lowers runtime behavior to ordinary commands and generated functions, and emits the data-pack resources a program needs.

Backslash source covers namespaces and imports; compile-time integer, selector, and NBT constants; NBT literals and SNBT; typed pure `Int` functions and `Void` procedures; runtime `Int` locals and assignment; `if`/`else`, bounded `while`, `await wait`, and `execute` blocks; runtime anchors; tick, statistic, and event hooks; selectors with predicates; text; and vanilla command wrappers. Runtime operations include entity, block, position, score, and NBT queries, block NBT matching, and block target searches through `target_block`.

The Rust workspace contains `lang-frontend`, `ir`, `lang-backend`, `bsc-analyzer`, the `bsc` CLI, the `bsc-lsp` stdio language server, the VS Code and Zed extensions, the tree-sitter grammar, and reference programs under `examples/`. The CLI checks and builds `.bsl` and `.bslir` input, writes data packs or textual IR, installs packs into saves, and installs or removes the bsc skill. The language server supplies diagnostics and editor language features, and the editor extensions connect their editors to it.

Repository tasks run through `run.ps1`, `run.sh`, `run.cmd`, or `cargo dev <task>`. They include formatting, linting, tests, golden comparisons, extension tests, export, the changelog editor, and the read-only `ci-agent` gate. Release notes live in [dev/changelog/changelog.md](dev/changelog/changelog.md).

## Boundaries

The compiler targets vanilla Minecraft Java Edition 1.20.1 data packs. Generated behavior uses ordinary data-pack resources and Minecraft commands; the repository ships no Minecraft server, plugin, mod, or custom runtime.

Language syntax and semantics belong to `lang-frontend`, target-independent control flow to `ir`, Minecraft 1.20.1 lowering to `lang-backend`, compilation and document queries to `bsc-analyzer`, file and terminal I/O to `bsc`, and protocol and UI integration to `bsc-lsp` and the editor extensions. The compiler core stays independent of Node and editor APIs.
