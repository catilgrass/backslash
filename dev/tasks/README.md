## Introduction

`bsc-dev` implements the fixed repository tasks reached through `cargo dev <task>` and the root run launchers. It orchestrates Cargo, the `bsc` binary, pnpm and the VS Code Extension Host, golden comparisons, release export, the changelog editor, and the read-only gate snapshot. Its own workspace keeps development tools out of product dependencies. The tasks are `fmt`, `fmt-check`, `check`, `test`, `compile`, `golden-check`, `golden-update`, `extension-check`, `export`, `changelog`, and `ci-agent`.

The `changelog` task runs `.agents/skills/changelog-entry/scripts/changelog.py` with forwarded arguments. `extension-check --unit` runs the extension's pure pnpm tests, and `--host` runs the Extension Host tests. Each task run records a report under `.cache/backslash/reports/<run-id>/report.txt`.

## Boundaries

It does not implement compiler semantics, generate pack contents, or start a Minecraft server. Compiler work and data-pack output belong to the compiler crates and `bsc`; the extension tests belong to the VS Code package and its Extension Host runner.
