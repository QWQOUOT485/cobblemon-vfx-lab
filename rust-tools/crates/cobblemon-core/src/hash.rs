use crate::schema::{FileIndex, FileIndexEntry};
use anyhow::{Context, Result};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const HASH_BUF_SIZE: usize = 1024 * 1024;

pub fn compute_sha256(path: &Path) -> Result<String> {
    let f = File::open(path).with_context(|| format!("無法開啟檔案計算 SHA-256：{}", path.display()))?;
    let mut reader = BufReader::with_capacity(HASH_BUF_SIZE, f);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF_SIZE];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn compute_sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Walks `root` and hashes all non-excluded files in parallel using Rayon.
pub fn build_file_index_parallel<F>(root: &Path, is_excluded: F) -> Result<FileIndex>
where
    F: Fn(&str) -> bool + Sync,
{
    let mut candidates: Vec<(String, PathBuf, u64)> = Vec::new();
    let root_canon = root.to_path_buf();

    for entry in WalkDir::new(&root_canon).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let full = entry.path();
        let rel_path = full
            .strip_prefix(&root_canon)
            .with_context(|| format!("無法取得相對路徑：{}", full.display()))?;
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        if is_excluded(&rel) {
            continue;
        }
        let size = entry.metadata()?.len();
        candidates.push((rel, full.to_path_buf(), size));
    }

    let hashed: Result<Vec<(String, FileIndexEntry)>> = candidates
        .into_par_iter()
        .map(|(rel, path, size)| {
            let sha256 = compute_sha256(&path)?;
            Ok((rel, FileIndexEntry { sha256, size }))
        })
        .collect();

    let mut index = FileIndex::new();
    for (k, v) in hashed? {
        index.insert(k, v);
    }
    Ok(index)
}
