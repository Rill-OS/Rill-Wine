//! Host-controlled bind-mount specifications (`bwrap`-compatible, zero FUSE).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{AppLayout, GrantSet, LogicalRoot, UserDirs};
use crate::security::{
    AppFsResult, ensure_no_overlapping_mounts, ensure_no_traversal, reject_unrestricted_ancestor,
};

/// A single host-enforced bind mount for an application sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountSpec {
    pub logical_root: LogicalRoot,
    pub host_path: PathBuf,
    pub target_path: PathBuf,
    pub read_only: bool,
}

impl MountSpec {
    /// Formats this mount as `bwrap` CLI arguments (`--ro-bind` or `--bind`).
    pub fn to_bwrap_args(&self) -> Vec<String> {
        let flag = if self.read_only { "--ro-bind" } else { "--bind" };
        vec![
            flag.to_owned(),
            self.host_path.to_string_lossy().into_owned(),
            self.target_path.to_string_lossy().into_owned(),
        ]
    }
}

/// Builds the exact least-privilege mount list for an application.
///
/// Security invariants:
/// - `app://install/` is always mounted **read-only**.
/// - `app://data/`, `app://config/`, `app://cache/` are mounted **read-write**.
/// - Only explicitly granted `user://` roots are mounted.
/// - Granting any `user://` root NEVER mounts unrestricted `$HOME`.
pub fn build_app_mounts(
    layout: &AppLayout,
    user_dirs: &UserDirs,
    grants: &GrantSet,
) -> AppFsResult<Vec<MountSpec>> {
    let mut mounts = vec![
        MountSpec {
            logical_root: LogicalRoot::AppInstall,
            host_path: layout.install_dir.clone(),
            target_path: layout.install_dir.clone(),
            read_only: true,
        },
        MountSpec {
            logical_root: LogicalRoot::AppData,
            host_path: layout.data_dir.clone(),
            target_path: layout.data_dir.clone(),
            read_only: false,
        },
        MountSpec {
            logical_root: LogicalRoot::AppConfig,
            host_path: layout.config_dir.clone(),
            target_path: layout.config_dir.clone(),
            read_only: false,
        },
        MountSpec {
            logical_root: LogicalRoot::AppCache,
            host_path: layout.cache_dir.clone(),
            target_path: layout.cache_dir.clone(),
            read_only: false,
        },
    ];

    for root in LogicalRoot::ALL_USER_ROOTS {
        let Some(read_only) = grants.access_for(root) else {
            continue;
        };
        let Some(host_path) = user_dirs.path_for(root) else {
            continue;
        };
        ensure_no_traversal(host_path)?;
        reject_unrestricted_ancestor(host_path, &user_dirs.home)?;
        mounts.push(MountSpec {
            logical_root: root,
            host_path: host_path.clone(),
            target_path: host_path.clone(),
            read_only,
        });
    }

    let check_paths: Vec<PathBuf> = mounts.iter().map(|m| m.host_path.clone()).collect();
    ensure_no_overlapping_mounts(&check_paths)?;

    Ok(mounts)
}
