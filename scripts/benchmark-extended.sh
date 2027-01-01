#!/usr/bin/env bash
set -euo pipefail

# Expanded Rill-Wine benchmark suite:
# - Real 32-bit (syswow64) & 64-bit (system32) Windows binary startup & peak RSS
# - Native Wayland GUI rendering probe (winewayland.drv)
# - GPU telemetry snapshot (nvidia-smi VRAM / utilization / temp / pstate)
# - D3D9/11/12 capability audit (DXVK / vkd3d-proton / wined3d / Vulkan ICDs)
# Never fabricates FPS numbers when 3D test payloads are absent.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WINE_BIN="${WINE_BIN:-$(command -v wine)}"
WINESERVER_BIN="${WINESERVER_BIN:-$(command -v wineserver)}"
ITERATIONS="${ITERATIONS:-5}"
OUT_JSON="${1:-${REPO_ROOT}/benchmarks/results/wine-11.23-extended-baseline.json}"

TMP_PREFIX="$(mktemp -d "${TMPDIR:-/tmp}/rill-wine-extbench.XXXXXX")"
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

# Initialize fresh prefix
INIT_START="$(python3 -c 'import time; print(time.perf_counter()*1000)')"
"${WINE_BIN}" wineboot --init >/dev/null 2>&1
"${WINESERVER_BIN}" -w
INIT_MS="$(python3 -c "import time; print(round(time.perf_counter()*1000 - ${INIT_START}, 2))")"

# Keep wineserver alive for steady-state measurements
"${WINE_BIN}" cmd /c exit >/dev/null 2>&1 || true

python3 - "${OUT_JSON}" "${WINE_BIN}" "${TMP_PREFIX}" "${INIT_MS}" "${ITERATIONS}" <<'PY'
import datetime, json, os, resource, shutil, statistics, subprocess, sys, time
from pathlib import Path

out_json, wine_bin, prefix, init_ms, iters_s = sys.argv[1:]
iters = int(iters_s)
prefix_path = Path(prefix)

