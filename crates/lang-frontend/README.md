## Introduction

`lang-frontend` owns source spans, target-conditional preprocessing, lexing, parsing, namespace and import resolution, compile-time constant evaluation, and type checking for the backslash language. It turns source text and an exact backend version into an analyzed program and located diagnostics for IR lowering and document queries. Target-conditional directives select active source before lexing while preserving original byte offsets and line endings. It parses first-class NBT literals and explicit compile-time JSON literals, resolves file-local NBT constants and `block_nbt_matches` patterns into compile-time SNBT, and owns `execute at target_block`. Semantic validation consumes profile-owned command roots, hook providers, block vocabulary, and sound sources through `mc-profile`.

## Boundaries

It does not build a control-flow graph, emit Minecraft commands or data-pack files, inspect the filesystem, or format terminal output. Control-flow lowering belongs to `ir`, Minecraft target emission to `lang-backend`, target facts to `mc-profile`, compile sessions to `bsc-analyzer`, and CLI I/O to `bsc`.
