"""Version interface for the bsc workspace."""

from __future__ import annotations

import re
from pathlib import Path

VERSION_FILES = ("Cargo.toml", "Cargo.lock")


def get_version(root: Path) -> str | None:
    """Return the version from `[workspace.package]` in the root Cargo.toml."""
    manifest = root / "Cargo.toml"
    if not manifest.is_file():
        return None
    section = ""
    for line in manifest.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
            continue
        if section != "[workspace.package]":
            continue
        match = re.match(r'^version\s*=\s*"([^"]+)"\s*(?:#.*)?$', stripped)
        if match:
            return match.group(1)
    return None


def set_version(root: Path, version: str) -> None:
    """Write the workspace version and update the workspace entries in Cargo.lock."""
    manifest_path = root / "Cargo.toml"
    manifest = manifest_path.read_text(encoding="utf-8")
    lines = manifest.splitlines(keepends=True)
    section = ""
    replaced = False
    updated: list[str] = []
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
        elif section == "[workspace.package]" and not replaced:
            match = re.match(r'^(\s*version\s*=\s*)"[^"]*"(.*)$', line, flags=re.DOTALL)
            if match:
                line = f'{match.group(1)}"{version}"{match.group(2)}'
                replaced = True
        updated.append(line)
    if not replaced:
        raise RuntimeError("[workspace.package] has no version in Cargo.toml")
    manifest_path.write_text("".join(updated), encoding="utf-8")

    members = workspace_members(manifest)
    package_names = {package_name(root, member) for member in members}
    lock_path = root / "Cargo.lock"
    if lock_path.is_file():
        lock = lock_path.read_text(encoding="utf-8")
        lock_path.write_text(update_lock(lock, package_names, version), encoding="utf-8")


def workspace_members(manifest: str) -> list[str]:
    match = re.search(
        r"(?ms)^\[workspace\].*?^\s*members\s*=\s*\[(.*?)\]",
        manifest,
    )
    if not match:
        raise RuntimeError("[workspace] has no members list in Cargo.toml")
    return re.findall(r'"([^"]+)"', match.group(1))


def package_name(root: Path, member: str) -> str:
    manifest = (root / member / "Cargo.toml").read_text(encoding="utf-8")
    section = ""
    for line in manifest.splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
            continue
        if section == "[package]":
            match = re.match(r'^name\s*=\s*"([^"]+)"$', stripped)
            if match:
                return match.group(1)
    raise RuntimeError(f"{member}/Cargo.toml has no package name")


def update_lock(lock: str, package_names: set[str], version: str) -> str:
    blocks = lock.split("[[package]]")
    for index in range(1, len(blocks)):
        block = blocks[index]
        name = re.search(r'(?m)^name = "([^"]+)"$', block)
        if name is None or name.group(1) not in package_names:
            continue
        blocks[index] = re.sub(
            r'(?m)^version = "[^"]*"$',
            lambda _: f'version = "{version}"',
            block,
            count=1,
        )
    return "[[package]]".join(blocks)
