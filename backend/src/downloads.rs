//! Background download queue with progress reporting and cancellation.
//!
//! The job list is saved to `downloads.json` next to the settings file, so the
//! history survives restarts; jobs cut short by a shutdown come back marked as
//! interrupted, ready to retry.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

use crate::hosts::{self, PlannedFile, mega::CtrDecryptor};
use crate::http::Http;
use crate::links::ParsedLink;
use crate::models::Host;
use crate::torrent_client::TorrentClient;
use crate::util::sanitize_filename;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Done,
    Error,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub url: String,
    pub name: String,
    pub status: Status,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub files_total: usize,
    pub files_done: usize,
    pub current_file: String,
    pub path: String,
    /// Folder this job downloads into (chosen per download or the default).
    pub dest: String,
    pub error: Option<String>,
    pub created_at: u64,
    /// When it stopped (done, failed or cancelled).
    #[serde(default)]
    pub finished_at: Option<u64>,
    /// MusicBrainz release-group id, so the UI can show the album art.
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn is_active(s: Status) -> bool {
    matches!(s, Status::Queued | Status::Running)
}

pub struct Manager {
    client: Http,
    torrents: Arc<TorrentClient>,
    dir: Mutex<PathBuf>,
    settings_path: PathBuf,
    history_path: PathBuf,
    jobs: Mutex<HashMap<String, Job>>,
    slots: Arc<Semaphore>,
}

