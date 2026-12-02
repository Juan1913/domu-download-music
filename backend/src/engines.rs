//! Web search for pages that may contain download links.
//!
//! Brave's HTML results work without any key but rate-limit bursts, so it runs
//! a few spaced queries and backs off on HTTP 429. For reliable results set
//! `BRAVE_API_KEY` (Brave Search API) and/or `SEARXNG_URL` (a SearXNG instance
//! with the JSON format enabled).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use futures::StreamExt;
use regex::Regex;
use serde_json::Value;

static BRAVE_RESULT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<a href="(https?://[^"]+)"[^>]*class="[^"]*\bl1\b"#).unwrap());

const CACHE_TTL: Duration = Duration::from_secs(12 * 3600);
const RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(10 * 60);

/// Domains that never host download links worth crawling.
const SKIP_DOMAINS: &[&str] = &[
    "wikipedia.org",
    "wikimedia.org",
    "spotify.com",
    "youtube.com",
    "youtu.be",
    "apple.com",
    "amazon.",
    "discogs.com",
    "facebook.com",
    "instagram.com",
    "twitter.com",
    "x.com",
    "tiktok.com",
    "deezer.com",
    "last.fm",
    "genius.com",
    "soundcloud.com",
    "allmusic.com",
    "setlist.fm",
    "songkick.com",
    "bandcamp.com",
    "rateyourmusic.com",
    "musicbrainz.org",
    "ebay.",
    "pinterest.",
    "linkedin.com",
    "tidal.com",
    "shazam.com",
    "brave.com",
    "bing.com",
    "duckduckgo.com",
    "microsoft.com",
    "google.",
    "letras.",
    "lyrics",
    "musixmatch.com",
];

pub fn is_crawlable(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or("").to_lowercase();
    !SKIP_DOMAINS.iter().any(|d| host.contains(d))
}

pub struct Engines {
    client: reqwest::Client,
    brave_key: Option<String>,
    searx_url: Option<String>,
    brave_blocked_until: Mutex<Option<Instant>>,
    cache: Mutex<HashMap<String, (Instant, Vec<String>)>>,
}

pub struct WebResults {
    pub urls: Vec<String>,
    pub warnings: Vec<String>,
}

impl Engines {
    pub fn from_env(client: reqwest::Client) -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Self {
            client,
            brave_key: env("BRAVE_API_KEY"),
            searx_url: env("SEARXNG_URL").map(|u| u.trim_end_matches('/').to_string()),
            brave_blocked_until: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn describe(&self) -> String {
        let mut e = vec![if self.brave_key.is_some() { "Brave API" } else { "Brave (HTML)" }];
        if self.searx_url.is_some() {
            e.push("SearXNG");
        }
        e.join(" + ")
    }

    pub async fn search(&self, artist: &str) -> WebResults {
        let a = artist.trim();
        let mut urls: Vec<String> = vec![];
        let mut warnings = vec![];
        let push = |found: Vec<String>, urls: &mut Vec<String>| {
            for u in found {
                if is_crawlable(&u) && !urls.contains(&u) {
                    urls.push(u);
                }
            }
        };

        let mut keyed_ok = false;
        if let Some(key) = &self.brave_key {
            for q in full_queries(a) {
                match self.cached(&format!("brave-api:{q}"), brave_api(&self.client, key, &q)).await {
                    Ok(found) => {
                        keyed_ok = true;
                        push(found, &mut urls);
                    }
                    Err(e) => warnings.push(format!("Brave API: {e}")),
                }
            }
        }
        if let Some(base) = &self.searx_url {
            // A local instance handles concurrent queries fine.
            let queries = full_queries(a);
            let runs = queries.iter().map(|q| self.cached_owned(format!("searx:{q}"), searx(&self.client, base, q, 1)));
            for (q, r) in queries.iter().zip(futures::future::join_all(runs).await) {
                match r {
                    Ok(found) => {
                        keyed_ok = true;
                        push(found, &mut urls);
                    }
                    Err(e) => warnings.push(format!("SearXNG ({q}): {e}")),
                }
            }
        }
        // Keyless Brave scraping is only the fallback: it rate-limits quickly.
        if !keyed_ok {
            self.brave_html(a, &mut urls, &mut warnings, push).await;
        }
        WebResults { urls, warnings }
    }

    async fn brave_html(
        &self,
        artist: &str,
        urls: &mut Vec<String>,
        warnings: &mut Vec<String>,
        push: impl Fn(Vec<String>, &mut Vec<String>),
    ) {
        if !self.brave_html_available() {
            warnings.push(rate_limit_warning());
            return;
        }
        for (i, q) in light_queries(artist).into_iter().enumerate() {
            let key = format!("brave:{q}");
            if i > 0 && !self.is_cached(&key) {
                // Brave rate-limits bursts; spacing requests keeps it answering.
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
            match self.cached(&key, brave_html(&self.client, &q)).await {
                Ok(found) => push(found, urls),
                Err(e) if e.to_string().contains("429") => {
                    *self.brave_blocked_until.lock().unwrap() = Some(Instant::now() + RATE_LIMIT_COOLDOWN);
                    warnings.push(rate_limit_warning());
                    break;
                }
                Err(e) => warnings.push(format!("Brave: {e}")),
            }
        }
    }

    async fn cached_owned(&self, key: String, fetch: impl Future<Output = Result<Vec<String>>>) -> Result<Vec<String>> {
        self.cached(&key, fetch).await
    }

    async fn searx_page(&self, base: &str, q: String, page: u32) -> Result<Vec<String>> {
        self.cached(&format!("searx:{page}:{q}"), searx(&self.client, base, &q, page)).await
    }

    pub fn searx_url(&self) -> Option<&str> {
        self.searx_url.as_deref()
    }

    /// Extra queries for deep searches, each with its result page. Only the
    /// engines without tight rate limits (SearXNG, Brave API) take part.
    pub async fn search_extra(&self, queries: &[(String, u32)]) -> WebResults {
        let mut urls: Vec<String> = vec![];
        let mut warnings = vec![];
        let mut failures = 0;
        if let Some(base) = &self.searx_url {
            let runs = queries.iter().cloned().map(|(q, page)| self.searx_page(base, q, page));
            let mut stream = futures::stream::iter(runs).buffer_unordered(4);
            while let Some(r) = stream.next().await {
                match r {
                    Ok(found) => {
                        for u in found {
                            if is_crawlable(&u) && !urls.contains(&u) {
                                urls.push(u);
                            }
                        }
                    }
                    Err(_) => failures += 1,
                }
            }
            if failures > 0 {
                warnings.push(format!("SearXNG: {failures} de {} consultas profundas fallaron", queries.len()));
            }
        } else if let Some(key) = &self.brave_key {
            for (q, page) in queries.iter().filter(|(_, p)| *p == 1) {
                let _ = page;
                if let Ok(found) = self.cached(&format!("brave-api:{q}"), brave_api(&self.client, key, q)).await {
                    urls.extend(found.into_iter().filter(|u| is_crawlable(u)));
                }
            }
        } else {
            warnings.push(
                "La búsqueda profunda por álbum necesita SearXNG (SEARXNG_URL) o BRAVE_API_KEY; se omitió.".into(),
            );
        }
        WebResults { urls, warnings }
    }

    fn brave_html_available(&self) -> bool {
        self.brave_blocked_until.lock().unwrap().is_none_or(|t| Instant::now() >= t)
    }

    fn is_cached(&self, key: &str) -> bool {
        self.cache.lock().unwrap().get(key).is_some_and(|(at, _)| at.elapsed() < CACHE_TTL)
    }

    async fn cached(&self, key: &str, fetch: impl Future<Output = Result<Vec<String>>>) -> Result<Vec<String>> {
        if let Some((at, urls)) = self.cache.lock().unwrap().get(key)
            && at.elapsed() < CACHE_TTL
        {
            return Ok(urls.clone());
        }
        let urls = fetch.await?;
        self.cache.lock().unwrap().insert(key.to_string(), (Instant::now(), urls.clone()));
        Ok(urls)
    }
}

fn rate_limit_warning() -> String {
    "Brave limitó las búsquedas web por unos minutos; solo se usan los blogs ya descubiertos. \
     Configura BRAVE_API_KEY o SEARXNG_URL para evitarlo."
        .into()
}

/// Few, broad queries for keyless engines that rate-limit.
fn light_queries(a: &str) -> Vec<String> {
    vec![
        format!("\"{a}\" mega OR mediafire"),
        format!("\"{a}\" discografia descargar"),
        format!("\"{a}\" flac"),
        format!("site:blogspot.com \"{a}\" descargar"),
    ]
}

pub fn full_queries(a: &str) -> Vec<String> {
    vec![
        format!("\"{a}\" mega.nz"),
        format!("\"{a}\" mediafire"),
        format!("\"{a}\" flac download"),
        format!("\"{a}\" discografia descargar"),
        format!("\"{a}\" blogspot mega"),
        format!("\"{a}\" pixeldrain"),
        format!("site:blogspot.com \"{a}\" descargar"),
        format!("site:blogspot.com \"{a}\" download"),
        format!("\"{a}\" discografia completa blog"),
    ]
}

async fn brave_html(client: &reqwest::Client, q: &str) -> Result<Vec<String>> {
    let resp = client.get("https://search.brave.com/search").query(&[("q", q), ("source", "web")]).send().await?;
    if !resp.status().is_success() {
        bail!("HTTP {}", resp.status().as_u16());
    }
    let html = resp.text().await?;
    Ok(BRAVE_RESULT.captures_iter(&html).map(|c| html_escape::decode_html_entities(&c[1]).into_owned()).collect())
}

async fn brave_api(client: &reqwest::Client, key: &str, q: &str) -> Result<Vec<String>> {
    let resp = client
        .get("https://api.search.brave.com/res/v1/web/search")
        .query(&[("q", q), ("count", "20")])
        .header("X-Subscription-Token", key)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("HTTP {}", resp.status().as_u16());
    }
    let v: Value = resp.json().await?;
    Ok(urls_from(&v["web"]["results"]))
}

async fn searx(client: &reqwest::Client, base: &str, q: &str, page: u32) -> Result<Vec<String>> {
    let page = page.to_string();
    let resp = client
        .get(format!("{base}/search"))
        .query(&[("q", q), ("format", "json"), ("pageno", page.as_str())])
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("HTTP {}", resp.status().as_u16());
    }
    let v: Value = resp.json().await?;
    Ok(urls_from(&v["results"]))
}

fn urls_from(results: &Value) -> Vec<String> {
    results
        .as_array()
        .map(|a| a.iter().filter_map(|r| r["url"].as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}
