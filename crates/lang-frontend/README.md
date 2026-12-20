## Introduction

`lang-frontend` owns source spans, lexing, parsing, namespace and import resolution, compile-time constant evaluation, and type checking for the backslash language. It turns source text into an analyzed program and located diagnostics for IR lowering and document queries. It parses first-class NBT literals and explicit compile-time JSON literals, resolves file-local NBT constants and `block_nbt_matches` patterns into compile-time SNBT, and owns `execute at target_block`.

## Boundaries

It does not build a control-flow graph, emit Minecraft commands or data-pack files, inspect the filesystem, or format terminal output. Control-flow lowering belongs to `ir`, Minecraft 1.20.1 emission to `lang-backend`, compile sessions to `bsc-analyzer`, and CLI I/O to `bsc`.
