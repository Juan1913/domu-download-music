//! Inspects the first bytes of a download (usually 128 KB fetched with a Range
//! request) to learn what is really inside: the file names of a ZIP/RAR
//! archive and, when the first audio file is stored uncompressed or deflated,
//! its codec parameters (MP3 bitrate, FLAC bit depth and sample rate).
//!
//! RAR compression can't be decoded from a partial stream, so for those
//! [`Peek::first_audio_end`] tells how many bytes to fetch to run
//! [`extract_first_audio`] on demand.

use std::io::Read;

use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct AudioInfo {
    pub codec: String,
    pub bitrate: Option<u32>,
    pub vbr: bool,
    pub sample_rate: Option<u32>,
    pub bits: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Peek {
    pub names: Vec<String>,
    pub audio: Option<AudioInfo>,
    /// Byte offset where the first audio entry's packed data ends.
    pub first_audio_end: Option<usize>,
}

pub fn inspect(buf: &[u8]) -> Peek {
    if buf.starts_with(b"Rar!\x1a\x07\x01\x00") {
        rar5(buf)
    } else if buf.starts_with(b"Rar!\x1a\x07\x00") {
        rar4(buf)
    } else if buf.starts_with(b"PK\x03\x04") {
        zip(buf)
    } else {
        Peek { audio: audio(buf), ..Default::default() }
    }
}

fn u16le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn is_audio_name(name: &str) -> bool {
    let n = name.to_lowercase();
    [".mp3", ".flac"].iter().any(|e| n.ends_with(e))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Packing {
    Stored,
    Deflate,
    Other,
}

/// Records where the first audio entry ends and, when its bytes are readable
/// from a partial buffer, its codec parameters.
fn probe_entry(peek: &mut Peek, name: &str, packing: Packing, data_at: usize, packed: usize, buf: &[u8]) {
    if !is_audio_name(name) || peek.first_audio_end.is_some() {
        return;
    }
    if packed > 0 {
        peek.first_audio_end = Some(data_at + packed);
    }
    let Some(data) = buf.get(data_at..) else { return };
    peek.audio = match packing {
        Packing::Stored => audio(data),
        Packing::Deflate => audio(&inflate_prefix(data, 256 * 1024)),
        Packing::Other => None,
    };
}

/// Inflates as much of a raw deflate stream as the truncated input allows.
fn inflate_prefix(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut decoder = flate2::read::DeflateDecoder::new(data);
    let mut chunk = [0u8; 16 * 1024];
    while out.len() < limit {
        match decoder.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
        }
    }
    out
}

fn zip(buf: &[u8]) -> Peek {
    let mut peek = Peek::default();
    let mut pos = 0;
    while buf.get(pos..pos + 4) == Some(b"PK\x03\x04") {
        let (Some(flags), Some(method), Some(csize), Some(nlen), Some(xlen)) = (
            u16le(buf, pos + 6),
            u16le(buf, pos + 8),
            u32le(buf, pos + 18),
            u16le(buf, pos + 26),
            u16le(buf, pos + 28),
        ) else {
            break;
        };
        let name_at = pos + 30;
        let Some(name) = buf.get(name_at..name_at + nlen as usize) else { break };
        let name = String::from_utf8_lossy(name).into_owned();
        let data_at = name_at + nlen as usize + xlen as usize;
        let packing = match method {
            0 => Packing::Stored,
            8 => Packing::Deflate,
            _ => Packing::Other,
        };
        probe_entry(&mut peek, &name, packing, data_at, csize as usize, buf);
        if !name.ends_with('/') {
            peek.names.push(name);
        }
        // Bit 3 means sizes live in a trailing descriptor; we can't skip ahead.
        if flags & 0x08 != 0 {
            break;
        }
        pos = data_at + csize as usize;
    }
    peek
}

fn rar4(buf: &[u8]) -> Peek {
    let mut peek = Peek::default();
    let mut pos = 7;
    while let (Some(kind), Some(flags), Some(size)) = (buf.get(pos + 2), u16le(buf, pos + 3), u16le(buf, pos + 5)) {
        let size = size as usize;
        if size < 7 {
            break;
        }
        let mut add = 0usize;
        match *kind {
            0x74 => {
                let (Some(packed), Some(method), Some(nlen)) =
                    (u32le(buf, pos + 7), buf.get(pos + 25), u16le(buf, pos + 26))
                else {
                    break;
                };
                let name_at = pos + 32 + if flags & 0x100 != 0 { 8 } else { 0 };
                let Some(raw) = buf.get(name_at..name_at + nlen as usize) else { break };
                // Unicode names store "ascii\0utf16"; the ASCII part is enough here.
                let name = String::from_utf8_lossy(raw.split(|b| *b == 0).next().unwrap_or(raw)).replace('\\', "/");
                let is_dir = flags & 0xE0 == 0xE0;
                let packing = if *method == 0x30 { Packing::Stored } else { Packing::Other };
                probe_entry(&mut peek, &name, packing, pos + size, packed as usize, buf);
                if !is_dir {
                    peek.names.push(name);
                }
                add = packed as usize;
            }
            0x7b => break,
            _ if flags & 0x8000 != 0 => add = u32le(buf, pos + 7).unwrap_or(0) as usize,
            _ => {}
        }
        pos += size + add;
    }
    peek
}

fn vint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *buf.get(*pos)?;
        *pos += 1;
        v |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn rar5(buf: &[u8]) -> Peek {
    let mut peek = Peek::default();
    let mut pos = 8;
    loop {
        let start = pos;
        let mut p = pos + 4; // header CRC32
        let Some(hsize) = vint(buf, &mut p) else { break };
        let body = p;
        let (Some(kind), Some(hflags)) = (vint(buf, &mut p), vint(buf, &mut p)) else { break };
        if hflags & 1 != 0 && vint(buf, &mut p).is_none() {
            break;
        }
        let data_size = if hflags & 2 != 0 { vint(buf, &mut p).unwrap_or(0) } else { 0 };
        let data_at = body + hsize as usize;
        match kind {
            2 => {
                let (Some(fflags), Some(_unpacked), Some(_attr)) =
                    (vint(buf, &mut p), vint(buf, &mut p), vint(buf, &mut p))
                else {
                    break;
                };
                p += if fflags & 2 != 0 { 4 } else { 0 } + if fflags & 4 != 0 { 4 } else { 0 };
                let (Some(comp), Some(_os), Some(nlen)) = (vint(buf, &mut p), vint(buf, &mut p), vint(buf, &mut p))
                else {
                    break;
                };
                let Some(raw) = buf.get(p..p + nlen as usize) else { break };
                let name = String::from_utf8_lossy(raw).into_owned();
                // Compression method lives in bits 7-9; 0 means stored.
                let packing = if (comp >> 7) & 7 == 0 { Packing::Stored } else { Packing::Other };
                probe_entry(&mut peek, &name, packing, data_at, data_size as usize, buf);
                if fflags & 1 == 0 {
                    peek.names.push(name);
                }
            }
            4 | 5 => break, // encrypted headers / end of archive
            _ => {}
        }
        pos = data_at + data_size as usize;
        if pos <= start || pos >= buf.len() {
            break;
        }
    }
    peek
}

/// Reads codec parameters from the start of a raw MP3 or FLAC stream.
pub fn audio(data: &[u8]) -> Option<AudioInfo> {
    let mut d = data;
    if d.starts_with(b"ID3") && d.len() >= 10 {
        let size = d[6..10].iter().fold(0usize, |acc, b| (acc << 7) | (*b as usize & 0x7f));
        d = d.get(10 + size..)?;
    }
    if d.starts_with(b"fLaC") {
        // STREAMINFO: 20-bit sample rate, 3-bit channels, 5-bit bits-per-sample.
        let si = d.get(8..8 + 18)?;
        let rate = ((si[10] as u32) << 12) | ((si[11] as u32) << 4) | ((si[12] as u32) >> 4);
        let bits = (((si[12] & 1) << 4) | (si[13] >> 4)) + 1;
        return Some(AudioInfo {
            codec: "FLAC".into(),
            bitrate: None,
            vbr: false,
            sample_rate: Some(rate),
            bits: Some(bits),
        });
    }
    mp3(d)
}

fn u32be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn mp3(d: &[u8]) -> Option<AudioInfo> {
    const BITRATES_V1_L3: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const RATES_V1: [u32; 3] = [44100, 48000, 32000];
    let limit = d.len().min(8192);
    let at = (0..limit.saturating_sub(4)).find(|&i| {
        // MPEG-1 Layer III with a valid bitrate and sample rate index.
        d[i] == 0xFF
            && d[i + 1] & 0xFE == 0xFA
            && (d[i + 2] >> 4) != 0x0F
            && (d[i + 2] >> 4) != 0
            && (d[i + 2] >> 2) & 3 != 3
    })?;
    let h = &d[at..];
    let header_bitrate = BITRATES_V1_L3[(h[2] >> 4) as usize];
    let rate = RATES_V1[((h[2] >> 2) & 3) as usize];

    // Encoders put a Xing/Info (or VBRI) tag in the first frame. "Info" marks
    // CBR; "Xing"/"VBRI" mark VBR and carry frame and byte counts, which give
    // the average bitrate.
    let side_info = if h[3] >> 6 == 3 { 17 } else { 32 };
    let xing = at + 4 + side_info;
    let (vbr, frames, bytes) = match d.get(xing..xing + 4) {
        Some(b"Xing") => {
            let flags = u32be(d, xing + 4).unwrap_or(0);
            let frames = if flags & 1 != 0 { u32be(d, xing + 8) } else { None };
            let bytes_at = xing + 8 + if flags & 1 != 0 { 4 } else { 0 };
            let bytes = if flags & 2 != 0 { u32be(d, bytes_at) } else { None };
            (true, frames, bytes)
        }
        _ => match d.get(at + 36..at + 40) {
            Some(b"VBRI") => (true, u32be(d, at + 50), u32be(d, at + 46)),
            _ => (false, None, None),
        },
    };
    let bitrate = if vbr {
        match (frames, bytes) {
            (Some(f), Some(b)) if f > 0 => {
                let seconds = f as f64 * 1152.0 / rate as f64;
                Some((b as f64 * 8.0 / seconds / 1000.0).round() as u32)
            }
            _ => None,
        }
    } else {
        Some(header_bitrate)
    };
    Some(AudioInfo { codec: "MP3".into(), bitrate, vbr, sample_rate: Some(rate), bits: None })
}

/// Size of a leading ID3v2 tag (header included), if any.
pub fn id3_len(buf: &[u8]) -> Option<usize> {
    if !buf.starts_with(b"ID3") || buf.len() < 10 {
        return None;
    }
    Some(10 + buf[6..10].iter().fold(0usize, |acc, b| (acc << 7) | (*b as usize & 0x7f)))
}

/// Decompresses the first audio file of an archive prefix that ends at
/// [`Peek::first_audio_end`] and reads its codec parameters. Blocking.
pub fn extract_first_audio(buf: &[u8]) -> Option<AudioInfo> {
    if buf.starts_with(b"PK\x03\x04") {
        return inspect(buf).audio;
    }
    if !buf.starts_with(b"Rar!\x1a\x07") {
        return None;
    }
    // unrar only reads from disk, so stage the prefix in a temporary file.
    let path = std::env::temp_dir().join(format!("downloadmusic-{}.rar", uuid::Uuid::new_v4()));
    std::fs::write(&path, buf).ok()?;
    let result = (|| {
        let mut archive = unrar::Archive::new(&path).open_for_processing().ok()?;
        loop {
            let entry = archive.read_header().ok()??;
            let name = entry.entry().filename.to_string_lossy().into_owned();
            if is_audio_name(&name) {
                let (data, _) = entry.read().ok()?;
                return audio(&data);
            }
            archive = entry.skip().ok()?;
        }
    })();
    let _ = std::fs::remove_file(&path);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp3_frame(bitrate_idx: u8) -> Vec<u8> {
        let mut f = vec![0xFF, 0xFB, bitrate_idx << 4, 0x00];
        f.resize(400, 0);
        f
    }

    #[test]
    fn reads_mp3_cbr_bitrate() {
        let mut data = b"ID3\x04\x00\x00\x00\x00\x00\x05hello".to_vec();
        data.extend(mp3_frame(14));
        let a = audio(&data).unwrap();
        assert_eq!((a.codec.as_str(), a.bitrate, a.vbr), ("MP3", Some(320), false));
    }

    #[test]
    fn reads_vbr_average_from_xing() {
        let mut f = vec![0xFF, 0xFB, 0x90, 0x00]; // 128 kbps header, 44.1 kHz, stereo
        f.resize(4 + 32, 0);
        f.extend(b"Xing");
        f.extend(3u32.to_be_bytes()); // frames + bytes present
        f.extend(10_000u32.to_be_bytes());
        f.extend(8_000_000u32.to_be_bytes());
        f.resize(600, 0);
        let a = audio(&f).unwrap();
        // 10000 frames * 1152 / 44100 = 261.2 s; 8 MB * 8 / 261.2 s = 245 kbps.
        assert_eq!((a.vbr, a.bitrate), (true, Some(245)));

        let mut cbr = f.clone();
        cbr[36..40].copy_from_slice(b"Info");
        assert_eq!(audio(&cbr).unwrap().bitrate, Some(128));
    }

    #[test]
    fn reads_flac_streaminfo() {
        // 96 kHz, 2 channels, 24 bits.
        let rate: u32 = 96000;
        let mut si = [0u8; 18];
        si[10] = (rate >> 12) as u8;
        si[11] = (rate >> 4) as u8;
        si[12] = ((rate & 0xF) << 4) as u8 | (1 << 1) | ((23 >> 4) & 1);
        si[13] = (23 & 0xF) << 4;
        let mut data = b"fLaC\x00\x00\x00\x22".to_vec();
        data.extend(si);
        let a = audio(&data).unwrap();
        assert_eq!((a.codec.as_str(), a.sample_rate, a.bits), ("FLAC", Some(96000), Some(24)));
    }

    #[test]
    fn lists_zip_entries_and_probes_stored_audio() {
        let mut buf = vec![];
        for (name, data) in [("Album/", vec![]), ("Album/01 Intro.mp3", mp3_frame(11))] {
            buf.extend(b"PK\x03\x04");
            buf.extend([20, 0, 0, 0, 0, 0]); // version, flags, method=stored
            buf.extend([0; 8]); // time, date, crc
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((name.len() as u16).to_le_bytes());
            buf.extend(0u16.to_le_bytes());
            buf.extend(name.as_bytes());
            buf.extend(&data);
        }
        let p = inspect(&buf);
        assert_eq!(p.names, vec!["Album/01 Intro.mp3"]);
        assert_eq!(p.audio.unwrap().bitrate, Some(192));
    }

    #[test]
    fn inflates_deflated_zip_entry() {
        use std::io::Write;
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&mp3_frame(13)).unwrap();
        let packed = enc.finish().unwrap();
        let name = "01.mp3";
        let mut buf = b"PK\x03\x04".to_vec();
        buf.extend([20, 0, 0, 0, 8, 0]); // version, flags, method=deflate
        buf.extend([0; 8]);
        buf.extend((packed.len() as u32).to_le_bytes());
        buf.extend(400u32.to_le_bytes());
        buf.extend((name.len() as u16).to_le_bytes());
        buf.extend(0u16.to_le_bytes());
        buf.extend(name.as_bytes());
        let data_at = buf.len();
        buf.extend(&packed);
        let p = inspect(&buf);
        assert_eq!(p.audio.unwrap().bitrate, Some(256));
        assert_eq!(p.first_audio_end, Some(data_at + packed.len()));
    }
}
