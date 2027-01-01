# Native Application Setup UI (`rill-wine-setup`)

Implementation: [`crates/rill-setup-ui/`](../crates/rill-setup-ui/) (independent **GTK4 `4.24` / libadwaita `1.10`** helper binary, zero coupling to `Rill-Shell`).

## Architecture & Real-Event Contract

`rill-wine-setup` replaces legacy Wine setup dialogs with a single native helper that consumes **real** [`SetupEvent`](../crates/rill-runtime-store/src/events.rs) JSON lines from `stdin` or `--events-file <path>`:

- **Never simulates progress** or reports fictional installation success.
- **Events rendered**: `BaseInitStarted`, `BaseInitCompleted`, `DependencyVerified`, `DependencyFailed`, `CloneStarted`, `CloneProgress`, `CloneCompleted`, `CleanupCompleted`.
- **UX & accessibility**: Automatic system light/dark theme (libadwaita `AdwStyleManager`), high-DPI scaling, `Escape` keyboard cancellation, error banner with actionable details, and clean `Cancel` / `Close` lifecycle.

## Usage

```bash
# Headless build/runtime check
rill-wine-setup --check

# Drive from a real SetupEvent JSONL stream
RILL_SETUP_APP_NAME="My Windows App" rill-wine-setup --events-file /path/to/events.jsonl
```

## Security Fixes Completed in `Rill-Bridge` (`eeb8f48`)

1. **Fail-closed OverlayFS locking** (`crates/rill-bridge-plugin-host/src/scope.rs`): Opening or locking `<overlay_root>/.overlay.lock` no longer ignores errors silently; any failure returns `BridgeError::LaunchFailed`.
2. **Host-controlled `base_key` resolution** (`crates/rill-bridge-core/src/lib.rs`): Removed arbitrary `lower_path` trust. Overlays now resolve strictly from a validated single-segment `base_key` inside `paths.data_dir/runtime-store/bases/` via `ensure_within_managed_root`.

## Application Installation Flow

```
Open executable -> inspect PE (32/64-bit) -> prepare shared runtime (OverlayFS / reflink / direct)
  -> request explicit AppFS folder grants (ro/rw) -> verify Mono/Gecko/DXVK/VKD3D-Proton SHA-256
  -> launch installer or app inside bwrap + systemd scope
```

## Honest Real-World Validation Status

- **Tested**: `rill-wine-setup` event mapping unit tests, full `Rill-Bridge` `fmt` / `clippy -D warnings` / test suite, and live Win32/D3D11/AppFS/OverlayFS runs on `wine-11.23`.
- **Not yet tested (requires user-authorized installers)**: Legitimate third-party commercial installers such as **CapCut** or **Autodesk Fusion 360** are not shipped in this repository and must be supplied locally for authorized testing.
- **Unmodified custom UIs**: Windows apps with custom-rendered UIs are never forced into native GTK styling.
