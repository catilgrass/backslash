## Introduction

`ir` lowers analyzed backslash functions into basic blocks with explicit operations, effects, and `await` transitions. It is the shared control-flow representation used by target backends and verifies the structure of lowered programs. IR instructions stay target-neutral; target-conditional source branches are resolved by the frontend before lowering, so an IR snapshot contains the selected branches for the target that compiled it, and `.bslir` version 2 records that exact target.

The optional optimizer in `ir::optimize` removes unreachable blocks and pure local writes, removes unreachable private functions, threads jump-only blocks, folds redundant branches and empty-return jumps, simplifies integer expressions, merges single-predecessor unconditional jumps except loop exits, and inlines private functions without raw or proc operations with exactly one call site.

The `bslir` module provides the versioned textual `.bslir` encoder and decoder used to inspect or recompile a lowered program. The text names operations and fields explicitly, preserves all compilation-relevant IR state, and omits source spans. Version 2 records the exact target version and is accepted by the analyzer only for that same selected target; version 1 targetless input remains readable as legacy IR.

## Boundaries

It does not lex or parse source, resolve names, perform semantic checks, emit target commands, write files, or choose resource paths. Source analysis belongs to `lang-frontend`; static target facts to `mc-profile`; target syntax, resource allocation, and Minecraft lowering to `lang-backend`; compile sessions and artifacts to `bsc-analyzer`. Default lowering and backend output stay unoptimized. Functions containing `Raw` or `Proc` operations keep their local writes and block boundaries; programs containing opaque `function` raw commands keep their function boundaries, while proc content deliberately does not trigger that guard.
