//! Host-agnostic entry points: verify a link, and expand it into downloadable files.

pub mod archive;
pub mod gdrive;
pub mod mediafire;
pub mod mega;
pub mod pixeldrain;

use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures::StreamExt;

use crate::http::Http;
use crate::links::ParsedLink;
use crate::models::{AudioInfo, Host, LinkInfo, LinkKind, RemoteFile};
use crate::{peek, quality, torrents};

const PEEK_BYTES: usize = 128 * 1024;
const MAX_PROBE_BYTES: usize = 40 * 1024 * 1024;

/// How to obtain the bytes of a single file once it is its turn to download.
#[derive(Clone, Debug)]
pub enum Source {
    MegaFile { id: String, key: String },
    MegaNode { folder: String, handle: String, key: mega::FileKey },
    Mediafire { quickkey: String },
    Direct { url: String },
}

type Resolved = (String, Option<mega::FileKey>);

#[derive(Clone, Debug)]
pub struct PlannedFile {
    /// Path relative to the job's output directory.
    pub path: String,
    pub size: u64,
    pub source: Source,
    /// Direct URL already obtained while planning; only used for verification,
    /// since these URLs expire and downloads always resolve afresh.
    prefetched: Option<Resolved>,
}

impl PlannedFile {
    fn new(path: String, size: u64, source: Source) -> Self {
        Self { path, size, source, prefetched: None }
    }
}

pub struct Plan {
    pub name: String,
    pub is_folder: bool,
    pub files: Vec<PlannedFile>,
}

fn mega_key(link: &ParsedLink) -> Result<&str> {
    link.key.as_deref().context("el enlace de MEGA no incluye la clave")
}

/// Lists every file behind a link. For single files this already verifies
/// that the host will serve it.
pub async fn plan(client: &Http, link: &ParsedLink) -> Result<Plan> {
    let (name, is_folder, files) = match (link.host, link.kind) {
        (Host::Mega, LinkKind::File) => {
            let key = mega_key(link)?;
            let (name, size, url, fk) = mega::check_file(client, &link.id, key).await?;
            let mut f =
                PlannedFile::new(name.clone(), size, Source::MegaFile { id: link.id.clone(), key: key.to_string() });
            f.prefetched = Some((url, Some(fk)));
            (name, false, vec![f])
        }
        (Host::Mega, LinkKind::Folder) => {
            let (name, files) = mega::list_folder(client, &link.id, mega_key(link)?).await?;
            let files = files
                .into_iter()
                .map(|f| {
                    let source = Source::MegaNode { folder: link.id.clone(), handle: f.handle, key: f.key };
                    PlannedFile::new(f.path, f.size, source)
                })
                .collect();
            (name, true, files)
        }
        (Host::Mediafire, _) => match mediafire::check_file(client, &link.id).await {
            Ok((name, size, url)) => {
                let mut f = PlannedFile::new(name.clone(), size, Source::Mediafire { quickkey: link.id.clone() });
                f.prefetched = Some((url, None));
                (name, false, vec![f])
            }
            // Legacy `mediafire.com/?key` links may point at folders.
            Err(e) => {
                let (name, files) = mediafire::list_folder(client, &link.id).await.map_err(|_| e)?;
                let files = files
                    .into_iter()
                    .map(|f| PlannedFile::new(f.path, f.size, Source::Mediafire { quickkey: f.quickkey }))
                    .collect();
                (name, true, files)
            }
        },
        (Host::Torrent, _) => bail!("los torrents se descargan con el cliente BitTorrent"),
        (Host::Gdrive, LinkKind::File) => {
            let (name, size, url) = gdrive::check_file(client, &link.id, link.key.as_deref()).await?;
            let mut f = PlannedFile::new(name.clone(), size, Source::Direct { url: url.clone() });
            f.prefetched = Some((url, None));
            (name, false, vec![f])
        }
        (Host::Gdrive, LinkKind::Folder) => {
            let (name, files) = gdrive::list_folder(client, &link.id, link.key.as_deref()).await?;
            // The listing is public even when its files aren't: probe one for real.
            let first = files.first().context("la carpeta de Google Drive está vacía")?;
            gdrive::check_file(client, &first.id, first.resource_key.as_deref()).await?;
            let files = files
                .into_iter()
                .map(|f| {
                    let url = gdrive::download_url(client, &f.id, f.resource_key.as_deref());
                    PlannedFile::new(f.path, 0, Source::Direct { url })
                })
                .collect();
            (name, true, files)
        }
        (Host::Archive, _) => {
            let item = archive::item(client, &link.id).await?;
            let set = link.key.as_deref().filter(|k| item.sets.contains(k)).unwrap_or(item.sets[0]);
            let files = item
                .files(set)
                .into_iter()
                .map(|f| {
                    let url = archive::download_url(client, &link.id, &f.name);
                    PlannedFile::new(f.name, f.size, Source::Direct { url })
                })
                .collect();
            (item.title, true, files)
        }
        (Host::Pixeldrain, LinkKind::File) => {
            let (name, size) = pixeldrain::check_file(client, &link.id).await?;
            let f = PlannedFile::new(
                name.clone(),
                size,
                Source::Direct { url: pixeldrain::download_url(client, &link.id) },
            );
            (name, false, vec![f])
        }
        (Host::Pixeldrain, LinkKind::Folder) => {
            let (name, files) = pixeldrain::list(client, &link.id).await?;
            let files = files
                .into_iter()
                .map(|f| {
                    PlannedFile::new(f.name, f.size, Source::Direct { url: pixeldrain::download_url(client, &f.id) })
                })
                .collect();
            (name, true, files)
        }
    };
    if files.is_empty() {
        bail!("no hay archivos que descargar");
    }
    Ok(Plan { name, is_folder, files })
}

