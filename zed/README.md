## Introduction

Zed extension for the backslash language. It registers the `Backslash` language
for `.bsl` files and starts `bsc-lsp` as the language server, which supplies
diagnostics, completion, hover, navigation, formatting, and semantic
highlighting.

## Install as a dev extension

1. Build `bsc-lsp` in the workspace, or make it available on `PATH`.
2. In Zed open the Extensions view and click `Install Dev Extension`.
3. Select this `zed/` directory.

`bsc-lsp` is resolved from the `lsp.bsc-lsp.binary.path` setting, then `PATH`,
then beside `bsc` if `bsc` is on `PATH`. For a local build that is not on
`PATH`, configure it in Zed's settings, for example:

```json
{
  "lsp": {
    "bsc-lsp": {
      "binary": {
        "path": "/home/catilgrass/Projects/bsc/target/debug/bsc-lsp"
      }
    }
  }
}
```

## Boundary

This extension does not compile data packs or invoke `bsc` directly. Syntax
highlighting comes from the tree-sitter grammar at the repository root
(`tree-sitter-backslash/`); `bsc-lsp` supplies semantics, diagnostics,
completion, navigation, and formatting.
