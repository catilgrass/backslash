## Introduction

`lang-backend` turns namespaced control-flow IR functions into a deterministic
Minecraft Java Edition 1.20.1 data pack. It owns public/internal function paths,
command rendering, objective and fake-player allocation, the generated coroutine
runtime, merged tags, and the in-memory artifact set. Block-target searches lower
to generated marker carriers, including the pure-vanilla eye-ray sampling used by
`target_block`. With explicit emission options it also runs an aggressive
target-level optimizer: simplified expression and comparison lowering, immediate
scoreboard updates, fused position reads, branch no-op reduction, and generated
block/state function aliasing, inlining, empty removal, and unreferenced cleanup.

## Boundary

It does not parse source, inspect the filesystem, write or publish packs, or format
terminal output. That orchestration belongs to `bsc-analyzer` and the `bsc` CLI.
Default emission is unchanged; functions containing raw commands keep their local
writes and block boundaries under optimization.
