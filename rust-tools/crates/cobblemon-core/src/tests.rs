use crate::classify::{classify_file_for_sync, is_client_only_config, is_excluded_rel_path};
use crate::hash::compute_sha256;
use crate::net::is_safe_https_url;
use crate::patch_chain::{chain_has_client_changes, find_patch_chain_with_fallback};
use crate::path_safety::resolve_safe_child_path;
use crate::protection::{personal, server as srv_prot};
use crate::schema::{
    DiffPatchMeta, DiffSummary, Manifest, PatchInfo, ServerActions, SyncActionItem, UpdaterExeInfo,
};
use crate::self_update::{check_self_update, compare_semver, validate_executable_file};
use crate::sync_server::{
    apply_sync_plan_with_local_zips, build_mod_lock_rows, build_sync_plan_from_diffs,
    rollback_from_backup, ModLockKind,
};
use crate::zip_util::{build_patch_zip, pack_metadata_zip, read_zip_text_entry};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[test]
fn test_semver_ordering() {
    assert_eq!(compare_semver("3.0.0", "2.3.1"), Ordering::Greater);
    assert_eq!(compare_semver("v2.0.0", "1.3.0"), Ordering::Greater);
    assert_eq!(compare_semver("2.3.1", "2.3.1"), Ordering::Equal);
    assert_eq!(compare_semver("1.0.0-alpha.1", "1.0.0-alpha.2"), Ordering::Less);
    assert_eq!(compare_semver("1.0.0-beta", "1.0.0"), Ordering::Less);
    assert_eq!(compare_semver("1.2.3", "1.10.0"), Ordering::Less);
}

#[test]
fn test_https_enforcement() {
    assert!(is_safe_https_url("https://github.com/a/b"));
    assert!(!is_safe_https_url("http://github.com/a/b"));
    assert!(!is_safe_https_url("file:///C:/Windows/cmd.exe"));
    assert!(!is_safe_https_url(""));
}

#[test]
fn test_zip_slip_rejection() {
    let dir = tempdir().unwrap();
    assert!(resolve_safe_child_path(dir.path(), "mods/test.jar").is_ok());
    assert!(resolve_safe_child_path(dir.path(), "../evil.jar").is_err());
    assert!(resolve_safe_child_path(dir.path(), "mods/../../evil.jar").is_err());
    assert!(resolve_safe_child_path(dir.path(), "/etc/passwd").is_err());
    assert!(resolve_safe_child_path(dir.path(), "C:\\Windows\\system32\\cmd.exe").is_err());
}

#[test]
fn test_options_txt_smart_merge() {
    let dir = tempdir().unwrap();
    let rp = dir.path().join("resourcepacks");
    std::fs::create_dir_all(&rp).unwrap();
    std::fs::write(rp.join("MyCustomPack.zip"), b"fake").unwrap();

    let old = "key_key.jump:key.keyboard.r\r\nrenderDistance:12\r\nresourcePacks:[\"vanilla\",\"file/MyCustomPack.zip\",\"file/DeletedPack.zip\"]\r\nversion:3953\r\n";
    let new = "key_key.jump:key.keyboard.space\r\nrenderDistance:8\r\nresourcePacks:[\"vanilla\",\"fabric\"]\r\nnewOption:true\r\nversion:3955\r\n";

    let merged = personal::merge_options_txt_content(old, new, Some(dir.path()));
    assert!(merged.contains("key_key.jump:key.keyboard.r"));
    assert!(merged.contains("renderDistance:12"));
    assert!(merged.contains("newOption:true"));
    assert!(merged.contains("version:3955"));
    assert!(merged.contains("file/MyCustomPack.zip"));
    assert!(!merged.contains("file/DeletedPack.zip"));
}

