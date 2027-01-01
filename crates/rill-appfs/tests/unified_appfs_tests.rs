use std::fs;
use std::path::Path;

use rill_appfs::{
    AppFsError, AppId, GrantSet, LogicalRoot, apply_wine_user_layout, build_app_mounts,
    ensure_no_overlapping_mounts, ensure_no_symlink_ancestors, ensure_no_traversal,
    ensure_within_root, open_dir_nofollow, parse_xdg_user_dirs, reject_unrestricted_ancestor,
    render_user_shell_folders_reg, resolve_app_layout, resolve_user_dirs,
};
use tempfile::tempdir;

#[test]
fn resolves_xdg_user_dirs_including_videos_not_movies() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let config = home.join(".config");
    fs::create_dir_all(&config).unwrap();

    let dirs = resolve_user_dirs(&home, Some(&config));
    assert_eq!(dirs.documents, home.join("Documents"));
    assert_eq!(dirs.downloads, home.join("Downloads"));
    assert_eq!(dirs.desktop, home.join("Desktop"));
    assert_eq!(dirs.pictures, home.join("Pictures"));
    assert_eq!(dirs.videos, home.join("Videos"));
    assert_eq!(dirs.music, home.join("Music"));

    let parsed = parse_xdg_user_dirs(
        "XDG_DOCUMENTS_DIR=\"$HOME/My Documents\"\nXDG_VIDEOS_DIR=\"$HOME/Vidéos\"\n",
        &home,
    );
    assert_eq!(parsed.get("XDG_DOCUMENTS_DIR"), Some(&home.join("My Documents")));
    assert_eq!(parsed.get("XDG_VIDEOS_DIR"), Some(&home.join("Vidéos")));
}

#[test]
fn restricted_grant_never_exposes_ungranted_dirs_or_home() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let dirs = resolve_user_dirs(&home, None);
    let app_id = AppId::parse("demo.writer").unwrap();
    let layout = resolve_app_layout(
        &app_id,
        "wine",
        &home.join(".local/share"),
        &home.join(".config"),
        &home.join(".cache"),
    )
    .unwrap();

    let mut grants = GrantSet::default();
    grants.grant_rw(LogicalRoot::UserDocuments);

    let mounts = build_app_mounts(&layout, &dirs, &grants).unwrap();
    assert!(mounts.iter().any(|m| m.logical_root == LogicalRoot::AppInstall && m.read_only));
    assert!(mounts.iter().any(|m| m.logical_root == LogicalRoot::AppData && !m.read_only));
    assert!(mounts.iter().any(|m| m.logical_root == LogicalRoot::UserDocuments && !m.read_only));
    assert!(!mounts.iter().any(|m| m.logical_root == LogicalRoot::UserDownloads));
    assert!(!mounts.iter().any(|m| m.logical_root == LogicalRoot::UserPictures));
    assert!(!mounts.iter().any(|m| m.host_path == home));
}

#[test]
fn rejects_xdg_dir_pointing_to_unrestricted_home() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let mut dirs = resolve_user_dirs(&home, None);
    dirs.documents = home.clone();

    let app_id = AppId::parse("bad-grant").unwrap();
    let layout = resolve_app_layout(
        &app_id,
        "wine",
        &home.join(".local/share"),
        &home.join(".config"),
        &home.join(".cache"),
    )
    .unwrap();
    let mut grants = GrantSet::default();
    grants.grant_ro(LogicalRoot::UserDocuments);

    let err = build_app_mounts(&layout, &dirs, &grants).unwrap_err();
    assert!(matches!(err, AppFsError::UnrestrictedHomeRejected(_)));
}

