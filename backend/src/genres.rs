//! Genre explorer backed by Discogs, whose style taxonomy tells apart scenes
//! that keyword search mixes up: Jamaican ska is genre Reggae + style Ska,
//! while ska punk is genre Rock + style Ska. A genre is a Discogs query
//! (genre, style, country, years) plus client-side rules (required and
//! excluded styles), and optionally a screen that hides RAC/white-power
//! artists, using MusicBrainz community tags and a user blocklist.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::util::normalize;

const DISCOGS: &str = "https://api.discogs.com/database/search";
const MUSICBRAINZ: &str = "https://musicbrainz.org/ws/2/artist";
const PAGES: u32 = 3;
const CACHE_TTL: Duration = Duration::from_secs(24 * 3600);
const RAC_LIST_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// MusicBrainz tags that mark an artist as RAC, Nazi or white-power.
const RAC_QUERY: &str = r#"tag:rac OR tag:"rock against communism" OR tag:nsbm OR tag:"white power" OR tag:nazi OR tag:"nazi rock" OR tag:rechtsrock OR tag:"national socialist black metal""#;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenreDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Discogs genre, e.g. "Reggae" or "Rock".
    #[serde(default)]
    pub genre: Option<String>,
    /// Discogs style used in the query, e.g. "Ska".
    #[serde(default)]
    pub style: Option<String>,
    /// Extra styles every album must also carry.
    #[serde(default)]
    pub require_styles: Vec<String>,
    #[serde(default)]
    pub exclude_styles: Vec<String>,
    #[serde(default)]
    pub exclude_genres: Vec<String>,
    /// Discogs country name, e.g. "Jamaica" or "UK".
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub years: Option<(u16, u16)>,
    /// Hide artists tagged RAC/Nazi on MusicBrainz or in the user blocklist.
    #[serde(default)]
    pub screen_rac: bool,
    #[serde(default)]
    pub builtin: bool,
}

fn builtin(
    id: &str,
    name: &str,
    description: &str,
    genre: Option<&str>,
    style: &str,
    country: Option<&str>,
    years: Option<(u16, u16)>,
) -> GenreDef {
    GenreDef {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        genre: genre.map(Into::into),
        style: Some(style.into()),
        require_styles: vec![],
        exclude_styles: vec![],
        exclude_genres: vec![],
        country: country.map(Into::into),
        years,
        screen_rac: false,
        builtin: true,
    }
}

/// Curated definitions, checked against real Discogs results.
pub fn builtins() -> Vec<GenreDef> {
    let mut ska = builtin(
        "ska-jamaicano",
        "Ska jamaicano",
        "El ska original de Jamaica, 1959-1968: Skatalites, Prince Buster, Maytals. Excluye ska punk y tercera ola.",
        Some("Reggae"),
        "Ska",
        None,
        Some((1959, 1968)),
    );
    ska.exclude_genres = vec!["Rock".into()];
    ska.exclude_styles = vec!["Punk".into()];

    let mut two_tone = builtin(
        "two-tone",
        "Two Tone",
        "El revival británico de 1978-1986: The Specials, The Selecter, The Beat, Madness.",
        None,
        "Ska",
        Some("UK"),
        Some((1978, 1986)),
    );
    two_tone.exclude_styles = vec!["Hardcore".into()];

    let mut early = builtin(
        "early-reggae",
        "Early reggae / skinhead reggae",
        "El reggae temprano de 1968-1972: Symarip, The Pioneers, Dave & Ansel Collins. Antes del roots.",
        Some("Reggae"),
        "Reggae",
        None,
        Some((1968, 1972)),
    );
    early.exclude_styles = vec!["Roots Reggae".into(), "Dancehall".into(), "Lovers Rock".into()];

    let rocksteady = builtin(
        "rocksteady",
        "Rocksteady",
        "El puente entre ska y reggae, 1966-1969: Alton Ellis, The Paragons, The Techniques.",
        Some("Reggae"),
        "Rocksteady",
        None,
        Some((1965, 1970)),
    );

    let roots = builtin(
        "roots-reggae",
        "Roots reggae",
        "El reggae rastafari de 1972-1985: Abyssinians, Burning Spear, Culture, Israel Vibration.",
        Some("Reggae"),
        "Roots Reggae",
        None,
        Some((1972, 1985)),
    );

    let dub = builtin(
        "dub",
        "Dub clásico",
        "King Tubby, Lee Perry, Augustus Pablo y compañía, 1972-1985.",
        Some("Reggae"),
        "Dub",
        None,
        Some((1972, 1985)),
    );

    let mut oi =
        builtin("oi", "Oi!", "Oi! de todas las épocas. Oculta bandas RAC y nazis.", Some("Rock"), "Oi", None, None);
    oi.screen_rac = true;

    let mut street = builtin(
        "street-punk",
        "Street punk",
        "Punk callejero con raíz Oi!: discos con los estilos Oi y Punk a la vez. Oculta bandas RAC y nazis.",
        Some("Rock"),
        "Oi",
        None,
        None,
    );
    street.require_styles = vec!["Punk".into()];
    street.screen_rac = true;

    let punk77 = builtin(
        "punk-77",
        "Punk 77 británico",
        "La primera ola del punk inglés, 1976-1980.",
        Some("Rock"),
        "Punk",
        Some("UK"),
        Some((1976, 1980)),
    );

    let ska_punk = builtin(
        "ska-punk",
        "Ska punk / tercera ola",
        "Ska con guitarras de rock, 1989-2005: lo que excluye el ska jamaicano.",
        Some("Rock"),
        "Ska",
        None,
        Some((1989, 2005)),
    );

    vec![ska, rocksteady, early, roots, dub, two_tone, oi, street, punk77, ska_punk]
}