#[test]
fn test_patch_chain_bfs_and_base_fallback() {
    let patches = vec![
        PatchInfo { from_tag: "v6.1FIX".into(), to_tag: "v6.1FIX.3".into(), size: 100, ..Default::default() },
        PatchInfo { from_tag: "v6.1FIX.3".into(), to_tag: "v6.1FIX.4".into(), size: 20, ..Default::default() },
        PatchInfo { from_tag: "v6.1FIX.4".into(), to_tag: "v6.1FIX.5".into(), size: 10, ..Default::default() },
    ];
    let (chain, fallback) =
        find_patch_chain_with_fallback(&patches, "v6.1FIX.3", "v6.1FIX", "v6.1FIX.5").unwrap();
    assert!(!fallback);
    assert_eq!(chain.len(), 2);

    let (chain_fb, fallback2) =
        find_patch_chain_with_fallback(&patches, "v6.1FIX.1", "v6.1FIX", "v6.1FIX.5").unwrap();
    assert!(fallback2);
    assert_eq!(chain_fb.len(), 3);
}

#[test]
fn test_chain_has_client_changes_silent_skip() {
    let p_srv_only = PatchInfo { from_tag: "v1".into(), to_tag: "v2".into(), size: 0, ..Default::default() };
    let p_srv_only2 = PatchInfo { from_tag: "v2".into(), to_tag: "v3".into(), size: 0, ..Default::default() };
    assert!(!chain_has_client_changes(&[&p_srv_only, &p_srv_only2]));

    let p_cli_size = PatchInfo { from_tag: "v3".into(), to_tag: "v4".into(), size: 512, ..Default::default() };
    assert!(chain_has_client_changes(&[&p_srv_only, &p_cli_size]));

    let p_cli_del = PatchInfo {
        from_tag: "v3".into(),
        to_tag: "v4".into(),
        size: 0,
        delete_files: vec!["resourcepacks/old.zip".into()],
        ..Default::default()
    };
    assert!(chain_has_client_changes(&[&p_srv_only, &p_cli_del]));
}

#[test]
fn test_metadata_zip_roundtrip() {
    let dir = tempdir().unwrap();
    let zip_path = dir.path().join("metadata.zip");
    pack_metadata_zip(&zip_path, "{\"tag\":\"v6.1FIX.5\"}", "{\"ok\":true}", "{}", "# sync").unwrap();
    let bytes = std::fs::read(&zip_path).unwrap();
    assert_eq!(read_zip_text_entry(&bytes, "manifest.json").unwrap(), "{\"tag\":\"v6.1FIX.5\"}");
    assert_eq!(read_zip_text_entry(&bytes, "diff-summary.json").unwrap(), "{\"ok\":true}");
    assert_eq!(read_zip_text_entry(&bytes, "server-sync.md").unwrap(), "# sync");
}

