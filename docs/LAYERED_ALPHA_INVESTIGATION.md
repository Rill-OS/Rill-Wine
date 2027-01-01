# CapCut 9.4 Installer Black Region Investigation

## Summary
The solid black region appearing beneath the CapCut `9.4.0.4015` installer dialog (`544×481`) on XWayland is **not** part of the intended UI, **not** a CapCut defect, and **not** a Wine `winex11.drv` alpha-rendering defect.

It is caused by **Hyprland `0.57.2` failing to alpha-blend an XWayland `depth=32` ARGB top-level window** (`override_redirect=0`, `_NET_WM_WINDOW_TYPE_NORMAL`). The exact same Wine `11.23` build renders the exact same window **completely transparently** when using `winewayland.drv` (Native Wayland).

## Environment
- **Installer**: `/home/aloo/Downloads/9.4.0.4015.exe` (`557238088` bytes, PE32+ x86-64 GUI, SHA-256 `8911b37a756aa8741be8e0489cd1500cf140968cafa09832c0fb48fab0188ce3`, Authenticode signed by `Bytedance Pte. Ltd.`, DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1).
- **Wine builds tested**: Unmodified system `/usr/bin/wine` (`wine-11.23`) and stripped Rill-Wine `build/install/rill-wine-11.23-stripped/bin/wine` (`wine-11.23`).
- **Compositor**: Hyprland `0.57.2` (commit `11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947`), `xwayland:force_zero_scaling = true`.
- **Windows VM**: None available on this host; expected appearance confirmed directly from the Native Wayland render and raw `XGetImage` ARGB pixel data.

## Evidence

### 1. Window Styles & Dimensions (`WINEDEBUG=+win,+x11drv`)
CapCut's installer creates a single top-level window (`hwnd 0x40072`) with:
- `exstyle`: `WS_EX_CONTROLPARENT | WS_EX_LAYERED`
- `style`: `0x94c20044` (`WS_POPUP | WS_VISIBLE | ...`)
- Size: `544×481` (full expanded height when "More ∨" is opened; collapsed dialog occupies `y=0..304`).
- Updated via `NtUserUpdateLayeredWindow` (`ULW_ALPHA`).
- `winex11.drv` recreates the X11 window (`0x1000001` → `0x1000005` / `0x1200005`) using the ARGB visual (`argb 71`).

### 2. X11 Window Attributes & Raw Drawable Pixels
Direct `XGetWindowAttributes` and `XGetImage` on the mapped XWayland window (`0x1200005`):
- `size=544x481 depth=32 override_redirect=0 map_state=2 class=1` (`InputOutput`)
- `_NET_WM_WINDOW_TYPE = _NET_WM_WINDOW_TYPE_NORMAL`
- `_MOTIF_WM_HINTS = 0x3, 0x2c, 0x0, 0x0, 0x0`
- `_NET_WM_WINDOW_OPACITY = not found`

Raw `XGetImage` BGRA pixels at `x=272`:
| `y` | `R` | `G` | `B` | `A` | Meaning |
|---:|---:|---:|---:|---:|---|
| `10` | `27` | `27` | `28` | `255` | Opaque dialog body (`#1b1b1c`) |
| `150` | `27` | `27` | `28` | `255` | Opaque dialog body |
| `300` | `27` | `27` | `28` | `255` | Opaque dialog body |
| `304` | `32` | `32` | `33` | `255` | 1px bottom border (`#202021`) |
| `305` | `5` | `5` | `5` | `170` | Anti-aliased bottom edge |
| `306` | `0` | `0` | `0` | `0` | **Fully transparent** |
| `310` | `0` | `0` | `0` | `0` | **Fully transparent** |
| `400` | `0` | `0` | `0` | `0` | **Fully transparent** |
| `470` | `0` | `0` | `0` | `0` | **Fully transparent** |

