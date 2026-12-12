#!/usr/bin/env python3
"""Regenerate assets/provenance/asset-manifest.json from assets/original.

Every item records the upstream commit its bytes were copied at. An item whose
sha256 is unchanged keeps the commit it was recorded with; a changed or new
item is stamped with upstream.lock's `source_commit` (the commit the
upstream/Diablo4Companion submodule is checked out at; falls back to
`last_reviewed_commit`) and must be byte-identical to the submodule file it
maps to. The script refuses to write anything otherwise.
"""
from pathlib import Path
import hashlib
import json
import re
import subprocess
import sys
import zipfile

UPSTREAM_LICENSE = "MIT"
SUBMODULE = Path("upstream") / "Diablo4Companion"


def sha256_hex(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read_upstream_lock(root: Path) -> dict:
    lock_path = root / "upstream.lock"
    values: dict[str, str] = {}
    for line in lock_path.read_text().splitlines():
        match = re.match(r'^([a-z_]+)\s*=\s*"(.*)"\s*$', line.strip())
        if match:
            values[match.group(1)] = match.group(2)
    return values


def source_bytes(root: Path, source_path: str) -> bytes:
    """The bytes of `source_path` in the submodule checkout (`a.zip::member`
    reads the archive member)."""
    if "::" in source_path:
        archive, member = source_path.split("::", 1)
        with zipfile.ZipFile(root / SUBMODULE / archive) as handle:
            return handle.read(member)
    return (root / SUBMODULE / source_path).read_bytes()


def submodule_head(root: Path) -> str:
    result = subprocess.run(
        ["git", "-C", str(root / SUBMODULE), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0 or not (root / SUBMODULE / ".git").exists():
        return "NOT_INITIALIZED"
    return result.stdout.strip()


def source_path_for(destination: str) -> str:
    prefix = "assets/original/"
    assert destination.startswith(prefix), destination
    rel = destination[len(prefix) :]

    if rel.startswith("data/"):
        return f"D4Companion/Data/{rel[len('data/'):]}"

    if rel.startswith("images/"):
        return f"D4Companion/Images/{rel[len('images/'):]}"

    if rel == "systempresets/systempresets.json":
        return "downloads/systempresets/systempresets.json"

    if rel.startswith("systempresets/zips/") and rel.endswith(".zip"):
        return f"downloads/systempresets/{Path(rel).name}"

    if rel.startswith("systempresets/"):
        parts = Path(rel).parts
        if len(parts) >= 3:
            preset = parts[1]
            member = Path(*parts[1:]).as_posix()
            return f"downloads/systempresets/{preset}.zip::{member}"

    raise ValueError(f"unsupported asset path for provenance mapping: {destination}")


def main() -> None:
    root = Path.cwd()
    upstream = read_upstream_lock(root)
    source_commit = upstream.get("source_commit", upstream["last_reviewed_commit"])
    source_release = upstream.get("source_release", upstream["last_reviewed_release"])

    head = submodule_head(root)
    if head != source_commit:
        sys.exit(
            f"update_asset_manifest: {SUBMODULE} is at {head}, but upstream.lock "
            f"source_commit is {source_commit}; check the submodule out at "
            "source_commit before stamping copied assets"
        )

    asset_root = root / "assets" / "original"
    out = root / "assets" / "provenance" / "asset-manifest.json"
    existing = json.loads(out.read_text()) if out.exists() else {}
    recorded = {
        item["destination_path"]: item for item in existing.get("items", [])
    }

    items = []
    mismatches = []
    for path in sorted(asset_root.rglob("*")):
        if not path.is_file() or path.name == ".gitkeep":
            continue
        rel = path.relative_to(root).as_posix()
        if rel == "assets/original/asset-manifest.json":
            continue
        source_path = source_path_for(rel)
        sha256 = sha256_hex(path)
        previous = recorded.get(rel)
        if (
            previous is not None
            and previous.get("sha256") == sha256
            and previous.get("source_path") == source_path
        ):
            upstream_commit = previous["upstream_commit"]
        else:
            upstream_commit = source_commit
            try:
                matches = source_bytes(root, source_path) == path.read_bytes()
            except (OSError, KeyError, zipfile.BadZipFile) as error:
                matches = False
                print(f"{rel}: cannot read {source_path}: {error}", file=sys.stderr)
            if not matches:
                mismatches.append(f"{rel} differs from {SUBMODULE}/{source_path}")
        items.append(
            {
                "destination_path": rel,
                "source_path": source_path,
                "upstream_commit": upstream_commit,
                "sha256": sha256,
                "license": UPSTREAM_LICENSE,
            }
        )
    if mismatches:
        for line in mismatches:
            print(f"update_asset_manifest: {line}", file=sys.stderr)
        sys.exit(
            f"update_asset_manifest: {len(mismatches)} changed asset(s) are not "
            f"byte-identical to source_commit {source_commit}; nothing written"
        )

    payload = {
        "schema_version": 2,
        "upstream": {
            "url": upstream["url"],
            "branch": upstream["branch"],
            "last_reviewed_commit": upstream["last_reviewed_commit"],
            "last_reviewed_release": upstream["last_reviewed_release"],
            "source_commit": source_commit,
            "source_release": source_release,
        },
        "items": items,
    }
    for key, value in existing.items():
        if key not in payload:
            payload[key] = value
    out.write_text(json.dumps(payload, indent=2) + "\n")
    print(out)


if __name__ == "__main__":
    main()
