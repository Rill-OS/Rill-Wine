//! Path traversal, symlink-ancestor, overlap, and unrestricted-home protection.

use std::fs;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppFsError {
    #[error("invalid application id '{0}'")]
    InvalidAppId(String),

    #[error("path traversal rejected: '{0}'")]
    PathTraversal(PathBuf),

    #[error("path '{path}' escapes root '{root}'")]
    EscapesRoot { path: PathBuf, root: PathBuf },

    #[error("symlinked ancestor rejected along path '{path}' (ancestor: '{ancestor}')")]
    SymlinkedAncestor { path: PathBuf, ancestor: PathBuf },

    #[error("overlapping mount paths rejected: '{first}' and '{second}'")]
    OverlappingMount { first: PathBuf, second: PathBuf },

    #[error("refusing to mount unrestricted home or ancestor directory '{0}'")]
    UnrestrictedHomeRejected(PathBuf),

    #[error("refusing to overwrite existing non-symlink user directory '{0}'")]
    ExistingUserDataPreserved(PathBuf),

    #[error("filesystem error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type AppFsResult<T> = Result<T, AppFsError>;

/// Rejects NUL bytes and parent-directory (`..`) components.
pub fn ensure_no_traversal(path: &Path) -> AppFsResult<()> {
    let raw = path.to_string_lossy();
    if raw.contains('\0') {
        return Err(AppFsError::PathTraversal(path.to_path_buf()));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(AppFsError::PathTraversal(path.to_path_buf()));
        }
    }
    Ok(())
}

/// Rejects any path that equals `/`, equals `$HOME`, or is an ancestor of `$HOME`
/// (e.g. `/home`). Prevents misconfigured XDG dirs from exposing unrestricted home.
pub fn reject_unrestricted_ancestor(candidate: &Path, home: &Path) -> AppFsResult<()> {
    ensure_no_traversal(candidate)?;
    if !candidate.is_absolute() {
        return Err(AppFsError::PathTraversal(candidate.to_path_buf()));
    }
    let norm_cand = fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
    let norm_home = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    if norm_cand == Path::new("/") || norm_home.starts_with(&norm_cand) {
        return Err(AppFsError::UnrestrictedHomeRejected(norm_cand));
    }
    Ok(())
}

/// Rejects symlinked ancestor components along `path` relative to `base_root`
/// (prevents TOCTOU directory-swap attacks inside managed prefixes/mounts).
pub fn ensure_no_symlink_ancestors(path: &Path, base_root: &Path) -> AppFsResult<()> {
    ensure_no_traversal(path)?;
    let rel = path
        .strip_prefix(base_root)
        .map_err(|_| AppFsError::EscapesRoot {
            path: path.to_path_buf(),
            root: base_root.to_path_buf(),
        })?;
    let mut cur = base_root.to_path_buf();
    for comp in rel.components() {
        if let Component::Normal(part) = comp {
            cur.push(part);
            match fs::symlink_metadata(&cur) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(AppFsError::SymlinkedAncestor {
                        path: path.to_path_buf(),
                        ancestor: cur,
                    });
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(source) => {
                    return Err(AppFsError::Io { path: cur, source });
                }
            }
        }
    }
    Ok(())
}

/// Rejects any pair of mount paths where one contains or equals the other,
/// preventing child mounts from shadowing or weakening parent RO/RW boundaries.
pub fn ensure_no_overlapping_mounts(paths: &[PathBuf]) -> AppFsResult<()> {
    for i in 0..paths.len() {
        for j in (i + 1)..paths.len() {
            let a = &paths[i];
            let b = &paths[j];
            if a.starts_with(b) || b.starts_with(a) {
                return Err(AppFsError::OverlappingMount {
                    first: a.clone(),
                    second: b.clone(),
                });
            }
        }
    }
    Ok(())
}

/// Ensures `candidate` resolves inside `root`, defending against both `..`
/// traversal and symlink escapes.
pub fn ensure_within_root(candidate: &Path, root: &Path) -> AppFsResult<PathBuf> {
    ensure_no_traversal(candidate)?;
    let canonical_root = fs::canonicalize(root).map_err(|source| AppFsError::Io {
        path: root.to_path_buf(),
        source,
    })?;
    let canonical_candidate = fs::canonicalize(candidate).map_err(|source| AppFsError::Io {
        path: candidate.to_path_buf(),
        source,
    })?;
    if !canonical_candidate.starts_with(&canonical_root) {
        return Err(AppFsError::EscapesRoot {
            path: canonical_candidate,
            root: canonical_root,
        });
    }
    Ok(canonical_candidate)
}

/// Opens a directory without following a symlink at the final path component
/// (`O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC`).
///
/// Note on TOCTOU: path-based symlink checks (`ensure_no_symlink_ancestors`)
/// cannot by themselves prevent concurrent directory swaps by an attacker with
/// write access to a parent directory. For race-free traversal, callers on Linux
/// should retain the returned file descriptor (`openat` / `openat2` with
/// `RESOLVE_NO_SYMLINKS`) rather than re-resolving string paths.
#[cfg(unix)]
pub fn open_dir_nofollow(path: &Path) -> AppFsResult<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    ensure_no_traversal(path)?;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc_o_directory() | libc_o_nofollow() | libc_o_cloexec())
        .open(path)
        .map_err(|source| AppFsError::Io {
            path: path.to_path_buf(),
            source,
        })
}

#[cfg(unix)]
const fn libc_o_directory() -> i32 {
    0o0200000
}

#[cfg(unix)]
const fn libc_o_nofollow() -> i32 {
    0o0400000
}

#[cfg(unix)]
const fn libc_o_cloexec() -> i32 {
    0o2000000
}