### 3. Screen Capture Comparison
| Configuration | Captured Screenshot | Lower Region (`y=306..480`) |
|---|---|---|
| Unmodified WineHQ `11.23` (**Real Xorg + Openbox + Picom**) | `docs/screenshots/capcut-94-real-xorg-picom.png` | **100% pixel-perfect transparent** (`#00b4d8` cyan background, crisp rounded corners, zero black pixels) |
| Unmodified WineHQ `11.23` (Hyprland `0.57.2` XWayland) | `docs/screenshots/capcut-94-winehq-xwayland.png` | Solid opaque black `RGB(0,0,0,255)` |
| Rill-Wine `11.23` stripped (Hyprland `0.57.2` XWayland) | `docs/screenshots/capcut-94-installer.png` | Solid opaque black `RGB(0,0,0,255)` |
| Rill-Wine `11.23` stripped (Hyprland `0.57.2` Native Wayland) | `docs/screenshots/capcut-94-wine-wayland.png` | Transparent fill, but Hyprland frames the full `544×481` surface with `rounding=18` + `shadow (range=24)` |

## Minimal Reproducers
1. **Win32 reproducer**: [`benchmarks/win32_layered_alpha_test.c`](../benchmarks/win32_layered_alpha_test.c) — creates a single `400×300` `WS_EX_LAYERED` window via `UpdateLayeredWindow` (`ULW_ALPHA`) where `y=0..149` is opaque `0xFF1B1B1C` and `y=150..299` is `0x00000000`.
   - On XWayland (`winex11.drv`): `top=(27,27,28,255)`, `bottom=(0,0,0,255)` (opaque black box).
   - On Native Wayland (`winewayland.drv`): [`repro-layered-alpha-wayland.png`](screenshots/repro-layered-alpha-wayland.png) — bottom half is **transparent** (underlying IDE sidebar and wallpaper strip visible right through it).
2. **Native X11 ARGB reproducer (no Wine)**: [`benchmarks/x11_argb_alpha_test.c`](../benchmarks/x11_argb_alpha_test.c) — creates a `400×300` `depth=32` `TrueColor` ARGB X11 window directly via `XCreateWindow` + `XPutImage`.
   - Tiled on Hyprland XWayland (`floating=false`): [`native-x11-argb-hyprland.png`](screenshots/native-x11-argb-hyprland.png) — bottom half is **completely transparent** (cat wallpaper clearly visible).
   - Floating (`PMinSize|PMaxSize` equal, `floating=true`) on Hyprland XWayland at `(2760,560)`: desktop background at `(2760,810)` was `(22,22,22,255)`; native X11 ARGB bottom pixel rendered `(16,16,16,255)` (consistent with Hyprland's drop-shadow/backing darkening on floating XWayland windows rather than Wine's `A=0` write).

## Independent Patch (`rill-layered-alpha-shapes`)
- **Patch**: [`patches/wayland/0001-rill-layered-alpha-shapes.patch`](../patches/wayland/0001-rill-layered-alpha-shapes.patch) (registered in [`patches/series.json`](../patches/series.json), `LGPL-2.1-or-later`, SHA-256 `e2847d27f6ac61039dfe1f8087f114842e05de6730b1526d6a147b7817397fc4`).
- **`winex11.drv/bitblt.c`**: Computes bounded, cached `XRectangle` silhouettes (`MAX_RECTS=512`, `O(height)` fallback) from non-zero alpha pixels for `WS_EX_LAYERED` per-pixel alpha windows; updates `ShapeBounding` and `ShapeInput` separately (respecting `WS_EX_TRANSPARENT` click-through and explicit `SetWindowRgn`).
- **`winewayland.drv/window.c`**: Updates `wl_surface.set_input_region` (respecting `WS_EX_TRANSPARENT`) and strictly `alpha == 0xFF` `wl_surface.set_opaque_region` on `WL_SHM_FORMAT_ARGB8888` `WS_EX_LAYERED` surfaces without shrinking `xdg_surface` window geometry.
- **Measured XShape verification on CapCut `9.4.0.4015.exe`**: `ShapeBounding` narrowed to 19 rounded-corner rects matching the visible dialog (`y=0..305`, excluding `y=306..480` inside the window). However, Hyprland `0.57.2`'s XWayland compositor still rendered opaque black `RGB(0,0,0,255)` at `y=350..450` ([capcut-94-layered-patch-xwayland.png](screenshots/capcut-94-layered-patch-xwayland.png)), confirming the remaining black box on XWayland is strictly compositor-side.

