## Introduction

`run.ps1` and `run.sh` at the repository root are the human-facing task launchers. They discover same-name task shims under `dev/run/src/bin` and dispatch a task to its shim. This repository supplies Python shims that invoke `cargo dev <task>` and preserve arguments, working directory, and exit status. `run.cmd` is the Windows cmd wrapper for `run.ps1`.

## Boundaries

The launchers do not contain repository task implementations. Shims forward to tasks in `dev/tasks`, and those tasks define task behavior and output. The launchers use Cargo and Python from the host environment.
