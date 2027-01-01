# WoW64 Build & Rill-Bridge Integration

## Versioned Development Build (Never Replaces System Wine)

[`scripts/build-wine.sh`](../scripts/build-wine.sh) compiles the pinned WineHQ source (`.cache/upstream/wine`, `wine-11.23` / `f915d95aac99285ad3fc281045c9ef8e535c39f3`) with new WoW64 support (`--enable-archs=i386,x86_64`) into:

```
build/install/rill-wine-11.23-<profile>/
```

It records `rill-build-manifest.json` inside the install prefix containing:
- `upstream_tag` & `upstream_commit`
- `wow64_mode` (`--enable-archs=i386,x86_64`)
- `source_diff_sha256` (hash of `git diff` on `.cache/upstream/wine`)
- SHA-256 checksums of `bin/wine` and `bin/wineserver`

[`scripts/verify-build.sh`](../scripts/verify-build.sh) verifies that:
- The install path is **not** under `/usr/` and does not resolve to `/usr/bin/wine`.
- `upstream_commit` matches [`upstream.json`](../upstream.json).
- Binary SHA-256 checksums match `rill-build-manifest.json`.
- Expected WoW64 artifacts exist (`x86_64-unix/ntdll.so`, `x86_64-windows/ntdll.dll`, `i386-windows/ntdll.dll`, `x86_64-windows/winewayland.drv`, `i386-windows/winewayland.drv`).

## Required Build Dependencies (Manual Install Required on Host)

On this host, `sudo` requires a password (`SUDO_NOPASSWD=no`), so these missing packages could not be installed non-interactively:

```bash
sudo pacman -S --needed \
  mingw-w64-gcc \
  mingw-w64-binutils \
  mingw-w64-headers \
  mingw-w64-crt \
  mingw-w64-winpthreads \
  vulkan-headers
```

Once installed, build and verify the unmodified baseline:

```bash
./scripts/build-wine.sh baseline
./scripts/verify-build.sh build/install/rill-wine-11.23-baseline
```

## Running Through Rill-Bridge (Sandbox Enforced)

[`scripts/run-with-rill-bridge.sh`](../scripts/run-with-rill-bridge.sh) stages `rill-plugin-wine` and runs it through `Rill-Bridge` with its full existing security boundary:
- SHA-256 plugin approval in SQLite (`rill-bridge plugin approve`)
- Explicit `--allow-runner <path>` allowlist
- `bwrap` sandboxing and `systemd-run --user --scope` enabled (**never** passes `--no-sandbox` or `--no-scope`)

Observed verification results on this host:
1. Against `/usr/bin/wine` (`wine-11.23`): approved `wine v0.1.0`, `rill-bridge doctor --json` reported `healthy: true` (SQLite registry schema `v6`).
2. **End-to-end Rill-Bridge integration fixed (commit in `Rill-Bridge`)**:
   - `runtime_install_root()` in `rill-bridge-plugin-host/src/sandbox.rs` computes the read-only runtime prefix root for approved runners outside `/usr` (refusing `/` and shallow directories like `/opt` or `/home`).
   - `PluginSupervisor::ensure_started` deterministically selects the approved Wine runner (preferring `RILL_BRIDGE_WINE_RUNNER` when approved, else non-`/usr` approved runner), passes `--wine-runner <path>` via explicit argv (preserving `cmd.env_clear()`), mounts the runtime install root read-only in the plugin `bwrap` sandbox, and restarts the plugin if the selected approved runner changes.
   - `rill-bridge-core` and `rill-bridged` append the same read-only runtime install root as a host-controlled mount inside the application `bwrap` sandbox.
   - Verified both architectures launch cleanly through `bwrap` + `systemd-run --user --scope` + SHA-256 plugin approval using `build/install/rill-wine-11.23-staging-gdiplus/bin/wine`:
     - **64-bit (`x86_64`)**: `rill-wine-x64-smoke` (`gdiplus_scale_bench_x64.exe`) — `Launched via plugin 'wine'` (`pid=311747`)
     - **32-bit WoW64 (`x86`)**: `rill-wine-x86-smoke` (`gdiplus_scale_bench_x86.exe`) — `Launched via plugin 'wine'` (`pid=312032`)
   - All 27 tests in `rill-bridge-plugin-host` passed, including `runtime_install_root_handles_usr_shallow_and_custom_prefix`.
