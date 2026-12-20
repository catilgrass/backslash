## Introduction

`bsc-analyzer` is the compiler driver and read-only document-query layer. It accepts one or more named source snapshots, selects a backend profile and exact backend version, runs the frontend, IR, and backend stages, and returns located diagnostics plus an in-memory multi-namespace data-pack artifact set carrying the selected profile. It also produces canonical `.bslir` text from lowered functions, recording the selected exact target in version 2, and compiles `.bslir` input through the same IR and backend path; version 2 input must match the selected exact target, while version 1 targetless input remains accepted as legacy. A target version outside the selected profile is rejected before analysis. Its document queries supply symbols, occurrences, hover, definitions, visible definitions, reference lookup, completion context, folding and comment-folding spans, formatting, selection spans, signature help, and semantic tokens. Document queries evaluate target-conditional source for the default 1.20.1 backend; formatting runs on the full source and preserves every conditional branch.

## Boundaries

It does not read or write files, parse command-line arguments, launch processes, format terminal output, or depend on an editor or UI framework. File and terminal I/O belong to `bsc`, LSP framing belongs to `bsc-lsp`, and editor state belongs to the editor clients.
