//! MediaFire links. The public API reports metadata, but files removed for
//! copyright still show up there, so every file is confirmed against its
//! download page (which redirects to `error.php` when the file is blocked).

use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use serde_json::Value;

const API: &str = "https://www.mediafire.com/api/1.5";
const MAX_FOLDER_FILES: usize = 500;

static DIRECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="(https?://download\d*\.mediafire\.com/[^"]+)""#).unwrap());
static SCRAMBLED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"data-scrambled-url="([^"]+)""#).unwrap());

#[derive(Clone, Debug)]
pub struct FolderFile {
    pub quickkey: String,
    pub path: String,
    pub size: u64,
}

async fn api(client: &reqwest::Client, path: &str, params: &[(&str, &str)]) -> Result<Value> {
    let mut v: Value = client
        .get(format!("{API}/{path}"))
        .query(params)
        .query(&[("response_format", "json")])
        .send()
        .await?
        .json()
        .await?;
    let resp = v.get_mut("response").map(Value::take).context("respuesta de MediaFire inválida")?;
    if resp["result"].as_str() != Some("Success") {
        bail!("{}", resp["message"].as_str().unwrap_or("enlace no válido en MediaFire"));
    }
    Ok(resp)
}

fn num(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

/// Loads the download page and extracts the direct link, failing if the file is blocked.
pub async fn direct_link(client: &reqwest::Client, quickkey: &str) -> Result<String> {
    let resp = client.get(format!("https://www.mediafire.com/file/{quickkey}/file")).send().await?;
    if resp.url().path().contains("error.php") {
        bail!("MediaFire bloqueó o eliminó el archivo");
    }
    let html = resp.text().await?;
    if let Some(c) = DIRECT.captures(&html) {
        return Ok(html_escape::decode_html_entities(&c[1]).into_owned());
    }
    if let Some(c) = SCRAMBLED.captures(&html) {
        let url = String::from_utf8(STANDARD.decode(&c[1])?)?;
        if url.starts_with("http") {
            return Ok(url);
        }
    }
    bail!("MediaFire no muestra botón de descarga")
}

/// Verifies a file and returns its name, size and current direct link.
pub async fn check_file(client: &reqwest::Client, quickkey: &str) -> Result<(String, u64, String)> {
    let r = api(client, "file/get_info.php", &[("quick_key", quickkey)]).await?;
    let fi = &r["file_info"];
    if fi["password_protected"].as_str() == Some("yes") {
        bail!("archivo protegido con contraseña");
    }
    let url = direct_link(client, quickkey).await?;
    Ok((fi["filename"].as_str().unwrap_or(quickkey).to_string(), num(&fi["size"]), url))
}

async fn folder_contents(client: &reqwest::Client, key: &str, content: &str) -> Result<Vec<Value>> {
    let mut out = vec![];
    for chunk in 1..=20 {
        let chunk_s = chunk.to_string();
        let r = api(
            client,
            "folder/get_content.php",
            &[("folder_key", key), ("content_type", content), ("chunk", &chunk_s), ("chunk_size", "100")],
        )
        .await?;
        let fc = &r["folder_content"];
        if let Some(items) = fc[content].as_array() {
            out.extend(items.iter().cloned());
        }
        if fc["more_chunks"].as_str() != Some("yes") {
            break;
        }
    }
    Ok(out)
}

/// Lists a folder recursively (bounded depth and size).
pub async fn list_folder(client: &reqwest::Client, key: &str) -> Result<(String, Vec<FolderFile>)> {
    let info = api(client, "folder/get_info.php", &[("folder_key", key)]).await?;
    let name = info["folder_info"]["name"].as_str().unwrap_or(key).to_string();

    let mut files = vec![];
    let mut pending = vec![(key.to_string(), String::new(), 0u8)];
    while let Some((fk, prefix, depth)) = pending.pop() {
        for f in folder_contents(client, &fk, "files").await? {
            let (Some(qk), Some(fname)) = (f["quickkey"].as_str(), f["filename"].as_str()) else { continue };
            files.push(FolderFile {
                quickkey: qk.to_string(),
                path: format!("{prefix}{fname}"),
                size: num(&f["size"]),
            });
        }
        if depth < 3 {
            for sub in folder_contents(client, &fk, "folders").await? {
                if let (Some(k), Some(n)) = (sub["folderkey"].as_str(), sub["name"].as_str()) {
                    pending.push((k.to_string(), format!("{prefix}{n}/"), depth + 1));
                }
            }
        }
        if files.len() >= MAX_FOLDER_FILES {
            break;
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((name, files))
}
