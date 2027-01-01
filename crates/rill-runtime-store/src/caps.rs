//! Filesystem capability detection and safe clone strategy selection.
//!
//! Shared writable hardlinks are intentionally NEVER used because any in-place
//! write would silently corrupt sibling environments and the immutable base.

use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Linux `FICLONE` ioctl number (`_IOW(0x94, 9, int)`).
#[cfg(target_os = "linux")]
const FICLONE: libc::c_ulong = 0x4004_9409;

/// Strategy selected for instantiating a private application environment from an immutable base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneStrategy {
    /// Per-file copy-on-write clone via Linux `FICLONE` ioctl (Btrfs, XFS reflink, bcachefs).
    Reflink,
    /// Unprivileged FUSE overlay (`fuse-overlayfs`) when installed; never requires root.
    UnprivilegedOverlay,
    /// Reliable full copy from the pre-initialized immutable base (e.g. `ext4`, `tmpfs`).
    Copy,
}

/// Detected storage capabilities for a target directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsCapabilities {
    pub fs_type: String,
    pub supports_ficlone: bool,
    pub fuse_overlayfs_available: bool,
    pub recommended_strategy: CloneStrategy,
}

/// Probes whether `dir` supports `FICLONE` copy-on-write reflinks by testing on
/// two tiny temporary files inside `dir` and removing them immediately.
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
        // SAFETY: cpath is NUL-terminated and st is valid writable memory.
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

/// Detects actual filesystem capabilities and selects the safest fast strategy.
/// Never recommends shared writable hardlinks.
pub fn detect_fs_capabilities(dir: &Path) -> FsCapabilities {
    let _ = fs::create_dir_all(dir);
    let fs_type = detect_fs_type_name(dir);
    let supports_ficlone = probe_ficlone(dir);
    let fuse_overlayfs_available = fuse_overlayfs_on_path();
    let recommended_strategy = if supports_ficlone {
        CloneStrategy::Reflink
    } else if fuse_overlayfs_available {
        CloneStrategy::UnprivilegedOverlay
    } else {
        CloneStrategy::Copy
    };
    FsCapabilities {
        fs_type,
        supports_ficlone,
        fuse_overlayfs_available,
        recommended_strategy,
    }
}
