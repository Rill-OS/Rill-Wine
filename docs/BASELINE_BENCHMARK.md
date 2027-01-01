# Unmodified Wine Baseline Benchmark

Raw JSON records:
- Initial baseline: [`benchmarks/results/wine-11.23-baseline.json`](../benchmarks/results/wine-11.23-baseline.json)
- Extended 32-bit/64-bit, Wayland GUI, RSS & GPU telemetry baseline: [`benchmarks/results/wine-11.23-extended-baseline.json`](../benchmarks/results/wine-11.23-extended-baseline.json)
- Host GPU/Vulkan inventory: [`benchmarks/results/host-hardware.json`](../benchmarks/results/host-hardware.json)

## Environment

| Property | Value |
| --- | --- |
| Wine Version | `wine-11.23` (`/usr/bin/wine`, unmodified Arch package matching official WineHQ tag `wine-11.23`) |
| Kernel | `7.3.10-arch1-1` |
| CPU | `12th Gen Intel(R) Core(TM) i5-12450H` (12 threads) |
| Synchronization | `/dev/ntsync` present |
| Wayland / X11 | `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:0`, `winewayland.drv` present |
| Discrete GPU | NVIDIA GeForce RTX 3050 Laptop GPU (`580.196.07`, 4096 MiB VRAM, Vulkan `1.4.312` via `nvidia_icd.json`) |
| Integrated GPU | Intel UHD Graphics (ADL GT2, `i915`, OpenGL `4.6` via Mesa `26.3.3`; no Intel Vulkan ICD) |
| Prefix Isolation | Temporary `win64` prefix with `WINEDEBUG=-all` and `WINEDLLOVERRIDES="mscoree,mshtml="` |

## Initial Baseline Results (`benchmark-baseline.sh`)

| Metric | Min (ms) | Median (ms) | Mean (ms) | Max (ms) |
| --- | ---: | ---: | ---: | ---: |
| Cold prefix init (`wineboot --init`) | — | 3512.09 | — | — |
| Warm prefix update (`wineboot --update`) | — | 2405.79 | — | — |
| `cmd.exe /c exit` (5 iterations) | 96.24 | 109.22 | 109.36 | 121.31 |
| `reg.exe query` (5 iterations) | 68.21 | 70.78 | 72.11 | 78.09 |
| Native Wayland probe (`DISPLAY="" cmd /c exit`) | — | 104.55 | — | — |

## Extended 64-bit vs 32-bit (WoW64) & Wayland Results (`benchmark-extended.sh`)

Cold prefix init during extended run: **11144.69 ms**.

| Workload (5 iterations, steady-state wineserver) | Min (ms) | Median (ms) | Mean (ms) | Max (ms) | Peak RSS Median (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `x64` `system32\cmd.exe /c exit` | 37.29 | 38.75 | 38.77 | 40.64 | 22896 |
| `x64` `system32\reg.exe query` | 9.59 | 10.52 | 10.44 | 11.19 | 17624 |
| `WoW64` `syswow64\cmd.exe /c exit` | 78.33 | 83.79 | 85.24 | 93.15 | 22800 |
| `WoW64` `syswow64\reg.exe query` | 49.61 | 56.36 | 57.77 | 64.25 | 22424 |
| Native Wayland `x64` `cmd.exe /c exit` | 38.70 | 39.93 | 40.26 | 42.38 | 22872 |
| Native Wayland `WoW64` `cmd.exe /c exit` | 87.33 | 88.31 | 89.06 | 91.40 | 22584 |

### GUI Smoke Probes (1.5s liveness check)

| Probe | Result | Notes |
| --- | --- | --- |
| `x11_notepad_x64` (`DISPLAY=:0`) | **PASS** (stayed alive ≥ 1500 ms) | Terminated cleanly after probe |
| `wayland_notepad_x64` (`DISPLAY=""`, `WAYLAND_DISPLAY=wayland-1`) | **FAIL** (`exit_code=1` in rapid benchmark run) | In isolated `WINEDEBUG=+err` reproduction (`timeout 4`), `notepad.exe` stayed alive (`RC=124`) while logging `err:waylanddrv:wayland_process_init Wayland compositor doesn't support xdg_toplevel_icon_manager_v1` and `MESA-EGL: warning: pci id for fd ...: 10de:25a2, driver (null)` / `egl: failed to create dri2 screen`. |

### GPU Telemetry (`nvidia-smi` around benchmark run)

- **Before**: `24 MiB` used / `3748 MiB` free / `4096 MiB` total, `0 %` util, `52 °C`, `P3`
- **After**: `13 MiB` used / `3758 MiB` free / `4096 MiB` total, `0 %` util, `51 °C`, `P8`

### D3D9 / D3D11 / D3D12 Capability Audit

- Present in `wine-11.23`: `wined3d.dll` (x86_64 & i386), `d3d9.dll`, `d3d11.dll`, `d3d12.dll`, `dxgi.dll`.
- **Not installed**: `DXVK`, `vkd3d-proton`, and redistributable Windows 3D benchmark executables. Rendered FPS, frame-time percentiles, and compositor menu/popup/fullscreen pixel checks are **explicitly marked not measured** rather than fabricated.

## Key Findings

1. **WoW64 overhead is substantial on short-lived processes**: `syswow64\reg.exe query` is **5.36× slower** (`56.36 ms` vs `10.52 ms`) and `syswow64\cmd.exe /c exit` is **2.16× slower** (`83.79 ms` vs `38.75 ms`) than native 64-bit equivalents, with similar peak RSS (~22 MiB).
2. **Native Wayland console latency matches X11**, within ~1–4 ms across both `x64` and `WoW64`.
3. **Native Wayland GUI gap identified**: `notepad.exe` failed immediately (`exit_code=1`) under `DISPLAY=""` on `wayland-1` (Hyprland) while succeeding on X11/XWayland. Once `mingw-w64` is installed to compile our pinned `wine-11.23` tree, the first candidate patch evaluated should target this reproducible native Wayland GUI failure (after verifying root cause against `winewayland.drv`).
4. **Equal priority**: Both professional desktop apps (CAD, creative suites, rich text, Wintab32, Direct2D/WIC, Wayland GUI) and gaming workloads (Vulkan, shared GPU resources, DXGI, audio latency) remain equally weighted in candidate selection.
