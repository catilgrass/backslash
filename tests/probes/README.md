# Runtime probes

`run_probe.py` builds a probe source for a selected backend version, boots the matching cached vanilla server jar, runs the probe commands, and checks scoreboard observations, runtime failure feedback, cleanup state, and the absence of pack and command errors. It starts servers for all selectable targets when passed `--all` and records the pack digest, Java runtime, server jar path, per-step observations, and log path for each run.

The suites are:

- `values` (default) builds `probe_values.bsl` and runs `probe:main` to verify runtime values, aggregates, arrays, methods, generics, traits, and position queries.
- `recursion` builds `probe_recursion.bsl` and runs `probe:main` to verify direct and mutual recursion, method and associated-function recursion, generic and trait method recursion, aggregate return recursion, the default depth limit boundary, and calls from an execute block.
- `matrix` builds `probe_matrix.bsl` and runs `probe:main` to verify compile-time execute matrix ordering, sorting, deduplication, cartesian expansion, dimension and selector matrices, empty lists, and block-search matrix compatibility.
- `failure` builds `probe_runtime_failure.bsl` with `--max-recursion-depth 8`, then runs separate public entry functions to verify the depth boundary, recursion overflow, array index out of bounds, invalid enum casts, synchronous entry stop, failure cleanup (`bs:__frames frames` is `{}`), root-cause suppression, the frozen `[bsc] runtime failure: ...` feedback text, and recovery through a later public entry.

Run one target from the repository root:

```text
python tests/probes/run_probe.py --version 1.20.1
```

Run every selectable target and suite (including the matrix suite):

```text
python tests/probes/run_probe.py --all --suite all
```

The runner expects the cached vanilla server jars under `.cache/backslash/vanilla/<version>/server.jar` and auto-selects a Java runtime with the required major version. Pass `--java` or `--server-jar` to override them. Run data stays under `.cache/backslash/probe/<version>-<suite>/`; `--work-dir` places each run under the given `.cache` directory instead. `--source` overrides the `values` suite source.
