# Rill-Wine

A clean, reproducible, upstream-first Wine patch-queue and benchmarking repository for **Rill OS**.

## Principles

- **Official WineHQ upstream**: Pinned to [`wine-11.23`](upstream.json) (`https://gitlab.winehq.org/wine/wine.git`). Downstream forks are never merged wholesale.
- **No mandatory Steam runtime**: Gaming-only wrappers (`lsteamclient`, `steam_helper`, VR shims) are explicitly excluded.
- **Independent, revertible patches**: Every imported patch is stored as its own `.patch` file under `patches/<category>/`, indexed in [`patches/series.json`](patches/series.json), and independently testable/revertible via [`scripts/patch-queue.py`](scripts/patch-queue.py).
- **Strict license & provenance preservation**: Rill-Wine tooling is MIT-licensed ([`LICENSE`](LICENSE)); imported Wine patches retain their original upstream license (e.g., `LGPL-2.1-or-later`), author metadata, commit SHA, and SPDX headers. See [`licenses/PROVENANCE_POLICY.md`](licenses/PROVENANCE_POLICY.md).

## Documentation

- [`docs/SOURCE_EVALUATION.md`](docs/SOURCE_EVALUATION.md) — Evaluation of WineHQ, Wine Staging, CodeWeavers CrossOver Wine (open source), Valve Proton Wine, GE-Proton, and Wine-TkG.
- [`docs/PATCH_CANDIDATES.md`](docs/PATCH_CANDIDATES.md) — Audited candidate patches for desktop apps, Wayland, GPU acceleration, multimedia, and professional software.
- [`docs/BASELINE_BENCHMARK.md`](docs/BASELINE_BENCHMARK.md) — Unmodified `wine-11.23` baseline and extended 32-bit/64-bit/Wayland benchmark report.
- [`docs/HARDWARE_CAPABILITIES.md`](docs/HARDWARE_CAPABILITIES.md) — Host GPU, kernel driver, DRM, OpenGL, and Vulkan ICD inventory.
- [`docs/BUILD_AND_BRIDGE.md`](docs/BUILD_AND_BRIDGE.md) — Versioned WoW64 build instructions, origin verification, and sandboxed `Rill-Bridge` integration.
- [`docs/PATCH_COMPARISON_GDIPLUS.md`](docs/PATCH_COMPARISON_GDIPLUS.md) — First verified patch (`staging-gdiplus-performance`): 1.23× `x64` / 1.99× `WoW64` speedup (pixel-exact FNV-1a).
- [`docs/UNIFIED_APPFS.md`](docs/UNIFIED_APPFS.md) — Unified Application Filesystem v1 (`crates/rill-appfs`): native XDG mapping, zero FUSE, reusable by `Rill-Android` and `Rill-Darling`.
- [`docs/SHARED_RUNTIME_STORAGE.md`](docs/SHARED_RUNTIME_STORAGE.md) — Shared Runtime Storage v1 (`crates/rill-runtime-store`): immutable base environments, `FICLONE` reflinks, SHA-256 dependency cache, and isolation guarantees.
- [`docs/GRAPHICS_COMPATIBILITY.md`](docs/GRAPHICS_COMPATIBILITY.md) — DXVK `v3.2.1`, VKD3D-Proton `v3.2`, DXVK-NVAPI `v0.9.3` integration & real RTX 3050 D3D11 benchmarks.
- [`docs/WINDOWING_AND_COMPOSITOR.md`](docs/WINDOWING_AND_COMPOSITOR.md) — Win32 popup/windowing suite results on Hyprland & `Rill-Compositor` protocol requirements.
- [`docs/NATIVE_SETUP_UI.md`](docs/NATIVE_SETUP_UI.md) — Independent GTK4/libadwaita native setup UI helper (`crates/rill-setup-ui`) driven by real `SetupEvent` JSON streams.
- [`docs/NOTEPADPP_E2E.md`](docs/NOTEPADPP_E2E.md) — Real end-to-end official Notepad++ `v8.9.9.1` installation, `Rill-Bridge` sandbox launch, XDG config persistence, safe purge, and screenshots.
- [`patches/README.md`](patches/README.md) — Patch queue layout, naming, and lifecycle rules.
- [`licenses/PROVENANCE_POLICY.md`](licenses/PROVENANCE_POLICY.md) — License boundary and mandatory patch header trailers.

## Quick Start

```bash
# 1. Fetch official WineHQ upstream (shallow, pinned commit in upstream.json)
./scripts/fetch-upstream.sh

# 2. Validate patch manifest, provenance rules, and SHA-256 checksums
python3 scripts/patch-queue.py validate

# 3. Inspect candidate and active patches
python3 scripts/patch-queue.py list

# 4. Run the isolated unmodified Wine baseline benchmark
./scripts/benchmark-baseline.sh benchmarks/results/wine-11.23-baseline.json
```

## Build Prerequisites (for compiling patched Wine trees)

To build full 64-bit / WoW64 Wine binaries from `.cache/upstream/wine`, install the platform toolchain including `mingw-w64` cross-compilers (not currently installed on the benchmark host).
