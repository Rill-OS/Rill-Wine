# CapCut 9.4.0.4015 Compatibility Investigation

## Installer Verification
- **Input**: `9.4.0.4015.exe` (`557238088` bytes, PE32+ x86-64 GUI, linker `14.29`, 7 sections)
- **SHA-256**: `8911b37a756aa8741be8e0489cd1500cf140968cafa09832c0fb48fab0188ce3`
- **Authenticode (PKCS#7)**: `Bytedance Pte. Ltd.` (`serialNumber=201923456H`, Singapore), issued by `DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1` → `DigiCert Trusted Root G4`.
- **Installation**: Succeeds cleanly on `wine-11.23` under real Xorg (`Xephyr :99` + `openbox` + `picom`), creating `AppData/Local/CapCut/Apps/9.4.0.4015/CapCut.exe` and `User Data/` (15 subdirectories).
- **Installer visual check**: Pixel-perfect on real Xorg + Openbox + Picom (`docs/screenshots/capcut-94-real-xorg-picom.png`). The black region seen on Hyprland `0.57.2` XWayland is strictly compositor-side (documented in [`LAYERED_ALPHA_INVESTIGATION.md`](LAYERED_ALPHA_INVESTIGATION.md)).

## Launch & Runtime Matrix (Real Xorg: `Xephyr :99` + `openbox` + `picom`)

| Configuration | Installer | Launch & UI | Video Preview (`Player`) | `Menu ∨` Dropdown |
|---|---|---|---|---|
| Rill-Wine `11.23` (WineD3D) | Pass | Pass (project `0102` opened, media imported, timeline thumbnails decoded) | **Fail (solid black)** | **Fail (fullscreen black backdrop)** |
| Rill-Wine `11.23` + **DXVK `3.2.1`** (RTX 3050) | Pass | Pass (DXVK active, `VK_KHR_swapchain: 1`, zero `0x80004001` errors) | **Fail (still black)** | **Fail (still black backdrop)** |

## Isolated Root Causes (Genuine Wine / Graphics Issues)

### 1. Video Preview (`Player`) Black Screen (Wine Bug #58646)
- **WineD3D**: Fails in ANGLE (`RendererType OpenGLES30` over D3D11):
  ```
  ERR: SwapChain11.cpp:312 (rx::SwapChain11::resetOffscreenColorBuffer): Could not get offscreen texture shared handle, HRESULT: 0x80004001
  ```
  `0x80004001` = `E_NOTIMPL`. WineD3D does not implement the required offscreen D3D11 shared handle path for ANGLE's `SwapChain11`.
- **DXVK `3.2.1`**: Eliminates **100%** of `SwapChain11` / `0x80004001` errors and creates `VK_FORMAT_B8G8R8A8_UNORM` swapchains on the RTX 3050, **but** preview remains black under nested `Xephyr :99` (`no DRI3`), with:
  - `warn: D3D11VideoDevice::GetVideoDecoderProfileCount: Stub`
  - `warn: D3D11Texture2D::QueryInterface: Unknown interface query f8fb5c27-c6b3-4f75-a4c8-439af2ef564c`
  - `warn: D3D11DXGIDevice::QueryInterface: Unknown interface query 0ec870a6-5d7e-4c22-8cfc-5baae07616ed`
  - `Cannot load nvcuda.dll`

### 2. `Menu ∨` Fullscreen Black Backdrop
- Reproduced on **both** real Xorg + Openbox + Picom **and** DXVK `3.2.1`, proving it is **not** Hyprland-only.
- `xwininfo -root -tree` and `xwininfo -id` on `DISPLAY=:99` show CapCut creates fullscreen popup/swapchain windows (`0x1000018` `1440×900` and `0xc00b5f` `1440×899`) with **`Depth: 24` (`Visual: 0x21`, TrueColor, NO alpha channel)**.
- Because the X11 backing window has `depth=24`, transparent pixels in the popup backdrop cannot be composited transparently and render as solid opaque black over the entire editor.

### 3. Additional Observed Runtime Errors
- `Cannot load nvcuda.dll` (no CUDA/NVENC hardware decode/encode available in prefix).
- `err:combase:RoGetActivationFactory Failed to find library for L"Windows.Devices.Input.PenDevice"`
- `err:combase:RoGetActivationFactory Failed to find library for L"Windows.UI.Input.PointerPoint"`
- `err:sync:RtlpWaitForCriticalSection ... "loader.c: loader_section" wait timed out` (startup loader-lock contention across CapCut worker threads).
- `ERR: [AE_ALGORITHM_TAG] BAAssert_Return failed: tensorMapBufferPtr != nullptr` / model load `-1000` (AI classification model unavailable).
- `Failed to create C:\users\...\AppData\Local\dxvk\*.dxvk.bin, disabling cache` (minor DXVK cache dir creation warning).

## Hardware-Accelerated Native Xorg Matrix (`Xorg :1` + `openbox` + `picom --backend glx`)
- **GLX**: `direct rendering: Yes`, `Mesa Intel(R) Graphics (ADL GT2)`, `OpenGL 4.6`
- **Vulkan**: `NVIDIA GeForce RTX 3050 Laptop GPU` (`NVIDIA`, `1.4.357`)
- **DXVK `3.2.1`**: Reported `modesetting (NVIDIA 620.85.2)` (spoofed `vendor 0x1002`, `device 0x73df`), **0** `SwapChain11` / `0x80004001` errors.

| Test Configuration | `Player` Preview | `Menu ∨` Backdrop |
|---|---|---|
| Native Xorg + DXVK `3.2.1` (default config) | **Fail (black)** | **Fail (fullscreen black)** |
| + Software decode (`hardwareDecodeEnable=false`, `enable_cpu_decode=1`) | **Fail (black)** | **Fail (fullscreen black)** |
| + `d3d11_prefered_renderer=0`, `hardwareRenderEnable=false`, `disable_d3d11_single_texture=1`, `disable_texture_array_shared=1` | **Fail (black)** | **Fail (fullscreen black)** |
| + NVIDIA PRIME (`__NV_PRIME_RENDER_OFFLOAD=1`, `__GLX_VENDOR_LIBRARY_NAME=nvidia`) | **Fail (black)** | **Fail (fullscreen black)** |

## Eliminated Hypotheses
1. **Hyprland / Wayland / Xephyr**: Both issues reproduce identically on hardware-accelerated native Xorg.
2. **`SwapChain11.cpp:312 (0x80004001 E_NOTIMPL)`**: Eliminated by DXVK `3.2.1` (`0` occurrences).
3. **Hardware video decoding**: Disabling in `globalSetting` + `vesdk.ini` did not restore preview.
4. **Hardware rendering / D3D11 preferred renderer**: Disabling in config did not restore preview (`AGFX` still initialized `RendererType OpenGLES30`).
5. **Benign DXVK `QueryInterface` probes**: `f8fb5c27-c6b3-4f75-a4c8-439af2ef564c` (`ID3D11Texture1D`), `0ec870a6-5d7e-4c22-8cfc-5baae07616ed` (`ID3D12CommandQueue`), `f0db4c7f-fe5a-42a2-bd62-f2a6cf6fc83e` (`IDXCoreAdapter`).

## Remaining Open Wine / Graphics Root Causes
1. **`Menu ∨` fullscreen black backdrop**: Live `xwininfo` on `:1` confirms `0x1a00b36` (`1920×1079`) and `0x1e00018` (`1920×1080` DXVK swapchain) are created with **`Depth: 24` (`Visual: 0x21`, TrueColor, no alpha channel)** — making transparent compositing impossible on X11.
2. **`Player` video preview (`0x1c00013` `844×445` `Override Redirect: yes` + child `0x1a00c1c`)**: Also `Depth: 24`, running `AGFX` `OpenGLES30` over ANGLE/D3D11; `MESA-EGL` still logs `pci id for fd 31: 10de:25a2, driver (null)` and `D3D11VideoDevice::GetVideoDecoderProfileCount: Stub`.

## Breakthrough: Both Black Areas Are the *Same* `depth=24` Overlay Defect
Direct X11 drawable inspection (`XGetImage`) on the live hardware-accelerated native Xorg session (`DISPLAY=:1`, original CapCut configs restored) proved that **CapCut 9.4's video decoder and video renderer are working**:

| Window | Size | Depth / Visual | Non-Black Pixels | Screenshot |
|---|---|---|---:|---|
| `0x1c00013` (top `Player` overlay, `Override Redirect: yes`) | `844×445` | `Depth: 24` (`0x21`, no alpha) | `2541 / 375580` (`0.7%`) | [`capcut-player-overlay-0x1c00013.png`](screenshots/capcut-player-overlay-0x1c00013.png) — white transform box only, rest solid black |
| `0x1a00bb7` (video surface underneath at exact same `+557+79`) | `844×445` | `Depth: 24` (`0x21`) | `375580 / 375580` (`100.0%`) | [`capcut-player-underneath-0x1a00bb7.png`](screenshots/capcut-player-underneath-0x1a00bb7.png) — **full-color decoded video frame** |
| `0x1e00018` / `0x1a00b3a` (`Menu ∨` backdrop) | `1920×1080` / `1920×1079` | `Depth: 24` (`0x21`, no alpha) | `98.9%` | Fullscreen solid black backdrop hiding the editor UI |

### Shared Root Cause
- Both the `Player` transform-handle overlay (`0x1c00013`, `844×445`) and the `Menu ∨` fullscreen backdrop (`0x1e00018` / `0x1a00b3a`, `1920×1080`) are created with **`Depth: 24` (`Visual: 0x21`, TrueColor, NO alpha channel)** instead of a 32-bit ARGB visual.
- Because the X11 backing drawable has no alpha channel, transparent pixels inside both overlay windows render as solid opaque black — burying the working video frame in `0x1a00bb7` and the editor UI behind `Menu ∨`.
- This directly matches **DXVK Issue #5053** (*"DXVK + DComp causes graphics rendering to fail"*: `CreateSwapChainForComposition` / `AlphaMode`) and **Wine Bug #58646** (*"Video preview in CapCut covered by black rectangle"*).
- Wine `11.23` exports `DCompositionCreateDevice{,2,3}` (`dlls/dcomp/device.c`) and `dxgi_factory_CreateSwapChainForComposition` (`dlls/dxgi/factory.c`), while DXVK's Vulkan/DXGI X11 swapchain presentation targets `depth=24` windows (`VK_FORMAT_B8G8R8A8_UNORM` without ARGB X11 window visual / `DXGI_ALPHA_MODE_PREMULTIPLIED` support).

### Exact API Trace (`WINEDEBUG=+dcomp,+dwmapi,fixme+dxgi,warn+x11drv,err+all`)
Captured in `/tmp/capcut-api-trace.log` on hardware-accelerated native Xorg (`DISPLAY=:1`):
```
01d8:fixme:dcomp:DCompositionCreateDevice3 000000DC4FCCF7F0, {5f4633fe-1e08-4cb8-8c75-ce24333f5602}, ...
04c8:fixme:dcomp:DCompositionCreateDevice3 000000504D6AF700, {5f4633fe-1e08-4cb8-8c75-ce24333f5602}, ...

0424:fixme:dwmapi:DwmEnableBlurBehindWindow 0000000000010234 ...
0424:fixme:dwmapi:DwmEnableBlurBehindWindow 0000000000020130 ...
0424:fixme:dwmapi:DwmEnableBlurBehindWindow 00000000000201CE ...
0424:fixme:dwmapi:DwmEnableBlurBehindWindow 00000000000201E0 ...
0424:fixme:dwmapi:DwmEnableBlurBehindWindow 000000000009024A ...  (0x1c00016)

0424:fixme:dwmapi:DwmExtendFrameIntoClientArea (000000000002011C, ...) stub
0424:fixme:dwmapi:DwmExtendFrameIntoClientArea (0000000000020130, ...) stub
0424:fixme:dwmapi:DwmExtendFrameIntoClientArea (00000000000201E2, ...) stub  (0x1c0000c)
0424:fixme:dwmapi:DwmExtendFrameIntoClientArea (00000000000301B6, ...) stub  (0x1c00011)
0424:fixme:dwmapi:DwmExtendFrameIntoClientArea (0000000000080124, ...) stub
```
- `xprop -id 0x1c00013` confirms the black `Player` overlay is `_NET_WM_WINDOW_TYPE_DIALOG`, `WM_TRANSIENT_FOR: 0x1c0000c`, `Client accepts input or input focus: False`, `Depth: 24`, `Override Redirect: yes`.
- Wine `11.23` has **zero** `WS_EX_NOREDIRECTIONBITMAP` handling across `win32u`, `winex11.drv`, and `winewayland.drv`.
- `DwmEnableBlurBehindWindow` returns `E_NOTIMPL` in `dlls/dwmapi/dwmapi_main.c:163`, and `DwmExtendFrameIntoClientArea` is a stub — so Wine never promotes those windows to an ARGB (`depth=32`) visual.

## Experimental DWM Transparency Patch (`rill-dwm-transparency`)
- **Patch**: `patches/desktop/0002-rill-dwm-transparency.patch` (SHA-256 `779c7deeae98090e1ce8ca7edc5bce0ff7db1eef93e34c9d65bfca19bd65f597`, `status: "candidate"` in `patches/series.json`, `LGPL-2.1-or-later`, inspired by WineHQ Draft MR `!11766`).
- **Separate from `rill-layered-alpha-shapes`**: applied on clean upstream `wine-11.23` (`f915d95aac99285ad3fc281045c9ef8e535c39f3`); `rill-layered-alpha-shapes` remains inactive.
- **Scope**:
  - `dlls/dwmapi/dwmapi_main.c`: validates `HWND`/`IsWindow` (`E_HANDLE`) and pointer arguments (`E_INVALIDARG`); tracks `DwmEnableBlurBehindWindow` (`__wine_dwm_blur_behind`) and `DwmExtendFrameIntoClientArea` (`__wine_dwm_frame_alpha`) via window properties; triggers `SWP_FRAMECHANGED` + `RedrawWindow` only when effective alpha state changes.
  - `dlls/winex11.drv/{x11drv.h,window.c,bitblt.c}`: adds `UINT dwm_alpha : 1` to `struct x11drv_win_data` so DWM alpha never clobbers `WS_EX_LAYERED`/systray `use_alpha`; promotes non-embedded, non-layered windows to `&argb_visual` when enabled and restores `&default_visual` when disabled; passes `data->use_alpha` in `X11DRV_CreateWindowSurface` when `layered || data->dwm_alpha` so GDI surfaces preserve alpha.
  - `dlls/winewayland.drv/window_surface.c`: selects `WL_SHM_FORMAT_ARGB8888` when either DWM property is present alongside `wws->layered`.
- **Verification**:
  - Isolated build staged at `build/install/rill-wine-11.23-dwm/` (`rill-wine-11.23-stripped` untouched).
  - Upstream Wine `dwmapi` tests: **26/26 passed, 0 failures, 0 todo, 0 skipped** on both baseline and `rill-wine-11.23-dwm`.
  - Minimal reproducer (`benchmarks/win32_dwm_transparency_test.c`):
    - Baseline: `DwmEnableBlurBehindWindow(full|partial|disable|NULL)` → `0x80004001` (`E_NOTIMPL`); `DwmExtendFrameIntoClientArea(NULL)` → `0x00000000` (incorrectly returned `S_OK`).
    - Patched: `DwmEnableBlurBehindWindow(full|partial|disable)` → `0x00000000` (`S_OK`); `DwmEnableBlurBehindWindow(NULL)` → `0x80070006` (`E_HANDLE`); `DwmExtendFrameIntoClientArea(NULL)` → `0x80070006` (`E_HANDLE`).
  - X11 visual depth verification (`xwininfo`):
    - `RILL_DWM_BLUR` (`DwmEnableBlurBehindWindow` enabled): `Depth=32`
    - `RILL_DWM_EXTEND` (`DwmExtendFrameIntoClientArea({-1,-1,-1,-1})`): `Depth=32`
    - `RILL_DWM_DISABLED` (enabled then disabled): `Depth=24`
    - `RILL_DWM_OPAQUE` (never opted in): `Depth=24`
- **Live CapCut `9.4.0.4015` verification against `rill-wine-11.23-dwm` (on `DISPLAY=:1`)**:
  - Confirmed via `/proc/54878/maps` and `/proc/54933/maps` that **both** main `CapCut.exe` (`54878`) and CEF `gpu-process` (`54933`) loaded:
    - `build/install/rill-wine-11.23-dwm/lib/wine/x86_64-unix/winex11.so`
    - `build/install/rill-wine-11.23-dwm/lib/wine/x86_64-windows/dwmapi.dll`
    - `capcut-94-xorg/drive_c/windows/system32/{d3d11,dxgi}.dll` (DXVK `3.2.1`)
    - `/usr/lib/libvulkan.so.1.4.370`
  - **Window depth audit (`xwininfo` on live `:1` session)**:
    - `0x1a0000b` (`1920x1080`, `"CapCut"`): `depth=24`, `vis=0x21`
    - `0x1800a0a` (`1920x1079`, child of `0x1a0000b`): `depth=24`, `vis=0x21`
    - `0x1c00013` (`1x1`, `ovr=yes`, `_NET_WM_WINDOW_OPACITY=0`): `depth=24`, `vis=0x21`
    - `0x1c00018` (`1920x1080`, child of `0x1c00013`): `depth=24`, `vis=0x21`
    - `0x1c00014` (`100x30`, child of `0x1c00013`): `depth=24`, `vis=0x21`
    - `0x1800b3f` (`1x1`, `ovr=yes`): `depth=24`, `vis=0x21`
    - **Zero** CapCut windows were promoted to `depth=32`. In `winex11.drv/window.c`, `X11DRV_WindowPosChanged` guards promotion with `!data->embedded && !data->layered && !(ex_style & WS_EX_LAYERED)`, and the `1920x1080` overlay `0x1c00018` is a child window of `0x1c00013` (which has `_NET_WM_WINDOW_OPACITY=0`).
- **GPU-rendered transparent overlay reproducer (`benchmarks/win32_dwm_d3d11_alpha_test.c`)**:
  - Proven **identical** failure stage on both **WineD3D** and **DXVK `3.2.1`** even when the window **IS** `Depth=32`!
    - `DwmEnableBlurBehindWindow` / `DwmExtendFrameIntoClientArea(-1)`: `S_OK` (`0x00000000`)
    - `DXGI_FORMAT`: `B8G8R8A8_UNORM` (`87`)
    - `DXGI_ALPHA_MODE`: `DXGI_ALPHA_MODE_IGNORE` (`3`)
    - D3D11 backbuffer staging readback (before `Present`): **`R=0, G=0, B=0, A=0`** (both WineD3D and DXVK)
    - X11 window `Depth` (with `rill-wine-11.23-dwm`): **`Depth=32`** (backdrop `Depth=24`)
    - `XGetImage` on X11 backing surface (after `Present`): **`R=0, G=0, B=0, A=255`** (both WineD3D and DXVK!)
  - **First stage where transparency becomes opaque**: `Present()` itself (presentation swapchain / `compositeAlpha` path).
  - Wine `dxgi` explicitly ignores `AlphaMode` (`dlls/dxgi/swapchain.c:675,687`, `dlls/dxgi/utils.c:594`) and hardcodes `DXGI_ALPHA_MODE_IGNORE`.
  - Wine `winevulkan` forwards `VkSwapchainCreateInfoKHR.compositeAlpha` straight through with zero override (`dlls/winevulkan/vulkan_thunks.c:30249`).
  - No DXVK source checkout is present locally (only the prebuilt `dxvk-3.2.1.tar.gz` release tarball); instrumenting `supportedCompositeAlpha` / selected `compositeAlpha` requires building DXVK from source or a `winevulkan` trace shim.
  - **No speculative patch applied.** `rill-dwm-transparency` remains experimental (`status: "candidate"`).

## Problem A & Problem B Split Root-Cause Findings (No Speculative Patch)

### Problem A: Wine Window Composition (`dummy_parent` + `client_window`)
- **`0x1c00013` (`1x1`, `ovr=yes`, `_NET_WM_WINDOW_OPACITY(CARDINAL) = 0`) is NOT CapCut's overlay** — it is Wine's own `dummy_parent` (`dlls/winex11.drv/window.c:2299-2317`), intentionally created as a 1x1 override-redirect window with empty XShape and opacity `0`.
- Its `1920x1080` child `0x1c00018` is a detached `client_window` (`winex11.drv/window.c:2349`, `XReparentWindow(gdi_display, client_window, get_dummy_parent(), 0, 0)`).
- **`X11DRV_CreateClientSurface` (`dlls/winex11.drv/init.c:433-447`) hardcodes `XVisualInfo visual = default_visual` (`depth=24`) whenever `format == 0` (Vulkan/DXVK)!** Even when `whole_window` is promoted to `argb_visual` (`depth=32`) by `rill-dwm-transparency`, the Vulkan `client_window` child remains **`depth=24`**.
- `X11DRV_get_physical_device_presentation_support` (`dlls/winex11.drv/vulkan.c:73`) also queries `default_visual.visual->visualid` instead of `argb_visual`.

### Problem B: GPU Transparency & DXGI AlphaMode Matrix (`benchmarks/win32_dxgi_alpha_matrix.c`)
Tested all combinations with temporary read-only `win32u_vkCreateSwapchainKHR` instrumentation (`RILL_VK_SWAPCHAIN`, subsequently reverted):
- **Instrumented Vulkan output (DXVK `3.2.1`, `hwnd=0x1005a` promoted to `depth=32` `whole_window`)**:
  ```
  RILL_DWM_PROMOTE hwnd=0x1005a x11=1000001 parent=0x10020 owner=(nil) style=0x94000000 ex=0x0 blur=1 frame=0
  RILL_VK_SWAPCHAIN hwnd=0x1005a fmt=44 cs=0 extent=256x128 supportedAlpha=0x1 selectedAlpha=0x1 old=(nil) res=0
  ```
  `supportedAlpha=0x1` = **`VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR` ONLY**, because `vkCreateXlibSurfaceKHR` receives the `depth=24` `client_window` from `X11DRV_CreateClientSurface`!

| API | Requested `AlphaMode` | Windows 11 (MS Docs) | WineD3D | DXVK `3.2.1` |
|---|---|---|---|---|
| `CreateSwapChain` | (legacy) | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=IGNORE(3)` |
| `CreateSwapChainForHwnd` | `UNSPECIFIED(0)` | `S_OK`, `ret=UNSPECIFIED(0)` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=UNSPECIFIED(0)` |
| `CreateSwapChainForHwnd` | `IGNORE(3)` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=IGNORE(3)` |
| `CreateSwapChainForHwnd` | `PREMULTIPLIED(1)` | `DXGI_ERROR_INVALID_CALL` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=PREMULTIPLIED(1)` |
| `CreateSwapChainForHwnd` | `STRAIGHT(2)` | `DXGI_ERROR_INVALID_CALL` | `S_OK`, `ret=IGNORE(3)` | `S_OK`, `ret=STRAIGHT(2)` |
| `CreateSwapChainForComposition` | `UNSPECIFIED(0)` | `S_OK` | `E_NOTIMPL` | `E_NOTIMPL` |
| `CreateSwapChainForComposition` | `IGNORE(3)` | `S_OK` | `E_NOTIMPL` | `E_NOTIMPL` |
| `CreateSwapChainForComposition` | `PREMULTIPLIED(1)` | `S_OK` (alpha-composited) | `E_NOTIMPL` | `E_NOTIMPL` |
| `CreateSwapChainForComposition` | `STRAIGHT(2)` | `DXGI_ERROR_INVALID_CALL` | `E_NOTIMPL` | `E_NOTIMPL` |

- All three backbuffer test pixels are preserved identically before `Present()` on both WineD3D and DXVK:
  - `black=(0,0,0,A=255)` (opaque black)
  - `transp=(0,0,0,A=0)` (fully transparent)
  - `red50=(128,0,0,A=128)` (premultiplied semi-transparent red)
- All temporary diagnostic instrumentation has been reverted (`git -C .cache/upstream/wine checkout -- .`) and `build/install/rill-wine-11.23-dwm-diag` deleted. Both `rill-layered-alpha-shapes` and `rill-dwm-transparency` remain inactive (`status: "candidate"`).

## Native `windows-2025` Differential Results & Vulkan WSI Proof
- Downloaded artifact from GitHub Actions run `53281345459` into `benchmarks/results/windows-2025-reference.json` (headless `windows-2025`, Microsoft **WARP** software renderer — API contract reference only, NOT hardware GPU/desktop validation).
- Updated `scripts/diff_windows_ref.py` so missing Wine implementations (`0x80004001` `E_NOTIMPL`) of natively supported Windows APIs count as **`DIVERGENCE`** (not `UNSUPPORTED`):
  - `windows-2025` vs **unmodified Wine `11.23`**: `17` MATCH · `0` UNSUPPORTED · `14` DIVERGENCE · `1` FAILED (`BackbufferReadback.STRAIGHT(2)` absent on Windows because `CreateSwapChainForHwnd(STRAIGHT)` returns `0x887a0001`).
  - `windows-2025` vs **experimental `rill-wine-11.23-dwm`**: `22` MATCH · `0` UNSUPPORTED · `9` DIVERGENCE · `1` FAILED.
  - Caught a real HRESULT mismatch in `rill-dwm-transparency`: native Windows 2025 returns **`0x80070057` (`E_INVALIDARG`)** for `NULL` HWND in both `DwmEnableBlurBehindWindow` and `DwmExtendFrameIntoClientArea`, whereas `rill-dwm-transparency` returned `0x80070006` (`E_HANDLE`).

### `X11DRV_CreateClientSurface` `argb_visual` Experiment & Native Vulkan WSI Proof
Tested selecting `argb_visual` (`depth=32`) for `format == 0` client surfaces when DWM transparency is active (`rill-wine-11.23-dwm-argb-exp`, isolated and reverted afterwards):
```text
RILL_CLIENT_SURF hwnd=0xc0078 parent=0x10020 format=0 dwm_alpha=1 vis=0x71 depth=32
RILL_VK_SWAPCHAIN hwnd=0xc0078 fmt=44 cs=0 extent=256x128 supportedAlpha=0x1 selectedAlpha=0x1 old=(nil) res=0
```
**Even with BOTH `whole_window` and `client_window` at `depth=32`, `supportedCompositeAlpha` remained `0x1` (`OPAQUE` only).**

Confirmed with standalone native C probes (**zero Wine, zero DXVK**) on the same host **NVIDIA GeForce RTX 3050 Laptop GPU (`620.85.2`)**:

| Native Vulkan WSI Surface | Surface / Visual | `supportedCompositeAlpha` | `PRE_MULTIPLIED` Supported? |
|---|---|---|---|
| `VK_KHR_xlib_surface` (XWayland `:0`) | `depth=32`, `visual=0x71` | **`0x1`** (`OPAQUE` only) | **No** |
| `VK_KHR_wayland_surface` (Native Wayland) | `wl_surface` | **`0x3`** (`OPAQUE \| PRE_MULTIPLIED`) | **Yes** |

- **Architectural conclusion**: do **not** override `supportedCompositeAlpha` on X11. NVIDIA's `VK_KHR_xlib_surface` WSI itself refuses to advertise `VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR` on `depth=32` X11 windows, whereas `VK_KHR_wayland_surface` natively supports `0x3` (`OPAQUE | PRE_MULTIPLIED`).
- Native Xorg (`:1`) standalone probe timed out inside `vkEnumeratePhysicalDevices` while `vt2` was inactive; re-run interactively on `vt2` if Xorg WSI capabilities need direct confirmation.
- All experimental patches (`rill-layered-alpha-shapes`, `rill-dwm-transparency`) remain inactive (`status: "candidate"`).

## Native Wayland (`winewayland.drv`) Opt-In `PRE_MULTIPLIED` Experiment
- **Updated `patches/desktop/0002-rill-dwm-transparency.patch`** (SHA-256 `b04f7daac078d5ee0d03c08f835f96ba343d03f73ec4a3f2f51171bab64824ca`, `status: "candidate"`): changed `NULL` HWND return from `E_HANDLE` (`0x80070006`) to **`E_INVALIDARG` (`0x80070057`)** in both `DwmEnableBlurBehindWindow` and `DwmExtendFrameIntoClientArea` to match native `windows-2025`.
- **Updated `scripts/diff_windows_ref.py`**: dependent `BackbufferReadback.*` tests are now classified as **`SKIPPED`** (not `FAILED`) when swapchain creation was validly rejected on the reference platform:
  - `windows-2025` vs unmodified Wine `11.23`: **`17` MATCH · `1` SKIPPED · `0` UNSUPPORTED · `14` DIVERGENCE · `0` FAILED**.
  - `windows-2025` vs experimental `rill-wine-11.23-dwm`: **`22` MATCH · `1` SKIPPED · `0` UNSUPPORTED · `9` DIVERGENCE · `0` FAILED** (and with the `E_INVALIDARG` update above, both `null_hwnd` checks match `windows-2025`).
- **Added independent opt-in patch `patches/wayland/0002-rill-dwm-vk-premultiplied.patch`** (SHA-256 `f473b795395a4724590d37614062aebe232eec252cfb595fb7c4882b172f6ea7`, `status: "candidate"`, inactive by default, gated behind `RILL_DWM_VK_PREMULTIPLIED=1`):
  - Only activates when `RILL_DWM_VK_PREMULTIPLIED=1`, `surface->hwnd` has a DWM transparency property set, **and** `capabilities.supportedCompositeAlpha & VK_COMPOSITE_ALPHA_PRE_MULTIPLIED_BIT_KHR` is genuinely advertised by the host Vulkan driver.
  - Verified on **native `winewayland.drv` + DXVK `3.2.1` + NVIDIA GeForce RTX 3050**:
    ```text
    # Default (RILL_DWM_VK_PREMULTIPLIED=0):
    RILL_VK_WL hwnd=0x4006c dwm=1 fmt=37 cs=0 extent=256x128 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x1 res=0
    # Opt-in (RILL_DWM_VK_PREMULTIPLIED=1):
    RILL_VK_WL hwnd=0x7006a dwm=1 fmt=37 cs=0 extent=256x128 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    ```
  - Never fakes capabilities; leaves ordinary opaque swapchains at `origAlpha` (`0x1`).
- **Live CapCut `9.4.0.4015` test on native Wayland (`/tmp/cc-wl-dwm`, `RILL_DWM_VK_PREMULTIPLIED=1`)**:
  - **Confirmed native Wayland**: `/proc/<pid>/maps` shows `winewayland.so` (NO `winex11.so`), and `hyprctl clients -j` reports `class='capcut.exe' title='CapCut' xwayland=False`.
  - **Every single CapCut overlay swapchain promoted cleanly to `PRE_MULTIPLIED` (`selAlpha=0x2`, `res=0`)**:
    ```text
    RILL_VK_WL hwnd=0x200e0 dwm=1 fmt=37 cs=0 extent=1920x1147 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x1018c dwm=1 fmt=37 cs=0 extent=1920x1080 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x20184 dwm=1 fmt=37 cs=0 extent=100x30    supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x101d0 dwm=1 fmt=37 cs=0 extent=1x1       supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x101d2 dwm=1 fmt=37 cs=0 extent=1x1       supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x101ce dwm=1 fmt=37 cs=0 extent=1920x1079 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    RILL_VK_WL hwnd=0x10220 dwm=1 fmt=37 cs=0 extent=1920x1079 supportedAlpha=0x3 origAlpha=0x1 selAlpha=0x2 res=0
    ```
  - **Visual result**: **the black rectangle covering CapCut's `Player` video preview is COMPLETELY GONE** — the full-color decoded video frame renders cleanly inside the editor!
  - **Separate remaining issue observed**: CapCut's window was tiled to `1908x1028` (`at=[2566, 406]`) while its internal swapchain stayed `1920x1079` (`winewayland.drv` geometry/scaling/resize mismatch against tiled Wayland windows), clipping the top-left edge and revealing a white background surface behind/beside it.
  - **Live verification of `19ea147` (`wayland_configure_window` maximized/fullscreen `(0,0)` fix) + `Menu ∨`**:
    - `Menu ∨` (`File`, `Edit`, `Layout`, `More`, `Help > Feedback / Shortcut / About`, `Settings`, `Back to home page`, `Quit`) now renders cleanly with a **soft translucent per-pixel-alpha drop shadow** — **no black backdrop**.
    - However, behind the menu and its drop shadow, the fullscreen backing surface is **solid white** instead of showing the editor underneath (`hyprctl clients -j` shows only one `capcut.exe` window `0x558fe1d7b150`).
    - **`RILL_WL_FLUSH` diagnostic**: all four `1920×1152` backing windows (`0x101ce`, `0x200ea`, `0x40226`, `0x40236`) were `fmt=0 (ARGB8888)`, `lay=0`, and flushed with `center_BGRA=(255,255,255,255)`.
    - Updated `0002-rill-dwm-transparency.patch` (`b9bd497`) to create the Wayland SHM queue directly as `WL_SHM_FORMAT_ARGB8888` when `layered || dwm_alpha` (avoiding `wayland_shm_buffer_copy()`'s `XRGB→ARGB` `force_opaque = TRUE` conversion). Result: `Menu ∨` now only **flashes** white on open instead of staying permanently solid white.
    - **Root cause of fullscreen drop on `Menu ∨`**: `RILL_ROLE` confirmed both `1920×1080` menu host windows (`0x30252`, `0xd0242`) have `owner_hint=(nil)`, `style=0x96000000` (`WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN`), `ex_style=0x80080` (`WS_EX_LAYERED | WS_EX_TOOLWINDOW`), `fs=1`, `managed=1`. Because `owner_hint` is `NULL` and `is_window_managed()` returns `TRUE` for fullscreen `WS_POPUP` windows, `winewayland.drv` assigns `WAYLAND_SURFACE_ROLE_TOPLEVEL`.
    - **Experimental `0004-rill-wayland-owned-popup-subsurface.patch` (`4c28dfe`)**: tested attaching frameless `WS_POPUP | WS_EX_TOOLWINDOW` overlays to `NtUserGetForegroundWindow()` as `WAYLAND_SURFACE_ROLE_SUBSURFACE`. **User test result: did NOT resolve the `Menu ∨` behavior** (keep inactive / needs rework).
  - All experimental patches (`rill-layered-alpha-shapes`, `rill-dwm-transparency`, `rill-dwm-vk-premultiplied`, `rill-wayland-present-rect-offset`, `rill-wayland-owned-popup-subsurface`) remain inactive (`status: "candidate"`).

## Untested Workflows (Blocked by Preview / Backdrop)
Video export (H.264/H.265), playback frame-count/AV-sync validation, keyframes/masks/transitions/effects visual verification, and repeated export stability were **not** completed yet because the `Player` preview and `Menu ∨` backdrop block normal editing.
