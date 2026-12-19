## Introduction

`ir` lowers every analyzed backslash function into basic blocks with explicit
effects and `await` transitions. It is the shared control-flow representation used
by target backends. It also exposes an opt-in optimization pass: `ir::optimize`
removes unreachable blocks and pure local writes, removes unreachable private
functions, threads jump-only blocks, folds redundant branches and empty-return
jumps, simplifies integer expressions, merges single-predecessor unconditional
jumps (except loop exits), and inlines private raw-free functions with exactly one
call site.

The `bslir` module provides the versioned textual `.bslir` encoding and
decoding used to inspect or recompile a lowered program. The text names operations
and fields explicitly and preserves all compilation-relevant IR state; source
spans are intentionally not encoded.

## Boundary

It does not lex or parse source, resolve names, emit target commands, or choose
filesystem paths. Target syntax and resource allocation belong to `lang-backend`.
Default lowering and backend output remain unoptimized. Functions containing
`Raw` operations keep their local writes and block boundaries, and programs
containing opaque `function` raw commands keep their function boundaries;
`ir::has_opaque_function_calls` reports that condition. The textual decoder
validates the IR structure but does not re-run source-only checks that belong to
the frontend.
