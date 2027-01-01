# Win32 Windowing & Popup Compatibility (`Rill-Compositor` Requirements)

Test suite: [`benchmarks/win32_windowing_test.c`](../benchmarks/win32_windowing_test.c)
Raw JSON: [`benchmarks/results/win32-windowing-suite.json`](../benchmarks/results/win32-windowing-suite.json)
Host compositor: **Hyprland (`wayland-1`)**, Wine build: **`rill-wine-11.23-stripped`**

## Automated Suite Results

| Test Case | XWayland (`DISPLAY=:0`) | Native Wayland (`DISPLAY=""`) | Observed Difference |
| --- | --- | --- | --- |
| Main top-level window | `OK` `rect=(961,16,1918,1078)` | `OK` `rect=(100,100,1049,1128)` | XWayland tiled by Hyprland; Wayland kept client origin |
| Child window (`WS_CHILD`) | `OK` | `OK` | Match |
| Tooltip (`TOOLTIPS_CLASSW`) | `OK` | `OK` | Match |
| Popup (`WS_POPUP`, `SetWindowPos`) | `OK` `180×120` | `OK` `180×120` | Match |
| Owned modal dialog (`WS_EX_DLGMODALFRAME`) | `OK` `300×160` (`owner_match=1`) | `OK` `300×160` (`owner_match=1`) | Match |
| Resize (`SetWindowPos(800, 600)`) | `OK` **`957×1062`** (tiled override) | `OK` **`800×600`** | XWayland compositor overrode client size |
| DPI (`GetDeviceCaps LOGPIXELSX/Y`) | `OK` `96×96` | `OK` `96×96` | Match |
| Summary | `fails=0` | `fails=0` | — |

## Root-Cause Attribution (Wine vs Compositor)

1. **`xdg_toplevel_icon_manager_v1` missing (Compositor)**:
   - Native Wayland logged `err:waylanddrv:wayland_process_init Wayland compositor doesn't support xdg_toplevel_icon_manager_v1 (window icons will not be supported)`.
   - **Owner**: Compositor (`Rill-Compositor` should implement `xdg_toplevel_icon_manager_v1`).
2. **XWayland tiling overrides client `SetWindowPos` (Compositor policy)**:
   - Hyprland tiled the top-level window and overrode the requested `800×600` size to `957×1062`.
   - **Owner**: Compositor window rules (float owned modal dialogs, tool windows, and fixed-size popups).
3. **`MESA-EGL: warning: pci id for fd ...: 10de:25a2, driver (null)` (Driver stack)**:
   - Occurs on both XWayland and Native Wayland with NVIDIA proprietary driver `580.196.07` when Wine probes Mesa DRI2 EGL. Vulkan/DXVK bypasses this cleanly.
4. **Native Wayland DXVK EDID warning (Wine / DXGI)**:
   - DXVK logged `readMonitorEdidFromKey: Failed to get EDID reg key size` under native Wayland.

## Requirements for `Rill-Compositor`

1. Implement **`xdg_toplevel_icon_manager_v1`** so native Wayland Wine windows expose proper icons.
2. Implement **`xdg_wm_dialog_v1`** and default **floating rules** for transient/owned modal dialogs (`GW_OWNER != NULL`), `WS_EX_TOOLWINDOW`, and `WS_POPUP` surfaces.
3. Implement **`wp_fractional_scale_manager_v1`**, **`wp_viewporter`**, and **`wp_cursor_shape_manager_v1`** (already present in Hyprland, relied upon by `winewayland.drv`).
4. Support **`zwp_pointer_constraints_v1`**, **`zwp_relative_pointer_manager_v1`**, and **`wp_pointer_warp_v1`** for fullscreen gaming and CAD/3D viewport orbiting.
5. Support **`wp_tearing_control_manager_v1`** and **`xdg_activation_v1`** for low-latency fullscreen presentation and focus handoff.
