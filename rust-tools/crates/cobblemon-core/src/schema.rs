use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterExeInfo {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchInfo {
    #[serde(default)]
    pub from_tag: String,
    #[serde(default)]
    pub to_tag: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub release_notes: String,
    #[serde(default)]
    pub delete_files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub base_tag: String,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub release_notes: String,
    #[serde(default)]
    pub updater_exe: Option<UpdaterExeInfo>,
    #[serde(default)]
    pub server_updater_exe: Option<UpdaterExeInfo>,
    #[serde(default)]
    pub patches: Vec<PatchInfo>,
    #[serde(default)]
    pub managed_mods: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub server_managed_mods: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileIndexEntry {
    pub sha256: String,
    pub size: u64,
}

pub type FileIndex = BTreeMap<String, FileIndexEntry>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffPatchMeta {
    #[serde(default)]
    pub from_tag: String,
    #[serde(default)]
    pub to_tag: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncActionItem {
    #[serde(default)]
    pub source_patch: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub change: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerActions {
    #[serde(default)]
    pub apply_from_patch: Vec<SyncActionItem>,
    #[serde(default)]
    pub delete_on_server: Vec<SyncActionItem>,
    #[serde(default)]
    pub server_protected_skipped: Vec<SyncActionItem>,
    #[serde(default)]
    pub protected_server_paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub from_tag: String,
    #[serde(default)]
    pub to_tag: String,
    #[serde(default)]
    pub base_tag: String,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub patch: Option<DiffPatchMeta>,
    #[serde(default)]
    pub patches: Vec<DiffPatchMeta>,
    #[serde(default)]
    pub category_stats: BTreeMap<String, usize>,
    #[serde(default)]
    pub server_actions: ServerActions,
    #[serde(default)]
    pub client_only_changes: Vec<SyncActionItem>,
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub modified: Vec<String>,
    #[serde(default)]
    pub deleted: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterState {
    #[serde(default)]
    pub installed_tag: String,
    #[serde(default)]
    pub installed_version_name: String,
    #[serde(default)]
    pub installed_managed_mods: Vec<String>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSyncState {
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub applied_count: usize,
    #[serde(default)]
    pub deleted_count: usize,
    #[serde(default)]
    pub last_backup_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackManifest {
    #[serde(default)]
    pub from_tag: String,
    #[serde(default)]
    pub to_tag: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub overwritten_files: Vec<String>,
    #[serde(default)]
    pub deleted_files: Vec<String>,
    #[serde(default)]
    pub added_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientUserSettings {
    #[serde(default)]
    pub game_dir: String,
    #[serde(default = "default_true")]
    pub auto_launch: bool,
    #[serde(default)]
    pub shortcut_created: bool,
    #[serde(default = "default_true")]
    pub bg_notify_enabled: bool,
    #[serde(default = "default_check_interval_mins")]
    pub check_interval_mins: u32,
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub launch_on_startup: bool,
    #[serde(default)]
    pub last_notified_tag: String,
}

impl Default for ClientUserSettings {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            auto_launch: true,
            shortcut_created: false,
            bg_notify_enabled: true,
            check_interval_mins: default_check_interval_mins(),
            close_to_tray: true,
            launch_on_startup: false,
            last_notified_tag: String::new(),
        }
    }
}

fn default_check_interval_mins() -> u32 {
    15
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerUserSettings {
    #[serde(default)]
    pub server_dir: String,
    #[serde(default = "default_true")]
    pub protect_existing_configs: bool,
}

impl Default for ServerUserSettings {
    fn default() -> Self {
        Self {
            server_dir: String::new(),
            protect_existing_configs: true,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub url: String,
    pub expected_sha256: String,
    pub expected_size: u64,
    pub is_legacy_versionless: bool,
}
