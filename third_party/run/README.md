## Introduction

`run.ps1` and `run.sh` at the repository root are the human-facing launchers
vendored from catilgrass/run version 0.1.2, as present in the local mingling
checkout. They discover same-name task shims under `dev/run/src/bin`; this
repository currently supplies only Python shims, which invoke `cargo dev
<task>` and preserve arguments, working directory, and exit status.
`run.cmd` is the Windows cmd shim for `run.ps1`, which has no upstream cmd file.
Both upstream launchers are patched so a failed Rust shim build exits with the
Cargo status instead of running a stale binary.

## Boundary

The vendored launchers are generic. Their non-Python branches are out of scope
for this repository: only `.py` task shims are allowed under
`dev/run/src/bin`. The patched non-Python branches are not exercised until such
shims exist; do not add `.rs` there. Any future update of these two files must
record the upstream revision and re-run failure propagation checks for
`run.ps1`, `run.sh`, and `run.cmd`.
