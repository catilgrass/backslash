#!/usr/bin/env python3
"""Serve the repository over HTTP on 0.0.0.0:8000 with Python's built-in server."""

import subprocess
import sys
from pathlib import Path


def main() -> int:
    repository = Path(__file__).resolve().parents[4]
    return subprocess.call(
        [
            sys.executable,
            "-m",
            "http.server",
            "8000",
            "--bind",
            "0.0.0.0",
            "--directory",
            str(repository),
        ]
    )


if __name__ == "__main__":
    raise SystemExit(main())
