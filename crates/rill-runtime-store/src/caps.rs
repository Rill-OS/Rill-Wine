//! Filesystem capability detection and safe clone strategy selection.
//!
//! Priority order (NEVER uses shared writable hardlinks):
//! 1. `KernelOverlay` — native Bubblewrap `--overlay-src`/`--overlay` (zero FUSE, zero root)
//! 2. `Reflink` — Linux `FICLONE` CoW extents (Btrfs, XFS reflink, bcachefs)
//! 3. `UnprivilegedOverlay` — `fuse-overlayfs` if available
//! 4. `DirectInit` — normal Wine initialization when no actual sharing exists

use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

/// Linux `FICLONE` ioctl number (`_IOW(0x94, 9, int)`).
#[cfg(target_os = "linux")]
const FICLONE: libc::c_ulong = 0x4004_9409;

/// Strategy selected for instantiating a private application environment from an immutable base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneStrategy {
    /// Kernel-native unprivileged OverlayFS via Bubblewrap `--overlay-src` / `--overlay`.
    KernelOverlay,
    /// Per-file copy-on-write clone via Linux `FICLONE` ioctl (Btrfs, XFS reflink, bcachefs).
    Reflink,
    /// Unprivileged FUSE overlay (`fuse-overlayfs`) when installed; never requires root.
    UnprivilegedOverlay,
    /// Normal per-app Wine initialization when the filesystem has no real sharing support.
    DirectInit,
    /// Explicit full copy from a pre-initialized base (opt-in / test utility).
    Copy,
}

/// Detected storage capabilities for a target directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsCapabilities {
    pub fs_type: String,
    pub bwrap_version: Option<String>,
    pub supports_kernel_overlay: bool,
    pub supports_ficlone: bool,
    pub fuse_overlayfs_available: bool,
    pub recommended_strategy: CloneStrategy,
}

/// Detects the installed `bwrap` version string, if present on `PATH`.
pub fn detect_bwrap_version() -> Option<String> {
    let out = Command::new("bwrap").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Probes kernel-supported unprivileged OverlayFS via `bwrap --overlay-src --overlay`
/// directly on `dir` (same filesystem as real upper/work directories).
pub fn probe_bwrap_overlay(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let pid = std::process::id();
    let probe_root = dir.join(format!(".rill-ovl-probe-{pid}"));
    let lower = probe_root.join("lower");
    let upper = probe_root.join("upper");
    let work = probe_root.join("work");
    let merged = probe_root.join("merged");

    let ok = (|| -> bool {
        if fs::create_dir_all(&lower).is_err()
            || fs::create_dir_all(&upper).is_err()
            || fs::create_dir_all(&work).is_err()
            || fs::create_dir_all(&merged).is_err()
        {
            return false;
        }
        if fs::write(lower.join("check"), b"ok").is_err() {
            return false;
        }
        let status = Command::new("bwrap")
            .args([
                "--ro-bind",
                "/usr",
                "/usr",
                "--symlink",
                "usr/bin",
                "/bin",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib",
                "/lib64",
                "--overlay-src",
            ])
            .arg(&lower)
            .arg("--overlay")
            .arg(&upper)
            .arg(&work)
            .arg(&merged)
            .args(["--", "/bin/sh", "-c"])
            .arg(format!(
                "test \"$(cat '{}/check')\" = ok && echo w > '{}/w'",
                merged.display(),
                merged.display()
            ))
            .status();
        matches!(status, Ok(s) if s.success()) && upper.join("w").is_file()
    })();

    let _ = fs::remove_dir_all(&probe_root);
    ok
}

/// Probes whether `dir` supports `FICLONE` copy-on-write reflinks.
#[cfg(target_os = "linux")]
pub fn probe_ficlone(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let pid = std::process::id();
    let src_path = dir.join(format!(".rill-ficlone-src-{pid}"));
    let dst_path = dir.join(format!(".rill-ficlone-dst-{pid}"));

    let result = (|| -> bool {
        let src = match OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&src_path)
        {
            Ok(f) => f,
            Err(_) => return false,
        };
        if std::io::Write::write_all(&mut (&src), b"rill-reflink-probe-4096").is_err() {
            return false;
        }
        let dst = match OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&dst_path)
        {
            Ok(f) => f,
            Err(_) => return false,
        };
        // SAFETY: Both descriptors are valid open regular files for the duration of the ioctl.
        let rc = unsafe { libc::ioctl(dst.as_raw_fd(), FICLONE, src.as_raw_fd()) };
        rc == 0
    })();

    let _ = fs::remove_file(&src_path);
    let _ = fs::remove_file(&dst_path);
    result
}

#[cfg(not(target_os = "linux"))]
pub fn probe_ficlone(_dir: &Path) -> bool {
    false
}

/// Performs a single `FICLONE` ioctl from `src_fd` into `dst_fd`.
#[cfg(target_os = "linux")]
pub(crate) fn ficlone_fd(src_fd: i32, dst_fd: i32) -> bool {
    // SAFETY: Caller supplies valid open regular file descriptors.
    unsafe { libc::ioctl(dst_fd, FICLONE, src_fd) == 0 }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn ficlone_fd(_src_fd: i32, _dst_fd: i32) -> bool {
    false
}

fn detect_fs_type_name(dir: &Path) -> String {
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        let Ok(cpath) = CString::new(dir.to_string_lossy().as_bytes()) else {
            return "unknown".to_owned();
        };
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(cpath.as_ptr(), &mut st) } == 0 {
            return match st.f_type as u64 {
                0x9123_683e => "btrfs".to_owned(),
                0x5846_5342 => "xfs".to_owned(),
                0xef53 => "ext4".to_owned(),
                0x0102_1994 => "tmpfs".to_owned(),
                0xca45_1a4e => "bcachefs".to_owned(),
                0x2fc1_2fc1 => "zfs".to_owned(),
                other => format!("0x{other:x}"),
            };
        }
    }
    "unknown".to_owned()
}

fn fuse_overlayfs_on_path() -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|p| p.join("fuse-overlayfs").is_file())
}

/// Detects actual filesystem and Bubblewrap capabilities and selects the safest
/// real sharing strategy. Falls back to `DirectInit` when no real sharing exists.
pub fn detect_fs_capabilities(dir: &Path) -> FsCapabilities {
    let _ = fs::create_dir_all(dir);
    let fs_type = detect_fs_type_name(dir);
    let bwrap_version = detect_bwrap_version();
    let supports_kernel_overlay = bwrap_version.is_some() && probe_bwrap_overlay(dir);
    let supports_ficlone = probe_ficlone(dir);
    let fuse_overlayfs_available = fuse_overlayfs_on_path();

    let recommended_strategy = if supports_kernel_overlay {
        CloneStrategy::KernelOverlay
    } else if supports_ficlone {
        CloneStrategy::Reflink
    } else if fuse_overlayfs_available {
        CloneStrategy::UnprivilegedOverlay
    } else {
        CloneStrategy::DirectInit
    };

    FsCapabilities {
        fs_type,
        bwrap_version,
        supports_kernel_overlay,
        supports_ficlone,
        fuse_overlayfs_available,
        recommended_strategy,
    }
}
