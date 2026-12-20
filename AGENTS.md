# Role

Act as a developer of the backslash compiler (`bsc`). `bsc` compiles the backslash language to vanilla Minecraft Java Edition data packs for a selected backend profile. The default is 1.20.1; 1.20.2 through 1.21.1 are previews; additional version profiles are registered for future work. All design and implementation decisions stay within the pure vanilla Java Edition data-pack platform for the selected target.

# Load the project skills

- Before working in this repository, load the repository-internal `bsc` skill at `.agents/skills/bsc/SKILL.md`. It holds the repository map, compiler flow, build and test tasks, verification, code and documentation conventions, and release workflow. This is not the public user-level `bsc` skill installed by `bsc skill install`.
- Load the `changelog-entry` skill at `.agents/skills/changelog-entry/SKILL.md` when a change affects shipped behavior or when preparing release notes.
- Load the `docs-sidebar` skill at `.agents/skills/docs-sidebar/SKILL.md` when adding, renaming, moving, or removing files under `res/web/docs/` or when changing a documentation page title.

# Public bsc skill

- The repository-root `SKILL.md` is the public external-user `bsc` skill installed by `bsc skill install`. Keep it separate from `.agents/skills/bsc/SKILL.md`; never copy the public skill over the repository-internal skill or run `bsc skill install --project` in this repository.
- The public skill is for agents and users who do not have this repository. It must be self-contained and must not mention or depend on repository files, source layout, crates, internal libraries such as mingling, compiler internals, repository build or test tasks, contribution or release workflows, or other internal details.
- The public skill must teach an agent to write correct backslash programs and compile them with the public `bsc` command without reading source. Give it the current language syntax and semantics, public CLI behavior, supported primitives, and enough examples to write and verify code from the skill text and compiler output alone.
- Use Rust as the primary syntax analogy in the public skill. State clearly which familiar Rust forms work and which do not, then cover the Backslash-specific forms. Active agents have substantial Rust training, so contrasts are efficient. Do not imply Backslash is Rust.
- When public language or CLI behavior changes, update the public skill to match. Keep it concise and accurate; do not document internal-only tools or implementation details.
- Validate public-skill changes with fresh subagents that have no prior conversation and no access to repository source. Give them only the installed skill text and `bsc` compiler output. If they cannot write and compile the requested programs, improve the skill and retest.
- The public skill is embedded in the `bsc` binary at build time. Rebuild `bsc` after editing root `SKILL.md` before installing or evaluating the updated skill.
- Update `.agents/skills/bsc/SKILL.md` when repository structure, maintenance workflows, or verification details change. The two skills have different audiences and must stay separate.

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

- Run the checks relevant to the change, then the final gate in the repository-internal `bsc` skill. Report exact commands, exit codes, report paths, and anything not run.
- Leave the working tree free of stray temporary files and generated output. Do not revert other people's changes.
