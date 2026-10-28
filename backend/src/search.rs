//! Search pipeline: discover pages → extract host links → verify each one →
//! stream only the links that are actually downloadable.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt;
use regex::Regex;
use serde_json::Value;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

use crate::http::Http;
use crate::links::{ParsedLink, find_links};
use crate::models::{Host, LinkInfo, LinkKind, Progress, SearchEvent, SearchResult};
use crate::musicbrainz::{Album, Discography, MusicBrainz, match_album};
use crate::util::{html_to_text, matches_all, normalize, slice_chars, tokens, truncate};
use crate::{engines, hosts, quality, torrents};

const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_PAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_BLOGS_PER_SEARCH: usize = 60;
const MAX_FILES_IN_RESULT: usize = 80;
/// Torrents verified per search (peer handshakes are the slow part).
const MAX_TORRENTS: usize = 120;

static OG_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']+)"#).unwrap());
static POST_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<h[1-3][^>]*class=["'][^"']*post-title[^"']*["'][^>]*>(.*?)</h[1-3]>"#).unwrap()
});
static HTML_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(19[5-9]\d|20[0-4]\d)\b").unwrap());
/// "01- Song", "7. Song", "12) Song": a tracklist entry rather than an album.
static TRACK_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}\s*[-.)–]\s*\D").unwrap());
static GENERIC_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[\W\d_]*(descargar?|descargas|download|links?|enlaces?|mega|mediafire|pixeldrain|aqu[ií]|here|click|clic|ver|dl|parte?\s*\d*|cd\s*\d*|disco\s*\d*|servidor|server|mirror)?[\W\d_]*$|^(pass|contraseña|password|clave)")
        .unwrap()
});

struct Page {
    url: String,
    title: String,
    html: String,
}

#[derive(Clone)]
struct Candidate {
    link: ParsedLink,
    page_url: String,
    page_title: String,
    context: String,
    label: String,
}

/// Blogger blogs worth querying directly through their search feed. The list
/// starts from a seed file and grows with every blog that yields links.
pub struct BlogStore {
    path: PathBuf,
    blogs: Mutex<Vec<String>>,
}

impl BlogStore {
    /// Loads the learned list at `path`, or the committed seed list next to
    /// it (`blogs.seed.txt`) on first run.
    pub fn load(path: PathBuf) -> Self {
        let seed = path.with_file_name("blogs.seed.txt");
        let blogs = std::fs::read_to_string(&path)
            .or_else(|_| std::fs::read_to_string(&seed))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_lowercase())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        Self { path, blogs: Mutex::new(blogs) }
    }

    fn top(&self, n: usize) -> Vec<String> {
        self.blogs.lock().unwrap().iter().take(n).cloned().collect()
    }

    /// Moves the blog to the front (most recently useful), adding it if new.
    fn remember(&self, host: &str) {
        let mut blogs = self.blogs.lock().unwrap();
        blogs.retain(|b| b != host);
        blogs.insert(0, host.to_string());
        let body = blogs.join("\n") + "\n";
        if let Err(e) = std::fs::write(&self.path, body) {
            tracing::warn!("no se pudo guardar {}: {e}", self.path.display());
        }
    }
}

/// Shared state of one search run.
struct Ctx {
    toks: Vec<String>,
    tx: mpsc::Sender<SearchEvent>,
    progress: Arc<Mutex<Progress>>,
    seen_links: Arc<Mutex<HashSet<String>>>,
    seen_pages: Mutex<HashSet<String>>,
    blogs_queried: Mutex<HashSet<String>>,
    albums: Arc<Vec<Album>>,
    /// Artist name as MusicBrainz spells it (falls back to the query).
    artist: String,
}

impl Ctx {
    /// The parts spawned tasks need (page bookkeeping stays with the run).
    fn shallow(&self) -> Ctx {
        Ctx {
            toks: self.toks.clone(),
            tx: self.tx.clone(),
            progress: self.progress.clone(),
            seen_links: self.seen_links.clone(),
            seen_pages: Mutex::new(HashSet::new()),
            blogs_queried: Mutex::new(HashSet::new()),
            albums: self.albums.clone(),
            artist: self.artist.clone(),
        }
    }
}

fn status(m: &str) -> SearchEvent {
    SearchEvent::Status { message: m.to_string() }
}

