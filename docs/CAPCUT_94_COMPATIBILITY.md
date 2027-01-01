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

## Untested Workflows (Blocked by Preview / Backdrop)
Video export (H.264/H.265), playback frame-count/AV-sync validation, keyframes/masks/transitions/effects visual verification, and repeated export stability were **not** completed yet because the `Player` preview and `Menu ∨` backdrop block normal editing.