#[derive(Clone, Debug, Serialize)]
pub struct GenreAlbum {
    pub master_id: u64,
    pub artist: String,
    pub title: String,
    pub year: Option<u16>,
    pub country: Option<String>,
    pub styles: Vec<String>,
    pub cover: Option<String>,
    /// Discogs users who own it: a good proxy for "classic".
    pub have: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct GenreArtist {
    pub name: String,
    pub albums: usize,
    pub have: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hidden {
    pub artist: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct GenreResult {
    pub genre: GenreDef,
    pub albums: Vec<GenreAlbum>,
    pub artists: Vec<GenreArtist>,
    pub hidden: Vec<Hidden>,
    /// Matches Discogs reports before our client-side rules.
    pub discogs_total: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    genres: Vec<GenreDef>,
    /// Artists the user chose to hide from screened genres.
    #[serde(default)]
    blocked: Vec<String>,
    /// Artists the user chose to show despite a RAC tag (name clashes happen).
    #[serde(default)]
    allowed: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct RacList {
    fetched_at: u64,
    artists: Vec<String>,
}

pub struct Genres {
    client: reqwest::Client,
    art_path: PathBuf,
    art: Mutex<HashMap<String, Option<String>>>,
    art_slots: tokio::sync::Semaphore,
    discogs_token: Option<String>,
    store_path: PathBuf,
    rac_path: PathBuf,
    store: Mutex<Store>,
    rac: Mutex<HashSet<String>>,
    cache: Mutex<HashMap<String, (Instant, GenreResult)>>,
    discogs_gate: tokio::sync::Mutex<Option<Instant>>,
}

/// "The Skatalite*" → "The Skatalite", "The Beat (2)" → "The Beat".
/// Discogs marks name variations with `*` anywhere in a credit.
fn clean_artist(name: &str) -> String {
    let stripped = name.replace('*', "");
    let n = stripped.trim();
    match n.rfind(" (") {
        Some(i) if n.ends_with(')') && n[i + 2..n.len() - 1].chars().all(|c| c.is_ascii_digit()) => n[..i].to_string(),
        _ => n.to_string(),
    }
}

/// First credited act of a split or collaboration: "A / B", "A Featuring B".
fn primary_artist(credit: &str) -> String {
    let lower = credit.to_lowercase();
    let cut = [" / ", " featuring ", " feat. ", " vs. ", " versus "].iter().filter_map(|sep| lower.find(sep)).min();
    clean_artist(&credit[..cut.unwrap_or(credit.len())])
}

/// Folds case, accents, punctuation and a leading "The".
fn fold(s: &str) -> String {
    let n = normalize(s);
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let words = if words.first() == Some(&"the") { &words[1..] } else { &words[..] };
    words.join(" ")
}

/// Same act, or one side of a collaboration: "Toots & The Maytals" matches
/// "The Maytals", but "Methodical Madness" doesn't match "Madness".
fn same_artist(found: &str, wanted: &str) -> bool {
    let w = fold(wanted);
    let parts = |s: &str| -> Vec<String> {
        let lower = s.to_lowercase();
        let mut out = vec![fold(s)];
        for sep in [" & ", " and ", ", ", " y ", " feat. ", " featuring "] {
            out.extend(lower.split(sep).map(fold));
        }
        out
    };
    !w.is_empty() && (parts(found).contains(&w) || parts(wanted).contains(&fold(found)))
}

/// Every word of the wanted title (ignoring "the", "a") appears in the hit's title.
fn same_title(found: &str, wanted: &str) -> bool {
    let f = format!(" {} ", fold(found));
    let words: Vec<String> = fold(wanted).split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
    !words.is_empty() && words.iter().all(|w| f.contains(&format!(" {w} ")))
}

fn slug(name: &str) -> String {
    let s: String =
        normalize(name).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Genres {
    pub fn new(client: reqwest::Client, data_dir: PathBuf) -> Self {
        let store_path = data_dir.join("genres.json");
        let rac_path = data_dir.join("rac-artists.json");
        let store =
            std::fs::read_to_string(&store_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let rac: RacList =
            std::fs::read_to_string(&rac_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let token = std::env::var("DISCOGS_TOKEN").ok().filter(|t| !t.trim().is_empty());
        Self {
            client,
            art_path: data_dir.join("art-cache.json"),
            art: Mutex::new(
                std::fs::read_to_string(data_dir.join("art-cache.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or_default(),
            ),
            art_slots: tokio::sync::Semaphore::new(4),
            discogs_token: token,
            store_path,
            rac_path,
            store: Mutex::new(store),
            rac: Mutex::new(rac.artists.iter().map(|a| normalize(a)).collect()),
            cache: Mutex::new(HashMap::new()),
            discogs_gate: tokio::sync::Mutex::new(None),
        }
    }

    pub fn list(&self) -> Vec<GenreDef> {
        let mut all = builtins();
        all.extend(self.store.lock().unwrap().genres.iter().cloned());
        all
    }

    pub fn blocked(&self) -> Vec<String> {
        self.store.lock().unwrap().blocked.clone()
    }

    fn save(&self) -> Result<()> {
        let body = serde_json::to_vec_pretty(&*self.store.lock().unwrap())?;
        if let Some(p) = self.store_path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = self.store_path.with_extension("json.tmp");
        std::fs::write(&tmp, body)?;
        std::fs::rename(tmp, &self.store_path)?;
        Ok(())
    }

    /// Creates or replaces a user genre. Returns it with its final id.
    pub fn upsert(&self, mut def: GenreDef) -> Result<GenreDef> {
        def.name = def.name.trim().to_string();
        if def.name.is_empty() {
            bail!("el género necesita un nombre");
        }
        if def.style.as_deref().is_none_or(|s| s.trim().is_empty())
            && def.genre.as_deref().is_none_or(|g| g.trim().is_empty())
        {
            bail!("indica al menos un género o un estilo de Discogs");
        }
        if let Some((a, b)) = def.years
            && a > b
        {
            def.years = Some((b, a));
        }
        def.builtin = false;
        if def.id.trim().is_empty() || builtins().iter().any(|b| b.id == def.id) {
            def.id = format!("mio-{}", slug(&def.name));
        }
        {
            let mut store = self.store.lock().unwrap();
            store.genres.retain(|g| g.id != def.id);
            store.genres.push(def.clone());
        }
        self.cache.lock().unwrap().remove(&def.id);
        self.save()?;
        Ok(def)
    }

    pub fn delete(&self, id: &str) -> Result<bool> {
        let removed = {
            let mut store = self.store.lock().unwrap();
            let before = store.genres.len();
            store.genres.retain(|g| g.id != id);
            before != store.genres.len()
        };
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// `blocked = true` hides the artist; `false` shows it even if tagged RAC.
    pub fn block(&self, artist: &str, blocked: bool) -> Result<()> {
        {
            let mut store = self.store.lock().unwrap();
            let key = normalize(artist.trim());
            store.blocked.retain(|a| normalize(a) != key);
            store.allowed.retain(|a| normalize(a) != key);
            let list = if blocked { &mut store.blocked } else { &mut store.allowed };
            list.push(artist.trim().to_string());
        }
        self.cache.lock().unwrap().clear();
        self.save()
    }

    /// Discogs allows 25 requests a minute anonymously, 60 with a token.
    async fn discogs(&self, query: &[(&str, String)]) -> Result<Value> {
        let gap = if self.discogs_token.is_some() { Duration::from_millis(1100) } else { Duration::from_millis(2500) };
        let mut last = self.discogs_gate.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep(gap.saturating_sub(t.elapsed())).await;
        }
        let mut req =
            self.client.get(DISCOGS).query(query).header(reqwest::header::USER_AGENT, "Domu/0.1 (local music finder)");
        if let Some(t) = &self.discogs_token {
            req = req.header(reqwest::header::AUTHORIZATION, format!("Discogs token={t}"));
        }
        let resp = req.send().await;
        *last = Some(Instant::now());
        let resp = resp?;
        if resp.status().as_u16() == 429 {
            bail!("Discogs limitó las consultas; espera un minuto (o configura DISCOGS_TOKEN)");
        }
        Ok(resp.error_for_status()?.json().await?)
    }

    /// All artists MusicBrainz users tagged RAC/Nazi, refreshed weekly.
    async fn rac_artists(&self) -> HashSet<String> {
        let fresh = std::fs::metadata(&self.rac_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < RAC_LIST_TTL);
        if fresh && !self.rac.lock().unwrap().is_empty() {
            return self.rac.lock().unwrap().clone();
        }
        let mut names = vec![];
        let mut offset = 0;
        loop {
            let Some(page) = self.musicbrainz_page(offset).await else { break };
            let artists = page["artists"].as_array().cloned().unwrap_or_default();
            names.extend(artists.iter().filter_map(|a| a["name"].as_str().map(str::to_string)));
            offset += artists.len();
            let total = page["count"].as_u64().unwrap_or(0) as usize;
            if artists.is_empty() || offset >= total || offset >= 1000 {
                break;
            }
        }
        if names.is_empty() {
            // Keep whatever we had rather than dropping the screen.
            return self.rac.lock().unwrap().clone();
        }
        let list = RacList { fetched_at: unix_now(), artists: names };
        if let Ok(body) = serde_json::to_vec(&list) {
            let _ = std::fs::write(&self.rac_path, body);
        }
        let set: HashSet<String> = list.artists.iter().map(|a| normalize(a)).collect();
        *self.rac.lock().unwrap() = set.clone();
        set
    }

    /// One page of RAC-tagged artists, retrying while MusicBrainz is busy.
    async fn musicbrainz_page(&self, offset: usize) -> Option<Value> {
        for attempt in 0..4u64 {
            tokio::time::sleep(Duration::from_millis(1100 + attempt * 2000)).await;
            let offset_s = offset.to_string();
            let resp = self
                .client
                .get(MUSICBRAINZ)
                .query(&[("query", RAC_QUERY), ("fmt", "json"), ("limit", "100"), ("offset", offset_s.as_str())])
                .header(reqwest::header::USER_AGENT, "Domu/0.1 (local music finder)")
                .send()
                .await
                .ok()?;
            let v: Value = resp.json().await.ok()?;
            if v.get("artists").is_some() {
                return Some(v);
            }
        }
        None
    }

    /// Album art from Deezer (no key needed), cached on disk. Used when
    /// Discogs sends no images (it only does with a token).
    pub async fn art(&self, artist: &str, album: &str) -> Option<String> {
        let key = format!("{}|{}", normalize(artist), normalize(album));
        if let Some(hit) = self.art.lock().unwrap().get(&key) {
            return hit.clone();
        }
        let _slot = self.art_slots.acquire().await.ok()?;
        let primary = primary_artist(artist);
        let q = format!("artist:\"{}\" album:\"{}\"", primary.replace('"', ""), album.replace('"', ""));
        let v: Value = self
            .client
            .get("https://api.deezer.com/search/album")
            .query(&[("q", q.as_str()), ("limit", "8")])
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        if v.get("error").is_some() {
            return None; // rate limited: don't cache, try again later
        }
        // Deezer's search is loose: only trust a hit whose artist and title match.
        let url = v["data"].as_array().into_iter().flatten().find_map(|hit| {
            let ok =
                same_artist(hit["artist"]["name"].as_str()?, &primary) && same_title(hit["title"].as_str()?, album);
            ok.then(|| hit["cover_medium"].as_str().map(str::to_string)).flatten()
        });
        let snapshot = {
            let mut art = self.art.lock().unwrap();
            art.insert(key, url.clone());
            serde_json::to_vec(&*art).ok()
        };
        if let Some(body) = snapshot {
            let _ = std::fs::write(&self.art_path, body);
        }
        url
    }

    pub async fn explore(&self, id: &str, progress: impl Fn(&str)) -> Result<GenreResult> {
        if let Some((at, r)) = self.cache.lock().unwrap().get(id)
            && at.elapsed() < CACHE_TTL
        {
            return Ok(r.clone());
        }
        let def = self.list().into_iter().find(|g| g.id == id).context("género desconocido")?;

        // Most-owned first, so the pages we read hold the classics.
        let mut query: Vec<(&str, String)> = vec![
            ("type", "master".into()),
            ("per_page", "100".into()),
            ("sort", "have".into()),
            ("sort_order", "desc".into()),
        ];
        if let Some(g) = &def.genre {
            query.push(("genre", g.clone()));
        }
        if let Some(s) = &def.style {
            query.push(("style", s.clone()));
        }
        if let Some(c) = &def.country {
            query.push(("country", c.clone()));
        }
        if let Some((a, b)) = def.years {
            query.push(("year", format!("{a}-{b}")));
        }

        let mut raw = vec![];
        let mut total = 0;
        for page in 1..=PAGES {
            progress(&format!("Consultando Discogs (página {page} de {PAGES})…"));
            let mut q = query.clone();
            q.push(("page", page.to_string()));
            let v = self.discogs(&q).await?;
            total = v["pagination"]["items"].as_u64().unwrap_or(0);
            let results = v["results"].as_array().cloned().unwrap_or_default();
            let last = results.len() < 100;
            raw.extend(results);
            if last {
                break;
            }
        }

        let mut albums = filter_albums(&def, &raw);

        let mut hidden = vec![];
        if def.screen_rac {
            progress("Comprobando artistas RAC en MusicBrainz…");
            let rac = self.rac_artists().await;
            let (blocked, allowed): (HashSet<String>, HashSet<String>) = {
                let store = self.store.lock().unwrap();
                (
                    store.blocked.iter().map(|a| normalize(a)).collect(),
                    store.allowed.iter().map(|a| normalize(a)).collect(),
                )
            };
            let mut seen = HashSet::new();
            albums.retain(|a| {
                let key = normalize(&a.artist);
                let reason = if blocked.contains(&key) {
                    Some("bloqueado por ti")
                } else if rac.contains(&key) && !allowed.contains(&key) {
                    Some("etiquetado RAC/nazi en MusicBrainz")
                } else {
                    None
                };
                if let Some(r) = reason {
                    if seen.insert(key) {
                        hidden.push(Hidden { artist: a.artist.clone(), reason: r.into() });
                    }
                    false
                } else {
                    true
                }
            });
        }

        let mut artists: HashMap<String, GenreArtist> = HashMap::new();
        for a in &albums {
            let name = primary_artist(&a.artist);
            let e = artists.entry(fold(&name)).or_insert(GenreArtist { name, albums: 0, have: 0 });
            e.albums += 1;
            e.have += a.have;
        }
        let mut artists: Vec<GenreArtist> =
            artists.into_values().filter(|a| !a.name.eq_ignore_ascii_case("various")).collect();
        artists.sort_by_key(|a| std::cmp::Reverse(a.have));

        let result = GenreResult { genre: def, albums, artists, hidden, discogs_total: total };
        self.cache.lock().unwrap().insert(id.to_string(), (Instant::now(), result.clone()));
        Ok(result)
    }
}

/// Applies the genre's client-side rules and sorts by popularity.
fn filter_albums(def: &GenreDef, raw: &[Value]) -> Vec<GenreAlbum> {
    let list = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()
    };
    let mut seen = HashSet::new();
    let mut albums: Vec<GenreAlbum> = raw
        .iter()
        .filter_map(|r| {
            let styles = list(&r["style"]);
            let genres = list(&r["genre"]);
            if def.require_styles.iter().any(|s| !styles.contains(s))
                || def.exclude_styles.iter().any(|s| styles.contains(s))
                || def.exclude_genres.iter().any(|g| genres.contains(g))
            {
                return None;
            }
            let id = r["master_id"].as_u64().or(r["id"].as_u64())?;
            if !seen.insert(id) {
                return None;
            }
            let full = r["title"].as_str()?;
            let (artist, title) = full.split_once(" - ").unwrap_or(("Various", full));
            let cover = r["cover_image"].as_str().or(r["thumb"].as_str()).filter(|u| !u.contains("spacer.gif"));
            Some(GenreAlbum {
                master_id: id,
                artist: clean_artist(artist),
                title: title.trim().to_string(),
                year: r["year"].as_str().and_then(|y| y.parse().ok()).or(r["year"].as_u64().map(|y| y as u16)),
                country: r["country"].as_str().map(str::to_string),
                styles,
                cover: cover.map(str::to_string),
                have: r["community"]["have"].as_u64().unwrap_or(0) as u32,
            })
        })
        .collect();
    albums.sort_by_key(|a| std::cmp::Reverse(a.have));
    albums
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cleans_discogs_artist_names() {
        assert_eq!(clean_artist("The Beat (2)"), "The Beat");
        assert_eq!(clean_artist("The Skatalite*"), "The Skatalite");
        assert_eq!(clean_artist("Toots (Band)"), "Toots (Band)");
        assert_eq!(
            primary_artist("Roland Alfonso* And The Studio 1 Orchestra* / Bongo Man"),
            "Roland Alfonso And The Studio 1 Orchestra"
        );
        assert_eq!(primary_artist("Judge Dread (3) Featuring Prince Buster"), "Judge Dread");
    }

    #[test]
    fn jamaican_ska_excludes_ska_punk() {
        let def = builtins().into_iter().find(|g| g.id == "ska-jamaicano").unwrap();
        let raw = vec![
            json!({"master_id": 1, "title": "The Maytals - Never Grow Old", "genre": ["Reggae"], "style": ["Ska"], "year": "1964", "community": {"have": 10}}),
            json!({"master_id": 2, "title": "Bosstones - Devils Night Out", "genre": ["Rock", "Reggae"], "style": ["Ska", "Punk"], "year": "1966", "community": {"have": 99}}),
        ];
        let albums = filter_albums(&def, &raw);
        assert_eq!(albums.len(), 1);
        assert_eq!((albums[0].artist.as_str(), albums[0].year), ("The Maytals", Some(1964)));
    }

    #[test]
    fn street_punk_requires_both_styles_and_sorts_by_popularity() {
        let def = builtins().into_iter().find(|g| g.id == "street-punk").unwrap();
        let raw = vec![
            json!({"master_id": 1, "title": "A - Solo Oi", "genre": ["Rock"], "style": ["Oi"], "community": {"have": 50}}),
            json!({"master_id": 2, "title": "B (3) - Calle", "genre": ["Rock"], "style": ["Oi", "Punk"], "community": {"have": 5}}),
            json!({"master_id": 3, "title": "C - Calle 2", "genre": ["Rock"], "style": ["Punk", "Oi"], "community": {"have": 20}}),
        ];
        let albums = filter_albums(&def, &raw);
        assert_eq!(albums.iter().map(|a| a.artist.as_str()).collect::<Vec<_>>(), ["C", "B"]);
    }

    #[test]
    fn art_matching_rejects_other_artists_and_titles() {
        assert!(same_artist("Toots & The Maytals", "The Maytals"));
        assert!(same_artist("The Specials", "Specials"));
        assert!(!same_artist("Companyia Elèctrica Dharma", "Madness"));
        assert!(!same_artist("Methodical Madness", "Madness"));
        assert!(same_artist("Prince Buster", "Prince Buster & The All Stars"));
        assert!(same_title("Ska Never Grow Old", "Never Grow Old"));
        assert!(same_title("One Step Beyond... (2009 Remaster)", "One Step Beyond..."));
        assert!(!same_title("Specials Season 1", "Ghost Town"));
    }

    #[test]
    fn user_genres_get_safe_ids() {
        assert_eq!(slug("Ska Jamaicano: 1964!"), "ska-jamaicano-1964");
    }
}
