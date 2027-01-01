#!/usr/bin/env bash
set -euo pipefail

# Downloads and SHA-256 verifies official upstream DXVK, VKD3D-Proton, and
# DXVK-NVAPI releases into a single shared versioned directory (.cache/graphics/).
# Never duplicates DLLs per application or introduces Steam dependencies.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="${REPO_ROOT}/graphics/components.json"
CACHE_ROOT="${REPO_ROOT}/.cache/graphics"
DL_DIR="${CACHE_ROOT}/downloads"

mkdir -p "${DL_DIR}"

python3 - "${MANIFEST}" "${CACHE_ROOT}" "${DL_DIR}" <<'PY'
import hashlib, json, subprocess, sys
from pathlib import Path

manifest = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
cache_root = Path(sys.argv[2])
dl_dir = Path(sys.argv[3])

def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()

for comp in manifest["components"]:
    cid = comp["id"]
    ver = comp["version"].lstrip("v")
    url = comp["url"]
    expected = comp["sha256"]
    fname = url.rsplit("/", 1)[-1]
    archive = dl_dir / fname
    dest = cache_root / cid / comp["version"]

    if not archive.is_file():
        print(f"Downloading {cid} {comp['version']}...")
        subprocess.run(["curl", "-fSL", "-o", str(archive), url], check=True)

    actual = sha256(archive)
    if actual != expected:
        raise SystemExit(f"ERROR: SHA-256 mismatch for {fname}: expected {expected}, got {actual}")

    if not dest.is_dir():
        dest.mkdir(parents=True, exist_ok=True)
        if fname.endswith(".tar.gz"):
            strip = ["--strip-components=1"] if cid != "dxvk-nvapi" else []
            subprocess.run(["tar", "-xzf", str(archive), "-C", str(dest), *strip], check=True)
        elif fname.endswith(".tar.zst"):
            subprocess.run(["tar", "--zstd", "-xf", str(archive), "-C", str(dest), "--strip-components=1"], check=True)
    print(f"[OK] {cid} {comp['version']} -> {dest} (sha256 verified)")
PY
