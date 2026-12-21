"""Run the Phase 1 runtime-value carrier probe on an unmodified server.

The probe builds `probe_values.bsl` for a selected backend version, boots the
matching vanilla server jar from the local cache, runs the probe function, and
checks the scoreboard observations plus the absence of pack or command errors.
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
}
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


def validate(lines: list[str]) -> tuple[dict[str, int], list[str]]:
    failures: list[str] = []
    for line in lines:
        if any(marker in line for marker in ERROR_MARKERS):
            failures.append(f"server reported an error: {line.rstrip()}")
    scores = read_scores(lines, "bsc.probe")
    for name, expected in EXPECTED_SCORES.items():
        actual = scores.get(name)
        if actual != expected:
            failures.append(f"#{name}: expected {expected}, got {actual!r}")
    return scores, failures


def run_one(args: argparse.Namespace, version: str) -> dict[str, object]:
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

    source = pathlib.Path(args.source).resolve()
    build = subprocess.run(
        [
            args.bsc,
            "build",
            str(source),
            "--backend",
            version,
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
    try:
        server.wait_for("Done (", 180)
        time.sleep(0.5)
        server.command("function probe:main", 0.5)
        for name in EXPECTED_SCORES:
            server.command(f"scoreboard players get #{name} bsc.probe", 0.2)
        time.sleep(0.2)
        exit_code = server.close()
    except Exception:
        server.close()
        raise

    scores, failures = validate(server.lines)
    if exit_code != 0:
        failures.append(f"server exited with code {exit_code}")
    result: dict[str, object] = {
        "version": version,
        "java": java,
        "server_jar": str(server_jar),
        "pack_digest": digest,
        "pack_files": file_count,
        "scores": scores,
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
        "--source", default=str(REPO / "tests" / "probes" / "probe_values.bsl")
    )
    parser.add_argument("--bsc", default=str(REPO / "target" / "debug" / "bsc"))
    parser.add_argument("--work-dir", help="Run directory under .cache/backslash")
    args = parser.parse_args()

    versions = VERSIONS if args.all or args.version == "all" else [args.version]
    if any(version not in VERSIONS for version in versions):
        parser.error(f"unsupported version; choose one of {', '.join(VERSIONS)}")
    if len(versions) > 1 and args.server_jar:
        parser.error("--server-jar can only be used with one version")

    failed = False
    for version in versions:
        if args.work_dir:
            work_dir = str(pathlib.Path(args.work_dir) / version)
        else:
            work_dir = str(
                REPO / ".cache" / "backslash" / "probe" / f"{version}-values"
            )
        run_args = argparse.Namespace(**vars(args))
        run_args.work_dir = work_dir
        try:
            result = run_one(run_args, version)
        except Exception as error:
            result = {"version": version, "ok": False, "error": str(error)}
        if not result.get("ok"):
            failed = True
        print(json.dumps(result, ensure_ascii=False))
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
