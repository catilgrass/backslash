## Introduction

The `bsc` crate provides the command-line compiler executable. It reads one or more
`bsl` source snapshots or a self-contained textual `.bslir` IR bundle (or standard
input), calls the analyzer, renders annotated diagnostics, and writes data-pack
artifacts when a build succeeds. With `--emit-ir`, compilation stops at textual IR
and writes one `<source-stem>.bslir` file into the output directory instead.

## Boundary

It does not implement language semantics, command lowering, or serialization of
data-pack files. The compiler stages live in `lang-frontend`, `ir`, `lang-backend`,
and `bsc-analyzer`. The `.bslir` encoding itself belongs to `ir`.
