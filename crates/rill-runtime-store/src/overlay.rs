//! Persistent kernel OverlayFS backend using Bubblewrap `--overlay-src` / `--overlay`.
//!
//! Shares an immutable read-only `drive_c/windows` lower layer across all apps
//! using the exact same `(build_digest, arch, deps_key)` base while keeping every
//! app's `upper/`, `work/`, `system.reg`, `user.reg`, and `userdef.reg` private.

use std::fs::{self, File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::store::{StoreError, StoreResult};

/// A single kernel OverlayFS mount passed directly to `bwrap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayMountSpec {
    /// Immutable read-only lower directory (e.g. `<base>/drive_c/windows`).
    pub lower_dir: PathBuf,
    /// Private writable upper directory for this application.
    pub upper_dir: PathBuf,
    /// Private empty kernel workdir on the **same filesystem** as `upper_dir`.
    pub work_dir: PathBuf,
    /// Target path inside the `bwrap` sandbox (e.g. `<prefix>/drive_c/windows`).
    pub merged_target: PathBuf,
}

impl OverlayMountSpec {
    /// Converts this spec into native Bubblewrap CLI arguments.
    pub fn to_bwrap_args(&self) -> Vec<String> {
        vec![
            "--overlay-src".to_owned(),
            self.lower_dir.to_string_lossy().into_owned(),
            "--overlay".to_owned(),
            self.upper_dir.to_string_lossy().into_owned(),
            self.work_dir.to_string_lossy().into_owned(),
            self.merged_target.to_string_lossy().into_owned(),
        ]
    }
}

/// Exclusive advisory `flock` guard preventing two concurrent processes from
/// mounting the same writable OverlayFS `work_dir` unsafely.
#[derive(Debug)]
pub struct OverlayLock {
    _file: File,
    pub lock_path: PathBuf,
}

/// Acquires a non-blocking exclusive `flock` for an app's overlay directory.
/// Fails immediately if another live mount currently owns the same `work_dir`.
#[cfg(target_os = "linux")]
pub fn try_acquire_overlay_lock(overlay_root: &Path) -> StoreResult<OverlayLock> {
    fs::create_dir_all(overlay_root).map_err(|source| StoreError::Io {
        path: overlay_root.to_path_buf(),
        source,
    })?;
    let lock_path = overlay_root.join(".overlay.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|source| StoreError::Io {
            path: lock_path.clone(),
            source,
        })?;
    // SAFETY: file.as_raw_fd() is valid and held for the lifetime of OverlayLock.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return Err(StoreError::OverlayWorkdirBusy(overlay_root.to_path_buf()));
    }
    Ok(OverlayLock {
        _file: file,
        lock_path,
    })
}

/// Prepares a persistent OverlayFS-backed Wine prefix that shares `base_dir/drive_c/windows`
/// read-only while copying only the tiny private registries (`system.reg`, `user.reg`,
/// `userdef.reg`) once (~3.5 MiB total per app).
pub fn prepare_overlay_prefix(
    base_dir: &Path,
    app_prefix: &Path,
) -> StoreResult<OverlayMountSpec> {
    let lower_dir = base_dir.join("drive_c").join("windows");
    if !lower_dir.is_dir() {
        return Err(StoreError::BaseNotFound(lower_dir.display().to_string()));
    }

    let overlay_root = app_prefix.join(".rill-overlay");
    let upper_dir = overlay_root.join("upper");
    let work_dir = overlay_root.join("work");
    let merged_target = app_prefix.join("drive_c").join("windows");

    for dir in [&upper_dir, &work_dir, &merged_target] {
        fs::create_dir_all(dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
    }

    // Ensure dosdevices/c: -> ../drive_c exists inside the private prefix.
    let dosdevices = app_prefix.join("dosdevices");
    fs::create_dir_all(&dosdevices).map_err(|source| StoreError::Io {
        path: dosdevices.clone(),
        source,
    })?;
    let c_drive = dosdevices.join("c:");
    if fs::symlink_metadata(&c_drive).is_err() {
        std::os::unix::fs::symlink("../drive_c", &c_drive).map_err(|source| StoreError::Io {
            path: c_drive,
            source,
        })?;
    }

    // Copy private writable registries & timestamp once (never overwrite existing app state).
    for reg in ["system.reg", "user.reg", "userdef.reg", ".update-timestamp"] {
        let src = base_dir.join(reg);
        let dst = app_prefix.join(reg);
        if src.is_file() && !dst.exists() {
            fs::copy(&src, &dst).map_err(|source| StoreError::Io { path: dst, source })?;
        }
    }

    Ok(OverlayMountSpec {
        lower_dir,
        upper_dir,
        work_dir,
        merged_target,
    })
}
