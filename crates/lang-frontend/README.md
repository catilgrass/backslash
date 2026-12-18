## Introduction

`lang-frontend` owns source spans, lexing, parsing, namespace and import resolution,
compile-time constant evaluation, and type checking for the backslash language.
It turns source text into an analyzed program and stable diagnostics.

## Boundary

It does not build a control-flow graph, emit Minecraft commands or data-pack files,
read the filesystem, or format command-line output. Control-flow lowering belongs to
`ir`; target emission belongs to `lang-backend`; compile sessions belong to
`bsc-analyzer`.