## Regression Suite (`benchmarks/win32_layered_regression.c`)
Covers: `opaque`, `transparent`, `partial`, `geometry_preserved`, `semitransparent`, `click_through`, `dynamic_expand`, `explicit_window_rgn`, and 60-frame `animated` transparency.

| Build & Backend | Result | 60-Frame Animated Cost | Overhead / Frame |
|---|---|---:|---:|
| `baseline` (XWayland) | `TOTAL_FAILS=0` | `33.34 ms` (`0.556 ms/frame`) | — |
| `layered` (XWayland) | `TOTAL_FAILS=0` | `41.65 ms` (`0.694 ms/frame`) | `+0.138 ms/frame` |
| `baseline` (Native Wayland) | `TOTAL_FAILS=0` | `42.09 ms` (`0.702 ms/frame`) | — |
| `layered` (Native Wayland) | `TOTAL_FAILS=0` | `56.31 ms` (`0.939 ms/frame`) | `+0.237 ms/frame` |

## Rill-Compositor Acceptance Test
Before shipping XWayland/Wayland layered-window support in **Rill-Compositor**, the following acceptance test must pass without Wine patches or per-app window rules:

1. **Test inputs**:
   - Real app: `CapCut 9.4.0.4015.exe` (`WS_EX_CONTROLPARENT | WS_EX_LAYERED`, `544×481`, `depth=32`).
   - Synthetic Win32: [`benchmarks/win32_layered_alpha_test.c`](../benchmarks/win32_layered_alpha_test.c).
   - Native X11 (no Wine): [`benchmarks/x11_argb_alpha_test.c`](../benchmarks/x11_argb_alpha_test.c).
2. **Expected results (matching native Xorg + Openbox + Picom)**:
   - Over a solid `#00b4d8` cyan background, all `A=0` pixels render as exact `(0,180,216)` with **zero** black fill.
   - No rectangular border, rounding clip, or drop shadow is drawn around `A=0` pixels.
   - Rounded dialog corners match the client's `A` channel smoothly.
   - Toggling CapCut's `More ∨` / `More ^` section expands/collapses cleanly inside the same `544×481` surface with zero artifacts.
   - Mouse clicks on `A=0` pixels pass through to the window behind it.
3. **Decision**: `rill-layered-alpha-shapes` remains **inactive** (`status: "candidate"`). No further Wine modifications are planned for this compositor-side issue.

## Requirements for Rill-Compositor
No Wine patch is required for this specific black region bug. To ensure Windows applications using `WS_EX_LAYERED` / `UpdateLayeredWindow` render properly without black boxes, **Rill-Compositor** must:
1. **Honor per-pixel alpha on XWayland `depth=32` ARGB windows** regardless of `_NET_WM_WINDOW_TYPE` or `override_redirect=0`, compositing them as premultiplied ARGB rather than opaque XRGB.
2. **Preserve `WL_SHM_FORMAT_ARGB8888` / premultiplied alpha** on native Wayland `xdg_toplevel` and `xdg_popup` surfaces (as Hyprland already does for `winewayland.drv`).
3. **Never apply opaque rectangular background fills or drop shadows** behind transparent `depth=32` / `ARGB8888` windows unless driven by an explicit client-provided opaque region.
4. **Support Wayland input-region pass-through** for transparent regions when provided via `wl_surface.set_input_region` / XShape input rects.
