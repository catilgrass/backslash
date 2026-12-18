#!/usr/bin/env python3
"""Forward one fixed repository task to `cargo dev`, preserving arguments, cwd, and exit code."""

import os
import subprocess
import sys


def main() -> int:
    task = os.path.splitext(os.path.basename(__file__))[0]
    return subprocess.call(["cargo", "dev", task, *sys.argv[1:]])


if __name__ == "__main__":
    raise SystemExit(main())
