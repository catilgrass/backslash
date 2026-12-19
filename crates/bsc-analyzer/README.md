## Introduction

`bsc-analyzer` is the compiler driver. It takes one or more named immutable source
snapshots, runs the frontend, IR, and backend stages, and returns located diagnostics
plus an in-memory multi-namespace data-pack artifact set for the CLI and future clients.
It can also stop after lowering and return canonical `.bslir` text, or accept
textual `.bslir` bundles and compile them through the same IR and backend path.

## Boundary

It does not read or write files, parse command-line arguments, launch processes,
print to the terminal, or depend on any UI framework. Those concerns belong to
the `bsc` CLI or a future client adapter.
