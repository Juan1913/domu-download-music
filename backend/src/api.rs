//! HTTP API: routes, handlers and the Host-header guard.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures::Stream;
use serde::Deserialize;
use serde_json::json;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use tower_http::services::{ServeDir, ServeFile};

use crate::downloads::Manager;
use crate::genres::{GenreDef, Genres};
use crate::models::{Host, LinkInfo};
use crate::search::Searcher;
use crate::torrent_client::TorrentClient;
use crate::{fsbrowse, hosts, links, quality};

#[derive(Clone)]
pub struct AppState {
    pub genres: Arc<Genres>,
    pub searcher: Arc<Searcher>,
    pub downloads: Arc<Manager>,
    pub torrents: Arc<TorrentClient>,
}

/// Host names the API answers to. Anything else is refused, which blocks DNS
/// rebinding: a hostile page whose domain resolves to 127.0.0.1 still sends
/// its own name in the Host header.
#[derive(Clone, Debug, Default)]
pub struct HostPolicy {
    pub extra: Vec<String>,
}

impl HostPolicy {
    pub fn from_env() -> Self {
        let extra = std::env::var("ALLOWED_HOSTS")
            .unwrap_or_default()
            .split(',')
            .map(|h| h.trim().to_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        Self { extra }
    }

    pub fn allows(&self, host_header: &str) -> bool {
        let h = host_header.trim().to_lowercase();
        let name = if h.starts_with('[') {
            h.split_inclusive(']').next().unwrap_or("")
        } else {
            h.split(':').next().unwrap_or("")
        };
        matches!(name, "localhost" | "127.0.0.1" | "[::1]") || self.extra.iter().any(|e| e == name)
    }
}

async fn host_guard(State(policy): State<Arc<HostPolicy>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !policy.allows(host) {
        tracing::warn!("petición rechazada para Host '{host}'");
        let msg = "Host no permitido. Si accedes desde otra máquina, añádelo a ALLOWED_HOSTS.";
        return (StatusCode::FORBIDDEN, Json(json!({"error": msg}))).into_response();
    }
    next.run(req).await
}

/// All routes; `static_dir` serves the built frontend (SPA fallback).
pub fn router(state: AppState, static_dir: Option<PathBuf>, policy: HostPolicy) -> Router {
    let mut app = Router::new()
        .route("/api/health", get(|| async { Json(json!({"ok": true})) }))
        .route("/api/search", get(search))
        .route("/api/check", post(check))
        .route("/api/probe", post(probe))
        .route("/api/downloads", get(list_downloads).post(start_download))
        .route("/api/downloads/clear", post(clear_downloads))
        .route("/api/downloads/{id}", delete(remove_download))
        .route("/api/downloads/{id}/open", post(open_download_folder))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/settings/open-dir", post(open_download_dir))
        .route("/api/genres", get(list_genres).post(save_genre))
        .route("/api/genres/block", post(block_artist))
        .route("/api/art", get(album_art))
        .route("/api/genres/{id}", delete(delete_genre))
        .route("/api/genres/{id}/explore", get(explore_genre))
        .route("/api/fs", get(list_dirs))
        .route("/api/fs/mkdir", post(make_dir))
        .with_state(state);
    if let Some(dir) = static_dir {
        app = app.fallback_service(ServeDir::new(&dir).not_found_service(ServeFile::new(dir.join("index.html"))));
    }
    app.layer(middleware::from_fn_with_state(Arc::new(policy), host_guard))
}

fn bad_request(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg}))).into_response()
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    /// "0" disables the deep search (discography, per-album queries…).
    deep: Option<String>,
    /// A specific album to look for (added to the discography if missing).
    album: Option<String>,
}

