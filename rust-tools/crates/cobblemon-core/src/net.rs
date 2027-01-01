use crate::path_safety::{clear_readonly_if_exists, format_bytes, strip_bom};
use crate::zip_util::read_zip_text_entry;
use crate::{
    diff_summary_url, metadata_zip_url_for_tag, LATEST_RELEASE_URL, MANIFEST_URL, METADATA_ZIP_URL,
};
use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::StatusCode;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn is_safe_https_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return false;
    }
    match reqwest::Url::parse(trimmed) {
        Ok(u) => u.scheme().eq_ignore_ascii_case("https"),
        Err(_) => false,
    }
}

pub fn fresh_url(url: &str) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{url}{sep}t={ts}")
}

pub fn build_client(user_agent: &str, timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .context("建立 HTTPS 連線用戶端失敗")
}

/// Download client with a fast connect timeout and a generous 30-minute transfer timeout
/// so slow connections can finish large patches without being cut off at 120 seconds.
pub fn build_download_client(user_agent: &str) -> Result<Client> {
    Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(1800))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .context("建立 HTTPS 下載用戶端失敗")
}

#[derive(Debug)]
struct HttpErrorWithStatus {
    status: Option<StatusCode>,
    message: String,
}

impl std::fmt::Display for HttpErrorWithStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for HttpErrorWithStatus {}

pub fn fetch_bytes(url: &str, user_agent: &str, timeout_secs: u64) -> Result<Vec<u8>> {
    if !is_safe_https_url(url) {
        bail!("拒絕不安全的非 HTTPS 網址：{url}");
    }
    let client = build_client(user_agent, timeout_secs)?;
    let mut last_err: Option<anyhow::Error> = None;

    for attempt in 1..=3 {
        match client.get(url).send() {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    match resp.bytes() {
                        Ok(b) => return Ok(b.to_vec()),
                        Err(e) => last_err = Some(anyhow::Error::new(e)),
                    }
                } else {
                    let err = HttpErrorWithStatus {
                        status: Some(status),
                        message: format!("遠端伺服器傳回錯誤 HTTP {}：{url}", status.as_u16()),
                    };
                    let is_404 = status == StatusCode::NOT_FOUND;
                    last_err = Some(anyhow::Error::new(err));
                    if is_404 {
                        break;
                    }
                }
            }
            Err(e) => {
                last_err = Some(anyhow::Error::new(e));
            }
        }
        if attempt < 3 {
            std::thread::sleep(Duration::from_secs(attempt));
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("下載失敗：{url}")))
}

pub fn fetch_text(url: &str, user_agent: &str, timeout_secs: u64) -> Result<String> {
    let bytes = fetch_bytes(url, user_agent, timeout_secs)?;
    let text = String::from_utf8(bytes).context("遠端內容不是有效的 UTF-8 文字")?;
    Ok(strip_bom(&text).to_string())
}

fn is_http_404(err: &anyhow::Error) -> bool {
    err.downcast_ref::<HttpErrorWithStatus>()
        .and_then(|e| e.status)
        == Some(StatusCode::NOT_FOUND)
}

pub fn fetch_json_from_metadata_zip(
    zip_url: &str,
    entry_name: &str,
    fallback_url: &str,
    user_agent: &str,
    timeout_secs: u64,
) -> Result<String> {
    match fetch_bytes(&fresh_url(zip_url), user_agent, timeout_secs) {
        Ok(zip_bytes) => {
            let txt = read_zip_text_entry(&zip_bytes, entry_name)?;
            Ok(strip_bom(&txt).to_string())
        }
        Err(err) if is_http_404(&err) => {
            fetch_text(&fresh_url(fallback_url), user_agent, timeout_secs)
        }
        Err(err) => Err(err),
    }
}

pub fn fetch_manifest_json(user_agent: &str, timeout_secs: u64) -> Result<String> {
    fetch_json_from_metadata_zip(
        METADATA_ZIP_URL,
        "manifest.json",
        MANIFEST_URL,
        user_agent,
        timeout_secs,
    )
}

