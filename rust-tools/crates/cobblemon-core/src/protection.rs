use crate::path_safety::{clear_readonly_if_exists, normalize_rel, strip_bom, write_text_utf8_no_bom};
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub mod personal {
    use super::*;

    const EXACT_PROTECTED_FILES: &[&str] = &[
        "servers.dat",
        "servers.dat_old",
        "command_history.txt",
        "config/iris.properties",
        "config/sodium-options.json",
        "config/sodium-extra-options.json",
        "config/xaerohud.txt",
        "config/xaeroplus.txt",
        "config/cobblemonpcplus-favorites.json",
        "config/cobblemonpcplus-pins.json",
        "config/cobblemonpcplus-filters.json",
        "config/cobblemon_quick_teams_singleplayer_.json",
        "config/reactivemusic.json5",
    ];

    const PROTECTED_DIR_PREFIXES: &[&str] = &[
        "xaero/",
        "screenshots/",
        "saves/",
        "schematics/",
        "config/xaero/",
        "config/inventoryprofilesnext/",
        "config/jei/",
    ];

    const OPTIONS_FROM_NEW: &[&str] = &["resourcePacks", "incompatibleResourcePacks", "version"];

    pub fn is_protected_relative_to_version(rel_path: &str) -> bool {
        if rel_path.is_empty() {
            return false;
        }
        let norm = normalize_rel(rel_path);
        let lower = norm.to_lowercase();

        if EXACT_PROTECTED_FILES.contains(&lower.as_str()) {
            return true;
        }
        if PROTECTED_DIR_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return true;
        }

        if let Some(file_name) = lower.strip_prefix("config/") {
            if !file_name.contains('/') {
                if (file_name.starts_with("xaerominimap") || file_name.starts_with("xaeroworldmap"))
                    && file_name.ends_with(".txt")
                    && !file_name.contains(".backup")
                {
                    return true;
                }
                if file_name.starts_with("cobblemon_quick_teams") && file_name.ends_with(".json") {
                    return true;
                }
            }
        }
        false
    }

    pub fn is_options_txt_relative_to_version(rel_path: &str) -> bool {
        normalize_rel(rel_path).eq_ignore_ascii_case("options.txt")
    }

    pub fn merge_options_txt_content(
        old_content: &str,
        new_content: &str,
        version_dir: Option<&Path>,
    ) -> String {
        let mut ordered_keys: Vec<String> = Vec::new();
        let mut values: HashMap<String, String> = HashMap::new();
        let mut old_resource_packs: Option<String> = None;

        for line in strip_bom(old_content).replace("\r\n", "\n").split('\n') {
            if line.is_empty() {
                continue;
            }
            if let Some(idx) = line.find(':') {
                if idx == 0 {
                    continue;
                }
                let k = line[..idx].to_string();
                let v = line[idx + 1..].to_string();
                if !values.contains_key(&k) {
                    ordered_keys.push(k.clone());
                }
                if k == "resourcePacks" {
                    old_resource_packs = Some(v.clone());
                }
                values.insert(k, v);
            }
        }

        for line in strip_bom(new_content).replace("\r\n", "\n").split('\n') {
            if line.is_empty() {
                continue;
            }
            if let Some(idx) = line.find(':') {
                if idx == 0 {
                    continue;
                }
                let k = line[..idx].to_string();
                let v = line[idx + 1..].to_string();
                if k == "resourcePacks" {
                    if let Some(ref old_rp) = old_resource_packs {
                        if !values.contains_key(&k) {
                            ordered_keys.push(k.clone());
                        }
                        values.insert(k, merge_resource_packs_json(old_rp, &v, version_dir));
                        continue;
                    }
                }
                match values.entry(k) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        ordered_keys.push(e.key().clone());
                        e.insert(v);
                    }
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        if OPTIONS_FROM_NEW.contains(&e.key().as_str()) {
                            e.insert(v);
                        }
                    }
                }
            }
        }

        let mut out = String::new();
        for k in ordered_keys {
            if let Some(v) = values.get(&k) {
                out.push_str(&k);
                out.push(':');
                out.push_str(v);
                out.push_str("\r\n");
            }
        }
        out
    }

    fn merge_resource_packs_json(
        old_val: &str,
        new_val: &str,
        version_dir: Option<&Path>,
    ) -> String {
        let (Ok(old_list), Ok(new_list)) = (
            serde_json::from_str::<Vec<String>>(old_val),
            serde_json::from_str::<Vec<String>>(new_val),
        ) else {
            return new_val.to_string();
        };

        let mut merged: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for item in new_list {
            let key = item.to_lowercase();
            if !item.is_empty() && seen.insert(key) {
                merged.push(item);
            }
        }

        for item in old_list {
            let key = item.to_lowercase();
            if item.is_empty() || seen.contains(&key) {
                continue;
            }
            let keep = if key.starts_with("file/") {
                let pack_name = &item[5..];
                match version_dir {
                    None => true,
                    Some(vd) => vd.join("resourcepacks").join(pack_name).exists(),
                }
            } else {
                // Preserve player-enabled built-in/mod resource packs (e.g. programmer_art, high_contrast, modid:pack)
                true
            };
            if keep && seen.insert(key) {
                merged.push(item);
            }
        }

        serde_json::to_string(&merged).unwrap_or_else(|_| new_val.to_string())
    }

    pub fn merge_options_from_new_bytes(local_options_path: &Path, new_bytes: &[u8]) -> Result<()> {
        let new_text = String::from_utf8_lossy(new_bytes);
        let new_text = strip_bom(&new_text);

        if let Some(dir) = local_options_path.parent() {
            if !dir.as_os_str().is_empty() && !dir.exists() {
                std::fs::create_dir_all(dir)?;
            }
        }

        if !local_options_path.exists() {
            return write_text_utf8_no_bom(local_options_path, new_text);
        }

        let bak_path = local_options_path.with_file_name("options.txt.bak_orig");
        if !bak_path.exists() {
            let _ = std::fs::copy(local_options_path, &bak_path);
        }

        let old_text = std::fs::read_to_string(local_options_path).unwrap_or_default();
        let merged = merge_options_txt_content(&old_text, new_text, local_options_path.parent());
        write_text_utf8_no_bom(local_options_path, &merged)
    }

    pub fn import_old_settings(old_ver: &Path, new_ver: &Path) -> Result<usize> {
        let old_canon = old_ver.canonicalize().unwrap_or_else(|_| old_ver.to_path_buf());
        let new_canon = new_ver.canonicalize().unwrap_or_else(|_| new_ver.to_path_buf());
        if old_canon == new_canon
            || new_canon.starts_with(&old_canon)
            || old_canon.starts_with(&new_canon)
        {
            anyhow::bail!("來源與目標不可為相同資料夾，或互為父子資料夾！");
        }

        let mut count = 0usize;

        let old_opt = old_ver.join("options.txt");
        let new_opt = new_ver.join("options.txt");
        if old_opt.exists() {
            let old_text = std::fs::read_to_string(&old_opt).unwrap_or_default();
            let new_text = if new_opt.exists() {
                std::fs::read_to_string(&new_opt).unwrap_or_default()
            } else {
                String::new()
            };
            let merged = merge_options_txt_content(&old_text, &new_text, Some(new_ver));
            write_text_utf8_no_bom(&new_opt, &merged)?;
            count += 1;
        }

        let files = [
            "servers.dat",
            "command_history.txt",
            "config/iris.properties",
            "config/sodium-options.json",
            "config/sodium-extra-options.json",
            "config/xaerohud.txt",
            "config/xaeroplus.txt",
            "config/cobblemonpcplus-favorites.json",
            "config/cobblemonpcplus-pins.json",
            "config/cobblemonpcplus-filters.json",
            "config/cobblemon_quick_teams_singleplayer_.json",
            "config/ReactiveMusic.json5",
        ];
        for rel in files {
            let src = old_ver.join(rel);
            if src.is_file() {
                let dst = new_ver.join(rel);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p)?;
                }
                clear_readonly_if_exists(&dst);
                std::fs::copy(&src, &dst)?;
                count += 1;
            }
        }

        let old_cfg = old_ver.join("config");
        let new_cfg = new_ver.join("config");
        if old_cfg.is_dir() {
            for entry in std::fs::read_dir(&old_cfg)?.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fn_name = entry.file_name().to_string_lossy().to_string();
                let lower = fn_name.to_lowercase();
                let is_match = ((lower.starts_with("xaerominimap") || lower.starts_with("xaeroworldmap"))
                    && lower.ends_with(".txt")
                    && !lower.contains(".backup"))
                    || (lower.starts_with("cobblemon_quick_teams") && lower.ends_with(".json"));
                if is_match {
                    std::fs::create_dir_all(&new_cfg)?;
                    let dst = new_cfg.join(&fn_name);
                    clear_readonly_if_exists(&dst);
                    std::fs::copy(&p, &dst)?;
                    count += 1;
                }
            }
        }

        let dirs = [
            "xaero",
            "screenshots",
            "schematics",
            "config/xaero",
            "config/inventoryprofilesnext",
            "config/jei",
        ];
        for rel in dirs {
            let src = old_ver.join(rel);
            if src.is_dir() {
                copy_dir_recursive(&src, &new_ver.join(rel), false)?;
                count += 1;
            }
        }

        let old_saves = old_ver.join("saves");
        if old_saves.is_dir() {
            let new_saves = new_ver.join("saves");
            for entry in std::fs::read_dir(&old_saves)?.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let dst = new_saves.join(entry.file_name());
                    if !dst.exists() {
                        copy_dir_recursive(&p, &dst, false)?;
                        count += 1;
                    }
                }
            }
        }

        Ok(count)
    }

    fn copy_dir_recursive(src: &Path, dst: &Path, skip_existing: bool) -> Result<()> {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let path = entry.path();
            let target = dst.join(entry.file_name());
            if path.is_dir() {
                copy_dir_recursive(&path, &target, skip_existing)?;
            } else {
                if skip_existing && target.exists() {
                    continue;
                }
                clear_readonly_if_exists(&target);
                std::fs::copy(&path, &target)?;
            }
        }
        Ok(())
    }
}

