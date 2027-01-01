pub mod classify;
pub mod hash;
pub mod net;
pub mod patch_chain;
pub mod path_safety;
pub mod protection;
pub mod publish;
pub mod schema;
pub mod self_update;
pub mod sync_client;
pub mod sync_server;
pub mod zip_util;

#[cfg(test)]
mod tests;

pub const REPO_SLUG: &str = "QWQOUOT485/lets-go-cobblemon-tech";
pub const LATEST_RELEASE_URL: &str =
    "https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest";
pub const MANIFEST_URL: &str =
    "https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/manifest.json";
pub const METADATA_ZIP_URL: &str =
    "https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/metadata.zip";

pub fn diff_summary_url(tag: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/{}/diff-summary.json",
        REPO_SLUG, tag
    )
}

pub fn metadata_zip_url_for_tag(tag: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/{}/metadata.zip",
        REPO_SLUG, tag
    )
}

pub fn release_download_base_url_for_repo(repo: &str, tag: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/{}",
        repo.trim().trim_matches('/'),
        tag
    )
}

pub fn release_download_base_url(tag: &str) -> String {
    release_download_base_url_for_repo(REPO_SLUG, tag)
}