/// Confirms that a link is live and downloadable, returning its metadata.
///
/// Besides the host's own checks, one representative file (the file itself,
/// or a folder's first archive/audio file) is resolved to a direct URL and its
/// first bytes are inspected. That both proves the host really serves it and
/// reveals the true audio quality.
pub async fn check(client: &Http, link: &ParsedLink) -> Result<LinkInfo> {
    if link.host == Host::Torrent {
        return check_torrent(client, link).await;
    }
    let plan = plan(client, link).await?;
    let mut info = LinkInfo {
        name: plan.name.clone(),
        size: plan.files.iter().map(|f| f.size).sum(),
        files: if plan.is_folder {
            plan.files.iter().map(|f| RemoteFile { name: f.path.clone(), size: f.size }).collect()
        } else {
            vec![]
        },
        inner: vec![],
        audio: None,
    };

    let resolved = sample_url(client, &plan).await?;
    // Peeking is best effort: a slow range request must not reject a live link.
    if let Ok(Some(p)) = tokio::time::timeout(Duration::from_secs(12), peek(client, &resolved)).await {
        info.inner = p.names;
        info.audio = p.audio;
    }
    Ok(info)
}

/// A torrent is available when a peer holding every piece answers.
async fn check_torrent(client: &Http, link: &ParsedLink) -> Result<LinkInfo> {
    let swarm = torrents::verify(client, std::slice::from_ref(&link.id)).await.remove(&link.id).unwrap_or_default();
    if swarm.seeds == 0 {
        bail!("ninguna semilla completa responde ahora mismo");
    }
    let magnet = link.canonical();
    let name = magnet
        .split('&')
        .find_map(|p| p.strip_prefix("dn="))
        .and_then(|n| urlencoding::decode(&n.replace('+', " ")).ok().map(|n| n.into_owned()))
        .unwrap_or_else(|| link.id.clone());
    Ok(LinkInfo { name, size: 0, files: vec![], inner: vec![], audio: None })
}

/// Downloads just the first audio file inside an archive to read its exact
/// codec parameters. Used on demand for RARs, whose compression can't be
/// decoded from the 128 KB peek.
pub async fn probe_audio(client: &Http, link: &ParsedLink) -> Result<AudioInfo> {
    let plan = plan(client, link).await?;
    let resolved = sample_url(client, &plan).await?;
    let p = peek(client, &resolved).await.context("no se pudo leer el inicio del archivo")?;
    if let Some(audio) = p.audio {
        return Ok(audio);
    }
    let end = p.first_audio_end.context("no hay ningún MP3 o FLAC legible dentro del archivo")?;
    if end > MAX_PROBE_BYTES {
        bail!("el primer archivo de audio ocupa {} MB, demasiado para analizarlo", end / (1024 * 1024));
    }
    let buf = fetch_range(client, &resolved, 0, end).await.context("no se pudo descargar el primer archivo")?;
    if buf.len() < end {
        bail!("descarga incompleta del primer archivo");
    }
    tokio::task::spawn_blocking(move || peek::extract_first_audio(&buf))
        .await?
        .context("no se pudo descomprimir el primer archivo de audio")
}

/// Direct URL of the file that represents the link best: the first audio
/// file, else the first archive, else whatever comes first.
async fn sample_url(client: &Http, plan: &Plan) -> Result<Resolved> {
    let sample = plan
        .files
        .iter()
        .find(|f| quality::is_audio(&f.path))
        .or_else(|| plan.files.iter().find(|f| quality::is_archive(&f.path)))
        .unwrap_or(&plan.files[0]);
    match &sample.prefetched {
        Some(r) => Ok(r.clone()),
        None => resolve(client, &sample.source).await,
    }
}

async fn peek(client: &Http, resolved: &Resolved) -> Option<peek::Peek> {
    let buf = fetch_range(client, resolved, 0, PEEK_BYTES).await?;
    let mut p = peek::inspect(&buf);
    // Embedded cover art can make the ID3 tag larger than the peek; read past it.
    if p.audio.is_none()
        && p.names.is_empty()
        && let Some(len) = peek::id3_len(&buf).filter(|l| *l >= buf.len())
    {
        p.audio = fetch_range(client, resolved, len as u64, 16 * 1024).await.and_then(|b| peek::audio(&b));
    }
    Some(p)
}

/// Fetches `len` bytes from `start`, decrypting MEGA data on the way.
async fn fetch_range(client: &Http, (url, key): &Resolved, start: u64, len: usize) -> Option<Vec<u8>> {
    let resp = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={start}-{}", start + len as u64 - 1))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if start > 0 && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return None;
    }
    let mut buf = Vec::with_capacity(len.min(PEEK_BYTES));
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk.ok()?);
        if buf.len() >= len {
            break;
        }
    }
    buf.truncate(len);
    if let Some(k) = key {
        mega::CtrDecryptor::at(*k, start).apply(&mut buf);
    }
    Some(buf)
}

/// Resolves a source to a direct URL plus the MEGA key if bytes must be decrypted.
pub async fn resolve(client: &Http, source: &Source) -> Result<Resolved> {
    Ok(match source {
        Source::MegaFile { id, key } => {
            let (_, _, url, fk) = mega::check_file(client, id, key).await?;
            (url, Some(fk))
        }
        Source::MegaNode { folder, handle, key } => {
            (mega::node_download_url(client, folder, handle).await?, Some(*key))
        }
        Source::Mediafire { quickkey } => (mediafire::direct_link(client, quickkey).await?, None),
        Source::Direct { url } => (url.clone(), None),
    })
}