pub mod server {
    use super::*;

    pub const DEFAULT_PROTECTED_SERVER_PATHS: &[&str] = &[
        "server.properties",
        "world/",
        "ops.json",
        "whitelist.json",
        "banned-players.json",
        "banned-ips.json",
        "eula.txt",
        "config/ftbessentials.snbt",
        "defaultconfigs/ftbessentials-server.snbt",
        "logs/",
        "crash-reports/",
        "backups/",
    ];

    const EXACT_HARD_PROTECTED: &[&str] = &[
        "server.properties",
        "ops.json",
        "whitelist.json",
        "banned-players.json",
        "banned-ips.json",
        "usercache.json",
        "usernamecache.json",
        "eula.txt",
        "config/ftbessentials.snbt",
        "defaultconfigs/ftbessentials-server.snbt",
        "server_sync_state.json",
        "server_updater_keep.txt",
    ];

    const HARD_PROTECTED_DIR_PREFIXES: &[&str] = &[
        "world/",
        "logs/",
        "crash-reports/",
        "backups/",
        "libraries/",
        "versions/",
        ".server_updater_cache/",
    ];

    const SCRIPT_EXTS: &[&str] = &[".bat", ".cmd", ".ps1", ".sh"];

    pub fn get_world_dir_name(server_dir: &Path) -> String {
        let props = server_dir.join("server.properties");
        if let Ok(content) = std::fs::read_to_string(&props) {
            for line in strip_bom(&content).lines() {
                let ln = line.trim();
                if ln.is_empty() || ln.starts_with('#') {
                    continue;
                }
                if let Some(rest) = ln.strip_prefix("level-name=") {
                    let val = rest.trim();
                    if !val.is_empty()
                        && !val.contains('/')
                        && !val.contains('\\')
                        && !val.contains("..")
                    {
                        return val.to_string();
                    }
                }
                // Case-insensitive match
                if ln.len() >= 11 && ln[..11].eq_ignore_ascii_case("level-name=") {
                    let val = ln[11..].trim();
                    if !val.is_empty()
                        && !val.contains('/')
                        && !val.contains('\\')
                        && !val.contains("..")
                    {
                        return val.to_string();
                    }
                }
            }
        }
        "world".to_string()
    }

