# First Verified Patch Comparison: `staging-gdiplus-performance`

Raw JSON record: [`benchmarks/results/gdiplus-patch-comparison.json`](../benchmarks/results/gdiplus-patch-comparison.json)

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

## Apples-to-Apples Benchmark Results

Benchmark source: [`benchmarks/gdiplus_scale_bench.c`](../benchmarks/gdiplus_scale_bench.c) (`InterpolationModeBilinear`, `512×512 → 1024×1024`, 20 iterations, 3 runs each).

Both builds originate from the exact same pinned WineHQ `wine-11.23` source compiled with `--enable-archs=i386,x86_64` (new WoW64). Only `dlls/gdiplus/x86_64-windows/gdiplus.dll` and `dlls/gdiplus/i386-windows/gdiplus.dll` differ.

| Architecture | Unmodified Baseline (ms) | Patched (ms) | Speedup | Reduction |
| --- | ---: | ---: | ---: | ---: |
| `x64` | **644** (`644, 644, 595`) | **402** (`402, 402, 402`) | **1.60×** | **−37.6%** |
| `x86` (WoW64) | **1688** (`1688, 1703, 1688`) | **675** (`692, 675, 675`) | **2.50×** | **−60.0%** |

## Regressions & Notes

- **Improvements**: Significant GDI+ scaling speedup on both 64-bit (**1.60×**) and 32-bit WoW64 (**2.50×**), directly benefiting desktop apps, creative/imaging tools, .NET WinForms UIs, installers, and game launchers.
- **Regressions**: None observed in the GDI+ workload. Outside `dlls/gdiplus`, binaries are identical to the baseline.
- **Remaining gap**: Native Wayland `egl: failed to create dri2 screen` / `xdg_toplevel_icon_manager_v1` warnings and D3D9/11/12 FPS benchmarks remain open for the next iteration.
