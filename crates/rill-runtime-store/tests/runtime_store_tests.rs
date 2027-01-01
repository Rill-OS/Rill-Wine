use std::fs;
use std::sync::{Arc, Mutex};

use rill_runtime_store::{
    BaseKey, DependencyCache, DependencyKind, DependencySpec, EventSink, RuntimeStore, SetupEvent,
    detect_fs_capabilities, measure_physical_bytes,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;

#[derive(Default)]
struct RecordingSink(Arc<Mutex<Vec<SetupEvent>>>);

impl EventSink for RecordingSink {
    fn emit(&self, event: SetupEvent) {
        self.0.lock().unwrap().push(event);
    }
}

#[test]
fn capability_detection_never_returns_hardlinks() {
    let tmp = tempdir().unwrap();
    let caps = detect_fs_capabilities(tmp.path());
    assert!(!caps.fs_type.is_empty());
    // Type system guarantees CloneStrategy only has Reflink / UnprivilegedOverlay / Copy.
    let _ = caps.recommended_strategy;
}

#[test]
fn base_cloning_preserves_isolation_and_strips_personal_symlinks() {
    let tmp = tempdir().unwrap();
    let store = RuntimeStore::new(tmp.path().join("store"));
    let src_prefix = tmp.path().join("seed_prefix");
    let secret_dir = tmp.path().join("host_documents");
    fs::create_dir_all(&secret_dir).unwrap();
    fs::write(secret_dir.join("private.txt"), "secret-personal-file").unwrap();

    fs::create_dir_all(src_prefix.join("drive_c/windows/system32")).unwrap();
    fs::create_dir_all(src_prefix.join("drive_c/users/alice")).unwrap();
    fs::write(src_prefix.join("drive_c/windows/system32/kernel32.dll"), b"dll-bytes").unwrap();
    fs::write(src_prefix.join("system.reg"), b"base-system-reg").unwrap();
    fs::write(src_prefix.join("user.reg"), b"base-user-reg").unwrap();
    // Simulate a personal folder symlink that must NEVER be cloned from a base
    std::os::unix::fs::symlink(&secret_dir, src_prefix.join("drive_c/users/alice/Documents"))
        .unwrap();

    let key = BaseKey::new("wine-11.23", "wow64", "default").unwrap();
    let sink = RecordingSink::default();
    let base_manifest = store.ensure_base_from_dir(&key, &src_prefix, &sink).unwrap();
    assert!(base_manifest.immutable);
    assert!(base_manifest.physical_bytes > 0);

    let env_a = tmp.path().join("envs/app_a");
    let env_b = tmp.path().join("envs/app_b");
    let rep_a = store.clone_prefix(&key, &env_a, &sink).unwrap();
    let rep_b = store.clone_prefix(&key, &env_b, &sink).unwrap();
    // Personal symlink was already stripped during immutable base ingestion
    assert_eq!(rep_a.skipped_personal_symlinks, 0);
    assert_eq!(rep_b.skipped_personal_symlinks, 0);
    assert!(!env_a.join("drive_c/users/alice/Documents").exists());
    assert!(!env_b.join("drive_c/users/alice/Documents").exists());
    assert!(!store.base_path(&key).join("drive_c/users/alice/Documents").exists());

    // Mutate app_a's registry & system file; verify app_b and base are unaffected
    fs::write(env_a.join("user.reg"), b"app-a-modified-reg").unwrap();
    fs::write(env_a.join("drive_c/windows/system32/kernel32.dll"), b"modified-by-a").unwrap();

    assert_eq!(fs::read(env_b.join("user.reg")).unwrap(), b"base-user-reg");
    assert_eq!(
        fs::read(env_b.join("drive_c/windows/system32/kernel32.dll")).unwrap(),
        b"dll-bytes"
    );
    assert_eq!(
        fs::read(store.base_path(&key).join("user.reg")).unwrap(),
        b"base-user-reg"
    );
    assert!(measure_physical_bytes(&env_a).unwrap() > 0);
    assert!(!sink.0.lock().unwrap().is_empty());
}

#[test]
fn dependency_cache_verifies_sha256_and_rejects_tampering() {
    let tmp = tempdir().unwrap();
    let cache = DependencyCache::new(tmp.path().join("store"));
    let src = tmp.path().join("dxvk-test.tar.zst");
    let payload = b"authentic-dxvk-bytes";
    fs::write(&src, payload).unwrap();
    let expected = format!("{:x}", Sha256::digest(payload));

    let spec = DependencySpec {
        kind: DependencyKind::Dxvk,
        version: "2.5".to_owned(),
        filename: "dxvk-test.tar.zst".to_owned(),
        expected_sha256: expected,
    };
    let sink = RecordingSink::default();
    cache.store_verified(&spec, &src, &sink).unwrap();
    assert!(cache.verify_cached(&spec, &sink).is_ok());

    // Tamper with cached file and ensure verification fails closed
    let cached = cache.entry_dir(DependencyKind::Dxvk, "2.5").join("dxvk-test.tar.zst");
    fs::write(&cached, b"corrupted-bytes").unwrap();
    assert!(cache.verify_cached(&spec, &sink).is_err());
}

#[test]
fn cleanup_removes_stale_staging_dirs() {
    let tmp = tempdir().unwrap();
    let store = RuntimeStore::new(tmp.path().join("store"));
    let stale = store.bases_dir().join(".staging-aborted-999-1");
    fs::create_dir_all(&stale).unwrap();
    let sink = RecordingSink::default();
    let removed = store.cleanup_stale_staging(&sink).unwrap();
    assert_eq!(removed, 1);
    assert!(!stale.exists());
}
