"""Run the state-machine probe against an unmodified Minecraft 1.20.1 server.

This is an integration probe, not a golden test. The server jar and Java runtime
are supplied by the caller; no binary server artifact is stored in the repository.
"""

import argparse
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
OBJECTIVE = "bs.probe.state"
ERROR_MARKERS = (
    "Failed to load",
    "Failed to parse",
    "Couldn't parse",
    "Unknown or incomplete command",
    "Incorrect argument for command",
    "Invalid NBT",
    "Could not set",
)


def player_values(lines: list[str], player: str) -> list[int]:
    pattern = re.compile(rf"#{re.escape(player)} has (-?\d+) \[bs\.probe\.state\]")
    return [
        int(match.group(1))
        for line in lines
        if (match := pattern.search(line)) is not None
    ]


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

    def query(self, player: str) -> int | None:
        start = len(self.lines)
        self.command(f"scoreboard players get #{player} {OBJECTIVE}", 0.15)
        values = player_values(self.lines[start:], player)
        return values[-1] if values else None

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


def verify_cycle(
    index: int,
    start: int | None,
    due_at_resume: int | None,
    resumed: int | None,
) -> dict[str, int]:
    if None in (start, due_at_resume, resumed):
        raise AssertionError(
            f"cycle {index + 1}: incomplete samples start={start} "
            f"dueAtResume={due_at_resume} resumed={resumed}"
        )
    assert start is not None and due_at_resume is not None and resumed is not None
    if due_at_resume - start != 40:
        raise AssertionError(
            f"cycle {index + 1}: due ({due_at_resume}) minus start ({start}) "
            f"is {due_at_resume - start}, expected 40"
        )
    if resumed != due_at_resume:
        raise AssertionError(
            f"cycle {index + 1}: resumed at {resumed}, expected first eligible tick "
            f"{due_at_resume}"
        )
    return {
        "startTick": start,
        "due": due_at_resume,
        "resumedTick": resumed,
        "dueAtResume": due_at_resume,
        "elapsed": resumed - start,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--java", required=True)
    parser.add_argument("--server-jar", required=True)
    bsc_name = "bsc.exe" if os.name == "nt" else "bsc"
    parser.add_argument("--bsc", default=str(REPO / "target" / "debug" / bsc_name))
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
        [args.bsc, "build", str(source), "-o", str(pack_dir)],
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
    cycles: list[dict[str, int]] = []
    try:
        server.wait_for("Done (", 180)
        time.sleep(1.0)
        server.command(f"scoreboard objectives add {OBJECTIVE} dummy", 0.25)
        if server.query("started") is not None:
            raise AssertionError("main should not start before it is called")

        def start_cycle(expected_started: int) -> tuple[int, int]:
            server.command("function probe:main", 0.3)
            started = server.query("started")
            active = server.query("main_active")
            start_tick = server.query("start_tick")
            if started != expected_started:
                raise AssertionError(
                    f"expected #started={expected_started}, got {started!r}"
                )
            if active != 1:
                raise AssertionError(f"expected #main_active=1 after start, got {active!r}")
            if start_tick is None:
                raise AssertionError("missing #start_tick")
            return start_tick, active

        start_tick, _ = start_cycle(1)
        server.command("function probe:main", 0.3)
        if server.query("started") != 1:
            raise AssertionError("a second main call while active must be ignored")
        if server.query("main_active") != 1:
            raise AssertionError("main should remain active after an ignored second call")
        time.sleep(3.0)
        if server.query("main_active") != 0:
            raise AssertionError("main did not finish after its wait")
        if server.query("resumed") != 7:
            raise AssertionError("main did not run the resumed block")
        cycles.append(
            verify_cycle(
                0,
                start_tick,
                server.query("due_at_resume"),
                server.query("resumed_tick"),
            )
        )

        start_tick, _ = start_cycle(2)
        time.sleep(3.0)
        if server.query("main_active") != 0:
            raise AssertionError("second main cycle did not finish")
        resumed_tick = server.query("resumed_tick")
        due_at_resume = server.query("due_at_resume")
        cycles.append(verify_cycle(1, start_tick, due_at_resume, resumed_tick))

        server.command("reload", 2.0)
        start_tick, _ = start_cycle(3)
        time.sleep(3.0)
        if server.query("main_active") != 0:
            raise AssertionError("third main cycle after reload did not finish")
        resumed_tick = server.query("resumed_tick")
        due_at_resume = server.query("due_at_resume")
        cycles.append(verify_cycle(2, start_tick, due_at_resume, resumed_tick))

        exit_code = server.close()
    except Exception:
        server.close()
        raise

    if sum("Reloading!" in line for line in server.lines) < 1:
        print("probe validation failed: reload did not run")
        return 1
    for line in server.lines:
        if any(marker in line for marker in ERROR_MARKERS):
            print(f"probe validation failed: server reported an error: {line.rstrip()}")
            return 1
    if exit_code != 0:
        print(f"probe validation failed: server exited with {exit_code}")
        return 1
    interesting = [
        line.rstrip()
        for line in server.lines
        if any(
            marker in line
            for marker in (
                f"[{OBJECTIVE}]",
                "none is set",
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
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
