"""Run the runtime probes on an unmodified server.

Each suite builds its probe source for a selected backend version, boots the
matching vanilla server jar from the local cache, runs the probe commands, and
checks scoreboard observations, runtime failure feedback, cleanup state, and
the absence of pack or command errors.
"""

from __future__ import annotations

import argparse
import glob
import hashlib
import json
import os
import pathlib
import queue
import re
import shutil
import socket
import subprocess
import threading
import time

REPO = pathlib.Path(__file__).resolve().parents[2]
VERSIONS = [
    "1.20.1",
    "1.20.2",
    "1.20.3",
    "1.20.4",
    "1.20.5",
    "1.20.6",
    "1.21",
    "1.21.1",
]
EXPECTED_SCORES = {
    "copy_read": 99,
    "source_index": 20,
    "walk_value": 22,
    "append_read": 40,
    "remove_ok": 1,
    "roundtrip": 99,
    "marker_found": 1,
    "marker_y": 100,
    "marker_removed": 1,
    "done": 1,
    "bool_result": 43,
    "enum_result": 9,
    "struct_result": 70,
    "array_result": 804,
    "tree_result": 104,
    "compile_result": 13,
    "unified_result": 243,
    "side_marker": 5,
    "void_marker": 1,
    "method_result": 144,
    "touch_marker": 2,
    "position_result": 1,
    "generic_result": 1,
    "trait_result": 149,
    "stdlib_result": 67421,
    "phase2_result": 44213,
}
STDLIB_EXPECTED_SCORES = {
    "stdlib_marker_count": 3,
    "stdlib_tags": 1,
    "stdlib_untagged": 1,
    "stdlib_tp_count": 3,
    "stdlib_team_join": 1,
    "stdlib_team_leave": 1,
    "stdlib_effect": 1,
    "stdlib_setblock": 1,
    "stdlib_fill": 1,
    "stdlib_world": 1,
    "stdlib_particle": 1,
    "stdlib_sound": 1,
    "stdlib_player": 1,
    "stdlib_item": 1,
    "stdlib_predicate": 1,
    "stdlib_random": 1,
    "stdlib_cleanup": 1,
    "stdlib_done": 1,
}
RECURSION_EXPECTED_SCORES = {
    "recursion_direct": 120,
    "recursion_mutual": 3,
    "recursion_method": 10,
    "recursion_associated": 15,
    "recursion_trait": 120,
    "recursion_generic": 3,
    "recursion_depth": 62,
    "recursion_array": 15,
    "recursion_struct": 5,
    "recursion_execute": 10,
}
MATRIX_EXPECTED_SCORES = {
    "matrix_pos_seq": 342391,
    "matrix_dim_total": 2,
    "matrix_dim_overworld": 1,
    "matrix_as_seq": 13,
    "matrix_empty": 0,
    "matrix_each_seq": 6,
    "matrix_near_seq": 22,
}
ASYNC_EXPECTED_SCORES = {
    "immediate_ok": 1,
    "repeat_await_ok": 1,
    "main_wait_ok": 1,
    "scheduler_before_hook_ok": 1,
    "order_main_order": 1,
    "order_a_order": 2,
    "order_b_order": 3,
    "task_results_ok": 1,
    "wait_until_ok": 1,
    "nested_async_result_ok": 1,
    "task_holder_ok": 1,
    "task_array_ok": 1,
    "members_ok": 1,
    "delayed_child_next_tick": 1,
}
FAILURE_LIMIT = 8
RUNTIME_FAILURE_PREFIX = "[bsc] runtime failure: "
FRAMES_EMPTY_TEXT = "Storage bs:__frames has the following contents: {}"
ERROR_MARKERS = (
    "Failed to load",
    "Failed to parse",
    "Couldn't parse",
    "Unknown or incomplete command",
    "Incorrect argument for command",
    "Invalid NBT",
    "No such element",
    "Could not set",
)


