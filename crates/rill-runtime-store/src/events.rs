//! Structured progress events for future native Rill-Wine setup UIs.

use serde::{Deserialize, Serialize};

use crate::caps::CloneStrategy;

/// Machine-readable lifecycle and progress event emitted during base init,
/// dependency verification, environment cloning, and cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SetupEvent {
    BaseInitStarted { base_key: String },
    BaseInitCompleted { base_key: String, duration_ms: u64 },
    DependencyVerified { kind: String, version: String, sha256: String },
    DependencyFailed { kind: String, version: String, reason: String },
    CloneStarted { base_key: String, target: String, strategy: CloneStrategy },
    CloneProgress { target: String, files_done: u64, bytes_done: u64 },
    CloneCompleted {
        target: String,
        strategy: CloneStrategy,
        files_cloned: u64,
        reflinked_files: u64,
        copied_files: u64,
        duration_ms: u64,
    },
    CleanupCompleted { removed_bases: usize, removed_staging: usize },
}

/// Callback sink receiving structured [`SetupEvent`] notifications.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: SetupEvent);
}

/// No-op event sink used when progress reporting is not requested.
pub struct NoopSink;

impl EventSink for NoopSink {
    fn emit(&self, _event: SetupEvent) {}
}
