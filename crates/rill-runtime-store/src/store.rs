//! Immutable base environment management, safe cloning, locking, and physical block accounting.

use std::collections::HashSet;
use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::caps::{CloneStrategy, detect_fs_capabilities, ficlone_fd};
use crate::events::{EventSink, SetupEvent};

static STAGING_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid base key component '{0}'")]
    InvalidKey(String),

    #[error("base environment not found: '{0}'")]
    BaseNotFound(String),

    #[error("dependency missing: '{0}'")]
    DependencyMissing(String),

    #[error("integrity verification failed for '{name}': expected {expected}, got {actual}")]
    IntegrityMismatch {
        name: String,
        expected: String,
        actual: String,
    },

    #[error("target environment already exists: '{0}'")]
    TargetExists(PathBuf),

    #[error("overlay workdir is already locked by another active mount: '{0}'")]
    OverlayWorkdirBusy(PathBuf),

    #[error("filesystem error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type StoreResult<T> = Result<T, StoreError>;

fn validate_key_part(part: &str) -> StoreResult<()> {
    if part.is_empty()
        || part == "."
        || part == ".."
        || !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(StoreError::InvalidKey(part.to_owned()));
    }
    Ok(())
}

/// Canonical identifier for an immutable, pre-initialized base Wine environment.
/// Keyed by exact build digest (not just version string), architecture, and dependency set.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BaseKey {
    pub build_digest: String,
    pub arch: String,
    pub deps_key: String,
}

impl BaseKey {
    pub fn new(build_digest: &str, arch: &str, deps_key: &str) -> StoreResult<Self> {
        validate_key_part(build_digest)?;
        validate_key_part(arch)?;
        validate_key_part(deps_key)?;
        Ok(Self {
            build_digest: build_digest.to_owned(),
            arch: arch.to_owned(),
            deps_key: deps_key.to_owned(),
        })
    }

    pub fn dir_name(&self) -> String {
        format!("{}__{}__{}", self.build_digest, self.arch, self.deps_key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseManifest {
    pub key: BaseKey,
    pub files: u64,
    pub physical_bytes: u64,
    pub immutable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneReport {
    pub base_key: String,
    pub target_dir: PathBuf,
    pub strategy: CloneStrategy,
    pub files_cloned: u64,
    pub reflinked_files: u64,
    pub copied_files: u64,
    pub skipped_personal_symlinks: u64,
    pub duration_ms: u64,
}

/// Measures actual **physical disk blocks** consumed under `root` (`st_blocks * 512`),
/// deduplicating hardlinked inodes by `(st_dev, st_ino)`. Apparent size is never reported.
pub fn measure_physical_bytes(root: &Path) -> StoreResult<u64> {
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(source) => return Err(StoreError::Io { path: dir, source }),
        };
        for entry in entries {
            let entry = entry.map_err(|source| StoreError::Io {
                path: dir.clone(),
                source,
            })?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })?;
            let inode = (meta.dev(), meta.ino());
            if meta.file_type().is_dir() {
                if seen_inodes.insert(inode) {
                    total += meta.blocks() * 512;
                }
                stack.push(path);
            } else if seen_inodes.insert(inode) {
                total += meta.blocks() * 512;
            }
        }
    }
    Ok(total)
}

/// Manages immutable base Wine environments under `<root>/bases/`.
pub struct RuntimeStore {
    root: PathBuf,
}

