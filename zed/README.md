## Introduction

The Zed extension registers the `Backslash` language for `.bsl` files and starts `bsc-lsp` as the language server. `bsc-lsp` supplies diagnostics, completion, hover, navigation, formatting, and semantic highlighting. Syntax highlighting uses the tree-sitter grammar at the repository root (`tree-sitter/`) and includes target-conditional directives. Load the `zed/` directory as a dev extension to use it.

`bsc-lsp` is resolved from the `lsp.bsc-lsp.binary.path` setting, then `PATH`, then beside `bsc` when `bsc` is on `PATH`. A local build that is not on `PATH` is selected through `lsp.bsc-lsp.binary.path`.

## Boundaries

The extension does not compile data packs or invoke `bsc` directly. Compiler behavior, diagnostics, completion, navigation, formatting, and semantic highlighting come from `bsc-lsp` and the compiler crates. The extension owns Zed language registration and server launch, and uses the grammar under `tree-sitter/` for syntax highlighting.