def required_java_major(version: str) -> int:
    return 21 if version in {"1.20.5", "1.20.6", "1.21", "1.21.1"} else 17


def java_major(java: str) -> tuple[int | None, str]:
    try:
        result = subprocess.run(
            [java, "-version"],
            capture_output=True,
            text=True,
            timeout=20,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return None, str(error)
    text = result.stderr + result.stdout
    match = re.search(r'version "(\d+)(?:\.(\d+))?', text)
    if match is None:
        return None, "unrecognized java -version output"
    first = int(match.group(1))
    if first == 1 and match.group(2) is not None:
        return int(match.group(2)), text.strip().splitlines()[0]
    return first, text.strip().splitlines()[0]


def resolve_java(explicit: str | None, version: str) -> str:
    required = required_java_major(version)
    candidates: list[str] = []
    if explicit:
        candidates.append(explicit)
    env_java = os.environ.get("BSC_JAVA")
    if env_java:
        candidates.append(env_java)
    java_home = os.environ.get("JAVA_HOME")
    if java_home:
        executable = "java.exe" if os.name == "nt" else "java"
        candidates.append(str(pathlib.Path(java_home) / "bin" / executable))
    for pattern in (
        "/usr/lib/jvm/*/bin/java",
        "/Library/Java/JavaVirtualMachines/*/Contents/Home/bin/java",
    ):
        candidates.extend(sorted(glob.glob(pattern)))
    candidates.append("java")
    checked: list[str] = []
    for candidate in candidates:
        major, detail = java_major(candidate)
        if major is None:
            checked.append(f"{candidate}: {detail}")
            continue
        if major >= required:
            return candidate
        checked.append(f"{candidate}: Java {major} < {required}")
    raise RuntimeError(
        f"Minecraft {version} requires Java {required}; set BSC_JAVA, JAVA_HOME, or --java. "
        + "; ".join(checked)
    )


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class Server:
    def __init__(self, command: list[str], cwd: pathlib.Path, log_path: pathlib.Path):
        self.log_path = log_path
        self.lines: list[str] = []
        self.queue: queue.Queue[str | None] = queue.Queue()
        self.process = subprocess.Popen(
            command,
            cwd=cwd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self) -> None:
        assert self.process.stdout is not None
        with self.log_path.open("w", encoding="utf-8") as log:
            for line in self.process.stdout:
                self.lines.append(line)
                log.write(line)
                log.flush()
                self.queue.put(line)
        self.queue.put(None)

    def wait_for(self, needle: str, timeout: float) -> str:
        deadline = time.monotonic() + timeout
        seen: list[str] = []
        while time.monotonic() < deadline:
            try:
                line = self.queue.get(timeout=0.25)
            except queue.Empty:
                if self.process.poll() is not None:
                    raise RuntimeError(
                        f"server exited with {self.process.returncode} before {needle!r}; "
                        f"tail: {''.join(seen[-20:])}"
                    )
                continue
            if line is None:
                raise RuntimeError(
                    f"server closed output before {needle!r}; tail: {''.join(seen[-20:])}"
                )
            seen.append(line)
            if needle in line:
                return line
        raise TimeoutError(f"waiting for {needle!r}; tail: {''.join(seen[-20:])}")

    def command(self, command: str, settle: float = 0.25) -> None:
        assert self.process.stdin is not None
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()
        time.sleep(settle)

    def close(self, timeout: float = 30.0) -> int:
        if self.process.poll() is None:
            try:
                self.command("stop", 0.2)
            except (BrokenPipeError, OSError):
                pass
            try:
                self.process.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=timeout)
        self.reader.join(timeout=5)
        return self.process.returncode


def directory_digest(directory: pathlib.Path) -> tuple[str, int]:
    digest = hashlib.sha256()
    files = sorted(path for path in directory.rglob("*") if path.is_file())
    for path in files:
        relative = path.relative_to(directory).as_posix()
        digest.update(relative.encode("utf-8"))
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest(), len(files)


