## Introduction

`lang-backend` turns namespaced control-flow IR functions into a deterministic
Minecraft Java Edition 1.20.1 data pack. It owns public/internal function paths,
command rendering, objective and fake-player allocation, the generated coroutine
runtime, merged tags, and the in-memory artifact set.

## Boundary

It does not parse source, inspect the filesystem, write or publish packs, or format
terminal output. That orchestration belongs to `bsc-analyzer` and the `bsc` CLI.
