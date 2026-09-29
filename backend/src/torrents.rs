//! Torrent discovery and availability.
//!
//! Hits come from The Pirate Bay's JSON API (audio category) and, when a
//! SearXNG instance is configured, its "files" category (Pirate Bay, BT4G…).
//! Seed counts from index sites and even trackers are unreliable (stale
//! entries, or ourselves after an announce). So each torrent is verified for
//! real: peers are requested from public trackers (BEP 15), and a BitTorrent
//! handshake with them shows who answers and who holds every piece. Only
//! torrents with at least one confirmed complete peer count as available.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures::StreamExt;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

use crate::util::{matches_all, normalize};

/// Torrents checked at once; each one mostly waits on the network.
const VERIFY_CONCURRENCY: usize = 32;
/// Stop probing a torrent's peers once this many seeds confirmed.
pub const MANY_SEEDS: u32 = 5;

const TRACKERS: &[&str] = &[
    "tracker.opentrackr.org:1337",
    "open.stealth.si:80",
    "tracker.torrent.eu.org:451",
    "exodus.desync.com:6969",
    "open.demonii.com:1337",
    "tracker.openbittorrent.com:6969",
    "explodie.org:6969",
    "tracker.dler.org:6969",
    "open.tracker.cl:1337",
];

#[derive(Clone, Debug)]
pub struct Hit {
    pub title: String,
    pub hash: String,
    pub magnet: String,
    pub size: u64,
    pub seeders: u32,
    pub leechers: u32,
}

/// Lowercase hex info-hash from a magnet link (hex or base32 form).
pub fn infohash(magnet: &str) -> Option<String> {
    let lower = magnet.to_lowercase();
    let start = lower.find("urn:btih:")? + 9;
    let raw: String = magnet[start..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    match raw.len() {
        40 if raw.chars().all(|c| c.is_ascii_hexdigit()) => Some(raw.to_lowercase()),
        32 => base32_to_hex(&raw),
        _ => None,
    }
}

fn base32_to_hex(s: &str) -> Option<String> {
    let mut bits = 0u64;
    let mut nbits = 0;
    let mut out = String::new();
    for c in s.to_uppercase().chars() {
        let v = match c {
            'A'..='Z' => c as u64 - 'A' as u64,
            '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        bits = (bits << 5) | v;
        nbits += 5;
        while nbits >= 8 {
            nbits -= 8;
            out.push_str(&format!("{:02x}", (bits >> nbits) & 0xff));
        }
    }
    (out.len() == 40).then_some(out)
}

/// Builds a magnet with our tracker list so downloads find peers quickly.
pub fn magnet_for(hash: &str, title: &str) -> String {
    let mut m = format!("magnet:?xt=urn:btih:{hash}&dn={}", urlencoding::encode(title));
    for t in TRACKERS {
        m.push_str("&tr=");
        m.push_str(&urlencoding::encode(&format!("udp://{t}/announce")));
    }
    m
}

/// "496.88 MB", "1.38GB", "76317701" → bytes.
fn parse_size(v: &Value) -> u64 {
    if let Some(n) = v.as_u64() {
        return n;
    }
    let Some(s) = v.as_str() else { return 0 };
    let s = s.trim().replace(',', ".");
    let split = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let Ok(n) = num.trim().parse::<f64>() else { return 0 };
    let mult = match unit.trim().to_uppercase().trim_end_matches("IB").trim_end_matches('B') {
        "K" => 1u64 << 10,
        "M" => 1 << 20,
        "G" => 1 << 30,
        "T" => 1 << 40,
        _ => 1,
    };
    (n * mult as f64) as u64
}

fn count(v: &Value) -> u32 {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0) as u32
}

async fn apibay(client: &reqwest::Client, q: &str) -> Result<Vec<Hit>> {
    // Category 100 is "Audio" (music, FLAC, …).
    let v: Value =
        client.get("https://apibay.org/q.php").query(&[("q", q), ("cat", "100")]).send().await?.json().await?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["id"].as_str() != Some("0"))
        .filter_map(|r| {
            let hash = r["info_hash"].as_str()?.to_lowercase();
            let title = r["name"].as_str()?.to_string();
            Some(Hit {
                magnet: magnet_for(&hash, &title),
                size: parse_size(&r["size"]),
                seeders: count(&r["seeders"]),
                leechers: count(&r["leechers"]),
                title,
                hash,
            })
        })
        .collect())
}

