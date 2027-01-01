//! Host XDG user-directory and per-application directory resolution.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{AppId, AppLayout, UserDirs};
use crate::security::{AppFsError, AppFsResult};

/// Parses `$XDG_CONFIG_HOME/user-dirs.dirs` content, expanding `$HOME`.
pub fn parse_xdg_user_dirs(content: &str, home: &Path) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    let home_str = home.to_string_lossy();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, raw_val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = raw_val.trim().trim_matches('"');
        if val.is_empty() {
            continue;
        }
        let expanded = val.replace("$HOME", &home_str);
        let path = PathBuf::from(expanded);
        if path.is_absolute() {
            map.insert(key.to_owned(), path);
        }
    }
    map
}

/// Resolves real host XDG personal directories (`Documents`, `Downloads`,
/// `Desktop`, `Pictures`, `Videos`, `Music`).
///
/// Unlike Wine's default fallback (`$HOME/Movies` for Videos), this uses the
/// standard Linux XDG convention (`$HOME/Videos`).
pub fn resolve_user_dirs(home: &Path, xdg_config_home: Option<&Path>) -> UserDirs {
    let config_home = xdg_config_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".config"));
    let user_dirs_file = config_home.join("user-dirs.dirs");
    let parsed = fs::read_to_string(&user_dirs_file)
        .map(|s| parse_xdg_user_dirs(&s, home))
        .unwrap_or_default();

    let pick = |env_key: &str, fallback: &str| -> PathBuf {
        if let Some(p) = parsed.get(env_key) {
            return p.clone();
        }
        if let Some(v) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
            let p = PathBuf::from(v);
            if p.is_absolute() {
                return p;
            }
        }
        home.join(fallback)
    };

    UserDirs {
        home: home.to_path_buf(),
        documents: pick("XDG_DOCUMENTS_DIR", "Documents"),
        downloads: pick("XDG_DOWNLOAD_DIR", "Downloads"),
        desktop: pick("XDG_DESKTOP_DIR", "Desktop"),
        pictures: pick("XDG_PICTURES_DIR", "Pictures"),
        videos: pick("XDG_VIDEOS_DIR", "Videos"),
        music: pick("XDG_MUSIC_DIR", "Music"),
    }
}

/// Computes native Linux/XDG managed locations for an application without
/// touching or migrating any personal user files.
pub fn resolve_app_layout(
    app_id: &AppId,
    runtime_name: &str,
    data_home: &Path,
    config_home: &Path,
    cache_home: &Path,
) -> AppFsResult<AppLayout> {
    if runtime_name.is_empty()
        || runtime_name.contains('/')
        || runtime_name.contains('\\')
        || runtime_name == ".."
    {
        return Err(AppFsError::InvalidAppId(runtime_name.to_owned()));
    }
    let id = app_id.as_str();
    let bridge_root = data_home.join("rill-bridge");
    Ok(AppLayout {
        app_id: app_id.clone(),
        install_dir: bridge_root.join("apps").join(id),
        data_dir: data_home.join("rill-apps").join(id),
        config_dir: config_home.join("rill-apps").join(id),
        cache_dir: cache_home.join("rill-apps").join(id),
        runtime_compat_dir: bridge_root.join("runtimes").join(runtime_name).join(id),
    })
}
