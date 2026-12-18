# Backslash for VS Code

This is the thin VS Code workbench for the backslash compiler (M1.5).
It invokes the real `bsc` executable as a child process with no shell and
streams the current document snapshot through standard input.

## Commands

- `Backslash: Check Current File` runs `bsc check - --stdin-filename <path> --message-format=json`.
- `Backslash: Build Data Pack` runs `bsc build` on the current unsaved snapshot.
- `Backslash: Open Generated Data Pack` opens a file from the most recent successful build of the current snapshot.

## Development

Run `pnpm install --frozen-lockfile` first. `pnpm run build` runs TypeScript
type checking and produces `dist/extension.js` with esbuild. `pnpm test`
runs the pure function tests. `pnpm run package` creates an installable VSIX
in `build/vsix/`.

The extension has no runtime package dependencies. It never ships or downloads `bsc`.
