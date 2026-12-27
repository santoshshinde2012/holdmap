#!/usr/bin/env python3
"""Verify the Linux notification zbus 6 backport, published snapshot and Cargo resolution.

Requires Python 3.11+ and Cargo. Locked metadata resolution may fetch dependencies;
the check does not build the desktop or send a notification.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib


PROVENANCE_SHA256 = "d02cda69f433d718e1e34c173cc37c88aea60b9b8fc7e22ac2bf0cb0b19c9a70"
ARCHIVE_SHA256 = "14a226bfb8189ec4ab2c1936e66330ad06c44d9f6c54a674338208491dee177f"
UPSTREAM_COMMIT = "8c588be430d803019702f401e80b7cd5f1949aea"
PATCH_SHA256 = "0cbcb3afd583e67154735414ed41a26173aed3ff42c5474e99e21d4c6ad0b9f3"
PATCHED_FILES = ("Cargo.toml", "Cargo.toml.orig", "src/desktop.rs")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def reverse_file_patch(source, patch_lines):
    """Reverse one file's unified diff without external patch utilities."""
    require(len(patch_lines) >= 2 and patch_lines[0].startswith("--- a/")
            and patch_lines[1].startswith("+++ b/"),
            "notification patch must name the reviewed file")
    source_lines = source.decode().splitlines(keepends=True)
    restored = []
    position = 0
    index = 2
    hunks = 0
    while index < len(patch_lines):
        match = re.fullmatch(r"@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(?:.*)?\n",
                             patch_lines[index])
        require(match is not None, "unexpected notification patch hunk")
        old_start, old_count, new_start, new_count = match.groups()
        old_start, new_start = int(old_start) - 1, int(new_start) - 1
        old_count = int(old_count) if old_count is not None else 1
        new_count = int(new_count) if new_count is not None else 1
        require(position <= new_start <= len(source_lines), "notification patch hunks overlap")
        restored.extend(source_lines[position:new_start])
        require(len(restored) == old_start, "notification patch original offset changed")
        before, after = [], []
        index += 1
        while index < len(patch_lines) and not patch_lines[index].startswith("@@ "):
            line = patch_lines[index]
            if line.startswith("\\"):
                index += 1
                continue
            require(line[:1] in (" ", "+", "-"), "unexpected notification patch content")
            if line[0] in " -":
                before.append(line[1:])
            if line[0] in " +":
                after.append(line[1:])
            index += 1
        require(len(before) == old_count and len(after) == new_count,
                "notification patch line count changed")
        require(source_lines[new_start:new_start + new_count] == after,
                "notification patch does not match the audited source")
        restored.extend(before)
        position = new_start + new_count
        hunks += 1
    require(hunks > 0, "notification patch must contain the reviewed zbus 6 changes")
    restored.extend(source_lines[position:])
    return "".join(restored).encode()


def split_patch(patch_bytes):
    lines = patch_bytes.decode().splitlines(keepends=True)
    files = {}
    current = None
    body = []
    for line in lines:
        if line.startswith("--- a/"):
            if current is not None:
                files[current] = body
            current = line[len("--- a/") :].rstrip("\n")
            body = [line]
            continue
        require(current is not None, "notification patch must start with a file header")
        body.append(line)
    if current is not None:
        files[current] = body
    require(tuple(files) == PATCHED_FILES, "only the reviewed notification files may differ from upstream")
    return files