pub struct Searcher {
    client: Http,
    engines: engines::Engines,
    musicbrainz: MusicBrainz,
    blogs: BlogStore,
    cache: Mutex<HashMap<String, (Instant, Option<LinkInfo>)>>,
    checks: Arc<Semaphore>,
}

impl Searcher {
    pub fn new(client: Http, blogs: BlogStore) -> Self {
        let engines = engines::Engines::from_env(client.client().clone());
        Self {
            musicbrainz: MusicBrainz::new(client.client().clone()),
            client,
            engines,
            blogs,
            cache: Mutex::new(HashMap::new()),
            checks: Arc::new(Semaphore::new(10)),
        }
    }

    pub fn http(&self) -> &Http {
        &self.client
    }

    pub fn engines_description(&self) -> String {
        self.engines.describe()
    }

    /// Verifies a link, using a short-lived cache so repeated searches are fast.
    pub async fn check_cached(&self, link: &ParsedLink) -> Result<LinkInfo, String> {
        let key = link.canonical();
        if let Some((at, info)) = self.cache.lock().unwrap().get(&key)
            && at.elapsed() < CACHE_TTL
        {
            return info.clone().ok_or_else(|| "enlace caído (en caché)".to_string());
        }
        let result = match tokio::time::timeout(Duration::from_secs(30), hosts::check(&self.client, link)).await {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(_) => Err("tiempo de espera agotado".to_string()),
        };
        self.cache.lock().unwrap().insert(key, (Instant::now(), result.as_ref().ok().cloned()));
        result
    }

    /// Stores codec details learned later (on-demand probe) in the link cache.
    pub fn remember_audio(&self, link: &ParsedLink, audio: &crate::models::AudioInfo) {
        if let Some((_, Some(info))) = self.cache.lock().unwrap().get_mut(&link.canonical()) {
            info.audio = Some(audio.clone());
        }
    }

    /// `album`: a specific album the user asked for (e.g. from a genre page).
    /// It joins the discography when MusicBrainz lacks it, so it still gets
    /// its own queries and matched links.
    pub async fn run(self: Arc<Self>, query: String, deep: bool, album: Option<String>, tx: mpsc::Sender<SearchEvent>) {
        let toks = tokens(&query);
        if toks.is_empty() {
            let _ = tx.send(SearchEvent::Done(Progress::default())).await;
            return;
        }
        let ctx = Ctx {
            toks: toks.clone(),
            tx: tx.clone(),
            progress: Arc::new(Mutex::new(Progress::default())),
            seen_links: Arc::new(Mutex::new(HashSet::new())),
            seen_pages: Mutex::new(HashSet::new()),
            blogs_queried: Mutex::new(HashSet::new()),
            albums: Arc::new(vec![]),
            artist: query.trim().to_string(),
        };
        let _ = tx.send(status("Buscando en la web y en blogs conocidos…")).await;

        // Phase 1: general web queries, known blogs and (deep) the discography.
        let known_blogs = self.blogs.top(MAX_BLOGS_PER_SEARCH);
        let feed_size = if deep { 50 } else { 15 };
        let discography = async { if deep { self.musicbrainz.discography(&query).await } else { None } };
        let (web, feed_pages, disco) = tokio::join!(
            self.engines.search(&query),
            self.blogger_search(&query, known_blogs.clone(), feed_size),
            discography
        );
        ctx.blogs_queried.lock().unwrap().extend(known_blogs);
        for message in web.warnings {
            let _ = tx.send(SearchEvent::Warning { message }).await;
        }
        let mut ctx = ctx;
        let disco = with_requested_album(disco, &query, album.as_deref());
        if let Some(d) = disco {
            ctx.albums = Arc::new(d.albums.clone());
            if !d.artist.is_empty() {
                ctx.artist = d.artist.clone();
            }
            let _ = tx.send(SearchEvent::Discography { discography: d }).await;
        }

        let mut checks = JoinSet::new();
        {
            // Torrents run alongside the page crawl.
            let (me, ctx) = (self.clone(), ctx.shallow());
            checks.spawn(async move { me.torrents(&ctx, deep).await });
        }
        {
            // So does the Internet Archive.
            let (me, ctx) = (self.clone(), ctx.shallow());
            checks.spawn(async move { me.internet_archive(&ctx, deep).await });
        }

        let _ = tx.send(status("Extrayendo y verificando enlaces…")).await;
        for page in feed_pages {
            self.ingest(&ctx, Some(page), &mut checks);
        }
        if !self.crawl(&ctx, web.urls, &mut checks).await {
            checks.abort_all();
            return;
        }

        if deep {
            // Phase 2a: one query per album plus deeper result pages.
            let mut queries: Vec<(String, u32)> =
                ctx.albums.iter().map(|a| (format!("\"{}\" \"{}\"", ctx.artist, a.title), 1)).collect();
            queries.extend(engines::full_queries(&ctx.artist).into_iter().map(|q| (q, 2)));
            let _ = tx
                .send(status(&format!("Búsqueda profunda: {} consultas por álbum y más páginas…", ctx.albums.len())))
                .await;
            let extra = self.engines.search_extra(&queries).await;
            for message in extra.warnings {
                let _ = tx.send(SearchEvent::Warning { message }).await;
            }
            if !self.crawl(&ctx, extra.urls, &mut checks).await {
                checks.abort_all();
                return;
            }

            // Phase 2b: blogs discovered during this very search.
            let new_blogs: Vec<String> = {
                let queried = ctx.blogs_queried.lock().unwrap();
                ctx.seen_pages
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|u| blogspot_host(&format!("https://{u}")))
                    .filter(|h| !queried.contains(h))
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect()
            };
            if !new_blogs.is_empty() {
                let _ = tx.send(status(&format!("Revisando {} blogs nuevos encontrados…", new_blogs.len()))).await;
                ctx.blogs_queried.lock().unwrap().extend(new_blogs.iter().cloned());
                for page in self.blogger_search(&query, new_blogs, feed_size).await {
                    self.ingest(&ctx, Some(page), &mut checks);
                }
            }
        }

