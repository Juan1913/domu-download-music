//! Classifies a link into one of the two quality tiers (lossless / MP3-lossy).
//!
//! Signals are checked from most to least reliable: the audio stream itself
//! (read from the first bytes of the download), the audio files a folder or
//! archive contains, the file name reported by the host, the text of the page
//! around the link, and finally the archive size.

use std::sync::LazyLock;

use regex::Regex;

use crate::models::{AudioInfo, LinkInfo, Quality, QualitySource, Tier};

static LOSSLESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(flac|alac|ape|wav|wavpack|lossless|hi-?res|24\s?-?bits?|dsd|aiff)\b").unwrap()
});
// Bitrate alternatives come first so "MP3 @ 192" captures the number.
static LOSSY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)mp3\s*[@\-/ ]\s*(320|256|192|160|128)\b|\b(320|256|224|192|160|128|96)\s?(?:kbps|kbit/?s?|kb/s|k)\b|\b(mp3|aac|ogg|opus|wma|v0|v2)\b")
        .unwrap()
});

const LOSSLESS_EXT: &[&str] = &["flac", "wav", "ape", "wv", "aiff", "aif", "dsf", "dff", "alac"];
const LOSSY_EXT: &[&str] = &["mp3", "ogg", "opus", "aac", "wma", "m4a"];
const ARCHIVE_EXT: &[&str] = &["rar", "zip", "7z", "tar", "gz"];

const MB: u64 = 1024 * 1024;

enum Signal {
    Lossless(String),
    Lossy(String, Option<u32>),
    Both,
}

fn scan_text(text: &str) -> Option<Signal> {
    match (LOSSLESS.captures(text), LOSSY.is_match(text)) {
        (Some(c), false) => Some(Signal::Lossless(lossless_format(&c[1]))),
        (None, true) => Some(Signal::Lossy(lossy_format(text), bitrate(text))),
        (Some(_), true) => Some(Signal::Both),
        (None, false) => None,
    }
}

fn lossless_format(token: &str) -> String {
    let t = token.to_lowercase();
    match t.as_str() {
        "alac" | "ape" | "wav" | "aiff" | "dsd" => t.to_uppercase(),
        _ => "FLAC".into(),
    }
}

fn lossy_format(text: &str) -> String {
    let t = text.to_lowercase();
    for f in ["aac", "ogg", "opus", "wma"] {
        if t.contains(f) {
            return f.to_uppercase();
        }
    }
    "MP3".into()
}

fn bitrate(text: &str) -> Option<u32> {
    LOSSY.captures_iter(text).find_map(|c| c.get(1).or(c.get(2)).and_then(|m| m.as_str().parse().ok()))
}

pub fn ext(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_lowercase()
}

pub fn is_archive(name: &str) -> bool {
    ARCHIVE_EXT.contains(&ext(name).as_str())
}

pub fn is_audio(name: &str) -> bool {
    let e = ext(name);
    LOSSLESS_EXT.contains(&e.as_str()) || LOSSY_EXT.contains(&e.as_str())
}

fn from_stream(info: &LinkInfo) -> Option<Quality> {
    info.audio.as_ref().map(from_audio)
}

/// Quality read straight from an audio stream: the most reliable verdict.
pub fn from_audio(a: &AudioInfo) -> Quality {
    Quality {
        tier: if a.codec == "FLAC" { Tier::Lossless } else { Tier::Lossy },
        format: Some(a.codec.clone()),
        bitrate: a.bitrate,
        vbr: a.vbr,
        bits: a.bits,
        sample_rate: a.sample_rate,
        source: QualitySource::Stream,
    }
}

/// Majority vote over the audio extensions of folder files and archive entries.
fn from_files(info: &LinkInfo) -> Option<Quality> {
    let names: Vec<&str> =
        info.files.iter().map(|f| f.name.as_str()).chain(info.inner.iter().map(String::as_str)).collect();
    let (mut lossless, mut lossy) = (0usize, 0usize);
    let mut first_lossless = None;
    for n in &names {
        let e = ext(n);
        if LOSSLESS_EXT.contains(&e.as_str()) {
            lossless += 1;
            first_lossless.get_or_insert(e);
        } else if LOSSY_EXT.contains(&e.as_str()) {
            lossy += 1;
        }
    }
    if lossless == 0 && lossy == 0 {
        return None;
    }
    let joined = names.join(" ");
    Some(if lossless >= lossy {
        let format = first_lossless.map(|e| if e == "wv" { "WavPack".into() } else { e.to_uppercase() });
        Quality::new(Tier::Lossless, format, None, QualitySource::Files)
    } else {
        Quality::new(Tier::Lossy, Some(lossy_format(&joined)), bitrate(&joined), QualitySource::Files)
    })
}