/// Streams search progress and verified results as Server-Sent Events.
async fn search(
    State(st): State<AppState>,
    Query(p): Query<SearchParams>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let deep = p.deep.as_deref() != Some("0");
    tokio::spawn(st.searcher.clone().run(p.q, deep, p.album, tx));
    let stream = ReceiverStream::new(rx).map(|ev| Ok(Event::default().json_data(ev).unwrap_or_default()));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct LinkBody {
    url: String,
    name: Option<String>,
    /// Destination folder for this download; the default one when absent.
    dest: Option<String>,
    /// Album art id shown next to the download.
    cover: Option<String>,
}

/// Verifies a single pasted link.
async fn check(State(st): State<AppState>, Json(b): Json<LinkBody>) -> Response {
    let Some(link) = links::parse_link(&b.url) else {
        return bad_request("enlace no reconocido (MEGA, MediaFire o Pixeldrain)");
    };
    match st.searcher.check_cached(&link).await {
        Ok(info) => {
            let q = quality::detect(&info, "", "");
            Json(json!({"valid": true, "url": link.canonical(), "host": link.host, "kind": link.kind, "info": info, "quality": q}))
                .into_response()
        }
        Err(e) => Json(json!({"valid": false, "url": link.canonical(), "error": e})).into_response(),
    }
}

/// Reads the exact audio parameters of a link, downloading its first audio
/// file when needed (RAR archives).
async fn probe(State(st): State<AppState>, Json(b): Json<LinkBody>) -> Response {
    let Some(link) = links::parse_link(&b.url) else { return bad_request("enlace no reconocido") };
    if link.host == Host::Torrent {
        // For torrents the file list (from peers) is what reveals the quality.
        return match st.torrents.files(&link.canonical()).await {
            Ok((name, files)) => {
                let info =
                    LinkInfo { name, size: files.iter().map(|f| f.size).sum(), files, inner: vec![], audio: None };
                let q = quality::detect(&info, "", "");
                Json(json!({"quality": q, "files": info.files, "size": info.size})).into_response()
            }
            Err(e) => bad_request(&format!("{e:#}")),
        };
    }
    let probe = hosts::probe_audio(st.searcher.http(), &link);
    match tokio::time::timeout(std::time::Duration::from_secs(180), probe).await {
        Ok(Ok(audio)) => {
            st.searcher.remember_audio(&link, &audio);
            Json(json!({"audio": audio, "quality": quality::from_audio(&audio)})).into_response()
        }
        Ok(Err(e)) => bad_request(&format!("{e:#}")),
        Err(_) => bad_request("el análisis tardó demasiado"),
    }
}

async fn list_downloads(State(st): State<AppState>) -> impl IntoResponse {
    Json(st.downloads.list())
}

async fn start_download(State(st): State<AppState>, Json(b): Json<LinkBody>) -> Response {
    let Some(link) = links::parse_link(&b.url) else { return bad_request("enlace no reconocido") };
    if let Err(e) = st.searcher.check_cached(&link).await {
        return bad_request(&format!("el enlace no está disponible: {e}"));
    }
    match st.downloads.start(link, b.name, b.dest.map(PathBuf::from), b.cover) {
        Ok(job) => Json(job).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

async fn remove_download(State(st): State<AppState>, Path(id): Path<String>) -> StatusCode {
    if st.downloads.remove(&id) { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND }
}

async fn open_download_folder(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    match st.downloads.open_folder(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

async fn get_settings(State(st): State<AppState>) -> impl IntoResponse {
    Json(json!({ "download_dir": st.downloads.dir() }))
}

#[derive(Deserialize)]
struct SettingsBody {
    download_dir: String,
}

async fn put_settings(State(st): State<AppState>, Json(b): Json<SettingsBody>) -> Response {
    let dl = st.downloads.clone();
    let result = tokio::task::spawn_blocking(move || dl.set_dir(std::path::Path::new(&b.download_dir))).await;
    match result.unwrap_or_else(|e| Err(e.into())) {
        Ok(dir) => Json(json!({ "download_dir": dir })).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct FsQuery {
    path: Option<String>,
}

async fn list_dirs(State(st): State<AppState>, Query(q): Query<FsQuery>) -> Response {
    let path = q.path.map(PathBuf::from).unwrap_or_else(|| st.downloads.dir());
    let result = tokio::task::spawn_blocking(move || fsbrowse::list(&path)).await;
    match result.unwrap_or_else(|e| Err(e.into())) {
        Ok(listing) => Json(listing).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct MkdirBody {
    parent: String,
    name: String,
}

async fn make_dir(Json(b): Json<MkdirBody>) -> Response {
    let result = tokio::task::spawn_blocking(move || fsbrowse::mkdir(std::path::Path::new(&b.parent), &b.name)).await;
    match result.unwrap_or_else(|e| Err(e.into())) {
        Ok(path) => Json(json!({ "path": path })).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

async fn clear_downloads(State(st): State<AppState>) -> impl IntoResponse {
    let dl = st.downloads.clone();
    let removed = tokio::task::spawn_blocking(move || dl.clear_finished()).await.unwrap_or(0);
    Json(json!({ "removed": removed }))
}

async fn open_download_dir(State(st): State<AppState>) -> Response {
    match st.downloads.open_dir() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

async fn list_genres(State(st): State<AppState>) -> impl IntoResponse {
    Json(json!({ "genres": st.genres.list(), "blocked": st.genres.blocked() }))
}

async fn save_genre(State(st): State<AppState>, Json(def): Json<GenreDef>) -> Response {
    let g = st.genres.clone();
    match tokio::task::spawn_blocking(move || g.upsert(def)).await.unwrap_or_else(|e| Err(e.into())) {
        Ok(def) => Json(def).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

async fn delete_genre(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let g = st.genres.clone();
    match tokio::task::spawn_blocking(move || g.delete(&id)).await.unwrap_or_else(|e| Err(e.into())) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error": "solo se pueden borrar géneros creados por ti"})))
            .into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct BlockBody {
    artist: String,
    blocked: bool,
}

async fn block_artist(State(st): State<AppState>, Json(b): Json<BlockBody>) -> Response {
    let g = st.genres.clone();
    match tokio::task::spawn_blocking(move || g.block(&b.artist, b.blocked)).await.unwrap_or_else(|e| Err(e.into())) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}

/// Streams progress while Discogs is queried, then the albums (SSE).
async fn explore_genre(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let (tx, rx) = tokio::sync::mpsc::channel::<serde_json::Value>(32);
    tokio::spawn(async move {
        let progress = {
            let tx = tx.clone();
            move |m: &str| {
                let _ = tx.try_send(json!({"type": "status", "message": m}));
            }
        };
        let event = match st.genres.explore(&id, progress).await {
            Ok(result) => json!({"type": "result", "result": result}),
            Err(e) => json!({"type": "error", "message": format!("{e:#}")}),
        };
        let _ = tx.send(event).await;
    });
    let stream = ReceiverStream::new(rx).map(|ev| Ok(Event::default().json_data(ev).unwrap_or_default()));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct ArtQuery {
    artist: String,
    album: String,
}

async fn album_art(State(st): State<AppState>, Query(q): Query<ArtQuery>) -> impl IntoResponse {
    Json(json!({ "url": st.genres.art(&q.artist, &q.album).await }))
}
