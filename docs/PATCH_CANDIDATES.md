# Candidate Patch Catalog

All entries below are **verified to exist** in the audited compatibility sources and are registered in [`patches/series.json`](../patches/series.json) with `status: "candidate"`. None are enabled blindly; each must be imported individually with full provenance, pass `patch-queue.py check`, and be verified against the unmodified Wine baseline before promotion to `active`.

## Desktop Applications (`patches/desktop/`)

| ID | Source | Upstream Path | Purpose |
| --- | --- | --- | --- |
| `staging-dcomp-createdevice2` | Wine Staging `v11.23` | `patches/dcomp-DCompositionCreateDevice2` | DirectComposition device creation support for modern WinUI/Electron/desktop apps |
| `staging-gdiplus-performance` | Wine Staging `v11.23` | `patches/gdiplus-Performance-Improvements` | GDI+ rendering performance for .NET WinForms and legacy desktop UIs |
| `staging-shell32-iconcache` | Wine Staging `v11.23` | `patches/shell32-IconCache` | Shell32 icon cache completeness for file dialogs and system explorers |
| `staging-ntdll-apc-performance` | Wine Staging `v11.23` | `patches/ntdll-APC_Performance` | APC dispatch efficiency for multithreaded desktop and audio apps |
| `tkg-plasma-systray-fix` | Wine-TkG `master` | `wine-tkg-git/wine-tkg-patches/misc/plasma_systray_fix` | System tray icon positioning and visibility on KDE Plasma panels |

## Wayland (`patches/wayland/`)

| ID | Source | Upstream Path | Purpose |
| --- | --- | --- | --- |
| `tkg-winewayland-backports` | Wine-TkG `master` | `wine-tkg-git/wine-tkg-patches/misc/winewayland` | Selective `winewayland.drv` fixes not yet merged into pinned WineHQ `wine-11.23` |

> **Baseline Note**: Official WineHQ `wine-11.23` already ships `winewayland.drv` and `winewayland.so`. Check `wine-12.0-rc3` before importing any Wayland backport.

## GPU Acceleration (`patches/gpu/`)

| ID | Source | Upstream Path | Purpose |
| --- | --- | --- | --- |
| `staging-dxgi-frame-statistics` | Wine Staging `v11.23` | `patches/dxgi_getFrameStatistics` | DXGI frame timing statistics for GPU-accelerated video players and 3D viewports |
| `tkg-shared-gpu-resources` | Wine-TkG `master` | `wine-tkg-git/wine-tkg-patches/proton/shared-gpu-resources` | Cross-process shared GPU resource support (origin: Valve Proton) for Vulkan/DXVK/video interop |
| `proton-winevulkan-interop` | Valve Proton `proton_11.0` | `dlls/winevulkan` | Audit standalone `winevulkan` fixes while excluding Steam/VR-specific hooks |

## Multimedia (`patches/multimedia/`)

| ID | Source | Upstream Path | Purpose |
| --- | --- | --- | --- |
| `staging-mfplat-streaming-support` | Wine Staging `v11.23` | `patches/mfplat-streaming-support` | Media Foundation streaming support for audio/video playback in desktop apps |
| `staging-winepulse-aux-channels` | Wine Staging `v11.23` | `patches/winepulse-aux_channels` | Auxiliary channel handling for PulseAudio / PipeWire-Pulse workflows |
| `tkg-lowlatency-audio` | Wine-TkG `master` | `wine-tkg-git/wine-tkg-patches/misc/lowlatency_audio` | Reduced audio buffer latency for DAWs, synthesizers, and real-time audio |
| `ge-pipewire-native-eval` | GE-Proton `GE-Proton11-20` | `patches/pipewire` | Audit standalone PipeWire audio patches without Steam runtime dependencies |
| `ge-video-rework-eval` | GE-Proton `GE-Proton11-20` | `patches/ge-video-rework` | Audit Media Foundation / GStreamer video decode fixes (verify codec licenses before import) |

## Professional Software Compatibility (`patches/pro-software/`)

| ID | Source | Upstream Path | Purpose |
| --- | --- | --- | --- |
| `staging-d2d1-geometry-group` | Wine Staging `v11.23` | `patches/d2d1_ID2D1GeometryGroup` | Direct2D `ID2D1GeometryGroup` support for vector/creative desktop software |
| `staging-wintab32-improvements` | Wine Staging `v11.23` | `patches/wintab32-improvements` | Graphics tablet (Wintab32) pressure/input improvements for creative and CAD suites |
| `staging-windowscodecs-tiff-gif` | Wine Staging `v11.23` | `patches/windowscodecs-TIFF_Support` | Expanded TIFF codec support in Windows Imaging Component (WIC) |
| `staging-riched20-itext` | Wine Staging `v11.23` | `patches/riched20-IText_Interface` | `IText` TOM interface support for rich-text editors and office suites |
| `staging-msxml3-freethreaded-http60` | Wine Staging `v11.23` | `patches/msxml3-FreeThreadedXMLHTTP60` | `FreeThreadedXMLHTTP60` implementation used by enterprise/cloud desktop apps |
| `staging-win32u-exttextout-rotation` | Wine Staging `v11.23` | `patches/win32u-NtGdiExtTextOutW-rotation` | Rotated glyph text rendering fixes in `win32u` for CAD, charts, and PDF viewers |

## Explicitly Excluded

- `lsteamclient`, `steam_helper`, `steam`, `discordrpc`, `openvr`, `vrclient`, `wineopenxr` (Steam/VR/gaming-only integrations)
- Game-specific workarounds (`game-specific/`, `game-patches/`, `d3drm-starwars`, etc.)
- Blanket `esync`/`fsync` mega-patches where kernel `/dev/ntsync` covers synchronization natively
- Any proprietary CrossOver component outside the LGPL Wine source tarball