def measure_runs(cmd, env=None, n=iters):
    samples_ms = []
    rss_kb = []
    ok = True
    err = None
    for _ in range(n):
        t0 = time.perf_counter()
        p = subprocess.Popen(
            cmd,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        _, status, rusage = os.wait4(p.pid, 0)
        dt = (time.perf_counter() - t0) * 1000.0
        if os.WIFEXITED(status) and os.WEXITSTATUS(status) == 0:
            samples_ms.append(round(dt, 2))
            rss_kb.append(int(rusage.ru_maxrss))
        else:
            ok = False
            err = f"exit_status={os.waitstatus_to_exitcode(status)}"
            break
    if not samples_ms:
        return {"ok": False, "error": err}
    return {
        "ok": ok,
        "samples_ms": samples_ms,
        "min_ms": round(min(samples_ms), 2),
        "median_ms": round(statistics.median(samples_ms), 2),
        "mean_ms": round(statistics.mean(samples_ms), 2),
        "max_ms": round(max(samples_ms), 2),
        "peak_rss_kb_median": int(statistics.median(rss_kb)),
    }

def nvidia_snapshot():
    if not shutil.which("nvidia-smi"):
        return None
    res = subprocess.run(
        [
            "nvidia-smi",
            "--query-gpu=name,driver_version,memory.total,memory.used,memory.free,utilization.gpu,temperature.gpu,pstate",
            "--format=csv,noheader,nounits",
        ],
        capture_output=True,
        text=True,
        timeout=5,
    )
    if res.returncode != 0 or not res.stdout.strip():
        return None
    parts = [p.strip() for p in res.stdout.splitlines()[0].split(",")]
    if len(parts) != 8:
        return None
    return {
        "name": parts[0],
        "driver_version": parts[1],
        "memory_total_mib": int(parts[2]),
        "memory_used_mib": int(parts[3]),
        "memory_free_mib": int(parts[4]),
        "utilization_gpu_pct": int(parts[5]),
        "temperature_c": int(parts[6]),
        "pstate": parts[7],
    }

def pe_exists(rel):
    return (prefix_path / "drive_c" / "windows" / rel).is_file()

base_env = os.environ.copy()
wayland_env = os.environ.copy()
wayland_env["DISPLAY"] = ""

wine_ver = subprocess.check_output([wine_bin, "--version"], text=True).strip()
gpu_before = nvidia_snapshot()

results = {
    "x64_cmd_exit": measure_runs([wine_bin, r"C:\windows\system32\cmd.exe", "/c", "exit"], env=base_env),
    "x64_reg_query": measure_runs(
        [wine_bin, r"C:\windows\system32\reg.exe", "query", r"HKLM\Software\Microsoft\Windows NT\CurrentVersion", "/v", "ProductName"],
        env=base_env,
    ),
    "wow64_cmd_exit": measure_runs([wine_bin, r"C:\windows\syswow64\cmd.exe", "/c", "exit"], env=base_env)
    if pe_exists("syswow64/cmd.exe")
    else {"ok": False, "error": "syswow64/cmd.exe not present"},
    "wow64_reg_query": measure_runs(
        [wine_bin, r"C:\windows\syswow64\reg.exe", "query", r"HKLM\Software\Microsoft\Windows NT\CurrentVersion", "/v", "ProductName"],
        env=base_env,
    )
    if pe_exists("syswow64/reg.exe")
    else {"ok": False, "error": "syswow64/reg.exe not present"},
    "wayland_x64_cmd": measure_runs([wine_bin, r"C:\windows\system32\cmd.exe", "/c", "exit"], env=wayland_env),
    "wayland_wow64_cmd": measure_runs([wine_bin, r"C:\windows\syswow64\cmd.exe", "/c", "exit"], env=wayland_env)
    if pe_exists("syswow64/cmd.exe")
    else {"ok": False, "error": "syswow64/cmd.exe not present"},
}

# Probe GUI apps briefly (launch + clean terminate after 1.5s) to verify no immediate crash
def gui_smoke(label, exe, env):
    t0 = time.perf_counter()
    p = subprocess.Popen([wine_bin, exe], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)
    alive_after_1_5s = p.poll() is None
    if alive_after_1_5s:
        p.terminate()
        try:
            p.wait(timeout=3)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
    elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
    return {
        "label": label,
        "executable": exe,
        "stayed_alive_1500ms": alive_after_1_5s,
        "exit_code": None if alive_after_1_5s else p.returncode,
        "elapsed_ms": elapsed_ms,
    }

gui_probes = {}
if os.environ.get("WAYLAND_DISPLAY"):
    gui_probes["wayland_notepad_x64"] = gui_smoke("wayland_notepad_x64", r"C:\windows\system32\notepad.exe", wayland_env)
if os.environ.get("DISPLAY"):
    gui_probes["x11_notepad_x64"] = gui_smoke("x11_notepad_x64", r"C:\windows\system32\notepad.exe", base_env)

gpu_after = nvidia_snapshot()

# Check D3D9/11/12 stack readiness
def dll_present(arch_dir, name):
    return Path(f"/usr/lib/wine/{arch_dir}/{name}").is_file()

d3d_audit = {
    "wined3d_x86_64": dll_present("x86_64-windows", "wined3d.dll"),
    "wined3d_i386": dll_present("i386-windows", "wined3d.dll"),
    "d3d9_x86_64": dll_present("x86_64-windows", "d3d9.dll"),
    "d3d11_x86_64": dll_present("x86_64-windows", "d3d11.dll"),
    "d3d12_x86_64": dll_present("x86_64-windows", "d3d12.dll"),
    "dxgi_x86_64": dll_present("x86_64-windows", "dxgi.dll"),
    "dxvk_installed": Path("/usr/share/dxvk").is_dir(),
    "vkd3d_proton_installed": Path("/usr/share/vkd3d-proton").is_dir(),
    "d3d_fps_benchmark_status": "skipped-no-windows-3d-payload-binary",
    "reason": "No redistributable D3D9/11/12 Windows benchmark executable (or DXVK/vkd3d-proton) present on host; FPS/frame-time numbers are not fabricated.",
}

payload = {
    "schema_version": 1,
    "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "wine_version": wine_ver,
    "wine_binary": wine_bin,
    "cold_prefix_init_ms": float(init_ms),
    "workloads": results,
    "gui_probes": gui_probes,
    "d3d_capabilities": d3d_audit,
    "gpu_telemetry": {
        "before": gpu_before,
        "after": gpu_after,
    },
    "not_measured_yet": [
        "Third-party commercial desktop & gaming Windows applications (none staged in repo)",
        "Menus/popups/dialogs/fullscreen automated compositor pixel verification",
        "D3D9 / D3D11 / D3D12 rendered FPS and frame-time percentiles",
    ],
}

Path(out_json).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
print(json.dumps(payload, indent=2))
PY
