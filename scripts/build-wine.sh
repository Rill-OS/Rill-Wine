#!/usr/bin/env bash
set -euo pipefail

# Compiles pinned WineHQ source with new WoW64 support (--enable-archs=i386,x86_64)
# into a versioned Rill-Wine development directory under build/install/.
# NEVER installs into /usr or replaces system Wine.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UPSTREAM_DIR="${REPO_ROOT}/.cache/upstream/wine"
PROFILE="${1:-baseline}" # e.g. baseline, patched-<id>

read -r PINNED_TAG PINNED_COMMIT TARBALL_SHA256 < <(
  python3 -c '
import json, sys
d = json.load(open(sys.argv[1]))["upstream"]
print(d["pinned_tag"], d["pinned_commit"], d.get("release_tarball", {}).get("sha256", ""))
' "${REPO_ROOT}/upstream.json"
)

BUILD_DIR="${REPO_ROOT}/build/obj-${PROFILE}-${PINNED_TAG}"
INSTALL_DIR="${REPO_ROOT}/build/install/rill-${PINNED_TAG}-${PROFILE}"
MANIFEST_PATH="${INSTALL_DIR}/rill-build-manifest.json"
JOBS="${JOBS:-$(nproc)}"

REQUIRED_TOOLS=(
  gcc g++ make bison flex pkg-config python3
  x86_64-w64-mingw32-gcc i686-w64-mingw32-gcc
)

MISSING=()
for tool in "${REQUIRED_TOOLS[@]}"; do
  if ! command -v "${tool}" >/dev/null 2>&1; then
    MISSING+=("${tool}")
  fi
done

if [[ ! -f /usr/include/vulkan/vulkan.h ]]; then
  MISSING+=("vulkan-headers (/usr/include/vulkan/vulkan.h)")
fi

if (( ${#MISSING[@]} > 0 )); then
  echo "ERROR: Missing required WoW64 Wine build dependencies:" >&2
  for m in "${MISSING[@]}"; do
    echo "  - ${m}" >&2
  done
  echo "" >&2
  echo "On Arch Linux, install with:" >&2
  echo "  sudo pacman -S --needed mingw-w64-gcc mingw-w64-binutils mingw-w64-headers mingw-w64-crt mingw-w64-winpthreads vulkan-headers" >&2
  exit 2
fi

if [[ ! -d "${UPSTREAM_DIR}/.git" ]]; then
  echo "ERROR: Upstream source missing at ${UPSTREAM_DIR}. Run ./scripts/fetch-upstream.sh first." >&2
  exit 1
fi

ACTUAL_COMMIT="$(git -C "${UPSTREAM_DIR}" rev-parse HEAD)"
ORIGIN_KIND="git"
if [[ "${ACTUAL_COMMIT}" != "${PINNED_COMMIT}" ]]; then
  TARBALL_PATH="${REPO_ROOT}/.cache/upstream/${PINNED_TAG}.tar.xz"
  EXPECTED_VER="Wine version ${PINNED_TAG#wine-}"
  ACTUAL_VER="$(cat "${UPSTREAM_DIR}/VERSION" 2>/dev/null || true)"
  if [[ -f "${TARBALL_PATH}" && -n "${TARBALL_SHA256}" && "${ACTUAL_VER}" == "${EXPECTED_VER}" ]]; then
    ACTUAL_TAR_SHA="$(sha256sum "${TARBALL_PATH}" | awk '{print $1}')"
    if [[ "${ACTUAL_TAR_SHA}" == "${TARBALL_SHA256}" ]]; then
      ORIGIN_KIND="official-tarball"
      ACTUAL_COMMIT="${PINNED_COMMIT}"
    else
      echo "ERROR: Tarball SHA-256 mismatch: got ${ACTUAL_TAR_SHA}, expected ${TARBALL_SHA256}." >&2
      exit 1
    fi
  else
    echo "ERROR: Upstream checkout is at ${ACTUAL_COMMIT}, expected ${PINNED_COMMIT} (or verified ${PINNED_TAG}.tar.xz)." >&2
    exit 1
  fi
fi

mkdir -p "${BUILD_DIR}" "${INSTALL_DIR}"

echo "=== Building Rill-Wine (${PROFILE}) from ${PINNED_TAG} (${ACTUAL_COMMIT}, origin=${ORIGIN_KIND}) ==="
echo "Build dir:   ${BUILD_DIR}"
echo "Install dir: ${INSTALL_DIR}"
echo "Jobs:        ${JOBS}"

(
  cd "${BUILD_DIR}"
  "${UPSTREAM_DIR}/configure" \
    --prefix="${INSTALL_DIR}" \
    --enable-archs=i386,x86_64 \
    --with-wayland \
    --with-x \
    --with-vulkan \
    --with-pulse \
    --with-alsa \
    --with-gstreamer \
    --with-freetype \
    --with-fontconfig \
    --with-gnutls \
    --disable-tests

  make -j"${JOBS}"
  make install
)

# Record build provenance manifest (including modified/key DLL SHA-256 digests)
DIFF_HASH="$(git -C "${UPSTREAM_DIR}" diff | sha256sum | awk '{print $1}')"
WINE_SHA256="$(sha256sum "${INSTALL_DIR}/bin/wine" | awk '{print $1}')"
WINESERVER_SHA256="$(sha256sum "${INSTALL_DIR}/bin/wineserver" | awk '{print $1}')"

python3 - "${MANIFEST_PATH}" "${PROFILE}" "${PINNED_TAG}" "${ACTUAL_COMMIT}" \
  "${DIFF_HASH}" "${INSTALL_DIR}" "${WINE_SHA256}" "${WINESERVER_SHA256}" <<'PY'
import datetime, hashlib, json, sys
from pathlib import Path

out, profile, tag, commit, diff_hash, install_dir, wine_sha, server_sha = sys.argv[1:]
root = Path(install_dir)

def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()

tracked_dlls = {}
for rel in (
    "lib/wine/x86_64-unix/ntdll.so",
    "lib/wine/x86_64-windows/ntdll.dll",
    "lib/wine/i386-windows/ntdll.dll",
    "lib/wine/x86_64-windows/gdiplus.dll",
    "lib/wine/i386-windows/gdiplus.dll",
    "lib/wine/x86_64-windows/winewayland.drv",
    "lib/wine/i386-windows/winewayland.drv",
    "lib/wine/x86_64-windows/wined3d.dll",
    "lib/wine/i386-windows/wined3d.dll",
):
    p = root / rel
    if p.is_file():
        tracked_dlls[rel] = sha256(p)

payload = {
    "schema_version": 2,
    "built_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "profile": profile,
    "upstream_tag": tag,
    "upstream_commit": commit,
    "wow64_mode": "new-wow64 (--enable-archs=i386,x86_64)",
    "source_diff_sha256": diff_hash,
    "install_dir": install_dir,
    "binaries": {
        "wine_sha256": wine_sha,
        "wineserver_sha256": server_sha,
    },
    "dll_sha256": tracked_dlls,
}
with open(out, "w", encoding="utf-8") as fh:
    json.dump(payload, fh, indent=2)
    fh.write("\n")
PY

echo "Build complete and provenance written to ${MANIFEST_PATH}"
