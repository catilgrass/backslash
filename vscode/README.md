# Backslash for VS Code

This is the thin VS Code workbench for the backslash compiler (M1.5).
It invokes the real `bsc` executable as a child process with no shell and
streams the current document snapshot through standard input.

## Commands

- `Backslash: Check Current File` runs `bsc check - --stdin-filename <path> --message-format=json`.
- `Backslash: Build Data Pack` runs `bsc build` on the current unsaved snapshot.
- `Backslash: Open Generated Data Pack` opens a file from the most recent successful build of the current snapshot.

## Live language support

When the workspace is trusted and `backslash.lsp.enabled` is true, the extension
starts `bsc-lsp` over stdio and sends full unsaved document snapshots through
`didOpen` and `didChange`. The server publishes live diagnostics and supplies
the native document outline through `documentSymbol`. Manual Check and Build
remain available on the same snapshot path and the same diagnostics collection.
`backslash.lspPath` can name the server directly; otherwise it is discovered
beside the resolved `bsc`, then under the workspace `target/debug`,
`target/release`, and `PATH`. Start failures are logged once and never reported
as a clean document. Hover, definition, and completion are not implemented yet.

## Development

Run `pnpm install --frozen-lockfile` first. `pnpm run build` runs TypeScript
type checking and produces `dist/extension.js` with esbuild. `pnpm test`
runs the pure function tests. `pnpm run package` creates an installable VSIX
in `build/vsix/`.

The extension has no runtime package dependencies. It never ships or downloads `bsc`.
