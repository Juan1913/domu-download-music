//! Public Google Drive files and folders.
//!
//! A file is verified by asking the download endpoint for its first byte:
//! that only succeeds when the file is public and under its download quota
//! (otherwise Drive answers with an HTML page). Folders are read from the
//! embeddable folder view, which lists entries with their resource keys.

use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;

use crate::http::Http;

const MAX_FILES: usize = 500;

static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)id="entry-([A-Za-z0-9_-]+)".*?href="([^"]+)".*?class="flip-entry-title">([^<]*)<"#).unwrap()
});
static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<title>(.*?)</title>").unwrap());
static RESOURCE_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"resourcekey=([A-Za-z0-9_-]+)").unwrap());
static FILENAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"filename\*=UTF-8''([^;]+)|filename="([^"]+)""#).unwrap());

#[derive(Clone, Debug)]
pub struct FolderFile {
    pub id: String,
    pub resource_key: Option<String>,
    pub path: String,
}

pub fn download_url(client: &Http, id: &str, resource_key: Option<&str>) -> String {
    let mut url = format!("{}/download?id={id}&export=download&confirm=t", client.ep.gdrive_download);
    if let Some(rk) = resource_key {
        url.push_str("&resourcekey=");
        url.push_str(rk);
    }
    url
}

/// Name, size and direct URL of a public file.
pub async fn check_file(client: &Http, id: &str, resource_key: Option<&str>) -> Result<(String, u64, String)> {
    let url = download_url(client, id, resource_key);
    let resp = client.get(&url).header(reqwest::header::RANGE, "bytes=0-0").send().await?;
    let headers = resp.headers();
    let is_html = headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with("text/html"));
    // Real downloads always come as an attachment; error and sign-in pages don't.
    let attachment = headers
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|cd| cd.contains("attachment"));
    if !resp.status().is_success() || is_html || !attachment {
        bail!("Google Drive no deja descargarlo (privado, borrado o sin cuota)");
    }
    let name = headers
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(|cd| FILENAME.captures(cd))
        .and_then(|c| match (c.get(1), c.get(2)) {
            (Some(enc), _) => urlencoding::decode(enc.as_str()).ok().map(|s| s.into_owned()),
            (_, Some(plain)) => Some(plain.as_str().to_string()),
            _ => None,
        })
        .unwrap_or_else(|| id.to_string());
    let size = headers
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| r.rsplit('/').next()?.parse().ok())
        .unwrap_or(0);
    Ok((name, size, url))
}

/// Lists a public folder and its subfolders (bounded depth and size).
pub async fn list_folder(client: &Http, id: &str, resource_key: Option<&str>) -> Result<(String, Vec<FolderFile>)> {
    let mut name = String::new();
    let mut files = vec![];
    let mut pending = vec![(id.to_string(), resource_key.map(str::to_string), String::new(), 0u8)];
    while let Some((folder, rk, prefix, depth)) = pending.pop() {
        let mut url = format!("{}/embeddedfolderview?id={folder}", client.ep.gdrive_web);
        if let Some(k) = &rk {
            url.push_str("&resourcekey=");
            url.push_str(k);
        }
        let resp = client.get(&url).send().await?;
        if !resp.status().is_success() {
            bail!("la carpeta de Google Drive no es pública");
        }
        let html = resp.text().await?;
        if name.is_empty() {
            name = TITLE
                .captures(&html)
                .map(|c| html_escape::decode_html_entities(c[1].trim()).into_owned())
                .unwrap_or_else(|| id.to_string());
        }
        for c in ENTRY.captures_iter(&html) {
            let href = html_escape::decode_html_entities(&c[2]).into_owned();
            let title = html_escape::decode_html_entities(c[3].trim()).into_owned();
            let key = RESOURCE_KEY.captures(&href).map(|k| k[1].to_string());
            if href.contains("/folders/") {
                if depth < 3 {
                    pending.push((c[1].to_string(), key, format!("{prefix}{title}/"), depth + 1));
                }
            } else {
                files.push(FolderFile { id: c[1].to_string(), resource_key: key, path: format!("{prefix}{title}") });
            }
        }
        if files.len() >= MAX_FILES {
            break;
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((name, files))
}
