//! Embedded BitTorrent client (librqbit). The session is created lazily on
//! first use, so no ports are opened until a torrent is actually needed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use librqbit::api::TorrentIdOrHash;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session};
use tokio::sync::OnceCell;

use crate::models::RemoteFile;

type ManagedTorrentHandle = Arc<ManagedTorrent>;

const METADATA_TIMEOUT: Duration = Duration::from_secs(90);

pub struct TorrentClient {
    dir: PathBuf,
    session: OnceCell<Arc<Session>>,
}

impl TorrentClient {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, session: OnceCell::new() }
    }

    async fn session(&self) -> Result<&Arc<Session>> {
        self.session
            .get_or_try_init(|| async { Session::new(self.dir.clone()).await.context("no se pudo iniciar BitTorrent") })
            .await
    }

    /// Fetches the torrent's metadata from peers and lists its files without
    /// downloading any content.
    pub async fn files(&self, magnet: &str) -> Result<(String, Vec<RemoteFile>)> {
        let session = self.session().await?;
        let opts = AddTorrentOptions { list_only: true, ..Default::default() };
        let add = session.add_torrent(AddTorrent::from_url(magnet), Some(opts));
        let resp = tokio::time::timeout(METADATA_TIMEOUT, add)
            .await
            .context("ningún par respondió con la información del torrent")??;
        let AddTorrentResponse::ListOnly(list) = resp else { bail!("respuesta inesperada del cliente BitTorrent") };
        let name = list.info.name().map(|n| n.into_owned()).unwrap_or_default();
        let files = list
            .info
            .iter_file_details()
            .map(|f| RemoteFile { name: f.filename.to_vec().join("/"), size: f.len })
            .collect();
        Ok((name, files))
    }

    /// Starts downloading into `output`. Returns a handle for progress polling.
    pub async fn start(&self, magnet: &str, output: PathBuf) -> Result<ManagedTorrentHandle> {
        let session = self.session().await?;
        let opts = AddTorrentOptions {
            output_folder: Some(output.to_string_lossy().into_owned()),
            overwrite: true,
            ..Default::default()
        };
        match session.add_torrent(AddTorrent::from_url(magnet), Some(opts)).await? {
            AddTorrentResponse::Added(_, handle) | AddTorrentResponse::AlreadyManaged(_, handle) => Ok(handle),
            AddTorrentResponse::ListOnly(_) => bail!("respuesta inesperada del cliente BitTorrent"),
        }
    }

    /// Stops a torrent (no more seeding) while keeping the downloaded files.
    pub async fn stop(&self, handle: &ManagedTorrentHandle) {
        if let Some(session) = self.session.get()
            && let Err(e) = session.delete(TorrentIdOrHash::Id(handle.id()), false).await
        {
            tracing::warn!("no se pudo detener el torrent: {e:#}");
        }
    }
}
