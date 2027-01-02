use anyhow::{bail, Context, Result};
use std::path::{Component, Path, PathBuf};

pub fn normalize_rel(rel_path: &str) -> String {
    rel_path
        .replace('\\', "/")
        .trim()
        .trim_start_matches('/')
        .to_string()
}

pub fn normalize_safe_rel_path(rel: &str) -> Result<String> {
    let norm = normalize_rel(rel);
    if norm.is_empty() {
        bail!("目標相對路徑不可為空：{rel}");
    }
    if norm.contains(':') || Path::new(&norm).is_absolute() {
        bail!("目標路徑不可為絕對路徑：{rel}");
    }
    for seg in norm.split('/') {
        if seg == ".." || seg == "." {
            bail!("目標路徑不可包含 '.' 或 '..'：{rel}");
        }
    }
    Ok(norm)
}

/// Resolves a relative path safely under `root_dir`, rejecting Zip Slip,
/// absolute paths, drive letters, and `..` directory traversal.
pub fn resolve_safe_child_path(root_dir: &Path, rel_path: &str) -> Result<PathBuf> {
    if rel_path.trim().is_empty() {
        bail!("偵測到空的相對路徑。");
    }
    let clean = rel_path.replace('\\', "/").trim().to_string();
    if clean.starts_with('/') || clean.contains(':') {
        bail!("偵測到不安全的絕對路徑：{rel_path}");
    }

    let mut normalized_parts: Vec<&str> = Vec::new();
    for comp in clean.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            bail!("偵測到不安全的路徑穿越：{rel_path}");
        }
        normalized_parts.push(comp);
    }

    if normalized_parts.is_empty() {
        bail!("偵測到無效的相對路徑（不可指向根目錄本身）：{rel_path}");
    }

    // Double-check using Path::components on the raw clean string
    for c in Path::new(&clean).components() {
        match c {
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                bail!("偵測到不安全的路徑穿越：{rel_path}");
            }
            _ => {}
        }
    }

    let mut out = if root_dir.is_absolute() {
        root_dir.to_path_buf()
    } else {
        std::env::current_dir()
            .context("無法取得目前工作目錄")?
            .join(root_dir)
    };
    for part in normalized_parts {
        out.push(part);
    }

    // Canonical prefix verification when root exists
    if let Ok(canon_root) = root_dir.canonicalize() {
        let root_str = canon_root.to_string_lossy().to_lowercase();
        let root_trim = root_str.trim_end_matches(&['\\', '/'][..]);
        let mut probe = out.as_path();
        while !probe.exists() {
            match probe.parent() {
                Some(p) => probe = p,
                None => break,
            }
        }
        if let Ok(canon_probe) = probe.canonicalize() {
            let probe_str = canon_probe.to_string_lossy().to_lowercase();
            let probe_trim = probe_str.trim_end_matches(&['\\', '/'][..]);
            if probe_trim != root_trim
                && !probe_trim.starts_with(&format!("{root_trim}\\"))
                && !probe_trim.starts_with(&format!("{root_trim}/"))
            {
                bail!("偵測到不安全的路徑穿越（超出根目錄）：{rel_path}");
            }
        }
    }

    Ok(out)
}

pub fn clear_readonly_if_exists(path: &Path) {
    if !path.exists() {
        return;
    }
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            #[cfg(windows)]
            #[allow(clippy::permissions_set_readonly_false)]
            {
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(path, perms);
            }
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                perms.set_mode(perms.mode() | 0o200);
                let _ = std::fs::set_permissions(path, perms);
            }
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 KB".to_string();
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{:.1} MB", mb)
    } else {
        let kb = (bytes as f64 / 1024.0).max(1.0);
        format!("{:.0} KB", kb)
    }
}

pub fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

pub fn write_text_utf8_no_bom(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }
    clear_readonly_if_exists(path);
    std::fs::write(path, content.as_bytes())
        .with_context(|| format!("寫入檔案失敗：{}", path.display()))?;
    Ok(())
}

/// Checks whether `needle` appears in `haystack` delimited by path/argument boundaries
/// so `.../6.1FIX` does not falsely match `.../6.1`. Both inputs should be lowercased
/// and slash-normalized.
pub fn contains_path_boundary(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let n_len = needle.len();
    let mut start = 0usize;
    while let Some(rel_idx) = haystack[start..].find(needle) {
        let idx = start + rel_idx;
        let before_ok = idx == 0
            || matches!(
                bytes[idx - 1],
                b' ' | b'\t' | b'"' | b'\'' | b'=' | b':' | b';' | b',' | b'('
            );
        let after_idx = idx + n_len;
        let after_ok = after_idx == bytes.len()
            || matches!(
                bytes[after_idx],
                b'/' | b'\\' | b'"' | b'\'' | b' ' | b'\t' | b':' | b';' | b',' | b')'
            );
        if before_ok && after_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}
