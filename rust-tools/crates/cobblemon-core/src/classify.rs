use crate::path_safety::{normalize_rel, strip_bom};
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClassification {
    pub scope: String,
    pub category: String,
    pub reason: String,
}

const EXCLUDE_TOP_DIRS: &[&str] = &[
    "logs",
    "saves",
    "screenshots",
    "xaero",
    ".mixin.out",
    ".fabric",
    "downloads",
    "crash-reports",
    "debug",
    "cobbledex-export",
    "cobbledex-server-cache",
    "cobbledex-sprites",
    "catchrate-logs",
    "cobblemon-battle-logs",
    "java",
    ".updater_cache",
    "PCL",
    "CustomSkinLoader",
    "showdown",
];

const EXCLUDE_ROOT_FILES: &[&str] = &[
    "options.txt.bak_orig",
    "updater_state.json",
    "installed_state.json",
    "servers.dat",
    "servers.dat_old",
    "command_history.txt",
    "patchouli_data.json",
    "TrashSlotSaveState.json",
];

const EXCLUDE_REL_PREFIXES: &[&str] = &["config/chiselmon/worlds/", "config/jei/world/"];
const EXCLUDE_REL_EXACT: &[&str] = &["config/jade/usernamecache.json", "config/sodium-fingerprint.json"];

pub fn is_excluded_rel_path(rel: &str, src_ver_name: Option<&str>) -> bool {
    let norm = normalize_rel(rel);
    let top_seg = norm.split('/').next().unwrap_or("");
    if EXCLUDE_TOP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(top_seg)) {
        return true;
    }
    if top_seg.to_lowercase().starts_with("xaerowaypoints_") {
        return true;
    }
    if EXCLUDE_ROOT_FILES.iter().any(|f| f.eq_ignore_ascii_case(&norm)) {
        return true;
    }
    if let Some(vn) = src_ver_name {
        if !vn.is_empty()
            && (norm.eq_ignore_ascii_case(&format!("{vn}.jar"))
                || norm.eq_ignore_ascii_case(&format!("{vn}.json")))
        {
            return true;
        }
    }
    let lower = norm.to_lowercase();
    if EXCLUDE_REL_EXACT.iter().any(|e| *e == lower) {
        return true;
    }
    EXCLUDE_REL_PREFIXES.iter().any(|p| lower.starts_with(p))
}

pub fn get_diff_group(rel: &str) -> &'static str {
    let lower = normalize_rel(rel).to_lowercase();
    if lower.starts_with("mods/") {
        "mods"
    } else if lower.starts_with("resourcepacks/") {
        "resourcepacks"
    } else if lower.starts_with("global_packs/") {
        "global_packs"
    } else if lower.starts_with("datapacks/") {
        "datapacks"
    } else if lower.starts_with("kubejs/") {
        "kubejs"
    } else if lower.starts_with("showdown/") {
        "showdown"
    } else if lower.starts_with("defaultconfigs/") {
        "defaultconfigs"
    } else if lower.starts_with("shaderpacks/") {
        "shaderpacks"
    } else if lower.starts_with("config/") {
        "config"
    } else {
        "other"
    }
}

