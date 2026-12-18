## Introduction

`bsc-lsp` is the standalone Language Server Protocol adapter over `bsc-analyzer`.
It owns stdio JSON-RPC framing, open-document synchronization, publishDiagnostics
notifications, and editor-facing query responses. It never writes data packs.

## Boundary

It does not implement compiler semantics, parse source independently, touch the
filesystem, or own VS Code widget state. Those belong to `bsc-analyzer` and the
`vscode/` client. Build and generated-pack opening remain CLI workflows.
