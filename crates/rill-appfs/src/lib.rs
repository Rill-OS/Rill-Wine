//! Unified Application Filesystem v1 (`rill-appfs`).
//!
//! Provides a runtime-agnostic logical filesystem layout (`app://`, `user://`),
//! host XDG resolution, explicit permission-broker mount generation, strict
//! symlink/traversal validation, and Wine prefix projection (with zero FUSE
//! daemon and zero silent unrestricted `$HOME` exposure).
//!
//! Designed to be adopted directly by `Rill-Wine`, `Rill-Android`, and `Rill-Darling`.

pub mod model;
pub mod mount;
pub mod security;
pub mod wine;
pub mod xdg;

pub use model::{AppId, AppLayout, GrantSet, LogicalRoot, UninstallPlan, UserDirs};
pub use mount::{MountSpec, build_app_mounts};
pub use security::{
    AppFsError, AppFsResult, ensure_no_overlapping_mounts, ensure_no_symlink_ancestors,
    ensure_no_traversal, ensure_within_root, open_dir_nofollow, reject_unrestricted_ancestor,
};
pub use wine::{WineProfileMapping, apply_wine_user_layout, render_user_shell_folders_reg};
pub use xdg::{parse_xdg_user_dirs, resolve_app_layout, resolve_user_dirs};
