# Graphics Compatibility & Real RTX 3050 Benchmarks

Manifest: [`graphics/components.json`](../graphics/components.json) · Fetch script: [`scripts/fetch-graphics-components.sh`](../scripts/fetch-graphics-components.sh)
Benchmark source: [`benchmarks/d3d11_render_bench.c`](../benchmarks/d3d11_render_bench.c) · Raw JSON: [`benchmarks/results/d3d11-dxvk-comparative.json`](../benchmarks/results/d3d11-dxvk-comparative.json)

## Upstream Components Reused (Zero Custom D3D Translators)

| Component | Version | Role | License | SHA-256 |
| --- | --- | --- | --- | --- |
| **DXVK** | `v3.2.1` | Direct3D 8/9/10/11 → Vulkan | `Zlib` | `18798917339c189a6b310f7f72a52fb85bbffc3b2c947b7934b5d271e522405c` |
| **VKD3D-Proton** | `v3.2` | Direct3D 12 → Vulkan | `LGPL-2.1-or-later` | `48c7bec7ce0846d045d97998a66a9d1a34bc7643ef6dae75a3cb81e810d08d9b` |
| **DXVK-NVAPI** | `v0.9.3` | NVIDIA NVAPI / Reflex / DLSS bridge | `MIT` | `284033c38e463ba31d40466d650d0c411df6f64bbf8ed3d19c9ca0cadf31dfd3` |
| **WineD3D** | `wine-11.23` | Compatibility fallback | `LGPL-2.1-or-later` | Built from pinned WineHQ `wine-11.23` |
| **NTSync** | Linux `7.3.10` | Kernel NT synchronization (`/dev/ntsync`) | GPL-2.0 (kernel) | Host-provided |
| **UMU** | `/usr/bin/umu-run` | Optional GE-Proton launcher | GPL-3.0 | Host-provided |

All graphics DLLs are stored once under `.cache/graphics/<id>/<version>/` and projected via symlinks (zero per-app binary duplication, no Steam required).

## Real Direct3D 11 Graphical Benchmark (`1280×720`, 300 Frames, 32-Tap Animated Pixel Shader)

Host GPU: **NVIDIA GeForce RTX 3050 Laptop GPU** (`0x10de:0x25a2`, driver `580.196.07`, `4096 MiB` VRAM, Vulkan `1.4.312` via `nvidia_icd.json`).

| Profile | Adapter Reported | VRAM (MiB) | Avg FPS | 1% Low FPS | P50 (ms) | P95 (ms) | P99 (ms) | Total (ms) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| WineHQ `11.23` (WineD3D, XWayland) | `Intel(R) HD Graphics 4000` (`0x8086:0x0162`) | `1536` | `630.33` | **`223.15`** | `1.084` | `3.749` | **`4.481`** | `475.94` |
| WineHQ `11.23` + DXVK `3.2.1` (XWayland) | `NVIDIA GeForce RTX 3050 Laptop GPU` | **`4064`** | `777.31` | `135.82` | `0.638` | **`3.167`** | `7.363` | `385.94` |
| **Rill-Wine stripped + DXVK `3.2.1` (XWayland)** | `NVIDIA GeForce RTX 3050 Laptop GPU` | **`4064`** | **`826.76`** | `147.92` | **`0.616`** | `4.382` | `6.760` | **`362.86`** |
| Rill-Wine stripped + DXVK `3.2.1` (Native Wayland) | `NVIDIA GeForce RTX 3050 Laptop GPU` | **`4064`** | `555.24` | `97.85` | `1.216` | `3.336` | `10.220` | `540.31` |

### Key Verified Findings

