## Introduction

`bsc` is the command-line compiler. It reads `.bsl` and `.bslir` inputs, accepts standard-input snapshots, selects a backend profile and exact backend version, runs the analyzer, renders human or JSON Lines diagnostics, and publishes data packs or textual `.bslir` output. Source builds link the root and explicitly included module files before analysis; `check`, `build`, and direct compilation accept repeatable `--include` module options, and `.bslir` input rejects those source-link options. The selected version resolves target-conditional source before lowering and is recorded in version 2 `.bslir`; version 2 `.bslir` input requires that same exact target. It installs packs into save directories or `level.dat`, supports the opt-in aggressive optimizer, and installs or removes the bsc skill for the current user or a project. Command usage lives in `crates/bsc/usage/*.help`.

## Boundaries

It does not implement language analysis, control-flow lowering, or Minecraft backend emission; those belong to `lang-frontend`, `ir`, `lang-backend`, and `bsc-analyzer`. Static target facts belong to `mc-profile`. It does not speak the editor protocol or own editor state; that belongs to `bsc-lsp` and the editor clients. It does not run or control Minecraft.
