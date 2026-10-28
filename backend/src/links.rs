//! Detects file-host links inside arbitrary HTML and normalizes them.

use std::sync::LazyLock;

use regex::Regex;

use crate::models::{Host, LinkKind};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParsedLink {
    pub host: Host,
    pub kind: LinkKind,
    pub id: String,
    pub key: Option<String>,
}

impl ParsedLink {
    pub fn canonical(&self) -> String {
        match (self.host, self.kind) {
            // For torrents `key` holds the full magnet (name + trackers).
            (Host::Torrent, _) => self.key.clone().unwrap_or_else(|| format!("magnet:?xt=urn:btih:{}", self.id)),
            (Host::Mega, k) => {
                let kind = if k == LinkKind::File { "file" } else { "folder" };
                match &self.key {
                    Some(key) => format!("https://mega.nz/{kind}/{}#{key}", self.id),
                    None => format!("https://mega.nz/{kind}/{}", self.id),
                }
            }
            (Host::Mediafire, LinkKind::File) => format!("https://www.mediafire.com/file/{}", self.id),
            (Host::Mediafire, LinkKind::Folder) => format!("https://www.mediafire.com/folder/{}", self.id),
            (Host::Pixeldrain, LinkKind::File) => format!("https://pixeldrain.com/u/{}", self.id),
            (Host::Pixeldrain, LinkKind::Folder) => format!("https://pixeldrain.com/l/{}", self.id),
            // `key` is Drive's resourcekey, required by older shared links.
            (Host::Gdrive, kind) => {
                let base = if kind == LinkKind::File {
                    format!("https://drive.google.com/file/d/{}/view", self.id)
                } else {
                    format!("https://drive.google.com/drive/folders/{}", self.id)
                };
                match &self.key {
                    Some(rk) => format!("{base}?resourcekey={rk}"),
                    None => base,
                }
            }
            // `key` picks the format set of an Internet Archive item: "flac" or "mp3".
            (Host::Archive, _) => match &self.key {
                Some(tier) => format!("https://archive.org/details/{}#{tier}", self.id),
                None => format!("https://archive.org/details/{}", self.id),
            },
        }
    }
}

static CANDIDATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)https?://(?:www\.)?(?:mega(?:\.co)?\.nz|mediafire\.com|pixeldrain\.com|drive\.google\.com|docs\.google\.com|drive\.usercontent\.google\.com|archive\.org)/[^\s"'<>\\)\]]+"#)
        .unwrap()
});

static MEGA_NEW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)mega(?:\.co)?\.nz/(file|folder)/([A-Za-z0-9_-]{8})(?:#([A-Za-z0-9_-]{16,}))?").unwrap()
});
static MEGA_OLD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)mega(?:\.co)?\.nz/#(F?)!([A-Za-z0-9_-]{8})(?:!([A-Za-z0-9_-]{16,}))?").unwrap());
static MF_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)mediafire\.com/(?:file|download|view|file_premium|download\.php)/?\??([a-z0-9]{10,20})\b").unwrap()
});
static MF_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)mediafire\.com/folder/([a-z0-9]{10,20})\b").unwrap());
static MF_LEGACY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)mediafire\.com/\?([a-z0-9]{10,20})\b").unwrap());
static PD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)pixeldrain\.com/(u|l|api/file|api/list)/([A-Za-z0-9]{6,12})\b").unwrap());

static GDRIVE_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:drive|docs)\.google\.com/(?:file/d/|open\?(?:[^#]*&)?id=|uc\?(?:[^#]*&)?id=)([A-Za-z0-9_-]{20,})|drive\.usercontent\.google\.com/download\?(?:[^#]*&)?id=([A-Za-z0-9_-]{20,})").unwrap()
});
static GDRIVE_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)drive\.google\.com/(?:drive/(?:u/\d+/)?folders/|(?:embedded)?folderview\?(?:[^#]*&)?id=)([A-Za-z0-9_-]{20,})").unwrap()
});
static RESOURCE_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"resourcekey=([A-Za-z0-9_-]+)").unwrap());
static ARCHIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)archive\.org/(?:details|download)/([A-Za-z0-9][A-Za-z0-9._-]{2,})(?:[^#]*#(flac|mp3))?").unwrap()
});