#[test]
fn test_mod_and_pack_classification() {
    let dir = tempdir().unwrap();

    // Client-only fabric mod
    let client_jar = dir.path().join("client-mod.jar");
    {
        let f = std::fs::File::create(&client_jar).unwrap();
        let mut zw = ZipWriter::new(f);
        zw.start_file("fabric.mod.json", SimpleFileOptions::default()).unwrap();
        zw.write_all(br#"{"id":"test_c","version":"1.0","environment":"client"}"#).unwrap();
        zw.finish().unwrap();
    }
    let c1 = classify_file_for_sync("mods/client-mod.jar", "added", Some(&client_jar));
    assert_eq!(c1.scope, "client-only");

    // Dual resource+datapack
    let dual_zip = dir.path().join("dual.zip");
    {
        let f = std::fs::File::create(&dual_zip).unwrap();
        let mut zw = ZipWriter::new(f);
        zw.start_file("data/test/foo.json", SimpleFileOptions::default()).unwrap();
        zw.write_all(b"{}").unwrap();
        zw.finish().unwrap();
    }
    let c2 = classify_file_for_sync("resourcepacks/dual.zip", "added", Some(&dual_zip));
    assert_eq!(c2.scope, "both");

    assert!(is_client_only_config("config/iris.properties"));
    assert!(!is_client_only_config("config/cobblemon/main.json"));
    assert!(is_excluded_rel_path("showdown/index.js", None));
}

#[test]
fn test_server_protection_and_keep_roundtrip() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("server.properties"), "level-name=my_cobble_world\n").unwrap();
    let world_name = srv_prot::get_world_dir_name(dir.path());
    assert_eq!(world_name, "my_cobble_world");
    assert!(srv_prot::is_hard_protected("my_cobble_world/level.dat", &world_name));
    assert!(srv_prot::is_hard_protected("world/level.dat", &world_name));
    assert!(srv_prot::is_hard_protected("config/ftbessentials.snbt", &world_name));
    assert!(srv_prot::is_hard_protected("start.bat", &world_name));
    assert!(srv_prot::is_runtime_auto_managed("showdown/data/moves.js"));
    assert!(!srv_prot::is_hard_protected("mods/san-cobblemon.jar", &world_name));

    let mut keep = HashSet::new();
    keep.insert("mods/foo.jar".to_string());
    srv_prot::save_custom_keep_list(dir.path(), &keep).unwrap();
    let loaded = srv_prot::load_custom_keep_list(dir.path());
    assert!(srv_prot::is_custom_kept("mods/foo.jar", &loaded));
    assert!(!srv_prot::is_custom_kept("foo.jar", &loaded));
    // Bare filename in keep list matches full relative path too
    let mut bare_keep = HashSet::new();
    bare_keep.insert("bar.jar".to_string());
    assert!(srv_prot::is_custom_kept("mods/bar.jar", &bare_keep));
}

#[test]
fn test_mod_lock_sorting_unlocked_first() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("mods")).unwrap();
    std::fs::write(dir.path().join("mods/a_locked.jar"), b"x").unwrap();
    std::fs::write(dir.path().join("mods/z_unlocked.jar"), b"x").unwrap();
    std::fs::write(dir.path().join("mods/custom_admin.jar"), b"x").unwrap();

    let manifest = Manifest {
        server_managed_mods: vec!["a_locked.jar".into(), "z_unlocked.jar".into()],
        managed_mods: vec!["a_locked.jar".into(), "z_unlocked.jar".into(), "client_only_absent.jar".into()],
        ..Default::default()
    };
    let mut keep = HashSet::new();
    keep.insert("mods/z_unlocked.jar".to_string());

    let rows = build_mod_lock_rows(dir.path(), Some(&manifest), None, &keep);
    assert_eq!(rows.len(), 3); // client_only_absent.jar MUST NOT appear
    assert_eq!(rows[0].rel_path, "mods/z_unlocked.jar");
    assert_eq!(rows[0].kind, ModLockKind::OfficialUnlocked);
    assert_eq!(rows[1].rel_path, "mods/a_locked.jar");
    assert_eq!(rows[1].kind, ModLockKind::OfficialLocked);
    assert_eq!(rows[2].rel_path, "mods/custom_admin.jar");
    assert_eq!(rows[2].kind, ModLockKind::CustomMod);
}

