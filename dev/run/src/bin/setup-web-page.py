#!/usr/bin/env python3
"""Generate the ignored web data for the examples gallery and download page.

Rebuilds two generated directories from the repository state:

- ``res/web/examples/generated/``: example metadata parsed from the ``// ---``
  frontmatter block at the top of every ``examples/*.bsl`` file, plus a copy
  of every source file.
- ``res/web/download/generated/``: release metadata extracted from ``v*`` git
  tags, newest first.

Every example must have a valid frontmatter block with ``name``,
``description``, ``category``, and ``labels`` (a non-empty JSON array of
strings). Parsing fails with a non-zero exit code and a message naming the
offending file when a block is missing or malformed.

The script is idempotent: both generated directories are replaced from
scratch on every run and no timestamps are written.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[4]
EXAMPLES_DIR = REPO_ROOT / "examples"
EXAMPLES_OUT = REPO_ROOT / "res" / "web" / "examples" / "generated"
DOWNLOAD_OUT = REPO_ROOT / "res" / "web" / "download" / "generated"
REPOSITORY = "https://github.com/catilgrass/backslash"

FRONTMATTER_KEYS = ("name", "description", "category", "labels")


class MetadataError(Exception):
    """Raised when an example frontmatter block is missing or malformed."""


def reset_dir(path: Path) -> None:
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)


def write_json(path: Path, data: Any) -> None:
    text = json.dumps(data, indent=2, ensure_ascii=False) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")


def parse_frontmatter(path: Path, text: str) -> dict[str, Any]:
    lines = text.splitlines()
    index = 0
    while index < len(lines) and not lines[index].strip():
        index += 1

    if index >= len(lines) or lines[index].strip() != "// ---":
        raise MetadataError(
            f"{path.name}: missing `// ---` frontmatter block at the top of the file"
        )
    index += 1

    fields: dict[str, str] = {}
    while index < len(lines) and lines[index].strip() != "// ---":
        line_number = index + 1
        raw = lines[index].strip()
        index += 1
        if not raw.startswith("//"):
            raise MetadataError(
                f"{path.name}:{line_number}: expected a `// key: value` frontmatter line"
            )
        line = raw[2:].strip()
        if ":" not in line:
            raise MetadataError(
                f"{path.name}:{line_number}: expected `key: value` in frontmatter"
            )
        key, _, value = line.partition(":")
        key = key.strip()
        value = value.strip()
        if key not in FRONTMATTER_KEYS:
            raise MetadataError(
                f"{path.name}:{line_number}: unknown frontmatter key `{key}`"
            )
        if key in fields:
            raise MetadataError(
                f"{path.name}:{line_number}: duplicate frontmatter key `{key}`"
            )
        fields[key] = value

    if index >= len(lines):
        raise MetadataError(f"{path.name}: unterminated frontmatter block")

    for key in FRONTMATTER_KEYS:
        if not fields.get(key):
            raise MetadataError(f"{path.name}: frontmatter is missing `{key}`")

    try:
        raw_labels = json.loads(fields["labels"])
    except json.JSONDecodeError as error:
        raise MetadataError(
            f"{path.name}: labels must be a JSON array of strings ({error.msg})"
        ) from error

    if not isinstance(raw_labels, list) or not raw_labels:
        raise MetadataError(
            f"{path.name}: labels must be a non-empty JSON array of strings"
        )

    labels: list[str] = []
    for label in raw_labels:
        if not isinstance(label, str) or not label.strip():
            raise MetadataError(f"{path.name}: every label must be a non-empty string")
        labels.append(label.strip())

    return {
        "name": fields["name"],
        "description": fields["description"],
        "category": fields["category"],
        "labels": labels,
    }


def extract_hooks(text: str) -> list[str]:
    hooks: list[str] = []
    for match in re.finditer(r"^hook\s+([A-Za-z_][A-Za-z0-9_.]*)", text, re.M):
        hook = match.group(1)
        if hook not in hooks:
            hooks.append(hook)
    return hooks


def load_examples() -> list[tuple[Path, dict[str, Any]]]:
    entries: list[tuple[Path, dict[str, Any]]] = []
    for path in sorted(EXAMPLES_DIR.glob("*.bsl"), key=lambda p: p.name):
        text = path.read_text(encoding="utf-8")
        metadata = parse_frontmatter(path, text)
        hooks = extract_hooks(text)
        namespace_match = re.search(r"^namespace\s+([A-Za-z0-9_.-]+)\s*;", text, re.M)
        example_id = path.stem
        entries.append(
            (
                path,
                {
                    "id": example_id,
                    "name": metadata["name"],
                    "description": metadata["description"],
                    "category": metadata["category"],
                    "labels": metadata["labels"],
                    "lines": len(text.splitlines()),
                    "namespace": (namespace_match.group(1) if namespace_match else ""),
                    "hooks": hooks,
                    "source": f"generated/sources/{example_id}.bsl",
                },
            )
        )
    return entries


def write_examples(entries: list[tuple[Path, dict[str, Any]]]) -> int:
    reset_dir(EXAMPLES_OUT)
    sources_dir = EXAMPLES_OUT / "sources"
    sources_dir.mkdir()

    examples: list[dict[str, Any]] = []
    for path, example in entries:
        shutil.copyfile(path, sources_dir / f"{example['id']}.bsl")
        examples.append(example)

    write_json(EXAMPLES_OUT / "examples.json", examples)
    return len(examples)


def git(*args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(REPO_ROOT), *args],
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return result.stdout.strip()


def generate_releases() -> int:
    reset_dir(DOWNLOAD_OUT)

    releases: list[dict[str, Any]] = []
    try:
        raw_tags = git("tag", "--list", "v*", "--sort=-v:refname")
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"setup-web-page: cannot read git tags ({error})", file=sys.stderr)
        raw_tags = ""

    for tag in [line.strip() for line in raw_tags.splitlines() if line.strip()]:
        try:
            commit = git("rev-parse", f"{tag}^{{commit}}")
            short_hash = commit[:7]
            date = git("log", "-1", "--format=%cs", commit)
        except (OSError, subprocess.CalledProcessError):
            continue

        releases.append(
            {
                "tag": tag,
                "version": tag[1:] if tag.startswith("v") else tag,
                "hash": short_hash,
                "commit": commit,
                "date": date,
                "releaseUrl": f"{REPOSITORY}/releases/tag/{tag}",
                "sourceUrl": f"{REPOSITORY}/tree/{tag}",
            }
        )

    data = {
        "repository": REPOSITORY,
        "latest": releases[0] if releases else None,
        "releases": releases,
    }
    write_json(DOWNLOAD_OUT / "releases.json", data)
    return len(releases)


def main() -> int:
    try:
        entries = load_examples()
    except MetadataError as error:
        print(f"setup-web-page: error: {error}", file=sys.stderr)
        return 1

    example_count = write_examples(entries)
    release_count = generate_releases()
    print(
        "setup-web-page: wrote "
        f"{EXAMPLES_OUT.relative_to(REPO_ROOT).as_posix()} ({example_count} examples)"
    )
    print(
        "setup-web-page: wrote "
        f"{DOWNLOAD_OUT.relative_to(REPO_ROOT).as_posix()} ({release_count} releases)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
