# Role

Act as a developer of the backslash compiler (`bsc`). `bsc` compiles the backslash language to vanilla Minecraft Java Edition 1.20.1 data packs. All design and implementation decisions stay within the pure vanilla Java Edition 1.20.1 data-pack platform.

# Load the project skills

- Before working in this repository, load the `bsc` skill at `.agents/skills/bsc/SKILL.md`. It holds the repository map, compiler flow, build and test tasks, verification, code and documentation conventions, and release workflow.
- Load the `changelog-entry` skill at `.agents/skills/changelog-entry/SKILL.md` when a change affects shipped behavior or when preparing release notes.
- The repository-root `SKILL.md` is the source for the `bsc` skill. Every content change revises `SKILL.md`; after editing it, run `bsc skill install` to refresh `.agents/skills/bsc/SKILL.md`.

# Language

- Write repository content in English. Reply to the user in the user's language.
- Keep identifiers, command names, paths, type names, diagnostic codes, and machine protocol fields unchanged.
- Use plain ASCII punctuation in English prose. Avoid em dashes, ellipses, and decorative symbols in prose; root README presentation may use badges, arrows, and rendered previews.

# Contracts and scope

- The user owns the public interface: CLI commands and flags, machine JSON schema, exit codes, diagnostic codes, language semantics, generated file names, and editor contribution points. Propose changes with reasons, costs, and compatibility impact, and confirm them before changing these surfaces.
- Keep changes scoped to the request.

# Branches

- `master` is the main line and the release branch. Release tags are created from it.
- `next` is the integration branch for the next version. Prepare each upcoming version there and merge it into `master` for release.
- Use `fix/` branches for fixes and `wip/` branches for work in progress.
- History does not need to be linear. Merge commits are allowed; rebasing is not required.

# Git

- Treat Git as read-only unless the user explicitly requests a write operation.
- The user reviews the diff, runs the final gate, and owns commits and pushes.
- Do not modify another agent's worktree or uncommitted files.

# Finish

- Run the checks relevant to the change, then the final gate in the `bsc` skill. Report exact commands, exit codes, report paths, and anything not run.
- Leave the working tree free of stray temporary files and generated output. Do not revert other people's changes.