pub fn extract_tag_from_release_location(location: &str) -> Option<String> {
    let trimmed = location.trim();
    let idx = trimmed.find("/releases/tag/")?;
    let rest = &trimmed[idx + "/releases/tag/".len()..];
    let tag = rest
        .split(['?', '#', '/'])
        .next()
        .unwrap_or("")
        .trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

/// Lightweight zero-body HEAD request to `/releases/latest` returning the resolved release tag.
pub fn fetch_latest_release_tag_via_redirect(user_agent: &str, timeout_secs: u64) -> Result<String> {
    if !is_safe_https_url(LATEST_RELEASE_URL) {
        bail!("拒絕不安全的非 HTTPS 網址：{LATEST_RELEASE_URL}");
    }
    let client = Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("建立 HTTPS 重導向用戶端失敗")?;
    let resp = client
        .head(LATEST_RELEASE_URL)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .context("查詢最新 Release 標籤失敗")?;
    let loc = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    extract_tag_from_release_location(loc)
        .ok_or_else(|| anyhow::anyhow!("無法從重導向標頭解析最新 Release 標籤 (HTTP {})", resp.status().as_u16()))
}

pub fn fetch_diff_summary_json(tag: &str, user_agent: &str, timeout_secs: u64) -> Result<String> {
    let zip_url = metadata_zip_url_for_tag(tag);
    let fallback_url = diff_summary_url(tag);
    fetch_json_from_metadata_zip(&zip_url, "diff-summary.json", &fallback_url, user_agent, timeout_secs)
}

pub fn head_check(url: &str, user_agent: &str) -> (bool, String) {
    if !is_safe_https_url(url) {
        return (false, "非 HTTPS 網址".to_string());
    }
    let client = match build_client(user_agent, 15) {
        Ok(c) => c,
        Err(e) => return (false, e.to_string()),
    };
    match client.head(url).send() {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let len = resp.content_length().unwrap_or(0);
            let info = if len > 0 {
                format!("HTTP {code} ({})", format_bytes(len))
            } else {
                format!("HTTP {code}")
            };
            (resp.status().is_success() || resp.status().is_redirection(), info)
        }
        Err(e) => (false, e.to_string()),
    }
}

pub fn download_file<F>(
    url: &str,
    dest_path: &Path,
    expected_size: u64,
    user_agent: &str,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(u64, u64, f64),
{
    if !is_safe_https_url(url) {
        bail!("拒絕不安全的非 HTTPS 下載網址：{url}");
    }
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let part_path = dest_path.with_extension(format!(
        "{}.part",
        dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("tmp")
    ));

    let client = build_download_client(user_agent)?;
    let mut last_err: Option<anyhow::Error> = None;

    for attempt in 1..=3 {
        if part_path.exists() {
            clear_readonly_if_exists(&part_path);
            let _ = std::fs::remove_file(&part_path);
        }

        let res = (|| -> Result<()> {
            let mut resp = client.get(url).send()?.error_for_status()?;
            let server_len = resp.content_length().unwrap_or(0);
            let total = if server_len > 0 { server_len } else { expected_size };

            let mut out = File::create(&part_path)?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut downloaded: u64 = 0;
            let start = Instant::now();
            let mut last_report = Instant::now() - Duration::from_secs(1);

            loop {
                let n = resp.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                downloaded += n as u64;

                let now = Instant::now();
                if now.duration_since(last_report) >= Duration::from_millis(120)
                    || (total > 0 && downloaded == total)
                {
                    let sec = start.elapsed().as_secs_f64().max(0.05);
                    let mbps = (downloaded as f64 / (1024.0 * 1024.0)) / sec;
                    on_progress(downloaded, total, mbps);
                    last_report = now;
                }
            }
            out.flush()?;
            drop(out);

            if server_len > 0 && downloaded != server_len {
                bail!("下載串流不完整（預期 {server_len} bytes，實際 {downloaded} bytes）。");
            }

            if dest_path.exists() {
                clear_readonly_if_exists(dest_path);
                std::fs::remove_file(dest_path)?;
            }
            std::fs::rename(&part_path, dest_path)?;
            Ok(())
        })();

        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(&part_path);
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(1500 * attempt as u64));
                }
            }
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("下載檔案失敗：{url}")))
}
