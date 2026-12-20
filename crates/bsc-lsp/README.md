## Introduction

`bsc-lsp` is the standalone Language Server Protocol server over `bsc-analyzer`. It owns stdio JSON-RPC framing, synchronizes full open-document text, publishes diagnostics, and serves document and workspace symbols, hover, definitions, references, completion with server-provided text edits, signature help, folding ranges including consecutive comments, code actions for missing std imports, semantic tokens, formatting, selection ranges, rename and prepareRename, and document highlights. Workspace symbols search open documents and `.bsl` files under the workspace root. Compiler diagnostics and document queries currently evaluate target-conditional source for the default 1.20.1 backend, and command and hook completions use the same default profile. Formatting preserves every conditional branch.

## Boundaries

It does not implement compiler semantics, lower Minecraft commands, build or write data packs, select a per-workspace backend profile, or own editor state. Compiler diagnostics and document queries come from `bsc-analyzer`; editor integration belongs to the VS Code and Zed clients. It reads open-document snapshots over the protocol and reads `.bsl` files under the workspace root to answer workspace symbol requests.
