## Introduction

`bsc-config` loads the optional `backslash.json` configuration used by bsc clients. It defines the accepted build keys and aliases for a source path, included module files, output, save installation, and backend selection, and rejects unknown keys. `bsc build` uses the build fields, while `bsc-lsp` reads `backend` from a workspace root or the process directory so editor diagnostics and document queries follow the configured target.

## Boundaries

It does not validate whether a backend is selectable, discover source files, resolve include paths, apply command-line overrides, or write files. Backend selection, source discovery, argument precedence, and output belong to the CLI and language server.
