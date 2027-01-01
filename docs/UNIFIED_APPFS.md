# Unified Application Filesystem v1 (`rill-appfs`)

Implementation: [`crates/rill-appfs/`](../crates/rill-appfs/) (reusable, zero-FUSE Rust library).
Benchmark data: [`benchmarks/results/unified-appfs-v1-benchmark.json`](../benchmarks/results/unified-appfs-v1-benchmark.json).

## Wine 11.23 Source Research Findings

Inspected directly in official WineHQ `wine-11.23`:

1. **Known folders & XDG symlinks (`dlls/shell32/shellpath.c`)**:
   - `_SHCreateSymbolicLink` (lines 2866–2893) symlinks `CSIDL_PERSONAL`, `CSIDL_DESKTOPDIRECTORY`, `CSIDL_MYPICTURES`, `CSIDL_MYVIDEO`, `CSIDL_MYMUSIC`, `CSIDL_DOWNLOADS`, and `CSIDL_TEMPLATES` to `XDG_*_DIR` env vars.
   - **Quirk**: Wine's fallback for `XDG_VIDEOS_DIR` is **`$HOME/Movies`** (macOS naming), not standard Linux `$HOME/Videos`.
   - `SHGetFolderPathW` reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders` (overriding `HKLM` and syncing legacy `Shell Folders`).
2. **DOS-to-Unix translation (`dlls/ntdll/unix/file.c`)**:
   - Maps `C:` via `dosdevices/c:` → `../drive_c` and `Z:` via `dosdevices/z:` → `/`.
3. **Sandbox limitation**:
   - Under `Rill-Bridge`'s `bwrap` sandbox (without unrestricted `HomeRead`/`HomeWrite`), default symlinks into `$HOME` dangle or leak unrestricted home access.

## Architecture (Zero FUSE, Host-Controlled)

`rill-appfs` defines a runtime-agnostic logical layout backed by standard Linux primitives (XDG paths, `bwrap --ro-bind`/`--bind`, symlinks inside `drive_c/users/<user>/`, and `.reg` folder alignment):

| Logical Root | Host Location | Sandbox Mode | Wine Projection |
| --- | --- | --- | --- |
| `app://install/` | `$XDG_DATA_HOME/rill-bridge/apps/<id>` | **read-only** | Read-only app dir |
| `app://data/` | `$XDG_DATA_HOME/rill-apps/<id>/{Roaming,Local}` | read-write | `AppData/Roaming`, `AppData/Local` |
| `app://config/` | `$XDG_CONFIG_HOME/rill-apps/<id>` | read-write | Native XDG config dir |
| `app://cache/` | `$XDG_CACHE_HOME/rill-apps/<id>` | read-write | `AppData/Local/Temp` |
| `user://documents/` | `$XDG_DOCUMENTS_DIR` (`~/Documents`) | granted only | `Documents` |
| `user://downloads/` | `$XDG_DOWNLOAD_DIR` (`~/Downloads`) | granted only | `Downloads` |
| `user://desktop/` | `$XDG_DESKTOP_DIR` (`~/Desktop`) | granted only | `Desktop` |
| `user://pictures/` | `$XDG_PICTURES_DIR` (`~/Pictures`) | granted only | `Pictures` |
| `user://videos/` | `$XDG_VIDEOS_DIR` (`~/Videos`) | granted only | `Videos` |
| `user://music/` | `$XDG_MUSIC_DIR` (`~/Music`) | granted only | `Music` |

Wine's internal compatibility structures (`system.reg`, `user.reg`, `drive_c/windows`, `dosdevices/`) stay preserved inside `runtime_compat_dir`.

## Security Guarantees

- **No silent unrestricted `$HOME`**: Granting `user://documents/` mounts **only** `Documents`. Any misconfigured XDG dir resolving to `$HOME` is rejected (`AppFsError::UnrestrictedHomeRejected`).
- **Traversal & symlink escape protection**: `ensure_no_traversal` rejects `..` and NUL bytes; `ensure_within_root` canonicalizes both paths and fails closed on escapes.
- **Preserves existing user files**: `ensure_safe_symlink` refuses to overwrite any non-empty real directory or regular file (`AppFsError::ExistingUserDataPreserved`).
- **Safe uninstallation**: `AppLayout::uninstall_plan` never includes any `user://` directory (`touches_personal_user_dirs == false`).

## End-to-End Benchmark vs Conventional Wine (`wine-11.23` WoW64)

Probe source: [`benchmarks/appfs_probe.c`](../benchmarks/appfs_probe.c) (tests `SHGetKnownFolderPath` for all 6 user folders + `RoamingAppData`, `CSIDL_PERSONAL`, UTF-16 non-ASCII filename with spaces `Rill Test — Café.txt`, 50× writes, readback, and `rill_settings.ini` persistence).

| Metric | Conventional Wine | Unified AppFS v1 | Delta |
| --- | ---: | ---: | ---: |
| Prefix init time (ms) | 11883.39 | 11876.73 | **−6.66 ms** (zero overhead) |
| Prefix disk usage (KiB) | 1730712 | 1730708 | **−4 KiB** (zero duplication) |
| `x64` 50× doc write (ms) | 9.45 | 1.53 | **OK** (no regression) |
| `x86` WoW64 50× doc write (ms) | 4.96 | 3.42 | **OK** (no regression) |
| Doc visible from Linux (`My Documents/Rill Test — Café.txt`) | N/A | **`true`** | Byte-identical |
| Settings persisted in native `app://data/rill_settings.ini` | N/A | **`true`** | Byte-identical |
| Known-folder APIs (`x64` & `x86` WoW64) | OK | **OK** | All 7 + `CSIDL_PERSONAL` match |

> Note: On Wine 11.23, `drive_c/users/` contains `Public`, `Default`, and `<unix-user>`; projection must target `<unix-user>` (never `Default` or `Public`).

## Reuse by `Rill-Android` and `Rill-Darling`

Only `wine.rs` is Wine-specific. The core model (`LogicalRoot`, `AppLayout`, `UserDirs`, `GrantSet`, `MountSpec`, `UninstallPlan`, XDG resolver, and security validators) can be imported directly by:
- **`Rill-Android`**: map `app://data/` → app-private data, `app://cache/` → cache, granted `user://*` → scoped storage / SAF mounts.
- **`Rill-Darling`**: map `app://data/` → `~/Library/Application Support/<id>`, `app://config/` → `~/Library/Preferences/<id>`, `app://cache/` → `~/Library/Caches/<id>`, granted `user://*` → `~/Documents`, etc.