pub fn is_client_only_config(rel: &str) -> bool {
    let norm = normalize_rel(rel).to_lowercase();
    let Some(sub) = norm.strip_prefix("config/") else {
        return false;
    };
    const EXACT_CLIENT: &[&str] = &[
        "iris.properties",
        "reactivemusic.json5",
        "letsgo_social/client.json",
        "letsgo_social-ui.json",
        "ftbchunks-client.snbt",
        "fabric/indigo-renderer.properties",
        "xaerohud.txt",
        "xaeroplus.txt",
        "cobblemonpcplus-favorites.json",
        "cobblemonpcplus-pins.json",
        "cobblemonpcplus-filters.json",
        "cobblemon_quick_teams_singleplayer_.json",
    ];
    if EXACT_CLIENT.contains(&sub) {
        return true;
    }
    const PREFIX_CLIENT: &[&str] = &[
        "jade/",
        "jei/",
        "inventoryprofilesnext/",
        "euphoria_patcher/",
        "jostar-pack-recovery/",
        "jamlib/",
        "xaero/",
        "xaerominimap",
        "xaeroworldmap",
        "sodium-",
        "cobblemonpcplus-",
        "cobblemon_quick_teams",
    ];
    if PREFIX_CLIENT.iter().any(|p| sub.starts_with(p)) {
        return true;
    }
    sub.contains("-client.") || sub.contains("_client.")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModMetadata {
    pub mod_id: String,
    pub version: String,
    pub environment: String,
}

/// Inspects `fabric.mod.json` or `quilt.mod.json` inside a JAR to determine environment (`client`, `server`, or `*`).
pub fn inspect_mod_environment(jar_path: &Path) -> Option<ModMetadata> {
    let file = File::open(jar_path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;

    if let Ok(mut entry) = archive.by_name("fabric.mod.json") {
        let mut txt = String::new();
        if entry.read_to_string(&mut txt).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(strip_bom(&txt)) {
                let env = val
                    .get("environment")
                    .and_then(|v| v.as_str())
                    .unwrap_or("*")
                    .to_string();
                let mod_id = val
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let version = val
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                return Some(ModMetadata {
                    mod_id,
                    version,
                    environment: env,
                });
            }
        }
    }

    if let Ok(mut entry) = archive.by_name("quilt.mod.json") {
        let mut txt = String::new();
        if entry.read_to_string(&mut txt).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(strip_bom(&txt)) {
                if let Some(ql) = val.get("quilt_loader") {
                    let mod_id = ql
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let version = ql
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    return Some(ModMetadata {
                        mod_id,
                        version,
                        environment: "*".to_string(),
                    });
                }
            }
        }
    }

    None
}