1. **Real RTX 3050 execution confirmed**: D3D9 via DXVK reported exact `vendor=0x10de device=0x25a2` (`NVIDIA GeForce RTX 3050 Laptop GPU`), and DXGI reported `4064 MiB` dedicated VRAM. By contrast, WineD3D fell back to `0x8086:0x0162` and logged `MESA-EGL: egl: failed to create dri2 screen`.
2. **Throughput vs 1% low trade-off**: Rill-Wine stripped + DXVK delivered **+31.2% higher average FPS** (`826.76` vs `630.33`) and **−43.2% lower median frame time** (`0.616 ms` vs `1.084 ms`), while WineD3D had tighter **1% lows** on this short 300-frame run because DXVK recreated the swapchain under Hyprland tiling (`VK_SUBOPTIMAL_KHR` / `VK_ERROR_OUT_OF_DATE_KHR`).
3. **Native Wayland works end-to-end with DXVK** (`555.24 FPS`), though ~33% slower than XWayland on this host and logging `readMonitorEdidFromKey: Failed to get EDID reg key size`.
4. **DXGI vendor ID spoof note**: DXVK defaults to reporting `0x1002:0x73df` on DXGI while reporting the real `NVIDIA GeForce RTX 3050 Laptop GPU` description (and true `0x10de:0x25a2` on D3D9).

## D3D9 / D3D11 / D3D12 Init Probe Comparison

| API | WineD3D (`11.23`) | DXVK `3.2.1` + VKD3D-Proton `3.2` (Rill-Wine stripped, XWayland) |
| --- | ---: | ---: |
| `D3D9` init | `26.46 ms` | **`7.59 ms`** (`0x10de:0x25a2`) |
| `D3D11` init | **`38.83 ms`** | `177.59 ms` (Vulkan device + pipeline init) |
| `D3D12` init | **`185.59 ms`** | `494.11 ms` (VKD3D-Proton init) |

## Sustained D3D11 v2 Benchmark (`1000` Frames × 3 Trials, Real GPU Timestamps)

Raw JSON: [`benchmarks/results/d3d11-v2-sustained.json`](../benchmarks/results/d3d11-v2-sustained.json) (`rill-wine-11.23-stripped`, 30 warmup frames, all `HRESULT`s checked, `PRESENT_FAILURES=0`, `PRESENT_OCCLUDED=0`, `MAP_FAILURES=0`, `GPU_DISJOINT=0` across all 9,000 frames).

1% low FPS is computed as the **mean of the slowest 1% of frames** (10 frames per 1,000-frame trial).

| Profile | Trial | Avg FPS | 1% Low FPS | P50 (ms) | P95 (ms) | P99 (ms) | `GPU_TOTAL_MS` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| WineD3D (XWayland) | 1 | `656.92` | `181.17` | `1.114` | `3.564` | `4.057` | `1543.29` |
| WineD3D (XWayland) | 2 | `697.84` | **`229.68`** | `1.065` | `3.229` | **`3.889`** | `1454.25` |
| WineD3D (XWayland) | 3 | `674.20` | `207.31` | `1.117` | `3.249` | `3.896` | `1507.43` |
| DXVK `3.2.1` (XWayland) | 1 | `766.45` | `62.49` | `0.641` | `3.663` | `9.362` | `1342.76` |
| DXVK `3.2.1` (XWayland) | 2 | `841.60` | `82.93` | `0.649` | `3.238` | `5.509` | `1238.94` |
| DXVK `3.2.1` (XWayland) | 3 | **`946.25`** | `88.45` | **`0.630`** | **`2.694`** | `5.495` | **`1098.48`** |
| DXVK `3.2.1` (Native Wayland) | 1 | `587.18` | `66.61` | `1.278` | `4.465` | `9.387` | `1725.40` |
| DXVK `3.2.1` (Native Wayland) | 2 | `643.53` | `75.88` | `1.157` | `3.613` | `6.701` | `1579.02` |
| DXVK `3.2.1` (Native Wayland) | 3 | `659.05` | `72.50` | `1.283` | `3.328` | `5.789` | `1537.11` |

## Remaining Limitations (Honest Status)

- **GE-Proton via UMU**: `/usr/bin/umu-run` is present, but a GE-Proton runtime download + shared commercial game/pro-app workload benchmark has not yet been executed.
- **DXVK-NVAPI**: Downloaded and SHA-256 verified (`v0.9.3`), but not yet benchmarked with an NVAPI-dependent application.
- **Rill-Bridge OverlayFS lock lifetime**: `spawn_launch_plan_with_overlays` is wired and tested in `rill-bridge-plugin-host`, while holding `OverlayLock` inside the child waiter thread for the full app lifetime across daemon restarts remains a follow-up refinement.
- **Hardware video acceleration**: `vainfo` is not installed on the host; VA-API/NVDEC/NVENC paths have not yet been benchmarked.
