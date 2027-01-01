//! Rill-Wine Shared Runtime Storage v1.
//!
//! Reduces disk consumption and environment initialization time while preserving
//! complete per-application isolation (private registries, writable data, and
//! zero shared writable hardlinks).

pub mod caps;
pub mod deps;
pub mod events;
pub mod overlay;
pub mod store;

pub use caps::{
    CloneStrategy, FsCapabilities, detect_bwrap_version, detect_fs_capabilities,
    probe_bwrap_overlay, probe_ficlone,
};
pub use deps::{DependencyCache, DependencyKind, DependencyManifest, DependencySpec};
pub use events::{EventSink, SetupEvent};
pub use overlay::{OverlayLock, OverlayMountSpec, prepare_overlay_prefix, try_acquire_overlay_lock};
pub use store::{
    BaseKey, BaseManifest, CloneReport, RuntimeStore, StoreError, StoreResult,
    measure_physical_bytes,
};
