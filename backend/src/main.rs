mod api;
mod downloads;
mod engines;
mod fsbrowse;
mod genres;
mod hosts;
mod http;
#[cfg(test)]
mod itests;
mod links;
mod models;
mod musicbrainz;
mod peek;
mod quality;
mod search;
mod torrent_client;
mod torrents;
mod util;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::api::{AppState, HostPolicy};
use crate::downloads::Manager;
use crate::http::{Endpoints, Http};
use crate::search::{BlogStore, Searcher};
use crate::torrent_client::TorrentClient;

const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Optional backend/.env with SEARXNG_URL, BRAVE_API_KEY, etc.
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt().with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "domu=info".into())).init();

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
    let http = Http::new(client, Endpoints::default());

    let data_dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()));
    let download_dir = match std::env::var("DOWNLOAD_DIR") {
        Ok(d) if !d.trim().is_empty() => PathBuf::from(d),
        _ => downloads::default_download_dir(),
    };
    std::fs::create_dir_all(&download_dir)?;
    let download_dir = download_dir.canonicalize()?;

    let torrents = Arc::new(TorrentClient::new(download_dir.clone()));
    let genres = Arc::new(genres::Genres::new(http.client().clone(), data_dir.clone()));
    let state = AppState {
        genres,
        searcher: Arc::new(Searcher::new(http.clone(), BlogStore::load(data_dir.join("blogs.txt")))),
        downloads: Arc::new(Manager::new(http, torrents.clone(), download_dir, data_dir.join("settings.json"))),
        torrents,
    };
    let static_dir = PathBuf::from(std::env::var("STATIC_DIR").unwrap_or_else(|_| "../frontend/dist".into()));
    let (dir, engines) = (state.downloads.dir(), state.searcher.engines_description());
    let app = api::router(state, Some(static_dir), HostPolicy::from_env());

    // Localhost only by default: the API can browse folders and write files.
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let addr = format!("{host}:{}", std::env::var("PORT").unwrap_or_else(|_| "8787".into()));
    tracing::info!("escuchando en http://{addr}, descargas en {}", dir.display());
    tracing::info!("buscadores web: {engines}");
    axum::serve(tokio::net::TcpListener::bind(&addr).await?, app).await?;
    Ok(())
}