async fn searx_files(client: &reqwest::Client, base: &str, q: &str, page: u32) -> Result<Vec<Hit>> {
    let page = page.to_string();
    let v: Value = client
        .get(format!("{base}/search"))
        .query(&[("q", q), ("format", "json"), ("categories", "files"), ("pageno", page.as_str())])
        .send()
        .await?
        .json()
        .await?;
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let hash = infohash(r["magnetlink"].as_str()?)?;
            let title = r["title"].as_str().unwrap_or(&hash).to_string();
            Some(Hit {
                // Index magnets often lack trackers; ours make peers show up fast.
                magnet: magnet_for(&hash, &title),
                title,
                size: parse_size(&r["filesize"]),
                seeders: count(&r["seed"]),
                leechers: count(&r["leech"]),
                hash,
            })
        })
        .collect())
}

/// Searches every torrent source for each query and keeps the hits whose
/// title names the artist, deduplicated by info-hash.
pub async fn search(
    client: &reqwest::Client,
    searx: Option<&str>,
    queries: &[String],
    artist_toks: &[String],
) -> Vec<Hit> {
    let mut jobs: Vec<futures::future::BoxFuture<'_, Result<Vec<Hit>>>> = vec![];
    for q in queries {
        jobs.push(Box::pin(apibay(client, q)));
        if let Some(base) = searx {
            jobs.push(Box::pin(searx_files(client, base, q, 1)));
        }
    }
    let mut by_hash: HashMap<String, Hit> = HashMap::new();
    let mut results = futures::stream::iter(jobs).buffer_unordered(6);
    while let Some(r) = results.next().await {
        let Ok(hits) = r else { continue };
        for h in hits {
            if !is_relevant(&h.title, artist_toks) {
                continue;
            }
            by_hash
                .entry(h.hash.clone())
                .and_modify(|e| {
                    e.seeders = e.seeders.max(h.seeders);
                    e.leechers = e.leechers.max(h.leechers);
                    if e.size == 0 {
                        e.size = h.size;
                    }
                })
                .or_insert(h);
        }
    }
    by_hash.into_values().collect()
}

/// The artist must be named early in a reasonably short title; spam torrents
/// stuff hundreds of keywords into their names.
fn is_relevant(title: &str, artist_toks: &[String]) -> bool {
    let t = normalize(title);
    t.chars().count() <= 150 && matches_all(&t.chars().take(80).collect::<String>(), artist_toks)
}

fn hex20(hash: &str) -> Option<[u8; 20]> {
    let mut out = [0u8; 20];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(hash.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

async fn udp_roundtrip(sock: &UdpSocket, req: &[u8], buf: &mut [u8]) -> Result<usize> {
    for _ in 0..2 {
        sock.send(req).await?;
        if let Ok(r) = tokio::time::timeout(Duration::from_millis(2500), sock.recv(buf)).await {
            return Ok(r?);
        }
    }
    bail!("el tracker no responde")
}

fn rand_u32() -> u32 {
    uuid::Uuid::new_v4().as_u128() as u32
}

fn peer_id() -> &'static [u8; 20] {
    static ID: OnceLock<[u8; 20]> = OnceLock::new();
    ID.get_or_init(|| {
        let mut id = *b"-DM0001-000000000000";
        id[8..].copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..12]);
        id
    })
}

/// Our public IPv4: trackers list us too once we've announced, and counting
/// ourselves as a source would be a lie.
async fn own_ip(client: &reqwest::Client) -> Option<Ipv4Addr> {
    static IP: tokio::sync::OnceCell<Option<Ipv4Addr>> = tokio::sync::OnceCell::const_new();
    *IP.get_or_init(|| async {
        let text = client.get("https://api.ipify.org").send().await.ok()?.text().await.ok()?;
        text.trim().parse().ok()
    })
    .await
}