#[test]
fn rejects_traversal_and_symlink_escapes() {
    assert!(ensure_no_traversal(Path::new("/a/b/../c")).is_err());
    assert!(ensure_no_traversal(Path::new("foo\0bar")).is_err());
    assert!(ensure_no_traversal(Path::new("/a/b/c")).is_ok());

    let tmp = tempdir().unwrap();
    let root = tmp.path().join("root");
    let outside = tmp.path().join("secret.txt");
    fs::create_dir_all(&root).unwrap();
    fs::write(&outside, b"top-secret").unwrap();

    let escape = root.join("link.txt");
    std::os::unix::fs::symlink(&outside, &escape).unwrap();
    let err = ensure_within_root(&escape, &root).unwrap_err();
    assert!(matches!(err, AppFsError::EscapesRoot { .. }));
}

#[test]
fn wine_projection_shares_documents_persists_appdata_and_handles_unicode_spaces() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let docs = home.join("My Documents");
    fs::create_dir_all(&docs).unwrap();
    let doc_name = "Project Notes — Café.txt";
    fs::write(docs.join(doc_name), "hello from linux").unwrap();

    let mut dirs = resolve_user_dirs(&home, None);
    dirs.documents = docs.clone();

    let app_id = AppId::parse("notes-app").unwrap();
    let layout = resolve_app_layout(
        &app_id,
        "wine",
        &home.join(".local/share"),
        &home.join(".config"),
        &home.join(".cache"),
    )
    .unwrap();
    let mut grants = GrantSet::default();
    grants.grant_rw(LogicalRoot::UserDocuments);

    let mappings = apply_wine_user_layout(&layout, &dirs, &grants, "alice").unwrap();
    assert!(mappings.iter().any(|m| m.windows_relative == "Documents"));
    assert!(!mappings.iter().any(|m| m.windows_relative == "Downloads"));

    // Read & modify same document through projected Wine path
    let wine_doc = layout
        .runtime_compat_dir
        .join("drive_c/users/alice/Documents")
        .join(doc_name);
    assert_eq!(fs::read_to_string(&wine_doc).unwrap(), "hello from linux");
    fs::write(&wine_doc, "updated from wine").unwrap();
    assert_eq!(fs::read_to_string(docs.join(doc_name)).unwrap(), "updated from wine");

    // Settings written to hardcoded AppData/Roaming and AppData/Local persist in native XDG data_dir
    let wine_roaming = layout
        .runtime_compat_dir
        .join("drive_c/users/alice/AppData/Roaming/settings.ini");
    fs::write(&wine_roaming, "[ui]\ntheme=dark\n").unwrap();
    assert_eq!(
        fs::read_to_string(layout.data_dir.join("Roaming/settings.ini")).unwrap(),
        "[ui]\ntheme=dark\n"
    );
    let wine_local = layout
        .runtime_compat_dir
        .join("drive_c/users/alice/AppData/Local/state.db");
    fs::write(&wine_local, "local-state").unwrap();
    assert_eq!(
        fs::read_to_string(layout.data_dir.join("Local/state.db")).unwrap(),
        "local-state"
    );
    // Ensure no fictional AppData/Local/RillConfig is introduced
    assert!(
        !layout
            .runtime_compat_dir
            .join("drive_c/users/alice/AppData/Local/RillConfig")
            .exists()
    );

    // Uninstall never deletes personal documents
    let plan = layout.uninstall_plan(true, true);
    assert!(!plan.touches_personal_user_dirs);
    assert!(!plan.remove_paths.iter().any(|p| p.starts_with(&docs)));

    // Registry snippet aligns all known folders
    let reg = render_user_shell_folders_reg("alice");
    assert!(reg.contains("\"Personal\"=\"C:\\\\users\\\\alice\\\\Documents\""));
    assert!(reg.contains("\"My Video\"=\"C:\\\\users\\\\alice\\\\Videos\""));
    assert!(reg.contains("\"AppData\"=\"C:\\\\users\\\\alice\\\\AppData\\\\Roaming\""));
}

