#!/usr/bin/env python3
"""Independent patch-queue manager for Rill-Wine.

Keeps every imported patch separate, validated for provenance/license metadata,
independently checkable, applicable, and revertible against the pinned WineHQ
upstream checkout in .cache/upstream/wine.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SERIES_PATH = REPO_ROOT / "patches" / "series.json"
UPSTREAM_DIR = REPO_ROOT / ".cache" / "upstream" / "wine"

ALLOWED_LICENSES = {
    "LGPL-2.1-or-later",
    "LGPL-2.1-only",
    "LGPL-2.0-or-later",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Zlib",
    "ISC",
    "Apache-2.0",
}

REQUIRED_STATUSES = {"candidate", "active", "reverted", "merged"}
REQUIRED_CATEGORIES = {"desktop", "wayland", "gpu", "multimedia", "pro-software"}
REQUIRED_TRAILERS = (
    "Origin:",
    "License:",
    "Category:",
    "Upstream-Status:",
    "Steam-Runtime-Required:",
)


def load_series() -> dict:
    with SERIES_PATH.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def cmd_list(args: argparse.Namespace) -> int:
    data = load_series()
    patches = data["patches"]
    if args.status:
        patches = [p for p in patches if p["status"] == args.status]
    if args.category:
        patches = [p for p in patches if p["category"] == args.category]

    if not patches:
        print("No matching patches.")
        return 0

    print(f"{'ID':38} {'STATUS':10} {'CATEGORY':13} {'SOURCE':18} LICENSE")
    print("-" * 100)
    for p in patches:
        print(
            f"{p['id']:38} {p['status']:10} {p['category']:13} "
            f"{p['source']:18} {p['license']}"
        )
    return 0


def cmd_validate(_args: argparse.Namespace) -> int:
    data = load_series()
    errors: list[str] = []
    seen_ids: set[str] = set()

    for p in data["patches"]:
        pid = p.get("id", "<missing>")
        if pid in seen_ids:
            errors.append(f"{pid}: duplicate patch id")
        seen_ids.add(pid)

        if p.get("category") not in REQUIRED_CATEGORIES:
            errors.append(f"{pid}: invalid category '{p.get('category')}'")
        if p.get("status") not in REQUIRED_STATUSES:
            errors.append(f"{pid}: invalid status '{p.get('status')}'")
        if p.get("license") not in ALLOWED_LICENSES:
            errors.append(f"{pid}: license '{p.get('license')}' requires review")
        if p.get("steam_runtime_required") is not False:
            errors.append(f"{pid}: steam_runtime_required must be false")

        if p.get("status") == "active":
            rel_path = p.get("path")
            if not rel_path:
                errors.append(f"{pid}: active patch missing 'path'")
                continue
            full_path = REPO_ROOT / rel_path
            if not full_path.is_file():
                errors.append(f"{pid}: patch file not found: {rel_path}")
                continue
            actual_sha = sha256_file(full_path)
            if p.get("sha256") != actual_sha:
                errors.append(
                    f"{pid}: sha256 mismatch (manifest={p.get('sha256')}, actual={actual_sha})"
                )
            header = full_path.read_text(encoding="utf-8", errors="replace")[:4096]
            for trailer in REQUIRED_TRAILERS:
                if trailer not in header:
                    errors.append(f"{pid}: missing provenance trailer '{trailer}'")

        if p.get("status") == "merged" and not p.get("upstream_commit"):
            errors.append(f"{pid}: merged patch must record 'upstream_commit'")

    if errors:
        print("Validation FAILED:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"Validation OK: {len(data['patches'])} entries checked "
        f"(active={sum(1 for p in data['patches'] if p['status'] == 'active')}, "
        f"candidate={sum(1 for p in data['patches'] if p['status'] == 'candidate')})."
    )
    return 0


def _ensure_upstream() -> bool:
    if not (UPSTREAM_DIR / ".git").is_dir():
        print(
            f"ERROR: Upstream checkout missing at {UPSTREAM_DIR}.\n"
            "Run ./scripts/fetch-upstream.sh first.",
            file=sys.stderr,
        )
        return False
    return True


def _select_active(data: dict, patch_id: str | None) -> list[dict]:
    active = [p for p in data["patches"] if p["status"] == "active"]
    if patch_id:
        selected = [p for p in active if p["id"] == patch_id]
        if not selected:
            raise SystemExit(f"ERROR: Active patch '{patch_id}' not found.")
        return selected
    return active


def cmd_check(args: argparse.Namespace) -> int:
    if not _ensure_upstream():
        return 1
    selected = _select_active(load_series(), args.patch_id)
    if not selected:
        print("No active patches to check against upstream (clean baseline).")
        return 0

    rc = 0
    for p in selected:
        patch_file = REPO_ROOT / p["path"]
        res = subprocess.run(
            ["git", "-C", str(UPSTREAM_DIR), "apply", "--check", str(patch_file)],
            capture_output=True,
            text=True,
        )
        if res.returncode == 0:
            print(f"[OK]   {p['id']} ({p['path']})")
        else:
            print(f"[FAIL] {p['id']} ({p['path']})\n{res.stderr.strip()}", file=sys.stderr)
            rc = 1
    return rc


def cmd_apply(args: argparse.Namespace) -> int:
    if not _ensure_upstream():
        return 1
    selected = _select_active(load_series(), args.patch_id)
    if not selected:
        print("No active patches to apply (clean baseline).")
        return 0

    for p in selected:
        patch_file = REPO_ROOT / p["path"]
        subprocess.run(
            ["git", "-C", str(UPSTREAM_DIR), "apply", "--index", str(patch_file)],
            check=True,
        )
        print(f"Applied: {p['id']}")
    return 0


def cmd_revert(args: argparse.Namespace) -> int:
    if not _ensure_upstream():
        return 1
    selected = _select_active(load_series(), args.patch_id)
    if not selected:
        print("No active patches to revert.")
        return 0

    for p in reversed(selected):
        patch_file = REPO_ROOT / p["path"]
        subprocess.run(
            ["git", "-C", str(UPSTREAM_DIR), "apply", "-R", "--index", str(patch_file)],
            check=True,
        )
        print(f"Reverted: {p['id']}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Rill-Wine independent patch-queue manager")
    sub = parser.add_subparsers(dest="command", required=True)

    p_list = sub.add_parser("list", help="List registered patches")
    p_list.add_argument("--status", choices=sorted(REQUIRED_STATUSES))
    p_list.add_argument("--category", choices=sorted(REQUIRED_CATEGORIES))
    p_list.set_defaults(func=cmd_list)

    p_val = sub.add_parser("validate", help="Validate series.json schema, provenance, and SHA-256")
    p_val.set_defaults(func=cmd_validate)

    p_chk = sub.add_parser("check", help="Run git apply --check for active patches")
    p_chk.add_argument("patch_id", nargs="?")
    p_chk.set_defaults(func=cmd_check)

    p_app = sub.add_parser("apply", help="Apply active patch(es) to .cache/upstream/wine")
    p_app.add_argument("patch_id", nargs="?")
    p_app.set_defaults(func=cmd_apply)

    p_rev = sub.add_parser("revert", help="Revert active patch(es) from .cache/upstream/wine")
    p_rev.add_argument("patch_id", nargs="?")
    p_rev.set_defaults(func=cmd_revert)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
