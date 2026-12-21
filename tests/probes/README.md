# Runtime probes

`run_probe.py` builds `probe_values.bsl` for a selected backend version, boots the matching cached vanilla server jar, runs `probe:main`, and checks the scoreboard observations plus the absence of pack and command errors. It starts servers for all selectable targets when passed `--all` and records the pack digest, Java runtime, server jar path, and log path for each run.

Run one target from the repository root:

```text
python tests/probes/run_probe.py --version 1.20.1
```

Run every selectable target:

```text
python tests/probes/run_probe.py --all
```

The runner expects the cached vanilla server jars under `.cache/backslash/vanilla/<version>/server.jar` and auto-selects a Java runtime with the required major version. Pass `--java` or `--server-jar` to override them. Run data stays under `.cache/backslash/probe/<version>-values/`.
