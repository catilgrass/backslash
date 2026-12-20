---
name: docs-sidebar
description: Use when adding, renaming, moving, or removing files under res/web/docs/, or when changing a documentation page title. Refreshes the generated docs sidebar.
---

# Docs sidebar

`res/web/docs/_sidebar.md` is generated from `res/web/docs/pages/` for the docsify site at `res/web/docs/index.html`. Do not edit `_sidebar.md` by hand.

## When to use this skill

Load this skill whenever you:

- add, rename, move, or delete a `.md` page under `res/web/docs/pages/`;
- change the first `#` heading of a page (the sidebar label);
- add, rename, or remove a group directory or its `.name` file;
- notice the sidebar is missing a page or shows an old name.

## Refresh the sidebar

From the repository root, run:

```sh
python .agents/skills/docs-sidebar/scripts/refresh_sidebar.py
```

Use `python3` when `python` is not on PATH.

The script rewrites `res/web/docs/_sidebar.md` and prints the entry count. Commit the regenerated `_sidebar.md` together with the page change.

## Rules the generator follows

- `res/web/docs/README.md` becomes the first entry (`README`).
- Pages directly under `pages/` follow in natural order (`1-`, `2-`, ..., `10-`).
- Each subdirectory under `pages/` becomes a group whose label is the first line of its `.name` file, falling back to the directory name.
- Each page label is the first level-one heading in the file, falling back to the file name.
- Links are relative to `res/web/docs/` without the `.md` suffix, for example `pages/1-quickstart`.
- Nested directories indent by two spaces per level.

## Checks

After refreshing, open `res/web/docs/_sidebar.md` and confirm the changed page or group appears once in the intended position. Serve the repository with `./run.sh http-preview` and open `http://localhost:8000/res/web/docs/` to verify navigation.