/// Checks if a resourcepack ZIP contains any `data/` entries (dual resource+datapack).
pub fn inspect_resourcepack_has_data(zip_path: &Path) -> std::io::Result<bool> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let norm = entry.name().replace('\\', "/").to_lowercase();
            if norm.starts_with("data/") {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn classify_file_for_sync(
    rel: &str,
    change_type: &str,
    full_path: Option<&Path>,
) -> FileClassification {
    let norm = normalize_rel(rel);
    let lower = norm.to_lowercase();
    let grp = get_diff_group(&norm).to_string();

    if lower == "defaultconfigs/ftbessentials-server.snbt" || lower == "config/ftbessentials.snbt" {
        return FileClassification {
            scope: "server-protected".to_string(),
            category: grp,
            reason: "伺服器本機受保護設定（預設檔已略過，請勿覆蓋伺服器端自訂規則）".to_string(),
        };
    }

    if lower == "options.txt"
        || lower == "data/fabricdefaultresourcepacks.dat"
        || lower.starts_with("shaderpacks/")
        || lower.starts_with("showdown/")
        || lower.starts_with("bivrik/")
        || lower.starts_with("cobblenav/")
    {
        let reason = if lower.starts_with("showdown/") {
            "Cobblemon 啟動時自動管理／升級的執行期目錄（無須手動同步）"
        } else {
            "純客戶端畫面／操作設定"
        };
        return FileClassification {
            scope: "client-only".to_string(),
            category: grp,
            reason: reason.to_string(),
        };
    }

    if lower.starts_with("mods/") && lower.ends_with(".jar") {
        if change_type == "deleted" {
            return FileClassification {
                scope: "both".to_string(),
                category: "mods".to_string(),
                reason: "移除舊模組（若伺服器 mods/ 內有此檔請刪除）".to_string(),
            };
        }
        if let Some(fp) = full_path {
            if fp.exists() {
                if let Some(meta) = inspect_mod_environment(fp) {
                    let env_lower = meta.environment.trim().to_lowercase();
                    let label = if !meta.mod_id.is_empty() {
                        format!(
                            "id={}, ver={}, env={}",
                            meta.mod_id, meta.version, meta.environment
                        )
                    } else {
                        format!("env={}", meta.environment)
                    };
                    if env_lower == "client" {
                        return FileClassification {
                            scope: "client-only".to_string(),
                            category: "mods".to_string(),
                            reason: format!("純客戶端模組（{label}）"),
                        };
                    } else if env_lower == "server" {
                        return FileClassification {
                            scope: "server-only".to_string(),
                            category: "mods".to_string(),
                            reason: format!("純伺服端模組（{label}）"),
                        };
                    } else {
                        return FileClassification {
                            scope: "both".to_string(),
                            category: "mods".to_string(),
                            reason: format!("雙端模組（{label}）"),
                        };
                    }
                } else {
                    return FileClassification {
                        scope: "both".to_string(),
                        category: "mods".to_string(),
                        reason: "模組（無法解析 metadata，保守視為雙端必須同步）".to_string(),
                    };
                }
            }
        }
        return FileClassification {
            scope: "both".to_string(),
            category: "mods".to_string(),
            reason: "模組（雙端預設必須同步）".to_string(),
        };
    }

    if lower.starts_with("resourcepacks/") {
        if lower.ends_with(".rpo") {
            return FileClassification {
                scope: "client-only".to_string(),
                category: "resourcepacks".to_string(),
                reason: "純客戶端資源包選項檔（.rpo）".to_string(),
            };
        }
        if change_type == "deleted" {
            return FileClassification {
                scope: "both".to_string(),
                category: "resourcepacks".to_string(),
                reason: "移除舊資源/資料包（若伺服器 resourcepacks/ 內有此檔請刪除）".to_string(),
            };
        }
        if lower.ends_with(".zip") {
            if let Some(fp) = full_path {
                if fp.exists() {
                    return match inspect_resourcepack_has_data(fp) {
                        Ok(true) => FileClassification {
                            scope: "both".to_string(),
                            category: "resourcepacks".to_string(),
                            reason: "雙用資源/資料包（含 data/，因 global_packs.toml 載入 resourcepacks/，伺服器必須同步）".to_string(),
                        },
                        Ok(false) => FileClassification {
                            scope: "client-only".to_string(),
                            category: "resourcepacks".to_string(),
                            reason: "純視覺資源包（僅含 assets/）".to_string(),
                        },
                        Err(_) => FileClassification {
                            scope: "both".to_string(),
                            category: "resourcepacks".to_string(),
                            reason: "資源包壓縮檔（無法解析內容，保守視為雙端同步）".to_string(),
                        },
                    };
                }
            }
        }
        return FileClassification {
            scope: "both".to_string(),
            category: "resourcepacks".to_string(),
            reason: "資源包檔案（保守視為建議伺服器確認）".to_string(),
        };
    }

    if lower.starts_with("global_packs/")
        || lower.starts_with("datapacks/")
        || lower.starts_with("kubejs/")
        || lower.starts_with("defaultconfigs/")
    {
        return FileClassification {
            scope: "both".to_string(),
            category: grp.clone(),
            reason: format!("伺服端／雙端必要資料（{grp}）"),
        };
    }

    if lower.starts_with("config/") {
        if is_client_only_config(&norm) {
            return FileClassification {
                scope: "client-only".to_string(),
                category: "config".to_string(),
                reason: "純客戶端設定檔".to_string(),
            };
        }
        return FileClassification {
            scope: "both".to_string(),
            category: "config".to_string(),
            reason: "共通／伺服器設定或語言檔".to_string(),
        };
    }

    FileClassification {
        scope: "both".to_string(),
        category: grp,
        reason: "其他變更檔案（建議伺服器比對確認）".to_string(),
    }
}
