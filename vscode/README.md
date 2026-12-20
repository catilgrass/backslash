## Introduction

The VS Code extension is the Backslash client for VS Code. It registers the `Backslash` language for `.bsl` files, contributes syntax highlighting including target-conditional directives, and provides `Backslash: Check Current File`, `Backslash: Build Data Pack`, and `Backslash: Open Generated Data Pack`. Check and Build run `bsc` against the current unsaved document snapshot, and Open Generated Data Pack opens a file from the most recent successful build. The extension starts `bsc-lsp` for trusted workspaces when enabled and exposes live diagnostics plus document and workspace symbols, hover, definitions, references, completion, signature help, folding, code actions, semantic tokens, formatting, selection ranges, rename, and document highlights through VS Code providers.

Settings select the `bsc` and `bsc-lsp` executables, the output directory, and language server enablement. An empty `backslash.bscPath` discovers workspace `target/debug`, then `target/release`, then `PATH`. An empty `backslash.lspPath` discovers the server beside the resolved `bsc`, then workspace `target/debug`, then `target/release`, then `PATH`. The extension has no runtime package dependencies. Development uses pnpm: `pnpm install --frozen-lockfile`, `pnpm run build`, `pnpm test`, `pnpm run package`, and `pnpm run test:host`.

## Boundaries

The extension is a client. It does not ship `bsc` or `bsc-lsp`, implement compiler semantics, lower Minecraft commands, or build data packs; those belong to the native programs and `bsc-analyzer`. It owns VS Code language registration, commands, settings, and provider wiring, and sends unsaved document snapshots to the native processes.
