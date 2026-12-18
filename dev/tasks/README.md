## Introduction

`bsc-dev` implements the fixed repository tasks reached through `cargo dev <task>`.
It orchestrates Cargo, the `bsc` binary, golden comparison, and read-only gate
snapshots. It is its own workspace so development tools never enter product
dependencies.

## Boundary

It does not implement compiler semantics, write pack files itself, start a
Minecraft server, or run a VS Code Extension Host. `extension-check --unit`
runs the `vscode/` pure pnpm tests; `--host` reports `UNVERIFIED_ENV` until a
real Extension Host configuration and VS Code installation are available.