impl Manager {
    /// `default_dir` is used unless `settings_path` holds a folder chosen earlier.
    pub fn new(client: Http, torrents: Arc<TorrentClient>, default_dir: PathBuf, settings_path: PathBuf) -> Self {
        let saved = std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["download_dir"].as_str().map(PathBuf::from))
            .filter(|p| p.is_dir() && !inside_app(p));
        let history_path = settings_path.with_file_name("downloads.json");
        let jobs = load_history(&history_path);
        Self {
            client,
            torrents,
            dir: Mutex::new(saved.unwrap_or(default_dir)),
            settings_path,
            history_path,
            jobs: Mutex::new(jobs),
            slots: Arc::new(Semaphore::new(2)),
        }
    }

    /// Writes the job list atomically (temp file + rename).
    fn save_history(&self) {
        let jobs = self.list();
        let write = || -> Result<()> {
            if let Some(parent) = self.history_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = self.history_path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&jobs)?)?;
            std::fs::rename(&tmp, &self.history_path)?;
            Ok(())
        };
        if let Err(e) = write() {
            tracing::warn!("no se pudo guardar el historial de descargas: {e:#}");
        }
    }

    /// Forgets every finished job (done, failed or cancelled).
    pub fn clear_finished(&self) -> usize {
        let removed = {
            let mut jobs = self.jobs.lock().unwrap();
            let before = jobs.len();
            jobs.retain(|_, j| is_active(j.status));
            before - jobs.len()
        };
        self.save_history();
        removed
    }

    /// Opens the default download folder in the desktop file manager.
    pub fn open_dir(&self) -> Result<()> {
        let dir = self.dir();
        std::fs::create_dir_all(&dir)?;
        open_in_file_manager(&dir)
    }

    pub fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap().clone()
    }

    /// Validates (creating it if needed) and persists the default folder.
    pub fn set_dir(&self, dir: &Path) -> Result<PathBuf> {
        let dir = writable_dir(dir)?;
        let body = serde_json::json!({ "download_dir": dir });
        if let Some(parent) = self.settings_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.settings_path, serde_json::to_string_pretty(&body)?)?;
        *self.dir.lock().unwrap() = dir.clone();
        Ok(dir)
    }

    /// Opens the job's folder in the desktop file manager.
    pub fn open_folder(&self, id: &str) -> Result<()> {
        let job = self.jobs.lock().unwrap().get(id).cloned().context("descarga desconocida")?;
        let path = [PathBuf::from(&job.path), PathBuf::from(&job.dest)]
            .into_iter()
            .find(|p| p.is_dir())
            .context("la carpeta ya no existe")?;
        open_in_file_manager(&path)
    }

    pub fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.jobs.lock().unwrap().values().cloned().collect();
        jobs.sort_by_key(|j| std::cmp::Reverse(j.created_at));
        jobs
    }

    /// Cancels a running job, or forgets a finished one.
    pub fn remove(&self, id: &str) -> bool {
        let forgot = {
            let mut jobs = self.jobs.lock().unwrap();
            match jobs.get(id).map(|j| j.status) {
                Some(Status::Queued | Status::Running) => {
                    jobs[id].cancel.store(true, Ordering::Relaxed);
                    return true;
                }
                Some(_) => jobs.remove(id).is_some(),
                None => false,
            }
        };
        if forgot {
            self.save_history();
        }
        forgot
    }

    pub fn start(
        self: &Arc<Self>,
        link: ParsedLink,
        name_hint: Option<String>,
        dest: Option<PathBuf>,
        cover: Option<String>,
    ) -> Result<Job> {
        let dest = match dest {
            Some(d) => writable_dir(&d)?,
            None => self.dir(),
        };
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: link.canonical(),
            name: name_hint.unwrap_or_else(|| link.canonical()),
            status: Status::Queued,
            bytes_total: 0,
            bytes_done: 0,
            files_total: 0,
            files_done: 0,
            current_file: String::new(),
            path: String::new(),
            dest: dest.display().to_string(),
            error: None,
            created_at: now(),
            finished_at: None,
            cover: cover.filter(|c| !c.trim().is_empty()),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        self.jobs.lock().unwrap().insert(job.id.clone(), job.clone());
        self.save_history();

        let (me, id) = (self.clone(), job.id.clone());
        tokio::spawn(async move {
            let result = if link.host == Host::Torrent {
                // Torrents wait on peers, not bandwidth: they don't take an HTTP slot.
                me.update(&id, |j| j.status = Status::Running);
                me.run_torrent(&id, &link).await
            } else {
                let _slot = me.slots.clone().acquire_owned().await;
                me.update(&id, |j| j.status = Status::Running);
                me.run(&id, &link).await
            };
            me.update(&id, |j| {
                j.finished_at = Some(now());
                match result {
                    Ok(()) => j.status = Status::Done,
                    Err(_) if j.cancel.load(Ordering::Relaxed) => j.status = Status::Cancelled,
                    Err(e) => {
                        j.status = Status::Error;
                        j.error = Some(format!("{e:#}"));
                    }
                }
            });
            me.save_history();
        });
        Ok(job)
    }

    fn dest_of(&self, id: &str) -> PathBuf {
        self.jobs.lock().unwrap().get(id).map(|j| PathBuf::from(&j.dest)).unwrap_or_else(|| self.dir())
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut Job)) {
        if let Some(j) = self.jobs.lock().unwrap().get_mut(id) {
            f(j);
        }
    }

    fn cancelled(&self, id: &str) -> bool {
        self.jobs.lock().unwrap().get(id).is_none_or(|j| j.cancel.load(Ordering::Relaxed))
    }

    async fn run_torrent(&self, id: &str, link: &ParsedLink) -> Result<()> {
        let name = self.jobs.lock().unwrap().get(id).map(|j| j.name.clone()).unwrap_or_default();
        let folder =
            if name.is_empty() || name == link.canonical() { link.id.clone() } else { sanitize_filename(&name) };
        let output = self.dest_of(id).join(folder);
        self.update(id, |j| {
            j.path = output.display().to_string();
            j.current_file = "Buscando pares…".into();
        });
        let handle = self.torrents.start(&link.canonical(), output).await?;

        let started = std::time::Instant::now();
        let result = loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if self.cancelled(id) {
                break Err(anyhow::anyhow!("cancelado"));
            }
            let stats = handle.stats();
            if let Some(e) = &stats.error {
                break Err(anyhow::anyhow!("{e}"));
            }
            let speed = stats.live.as_ref().map(|l| l.download_speed.to_string()).unwrap_or_default();
            self.update(id, |j| {
                j.bytes_total = stats.total_bytes;
                j.bytes_done = stats.progress_bytes;
                j.files_total = stats.file_progress.len();
                j.current_file = if stats.total_bytes == 0 {
                    "Buscando pares…".into()
                } else if speed.is_empty() {
                    String::new()
                } else {
                    speed.clone()
                };
            });
            if stats.finished {
                self.update(id, |j| j.files_done = j.files_total);
                break Ok(());
            }
            if stats.total_bytes == 0 && started.elapsed() > Duration::from_secs(180) {
                break Err(anyhow::anyhow!("ningún par respondió en 3 minutos"));
            }
        };
        // Stop seeding once done (or on failure); downloaded files stay on disk.
        self.torrents.stop(&handle).await;
        self.update(id, |j| j.current_file.clear());
        result
    }

    async fn run(&self, id: &str, link: &ParsedLink) -> Result<()> {
        let plan = hosts::plan(&self.client, link).await?;
        let dest = self.dest_of(id);
        let base = if plan.is_folder { dest.join(sanitize_filename(&plan.name)) } else { dest };
        self.update(id, |j| {
            // Keep the album label the UI sent; fall back to the host's name.
            if j.name == j.url {
                j.name = plan.name.clone();
            }
            j.files_total = plan.files.len();
            j.bytes_total = plan.files.iter().map(|f| f.size).sum();
            j.path = base.display().to_string();
        });

        for file in &plan.files {
            if self.cancelled(id) {
                bail!("cancelado");
            }
            let dest = safe_join(&base, &file.path);
            self.update(id, |j| j.current_file = file.path.clone());
            if tokio::fs::metadata(&dest).await.is_ok_and(|m| m.len() == file.size && file.size > 0) {
                // Already downloaded by an earlier run.
                self.update(id, |j| {
                    j.bytes_done += file.size;
                    j.files_done += 1;
                });
                continue;
            }
            self.download_file(id, file, &dest).await.with_context(|| format!("al descargar «{}»", file.path))?;
            self.update(id, |j| j.files_done += 1);
        }
        self.update(id, |j| j.current_file.clear());
        Ok(())
    }

    async fn download_file(&self, id: &str, file: &PlannedFile, dest: &Path) -> Result<()> {
        let (url, key) = hosts::resolve(&self.client, &file.source).await?;
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut part = dest.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);

        let resp = self.client.get(&url).timeout(Duration::from_secs(6 * 3600)).send().await?.error_for_status()?;
        let ct = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
        if key.is_none() && ct.starts_with("text/html") {
            bail!("el servidor devolvió una página en lugar del archivo");
        }

        let mut out = tokio::fs::File::create(&part).await?;
        let mut decryptor = key.map(CtrDecryptor::new);
        let mut stream = resp.bytes_stream();
        let mut written = 0u64;
        while let Some(chunk) = stream.next().await {
            if self.cancelled(id) {
                drop(out);
                let _ = tokio::fs::remove_file(&part).await;
                bail!("cancelado");
            }
            let mut buf = chunk?.to_vec();
            if let Some(d) = decryptor.as_mut() {
                d.apply(&mut buf);
            }
            out.write_all(&buf).await?;
            written += buf.len() as u64;
            self.update(id, |j| j.bytes_done += buf.len() as u64);
        }
        out.flush().await?;
        drop(out);
        if file.size > 0 && written != file.size {
            bail!("descarga incompleta ({written} de {} bytes)", file.size);
        }
        tokio::fs::rename(&part, dest).await?;
        Ok(())
    }
}

