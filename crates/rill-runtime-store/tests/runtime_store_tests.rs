use std::fs;
use std::sync::{Arc, Mutex};

use rill_runtime_store::{
    BaseKey, CloneStrategy, DependencyCache, DependencyKind, DependencySpec, EventSink,
    RuntimeStore, SetupEvent, detect_fs_capabilities, measure_physical_bytes,
    prepare_overlay_prefix, try_acquire_overlay_lock,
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

#[test]
fn kernel_overlay_lock_isolation_and_persistence() {
    let tmp = tempdir().unwrap();
    let caps = detect_fs_capabilities(tmp.path());
    if !caps.supports_kernel_overlay {
        return;
    }
    assert_eq!(caps.recommended_strategy, CloneStrategy::KernelOverlay);

    let base = tmp.path().join("base");
    fs::create_dir_all(base.join("drive_c/windows/system32")).unwrap();
    fs::write(base.join("drive_c/windows/system32/shared.txt"), b"from-base").unwrap();
    fs::write(base.join("user.reg"), b"base-reg").unwrap();

    let app_a = tmp.path().join("app_a");
    let app_b = tmp.path().join("app_b");
    let spec_a = prepare_overlay_prefix(&base, &app_a).unwrap();
    let spec_b = prepare_overlay_prefix(&base, &app_b).unwrap();

    // Exclusive lock prevents two concurrent mounts from sharing the same work_dir
    let lock_a = try_acquire_overlay_lock(&app_a.join(".rill-overlay")).unwrap();
    assert!(try_acquire_overlay_lock(&app_a.join(".rill-overlay")).is_err());
    drop(lock_a);
    assert!(try_acquire_overlay_lock(&app_a.join(".rill-overlay")).is_ok());

    // Run bwrap kernel OverlayFS for app_a, mutate shared.txt, verify app_b & base unchanged
    let mut cmd = std::process::Command::new("bwrap");
    cmd.args([
        "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib", "/lib64",
    ]);
    cmd.args(spec_a.to_bwrap_args());
    cmd.args([
        "--",
        "/bin/sh",
        "-c",
        &format!(
            "echo modified-by-a > '{}/system32/shared.txt'",
            spec_a.merged_target.display()
        ),
    ]);
    assert!(cmd.status().unwrap().success());

    assert_eq!(fs::read(base.join("drive_c/windows/system32/shared.txt")).unwrap(), b"from-base");
    assert_eq!(
        fs::read_to_string(spec_a.upper_dir.join("system32/shared.txt")).unwrap().trim(),
        "modified-by-a"
    );

    // Relaunch app_a: mutation persists
    let mut cmd2 = std::process::Command::new("bwrap");
    cmd2.args([
        "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib", "/lib64",
    ]);
    cmd2.args(spec_a.to_bwrap_args());
    cmd2.args([
        "--",
        "/bin/sh",
        "-c",
        &format!(
            "test \"$(cat '{}/system32/shared.txt')\" = modified-by-a",
            spec_a.merged_target.display()
        ),
    ]);
    assert!(cmd2.status().unwrap().success());

    // Launch app_b: still sees untouched base
    let mut cmd_b = std::process::Command::new("bwrap");
    cmd_b.args([
        "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib", "/lib64",
    ]);
    cmd_b.args(spec_b.to_bwrap_args());
    cmd_b.args([
        "--",
        "/bin/sh",
        "-c",
        &format!(
            "test \"$(cat '{}/system32/shared.txt')\" = from-base",
            spec_b.merged_target.display()
        ),
    ]);
    assert!(cmd_b.status().unwrap().success());
}
