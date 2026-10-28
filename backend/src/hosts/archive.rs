//! Internet Archive items: legal, often lossless, with exact formats in the
//! metadata. An item can hold the same recordings in several formats, so a
//! link names the set it wants: "flac" (lossless) or "mp3".

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::http::Http;
use crate::util::{matches_all, normalize};

/// Formats grouped by set, best first.
const LOSSLESS: &[&str] = &["24bit Flac", "Flac", "Apple Lossless Audio", "WAVE"];
const LOSSY: &[&str] =
    &["320Kbps MP3", "256Kbps MP3", "VBR MP3", "192Kbps MP3", "160Kbps MP3", "128Kbps MP3", "64Kbps MP3"];

#[derive(Clone, Debug)]
pub struct ItemFile {
    pub name: String,
    pub size: u64,
}

pub struct Item {
    pub title: String,
    /// Sets available: "flac" and/or "mp3".
    pub sets: Vec<&'static str>,
    files: Vec<(String, u64, String)>,
}

impl Item {
    /// Files of one set, using that set's best format present.
    pub fn files(&self, set: &str) -> Vec<ItemFile> {
        let order = if set == "flac" { LOSSLESS } else { LOSSY };
        let Some(format) = order.iter().find(|f| self.files.iter().any(|(_, _, ff)| ff == *f)) else { return vec![] };
        self.files
            .iter()
            .filter(|(_, _, ff)| ff == format)
            .map(|(n, s, _)| ItemFile { name: n.clone(), size: *s })
            .collect()
    }
}

pub fn download_url(client: &Http, id: &str, file: &str) -> String {
    let path: Vec<String> = file.split('/').map(|p| urlencoding::encode(p).into_owned()).collect();
    format!("{}/download/{id}/{}", client.ep.archive, path.join("/"))
}

pub async fn item(client: &Http, id: &str) -> Result<Item> {
    let v: Value =
        client.get(format!("{}/metadata/{id}", client.ep.archive)).send().await?.error_for_status()?.json().await?;
    let meta = v.get("metadata").context("el ítem del Internet Archive no existe")?;
    let flag = |k: &str| meta[k].as_str() == Some("true") || meta[k].as_bool() == Some(true);
    if flag("access-restricted-item") || v["is_dark"].as_bool() == Some(true) {
        bail!("el Internet Archive solo lo presta, no permite descargarlo");
    }
    let num = |x: &Value| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
    let files: Vec<(String, u64, String)> = v["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["name"].as_str()?.to_string(), num(&f["size"]), f["format"].as_str()?.to_string())))
        .collect();
    let has = |set: &[&str]| files.iter().any(|(_, _, f)| set.contains(&f.as_str()));
    let mut sets = vec![];
    if has(LOSSLESS) {
        sets.push("flac");
    }
    if has(LOSSY) {
        sets.push("mp3");
    }
    if sets.is_empty() {
        bail!("el ítem no tiene audio descargable");
    }
    let title = meta["title"].as_str().map(str::to_string).or_else(|| meta["title"][0].as_str().map(str::to_string));
    Ok(Item { title: title.unwrap_or_else(|| id.to_string()), sets, files })
}

/// Items whose creator names the artist (every word), newest uploads aside.
pub async fn search(client: &Http, artist: &str, rows: u32) -> Result<Vec<String>> {
    let words: Vec<String> =
        artist.split_whitespace().map(|w| w.replace(['"', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    let q = format!("creator:({}) AND mediatype:(audio)", words.join(" AND "));
    let rows = rows.to_string();
    let v: Value = client
        .get(format!("{}/advancedsearch.php", client.ep.archive))
        .query(&[
            ("q", q.as_str()),
            ("fl[]", "identifier"),
            ("fl[]", "creator"),
            ("rows", rows.as_str()),
            ("output", "json"),
        ])
        .query(&[("sort[]", "downloads desc")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let toks = crate::util::tokens(artist);
    Ok(v["response"]["docs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| {
            let creator = match &d["creator"] {
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
                other => other.as_str().unwrap_or("").to_string(),
            };
            matches_all(&normalize(&creator), &toks)
        })
        .filter_map(|d| d["identifier"].as_str().map(str::to_string))
        .collect())
}
