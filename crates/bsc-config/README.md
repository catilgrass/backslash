## Introduction

`bsc-config` loads the optional `backslash.json` configuration used by bsc clients. It defines the accepted build keys and aliases for a source path, included module files, output, save installation, backend selection, `max_recursion_depth`, and `max_matrix_expansion`, and rejects unknown keys. Limit values must be positive integers; both `max_recursion_depth` and `max_matrix_expansion` are checked by the config loader, while default and CLI precedence belong to the CLI. `bsc build` uses the build fields, while `bsc-lsp` reads `backend`, `source`, and `includes` from a workspace folder or the process directory so editor diagnostics and document queries follow the configured target and project module graph.

## Boundaries

It does not validate whether a backend is selectable or discover source files, resolve include paths, apply command-line overrides, record compile limits in artifacts, or write files. Backend selection, source discovery, module-graph loading, argument precedence, limit defaults, and output belong to the CLI and language server.