def read_scores(lines: list[str], objective: str) -> dict[str, int]:
    pattern = re.compile(rf"#([A-Za-z0-9_]+) has (-?\d+) \[{re.escape(objective)}\]")
    scores: dict[str, int] = {}
    for line in lines:
        match = pattern.search(line)
        if match is not None:
            scores[match.group(1)] = int(match.group(2))
    return scores


def runtime_failure_payloads(lines: list[str]) -> list[str]:
    payloads: list[str] = []
    for line in lines:
        index = line.find(RUNTIME_FAILURE_PREFIX)
        if index != -1:
            payloads.append(line[index + len(RUNTIME_FAILURE_PREFIX) :].strip())
    return payloads


SUITES: dict[str, dict[str, object]] = {
    "values": {
        "source": "probe_values.bsl",
        "build_args": [],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "values",
                "commands": ["function probe:main"],
                "settle": 0.8,
                "expected_scores": EXPECTED_SCORES,
                "expected_failures": [],
            }
        ],
    },
    "stdlib": {
        "source": "probe_stdlib.bsl",
        "build_args": [],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "stdlib",
                "commands": ["function probe:main"],
                "settle": 0.8,
                "expected_scores": STDLIB_EXPECTED_SCORES,
                "expected_failures": [],
            }
        ],
    },
    "recursion": {
        "source": "probe_recursion.bsl",
        "build_args": [],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "recursion",
                "commands": ["function probe:main"],
                "settle": 0.8,
                "expected_scores": RECURSION_EXPECTED_SCORES,
                "expected_failures": [],
            }
        ],
    },
    "matrix": {
        "source": "probe_matrix.bsl",
        "build_args": [],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "matrix",
                "commands": ["function probe:main"],
                "settle": 0.8,
                "expected_scores": MATRIX_EXPECTED_SCORES,
                "expected_failures": [],
            }
        ],
    },
    "async": {
        "source": "probe_async.bsl",
        "build_args": ["--max-concurrent-tasks", "2"],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "setup",
                "commands": ["function probe:setup"],
                "settle": 0.4,
                "expected_scores": {},
                "expected_failures": [],
            },
            {
                "name": "hook-spawn",
                "commands": ["function probe:publish"],
                "settle": 0.4,
                "expected_scores": {"hook_spawn_ok": 1},
                "expected_failures": [],
            },
            {
                "name": "main-scheduler",
                "commands": ["function probe:main"],
                "settle": 3.0,
                "expected_scores": ASYNC_EXPECTED_SCORES,
                "expected_failures": [],
            },
            {
                "name": "main-cleanup",
                "commands": [],
                "expected_scores": {},
                "expected_runtime_scores": {"#__bs_active": 0},
                "expect_tasks_storage_clean": True,
                "expected_failures": [],
            },
            {
                "name": "context-capture",
                "commands": [
                    "execute positioned 12 34 56 run function probe:ctx_entry"
                ],
                "settle": 1.0,
                "expected_scores": {
                    "context_x": 12,
                    "context_y": 34,
                    "context_z": 56,
                    "context_ok": 1,
                },
                "expected_runtime_scores": {"#__bs_active": 0},
                "expect_tasks_storage_clean": True,
                "expected_failures": [],
            },
            {
                "name": "cancel-propagate",
                "commands": ["function probe:cancel_propagate"],
                "settle": 1.0,
                "expected_scores": {"waiter_ran": 0},
                "expected_failures": ["task-cancelled"],
            },
            {
                "name": "cancel-propagate-cleanup",
                "commands": [],
                "expected_scores": {},
                "expected_runtime_scores": {"#__bs_active": 0},
                "expect_tasks_storage_clean": True,
                "expected_failures": [],
            },
            {
                "name": "cancel-repeated",
                "commands": ["function probe:cancel_repeated"],
                "settle": 1.0,
                "expected_scores": {"cancel_repeated_done": 1},
                "expected_failures": ["task-cancelled"],
            },
            {
                "name": "cancel-repeated-cleanup",
                "commands": [],
                "expected_scores": {},
                "expected_runtime_scores": {"#__bs_active": 0},
                "expect_tasks_storage_clean": True,
                "expected_failures": [],
            },
            {
                "name": "task-limit",
                "commands": ["function probe:task_limit_hit"],
                "settle": 0.8,
                "expected_scores": {"limit_before": 1, "limit_after": 0},
                "expected_failures": ["task-limit"],
            },
        ],
    },
    "failure": {
        "source": "probe_runtime_failure.bsl",
        "build_args": ["--max-recursion-depth", str(FAILURE_LIMIT)],
        "objective": "bsc.probe",
        "steps": [
            {
                "name": "depth-boundary-ok",
                "commands": ["function probe:depth_ok"],
                "expected_scores": {"depth_ok": 1, "depth_fail_after": 0},
                "expected_failures": [],
            },
            {
                "name": "depth-limit-overflow",
                "commands": ["function probe:depth_fail"],
                "expected_scores": {"depth_fail_ran": 1, "depth_fail_after": 0},
                "expected_failed": 1,
                "expect_frames_empty": True,
                "expected_failures": [
                    f"recursion-limit (max_recursion_depth={FAILURE_LIMIT})"
                ],
            },
            {
                "name": "infinite-recursion-overflow",
                "commands": ["function probe:fail_recursion"],
                "expected_scores": {
                    "fail_recursion_ran": 1,
                    "fail_recursion_after": 0,
                },
                "expected_failed": 1,
                "expect_frames_empty": True,
                "expected_failures": [
                    f"recursion-limit (max_recursion_depth={FAILURE_LIMIT})"
                ],
            },
            {
                "name": "array-index-out-of-bounds",
                "commands": ["function probe:fail_array"],
                "expected_scores": {"fail_array_ran": 1, "fail_array_after": 0},
                "expected_failed": 1,
                "expect_frames_empty": True,
                "expected_failures": ["array-index"],
            },
            {
                "name": "invalid-enum-cast",
                "commands": ["function probe:fail_enum"],
                "expected_scores": {"fail_enum_ran": 1, "fail_enum_after": 0},
                "expected_failed": 1,
                "expect_frames_empty": True,
                "expected_failures": ["enum-cast"],
            },
            {
                "name": "public-entry-recovery",
                "commands": ["function probe:recovery"],
                "expected_scores": {"recovery": 1},
                "expected_failed": 0,
                "expected_failures": [],
            },
        ],
    },
}


