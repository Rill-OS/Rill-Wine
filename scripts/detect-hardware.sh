#!/usr/bin/env bash
set -euo pipefail

# Detects available GPUs, kernel drivers, Vulkan ICDs, OpenGL renderers,
# and host capabilities without installing any drivers blindly.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_JSON="${1:-${REPO_ROOT}/benchmarks/results/host-hardware.json}"
mkdir -p "$(dirname "${OUT_JSON}")"

python3 - "${OUT_JSON}" <<'PY'
import datetime, json, os, platform, shutil, subprocess, sys
from pathlib import Path

def run(cmd):
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
        return res.stdout.strip()
    except Exception:
        return ""

gpus = []
lspci_out = run(["lspci", "-k"])
blocks = lspci_out.split("\n\n") if lspci_out else []
current = None
for line in lspci_out.splitlines():
    if not line.startswith("\t"):
        if any(k in line for k in ("VGA compatible controller", "3D controller", "Display controller")):
            current = {"pci_line": line, "kernel_driver": None, "kernel_modules": None, "subsystem": None}
            gpus.append(current)
        else:
            current = None
    elif current is not None:
        s = line.strip()
        if s.startswith("Subsystem:"):
            current["subsystem"] = s.split(":", 1)[1].strip()
        elif s.startswith("Kernel driver in use:"):
            current["kernel_driver"] = s.split(":", 1)[1].strip()
        elif s.startswith("Kernel modules:"):
            current["kernel_modules"] = s.split(":", 1)[1].strip()

icd_dirs = [Path("/usr/share/vulkan/icd.d"), Path("/etc/vulkan/icd.d")]
vulkan_icds = []
for d in icd_dirs:
    if d.is_dir():
        for p in sorted(d.glob("*.json")):
            vulkan_icds.append(str(p))

vk_summary = run(["vulkaninfo", "--summary"])
vk_devices = []
cur_dev = None
for line in vk_summary.splitlines():
    s = line.strip()
    if s.startswith("GPU") and s.endswith(":"):
        cur_dev = {"id": s[:-1]}
        vk_devices.append(cur_dev)
    elif cur_dev is not None and "=" in s:
        k, v = [x.strip() for x in s.split("=", 1)]
        cur_dev[k] = v

nvidia_smi = None
if shutil.which("nvidia-smi"):
    out = run([
        "nvidia-smi",
        "--query-gpu=name,driver_version,memory.total,memory.used,memory.free,utilization.gpu,temperature.gpu,pstate",
        "--format=csv,noheader,nounits",
    ])
    if out:
        parts = [p.strip() for p in out.splitlines()[0].split(",")]
        if len(parts) == 8:
            nvidia_smi = {
                "name": parts[0],
                "driver_version": parts[1],
                "memory_total_mib": int(parts[2]),
                "memory_used_mib": int(parts[3]),
                "memory_free_mib": int(parts[4]),
                "utilization_gpu_pct": int(parts[5]),
                "temperature_c": int(parts[6]),
                "pstate": parts[7],
            }

glx_renderer = None
glx_version = None
if shutil.which("glxinfo"):
    for line in run(["glxinfo", "-B"]).splitlines():
        s = line.strip()
        if s.startswith("OpenGL renderer string:"):
            glx_renderer = s.split(":", 1)[1].strip()
        elif s.startswith("OpenGL core profile version string:"):
            glx_version = s.split(":", 1)[1].strip()

drm_nodes = sorted(p.name for p in Path("/dev/dri").glob("*")) if Path("/dev/dri").is_dir() else []

payload = {
    "schema_version": 1,
    "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "host": {
        "kernel": platform.release(),
        "machine": platform.machine(),
        "cpu_cores": os.cpu_count(),
        "ntsync_present": Path("/dev/ntsync").exists(),
        "wayland_display": os.environ.get("WAYLAND_DISPLAY"),
        "x11_display": os.environ.get("DISPLAY"),
        "xdg_session_type": os.environ.get("XDG_SESSION_TYPE"),
    },
    "gpus": gpus,
    "drm_nodes": drm_nodes,
    "vulkan": {
        "icds": vulkan_icds,
        "devices": vk_devices,
    },
    "opengl_default": {
        "renderer": glx_renderer,
        "core_version": glx_version,
    },
    "nvidia_smi": nvidia_smi,
}

out_path = Path(sys.argv[1])
out_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
print(json.dumps(payload, indent=2))
PY