        let _ = tx.send(status("Terminando de verificar enlaces…")).await;
        while checks.join_next().await.is_some() {}
        let final_progress = ctx.progress.lock().unwrap().clone();
        let _ = tx.send(SearchEvent::Done(final_progress)).await;
    }

    /// Fetches pages not seen yet and ingests them. Returns false if the
    /// client went away.
    async fn crawl(self: &Arc<Self>, ctx: &Ctx, urls: Vec<String>, checks: &mut JoinSet<()>) -> bool {
        let fresh: Vec<String> = {
            let mut seen = ctx.seen_pages.lock().unwrap();
            urls.into_iter().filter(|u| seen.insert(strip_scheme(u))).collect()
        };
        ctx.progress.lock().unwrap().pages_total += fresh.len();
        let mut pages = futures::stream::iter(fresh).map(|u| self.fetch_page(u)).buffer_unordered(8);
        while let Some(page) = pages.next().await {
            if ctx.tx.is_closed() {
                return false;
            }
            self.ingest_counted(ctx, page, checks);
            let snapshot = ctx.progress.lock().unwrap().clone();
            let _ = ctx.tx.send(SearchEvent::Progress(snapshot)).await;
        }
        true
    }

    /// Extracts a page's links and schedules their verification.
    fn ingest(self: &Arc<Self>, ctx: &Ctx, page: Option<Page>, checks: &mut JoinSet<()>) {
        if let Some(p) = &page {
            let new = ctx.seen_pages.lock().unwrap().insert(strip_scheme(&p.url));
            if !new {
                return;
            }
            ctx.progress.lock().unwrap().pages_total += 1;
        }
        self.ingest_counted(ctx, page, checks);
    }

    fn ingest_counted(self: &Arc<Self>, ctx: &Ctx, page: Option<Page>, checks: &mut JoinSet<()>) {
        ctx.progress.lock().unwrap().pages_done += 1;
        let Some(page) = page else { return };
        let candidates = self.extract(&page, &ctx.toks);
        if !candidates.is_empty()
            && let Some(host) = blogspot_host(&page.url)
        {
            self.blogs.remember(&host);
        }
        for c in candidates {
            if !ctx.seen_links.lock().unwrap().insert(c.link.canonical()) {
                continue;
            }
            ctx.progress.lock().unwrap().links_found += 1;
            let (me, ctx) = (self.clone(), ctx.shallow());
            checks.spawn(async move { me.verify(c, &ctx).await });
        }
    }

    /// Finds torrents for the artist (and each album in deep mode) and emits
    /// those that trackers report as seeded.
    async fn torrents(&self, ctx: &Ctx, deep: bool) {
        let mut queries = vec![ctx.artist.clone()];
        if deep {
            queries.push(format!("{} flac", ctx.artist));
            queries.push(format!("{} discography", ctx.artist));
            queries.extend(ctx.albums.iter().map(|a| format!("{} {}", ctx.artist, a.title)));
        }
        let hits = torrents::search(&self.client, self.engines.searx_url(), &queries, &ctx.toks).await;
        let hits: Vec<_> = {
            let mut seen = ctx.seen_links.lock().unwrap();
            hits.into_iter().filter(|h| seen.insert(format!("btih:{}", h.hash))).collect()
        };
        // Most promising first (index seed counts, album match); cap the work.
        let mut hits = hits;
        hits.sort_by_key(|h| {
            let album = match_album(&ctx.albums, &ctx.artist, &[&h.title]).is_some();
            std::cmp::Reverse((h.seeders.min(50), album))
        });
        hits.truncate(MAX_TORRENTS);
        ctx.progress.lock().unwrap().links_found += hits.len();
        let _ = ctx.tx.send(status(&format!("Conectando con los pares de {} torrents…", hits.len()))).await;
        let by_hash: HashMap<String, torrents::Hit> = hits.into_iter().map(|h| (h.hash.clone(), h)).collect();
        let stream = torrents::verify_stream(&self.client, by_hash.keys().cloned().collect()).await;
        futures::pin_mut!(stream);
        while let Some((hash, sw)) = stream.next().await {
            if ctx.tx.is_closed() {
                return;
            }
            let Some(h) = by_hash.get(&hash) else { continue };
            let event = {
                let mut p = ctx.progress.lock().unwrap();
                p.links_checked += 1;
                if sw.seeds > 0 {
                    p.links_valid += 1
                } else {
                    p.links_dead += 1
                }
                SearchEvent::Progress(p.clone())
            };
            if sw.seeds > 0 {
                let result = torrent_result(h, sw.seeds, sw.partial, ctx);
                let _ = ctx.tx.send(SearchEvent::Result { result: Box::new(result) }).await;
            }
            let _ = ctx.tx.send(event).await;
        }
    }

    /// Internet Archive items credited to the artist. Each format set an item
    /// holds (FLAC, MP3) becomes its own candidate, verified like any link.
    async fn internet_archive(&self, ctx: &Ctx, deep: bool) {
        let rows = if deep { 40 } else { 15 };
        let ids = match hosts::archive::search(&self.client, &ctx.artist, rows).await {
            Ok(ids) => ids,
            Err(e) => {
                tracing::debug!("Internet Archive: {e:#}");
                return;
            }
        };
        let items = futures::stream::iter(ids)
            .map(|id| async move { hosts::archive::item(&self.client, &id).await.ok().map(|item| (id, item)) })
            .buffer_unordered(6)
            .filter_map(|x| async move { x })
            .collect::<Vec<_>>()
            .await;
        let mut candidates = vec![];
        for (id, item) in items {
            for set in &item.sets {
                let link = ParsedLink {
                    host: Host::Archive,
                    kind: LinkKind::Folder,
                    id: id.clone(),
                    key: Some(set.to_string()),
                };
                if !ctx.seen_links.lock().unwrap().insert(link.canonical()) {
                    continue;
                }
                candidates.push(Candidate {
                    link,
                    page_url: format!("https://archive.org/details/{id}"),
                    page_title: item.title.clone(),
                    context: String::new(),
                    label: item.title.clone(),
                });
            }
        }
        ctx.progress.lock().unwrap().links_found += candidates.len();
        futures::stream::iter(candidates).for_each_concurrent(6, |c| self.verify(c, ctx)).await;
    }

    async fn verify(&self, c: Candidate, ctx: &Ctx) {
        let _permit = self.checks.clone().acquire_owned().await;
        let res = self.check_cached(&c.link).await;
        let event = {
            let mut p = ctx.progress.lock().unwrap();
            p.links_checked += 1;
            match &res {
                Ok(_) => p.links_valid += 1,
                Err(_) => p.links_dead += 1,
            }
            SearchEvent::Progress(p.clone())
        };
        match res {
            Ok(info) => {
                let result = build_result(&c, info, ctx);
                let _ = ctx.tx.send(SearchEvent::Result { result: Box::new(result) }).await;
            }
            Err(e) => tracing::debug!("descartado {}: {e}", c.link.canonical()),
        }
        let _ = ctx.tx.send(event).await;
    }

    async fn fetch_page(&self, url: String) -> Option<Page> {
        if let Some(link) = crate::links::parse_link(&url) {
            // The search result itself is a host link.
            return Some(Page { html: link.canonical(), title: String::new(), url });
        }
        let resp = tokio::time::timeout(Duration::from_secs(20), self.client.get(&url).send()).await.ok()?.ok()?;
        let is_html = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_none_or(|ct| ct.contains("html"));
        if !resp.status().is_success() || !is_html {
            return None;
        }
        let mut body = Vec::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = tokio::time::timeout(Duration::from_secs(20), stream.next()).await.ok()? {
            body.extend_from_slice(&chunk.ok()?);
            if body.len() > MAX_PAGE_BYTES {
                break;
            }
        }
        let html = String::from_utf8_lossy(&body).into_owned();
        Some(Page { title: page_title(&html), html, url })
    }

    /// Queries each Blogger blog's full-text search feed.
    async fn blogger_search(&self, query: &str, blogs: Vec<String>, max_results: usize) -> Vec<Page> {
        let max_results = max_results.to_string();
        let max_results = max_results.as_str();
        futures::stream::iter(blogs)
            .map(|blog| async move {
                let url = format!("https://{blog}/feeds/posts/default");
                let req = self.client.get(url).query(&[("q", query), ("alt", "json"), ("max-results", max_results)]);
                let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(15), req.send()).await else {
                    return vec![];
                };
                let Ok(v) = resp.json::<Value>().await else { return vec![] };
                v["feed"]["entry"]
                    .as_array()
                    .map(|entries| {
                        entries
                            .iter()
                            .filter_map(|e| {
                                let url =
                                    e["link"].as_array()?.iter().find(|l| l["rel"] == "alternate")?["href"].as_str()?;
                                let html = e["content"]["$t"].as_str().or(e["summary"]["$t"].as_str())?;
                                Some(Page {
                                    url: url.to_string(),
                                    title: e["title"]["$t"].as_str().unwrap_or("").to_string(),
                                    html: html.to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .buffer_unordered(8)
            .flat_map(futures::stream::iter)
            .collect()
            .await
    }

    /// Pulls the host links out of a page that are about the artist.
    ///
    /// When the post title names the artist every link counts; otherwise (a
    /// compilation, or a post that merely mentions the band) only links whose
    /// own label names the artist are kept, and never tracklist lines.
    fn extract(&self, page: &Page, toks: &[String]) -> Vec<Candidate> {
        let found = find_links(&page.html);
        if found.is_empty() {
            return vec![];
        }
        let direct_result = page.title.is_empty() && page.html.len() < 300;
        let title_matches = direct_result || matches_all(&normalize(&page.title), toks);
        if !title_matches && !matches_all(&normalize(&html_to_text(&page.html)), toks) {
            return vec![];
        }

        // The same link usually appears twice (href + anchor text): keep the
        // first start and the last end of each so segments don't overlap.
        let mut spans: Vec<(ParsedLink, usize, usize)> = vec![];
        for (link, start, end) in found {
            match spans.iter_mut().find(|(l, _, _)| *l == link) {
                Some(span) => span.2 = end,
                None => spans.push((link, start, end)),
            }
        }

        let mut prev_end = 0usize;
        let mut out = vec![];
        for (link, start, end) in spans {
            // A link repeated later (e.g. in a sidebar) can push prev_end past this start.
            let seg_start = prev_end.max(start.saturating_sub(5000)).min(start);
            let before = before_text(slice_chars(&page.html, seg_start, start));
            let after = after_text(slice_chars(&page.html, end, end + 400));
            prev_end = prev_end.max(end);
            let label = label_from(&before);
            if !title_matches && (TRACK_LINE.is_match(&label) || !matches_all(&normalize(&label), toks)) {
                continue;
            }
            out.push(Candidate {
                label,
                context: format!("{} {}", tail(&before, 600), truncate(&after, 150)),
                link,
                page_url: page.url.clone(),
                page_title: page.title.clone(),
            });
        }
        out
    }
}

/// Adds the requested album to the discography when it isn't there (or
/// builds a one-album discography if MusicBrainz returned nothing).
fn with_requested_album(disco: Option<Discography>, artist: &str, album: Option<&str>) -> Option<Discography> {
    let Some(title) = album.map(str::trim).filter(|t| !t.is_empty()) else { return disco };
    let mut d = disco.unwrap_or_else(|| Discography {
        artist: artist.trim().to_string(),
        disambiguation: String::new(),
        albums: vec![],
    });
    let wanted = normalize(title);
    if !d.albums.iter().any(|a| normalize(&a.title) == wanted) {
        d.albums.insert(0, Album { id: String::new(), title: title.to_string(), year: None, kind: "Album".into() });
    }
    Some(d)
}

fn build_result(c: &Candidate, info: LinkInfo, ctx: &Ctx) -> SearchResult {
    let toks = &ctx.toks;
    let quality = quality::detect(&info, &c.context, &c.page_title);
    let canonical = c.link.canonical();
    let score = [(&info.name, 3), (&c.label, 2), (&c.page_title, 1)]
        .iter()
        .filter(|(text, _)| matches_all(&normalize(text), toks))
        .map(|(_, w)| *w)
        .sum();
    let album = if !c.label.is_empty() { c.label.clone() } else { strip_ext(&info.name) };
    let album_match =
        match_album(&ctx.albums, &ctx.artist, &[&album, &info.name, &c.page_title]).map(|a| a.title.clone());
    SearchResult {
        id: format!("{:016x}", fnv1a(&canonical)),
        host: c.link.host,
        kind: c.link.kind,
        url: canonical,
        name: info.name,
        album,
        size: info.size,
        file_count: info.files.len(),
        files: info.files.into_iter().take(MAX_FILES_IN_RESULT).collect(),
        quality,
        page_url: c.page_url.clone(),
        page_title: c.page_title.clone(),
        score,
        seeders: None,
        leechers: None,
        album_match,
    }
}

fn torrent_result(h: &torrents::Hit, seeders: u32, leechers: u32, ctx: &Ctx) -> SearchResult {
    let info = LinkInfo { name: h.title.clone(), size: h.size, files: vec![], inner: vec![], audio: None };
    SearchResult {
        id: format!("{:016x}", fnv1a(&h.hash)),
        host: Host::Torrent,
        kind: LinkKind::File,
        url: h.magnet.clone(),
        name: h.title.clone(),
        album: h.title.replace(['_', '.'], " "),
        size: h.size,
        file_count: 0,
        files: vec![],
        quality: {
            let q = quality::detect(&info, "", "");
            // Titles rarely state the format; for a single album the size tells a lot.
            let single_album = match_album(&ctx.albums, &ctx.artist, &[&h.title]).is_some();
            match (q.tier, single_album) {
                (crate::models::Tier::Unknown, true) => quality::estimate_album_size(h.size).unwrap_or(q),
                _ => q,
            }
        },
        page_url: String::new(),
        page_title: String::new(),
        score: 3,
        seeders: Some(seeders),
        leechers: Some(leechers),
        album_match: match_album(&ctx.albums, &ctx.artist, &[&h.title]).map(|a| a.title.clone()),
    }
}

fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn strip_ext(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 4 && !stem.is_empty() => stem.to_string(),
        _ => name.to_string(),
    }
}

fn strip_scheme(url: &str) -> String {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase()
}

fn blogspot_host(url: &str) -> Option<String> {
    let host = url::Url::parse(url).ok()?.host_str()?.to_lowercase();
    host.contains(".blogspot.").then_some(host)
}

fn page_title(html: &str) -> String {
    let raw = OG_TITLE
        .captures(html)
        .or_else(|| POST_TITLE.captures(html))
        .or_else(|| HTML_TITLE.captures(html))
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    truncate(&html_to_text(&raw), 200)
}

/// Text before a link; drops the unfinished tags the slice starts and ends in.
fn before_text(html: &str) -> String {
    let html = match (html.find('>'), html.find('<')) {
        (Some(gt), Some(lt)) if gt < lt => &html[gt + 1..],
        (Some(gt), None) => &html[gt + 1..],
        _ => html,
    };
    let cut = match (html.rfind('<'), html.rfind('>')) {
        (Some(lt), Some(gt)) if lt > gt => &html[..lt],
        (Some(lt), None) => &html[..lt],
        _ => html,
    };
    html_to_text(cut)
}

/// Text after a link; skips the rest of the tag the link sits in.
fn after_text(html: &str) -> String {
    let rest = html.find('>').map_or(html, |i| &html[i + 1..]);
    html_to_text(rest)
}

fn tail(s: &str, max: usize) -> String {
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(max)).collect()
}

/// Picks the album title from the text between the previous link and this one:
/// a line with a year first, then the first line that isn't a track, and
/// finally the nearest meaningful line.
fn label_from(segment: &str) -> String {
    let lines: Vec<&str> = segment
        .lines()
        .map(str::trim)
        .filter(|l| (3..=160).contains(&l.chars().count()) && !GENERIC_LINE.is_match(l) && !l.contains("://"))
        .collect();
    let pick = lines
        .iter()
        .find(|l| YEAR.is_match(l))
        .or_else(|| lines.iter().find(|l| !TRACK_LINE.is_match(l)))
        .or(lines.last());
    pick.map(|l| truncate(l.trim_end_matches([':', '-', '→', '>', ' ']), 120)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_album_joins_the_discography_once() {
        let d = with_requested_album(None, "Prince Buster", Some("Ten Commandments Of Man")).unwrap();
        assert_eq!((d.artist.as_str(), d.albums.len()), ("Prince Buster", 1));
        let again = with_requested_album(Some(d), "Prince Buster", Some("ten commandments of man")).unwrap();
        assert_eq!(again.albums.len(), 1, "no duplicate when the title already exists");
        assert!(with_requested_album(None, "x", None).is_none());
    }

    #[test]
    fn label_skips_generic_lines() {
        let before = "Cock Sparrer\n1982 - Shock Troops [FLAC]\nDescargar:\nMEGA";
        assert_eq!(label_from(before), "1982 - Shock Troops [FLAC]");

        let seg = "02- Running Riot In '84 (1984)\n01- Run with the blind\n11- Sun Says\nDescargar:";
        assert_eq!(label_from(seg), "02- Running Riot In '84 (1984)");

        assert_eq!(label_from("Shock Troops\n01- Out on an island\n02- Take 'em all"), "Shock Troops");
    }

    #[test]
    fn before_text_drops_open_tag() {
        assert_eq!(before_text("<p>Shock Troops</p><a href=\""), "Shock Troops");
        assert_eq!(before_text("ne-height: 19px;\">12. Boston<br/>"), "12. Boston");
    }

    #[test]
    fn extracts_candidates_with_context() {
        let searcher = Searcher::new(
            Http::new(reqwest::Client::new(), Default::default()),
            BlogStore::load(PathBuf::from("/nonexistent")),
        );
        let page = Page {
            url: "https://x.blogspot.com/p.html".into(),
            title: "Cock Sparrer - Discografía".into(),
            html: r#"<p>1977 - Cock Sparrer (MP3 320)</p><a href="https://mega.nz/#!7rpGSIhS!91sAxUSMR8dWN47rP6yq78O1CeYECo5Xiy07TCpfb-w">Descargar</a>
                     <p>1982 - Shock Troops [FLAC]</p><a href="https://www.mediafire.com/file/abcdefghijk/x.rar">Descargar</a>"#
                .into(),
        };
        let c = searcher.extract(&page, &tokens("cock sparrer"));
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].label, "1977 - Cock Sparrer (MP3 320)");
        assert_eq!(c[1].label, "1982 - Shock Troops [FLAC]");
        assert!(!c[1].context.contains("MP3"), "context leaked from previous link: {}", c[1].context);

        assert!(searcher.extract(&page, &tokens("ramones")).is_empty());

        // A post about another band that only covers the artist in its tracklist.
        let other = Page {
            url: "https://x.blogspot.com/dbd.html".into(),
            title: "Death Before Dishonor - Count Me In".into(),
            html: r#"<p>Count Me In (2007)</p><p>13. Boston Belongs To Me (Cock Sparrer Cover)</p>
                     <a href="https://www.mediafire.com/file/abcdefghijk/x.rar">x</a>
                     <p>VA - Oi! Tribute to Cock Sparrer (2001)</p><a href="https://mega.nz/#!7rpGSIhS!91sAxUSMR8dWN47rP6yq78O1CeYECo5Xiy07TCpfb-w">x</a>"#
                .into(),
        };
        let c = searcher.extract(&other, &tokens("cock sparrer"));
        assert_eq!(c.len(), 1);
        assert!(c[0].label.contains("Tribute"));
    }
}