/// Asks one tracker (BEP 15) for peers of `hash`. We announce as a leecher
/// and immediately send "stopped" so we don't linger in the swarm.
async fn tracker_peers(tracker: &str, hash: &[u8; 20]) -> Result<Vec<SocketAddrV4>> {
    let addr: SocketAddr = tokio::net::lookup_host(tracker).await?.find(SocketAddr::is_ipv4).context("sin IPv4")?;
    let sock = UdpSocket::bind("0.0.0.0:0").await?;
    sock.connect(addr).await?;
    let mut buf = [0u8; 4096];

    let tid = rand_u32();
    let mut req = Vec::with_capacity(16);
    req.extend(0x41727101980u64.to_be_bytes());
    req.extend(0u32.to_be_bytes());
    req.extend(tid.to_be_bytes());
    let n = udp_roundtrip(&sock, &req, &mut buf).await?;
    if n < 16 || buf[0..4] != [0, 0, 0, 0] || buf[4..8] != tid.to_be_bytes() {
        bail!("respuesta de conexión inválida");
    }
    let conn_id: [u8; 8] = buf[8..16].try_into().unwrap();

    let announce = |event: u32| {
        let mut req = Vec::with_capacity(98);
        req.extend(conn_id);
        req.extend(1u32.to_be_bytes());
        req.extend(rand_u32().to_be_bytes());
        req.extend(hash);
        req.extend(peer_id());
        req.extend(0u64.to_be_bytes()); // downloaded
        req.extend((1u64 << 30).to_be_bytes()); // left: we are a leecher
        req.extend(0u64.to_be_bytes()); // uploaded
        req.extend(event.to_be_bytes());
        req.extend(0u32.to_be_bytes()); // ip: sender's
        req.extend(rand_u32().to_be_bytes()); // key
        req.extend(50i32.to_be_bytes()); // num_want
        req.extend(6881u16.to_be_bytes());
        req
    };
    let n = udp_roundtrip(&sock, &announce(2), &mut buf).await?;
    if n < 20 || buf[0..4] != 1u32.to_be_bytes() {
        bail!("respuesta de announce inválida");
    }
    let peers = buf[20..n]
        .chunks_exact(6)
        .map(|c| SocketAddrV4::new(Ipv4Addr::new(c[0], c[1], c[2], c[3]), u16::from_be_bytes([c[4], c[5]])))
        .collect();
    // Leave the swarm; the reply doesn't matter.
    let _ = sock.send(&announce(3)).await;
    Ok(peers)
}

/// BitTorrent handshake with one peer. `Some(true)` = it has every piece.
async fn probe_peer(addr: SocketAddrV4, hash: &[u8; 20]) -> Option<bool> {
    let io = async {
        let mut stream = TcpStream::connect(addr).await.ok()?;
        let mut hs = Vec::with_capacity(68);
        hs.push(19u8);
        hs.extend(b"BitTorrent protocol");
        hs.extend([0, 0, 0, 0, 0, 0, 0, 0x04]); // fast extension (have-all/none)
        hs.extend(hash);
        hs.extend(peer_id());
        stream.write_all(&hs).await.ok()?;
        let mut reply = [0u8; 68];
        stream.read_exact(&mut reply).await.ok()?;
        if reply[0] != 19 || &reply[1..20] != b"BitTorrent protocol" || &reply[28..48] != hash {
            return None;
        }
        // Peers announce what they have right after the handshake.
        for _ in 0..4 {
            let mut len = [0u8; 4];
            if stream.read_exact(&mut len).await.is_err() {
                break;
            }
            let len = u32::from_be_bytes(len) as usize;
            if len == 0 {
                continue;
            }
            if len > 1 << 20 {
                break;
            }
            let mut msg = vec![0u8; len];
            stream.read_exact(&mut msg).await.ok()?;
            match msg[0] {
                5 => return Some(bitfield_is_full(&msg[1..])),
                0x0E => return Some(true),  // have all
                0x0F => return Some(false), // have none
                _ => {}
            }
        }
        Some(false)
    };
    tokio::time::timeout(Duration::from_secs(5), io).await.ok()?
}

