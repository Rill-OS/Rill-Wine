# Upstream & Compatibility Source Evaluation

Rill-Wine uses **official WineHQ** as its sole upstream source repository. No downstream fork is merged wholesale, and no mandatory Steam runtime dependency is introduced.

## Summary Matrix

| Source | Repository / Portal | Evaluated Ref & Commit | Primary License | Steam Runtime Dep | Rill-Wine Policy |
| --- | --- | --- | --- | --- | --- |
| **WineHQ (Upstream Base)** | [gitlab.winehq.org/wine/wine](https://gitlab.winehq.org/wine/wine.git) | `wine-11.23` (`f915d95aac99285ad3fc281045c9ef8e535c39f3`); tracking `wine-12.0-rc3` (`2578fa8d52380cde71faae923be60e35be48050d`) | `LGPL-2.1-or-later` | None | **Sole upstream base** |
| **Wine Staging** | [gitlab.winehq.org/wine/wine-staging](https://gitlab.winehq.org/wine/wine-staging.git) | `v11.23` (`79acd70acd56dc42838d3a4d34fe769dd1a39a0c`) | `LGPL-2.1-or-later` | None | **Selective cherry-pick** (individual patchsets only) |
| **CodeWeavers CrossOver Wine** | [codeweavers.com/about/source](https://www.codeweavers.com/about/source) | LGPL source tarballs | `LGPL-2.1-or-later` (Wine source only) | None | **Selective diff audit** (FOSS tarballs only; proprietary components excluded) |
| **Valve Proton Wine** | [github.com/ValveSoftware/wine](https://github.com/ValveSoftware/wine.git) | `proton_11.0` (`957ac7cfa4f533fe995b3cccdddf9646b25f16f0`) | `LGPL-2.1-or-later` (+ third-party BSD/MIT/Zlib) | Yes (in full Proton stack) | **Selective cherry-pick** (standalone Wine fixes only; no Steam shims) |
| **GE-Proton** | [github.com/GloriousEggroll/proton-ge-custom](https://github.com/GloriousEggroll/proton-ge-custom.git) | `GE-Proton11-20` (`786fbd28037fbe29ccf23191dcf455ffbc02e55b`) | Mixed (BSD-3-Clause scripts, LGPL-2.1-or-later patches) | Yes (in full GE-Proton stack) | **Reference & selective cherry-pick** (verify per patch; exclude `lsteamclient` / `steam_helper`) |
| **Wine-TkG** | [github.com/Frogging-Family/wine-tkg-git](https://github.com/Frogging-Family/wine-tkg-git.git) | `master` (`d4866e76f4ad2057199c09e63548b84b65381a84`) | `LGPL-2.1-or-later` (patches) | None | **Reference & selective cherry-pick** (`misc/` & `proton/` only; skip game hacks) |

---

## Detailed Source Evaluation

### 1. Official WineHQ (Upstream Base)

- **Strengths**: Canonical LGPL-2.1-or-later codebase, clean commit history, active upstream development. As of `wine-11.23`, major historical fork features are already built in natively — including `winewayland.drv`, WoW64, and kernel `ntsync` support (verified present on host via `/dev/ntsync`).
- **Role in Rill-Wine**: Pinned base commit in [`upstream.json`](../upstream.json). All patches in `patches/` must apply cleanly on top of this commit via `git apply --check`.

### 2. Wine Staging

- **Observed state (`v11.23`)**: Contains **116 independent patchset directories** (plus `gitapply.sh`), organized cleanly by DLL/subsystem. The size of the delta has narrowed significantly as upstream WineHQ `11.x` absorbed older Staging features.
- **Strengths**: Best-organized source of standalone, LGPL-2.1-or-later patches for desktop apps, Win32 edge cases, Direct2D/DirectComposition, Wintab32, WIC codecs, MSXML3, RichEdit, and Media Foundation.
- **Risks**: Applying all of Staging wholesale introduces experimental or obsolete patches and complicates regression bisection.
- **Decision**: **Do not apply full Staging.** Import only audited, high-value patchsets individually into `patches/<category>/`.

### 3. CodeWeavers CrossOver Wine (Openly Licensed Source)

- **Access & licensing**: Published as LGPL-2.1-or-later Wine source tarballs at [codeweavers.com/about/source](https://www.codeweavers.com/about/source). CrossOver's proprietary GUI, bottle scripts, and commercial integrations are **excluded**.
- **Strengths**: High-quality real-world fixes for professional desktop software (Microsoft Office, Adobe creative tools, CAD, imaging) because CodeWeavers follows an upstream-first policy.
- **Risks**: Tarball diffs against upstream WineHQ can be large and require manual attribution extraction. Because CodeWeavers pushes most Wine fixes upstream, check WineHQ `master` / `12.0-rc3` first to avoid duplicating merged work.
- **Decision**: **Audit targeted subsystems only** (fonts/DirectWrite, COM/OLE, `gdiplus`, `riched20`, `msxml3`, `win32u`) when a specific pro-software bug is reproduced against the unmodified Wine baseline.

### 4. Valve Proton's Wine Modifications

- **Active branches observed**:
  - `proton_11.0`: `957ac7cfa4f533fe995b3cccdddf9646b25f16f0`
  - `experimental_11.0`: `99e19772ac5575219e0ec8fd2ba473742a7642b7`
  - `bleeding-edge`: `9b909868c67b08e3b438f1e388a47fc28ea46781`
- **Strengths**: Strong engineering on `winevulkan`, shared GPU resources, raw input, font/locale defaults, and synchronization.
- **Risks**: Full branch is tightly coupled to gaming workloads, `lsteamclient`, Steam Runtime (Sniper/Soldier), and game-specific workarounds.
- **Decision**: **Never merge `ValveSoftware/wine` branches wholesale.** Cherry-pick only self-contained, non-Steam commits with clear LGPL provenance.

### 5. GE-Proton

- **Observed patch directories at `GE-Proton11-20`**: `cnc-ddraw`, `d7vk`, `discordrpc`, `dxvk`, `game-patches`, `ge-video-rework`, `low_latency_layer`, `lsteamclient`, `openvr`, `pipewire`, `proton`, `proton-ds5-haptic`, `steam_helper`, `vkd3d-proton`, `vrclient`, `wine-hotfixes`, `wine-mono`, `wineopenxr`.
- **Strengths**: Fast-moving multimedia (`ge-video-rework`), native `pipewire`, and `wine-hotfixes` work.
- **Risks**: Contains Steam-coupled directories (`lsteamclient`, `steam_helper`), game-specific patches, Discord RPC, and VR wrappers inappropriate for a general-purpose desktop Wine distribution. Media patches also require codec/license verification before import.
- **Decision**: **Reference only**, selectively auditing `pipewire/`, `ge-video-rework/`, and generic `wine-hotfixes/` for standalone LGPL patches.

### 6. Wine-TkG Patch Sets

- **Observed structure (`master`)**:
  - `wine-tkg-git/wine-tkg-patches/misc/`: includes `winewayland`, `winevulkan`, `lowlatency_audio`, `plasma_systray_fix`, `high-core-count-fix`, `childwindow`, `d3d12-fixes`, `virtual_desktop_refreshrate`, `fastsync`, etc.
  - `wine-tkg-git/wine-tkg-patches/proton/`: includes `shared-gpu-resources`, `proton-winevulkan`, `proton-mf-patch`, `proton-rawinput`, `proton-tabtip`, `use_clock_monotonic`, `esync`, `fsync`, etc.
  - Also contains `game-specific/`, `hotfixes/`, `reverts/`, `staging_fixes/` (excluded from Rill-Wine).
- **Strengths**: Already decomposed into small, topical standalone patch directories with no mandatory Steam runtime dependency.
- **Risks**: Some patches are rebasing artifacts, personal tweaks, or redundant with WineHQ `11.23` (`esync`/`fsync` vs native Linux `/dev/ntsync`).
- **Decision**: **Selective cherry-pick** of desktop-, Wayland-, GPU-, and audio-relevant standalone patches after checking whether upstream WineHQ `11.23` / `12.0-rc3` already covers them.
