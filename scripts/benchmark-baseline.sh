#!/usr/bin/env bash
set -euo pipefail

# Runs a reproducible, isolated baseline benchmark against unmodified Wine.
# Never touches ~/.wine; creates and cleans up a temporary WINEPREFIX.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WINE_BIN="${WINE_BIN:-$(command -v wine)}"
WINESERVER_BIN="${WINESERVER_BIN:-$(command -v wineserver)}"
ITERATIONS="${ITERATIONS:-5}"
OUT_JSON="${1:-${REPO_ROOT}/benchmarks/results/wine-baseline.json}"

TMP_PREFIX="$(mktemp -d "${TMPDIR:-/tmp}/rill-wine-bench.XXXXXX")"
cleanup() {
  WINEPREFIX="${TMP_PREFIX}" "${WINESERVER_BIN}" -k 2>/dev/null || true
  rm -rf "${TMP_PREFIX}"
}
trap cleanup EXIT

mkdir -p "$(dirname "${OUT_JSON}")"

export WINEPREFIX="${TMP_PREFIX}"
export WINEDEBUG="-all"
export WINEARCH="win64"
export WINEDLLOVERRIDES="mscoree,mshtml="

WINE_VERSION="$("${WINE_BIN}" --version)"
KERNEL_VERSION="$(uname -r)"
CPU_MODEL="$(awk -F: '/model name/ {gsub(/^ +/, "", $2); print $2; exit}' /proc/cpuinfo)"
CPU_CORES="$(nproc)"
NTSYNC_AVAILABLE="false"
[[ -e /dev/ntsync ]] && NTSYNC_AVAILABLE="true"
WAYLAND_DRV="false"
[[ -f /usr/lib/wine/x86_64-windows/winewayland.drv ]] && WAYLAND_DRV="true"

now_ms() {
  python3 -c 'import time; print(f"{time.perf_counter() * 1000:.2f}")'
}

measure_cmd() {
  local label="$1"
  shift
  local start end
  start="$(now_ms)"
  "$@" >/dev/null 2>&1
  end="$(now_ms)"
  python3 -c "print(f'{float(${end}) - float(${start}):.2f}')"
}

echo "=== Rill-Wine Baseline Benchmark ==="
echo "Wine:   ${WINE_VERSION} (${WINE_BIN})"
echo "Kernel: ${KERNEL_VERSION} | ntsync: ${NTSYNC_AVAILABLE} | wayland.drv: ${WAYLAND_DRV}"
echo "Prefix: ${TMP_PREFIX} (temporary)"

# 1. Cold prefix initialization (wineboot --init)
COLD_BOOT_MS="$(measure_cmd "cold_boot" "${WINE_BIN}" wineboot --init)"
"${WINESERVER_BIN}" -w

# 2. Warm prefix update (wineboot --update)
WARM_BOOT_MS="$(measure_cmd "warm_boot" "${WINE_BIN}" wineboot --update)"
"${WINESERVER_BIN}" -w

# Keep wineserver alive for low-overhead invocation benchmarks
"${WINE_BIN}" cmd /c exit >/dev/null 2>&1 || true

# 3. Repeated cmd.exe startup latency (ms)
CMD_SAMPLES=()
for _ in $(seq 1 "${ITERATIONS}"); do
  CMD_SAMPLES+=("$(measure_cmd "cmd" "${WINE_BIN}" cmd /c exit)")
done

# 4. Repeated reg.exe query throughput (ms)
REG_SAMPLES=()
for _ in $(seq 1 "${ITERATIONS}"); do
  REG_SAMPLES+=("$(measure_cmd "reg" "${WINE_BIN}" reg query 'HKLM\Software\Microsoft\Windows NT\CurrentVersion' /v ProductName)")
done

# 5. Native Wayland driver probe (headless/non-fatal)
WAYLAND_PROBE_MS="null"
WAYLAND_PROBE_OK="false"
if [[ -n "${WAYLAND_DISPLAY:-}" && "${WAYLAND_DRV}" == "true" ]]; then
  if ms="$(DISPLAY="" measure_cmd "wayland_probe" "${WINE_BIN}" cmd /c exit)"; then
    WAYLAND_PROBE_MS="${ms}"
    WAYLAND_PROBE_OK="true"
  fi
fi

# 6. Collect Vulkan ICD presence
VULKAN_ICDS="$(ls /usr/share/vulkan/icd.d/*.json 2>/dev/null | xargs -r -n1 basename | paste -sd, - || echo "")"

python3 - "${OUT_JSON}" "${WINE_VERSION}" "${WINE_BIN}" "${KERNEL_VERSION}" \
  "${CPU_MODEL}" "${CPU_CORES}" "${NTSYNC_AVAILABLE}" "${WAYLAND_DRV}" \
  "${COLD_BOOT_MS}" "${WARM_BOOT_MS}" "${WAYLAND_PROBE_OK}" "${WAYLAND_PROBE_MS}" \
  "${VULKAN_ICDS}" "${CMD_SAMPLES[*]}" "${REG_SAMPLES[*]}" <<'PY'
import datetime, json, statistics, sys

(
    out_json, wine_ver, wine_bin, kernel, cpu_model, cpu_cores,
    ntsync, wayland_drv, cold_boot, warm_boot, wl_ok, wl_ms,
    vk_icds, cmd_raw, reg_raw,
) = sys.argv[1:]

cmd_vals = [float(x) for x in cmd_raw.split()]
reg_vals = [float(x) for x in reg_raw.split()]

def summarize(vals):
    return {
        "samples_ms": vals,
        "min_ms": round(min(vals), 2),
        "median_ms": round(statistics.median(vals), 2),
        "max_ms": round(max(vals), 2),
        "mean_ms": round(statistics.mean(vals), 2),
    }

payload = {
    "schema_version": 1,
    "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "profile": "unmodified-upstream-baseline",
    "environment": {
        "wine_version": wine_ver,
        "wine_binary": wine_bin,
        "kernel": kernel,
        "cpu_model": cpu_model,
        "cpu_cores": int(cpu_cores),
        "ntsync_device_present": ntsync == "true",
        "winewayland_drv_present": wayland_drv == "true",
        "vulkan_icds": [x for x in vk_icds.split(",") if x],
    },
    "metrics": {
        "cold_prefix_init_ms": float(cold_boot),
        "warm_prefix_update_ms": float(warm_boot),
        "cmd_exit_latency": summarize(cmd_vals),
        "reg_query_latency": summarize(reg_vals),
        "wayland_cmd_probe": {
            "ok": wl_ok == "true",
            "latency_ms": None if wl_ms == "null" else float(wl_ms),
        },
    },
}

with open(out_json, "w", encoding="utf-8") as fh:
    json.dump(payload, fh, indent=2)
    fh.write("\n")

print(json.dumps(payload, indent=2))
PY
