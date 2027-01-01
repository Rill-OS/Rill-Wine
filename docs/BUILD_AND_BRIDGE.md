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
1. Against `/usr/bin/wine` (`wine-11.23`): approved `wine v0.1.0` (`sha256: f37a57b4c0746edd870e9cf442390b929168a99dc3217592b64b00f29d2fde43`), `rill-bridge doctor --json` reported `healthy: true` (SQLite registry schema `v6`).
2. Against our compiled WoW64 runner (`/home/aloo/rill/Rill-Wine/build/install/rill-wine-11.23-baseline/bin/wine`) launching `gdiplus_scale_bench_x64.exe`:
   - `Rill-Bridge` imported the PE32+ executable cleanly and **correctly failed closed**:
     `LaunchPlan command '/usr/bin/wine' is not in the host's approved runner allowlist`.
   - Root cause in `Rill-Bridge` `v0.2.0`: `PluginSupervisor` intentionally scrubs host environment variables (including `RILL_BRIDGE_WINE_RUNNER`) and does not yet forward `--wine-runner` into the sandboxed `rill-plugin-wine` process argv.
   - **Security preserved**: No sandbox or allowlist check was disabled. Forwarding an approved runner path explicitly inside `Rill-Bridge`'s `PluginSupervisor` is the proper follow-up fix in `Rill-Bridge`.
