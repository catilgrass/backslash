# Runtime probes

`run_probe.py` builds a probe source for a selected backend version, boots the matching cached vanilla server jar, runs the probe commands, and checks scoreboard observations, runtime failure feedback, cleanup state, and the absence of pack and command errors. It starts servers for all selectable targets when passed `--all` and records the pack digest, Java runtime, server jar path, per-step observations, and log path for each run.

The suites are:

- `values` (default) builds `probe_values.bsl` and runs `probe:main` to verify runtime values, aggregates, arrays, methods, generics, traits, and position queries.
- `stdlib` builds `probe_stdlib.bsl` and runs `probe:main` to verify standard-library command wrappers for entity tags, teleports, summon, teams, effects, blocks, particles, sound, player commands, item arguments, predicates, random chance, and cleanup on every selectable target.
- `recursion` builds `probe_recursion.bsl` and runs `probe:main` to verify direct and mutual recursion, method and associated-function recursion, generic and trait method recursion, aggregate return recursion, the default depth limit boundary, and calls from an execute block.
- `matrix` builds `probe_matrix.bsl` and runs `probe:main` to verify compile-time execute matrix ordering, sorting, deduplication, cartesian expansion, dimension and selector matrices, empty lists, and block-search matrix compatibility.
- `failure` builds `probe_runtime_failure.bsl` with `--max-recursion-depth 8`, then runs separate public entry functions to verify the depth boundary, recursion overflow, array index out of bounds, invalid enum casts, synchronous entry stop, failure cleanup (`bs:__frames frames` is `{}`), root-cause suppression, the frozen `[bsc] runtime failure: ...` feedback text, and recovery through a later public entry.
- `async` builds `probe_async.bsl` with `--max-concurrent-tasks 2` and verifies explicit `async fn main`, immediate `spawn`, repeated `await`, scheduler order relative to tick hooks and among spawned tasks, same-tick `wait` and `wait_until` resume, next-tick resume for tasks spawned mid-tick, execution context capture, sync hook task spawning, async methods/generics/traits/overloads, nested Task struct and array results, result retention and task slot cleanup, cooperative cancellation and propagation, and the `task-cancelled` and `task-limit` failure reports.

Run one target from the repository root:

```text
python tests/probes/run_probe.py --version 1.20.1
```

Run every selectable target and suite (including the matrix and async suites):

```text
python tests/probes/run_probe.py --all --suite all
```

The runner expects the cached vanilla server jars under `.cache/backslash/vanilla/<version>/server.jar` and auto-selects a Java runtime with the required major version. Pass `--java` or `--server-jar` to override them. Run data stays under `.cache/backslash/probe/<version>-<suite>/`; `--work-dir` places each run under the given `.cache` directory instead. `--source` overrides the `values` suite source.