    pub fn is_hard_protected(rel_path: &str, custom_world_dir: &str) -> bool {
        let norm = normalize_rel(rel_path);
        if norm.is_empty() {
            return true;
        }
        let lower = norm.to_lowercase();
        if EXACT_HARD_PROTECTED.contains(&lower.as_str()) {
            return true;
        }

        let cw = custom_world_dir.trim().trim_matches(&['/', '\\'][..]).to_lowercase();
        if !cw.is_empty() && lower.starts_with(&format!("{cw}/")) {
            return true;
        }
        if HARD_PROTECTED_DIR_PREFIXES
            .iter()
            .any(|p| lower.starts_with(p))
        {
            return true;
        }

        if !lower.contains('/') {
            if SCRIPT_EXTS.iter().any(|ext| lower.ends_with(ext)) {
                return true;
            }
            if lower == "server.jar"
                || (lower.starts_with("fabric-server-") && lower.ends_with(".jar"))
            {
                return true;
            }
        }
        false
    }

    pub fn is_runtime_auto_managed(rel_path: &str) -> bool {
        normalize_rel(rel_path).to_lowercase().starts_with("showdown/")
    }

    pub fn is_config_path(rel_path: &str) -> bool {
        let lower = normalize_rel(rel_path).to_lowercase();
        lower.starts_with("config/") || lower.starts_with("defaultconfigs/")
    }