def validate_segment(
    step: dict[str, object], lines: list[str], objective: str
) -> tuple[dict[str, int], list[str], list[str]]:
    failures: list[str] = []
    for line in lines:
        if any(marker in line for marker in ERROR_MARKERS):
            failures.append(f"server reported an error: {line.rstrip()}")
    scores = read_scores(lines, objective)
    expected_scores = step.get("expected_scores", {})
    assert isinstance(expected_scores, dict)
    for name, expected in expected_scores.items():
        actual = scores.get(name)
        if actual != expected:
            failures.append(f"#{name}: expected {expected}, got {actual!r}")
    if "expected_failed" in step:
        runtime_scores = read_scores(lines, "bs.__runtime")
        actual_failed = runtime_scores.get("__bs_failed")
        if actual_failed != step["expected_failed"]:
            failures.append(
                f"#__bs_failed: expected {step['expected_failed']}, got {actual_failed!r}"
            )
    expected_runtime_scores = step.get("expected_runtime_scores", {})
    assert isinstance(expected_runtime_scores, dict)
    if expected_runtime_scores:
        task_scores = read_scores(lines, "bs.__tasks")
        for name, expected in expected_runtime_scores.items():
            actual = task_scores.get(name.lstrip("#"))
            if actual != expected:
                failures.append(
                    f"{name} [bs.__tasks]: expected {expected}, got {actual!r}"
                )
    if step.get("expect_tasks_storage_clean"):
        storage_lines = [
            line
            for line in lines
            if "Storage bs:__tasks has the following contents:" in line
        ]
        if not storage_lines:
            failures.append("task storage contents were not reported")
        else:
            contents = storage_lines[-1].split(
                "has the following contents:", 1
            )[1]
            if re.search(r"(?:^|[,{\s])t\d+:", contents):
                failures.append(f"task storage still holds task slots: {contents.strip()}")
    payloads = runtime_failure_payloads(lines)
    expected_failures = step.get("expected_failures", [])
    if payloads != expected_failures:
        failures.append(
            f"runtime failures: expected {expected_failures!r}, got {payloads!r}"
        )
    if step.get("expect_frames_empty"):
        if not any(FRAMES_EMPTY_TEXT in line for line in lines):
            failures.append("frames storage was not reported as {}")
    return scores, payloads, failures


