<p align="center">
  <img src="res/logo.png" alt="bsc logo" width="80%">
</p>

<h3 align="center">From backslash to vanilla Minecraft data packs.</h3>

<p align="center">
  <img alt="Rust 1.100.1" src="https://img.shields.io/badge/Rust-1.100.1-2F6F3E?style=for-the-badge&amp;logo=rust&amp;logoColor=white">
  <img alt="Minecraft Java data packs" src="https://img.shields.io/badge/Minecraft-Java_data_packs-3C8527?style=for-the-badge">
  <img alt="Tooling: CLI and LSP" src="https://img.shields.io/badge/Tooling-CLI_%2B_LSP-0F766E?style=for-the-badge">
  <img alt="Editors: VS Code and Zed" src="https://img.shields.io/badge/Editors-VS_Code_%2B_Zed-C44536?style=for-the-badge">
  <img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-4C8C4A?style=for-the-badge">
</p>

---

## Introduction

`bsc` is a staged compiler and toolchain for **backslash**, a language that turns Minecraft behavior into clean, deterministic Java Edition data packs. The default backend targets Java Edition 1.20.1; Java Edition 1.20.2 through 1.21.1 are available as preview backends. Compile-time values are resolved before a build; runtime code is lowered to ordinary commands, functions, predicates, tags, and only the small runtime layer a pack needs.

<p align="center">
  <img src="res/code-shelf/code-shelf.png" alt="Syntax-highlighted backslash code from phantom_insomnia_warning.bsl in a dark macOS-style window" width="100%">
</p>

<p align="center"><sub>The <a href="examples/phantom_insomnia_warning.bsl">phantom_insomnia_warning.bsl</a> reference program, rendered with Backslash syntax highlighting.</sub></p>

## Highlights

- **Staged by design.** Compile-time integers, text and JSON literals, selectors, and NBT constants are resolved before a pack is built. Static checks and typed pure functions catch mistakes in source; runtime locals, control flow, and `await` cover behavior that changes during play.
- **Minecraft-native primitives.** Selectors with predicates, NBT and SNBT, `execute` blocks, command wrappers, runtime anchors, block target searches, and hook declarations are first-class language constructs.
- **Declarative hooks.** Declare tick, statistic, and gameplay event hooks with optional state and primary entity bindings. The compiler generates the tag, scoreboard, predicate, and advancement wiring those hooks need.
- **Deterministic per-target output.** Builds emit ordinary data-pack functions, predicates, tags, and commands for the selected backend profile. The 1.20.1 profile keeps byte-for-byte golden output and server-probe coverage; the 1.20.2 through 1.21.1 previews emit their own pack formats and layouts from the same supported source surface. Additional version profiles are registered but are not selectable until implemented and verified. Source can select lines for the exact selected version with target-conditional `#if BACKEND_<version>` compilation before lowering.
- **Optimize or inspect.** An opt-in optimizer simplifies control flow and target-level code. The version 2 textual `.bslir` form of the lowered program records the exact backend target that resolved its conditionals and is rejected under a different target; legacy targetless version 1 files remain readable.
- **From terminal to editor.** The CLI checks, builds, emits IR, and installs packs into saves. `bsc-lsp` surfaces diagnostics and language features to the VS Code and Zed extensions.

## Boundaries

> **Platform:** Backends are selected by profile. The default is Minecraft Java Edition 1.20.1; Java Edition 1.20.2 through 1.21.1 are selectable as previews. Additional version profiles are registered for future work but are not selectable until implemented and verified. Generated behavior uses ordinary data-pack resources and Minecraft commands; the repository ships no Minecraft server, plugin, mod, or custom runtime.
>
> **Runtime:** Backslash is compiled ahead of time to a static data pack. The generated pack runs on Minecraft's command engine, not inside a separate interpreter or runtime service.

## Related projects

The community has other implementations in this space, and some of them may be more mature than `bsc`. If you need production-hardened tooling today, consider evaluating them alongside this project:

- [MinecraftFunctionPlusPlus/MCFPP](https://github.com/MinecraftFunctionPlusPlus/MCFPP)
- [WingedSeal/jmc](https://github.com/WingedSeal/jmc)

## Changelog

For recent changes, see the [changelog](dev/changelog/changelog.md). For more detailed information, see the [details](dev/changelog/details.md).

## License

This project is licensed under the [MIT License](./LICENSE).
