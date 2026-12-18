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
`didOpen` and `didChange`. The server publishes live diagnostics, the native
document outline through `documentSymbol`, hover signatures, go-to-definition,
same-document references, completion, signature help, folding ranges, quick-fix
missing std imports, semantic tokens, brace-depth indentation formatting,
workspace symbols for open documents plus `.bsl` files under the workspace root, selection ranges,
backend-capability hook event completion, safe same-document rename and document
highlights from the analyzer's resolved definitions.
Manual Check and Build remain available on the same snapshot path and the same
diagnostics collection.
`backslash.lspPath` can name the server directly; otherwise it is discovered
beside the resolved `bsc`, then under the workspace `target/debug`,
`target/release`, and `PATH`. Changing `backslash.lspPath`, `backslash.lsp.enabled`
or `backslash.bscPath` recreates running servers and resynchronizes open files. Start failures are logged once and never reported
as a clean document. Completion is a visible-symbol/keyword list in code, is
suppressed in strings and line comments, offers std/anchor/use members and hook
events, and applies the server's textEdit range/newText;
cross-file queries remain pending; real Extension Host acceptance passes as
recorded in bsc-docs/docs/76-linker-lnk1104-temp-isolation-and-host-acceptance.md.

## Development

Run `pnpm install --frozen-lockfile` first. `pnpm run build` runs TypeScript
type checking and produces `dist/extension.js` with esbuild. `pnpm test`
runs the pure function tests. `pnpm run package` creates an installable VSIX
in `build/vsix/`.
`pnpm run test:host` compiles and runs `test/host/runner.ts` against a real VS
Code Extension Host. Set `VSCODE_EXECUTABLE` to `Code.exe` (or rely on a
standard installation path). The runner passed in VS Code 1.151.0 against both
the source extension and an installed exported VSIX. Set `VSCODE_EXTENSION_ROOT`
to test an installed or extracted package instead of `vscode/`.

The extension has no runtime package dependencies. It never ships or downloads `bsc`.

The LSP phase status snapshot is in bsc-docs/docs/72-lsp-phase-status-snapshot.md; the current host acceptance and linker temp-isolation record is in bsc-docs/docs/76-linker-lnk1104-temp-isolation-and-host-acceptance.md.

`run.ps1 export` builds release `bsc` and `bsc-lsp` into `build/bin/` and packages the extension as `build/vscode/backslash.vsix` (8 files) with the extension bundle included.
