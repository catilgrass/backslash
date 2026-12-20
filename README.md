<p align="center">
  <img src="res/legacy/logo.png" alt="bsc logo" width="80%">
</p>

<h3 align="center">From backslash to vanilla Minecraft data packs.</h3>

<p align="center">
  <img alt="Rust 1.100.1" src="https://img.shields.io/badge/Rust-1.100.1-2F6F3E?style=for-the-badge&amp;logo=rust&amp;logoColor=white">
  <img alt="Minecraft Java 1.20.1" src="https://img.shields.io/badge/Minecraft-Java_1.20.1-3C8527?style=for-the-badge">
  <img alt="Tooling: CLI and LSP" src="https://img.shields.io/badge/Tooling-CLI_%2B_LSP-0F766E?style=for-the-badge">
  <img alt="Editors: VS Code and Zed" src="https://img.shields.io/badge/Editors-VS_Code_%2B_Zed-C44536?style=for-the-badge">
  <img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-4C8C4A?style=for-the-badge">
</p>

---

## Introduction

`bsc` is a staged compiler and toolchain for **backslash**, a language that turns Minecraft behavior into clean, deterministic Java Edition 1.20.1 data packs. Compile-time values are resolved before a build; runtime code is lowered to ordinary commands, functions, predicates, tags, and only the small runtime layer a pack needs.

<p align="center">
  <img src="res/code-shelf/code-shelf.png" alt="Syntax-highlighted backslash code from phantom_insomnia_warning.bsl in a dark macOS-style window" width="100%">
</p>

<p align="center"><sub>The <a href="examples/phantom_insomnia_warning.bsl">phantom_insomnia_warning.bsl</a> reference program, rendered with Backslash syntax highlighting.</sub></p>

## Highlights

- **Staged by design.** Compile-time integers, text and JSON literals, selectors, and NBT constants are resolved before a pack is built. Static checks and typed pure functions catch mistakes in source; runtime locals, control flow, and `await` cover behavior that changes during play.
- **Minecraft-native primitives.** Selectors with predicates, NBT and SNBT, `execute` blocks, command wrappers, runtime anchors, block target searches, and hook declarations are first-class language constructs.
- **Declarative hooks.** Declare tick, statistic, and gameplay event hooks with optional state and primary entity bindings. The compiler generates the tag, scoreboard, predicate, and advancement wiring those hooks need.
- **Deterministic 1.20.1 output.** Builds emit ordinary data-pack functions, predicates, tags, and commands for unmodified Minecraft Java Edition 1.20.1. Golden-pack tests compare output byte for byte, and behavior is checked against an unmodified 1.20.1 server.
- **Optimize or inspect.** An opt-in optimizer simplifies control flow and target-level code. The textual `.bslir` form of the lowered program can be inspected and fed back into the compiler.
- **From terminal to editor.** The CLI checks, builds, emits IR, and installs packs into saves. `bsc-lsp` surfaces diagnostics and language features to the VS Code and Zed extensions.

## Boundaries

> **Platform:** The compiler targets vanilla Minecraft Java Edition 1.20.1 data packs. Generated behavior uses ordinary data-pack resources and Minecraft commands; the repository ships no Minecraft server, plugin, mod, or custom runtime.
>
> **Runtime:** Backslash is compiled ahead of time to a static data pack. The generated pack runs on Minecraft's command engine, not inside a separate interpreter or runtime service.

<p align="center"><sub><a href="dev/changelog/changelog.md">Release notes</a></sub></p>