pub fn parse_link(raw: &str) -> Option<ParsedLink> {
    let url = raw.replace("&amp;", "&");

    if url.trim_start().to_lowercase().starts_with("magnet:") {
        let hash = crate::torrents::infohash(&url)?;
        return Some(ParsedLink {
            host: Host::Torrent,
            kind: LinkKind::File,
            id: hash,
            key: Some(url.trim().to_string()),
        });
    }

    if let Some(c) = MEGA_NEW.captures(&url) {
        let kind = if c[1].eq_ignore_ascii_case("file") { LinkKind::File } else { LinkKind::Folder };
        return Some(mega(kind, &c[2], c.get(3).map(|m| m.as_str())));
    }
    if let Some(c) = MEGA_OLD.captures(&url) {
        let kind = if c[1].is_empty() { LinkKind::File } else { LinkKind::Folder };
        return Some(mega(kind, &c[2], c.get(3).map(|m| m.as_str())));
    }
    if let Some(c) = MF_FOLDER.captures(&url) {
        return Some(simple(Host::Mediafire, LinkKind::Folder, &c[1]));
    }
    if let Some(c) = MF_FILE.captures(&url).or_else(|| MF_LEGACY.captures(&url)) {
        return Some(simple(Host::Mediafire, LinkKind::File, &c[1].to_lowercase()));
    }
    if let Some(c) = GDRIVE_FOLDER.captures(&url) {
        let key = RESOURCE_KEY.captures(&url).map(|k| k[1].to_string());
        return Some(ParsedLink { host: Host::Gdrive, kind: LinkKind::Folder, id: c[1].to_string(), key });
    }
    if let Some(c) = GDRIVE_FILE.captures(&url) {
        let id = c.get(1).or(c.get(2))?.as_str().to_string();
        let key = RESOURCE_KEY.captures(&url).map(|k| k[1].to_string());
        return Some(ParsedLink { host: Host::Gdrive, kind: LinkKind::File, id, key });
    }
    if let Some(c) = ARCHIVE.captures(&url) {
        let key = c.get(2).map(|m| m.as_str().to_lowercase());
        return Some(ParsedLink { host: Host::Archive, kind: LinkKind::Folder, id: c[1].to_string(), key });
    }
    if let Some(c) = PD.captures(&url) {
        let kind = if c[1].ends_with('l') || c[1].ends_with("list") { LinkKind::Folder } else { LinkKind::File };
        return Some(simple(Host::Pixeldrain, kind, &c[2]));
    }
    None
}

fn mega(kind: LinkKind, id: &str, key: Option<&str>) -> ParsedLink {
    // File keys are 43 base64 chars (32 bytes), folder keys 22 chars (16 bytes).
    let want = if kind == LinkKind::File { 43 } else { 22 };
    let key = key.filter(|k| k.len() >= want).map(|k| k[..want].to_string());
    ParsedLink { host: Host::Mega, kind, id: id.to_string(), key }
}

fn simple(host: Host, kind: LinkKind, id: &str) -> ParsedLink {
    ParsedLink { host, kind, id: id.to_string(), key: None }
}

