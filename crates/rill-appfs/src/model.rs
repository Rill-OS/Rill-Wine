//! Runtime-agnostic logical filesystem model shared across Rill OS backends.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::security::{AppFsError, AppFsResult};

/// Validated application identifier (ASCII alphanumeric, `-`, `_`, `.`; no path separators).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AppId(String);

impl AppId {
    pub fn parse(raw: &str) -> AppFsResult<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed == "."
            || trimmed == ".."
            || trimmed.len() > 128
            || !trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(AppFsError::InvalidAppId(raw.to_owned()));
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for AppId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Logical filesystem root shared across Wine, Android, and Darling runtimes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogicalRoot {
    /// `app://install/` — immutable, read-only application binaries, DLLs, and assets.
    AppInstall,
    /// `app://data/` — writable per-application user data, saves, and AppData/Roaming.
    AppData,
    /// `app://config/` — writable per-application configuration files.
    AppConfig,
    /// `app://cache/` — disposable cache directory (safe to purge anytime).
    AppCache,
    /// `user://documents/` — host XDG Documents directory.
    UserDocuments,
    /// `user://downloads/` — host XDG Downloads directory.
    UserDownloads,
    /// `user://desktop/` — host XDG Desktop directory.
    UserDesktop,
    /// `user://pictures/` — host XDG Pictures directory.
    UserPictures,
    /// `user://videos/` — host XDG Videos directory.
    UserVideos,
    /// `user://music/` — host XDG Music directory.
    UserMusic,
}

impl LogicalRoot {
    pub const ALL_USER_ROOTS: [LogicalRoot; 6] = [
        Self::UserDocuments,
        Self::UserDownloads,
        Self::UserDesktop,
        Self::UserPictures,
        Self::UserVideos,
        Self::UserMusic,
    ];

    pub fn uri(self) -> &'static str {
        match self {
            Self::AppInstall => "app://install/",
            Self::AppData => "app://data/",
            Self::AppConfig => "app://config/",
            Self::AppCache => "app://cache/",
            Self::UserDocuments => "user://documents/",
            Self::UserDownloads => "user://downloads/",
            Self::UserDesktop => "user://desktop/",
            Self::UserPictures => "user://pictures/",
            Self::UserVideos => "user://videos/",
            Self::UserMusic => "user://music/",
        }
    }

    pub fn is_user_root(self) -> bool {
        matches!(
            self,
            Self::UserDocuments
                | Self::UserDownloads
                | Self::UserDesktop
                | Self::UserPictures
                | Self::UserVideos
                | Self::UserMusic
        )
    }

    pub fn default_read_only(self) -> bool {
        matches!(self, Self::AppInstall)
    }

    /// Parses a user-facing logical root name or URI (e.g. `"documents"` or `"user://documents/"`).
    pub fn parse_user_root(raw: &str) -> Option<Self> {
        let norm = raw
            .trim()
            .to_ascii_lowercase()
            .trim_start_matches("user://")
            .trim_end_matches('/')
            .to_owned();
        match norm.as_str() {
            "documents" | "user_documents" => Some(Self::UserDocuments),
            "downloads" | "user_downloads" => Some(Self::UserDownloads),
            "desktop" | "user_desktop" => Some(Self::UserDesktop),
            "pictures" | "user_pictures" => Some(Self::UserPictures),
            "videos" | "user_videos" => Some(Self::UserVideos),
            "music" | "user_music" => Some(Self::UserMusic),
            _ => None,
        }
    }
}

/// Resolved host paths for an individual application's managed storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppLayout {
    pub app_id: AppId,
    /// Read-only application installation directory (`app://install/`).
    pub install_dir: PathBuf,
    /// Writable per-app data directory (`app://data/` -> AppData/Roaming, saves).
    pub data_dir: PathBuf,
    /// Writable per-app config directory (`app://config/`).
    pub config_dir: PathBuf,
    /// Disposable per-app cache directory (`app://cache/` -> AppData/Local/cache).
    pub cache_dir: PathBuf,
    /// Internal compatibility runtime root (e.g. Wine prefix containing `system.reg`, `user.reg`, `drive_c/windows`).
    pub runtime_compat_dir: PathBuf,
}

impl AppLayout {
    /// Returns an uninstall plan that NEVER includes any `user://` personal directory.
    pub fn uninstall_plan(&self, purge_data: bool, purge_cache: bool) -> UninstallPlan {
        let mut remove_paths = vec![self.install_dir.clone()];
        let mut preserved_paths = Vec::new();
        if purge_cache {
            remove_paths.push(self.cache_dir.clone());
        } else {
            preserved_paths.push(self.cache_dir.clone());
        }
        if purge_data {
            remove_paths.push(self.data_dir.clone());
            remove_paths.push(self.config_dir.clone());
            remove_paths.push(self.runtime_compat_dir.clone());
        } else {
            preserved_paths.push(self.data_dir.clone());
            preserved_paths.push(self.config_dir.clone());
            preserved_paths.push(self.runtime_compat_dir.clone());
        }
        UninstallPlan {
            app_id: self.app_id.clone(),
            remove_paths,
            preserved_paths,
            touches_personal_user_dirs: false,
        }
    }
}

/// Explicit uninstall action plan guaranteeing personal documents are never deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallPlan {
    pub app_id: AppId,
    pub remove_paths: Vec<PathBuf>,
    pub preserved_paths: Vec<PathBuf>,
    pub touches_personal_user_dirs: bool,
}

/// Host XDG user directories mapped from `user://` logical roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDirs {
    pub home: PathBuf,
    pub documents: PathBuf,
    pub downloads: PathBuf,
    pub desktop: PathBuf,
    pub pictures: PathBuf,
    pub videos: PathBuf,
    pub music: PathBuf,
}

impl UserDirs {
    pub fn path_for(&self, root: LogicalRoot) -> Option<&PathBuf> {
        match root {
            LogicalRoot::UserDocuments => Some(&self.documents),
            LogicalRoot::UserDownloads => Some(&self.downloads),
            LogicalRoot::UserDesktop => Some(&self.desktop),
            LogicalRoot::UserPictures => Some(&self.pictures),
            LogicalRoot::UserVideos => Some(&self.videos),
            LogicalRoot::UserMusic => Some(&self.music),
            _ => None,
        }
    }
}

/// Explicit per-application grant set issued by the host permission broker.
///
/// Only granted `user://` roots are mounted into the sandbox; granting one folder
/// (e.g. `UserDocuments`) NEVER grants unrestricted `$HOME` access.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantSet {
    pub read_write: BTreeSet<LogicalRoot>,
    pub read_only: BTreeSet<LogicalRoot>,
}

impl GrantSet {
    pub fn grant_rw(&mut self, root: LogicalRoot) {
        self.read_only.remove(&root);
        self.read_write.insert(root);
    }

    pub fn grant_ro(&mut self, root: LogicalRoot) {
        if !self.read_write.contains(&root) {
            self.read_only.insert(root);
        }
    }

    pub fn access_for(&self, root: LogicalRoot) -> Option<bool> {
        if self.read_write.contains(&root) {
            Some(false) // read_only = false
        } else if self.read_only.contains(&root) {
            Some(true) // read_only = true
        } else {
            None
        }
    }

    pub fn is_granted(&self, root: LogicalRoot) -> bool {
        self.access_for(root).is_some()
    }
}
