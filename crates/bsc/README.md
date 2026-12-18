## Introduction

The `bsc` crate provides the command-line compiler executable. It reads one or more
source snapshots (or standard input), calls the analyzer, renders annotated
diagnostics, and writes data-pack artifacts when a build succeeds.

## Boundary

It does not implement language semantics, command lowering, or serialization of
data-pack files. The compiler stages live in `lang-frontend`, `ir`, `lang-backend`,
and `bsc-analyzer`.
