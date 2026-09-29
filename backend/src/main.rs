mod downloads;
mod engines;
mod fsbrowse;
mod hosts;
mod links;
mod models;
mod musicbrainz;
mod peek;
mod quality;
mod search;
mod torrent_client;
mod torrents;
mod util;

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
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
use crate::models::{Host, LinkInfo};
use crate::search::{BlogStore, Searcher};
use crate::torrent_client::TorrentClient;

const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

#[derive(Clone)]
struct AppState {
    searcher: Arc<Searcher>,
    downloads: Arc<Manager>,
    torrents: Arc<TorrentClient>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Optional backend/.env with SEARXNG_URL, BRAVE_API_KEY, etc.
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "downloadmusic=info".into()))
        .init();

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .cookie_store(true)
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(10))
        .default_headers({
            let mut h = reqwest::header::HeaderMap::new();
            h.insert(reqwest::header::ACCEPT_LANGUAGE, "es-ES,es;q=0.9,en;q=0.8".parse()?);
            h
        })
        .build()?;

    let data_dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()));
    let download_dir = match std::env::var("DOWNLOAD_DIR") {
        Ok(d) if !d.trim().is_empty() => PathBuf::from(d),
        _ => downloads::default_download_dir(),
    };
    std::fs::create_dir_all(&download_dir)?;

    let download_dir = download_dir.canonicalize()?;
    let torrents = Arc::new(TorrentClient::new(download_dir.clone()));
    let state = AppState {
        searcher: Arc::new(Searcher::new(client.clone(), BlogStore::load(data_dir.join("blogs.txt")))),
        downloads: Arc::new(Manager::new(client, torrents.clone(), download_dir, data_dir.join("settings.json"))),
        torrents,
    };

    let static_dir = PathBuf::from(std::env::var("STATIC_DIR").unwrap_or_else(|_| "../frontend/dist".into()));
    let spa = ServeDir::new(&static_dir).not_found_service(ServeFile::new(static_dir.join("index.html")));

    let app = Router::new()
        .route("/api/health", get(|| async { Json(json!({"ok": true})) }))
        .route("/api/search", get(search))
        .route("/api/check", post(check))
        .route("/api/probe", post(probe))
        .route("/api/downloads", get(list_downloads).post(start_download))
        .route("/api/downloads/{id}", delete(remove_download))
        .route("/api/downloads/{id}/open", post(open_download_folder))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/fs", get(list_dirs))
        .route("/api/fs/mkdir", post(make_dir))
        .fallback_service(spa)
        .with_state(state.clone());

    // Localhost only by default: the API can browse folders and write files.
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let addr = format!("{host}:{}", std::env::var("PORT").unwrap_or_else(|_| "8787".into()));
    tracing::info!("escuchando en http://{addr}  ·  descargas en {}", state.downloads.dir().display());
    tracing::info!("buscadores web: {}", state.searcher.engines_description());
    axum::serve(tokio::net::TcpListener::bind(&addr).await?, app).await?;
    Ok(())
}

fn bad_request(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg}))).into_response()
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    /// "0" disables the deep search (discography, per-album queries…).
    deep: Option<String>,
}

/// Streams search progress and verified results as Server-Sent Events.
async fn search(
    State(st): State<AppState>,
    Query(p): Query<SearchParams>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let deep = p.deep.as_deref() != Some("0");
    tokio::spawn(st.searcher.clone().run(p.q, deep, tx));
    let stream = ReceiverStream::new(rx).map(|ev| Ok(Event::default().json_data(ev).unwrap_or_default()));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct LinkBody {
    url: String,
    name: Option<String>,
    /// Destination folder for this download; the default one when absent.
    dest: Option<String>,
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
    match st.downloads.start(link, b.name, b.dest.map(PathBuf::from)) {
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
    match st.downloads.set_dir(std::path::Path::new(&b.download_dir)) {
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
    match fsbrowse::list(&path) {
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
    match fsbrowse::mkdir(std::path::Path::new(&b.parent), &b.name) {
        Ok(path) => Json(json!({ "path": path })).into_response(),
        Err(e) => bad_request(&format!("{e:#}")),
    }
}
