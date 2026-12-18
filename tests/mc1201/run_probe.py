"""Run the v0.1 state-machine probe against an unmodified Minecraft 1.20.1 server.

This is an integration probe, not a golden test. The server jar and Java runtime
are supplied by the caller; no binary server artifact is stored in the repository.
"""

import argparse
import json
import pathlib
import queue
import re
import shutil
import socket
import subprocess
import threading
import time


REPO = pathlib.Path(__file__).resolve().parents[2]
OBJECTIVE = "bs.probe.state"


def require_count(lines: list[str], needle: str, expected: int) -> None:
    actual = sum(needle in line for line in lines)
    if actual != expected:
        raise AssertionError(f"expected {expected} occurrences of {needle!r}, found {actual}")


def player_values(lines: list[str], player: str) -> list[int]:
    pattern = re.compile(rf"#{re.escape(player)} has (\d+) \[bs\.probe\.state\]")
    return [
        int(match.group(1))
        for line in lines
        if (match := pattern.search(line)) is not None
    ]


def validate_probe(lines: list[str]) -> list[dict[str, int]]:
    """Checks the console observations from the fixed probe script."""
    require_count(lines, "Found new data pack file/bsc-probe", 1)
    require_count(lines, "from function 'probe:main'", 3)
    require_count(lines, "Function 'probe:main' returned 0", 1)
    require_count(lines, "#main.state has 1 [bs.probe.state]", 2)
    require_count(lines, "#main.state has 0 [bs.probe.state]", 5)
    require_count(lines, "#started has 1 [bs.probe.state]", 2)
    require_count(lines, "#started has 2 [bs.probe.state]", 1)
    require_count(lines, "#started has 3 [bs.probe.state]", 1)
    require_count(lines, "#resumed has 7 [bs.probe.state]", 2)
    require_count(lines, "#resumed; none is set", 1)
    require_count(lines, "#started; none is set", 1)
    require_count(lines, "Reloading!", 1)
    for line in lines:
        if any(marker in line for marker in ("Failed to load", "Failed to parse", "Unknown or incomplete command")):
            raise AssertionError(f"server reported a pack/command failure: {line.rstrip()}")
    starts = player_values(lines, "start_tick")
    dues = player_values(lines, "main.due")
    resumed_ticks = player_values(lines, "resumed_tick")
    due_at_resume = player_values(lines, "due_at_resume")
    if not (len(starts) == len(dues) == len(resumed_ticks) == len(due_at_resume) == 3):
        raise AssertionError(
            "expected three sampled wait cycles, got "
            f"{len(starts)} starts, {len(dues)} due, {len(resumed_ticks)} resumed, "
            f"{len(due_at_resume)} dueAtResume"
        )
    cycles: list[dict[str, int]] = []
    for index, (start, due, resumed, due_at_resume_value) in enumerate(
        zip(starts, dues, resumed_ticks, due_at_resume)
    ):
        if due - start != 40:
            raise AssertionError(
                f"cycle {index + 1}: due ({due}) minus start ({start}) is {due - start}, expected 40"
            )
        if resumed != due:
            raise AssertionError(
                f"cycle {index + 1}: resumed at {resumed}, expected first eligible tick {due}"
            )
        if due_at_resume_value != due:
            raise AssertionError(
                f"cycle {index + 1}: due captured at resume was {due_at_resume_value}, expected {due}"
            )
        cycles.append(
            {
                "startTick": start,
                "due": due,
                "resumedTick": resumed,
                "dueAtResume": due_at_resume_value,
                "elapsed": resumed - start,
            }
        )
    return cycles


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

    def command(self, command: str, settle: float = 0.4) -> None:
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


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--java", required=True)
    parser.add_argument("--server-jar", required=True)
    parser.add_argument("--bsc", default=str(REPO / "target" / "debug" / "bsc.exe"))
    parser.add_argument("--work-dir", default=str(REPO / ".cache" / "backslash" / "probe" / "m1-run"))
    args = parser.parse_args()

    work = pathlib.Path(args.work_dir).resolve()
    assert work.is_relative_to((REPO / ".cache").resolve()), f"work dir must be under {REPO / '.cache'}"
    if work.exists():
        shutil.rmtree(work)
    server_dir = work / "server"
    pack_dir = server_dir / "world" / "datapacks" / "bsc-probe"
    pack_dir.mkdir(parents=True)

    source = REPO / "tests" / "mc1201" / "probe_state.bsl"
    build = subprocess.run(
        [args.bsc, "build", str(source), "--out", str(pack_dir)],
        text=True,
        capture_output=True,
        timeout=60,
        check=False,
    )
    if build.returncode != 0:
        print(build.stdout)
        print(build.stderr)
        raise SystemExit(f"bsc build failed: {build.returncode}")

    (server_dir / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    (server_dir / "server.properties").write_text(
        "\n".join([
            "online-mode=false",
            f"server-port={free_port()}",
            "server-ip=127.0.0.1",
            "level-name=world",
            "level-seed=1201",
            "view-distance=2",
            "simulation-distance=2",
            "max-tick-time=-1",
            "difficulty=peaceful",
            "enable-status=false",
            "enable-rcon=false",
            "spawn-protection=0",
            "",
        ]),
        encoding="utf-8",
    )

    log_path = work / "server.log"
    server = Server(
        [args.java, "-Xms512M", "-Xmx1G", "-jar", str(pathlib.Path(args.server_jar).resolve()), "nogui"],
        server_dir,
        log_path,
    )
    try:
        server.wait_for("Done (", 180)
        time.sleep(1.0)

        def query(player: str) -> None:
            server.command(f"scoreboard players get {player} {OBJECTIVE}", 0.25)

        query("#main.state")
        query("#started")
        server.command("function probe:main", 0.3)
        query("#main.due")
        query("#start_tick")
        query("#main.state")
        query("#started")
        query("#resumed")
        server.command("function probe:main", 0.3)
        query("#main.state")
        query("#started")
        time.sleep(3.0)
        query("#main.state")
        query("#resumed")
        query("#resumed_tick")
        query("#due_at_resume")
        server.command("function probe:main", 0.3)
        query("#main.due")
        query("#start_tick")
        query("#started")
        time.sleep(3.0)
        query("#main.state")
        query("#resumed_tick")
        query("#due_at_resume")
        server.command("reload", 2.0)
        query("#main.state")
        server.command("function probe:main", 0.3)
        query("#main.due")
        query("#start_tick")
        query("#started")
        time.sleep(3.0)
        query("#main.state")
        query("#resumed")
        query("#resumed_tick")
        query("#due_at_resume")
        exit_code = server.close()
    except Exception:
        server.close()
        raise

    try:
        cycles = validate_probe(server.lines)
    except AssertionError as error:
        print(f"probe validation failed: {error}")
        return 1
    interesting = [
        line.rstrip()
        for line in server.lines
        if any(
            marker in line
            for marker in (
                "has 0 [bs.probe.state]",
                "has 1 [bs.probe.state]",
                "has 2 [bs.probe.state]",
                "has 3 [bs.probe.state]",
                "has 7 [bs.probe.state]",
                "none is set",
                "from function 'probe:main'",
                "returned 0",
                "Reloading!",
                "Done (",
            )
        )
    ]
    print("\n".join(interesting))
    print(
        json.dumps(
            {
                "exit_code": exit_code,
                "log": str(log_path),
                "lines": len(server.lines),
                "cycles": cycles,
            }
        )
    )
    return 0 if exit_code == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