#[test]
fn test_server_sync_apply_and_rollback_e2e() {
    let srv = tempdir().unwrap();
    let src = tempdir().unwrap();

    std::fs::write(srv.path().join("server.properties"), "level-name=world\n").unwrap();
    std::fs::create_dir_all(srv.path().join("mods")).unwrap();
    std::fs::create_dir_all(srv.path().join("config")).unwrap();
    std::fs::write(srv.path().join("mods/mod_a.jar"), b"OLD_MOD_A").unwrap();
    std::fs::write(srv.path().join("mods/obsolete.jar"), b"OLD_OBS").unwrap();
    std::fs::write(srv.path().join("config/test.json"), b"SERVER_CUSTOM_CFG").unwrap();

    std::fs::create_dir_all(src.path().join("mods")).unwrap();
    std::fs::create_dir_all(src.path().join("config")).unwrap();
    std::fs::write(src.path().join("mods/mod_a.jar"), b"NEW_MOD_A").unwrap();
    std::fs::write(src.path().join("config/test.json"), b"PATCH_CFG").unwrap();
    let new_sha = compute_sha256(&src.path().join("mods/mod_a.jar")).unwrap();
    let cfg_sha = compute_sha256(&src.path().join("config/test.json")).unwrap();

    let patch_zip = src.path().join("patch-test.zip");
    build_patch_zip(
        src.path(),
        &["mods/mod_a.jar".into(), "config/test.json".into()],
        &patch_zip,
    )
    .unwrap();
    let patch_sha = compute_sha256(&patch_zip).unwrap();

    let diff = DiffSummary {
        patches: vec![DiffPatchMeta {
            file_name: "patch-test.zip".into(),
            sha256: patch_sha,
            size: 100,
            ..Default::default()
        }],
        server_actions: ServerActions {
            apply_from_patch: vec![
                SyncActionItem {
                    source_patch: "patch-test.zip".into(),
                    path: "mods/mod_a.jar".into(),
                    sha256: new_sha,
                    ..Default::default()
                },
                SyncActionItem {
                    source_patch: "patch-test.zip".into(),
                    path: "config/test.json".into(),
                    sha256: cfg_sha,
                    ..Default::default()
                },
            ],
            delete_on_server: vec![SyncActionItem {
                path: "mods/obsolete.jar".into(),
                change: "deleted".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };

    let plan = build_sync_plan_from_diffs("v1", "v2", "Test v2", &[diff], vec![], srv.path(), true).unwrap();
    assert_eq!(plan.needed_apply.len(), 1);
    assert_eq!(plan.needed_delete.len(), 1);
    assert_eq!(plan.protected_skipped.len(), 1);

    let mut local_zips = HashMap::new();
    local_zips.insert("patch-test.zip".to_string(), patch_zip);
    let backup = apply_sync_plan_with_local_zips(&plan, srv.path(), &local_zips, &mut |_, _, _| {}, &mut |_| {}).unwrap();

    assert_eq!(std::fs::read(srv.path().join("mods/mod_a.jar")).unwrap(), b"NEW_MOD_A");
    assert!(!srv.path().join("mods/obsolete.jar").exists());
    assert_eq!(std::fs::read(srv.path().join("config/test.json")).unwrap(), b"SERVER_CUSTOM_CFG");

    let (restored, _removed) = rollback_from_backup(srv.path(), &backup).unwrap();
    assert_eq!(restored, 2);
    assert_eq!(std::fs::read(srv.path().join("mods/mod_a.jar")).unwrap(), b"OLD_MOD_A");
    assert!(srv.path().join("mods/obsolete.jar").exists());
}

#[test]
fn test_self_update_check_and_validation() {
    let dir = tempdir().unwrap();
    let exe = dir.path().join("app.exe");
    let mut bytes = vec![0u8; 8192];
    bytes[0] = 0x4D;
    bytes[1] = 0x5A;
    std::fs::write(&exe, &bytes).unwrap();
    let sha = compute_sha256(&exe).unwrap();

    validate_executable_file(&exe, 8192, &sha).unwrap();
    assert!(validate_executable_file(&exe, 8192, "deadbeef").is_err());

    let info = UpdaterExeInfo {
        version: "3.0.0".into(),
        url: "https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/download/v1/app.exe".into(),
        sha256: sha,
        size: 8192,
    };
    let chk = check_self_update(Some(&info), &exe, "2.3.1");
    assert!(chk.has_update);
    let chk_same = check_self_update(Some(&info), &exe, "3.0.0");
    assert!(!chk_same.has_update);
}

#[test]
fn test_import_old_settings_rejects_same_and_nested_dirs() {
    let parent = tempdir().unwrap();
    let child = parent.path().join("sub");
    std::fs::create_dir_all(&child).unwrap();
    assert!(personal::import_old_settings(parent.path(), parent.path()).is_err());
    assert!(personal::import_old_settings(parent.path(), &child).is_err());
    assert!(personal::import_old_settings(&child, parent.path()).is_err());
}

#[test]
fn test_options_txt_preserves_builtin_and_mod_packs() {
    let old = "resourcePacks:[\"vanilla\",\"programmer_art\",\"modid:cool_pack\"]\r\n";
    let new = "resourcePacks:[\"vanilla\",\"fabric\"]\r\n";
    let merged = personal::merge_options_txt_content(old, new, None);
    assert!(merged.contains("\"programmer_art\""));
    assert!(merged.contains("\"modid:cool_pack\""));
    assert!(merged.contains("\"fabric\""));
}

#[test]
fn test_zip_entry_index_map_case_insensitive() {
    let dir = tempdir().unwrap();
    let zp = dir.path().join("t.zip");
    {
        let f = std::fs::File::create(&zp).unwrap();
        let mut zw = ZipWriter::new(f);
        zw.start_file("mods/MyMod.JAR", SimpleFileOptions::default()).unwrap();
        zw.write_all(b"abc").unwrap();
        zw.finish().unwrap();
    }
    let f = std::fs::File::open(&zp).unwrap();
    let mut za = zip::ZipArchive::new(f).unwrap();
    let map = crate::zip_util::build_zip_entry_index_map(&mut za);
    assert_eq!(map.get("mods/mymod.jar"), Some(&0));
}

#[test]
fn test_release_download_base_url_for_custom_repo() {
    let u = crate::release_download_base_url_for_repo("alice/custom-repo", "v1.2.3");
    assert_eq!(u, "https://github.com/alice/custom-repo/releases/download/v1.2.3");
}

#[test]
fn test_resolve_delete_rel_path_smart() {
    use crate::publish::resolve_delete_rel_path;
    use crate::schema::{FileIndex, FileIndexEntry};

    let mut idx = FileIndex::new();
    idx.insert(
        "mods/AlphaMod-1.0.jar".to_string(),
        FileIndexEntry { sha256: "aa".into(), size: 10 },
    );
    idx.insert(
        "resourcepacks/FancyPack.zip".to_string(),
        FileIndexEntry { sha256: "bb".into(), size: 20 },
    );
    idx.insert(
        "config/mod/settings.toml".to_string(),
        FileIndexEntry { sha256: "cc".into(), size: 30 },
    );
    let srv_mods = vec!["ServerOnly-1.0.jar".to_string()];

    // Windows absolute path with known subfolder
    assert_eq!(
        resolve_delete_rel_path(
            r"D:\寶可夢工作\game\.minecraft\versions\Lets go [6.1]\mods\alphamod-1.0.jar",
            Some(&idx),
            &srv_mods
        )
        .unwrap(),
        "mods/AlphaMod-1.0.jar"
    );
    // Nested config path on another drive
    assert_eq!(
        resolve_delete_rel_path(r"C:\srv\config\a\b.toml", Some(&idx), &srv_mods).unwrap(),
        "config/a/b.toml"
    );
    // Absolute path outside known subfolder falls back to baseline index / extension
    assert_eq!(
        resolve_delete_rel_path(r"D:\Downloads\fancypack.zip", Some(&idx), &srv_mods).unwrap(),
        "resourcepacks/FancyPack.zip"
    );
    assert_eq!(
        resolve_delete_rel_path(r"D:\Downloads\UnknownMod.jar", Some(&idx), &srv_mods).unwrap(),
        "mods/UnknownMod.jar"
    );
    // Bare filename
    assert_eq!(
        resolve_delete_rel_path("alphamod-1.0.jar", Some(&idx), &srv_mods).unwrap(),
        "mods/AlphaMod-1.0.jar"
    );
    assert_eq!(
        resolve_delete_rel_path("serveronly-1.0.jar", Some(&idx), &srv_mods).unwrap(),
        "mods/ServerOnly-1.0.jar"
    );
    assert_eq!(
        resolve_delete_rel_path("oldpack.zip", Some(&idx), &srv_mods).unwrap(),
        "resourcepacks/oldpack.zip"
    );
    // Reject traversal
    assert!(resolve_delete_rel_path("../evil.jar", Some(&idx), &srv_mods).is_err());
    assert!(resolve_delete_rel_path("mods/../../evil.jar", Some(&idx), &srv_mods).is_err());
    assert!(resolve_delete_rel_path("   ", Some(&idx), &srv_mods).is_err());
}

#[test]
fn test_suggest_next_tag() {
    use crate::publish::suggest_next_tag;
    assert_eq!(suggest_next_tag(Some("v6.1FIX.12")), "v6.1FIX.13");
    assert_eq!(suggest_next_tag(Some("v6.1FIX")), "v6.1FIX.1");
    assert_eq!(suggest_next_tag(None), "v6.1FIX.1");
}

#[test]
fn test_legacy_client_settings_defaults() {
    use crate::schema::ClientUserSettings;
    let raw = r#"{"gameDir":"D:\\game","autoLaunch":false,"shortcutCreated":true}"#;
    let parsed: ClientUserSettings = serde_json::from_str(raw).unwrap();
    assert_eq!(parsed.game_dir, r"D:\game");
    assert!(!parsed.auto_launch);
    assert!(parsed.shortcut_created);
    assert!(parsed.bg_notify_enabled);
    assert_eq!(parsed.check_interval_mins, 2);
    assert!(parsed.close_to_tray);
    assert!(!parsed.launch_on_startup);
    assert_eq!(parsed.last_notified_tag, "");
}

#[test]
fn test_find_conflicting_releases_for_tag() {
    use crate::publish::find_conflicting_releases_for_tag;
    let json = r#"[
        {"id": 101, "tag_name": "v6.1FIX.16", "draft": true},
        {"id": 102, "tag_name": "V6.1FIX.16", "draft": true},
        {"id": 103, "tag_name": "v6.1FIX.15", "draft": false},
        {"id": 104, "tag_name": "v6.1FIX.14", "draft": true}
    ]"#;
    let (drafts, has_pub) = find_conflicting_releases_for_tag(json, "v6.1FIX.16").unwrap();
    assert_eq!(drafts, vec![101, 102]);
    assert!(!has_pub);

    let (drafts2, has_pub2) = find_conflicting_releases_for_tag(json, "v6.1FIX.15").unwrap();
    assert!(drafts2.is_empty());
    assert!(has_pub2);

    let (drafts3, has_pub3) = find_conflicting_releases_for_tag(json, "v6.1FIX.17").unwrap();
    assert!(drafts3.is_empty());
    assert!(!has_pub3);
}

#[test]
fn test_preview_overlay_mapping_extracts_config_subdir() {
    let tmp = tempdir().unwrap();
    let cfg_file = tmp.path().join("config").join("nested").join("demo.json");
    std::fs::create_dir_all(cfg_file.parent().unwrap()).unwrap();
    std::fs::write(&cfg_file, b"{}").unwrap();
    let (rel, _, _) =
        crate::publish::preview_overlay_mapping(&cfg_file.to_string_lossy(), tmp.path()).unwrap();
    assert_eq!(rel, "config/nested/demo.json");
}

#[test]
fn test_self_update_script_uses_local_mutex_inside_try() {
    let opts = crate::self_update::SelfUpdateScriptOptions {
        pid: 123,
        target_exe: std::path::PathBuf::from(r"C:\app\test.exe"),
        downloaded_exe: std::path::PathBuf::from(r"C:\tmp\new.exe"),
        expected_sha256: "abc".into(),
        relaunch_exe: std::path::PathBuf::from(r"C:\app\test.exe"),
        relaunch_args: String::new(),
        work_dir: std::path::PathBuf::from(r"C:\tmp"),
        log_file_name: "t.log".into(),
        mutex_prefix: "TestApp".into(),
        max_wait_iterations: 4,
        max_backup_retries: 4,
        max_copy_retries: 4,
        skip_alive_check: true,
        skip_relaunch_on_failure: true,
        keep_work_dir_on_exit: false,
    };
    let ps = crate::self_update::build_powershell_script(&opts);
    assert!(ps.contains("Local\\TestApp-SelfUpdate-"));
    assert!(!ps.contains("Global\\TestApp-SelfUpdate-"));
    assert!(ps.contains("try { $mutex = New-Object System.Threading.Mutex"));
}

#[test]
fn test_extract_tag_from_release_location() {
    use crate::net::extract_tag_from_release_location;
    assert_eq!(
        extract_tag_from_release_location(
            "https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/tag/v6.1FIX.21"
        ),
        Some("v6.1FIX.21".to_string())
    );
    assert_eq!(
        extract_tag_from_release_location(
            "https://github.com/foo/bar/releases/tag/v1.0.0?ref=abc#top"
        ),
        Some("v1.0.0".to_string())
    );
    assert_eq!(
        extract_tag_from_release_location("https://github.com/foo/bar/releases/latest"),
        None
    );
}

#[test]
fn test_get_world_dir_name_with_cjk_lines() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("server.properties"),
        "motd=A歡迎來到方可夢伺服器\nLevel-Name=sky_world\n",
    )
    .unwrap();
    assert_eq!(srv_prot::get_world_dir_name(dir.path()), "sky_world");
}