#[test]
fn preserves_existing_non_empty_user_directory_in_prefix() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let docs = home.join("Documents");
    fs::create_dir_all(&docs).unwrap();
    let dirs = resolve_user_dirs(&home, None);
    let app_id = AppId::parse("legacy-app").unwrap();
    let layout = resolve_app_layout(
        &app_id,
        "wine",
        &home.join(".local/share"),
        &home.join(".config"),
        &home.join(".cache"),
    )
    .unwrap();

    let legacy_docs = layout.runtime_compat_dir.join("drive_c/users/alice/Documents");
    fs::create_dir_all(&legacy_docs).unwrap();
    fs::write(legacy_docs.join("important.doc"), b"keep-me").unwrap();

    let mut grants = GrantSet::default();
    grants.grant_rw(LogicalRoot::UserDocuments);

    let err = apply_wine_user_layout(&layout, &dirs, &grants, "alice").unwrap_err();
    assert!(matches!(err, AppFsError::ExistingUserDataPreserved(_)));
    assert_eq!(fs::read(legacy_docs.join("important.doc")).unwrap(), b"keep-me");
}

#[test]
fn rejects_unrestricted_ancestors_overlapping_mounts_and_symlink_ancestors() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home").join("alice");
    fs::create_dir_all(&home).unwrap();

    assert!(reject_unrestricted_ancestor(Path::new("/"), &home).is_err());
    assert!(reject_unrestricted_ancestor(&home, &home).is_err());
    assert!(reject_unrestricted_ancestor(home.parent().unwrap(), &home).is_err());
    assert!(reject_unrestricted_ancestor(&home.join("Documents"), &home).is_ok());

    assert!(
        ensure_no_overlapping_mounts(&[
            home.join("Documents"),
            home.join("Documents/Subfolder"),
        ])
        .is_err()
    );
    assert!(
        ensure_no_overlapping_mounts(&[home.join("Documents"), home.join("Downloads")]).is_ok()
    );

    let real = tmp.path().join("real_target");
    fs::create_dir_all(&real).unwrap();
    let base = tmp.path().join("managed");
    fs::create_dir_all(&base).unwrap();
    let sym = base.join("users");
    std::os::unix::fs::symlink(&real, &sym).unwrap();
    let err = ensure_no_symlink_ancestors(&sym.join("alice"), &base).unwrap_err();
    assert!(matches!(err, AppFsError::SymlinkedAncestor { .. }));

    // open_dir_nofollow succeeds on a real dir and fails on a symlink
    assert!(open_dir_nofollow(&real).is_ok());
    assert!(open_dir_nofollow(&sym).is_err());

    // parse_user_root handles URI and short forms, rejecting non-user roots
    assert_eq!(LogicalRoot::parse_user_root("user://documents/"), Some(LogicalRoot::UserDocuments));
    assert_eq!(LogicalRoot::parse_user_root("Downloads"), Some(LogicalRoot::UserDownloads));
    assert_eq!(LogicalRoot::parse_user_root("app://data/"), None);
}

#[test]
fn revoking_folder_grant_removes_wine_symlink_but_preserves_host_docs() {
    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    let docs = home.join("Documents");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("keep.txt"), "safe").unwrap();
    let dirs = resolve_user_dirs(&home, None);
    let app_id = AppId::parse("revoke-app").unwrap();
    let layout = resolve_app_layout(
        &app_id,
        "wine",
        &home.join(".local/share"),
        &home.join(".config"),
        &home.join(".cache"),
    )
    .unwrap();

    let mut grants = GrantSet::default();
    grants.grant_rw(LogicalRoot::UserDocuments);
    apply_wine_user_layout(&layout, &dirs, &grants, "alice").unwrap();
    let wine_docs = layout.runtime_compat_dir.join("drive_c/users/alice/Documents");
    assert!(wine_docs.symlink_metadata().unwrap().file_type().is_symlink());

    // Revoke grant and re-apply
    apply_wine_user_layout(&layout, &dirs, &GrantSet::default(), "alice").unwrap();
    assert!(!wine_docs.exists());
    assert_eq!(fs::read_to_string(docs.join("keep.txt")).unwrap(), "safe");
}
