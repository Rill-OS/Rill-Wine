# First Verified Patch Comparison: `staging-gdiplus-performance`

Raw JSON records:
- v2 alternating-order + pixel-exact checksum: [`benchmarks/results/gdiplus-v2-alternating.json`](../benchmarks/results/gdiplus-v2-alternating.json)
- v1 initial comparison: [`benchmarks/results/gdiplus-patch-comparison.json`](../benchmarks/results/gdiplus-patch-comparison.json)
- D3D9/D3D11/D3D12 probe: [`benchmarks/results/d3d-probe-wine-11.23.json`](../benchmarks/results/d3d-probe-wine-11.23.json)

## Patch Provenance

- **ID**: `staging-gdiplus-performance`
- **File**: [`patches/desktop/0001-staging-gdiplus-remove-ceilf-floorf-bilinear.patch`](../patches/desktop/0001-staging-gdiplus-remove-ceilf-floorf-bilinear.patch)
- **Origin**: Wine Staging `v11.23` (`79acd70acd56dc42838d3a4d34fe769dd1a39a0c`)
- **Author**: Dmitry Timoshkov `<dmitry@baikal.ru>`
- **License**: `LGPL-2.1-or-later`
- **SHA-256**: `513cccf90c047b15c01cfd8950734692dc6d5850236621a32b4f5acce0164502`
- **Scope**: 1 file (`dlls/gdiplus/graphics.c`, +12 / −7 lines)
- **Steam Runtime Required**: No

> **Candidate rejected during verification**: `staging-ntdll-apc-performance` (`0001-ntdll-Reuse-old-async-fileio-structures-if-possible.patch`) failed `git apply --check` against WineHQ `wine-11.23` because `alloc_fileio` was refactored upstream. It remains unimported (`status: "candidate"`).

## v2 Benchmark Results (Deterministic Non-Blank Image, Alternating Order, 5 Rounds)

Benchmark source: [`benchmarks/gdiplus_scale_bench.c`](../benchmarks/gdiplus_scale_bench.c)
- Source image: deterministic non-blank ARGB (`512×512`, gradient + XOR blue + checkerboard alpha)
- Output: `1024×1024` `InterpolationModeBilinear`, 20 iterations per round, **alternating baseline/patched order across 5 rounds**
- Every GDI+ API return status checked (`GpStatus == 0`)
- Output pixel buffer verified via 64-bit FNV-1a checksum

| Architecture | Unmodified Baseline Median (ms) | Patched Median (ms) | Speedup | Reduction | Output FNV-1a64 Match |
| --- | ---: | ---: | ---: | ---: | --- |
| `x64` | **865.71** (mean `861.19`) | **701.92** (mean `719.26`) | **1.23×** | **−18.9%** | **EXACT** (`378c4daa11c59a1d`) |
| `x86` (WoW64) | **1999.22** (mean `2184.11`) | **1004.13** (mean `1007.37`) | **1.99×** | **−49.8%** | **EXACT** (`378c4daa11c59a1d`) |

> Note: v1 (blank source image, 3 sequential runs) showed `1.60×` (`x64`) and `2.50×` (`WoW64`). The v2 non-blank alternating-order figures (`1.23×` / `1.99×`) are the authoritative reference.

## D3D9 / D3D11 / D3D12 Host Probe (`wine-11.23`)

Source: [`benchmarks/d3d_probe.c`](../benchmarks/d3d_probe.c)

| API | Status | Timing | Notes |
| --- | --- | --- | --- |
| `DXGI` | **OK** | `1` adapter | `vendor=0x8086 device=0x0162 vram_mib=1536` (`Intel(R) HD Graphics 4000`, WineD3D default) |
| `D3D9` | **OK** | `init_ms=18.48` | `Direct3DCreate9` succeeded |
| `D3D11` | **OK** | `init_ms=31.09`, `clear_200x1280x720_ms=0.04` | Feature level `0xb100` |
| `D3D12` | **OK** | `init_ms=188.79` | `D3D12CreateDevice` succeeded |

## Manifest Verification (Schema v2)

`rill-build-manifest.json` now records SHA-256 checksums for both executables (`bin/wine`, `bin/wineserver`) and key/modified DLLs (`ntdll.so`, `ntdll.dll`, `gdiplus.dll`, `winewayland.drv`, `wined3d.dll` for both `x86_64` and `i386`). Both `rill-wine-11.23-baseline` and `rill-wine-11.23-staging-gdiplus` pass `scripts/verify-build.sh`.