def run_one(args: argparse.Namespace, version: str, suite_name: str) -> dict[str, object]:
    suite = SUITES[suite_name]
    work = pathlib.Path(args.work_dir).resolve()
    assert work.is_relative_to((REPO / ".cache").resolve()), (
        f"work dir must be under {REPO / '.cache'}"
    )
    if work.exists():
        shutil.rmtree(work)
    server_dir = work / "server"
    pack_dir = server_dir / "world" / "datapacks" / "bsc-probe"
    pack_dir.mkdir(parents=True)

    java = resolve_java(args.java, version)
    if args.server_jar:
        server_jar = pathlib.Path(args.server_jar).resolve()
    else:
        server_jar = (
            REPO / ".cache" / "backslash" / "vanilla" / version / "server.jar"
        ).resolve()
    if not server_jar.is_file():
        raise RuntimeError(f"missing server jar `{server_jar}`")

    if args.source and suite_name == "values":
        source = pathlib.Path(args.source).resolve()
    else:
        source = (REPO / "tests" / "probes" / str(suite["source"])).resolve()
    build_args = [str(argument) for argument in suite["build_args"]]
    build = subprocess.run(
        [
            args.bsc,
            "build",
            str(source),
            "--backend",
            version,
            *build_args,
            "-o",
            str(pack_dir),
            "--no-log",
        ],
        text=True,
        capture_output=True,
        timeout=120,
        check=False,
    )
    if build.returncode != 0:
        print(build.stdout)
        print(build.stderr)
        raise RuntimeError(f"bsc build failed with exit code {build.returncode}")
    digest, file_count = directory_digest(pack_dir)

    (server_dir / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    (server_dir / "server.properties").write_text(
        "\n".join(
            [
                "online-mode=false",
                f"server-port={free_port()}",
                "server-ip=127.0.0.1",
                "level-name=world",
                "level-seed=187",
                "view-distance=2",
                "simulation-distance=2",
                "max-tick-time=-1",
                "difficulty=peaceful",
                "enable-status=false",
                "enable-rcon=false",
                "spawn-protection=0",
                "",
            ]
        ),
        encoding="utf-8",
    )

    log_path = work / "server.log"
    server = Server(
        [
            java,
            "-Xms512M",
            "-Xmx1G",
            "-jar",
            str(server_jar),
            "nogui",
        ],
        server_dir,
        log_path,
    )
    objective = str(suite["objective"])
    steps = suite["steps"]
    assert isinstance(steps, list)
    step_results: list[dict[str, object]] = []
    failures: list[str] = []
    scores: dict[str, int] = {}
    try:
        server.wait_for("Done (", 180)
        time.sleep(0.5)
        for step in steps:
            start = len(server.lines)
            for command in step["commands"]:
                server.command(str(command), float(step.get("settle", 0.5)))
            expected_scores = step.get("expected_scores", {})
            assert isinstance(expected_scores, dict)
            for name in expected_scores:
                server.command(f"scoreboard players get #{name} {objective}", 0.2)
            if "expected_failed" in step:
                server.command(
                    "scoreboard players get #__bs_failed bs.__runtime", 0.2
                )
            expected_runtime_scores = step.get("expected_runtime_scores", {})
            assert isinstance(expected_runtime_scores, dict)
            for name in expected_runtime_scores:
                server.command(f"scoreboard players get {name} bs.__tasks", 0.2)
            if step.get("expect_tasks_storage_clean"):
                server.command("data get storage bs:__tasks", 0.2)
            if step.get("expect_frames_empty"):
                server.command("data get storage bs:__frames frames", 0.2)
            time.sleep(0.3)
            segment = server.lines[start:]
            step_scores, payloads, step_failures = validate_segment(
                step, segment, objective
            )
            scores.update(step_scores)
            step_results.append(
                {
                    "name": step["name"],
                    "scores": step_scores,
                    "runtime_failures": payloads,
                    "ok": not step_failures,
                }
            )
            for failure in step_failures:
                failures.append(f"{step['name']}: {failure}")
        exit_code = server.close()
    except Exception:
        server.close()
        raise

    for line in server.lines:
        if any(marker in line for marker in ERROR_MARKERS):
            message = f"server reported an error: {line.rstrip()}"
            if message not in failures:
                failures.append(message)
    expected_total: list[str] = []
    for step in steps:
        expected_total.extend(str(item) for item in step.get("expected_failures", []))
    actual_total = runtime_failure_payloads(server.lines)
    if actual_total != expected_total:
        failures.append(
            f"total runtime failures: expected {expected_total!r}, got {actual_total!r}"
        )
    if exit_code != 0:
        failures.append(f"server exited with code {exit_code}")
    result: dict[str, object] = {
        "version": version,
        "suite": suite_name,
        "java": java,
        "server_jar": str(server_jar),
        "pack_digest": digest,
        "pack_files": file_count,
        "scores": scores,
        "steps": step_results,
        "runtime_failures": actual_total,
        "log": str(log_path),
        "exit_code": exit_code,
        "ok": not failures,
    }
    if failures:
        result["failures"] = failures
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--version", default="1.20.1", help="Minecraft version or `all`"
    )
    parser.add_argument("--all", action="store_true", help="Run all target versions")
    parser.add_argument("--java", help="Java executable; auto-detected when omitted")
    parser.add_argument(
        "--server-jar", help="Server jar; defaults to the cached jar for the version"
    )
    parser.add_argument(
        "--suite",
        default="values",
        choices=[*SUITES, "all"],
        help="Probe suite to run or `all`",
    )
    parser.add_argument(
        "--source", help="Override the values suite source"
    )
    parser.add_argument("--bsc", default=str(REPO / "target" / "debug" / "bsc"))
    parser.add_argument("--work-dir", help="Run directory under .cache/backslash")
    args = parser.parse_args()

    versions = VERSIONS if args.all or args.version == "all" else [args.version]
    if any(version not in VERSIONS for version in versions):
        parser.error(f"unsupported version; choose one of {', '.join(VERSIONS)}")
    if len(versions) > 1 and args.server_jar:
        parser.error("--server-jar can only be used with one version")
    suites = list(SUITES) if args.suite == "all" else [args.suite]
    if args.source and suites != ["values"]:
        parser.error("--source can only be used with the values suite")

    failed = False
    for version in versions:
        for suite in suites:
            if args.work_dir:
                if suites == ["values"]:
                    work_dir = str(pathlib.Path(args.work_dir) / version)
                else:
                    work_dir = str(
                        pathlib.Path(args.work_dir) / f"{version}-{suite}"
                    )
            else:
                work_dir = str(
                    REPO / ".cache" / "backslash" / "probe" / f"{version}-{suite}"
                )
            run_args = argparse.Namespace(**vars(args))
            run_args.work_dir = work_dir
            try:
                result = run_one(run_args, version, suite)
            except Exception as error:
                result = {
                    "version": version,
                    "suite": suite,
                    "ok": False,
                    "error": str(error),
                }
            if not result.get("ok"):
                failed = True
            print(json.dumps(result, ensure_ascii=False))
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