fn to_quality(sig: Signal, source: QualitySource) -> Option<Quality> {
    match sig {
        Signal::Lossless(format) => Some(Quality::new(Tier::Lossless, Some(format), None, source)),
        Signal::Lossy(format, bitrate) => Some(Quality::new(Tier::Lossy, Some(format), bitrate, source)),
        Signal::Both => None,
    }
}

fn from_size(info: &LinkInfo) -> Option<Quality> {
    let archives = if info.files.is_empty() {
        u64::from(is_archive(&info.name))
    } else {
        info.files.iter().filter(|f| is_archive(&f.name)).count() as u64
    };
    if archives == 0 || info.size == 0 {
        return None;
    }
    estimate_album_size(info.size / archives)
}

/// Guesses the tier from the size of one album. A typical 40 minute album
/// is ~300 MB in FLAC and ~90 MB at 320 kbps.
pub fn estimate_album_size(per_archive: u64) -> Option<Quality> {
    if per_archive >= 220 * MB {
        Some(Quality::new(Tier::Lossless, Some("FLAC".into()), None, QualitySource::Size))
    } else if (15 * MB..=170 * MB).contains(&per_archive) {
        Some(Quality::new(Tier::Lossy, Some("MP3".into()), None, QualitySource::Size))
    } else {
        None
    }
}

/// `context` is the page text surrounding the link; `page_title` its post title.
pub fn detect(info: &LinkInfo, context: &str, page_title: &str) -> Quality {
    let mut q = match from_stream(info).or_else(|| from_files(info)) {
        Some(q) => q,
        None => [
            (info.name.as_str(), QualitySource::Filename),
            (context, QualitySource::Page),
            (page_title, QualitySource::Page),
        ]
        .into_iter()
        .find_map(|(text, source)| scan_text(text).and_then(|s| to_quality(s, source)))
        .or_else(|| from_size(info))
        .unwrap_or(Quality::new(Tier::Unknown, None, None, QualitySource::None)),
    };
    // A bitrate mentioned in the name/page complements a verdict from file extensions.
    if q.tier == Tier::Lossy && q.bitrate.is_none() && !q.vbr {
        q.bitrate = bitrate(&info.name).or_else(|| bitrate(context));
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RemoteFile;

    fn info(name: &str, size: u64, files: &[&str]) -> LinkInfo {
        LinkInfo {
            name: name.into(),
            size,
            files: files
                .iter()
                .map(|f| RemoteFile { name: f.to_string(), size: size / files.len().max(1) as u64 })
                .collect(),
            inner: vec![],
            audio: None,
        }
    }

    #[test]
    fn stream_beats_everything() {
        let mut i = info("Album [MP3].rar", 300 * MB, &[]);
        i.audio =
            Some(AudioInfo { codec: "FLAC".into(), bits: Some(24), sample_rate: Some(96000), ..Default::default() });
        let q = detect(&i, "", "");
        assert_eq!((q.tier, q.bits, q.source), (Tier::Lossless, Some(24), QualitySource::Stream));
    }

    #[test]
    fn folder_and_archive_files() {
        let q = detect(&info("Album", 300 * MB, &["01.flac", "02.flac", "cover.jpg"]), "MP3 320", "");
        assert_eq!((q.tier, q.source), (Tier::Lossless, QualitySource::Files));

        let mut i = info("CS - 02- RR.rar", 33 * MB, &[]);
        i.inner = vec!["Album/01 - run.mp3".into(), "Album/02 - is.mp3".into(), "Album/Folder.jpg".into()];
        let q = detect(&i, "Formato: 320 kbps", "");
        assert_eq!((q.tier, q.bitrate, q.source), (Tier::Lossy, Some(320), QualitySource::Files));
    }

    #[test]
    fn filename_signals() {
        let q = detect(&info("Cock Sparrer - Shock Troops [FLAC].rar", 0, &[]), "", "");
        assert_eq!((q.tier, q.format.as_deref()), (Tier::Lossless, Some("FLAC")));

        let q = detect(&info("Shock Troops (1982) 320kbps.zip", 0, &[]), "", "");
        assert_eq!((q.tier, q.bitrate), (Tier::Lossy, Some(320)));
    }

    #[test]
    fn page_context_and_size_fallback() {
        let q = detect(&info("album.rar", 0, &[]), "Formato: MP3 @ 192", "");
        assert_eq!((q.tier, q.bitrate, q.source), (Tier::Lossy, Some(192), QualitySource::Page));

        let q = detect(&info("album.rar", 350 * MB, &[]), "FLAC / MP3", "");
        assert_eq!((q.tier, q.source), (Tier::Lossless, QualitySource::Size));

        let q = detect(&info("song.txt", 1, &[]), "", "");
        assert_eq!(q.tier, Tier::Unknown);
    }
}
