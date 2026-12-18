## Introduction

`bsc-dev` implements the fixed repository tasks reached through `cargo dev <task>`.
It orchestrates Cargo, the `bsc` binary, golden comparison, and read-only gate
snapshots. It is its own workspace so development tools never enter product
dependencies.

## Boundary

It does not implement compiler semantics, write pack files itself, start a
Minecraft server, or run a VS Code Extension Host. `vscode/` is not implemented
yet, so `extension-check` reports `UNVERIFIED_ENV` instead of passing.
