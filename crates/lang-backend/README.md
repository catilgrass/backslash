## Introduction

`lang-backend` turns namespaced control-flow IR functions into a deterministic Minecraft Java Edition data pack for the selected backend profile. It owns function paths, command rendering, objectives and fake players, the generated coroutine runtime, merged tags, predicates, hook providers, the in-memory artifact set, and marker carriers for runtime positions and block searches, including the pure-vanilla eye-ray sampling used by `target_block`. Pack manifests, resource directory names, function and hook capabilities, and text encoding facts come from `mc-profile`. The emitter encodes the existing text, score, and entity NBT component parts as JSON or SNBT according to the selected profile; all currently selectable profiles use JSON.

With explicit emission options it also runs the aggressive target-level optimizer: simplified expression and comparison lowering, immediate scoreboard updates, fused position reads, branch no-op reduction, and generated block and state function aliasing, inlining, empty removal, and unreferenced cleanup.

## Boundaries

It does not parse source, inspect the filesystem, write or publish packs, or format terminal output. Source analysis belongs to `lang-frontend`, static target facts to `mc-profile`, compilation orchestration to `bsc-analyzer`, pack publication to `bsc`, and terminal output to the CLI. Default emission remains unoptimized. Functions containing raw or proc operations keep their local writes and block boundaries under optimization; proc text is emitted as literal function lines.
