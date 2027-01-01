//! Path traversal, symlink escape, and boundary validation.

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

    #[error("refusing to mount unrestricted home directory '{0}'")]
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

/// Rejects relative paths, NUL bytes, and parent-directory (`..`) components.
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
