use anyhow::{Result, bail};
use serde_json::Value;

const API: &str = "https://pixeldrain.com/api";

#[derive(Clone, Debug)]
pub struct ListFile {
    pub id: String,
    pub name: String,
    pub size: u64,
}

async fn get(client: &reqwest::Client, url: String) -> Result<Value> {
    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        bail!("Pixeldrain respondió {}", resp.status());
    }
    Ok(resp.json().await?)
}

pub fn download_url(id: &str) -> String {
    format!("{API}/file/{id}?download")
}

pub async fn check_file(client: &reqwest::Client, id: &str) -> Result<(String, u64)> {
    let v = get(client, format!("{API}/file/{id}/info")).await?;
    if let Some(a) = v["availability"].as_str().filter(|a| !a.is_empty()) {
        bail!("no disponible: {a}");
    }
    Ok((v["name"].as_str().unwrap_or(id).to_string(), v["size"].as_u64().unwrap_or(0)))
}

pub async fn list(client: &reqwest::Client, id: &str) -> Result<(String, Vec<ListFile>)> {
    let v = get(client, format!("{API}/list/{id}")).await?;
    let files = v["files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    Some(ListFile {
                        id: f["id"].as_str()?.to_string(),
                        name: f["name"].as_str().unwrap_or("archivo").to_string(),
                        size: f["size"].as_u64().unwrap_or(0),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok((v["title"].as_str().unwrap_or(id).to_string(), files))
}