def verify(root):
    vendor = root / "vendor/tauri-plugin-notification"
    require(vendor.is_dir() and not vendor.is_symlink(),
            "vendor/tauri-plugin-notification must be a real directory")
    provenance_bytes = (root / "vendor/tauri-plugin-notification-provenance.json").read_bytes()
    require(digest(provenance_bytes) == PROVENANCE_SHA256,
            "notification provenance changed; review the snapshot, patch and verifier together")
    provenance = json.loads(provenance_bytes)
    require(provenance["package"] == "tauri-plugin-notification" and provenance["version"] == "2.8.1",
            "tauri-plugin-notification must retain its truthful published version")
    require(provenance["archive_sha256"] == ARCHIVE_SHA256
            and provenance["upstream_commit"] == UPSTREAM_COMMIT
            and provenance["advisory"] == "RUSTSEC-2026-0724"
            and provenance["patched_zbus"] == "6.9.0",
            "unexpected notification upstream snapshot or advisory target")
    require(tuple(provenance["patched_files"]) == PATCHED_FILES,
            "only the reviewed notification files may differ from upstream")
    upstream, patched = provenance["upstream_files"], provenance["patched_files"]
    files = {}
    for path in vendor.rglob("*"):
        require(not path.is_symlink(), f"vendored source cannot contain symlinks: {path!s}")
        if path.is_file():
            files[path.relative_to(vendor).as_posix()] = path
        else:
            require(path.is_dir(), f"unexpected vendored source entry: {path!s}")
    require(files.keys() == upstream.keys(),
            "vendored notification file set changed; keep build output outside the snapshot")
    for name, expected in upstream.items():
        require(digest(files[name].read_bytes()) == patched.get(name, expected),
                f"vendored notification source changed: {name!r}")
    patch_bytes = (root / "vendor/tauri-plugin-notification-zbus6.patch").read_bytes()
    require(digest(patch_bytes) == PATCH_SHA256 == provenance["patch_sha256"],
            "reviewed notification diff changed")
    for name, patch_lines in split_patch(patch_bytes).items():
        original = reverse_file_patch(files[name].read_bytes(), patch_lines)
        require(digest(original) == upstream[name],
                f"notification backport must reverse exactly to the published {name}")

    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    require(manifest["patch"]["crates-io"]["tauri-plugin-notification"]
            == {"path": "vendor/tauri-plugin-notification"},
            "Cargo must use the audited local notification override")
    require("vendor/tauri-plugin-notification" in manifest["workspace"].get("exclude", []),
            "vendored notification code must stay outside the first-party workspace")
    crate = tomllib.loads((vendor / "Cargo.toml").read_text())
    require(crate["package"]["name"] == "tauri-plugin-notification"
            and crate["package"]["version"] == "2.8.1"
            and crate["package"]["license"] == "Apache-2.0 OR MIT",
            "keep the published notification package identity and license")
    locked = tomllib.loads((root / "Cargo.lock").read_text())
    packages = [package for package in locked["package"] if package["name"] == "tauri-plugin-notification"]
    require(len(packages) == 1 and packages[0]["version"] == "2.8.1" and "source" not in packages[0],
            "Cargo.lock must contain only the local notification 2.8.1 backport")
    zbus = [package for package in locked["package"] if package["name"] == "zbus"]
    require(zbus and all(tuple(int(part) for part in package["version"].split(".")) >= (6, 9, 0)
                        for package in zbus),
            "Cargo.lock must not retain an unpatched zbus release")

    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1",
         "--manifest-path", str(root / "Cargo.toml")],
        cwd=root, capture_output=True, text=True, timeout=180, check=False,
    )
    require(result.returncode == 0, f"locked Cargo metadata failed: {result.stderr[-2000:]!r}")
    metadata = json.loads(result.stdout)
    resolved = [package for package in metadata["packages"] if package["name"] == "tauri-plugin-notification"]
    require(len(resolved) == 1, "Cargo resolved another tauri-plugin-notification copy")
    package = resolved[0]
    require(package["version"] == "2.8.1" and package["source"] is None
            and Path(package["manifest_path"]).resolve() == (vendor / "Cargo.toml").resolve(),
            "Cargo resolution bypassed the verified notification source")
    require(package["id"] not in metadata["workspace_members"],
            "vendored notification code is not a workspace member")
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    desktop = [candidate for candidate in metadata["packages"] if candidate["name"] == "holdmap-desktop"]
    require(len(desktop) == 1, "expected the native desktop package")
    require(any(dep["name"] == "tauri_plugin_notification" and dep["pkg"] == package["id"]
                for dep in nodes[desktop[0]["id"]]["deps"]),
            "the desktop crate does not consume the verified notification source")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args()
    try:
        verify(args.root.resolve())
    except (OSError, ValueError, KeyError, StopIteration, subprocess.TimeoutExpired) as error:
        print(f"notification backport verification failed: {str(error)!r}", file=sys.stderr)
        return 1
    print("tauri-plugin-notification 2.8.1 published snapshot, zbus 6.9 diff, licenses, lockfile and desktop resolution verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