#[test]
fn test_resolve_safe_child_path_rejects_dot_root() {
    let dir = tempdir().unwrap();
    assert!(resolve_safe_child_path(dir.path(), ".").is_err());
    assert!(resolve_safe_child_path(dir.path(), "./").is_err());
    assert!(resolve_safe_child_path(dir.path(), "././").is_err());
}

#[test]
fn test_contains_path_boundary() {
    use crate::path_safety::contains_path_boundary;
    let base = "d:/game/lets go [6.1]";
    assert!(!contains_path_boundary(
        "-dgame=d:/game/lets go [6.1fix]/mods",
        base
    ));
    assert!(contains_path_boundary(
        "-dgame=d:/game/lets go [6.1]/mods",
        base
    ));
    assert!(contains_path_boundary(
        "\"d:/game/lets go [6.1]\"",
        base
    ));
    assert!(contains_path_boundary("d:/game/lets go [6.1]", base));
}

#[test]
fn test_find_conflicting_releases_paginated_arrays() {
    use crate::publish::find_conflicting_releases_for_tag;
    let json = r#"[
        {"id": 1, "tag_name": "v6.1FIX.1", "draft": false}
    ][
        {"id": 202, "tag_name": "v6.1FIX.26", "draft": true},
        {"id": 203, "tag_name": "v6.1FIX.25", "draft": false}
    ]"#;
    let (drafts, has_pub) = find_conflicting_releases_for_tag(json, "v6.1FIX.26").unwrap();
    assert_eq!(drafts, vec![202]);
    assert!(!has_pub);
    let (drafts2, has_pub2) = find_conflicting_releases_for_tag(json, "v6.1FIX.25").unwrap();
    assert!(drafts2.is_empty());
    assert!(has_pub2);
}

#[test]
fn test_preview_overlay_mapping_allows_equals_in_filename() {
    let dir = tempdir().unwrap();
    let jar = dir.path().join("mod=1.0.jar");
    std::fs::write(&jar, b"fake").unwrap();
    let (rel, resolved, leaf) =
        crate::publish::preview_overlay_mapping(&jar.to_string_lossy(), dir.path()).unwrap();
    assert_eq!(rel, "mods/mod=1.0.jar");
    assert_eq!(leaf, "mod=1.0.jar");
    assert!(resolved.is_file());
}