    pub fn load_custom_keep_list(server_dir: &Path) -> HashSet<String> {
        let mut keep = HashSet::new();
        let p = server_dir.join("server_updater_keep.txt");
        if let Ok(content) = std::fs::read_to_string(&p) {
            for line in strip_bom(&content).lines() {
                let ln = line.trim();
                if ln.is_empty() || ln.starts_with('#') {
                    continue;
                }
                let norm = normalize_rel(ln);
                if !norm.is_empty() {
                    keep.insert(norm);
                }
            }
        }
        keep
    }

    pub fn is_custom_kept(rel_path: &str, custom_keep: &HashSet<String>) -> bool {
        if custom_keep.is_empty() {
            return false;
        }
        let norm = normalize_rel(rel_path);
        let norm_lower = norm.to_lowercase();
        let leaf_lower = norm
            .rsplit('/')
            .next()
            .unwrap_or(&norm)
            .to_lowercase();
        custom_keep.iter().any(|k| {
            let kl = k.to_lowercase();
            kl == norm_lower || (!leaf_lower.is_empty() && kl == leaf_lower)
        })
    }

    pub fn save_custom_keep_list(server_dir: &Path, custom_keep: &HashSet<String>) -> Result<()> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut sorted: Vec<String> = Vec::new();
        for raw in custom_keep {
            let norm = normalize_rel(raw);
            if !norm.is_empty() && seen.insert(norm.to_lowercase()) {
                sorted.push(norm);
            }
        }
        sorted.sort_by_key(|a| a.to_lowercase());

        let mut out = String::new();
        out.push_str("# 此檔案由方可夢伺服器更新器管理（UTF-8）\r\n");
        out.push_str("# 列於此處的官方項目已通過 3 次確認解鎖：同步時不覆蓋、不刪除、不補回。\r\n");
        out.push_str("# 建議透過更新器介面「模組鎖定管理」進行修改。\r\n");
        for item in sorted {
            out.push_str(&item);
            out.push_str("\r\n");
        }
        write_text_utf8_no_bom(&server_dir.join("server_updater_keep.txt"), &out)
    }
}
