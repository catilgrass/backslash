---
name: changelog-entry
description: Use when a change affects shipped bsc behavior or when preparing release notes. Records entries in `dev/changelog/details.md` and regenerates `dev/changelog/changelog.md`.
---

# Users

The changelog is for backslash language users, data pack authors, and reviewers. They care about language syntax and semantics, generated data packs, CLI behavior and exit codes, editor features, compatibility, and performance.

# Working files

- `dev/changelog/details.md` is the hand-written source for versions, categories, entries, scopes, and entry bodies.
- `dev/changelog/changelog.md` is generated from `details.md`.
- `dev/changelog/.tmp/` holds drafts, backups, and rewrites.

Run the editor from the repository root through `run.ps1 changelog <command>` on Windows or `./run.sh changelog <command>` elsewhere. `cargo dev changelog <command>` is the same entry.

# Recording a change

Use the editor for shipped behavior: language syntax and semantics, generated data packs, CLI commands, flags, exit codes, editor behavior, compatibility, and performance. Changes to tooling, tests, documentation, and internal refactors stay outside the changelog.

Write one entry per user-visible change. When this version already introduced the same capability, revise that entry in `dev/changelog/details.md`. A change to behavior from an earlier version gets its own entry.

1. Run `run.ps1 changelog write-reset`.
2. Fill `dev/changelog/.tmp/__CHANGELOG_DRAFT.md`:

```markdown
---
summary: One line, no trailing period
category: feature
scope: ["crates", "lang-frontend"]
breaking: false
---

What a user receives and why it matters.
```

3. Run `run.ps1 changelog write`.
4. Commit `dev/changelog/details.md` and `dev/changelog/changelog.md` with the change.

Categories are `bugfix`, `optimized`, `feature`, and `refactor`. Scopes follow repository paths, for example `["crates", "bsc"]`, `["crates", "lang-backend"]`, `["vscode"]`, or `["zed"]`. Mark `breaking: true` for changes an existing user must act on.

# Regenerating and archiving

`run.ps1 changelog render-summary` regenerates `dev/changelog/changelog.md` after a hand edit of `details.md`.

`run.ps1 changelog set-version <VERSION>` writes `[workspace.package] version` in `Cargo.toml` and synchronizes the workspace packages in `Cargo.lock`.

`run.ps1 changelog archive` dates and seals the newest `(Unreleased)` section, then regenerates `dev/changelog/changelog.md`. Archive at a release boundary, commit both changelog files, and create the release tag from that commit.

The changelog editor keeps its working data under `dev/changelog/.tmp/`. Run it through the repository task so the directory is created first.