/// Loads the saved job list. Jobs that were still running when the app
/// stopped are marked as interrupted so they can be retried.
fn load_history(path: &Path) -> HashMap<String, Job> {
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    let jobs: Vec<Job> = serde_json::from_str(&text).unwrap_or_else(|e| {
        tracing::warn!("historial de descargas ilegible ({e}); se empieza vacío");
        vec![]
    });
    jobs.into_iter()
        .map(|mut j| {
            if is_active(j.status) {
                j.status = Status::Error;
                j.error = Some("Interrumpida al cerrar Domu".into());
                j.finished_at = Some(now());
            }
            (j.id.clone(), j)
        })
        .collect()
}

/// The project folder (the backend runs from `<project>/backend`).
fn app_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?.canonicalize().ok()?;
    Some(if cwd.ends_with("backend") { cwd.parent()?.to_path_buf() } else { cwd })
}

/// Downloads must live outside the app folder so it stays light.
fn inside_app(dir: &Path) -> bool {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    app_root().is_some_and(|root| dir.starts_with(root))
}

/// `~/Música/Domu` (or Music, Descargas, Downloads), never inside the app.
///
/// The app used to be called DownloadMusic: an existing `…/DownloadMusic`
/// folder is renamed once so earlier downloads stay where the app looks.
pub fn default_download_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let Some(home) = home else { return std::env::temp_dir().join("Domu") };
    let base =
        ["Música", "Music", "Descargas", "Downloads"].iter().map(|n| home.join(n)).find(|p| p.is_dir()).unwrap_or(home);
    let dir = base.join("Domu");
    let legacy = base.join("DownloadMusic");
    if !dir.exists() && legacy.is_dir() {
        match std::fs::rename(&legacy, &dir) {
            Ok(()) => tracing::info!("carpeta {} renombrada a {}", legacy.display(), dir.display()),
            Err(e) => tracing::warn!("no se pudo renombrar {}: {e}", legacy.display()),
        }
    }
    dir
}

/// Creates `dir` if needed and checks we can write there.
fn writable_dir(dir: &Path) -> Result<PathBuf> {
    if !dir.is_absolute() {
        bail!("la ruta debe ser absoluta");
    }
    if inside_app(dir) {
        bail!("elige una carpeta fuera de la carpeta del programa");
    }
    std::fs::create_dir_all(dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    let dir = dir.canonicalize()?;
    let probe = dir.join(".domu-write-test");
    std::fs::write(&probe, b"").with_context(|| format!("sin permiso de escritura en {}", dir.display()))?;
    let _ = std::fs::remove_file(probe);
    Ok(dir)
}

fn open_in_file_manager(path: &Path) -> Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("no se pudo ejecutar {opener}"))?;
    Ok(())
}

/// Joins a remote relative path under `base`, sanitizing every component so a
/// hostile name like `../../x` cannot escape the download directory.
fn safe_join(base: &Path, rel: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for comp in Path::new(rel).components() {
        if let Component::Normal(c) = comp {
            out.push(sanitize_filename(&c.to_string_lossy()));
        }
    }
    if out == base { out.join("descarga") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_stays_inside() {
        let base = Path::new("/d");
        assert_eq!(safe_join(base, "../../etc/passwd"), PathBuf::from("/d/etc/passwd"));
        assert_eq!(safe_join(base, "Disco 1/01 - Intro.flac"), PathBuf::from("/d/Disco 1/01 - Intro.flac"));
        assert_eq!(safe_join(base, ".."), PathBuf::from("/d/descarga"));
    }
}