impl RuntimeStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn bases_dir(&self) -> PathBuf {
        self.root.join("bases")
    }

    pub fn base_path(&self, key: &BaseKey) -> PathBuf {
        self.bases_dir().join(key.dir_name())
    }

    fn staging_path(&self, parent: &Path, label: &str) -> PathBuf {
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        parent.join(format!(".staging-{label}-{}-{seq}", std::process::id()))
    }

    /// Recursively clones `src` into `dst`, using `FICLONE` reflinks when enabled
    /// and falling back to regular byte copies. NEVER uses shared writable hardlinks.
    ///
    /// Skips symlinks inside `drive_c/users/` pointing outside the prefix so personal
    /// filesystem mappings and user secrets are never copied into other environments.
    fn clone_tree(
        src: &Path,
        dst: &Path,
        allow_reflink: bool,
        target_label: &str,
        sink: &dyn EventSink,
    ) -> StoreResult<(u64, u64, u64, u64)> {
        let mut files_cloned = 0u64;
        let mut reflinked = 0u64;
        let mut copied = 0u64;
        let mut skipped_personal = 0u64;
        let mut bytes_done = 0u64;

        fn walk(
            base_src: &Path,
            cur_src: &Path,
            cur_dst: &Path,
            allow_reflink: bool,
            target_label: &str,
            sink: &dyn EventSink,
            files_cloned: &mut u64,
            reflinked: &mut u64,
            copied: &mut u64,
            skipped_personal: &mut u64,
            bytes_done: &mut u64,
        ) -> StoreResult<()> {
            fs::create_dir_all(cur_dst).map_err(|source| StoreError::Io {
                path: cur_dst.to_path_buf(),
                source,
            })?;
            for entry in fs::read_dir(cur_src).map_err(|source| StoreError::Io {
                path: cur_src.to_path_buf(),
                source,
            })? {
                let entry = entry.map_err(|source| StoreError::Io {
                    path: cur_src.to_path_buf(),
                    source,
                })?;
                let sp = entry.path();
                let rel = sp.strip_prefix(base_src).unwrap_or(&sp);
                let dp = cur_dst.join(entry.file_name());
                let meta = fs::symlink_metadata(&sp).map_err(|source| StoreError::Io {
                    path: sp.clone(),
                    source,
                })?;

                if meta.file_type().is_symlink() {
                    // Never clone personal user folder symlinks out of a base environment.
                    if rel.starts_with("drive_c/users") {
                        *skipped_personal += 1;
                        continue;
                    }
                    let link_target = fs::read_link(&sp).map_err(|source| StoreError::Io {
                        path: sp.clone(),
                        source,
                    })?;
                    std::os::unix::fs::symlink(&link_target, &dp).map_err(|source| {
                        StoreError::Io {
                            path: dp.clone(),
                            source,
                        }
                    })?;
                    continue;
                }

                if meta.file_type().is_dir() {
                    walk(
                        base_src,
                        &sp,
                        &dp,
                        allow_reflink,
                        target_label,
                        sink,
                        files_cloned,
                        reflinked,
                        copied,
                        skipped_personal,
                        bytes_done,
                    )?;
                    continue;
                }

                if meta.file_type().is_file() {
                    // Skip base metadata manifest when cloning into an app prefix.
                    if rel == Path::new(".rill-base-manifest.json") {
                        continue;
                    }
                    let mut did_reflink = false;
                    if allow_reflink {
                        let sf = File::open(&sp).map_err(|source| StoreError::Io {
                            path: sp.clone(),
                            source,
                        })?;
                        let df = File::create(&dp).map_err(|source| StoreError::Io {
                            path: dp.clone(),
                            source,
                        })?;
                        if ficlone_fd(sf.as_raw_fd(), df.as_raw_fd()) {
                            did_reflink = true;
                        } else {
                            drop(df);
                            drop(sf);
                            fs::copy(&sp, &dp).map_err(|source| StoreError::Io {
                                path: dp.clone(),
                                source,
                            })?;
                        }
                    } else {
                        fs::copy(&sp, &dp).map_err(|source| StoreError::Io {
                            path: dp.clone(),
                            source,
                        })?;
                    }
                    // Preserve executable permissions & keep cloned files privately writable.
                    let mode = meta.mode() | 0o200;
                    let _ = fs::set_permissions(&dp, fs::Permissions::from_mode(mode));
                    *files_cloned += 1;
                    *bytes_done += meta.len();
                    if did_reflink {
                        *reflinked += 1;
                    } else {
                        *copied += 1;
                    }
                    if (*files_cloned).is_multiple_of(250) {
                        sink.emit(SetupEvent::CloneProgress {
                            target: target_label.to_owned(),
                            files_done: *files_cloned,
                            bytes_done: *bytes_done,
                        });
                    }
                }
            }
            Ok(())
        }

        walk(
            src,
            src,
            dst,
            allow_reflink,
            target_label,
            sink,
            &mut files_cloned,
            &mut reflinked,
            &mut copied,
            &mut skipped_personal,
            &mut bytes_done,
        )?;
        Ok((files_cloned, reflinked, copied, skipped_personal))
    }

    /// Registers an immutable pre-initialized base environment from `source_prefix`
    /// atomically (safe under concurrent callers and interrupted operations).
    pub fn ensure_base_from_dir(
        &self,
        key: &BaseKey,
        source_prefix: &Path,
        sink: &dyn EventSink,
    ) -> StoreResult<BaseManifest> {
        let base_dir = self.base_path(key);
        let manifest_path = base_dir.join(".rill-base-manifest.json");
        if manifest_path.is_file() {
            let text = fs::read_to_string(&manifest_path).map_err(|source| StoreError::Io {
                path: manifest_path.clone(),
                source,
            })?;
            if let Ok(m) = serde_json::from_str::<BaseManifest>(&text) {
                return Ok(m);
            }
        }

        let bases_dir = self.bases_dir();
        fs::create_dir_all(&bases_dir).map_err(|source| StoreError::Io {
            path: bases_dir.clone(),
            source,
        })?;

        sink.emit(SetupEvent::BaseInitStarted {
            base_key: key.dir_name(),
        });
        let started = Instant::now();
        let caps = detect_fs_capabilities(&bases_dir);
        let staging = self.staging_path(&bases_dir, &key.dir_name());

        let cloned = Self::clone_tree(
            source_prefix,
            &staging,
            caps.supports_ficlone,
            &key.dir_name(),
            sink,
        );
        let (files_cloned, _, _, _) = match cloned {
            Ok(res) => res,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        };

        let physical_bytes = measure_physical_bytes(&staging)?;
        let manifest = BaseManifest {
            key: key.clone(),
            files: files_cloned,
            physical_bytes,
            immutable: true,
        };
        let stage_manifest = staging.join(".rill-base-manifest.json");
        fs::write(
            &stage_manifest,
            serde_json::to_string_pretty(&manifest).unwrap() + "\n",
        )
        .map_err(|source| StoreError::Io {
            path: stage_manifest,
            source,
        })?;

        // Atomic publish: if a concurrent creator won the race, discard our staging dir.
        if base_dir.exists() {
            let _ = fs::remove_dir_all(&staging);
        } else if let Err(source) = fs::rename(&staging, &base_dir) {
            let _ = fs::remove_dir_all(&staging);
            if !base_dir.join(".rill-base-manifest.json").is_file() {
                return Err(StoreError::Io {
                    path: base_dir,
                    source,
                });
            }
        }

        sink.emit(SetupEvent::BaseInitCompleted {
            base_key: key.dir_name(),
            duration_ms: started.elapsed().as_millis() as u64,
        });
        Ok(manifest)
    }

    /// Instantiates a private, isolated application prefix from immutable base `key`
    /// using atomic staging + rename.
    pub fn clone_prefix(
        &self,
        key: &BaseKey,
        target_dir: &Path,
        sink: &dyn EventSink,
    ) -> StoreResult<CloneReport> {
        let base_dir = self.base_path(key);
        if !base_dir.join(".rill-base-manifest.json").is_file() {
            return Err(StoreError::BaseNotFound(key.dir_name()));
        }
        if target_dir.exists() {
            return Err(StoreError::TargetExists(target_dir.to_path_buf()));
        }
        let parent = target_dir.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|source| StoreError::Io {
            path: parent.to_path_buf(),
            source,
        })?;

        let caps = detect_fs_capabilities(parent);
        let strategy = if caps.supports_ficlone {
            CloneStrategy::Reflink
        } else {
            CloneStrategy::Copy
        };

        sink.emit(SetupEvent::CloneStarted {
            base_key: key.dir_name(),
            target: target_dir.to_string_lossy().into_owned(),
            strategy,
        });
        let started = Instant::now();
        let staging = self.staging_path(parent, "env");
        let res = Self::clone_tree(
            &base_dir,
            &staging,
            strategy == CloneStrategy::Reflink,
            &target_dir.to_string_lossy(),
            sink,
        );
        let (files_cloned, reflinked_files, copied_files, skipped_personal_symlinks) = match res {
            Ok(v) => v,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        };

        if let Err(source) = fs::rename(&staging, target_dir) {
            let _ = fs::remove_dir_all(&staging);
            return Err(StoreError::Io {
                path: target_dir.to_path_buf(),
                source,
            });
        }

        let duration_ms = started.elapsed().as_millis() as u64;
        sink.emit(SetupEvent::CloneCompleted {
            target: target_dir.to_string_lossy().into_owned(),
            strategy,
            files_cloned,
            reflinked_files,
            copied_files,
            duration_ms,
        });

        Ok(CloneReport {
            base_key: key.dir_name(),
            target_dir: target_dir.to_path_buf(),
            strategy,
            files_cloned,
            reflinked_files,
            copied_files,
            skipped_personal_symlinks,
            duration_ms,
        })
    }

    /// Removes orphaned `.staging-*` directories left by interrupted operations.
    pub fn cleanup_stale_staging(&self, sink: &dyn EventSink) -> StoreResult<usize> {
        let mut removed = 0usize;
        let bases_dir = self.bases_dir();
        if bases_dir.is_dir() {
            for entry in fs::read_dir(&bases_dir).map_err(|source| StoreError::Io {
                path: bases_dir.clone(),
                source,
            })? {
                let entry = entry.map_err(|source| StoreError::Io {
                    path: bases_dir.clone(),
                    source,
                })?;
                if entry.file_name().to_string_lossy().starts_with(".staging-") {
                    let _ = fs::remove_dir_all(entry.path());
                    removed += 1;
                }
            }
        }
        sink.emit(SetupEvent::CleanupCompleted {
            removed_bases: 0,
            removed_staging: removed,
        });
        Ok(removed)
    }
}