/// Returns every recognizable host link in `html` with its byte range.
pub fn find_links(html: &str) -> Vec<(ParsedLink, usize, usize)> {
    CANDIDATE.find_iter(html).filter_map(|m| parse_link(m.as_str()).map(|l| (l, m.start(), m.end()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mega_formats() {
        let l = parse_link("https://mega.nz/file/zngQ0SYL#-FB_ybl2kk73gx-ofVNyWWh2rdOH7B6a3fdeuUkIkWY").unwrap();
        assert_eq!((l.kind, l.id.as_str()), (LinkKind::File, "zngQ0SYL"));
        assert_eq!(l.key.as_deref(), Some("-FB_ybl2kk73gx-ofVNyWWh2rdOH7B6a3fdeuUkIkWY"));

        let l = parse_link("https://mega.nz/#!zngQ0SYL!-FB_ybl2kk73gx-ofVNyWWh2rdOH7B6a3fdeuUkIkWY").unwrap();
        assert_eq!(l.canonical(), "https://mega.nz/file/zngQ0SYL#-FB_ybl2kk73gx-ofVNyWWh2rdOH7B6a3fdeuUkIkWY");

        let l = parse_link("https://mega.co.nz/#F!abcdEFGH!0123456789abcdefghijkl").unwrap();
        assert_eq!(l.kind, LinkKind::Folder);
        assert_eq!(l.key.as_deref(), Some("0123456789abcdefghijkl"));

        let l = parse_link("https://mega.nz/folder/abcdEFGH#0123456789abcdefghijkl/file/zzzzzzzz").unwrap();
        assert_eq!(l.key.as_deref(), Some("0123456789abcdefghijkl"));

        assert!(parse_link("https://mega.nz/file/zngQ0SYL").unwrap().key.is_none());
    }

    #[test]
    fn mediafire_formats() {
        for u in [
            "http://www.mediafire.com/download/ljhdz6ygwvzt9fp/2014-_Clasicos.rar",
            "http://www.mediafire.com/file/ljhdz6ygwvzt9fp/x.rar/file",
            "http://www.mediafire.com/?ljhdz6ygwvzt9fp",
        ] {
            let l = parse_link(u).unwrap();
            assert_eq!((l.kind, l.id.as_str()), (LinkKind::File, "ljhdz6ygwvzt9fp"), "{u}");
        }
        let l = parse_link("https://www.mediafire.com/folder/abc123def45/Music").unwrap();
        assert_eq!(l.kind, LinkKind::Folder);
    }

    #[test]
    fn pixeldrain_formats() {
        assert_eq!(parse_link("https://pixeldrain.com/u/AbC123xy").unwrap().kind, LinkKind::File);
        assert_eq!(parse_link("https://pixeldrain.com/l/AbC123xy").unwrap().kind, LinkKind::Folder);
    }

    #[test]
    fn google_drive_formats() {
        let f = parse_link("https://drive.google.com/file/d/0B1k_7_YtYD_pbG5aLTdKa3VRTGc/view?usp=drive_web&amp;resourcekey=0-lqU4hluusV15KOAaZP56Xg").unwrap();
        assert_eq!(
            (f.host, f.kind, f.key.as_deref()),
            (Host::Gdrive, LinkKind::File, Some("0-lqU4hluusV15KOAaZP56Xg"))
        );
        assert_eq!(
            f.canonical(),
            "https://drive.google.com/file/d/0B1k_7_YtYD_pbG5aLTdKa3VRTGc/view?resourcekey=0-lqU4hluusV15KOAaZP56Xg"
        );

        let d = parse_link("https://drive.google.com/drive/folders/0B1k_7_YtYD_pd2ptZmZVZkIyUVU?resourcekey=0-aMBGX44VQbJn4x6F5tO5pg&usp=sharing").unwrap();
        assert_eq!((d.kind, d.id.as_str()), (LinkKind::Folder, "0B1k_7_YtYD_pd2ptZmZVZkIyUVU"));

        let o = parse_link("https://drive.google.com/open?id=1AbCdEfGhIjKlMnOpQrStUvWxYz").unwrap();
        assert_eq!((o.kind, o.key), (LinkKind::File, None));
        assert_eq!(
            parse_link("https://drive.google.com/drive/u/0/folders/1AbCdEfGhIjKlMnOpQrStUvWxYz").unwrap().kind,
            LinkKind::Folder
        );
    }

    #[test]
    fn internet_archive_formats() {
        let a = parse_link("https://archive.org/details/cock-sparrer-we-love-you#flac").unwrap();
        assert_eq!(
            (a.host, a.id.as_str(), a.key.as_deref()),
            (Host::Archive, "cock-sparrer-we-love-you", Some("flac"))
        );
        assert_eq!(a.canonical(), "https://archive.org/details/cock-sparrer-we-love-you#flac");
        assert_eq!(parse_link("https://archive.org/download/some_item/track.mp3").unwrap().id, "some_item");
    }

    #[test]
    fn finds_links_in_html() {
        let html = r#"<a href="https://mega.nz/#!7rpGSIhS!91sAxUSMR8dWN47rP6yq78O1CeYECo5Xiy07TCpfb-w">x</a>
            texto http://www.mediafire.com/?3wyf7wwsz0d y https://example.com"#;
        assert_eq!(find_links(html).len(), 2);
    }
}
