## Introduction

`bsc-analyzer` is the compiler driver. It takes an immutable source snapshot,
runs the frontend, IR, and backend stages, and returns diagnostics plus an in-memory
data-pack artifact set for the CLI and future clients.

## Boundary

It does not read or write files, parse command-line arguments, launch processes,
print to the terminal, or depend on any UI framework. Those concerns belong to
the `bsc` CLI or a future client adapter.
