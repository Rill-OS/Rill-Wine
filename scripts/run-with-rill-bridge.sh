#!/usr/bin/env bash
set -euo pipefail

# Runs a Wine runner through Rill-Bridge with its full existing sandbox
# (bwrap + systemd-run --user --scope) and SHA-256 plugin approval enforcement.
# NEVER passes --no-sandbox or --no-scope.

RILL_BRIDGE_ROOT="${RILL_BRIDGE_ROOT:-/home/aloo/rill/Rill-Bridge}"
RILL_BRIDGE_BIN="${RILL_BRIDGE_BIN:-${RILL_BRIDGE_ROOT}/target/debug/rill-bridge}"
PLUGIN_MANIFEST="${RILL_BRIDGE_ROOT}/crates/rill-plugin-wine/plugin.toml"
PLUGIN_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rill-wine-plugin.XXXXXX")"
RUNNER_BIN="${1:-/home/aloo/rill/Rill-Wine/build/install/rill-wine-11.23-baseline/bin/wine}"
APP_ID="${2:-rill-wine-smoke}"
APP_EXE="${3:-}"

cleanup() {
  rm -rf "${PLUGIN_DIR}"
}
trap cleanup EXIT

if [[ ! -x "${RILL_BRIDGE_BIN}" ]]; then
  echo "ERROR: rill-bridge binary not found at ${RILL_BRIDGE_BIN}" >&2
  exit 1
fi
if [[ ! -x "${RUNNER_BIN}" ]]; then
  echo "ERROR: Wine runner not found at ${RUNNER_BIN}" >&2
  exit 1
fi
if [[ ! -f "${PLUGIN_MANIFEST}" ]]; then
  echo "ERROR: Wine plugin manifest not found at ${PLUGIN_MANIFEST}" >&2
  exit 1
fi

# Stage plugin directory matching plugin.toml entrypoint (bin/rill-plugin-wine)
mkdir -p "${PLUGIN_DIR}/bin"
cp -f "${RILL_BRIDGE_ROOT}/target/debug/rill-plugin-wine" "${PLUGIN_DIR}/bin/rill-plugin-wine"
cp -f "${PLUGIN_MANIFEST}" "${PLUGIN_DIR}/plugin.toml"
chmod 755 "${PLUGIN_DIR}/bin/rill-plugin-wine"

echo "=== Rill-Bridge Sandboxed Wine Launch ==="
echo "Runner:  ${RUNNER_BIN} ($("${RUNNER_BIN}" --version))"
echo "Bridge:  ${RILL_BRIDGE_BIN}"
echo "Sandbox: bwrap + systemd-run --user --scope (enforced)"

# Approve plugin binary digest & requested permissions in SQLite registry
"${RILL_BRIDGE_BIN}" plugin approve "${PLUGIN_DIR}/plugin.toml" \
  --plugin-dir "${PLUGIN_DIR}" \
  --allow-runner "${RUNNER_BIN}"

if [[ -n "${APP_EXE}" ]]; then
  "${RILL_BRIDGE_BIN}" import "${APP_EXE}" --id "${APP_ID}" --skip-env || true
  "${RILL_BRIDGE_BIN}" launch "${APP_ID}" \
    --manifest "${PLUGIN_DIR}/plugin.toml" \
    --plugin-dir "${PLUGIN_DIR}" \
    --allow-runner "${RUNNER_BIN}" \
    --wine-runner "${RUNNER_BIN}" \
    --disable-mono-gecko
else
  "${RILL_BRIDGE_BIN}" doctor --json
fi
