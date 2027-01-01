#!/usr/bin/env bash
set -euo pipefail

# Verifies that a compiled Rill-Wine runner originates from our pinned WineHQ
# source build, NOT from system /usr/bin/wine.

INSTALL_DIR="${1:?Usage: $0 <build/install/rill-wine-...>}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="${INSTALL_DIR}/rill-build-manifest.json"
SYSTEM_WINE="$(command -v wine || true)"

if [[ ! -d "${INSTALL_DIR}" ]]; then
  echo "ERROR: Install directory not found: ${INSTALL_DIR}" >&2
  exit 1
fi

if [[ "${INSTALL_DIR}" == /usr/* ]]; then
  echo "ERROR: Refusing system prefix ${INSTALL_DIR}; Rill-Wine must live in a versioned dev dir." >&2
  exit 1
fi

[[ -x "${INSTALL_DIR}/bin/wine" ]] || { echo "ERROR: Missing ${INSTALL_DIR}/bin/wine" >&2; exit 1; }
[[ -x "${INSTALL_DIR}/bin/wineserver" ]] || { echo "ERROR: Missing ${INSTALL_DIR}/bin/wineserver" >&2; exit 1; }
[[ -f "${MANIFEST}" ]] || { echo "ERROR: Missing provenance manifest ${MANIFEST}" >&2; exit 1; }

WINE_BIN="$(realpath "${INSTALL_DIR}/bin/wine")"
if [[ -n "${SYSTEM_WINE}" && "${WINE_BIN}" == "$(realpath "${SYSTEM_WINE}")" ]]; then
  echo "ERROR: ${WINE_BIN} resolves to system Wine!" >&2
  exit 1
fi

python3 - "${REPO_ROOT}/upstream.json" "${MANIFEST}" "${INSTALL_DIR}" <<'PY'
import hashlib, json, sys
from pathlib import Path

upstream = json.load(open(sys.argv[1]))["upstream"]
manifest = json.load(open(sys.argv[2]))
install_dir = Path(sys.argv[3])

def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()

errors = []
if manifest.get("upstream_commit") != upstream["pinned_commit"]:
    errors.append(
        f"upstream_commit mismatch: build={manifest.get('upstream_commit')} pinned={upstream['pinned_commit']}"
    )
if sha256(install_dir / "bin" / "wine") != manifest["binaries"]["wine_sha256"]:
    errors.append("bin/wine SHA-256 does not match build manifest")
if sha256(install_dir / "bin" / "wineserver") != manifest["binaries"]["wineserver_sha256"]:
    errors.append("bin/wineserver SHA-256 does not match build manifest")

# Verify recorded modified/key DLL digests when present (schema_version >= 2)
for rel, expected_sha in manifest.get("dll_sha256", {}).items():
    p = install_dir / rel
    if not p.is_file():
        errors.append(f"recorded DLL missing: {rel}")
    elif sha256(p) != expected_sha:
        errors.append(f"DLL SHA-256 mismatch for {rel}")

# Check new WoW64 layout
for rel in (
    "lib/wine/x86_64-unix/ntdll.so",
    "lib/wine/x86_64-windows/ntdll.dll",
    "lib/wine/i386-windows/ntdll.dll",
    "lib/wine/x86_64-windows/winewayland.drv",
    "lib/wine/i386-windows/winewayland.drv",
):
    if not (install_dir / rel).is_file():
        errors.append(f"missing expected WoW64 artifact: {rel}")

if errors:
    print("VERIFICATION FAILED:", file=sys.stderr)
    for e in errors:
        print(f"  - {e}", file=sys.stderr)
    sys.exit(1)

print(f"VERIFICATION OK: {install_dir}")
print(f"  profile:         {manifest['profile']}")
print(f"  upstream_tag:    {manifest['upstream_tag']}")
print(f"  upstream_commit: {manifest['upstream_commit']}")
print(f"  diff_sha256:     {manifest['source_diff_sha256']}")
print(f"  wine_sha256:     {manifest['binaries']['wine_sha256']}")
PY
