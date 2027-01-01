//! Shared, integrity-verified dependency cache for Mono, Gecko, DXVK, and VKD3D-Proton.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::events::{EventSink, SetupEvent};
use crate::store::{StoreError, StoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    Mono,
    Gecko,
    Dxvk,
    Vkd3dProton,
}

impl DependencyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mono => "mono",
            Self::Gecko => "gecko",
            Self::Dxvk => "dxvk",
            Self::Vkd3dProton => "vkd3d-proton",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencySpec {
    pub kind: DependencyKind,
    pub version: String,
    pub filename: String,
    pub expected_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyManifest {
    pub kind: DependencyKind,
    pub version: String,
    pub filename: String,
    pub sha256: String,
    pub size_bytes: u64,
}

/// Manages `<root>/deps/<kind>/<version>/` with mandatory SHA-256 verification.
pub struct DependencyCache {
    root: PathBuf,
}

impl DependencyCache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn entry_dir(&self, kind: DependencyKind, version: &str) -> PathBuf {
        self.root.join("deps").join(kind.as_str()).join(version)
    }

    pub fn sha256_file(path: &Path) -> StoreResult<String> {
        let mut fh = File::open(path).map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        loop {
            let n = fh.read(&mut buf).map_err(|source| StoreError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(format!("{:x}", hasher.finalize()))
    }

    /// Stores a verified copy of `source_file` into the shared dependency cache
    /// atomically (temp file + rename) and writes its manifest.
    pub fn store_verified(
        &self,
        spec: &DependencySpec,
        source_file: &Path,
        sink: &dyn EventSink,
    ) -> StoreResult<DependencyManifest> {
        let actual = Self::sha256_file(source_file)?;
        if actual != spec.expected_sha256.to_ascii_lowercase() {
            sink.emit(SetupEvent::DependencyFailed {
                kind: spec.kind.as_str().to_owned(),
                version: spec.version.clone(),
                reason: format!("sha256 mismatch: expected {}, got {actual}", spec.expected_sha256),
            });
            return Err(StoreError::IntegrityMismatch {
                name: format!("{}/{}", spec.kind.as_str(), spec.version),
                expected: spec.expected_sha256.clone(),
                actual,
            });
        }

        let dir = self.entry_dir(spec.kind, &spec.version);
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
        let dest = dir.join(&spec.filename);
        let tmp = dir.join(format!(".{}.tmp-{}", spec.filename, std::process::id()));
        fs::copy(source_file, &tmp).map_err(|source| StoreError::Io {
            path: tmp.clone(),
            source,
        })?;
        fs::rename(&tmp, &dest).map_err(|source| StoreError::Io {
            path: dest.clone(),
            source,
        })?;
        let size_bytes = fs::metadata(&dest)
            .map_err(|source| StoreError::Io {
                path: dest.clone(),
                source,
            })?
            .len();

        let manifest = DependencyManifest {
            kind: spec.kind,
            version: spec.version.clone(),
            filename: spec.filename.clone(),
            sha256: actual.clone(),
            size_bytes,
        };
        let manifest_path = dir.join("manifest.json");
        fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&manifest).unwrap() + "\n",
        )
        .map_err(|source| StoreError::Io {
            path: manifest_path,
            source,
        })?;
        sink.emit(SetupEvent::DependencyVerified {
            kind: spec.kind.as_str().to_owned(),
            version: spec.version.clone(),
            sha256: actual,
        });
        Ok(manifest)
    }

    /// Re-verifies a cached dependency against its expected SHA-256 digest.
    pub fn verify_cached(
        &self,
        spec: &DependencySpec,
        sink: &dyn EventSink,
    ) -> StoreResult<PathBuf> {
        let path = self.entry_dir(spec.kind, &spec.version).join(&spec.filename);
        if !path.is_file() {
            return Err(StoreError::DependencyMissing(format!(
                "{}/{} ({})",
                spec.kind.as_str(),
                spec.version,
                spec.filename
            )));
        }
        let actual = Self::sha256_file(&path)?;
        if actual != spec.expected_sha256.to_ascii_lowercase() {
            sink.emit(SetupEvent::DependencyFailed {
                kind: spec.kind.as_str().to_owned(),
                version: spec.version.clone(),
                reason: format!("cached sha256 mismatch: expected {}, got {actual}", spec.expected_sha256),
            });
            return Err(StoreError::IntegrityMismatch {
                name: format!("{}/{}", spec.kind.as_str(), spec.version),
                expected: spec.expected_sha256.clone(),
                actual,
            });
        }
        sink.emit(SetupEvent::DependencyVerified {
            kind: spec.kind.as_str().to_owned(),
            version: spec.version.clone(),
            sha256: actual,
        });
        Ok(path)
    }
}
