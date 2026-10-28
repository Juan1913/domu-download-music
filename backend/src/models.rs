use serde::{Deserialize, Serialize};

pub use crate::peek::AudioInfo;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    Mega,
    Mediafire,
    Pixeldrain,
    Torrent,
    Gdrive,
    Archive,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    File,
    Folder,
}

#[derive(Clone, Debug, Serialize)]
pub struct RemoteFile {
    pub name: String,
    pub size: u64,
}

/// Metadata returned by a host once a link has been verified as downloadable.
#[derive(Clone, Debug, Serialize)]
pub struct LinkInfo {
    pub name: String,
    pub size: u64,
    /// Files of a folder link (empty for single-file links).
    pub files: Vec<RemoteFile>,
    /// Entry names read from the head of an archive (ZIP/RAR).
    pub inner: Vec<String>,
    /// Codec parameters read from the first audio stream, when reachable.
    pub audio: Option<AudioInfo>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Lossless,
    Lossy,
    Unknown,
}

/// Where the quality verdict came from, from most to least reliable.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QualitySource {
    Stream,
    Files,
    Filename,
    Page,
    Size,
    None,
}

#[derive(Clone, Debug, Serialize)]
pub struct Quality {
    pub tier: Tier,
    pub format: Option<String>,
    pub bitrate: Option<u32>,
    pub vbr: bool,
    pub bits: Option<u8>,
    pub sample_rate: Option<u32>,
    pub source: QualitySource,
}

impl Quality {
    pub fn new(tier: Tier, format: Option<String>, bitrate: Option<u32>, source: QualitySource) -> Self {
        Self { tier, format, bitrate, vbr: false, bits: None, sample_rate: None, source }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchResult {
    pub id: String,
    pub host: Host,
    pub kind: LinkKind,
    pub url: String,
    pub name: String,
    pub album: String,
    pub size: u64,
    pub file_count: usize,
    pub files: Vec<RemoteFile>,
    pub quality: Quality,
    pub page_url: String,
    pub page_title: String,
    pub score: i32,
    /// Torrent swarm size (None for file hosts).
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    /// Discography album this result was matched to.
    pub album_match: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SearchEvent {
    Status { message: String },
    Warning { message: String },
    Discography { discography: crate::musicbrainz::Discography },
    Progress(Progress),
    Result { result: Box<SearchResult> },
    Done(Progress),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Progress {
    pub pages_total: usize,
    pub pages_done: usize,
    pub links_found: usize,
    pub links_checked: usize,
    pub links_valid: usize,
    pub links_dead: usize,
}
