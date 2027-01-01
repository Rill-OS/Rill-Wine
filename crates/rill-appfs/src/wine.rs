//! Wine profile projection layer (zero FUSE, preserves system.reg / drive_c/windows).
//!
//! Projects explicitly granted `user://` directories and native XDG `app://`
//! directories into `drive_c/users/<wine_user>/` via symlinks and generates the
//! matching `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders`
//! registry fragment.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{AppLayout, GrantSet, LogicalRoot, UserDirs};
use crate::security::{
    AppFsError, AppFsResult, ensure_no_symlink_ancestors, reject_unrestricted_ancestor,
};

/// Mapping of a single Windows profile folder to its native host directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WineProfileMapping {
    pub windows_relative: String,
    pub host_target: PathBuf,
    pub read_only: bool,
}

/// Ensures `link_path` is a symlink pointing to `target`, NEVER deleting a
/// non-empty real user directory that might contain existing personal files.
fn ensure_safe_symlink(link_path: &Path, target: &Path) -> AppFsResult<()> {
    if let Some(parent) = link_path.parent() {
        fs::create_dir_all(parent).map_err(|source| AppFsError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    match fs::symlink_metadata(link_path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if let Ok(existing) = fs::read_link(link_path)
                && existing == target
            {
                return Ok(());
            }
            fs::remove_file(link_path).map_err(|source| AppFsError::Io {
                path: link_path.to_path_buf(),
                source,
            })?;
        }
        Ok(meta) if meta.is_dir() => {
            let mut entries = fs::read_dir(link_path).map_err(|source| AppFsError::Io {
                path: link_path.to_path_buf(),
                source,
            })?;
            if entries.next().is_some() {
                return Err(AppFsError::ExistingUserDataPreserved(
                    link_path.to_path_buf(),
                ));
            }
            fs::remove_dir(link_path).map_err(|source| AppFsError::Io {
                path: link_path.to_path_buf(),
                source,
            })?;
        }
        Ok(_) => {
            return Err(AppFsError::ExistingUserDataPreserved(
                link_path.to_path_buf(),
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(AppFsError::Io {
                path: link_path.to_path_buf(),
                source,
            });
        }
    }

    symlink(target, link_path).map_err(|source| AppFsError::Io {
        path: link_path.to_path_buf(),
        source,
    })
}

/// Projects `app://` and explicitly granted `user://` directories into a Wine
/// prefix's `drive_c/users/<wine_user>/` without touching `system.reg`,
/// `user.reg`, or `drive_c/windows`.
pub fn apply_wine_user_layout(
    layout: &AppLayout,
    user_dirs: &UserDirs,
    grants: &GrantSet,
    wine_user: &str,
) -> AppFsResult<Vec<WineProfileMapping>> {
    if wine_user.is_empty()
        || wine_user.contains('/')
        || wine_user.contains('\\')
        || wine_user == ".."
    {
        return Err(AppFsError::InvalidAppId(wine_user.to_owned()));
    }

    // Create standard native XDG app data subdirectories (no fictional directories).
    let roaming_dir = layout.data_dir.join("Roaming");
    let local_dir = layout.data_dir.join("Local");
    for dir in [&roaming_dir, &local_dir, &layout.config_dir, &layout.cache_dir] {
        fs::create_dir_all(dir).map_err(|source| AppFsError::Io {
            path: dir.clone(),
            source,
        })?;
    }

    let profile_dir = layout
        .runtime_compat_dir
        .join("drive_c")
        .join("users")
        .join(wine_user);
    fs::create_dir_all(&profile_dir).map_err(|source| AppFsError::Io {
        path: profile_dir.clone(),
        source,
    })?;
    // Guard against symlinked ancestors inside drive_c/users/<user>.
    ensure_no_symlink_ancestors(&profile_dir, &layout.runtime_compat_dir)?;

    let mut mappings = Vec::new();

    // Standard Windows AppData folders only (no fictional AppData/Local/RillConfig).
    let app_pairs = [
        ("AppData/Roaming", &roaming_dir),
        ("AppData/Local", &local_dir),
    ];
    for (rel, target) in app_pairs {
        let link = profile_dir.join(rel);
        ensure_safe_symlink(&link, target)?;
        mappings.push(WineProfileMapping {
            windows_relative: rel.to_owned(),
            host_target: target.clone(),
            read_only: false,
        });
    }
    // Map standard AppData/Local/Temp to disposable XDG cache directory.
    ensure_safe_symlink(&local_dir.join("Temp"), &layout.cache_dir)?;
    mappings.push(WineProfileMapping {
        windows_relative: "AppData/Local/Temp".to_owned(),
        host_target: layout.cache_dir.clone(),
        read_only: false,
    });

    // Project ONLY explicitly granted user:// directories.
    let user_pairs = [
        (LogicalRoot::UserDocuments, "Documents"),
        (LogicalRoot::UserDownloads, "Downloads"),
        (LogicalRoot::UserDesktop, "Desktop"),
        (LogicalRoot::UserPictures, "Pictures"),
        (LogicalRoot::UserVideos, "Videos"),
        (LogicalRoot::UserMusic, "Music"),
    ];
    for (root, win_rel) in user_pairs {
        let link_path = profile_dir.join(win_rel);
        let Some(read_only) = grants.access_for(root) else {
            // Permission revoked: remove ONLY our symlink, never real user directories/files.
            if let Ok(meta) = fs::symlink_metadata(&link_path)
                && meta.file_type().is_symlink()
            {
                let _ = fs::remove_file(&link_path);
            }
            continue;
        };
        let Some(host_target) = user_dirs.path_for(root) else {
            continue;
        };
        reject_unrestricted_ancestor(host_target, &user_dirs.home)?;
        ensure_safe_symlink(&link_path, host_target)?;
        mappings.push(WineProfileMapping {
            windows_relative: win_rel.to_owned(),
            host_target: host_target.clone(),
            read_only,
        });
    }

    Ok(mappings)
}

/// Renders a Windows `.reg` snippet aligning `User Shell Folders` with the
/// projected profile directory so known-folder APIs and legacy registry readers
/// agree with direct `C:\users\<user>\...` access.
pub fn render_user_shell_folders_reg(wine_user: &str) -> String {
    format!(
        "Windows Registry Editor Version 5.00\r\n\r\n\
         [HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders]\r\n\
         \"AppData\"=\"C:\\\\users\\\\{u}\\\\AppData\\\\Roaming\"\r\n\
         \"Local AppData\"=\"C:\\\\users\\\\{u}\\\\AppData\\\\Local\"\r\n\
         \"Personal\"=\"C:\\\\users\\\\{u}\\\\Documents\"\r\n\
         \"Desktop\"=\"C:\\\\users\\\\{u}\\\\Desktop\"\r\n\
         \"My Pictures\"=\"C:\\\\users\\\\{u}\\\\Pictures\"\r\n\
         \"My Video\"=\"C:\\\\users\\\\{u}\\\\Videos\"\r\n\
         \"My Music\"=\"C:\\\\users\\\\{u}\\\\Music\"\r\n\
         \"{{374DE290-123F-4565-9164-39C4925E467B}}\"=\"C:\\\\users\\\\{u}\\\\Downloads\"\r\n",
        u = wine_user
    )
}
