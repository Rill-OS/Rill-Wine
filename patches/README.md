# Rill-Wine Patch Queue

Every imported patch is stored independently under its category directory and indexed in [`series.json`](series.json).

## Categories

| Directory | Scope |
| --- | --- |
| `desktop/` | General desktop app compatibility (shell32, user32, comctl32, systray, DPI, clipboard, OLE/COM) |
| `wayland/` | Native `winewayland.drv` improvements, HiDPI/fractional scaling, clipboard, IME, popup positioning |
| `gpu/` | GPU acceleration, `winevulkan`, `wined3d`, `dxgi`, shared GPU resources, Vulkan interop |
| `multimedia/` | Audio backends (PipeWire/PulseAudio/ALSA), Media Foundation (`mfplat`), video decoding, low-latency |
| `pro-software/` | Creative/CAD/DAW/office software compatibility (DirectWrite/fonts, `d2d1`, `dcomp`, `wintab32`, `msxml3`, `riched20`, `windowscodecs`) |

## Naming Convention

```
patches/<category>/<NNNN>-<source>-<component>-<short-slug>.patch
```

Example:
```
patches/pro-software/0001-staging-wintab32-tablet-improvements.patch
```

## Patch Lifecycle

1. **Candidate** (`status: "candidate"`): Identified in [`docs/PATCH_CANDIDATES.md`](../docs/PATCH_CANDIDATES.md), not yet imported or tested.
2. **Active** (`status: "active"`): Imported as a standalone `.patch` file with full provenance, passes `patch-queue.py verify`, and benchmarked against baseline.
3. **Disabled / Reverted** (`status: "reverted"`): Temporarily or permanently excluded due to regression, conflict, or obsolescence.
4. **Merged Upstream** (`status: "merged"`): Landed in official WineHQ; recorded with `upstream_commit` and dropped upon rebasing `upstream.json`.

## Managing Patches

```bash
# List all registered patches
python3 scripts/patch-queue.py list

# Validate manifest schema, provenance fields, and SHA-256 checksums
python3 scripts/patch-queue.py validate

# Check whether active patches apply cleanly onto .cache/upstream/wine
python3 scripts/patch-queue.py check

# Apply all active patches (or a single patch by id) to .cache/upstream/wine
python3 scripts/patch-queue.py apply [patch-id]

# Revert a single patch (or all active patches) from .cache/upstream/wine
python3 scripts/patch-queue.py revert [patch-id]
```

See [`licenses/PROVENANCE_POLICY.md`](../licenses/PROVENANCE_POLICY.md) for mandatory authorship, license, and Steam-independence rules.
