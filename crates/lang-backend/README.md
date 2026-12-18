## Introduction

`lang-backend` turns the control-flow IR into a deterministic Minecraft Java Edition
1.20.1 data pack. It owns command rendering, objective and fake-player allocation,
the generated coroutine runtime, and the in-memory artifact set.

## Boundary

It does not parse source, inspect the filesystem, write or publish packs, or format
terminal output. That orchestration belongs to `bsc-analyzer` and the `bsc` CLI.
