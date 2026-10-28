//! Artist discography from MusicBrainz, used to search every album by name
//! and to show which ones were (not) found.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::util::normalize;

const API: &str = "https://musicbrainz.org/ws/2";
const CACHE_TTL: Duration = Duration::from_secs(24 * 3600);
/// MusicBrainz asks clients for at most one request per second.
const MIN_INTERVAL: Duration = Duration::from_millis(1100);

#[derive(Clone, Debug, Serialize)]
pub struct Album {
    /// MusicBrainz release-group id (cover art lives under it).
    pub id: String,
    pub title: String,
    pub year: Option<u16>,
    /// "Album", "EP", "Live", "Compilation".
    pub kind: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Discography {
    pub artist: String,
    pub disambiguation: String,
    pub albums: Vec<Album>,
}

pub struct MusicBrainz {
    client: reqwest::Client,
    last_call: tokio::sync::Mutex<Option<Instant>>,
    cache: Mutex<HashMap<String, (Instant, Option<Discography>)>>,
}

impl MusicBrainz {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client, last_call: tokio::sync::Mutex::new(None), cache: Mutex::new(HashMap::new()) }
    }

    /// Rate-limited GET that retries while MusicBrainz answers "busy"
    /// (it sends 503 or a JSON error under load).
    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let mut last = self.last_call.lock().await;
        let mut error = anyhow::anyhow!("MusicBrainz no respondió");
        for attempt in 0..4u32 {
            let gap = MIN_INTERVAL + Duration::from_secs(2 * attempt as u64);
            if let Some(t) = *last {
                tokio::time::sleep(gap.saturating_sub(t.elapsed())).await;
            }
            let resp = self
                .client
                .get(format!("{API}/{path}"))
                .query(query)
                .query(&[("fmt", "json")])
                .header(reqwest::header::USER_AGENT, "Domu/0.1 (local music finder)")
                .send()
                .await;
            *last = Some(Instant::now());
            match resp {
                Ok(r) if r.status().is_success() => {
                    let v: Value = r.json().await?;
                    match v.get("error").and_then(Value::as_str) {
                        Some(e) => error = anyhow::anyhow!("MusicBrainz: {e}"),
                        None => return Ok(v),
                    }
                }
                Ok(r) => error = anyhow::anyhow!("MusicBrainz respondió {}", r.status()),
                Err(e) => error = e.into(),
            }
        }
        Err(error)
    }

    pub async fn discography(&self, artist: &str) -> Option<Discography> {
        let key = normalize(artist.trim());
        if let Some((at, d)) = self.cache.lock().unwrap().get(&key)
            && at.elapsed() < CACHE_TTL
        {
            return d.clone();
        }
        let d = match self.fetch(artist).await {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::warn!("MusicBrainz '{artist}': {e:#}");
                None
            }
        };
        self.cache.lock().unwrap().insert(key, (Instant::now(), d.clone()));
        d
    }

    async fn fetch(&self, artist: &str) -> Result<Discography> {
        let q = format!("artist:\"{}\"", artist.replace('"', ""));
        let v = self.get("artist", &[("query", &q), ("limit", "5")]).await?;
        let wanted = normalize(artist.trim());
        let artists = v["artists"].as_array().context("respuesta sin artistas")?;
        // Prefer an exact name match; MusicBrainz already orders by score.
        let a = artists
            .iter()
            .find(|a| a["name"].as_str().is_some_and(|n| normalize(n) == wanted))
            .or(artists.first())
            .context("artista no encontrado")?;
        let id = a["id"].as_str().context("artista sin id")?;

        let v = self.get("release-group", &[("artist", id), ("limit", "100")]).await?;
        let mut albums: Vec<Album> = v["release-groups"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| {
                let primary = g["primary-type"].as_str().unwrap_or("");
                let secondary: Vec<&str> =
                    g["secondary-types"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                // Demos, interviews, DJ mixes… aren't what people look for.
                if secondary.iter().any(|s| matches!(*s, "Demo" | "Interview" | "DJ-mix" | "Mixtape/Street")) {
                    return None;
                }
                let kind = if secondary.contains(&"Live") {
                    "Live"
                } else if secondary.contains(&"Compilation") {
                    "Compilation"
                } else {
                    match primary {
                        "Album" => "Album",
                        "EP" => "EP",
                        _ => return None,
                    }
                };
                Some(Album {
                    id: g["id"].as_str().unwrap_or_default().to_string(),
                    title: g["title"].as_str()?.to_string(),
                    year: g["first-release-date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
                    kind: kind.to_string(),
                })
            })
            .collect();
        albums.sort_by_key(|a| (a.year.unwrap_or(9999), a.title.clone()));
        Ok(Discography {
            artist: a["name"].as_str().unwrap_or(artist).to_string(),
            disambiguation: a["disambiguation"].as_str().unwrap_or("").to_string(),
            albums,
        })
    }
}

/// The discography album a result belongs to, if its texts name one.
/// Longer titles win so "Perkele Forever" beats "Forever". A self-titled
/// album would match every result, so it only counts as a fallback when the
/// name appears twice ("Ramones - Ramones") or next to its release year.
pub fn match_album<'a>(albums: &'a [Album], artist: &str, texts: &[&str]) -> Option<&'a Album> {
    let simplify = |s: &str| {
        normalize(s).replace(|c: char| !c.is_alphanumeric(), " ").split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let artist_n = simplify(artist);
    let haystack = format!(" {} ", simplify(&texts.join(" ")));
    let named = albums
        .iter()
        .filter_map(|a| {
            let t = simplify(&a.title);
            (t.len() >= 3 && t != artist_n && haystack.contains(&format!(" {t} "))).then_some((t.len(), a))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, a)| a);
    named.or_else(|| {
        albums.iter().find(|a| {
            simplify(&a.title) == artist_n
                && (haystack.contains(&format!(" {artist_n} {artist_n} "))
                    || a.year.is_some_and(|y| haystack.contains(&format!(" {y} "))))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(title: &str) -> Album {
        Album { id: String::new(), title: title.into(), year: None, kind: "Album".into() }
    }

    #[test]
    fn self_titled_needs_repetition_or_year() {
        let mut ramones = album("Ramones");
        ramones.year = Some(1976);
        let albums = vec![ramones, album("Leave Home")];
        let m = |t: &str| match_album(&albums, "Ramones", &[t]).map(|a| a.title.as_str());
        assert_eq!(m("Ramones - Ramones [FLAC]"), Some("Ramones"));
        assert_eq!(m("Ramones (1976) 320kbps"), Some("Ramones"));
        assert_eq!(m("Ramones - Leave Home (1977)"), Some("Leave Home"));
        assert_eq!(m("Ramones - Discografía"), None);
    }

    #[test]
    fn matches_longest_title_and_skips_self_titled() {
        let albums = vec![album("Forever"), album("Perkele Forever"), album("Längtan"), album("Perkele")];
        let m = |t: &str| match_album(&albums, "Perkele", &[t]).map(|a| a.title.as_str());
        assert_eq!(m("Perkele - Perkele Forever (2010) [FLAC]"), Some("Perkele Forever"));
        assert_eq!(m("PERKELE_-_Langtan-2008"), Some("Längtan"));
        assert_eq!(m("Perkele - Discografia"), None);
        assert_eq!(m("Perkele - Foreverland"), None);
    }
}
