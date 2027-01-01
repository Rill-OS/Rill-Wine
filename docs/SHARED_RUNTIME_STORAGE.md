# Shared Runtime Storage v1 (`rill-runtime-store`)

Implementation: [`crates/rill-runtime-store/`](../crates/rill-runtime-store/)
Benchmark data: [`benchmarks/results/shared-storage-v1-benchmark.json`](../benchmarks/results/shared-storage-v1-benchmark.json)

## Conventional Wine 11.23 Prefix Disk Usage Analysis

Measured directly on a freshly initialized `wine-11.23` WoW64 prefix (`1,808` files, **`1.7 GiB`** total):

| Component | Size | Share | Classification |
| --- | ---: | ---: | --- |
| `drive_c/windows/system32` | `849 MiB` | ~50% | Immutable runtime base |
| `drive_c/windows/syswow64` | `718 MiB` | ~42% | Immutable runtime base |
| `drive_c/windows/winsxs` | `90 MiB` | ~5% | Immutable runtime base |
| `system.reg` | `3.4 MiB` | <0.2% | **Private writable per-app** |
| `user.reg` | `120 KiB` | <0.01% | **Private writable per-app** |
| `userdef.reg` | `8 KiB` | <0.01% | **Private writable per-app** |

Over **97%** of every Wine prefix is static Windows runtime binaries; only `~3.5 MiB` is private per-application registry state. (Note: our dev build uses Wine's default `-g -O2`, so stripping PE debug symbols will further shrink both the base and every clone.)

## Cloning Strategy & Filesystem Capabilities

Detected automatically via [`detect_fs_capabilities`](../crates/rill-runtime-store/src/caps.rs):

| Filesystem / Tooling | Strategy | Physical Block Sharing | Root Required |
| --- | --- | --- | --- |
| Btrfs / XFS (`reflink=1`) / bcachefs | `Reflink` (`FICLONE` ioctl) | **Yes (CoW extents)** | No |
| `ext4` / other + `fuse-overlayfs` | `UnprivilegedOverlay` | **Yes (lowerdir RO + upperdir RW)** | No |
| `ext4` / `tmpfs` (no `fuse-overlayfs`) | `Copy` (pre-initialized immutable base) | No (full copy, still skips `wineboot --init`) | No |

> **Policy**: Shared writable hardlinks are **never** used, because any in-place write would silently corrupt sibling environments and the immutable base.

## Host Benchmark Environment

- **Filesystem**: `ext4` (`/dev/nvme0n1p6`)
- **`FICLONE` supported**: `false`
- **`fuse-overlayfs` installed**: `false`
- **Active strategy**: `Copy` from pre-initialized immutable base

## Measured Benchmark Results (1, 5, 10, 20 Environments on `ext4`)

Conventional single `wineboot --init`: **`13,446.82 ms`**, base physical size: **`1,690.9 MiB`** (`st_blocks * 512`), isolation verified: **`true`**.

| Environments | Measurement | Envs Physical (MiB) | Base + Envs (MiB) | Total Time (ms) | Mean / Env (ms) | vs Conventional `wineboot --init` |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Direct (`ext4`) | `1,690.9` | `3,381.8` | `1,930.02` | `1,930.02` | **`6.97×` faster** (hot page cache) |
| 5 | Direct (`ext4`) | `8,454.7` | `10,145.6` | `69,891.99` | `13,978.40` | **`0.96×`** (NVMe write-cache saturated) |
| 10 | Projected from 5 real clones | `16,909.0` | `18,599.9` | `139,783.98` | `13,978.40` | **`0.96×`** |
| 20 | Projected from 5 real clones | `33,818.0` | `35,508.9` | `279,567.96` | `13,978.40` | **`0.96×`** |

**Honest takeaway**: Full-copy fallback on `ext4` with unstripped `1.69 GiB` debug-symbol DLLs gives a **6.97×** burst speedup on a single hot-cache clone, but does **not** save physical disk blocks or sustained creation time across many apps. Real multi-app storage & speed wins require:
1. A **`FICLONE`-capable filesystem** (Btrfs, XFS `reflink=1`, bcachefs), **or**
2. **Unprivileged `fuse-overlayfs`** on `ext4` (no root required), **and**
3. **Stripping PE debug symbols** from production Rill-Wine builds.

## Safety, Privacy & UI Integration

- **Private state**: Every cloned prefix receives independent writable `system.reg`, `user.reg`, and `userdef.reg`.
- **No leaked personal mappings**: Symlinks under `drive_c/users/` are stripped when ingesting immutable bases and never copied across apps.
- **Atomic & concurrent-safe**: Staging directories (`.staging-<label>-<pid>-<seq>`) publish via atomic `rename`; aborted staging dirs are removed by `cleanup_stale_staging`.
- **Integrity-verified dependency cache**: `DependencyCache` caches `mono`, `gecko`, `dxvk`, and `vkd3d-proton` under `deps/<kind>/<version>/` with mandatory SHA-256 verification.
- **Structured setup events**: `SetupEvent` emits JSON-serializable events (`BaseInitStarted`, `BaseInitCompleted`, `DependencyVerified`, `DependencyFailed`, `CloneStarted`, `CloneProgress`, `CloneCompleted`, `CleanupCompleted`) for the future native Rill-Wine setup UI.