/// A seed's bitfield is all ones, except padding zeros at the very end.
fn bitfield_is_full(bits: &[u8]) -> bool {
    let Some((last, rest)) = bits.split_last() else { return false };
    rest.iter().all(|b| *b == 0xFF) && *last != 0 && last.leading_ones() + last.trailing_zeros() == 8
}

/// Peers that actually answered for a torrent.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swarm {
    /// Peers confirming they have the complete torrent.
    pub seeds: u32,
    /// Reachable peers with only part of it.
    pub partial: u32,
}

async fn verify_one(hash: &str, own: Option<Ipv4Addr>) -> Swarm {
    let Some(h) = hex20(hash) else { return Swarm::default() };
    let rounds = TRACKERS.iter().map(|t| tracker_peers(t, &h));
    let mut peers: Vec<SocketAddrV4> = vec![];
    for list in futures::future::join_all(rounds).await.into_iter().flatten() {
        for p in list {
            if Some(*p.ip()) != own && !peers.contains(&p) {
                peers.push(p);
            }
        }
    }
    peers.truncate(25);
    let mut answers: futures::stream::FuturesUnordered<_> = peers.into_iter().map(|p| probe_peer(p, &h)).collect();
    let mut swarm = Swarm::default();
    while let Some(a) = answers.next().await {
        match a {
            Some(true) => swarm.seeds += 1,
            Some(false) => swarm.partial += 1,
            None => {}
        }
        // A handful of confirmed seeds is proof enough; don't wait for stragglers.
        if swarm.seeds >= MANY_SEEDS {
            break;
        }
    }
    swarm
}

/// Connects to each torrent's peers to see who really has it. Results
/// arrive as each torrent finishes, so callers can stream them.
pub async fn verify_stream(
    client: &reqwest::Client,
    hashes: Vec<String>,
) -> impl futures::Stream<Item = (String, Swarm)> + '_ {
    let own = own_ip(client).await;
    futures::stream::iter(hashes)
        .map(move |h| async move {
            let swarm = verify_one(&h, own).await;
            (h, swarm)
        })
        .buffer_unordered(VERIFY_CONCURRENCY)
}

pub async fn verify(client: &reqwest::Client, hashes: &[String]) -> HashMap<String, Swarm> {
    verify_stream(client, hashes.to_vec()).await.collect().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_infohash_forms() {
        let hex = "magnet:?xt=urn:btih:14F5395943F671EB5E7A5BFF15199878228E7257&dn=x";
        assert_eq!(infohash(hex).as_deref(), Some("14f5395943f671eb5e7a5bff15199878228e7257"));
        // Same hash in base32.
        let b32 = "magnet:?xt=urn:btih:CT2TSWKD6ZY6WXT2LP7RKGMYPARI44SX";
        assert_eq!(infohash(b32).as_deref(), Some("14f5395943f671eb5e7a5bff15199878228e7257"));
        assert!(infohash("magnet:?dn=nada").is_none());
    }

    #[test]
    fn detects_complete_bitfields() {
        assert!(bitfield_is_full(&[0xFF, 0xFF, 0b1110_0000]));
        assert!(bitfield_is_full(&[0xFF]));
        assert!(!bitfield_is_full(&[0xFF, 0b1011_0000]));
        assert!(!bitfield_is_full(&[0xFE, 0xFF]));
        assert!(!bitfield_is_full(&[]));
    }

    #[test]
    fn rejects_keyword_spam() {
        let toks = vec!["perkele".to_string()];
        assert!(is_relevant("Perkele_-_Perkele_Forever-Retail-2010-JD", &toks));
        let spam = format!("2TB VIP VIDEO LINKS {} perkele", "palabra ".repeat(30));
        assert!(!is_relevant(&spam, &toks));
    }

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size(&Value::from("1.5 MB")), 1_572_864);
        assert_eq!(parse_size(&Value::from("1.38GB")), 1_481_763_717);
        assert_eq!(parse_size(&Value::from("2 GiB")), 2 << 30);
        assert_eq!(parse_size(&Value::from(76317701u64)), 76317701);
        assert_eq!(parse_size(&Value::from("76317701")), 76317701);
    }
}
