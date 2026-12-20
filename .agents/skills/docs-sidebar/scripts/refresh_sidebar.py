#!/usr/bin/env python3
"""Regenerate res/web/docs/_sidebar.md from the pages under res/web/docs/pages."""

from __future__ import annotations

import re
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[4]
DOCS_ROOT = REPO_ROOT / "res" / "web" / "docs"
PAGES_ROOT = DOCS_ROOT / "pages"
SIDEBAR_PATH = DOCS_ROOT / "_sidebar.md"


def natural_key(text: str) -> list[object]:
    return [
        int(part) if part.isdigit() else part.lower()
        for part in re.split(r"(\d+)", text)
    ]


def read_title(md_path: Path) -> str:
    for line in md_path.read_text(encoding="utf-8").splitlines():
        match = re.match(r"^#\s+(.+?)\s*$", line)
        if match:
            title = match.group(1)
            title = re.sub(r"`([^`]+)`", r"\1", title)
            title = re.sub(r"(\*\*|__|\*|_)", "", title)
            return title.strip()
    name = re.sub(r"^\d+[-_]", "", md_path.stem)
    return name.replace("-", " ").replace("_", " ").title()


def display_name(directory: Path) -> str:
    name_file = directory / ".name"
    if name_file.is_file():
        text = name_file.read_text(encoding="utf-8").strip()
        if text:
            return text
    return directory.name.replace("-", " ").replace("_", " ").title()


def link_for(md_path: Path) -> str:
    return md_path.relative_to(DOCS_ROOT).with_suffix("").as_posix()


def collect_files(directory: Path) -> list[Path]:
    return sorted(
        (p for p in directory.iterdir() if p.is_file() and p.suffix == ".md"),
        key=lambda p: natural_key(p.name),
    )


def collect_dirs(directory: Path) -> list[Path]:
    return sorted(
        (p for p in directory.iterdir() if p.is_dir()),
        key=lambda p: natural_key(display_name(p)),
    )


def emit_dir(directory: Path, depth: int, lines: list[str]) -> None:
    indent = "  " * depth
    for md in collect_files(directory):
        lines.append(f"{indent}* [{read_title(md)}]({link_for(md)})")
    for sub in collect_dirs(directory):
        lines.append(f"{indent}* {display_name(sub)}")
        emit_dir(sub, depth + 1, lines)


def main() -> int:
    if not PAGES_ROOT.is_dir():
        print(f"error: {PAGES_ROOT} does not exist")
        return 1

    lines: list[str] = []
    readme = DOCS_ROOT / "README.md"
    if readme.is_file():
        lines.append(f"- [{read_title(readme)}](README)")

    for md in collect_files(PAGES_ROOT):
        lines.append(f"* [{read_title(md)}]({link_for(md)})")

    for sub in collect_dirs(PAGES_ROOT):
        lines.append(f"* {display_name(sub)}")
        emit_dir(sub, 1, lines)

    SIDEBAR_PATH.write_text("\n".join(lines) + "\n", encoding="utf-8")
    relative = SIDEBAR_PATH.relative_to(REPO_ROOT).as_posix()
    print(f"Updated {relative} ({len(lines)} entries)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
