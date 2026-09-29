//! Public MEGA links: verification, folder listing and decryption.
//!
//! Files are AES-128-CTR encrypted; their names live in an attribute blob that
//! is AES-128-CBC encrypted with the same key. Folder links carry a master key
//! that decrypts (AES-ECB) every node key inside the folder.

use std::collections::HashMap;

use aes::Aes128;
use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::{Value, json};

const API: &str = "https://g.api.mega.co.nz/cs";

const B64: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// AES key + CTR nonce needed to decrypt a file's bytes.
#[derive(Clone, Copy, Debug)]
pub struct FileKey {
    pub aes: [u8; 16],
    pub nonce: [u8; 8],
}

impl FileKey {
    /// Folds a 32-byte MEGA file key into the AES key and CTR nonce.
    fn from_full(full: &[u8]) -> Result<Self> {
        if full.len() < 32 {
            bail!("clave de archivo MEGA incompleta");
        }
        let mut aes = [0u8; 16];
        for i in 0..16 {
            aes[i] = full[i] ^ full[i + 16];
        }
        let mut nonce = [0u8; 8];
        nonce.copy_from_slice(&full[16..24]);
        Ok(Self { aes, nonce })
    }
}

/// A file found inside a public folder link.
#[derive(Clone, Debug)]
pub struct FolderFile {
    pub handle: String,
    pub path: String,
    pub size: u64,
    pub key: FileKey,
}

fn b64(s: &str) -> Result<Vec<u8>> {
    B64.decode(s.trim()).context("base64 de MEGA inválido")
}

fn cipher(key: &[u8; 16]) -> Aes128 {
    Aes128::new(&Array::from(*key))
}

fn ecb_decrypt(key: &[u8; 16], data: &mut [u8]) {
    let c = cipher(key);
    for chunk in data.chunks_exact_mut(16) {
        let mut block = Array::try_from(&*chunk).expect("16-byte block");
        c.decrypt_block(&mut block);
        chunk.copy_from_slice(&block);
    }
}

/// Decrypts a node attribute blob (AES-CBC, zero IV) and returns its name.
fn decrypt_name(attr_b64: &str, key: &[u8; 16]) -> Option<String> {
    let mut data = b64(attr_b64).ok()?;
    data.resize(data.len().div_ceil(16) * 16, 0);
    let c = cipher(key);
    let mut prev = [0u8; 16];
    for chunk in data.chunks_exact_mut(16) {
        let mut cur = [0u8; 16];
        cur.copy_from_slice(chunk);
        let mut block = Array::from(cur);
        c.decrypt_block(&mut block);
        for i in 0..16 {
            chunk[i] = block[i] ^ prev[i];
        }
        prev = cur;
    }
    let text = String::from_utf8_lossy(&data);
    let json_part = text.strip_prefix("MEGA")?.trim_end_matches('\0');
    let v: Value = serde_json::from_str(json_part).ok()?;
    v.get("n")?.as_str().map(str::to_string)
}

async fn api(client: &reqwest::Client, body: Value, folder: Option<&str>) -> Result<Value> {
    let mut url = format!("{API}?id={}", rand_id());
    if let Some(f) = folder {
        url.push_str("&n=");
        url.push_str(f);
    }
    let resp: Value = client.post(&url).json(&json!([body])).send().await?.json().await?;
    let item = match resp {
        Value::Array(mut a) if !a.is_empty() => a.swap_remove(0),
        other => other,
    };
    if let Some(code) = item.as_i64() {
        bail!("{}", error_text(code));
    }
    if let Some(e) = item.get("e").and_then(Value::as_i64) {
        bail!("{}", error_text(e));
    }
    Ok(item)
}

fn rand_id() -> u32 {
    uuid::Uuid::new_v4().as_u128() as u32
}

fn error_text(code: i64) -> String {
    match code {
        -2 => "argumentos inválidos".into(),
        -9 => "el archivo ya no existe".into(),
        -11 => "acceso denegado".into(),
        -16 => "bloqueado por MEGA (retirado)".into(),
        -17 => "límite de transferencia superado".into(),
        -18 => "no disponible temporalmente".into(),
        c => format!("error de MEGA {c}"),
    }
}

/// Verifies a public file link and returns its name, size, download URL and key.
pub async fn check_file(client: &reqwest::Client, id: &str, key: &str) -> Result<(String, u64, String, FileKey)> {
    let fk = FileKey::from_full(&b64(key)?)?;
    // g=1 makes MEGA issue a download URL, which fails for taken-down files.
    let r = api(client, json!({"a": "g", "p": id, "g": 1, "ssl": 2}), None).await?;
    let url = r["g"].as_str().filter(|u| !u.is_empty()).context("MEGA no ofrece descarga para este archivo")?;
    let name = r["at"]
        .as_str()
        .and_then(|at| decrypt_name(at, &fk.aes))
        .ok_or_else(|| anyhow!("la clave del enlace no es válida"))?;
    Ok((name, r["s"].as_u64().unwrap_or(0), url.to_string(), fk))
}

/// Lists a public folder. Returns its name and every file with its path.
pub async fn list_folder(client: &reqwest::Client, id: &str, key: &str) -> Result<(String, Vec<FolderFile>)> {
    let master: [u8; 16] =
        b64(key)?.get(..16).and_then(|k| k.try_into().ok()).context("clave de carpeta MEGA incompleta")?;
    let r = api(client, json!({"a": "f", "c": 1, "r": 1, "ca": 1}), Some(id)).await?;
    let nodes = r.get("f").and_then(Value::as_array).context("respuesta de carpeta vacía")?;

    struct Node {
        parent: String,
        name: String,
        is_file: bool,
        size: u64,
        key: Vec<u8>,
    }
    let mut map: HashMap<String, Node> = HashMap::new();
    for n in nodes {
        let (Some(h), Some(k)) = (n["h"].as_str(), n["k"].as_str()) else { continue };
        let Some(enc) = k.split('/').find_map(|part| part.split_once(':').map(|(_, v)| v)) else { continue };
        let Ok(mut node_key) = b64(enc) else { continue };
        if node_key.len() % 16 != 0 {
            continue;
        }
        ecb_decrypt(&master, &mut node_key);
        let is_file = n["t"].as_i64() == Some(0);
        let aes_key: [u8; 16] = if is_file {
            match FileKey::from_full(&node_key) {
                Ok(fk) => fk.aes,
                Err(_) => continue,
            }
        } else {
            node_key[..16].try_into().unwrap()
        };
        let name = n["a"].as_str().and_then(|a| decrypt_name(a, &aes_key)).unwrap_or_else(|| h.to_string());
        map.insert(
            h.to_string(),
            Node {
                parent: n["p"].as_str().unwrap_or("").to_string(),
                name,
                is_file,
                size: n["s"].as_u64().unwrap_or(0),
                key: node_key,
            },
        );
    }
    if map.is_empty() {
        bail!("la clave de la carpeta no es válida");
    }

    let root =
        map.iter().find(|(_, n)| !n.is_file && !map.contains_key(&n.parent)).map(|(h, n)| (h.clone(), n.name.clone()));
    let (root_handle, root_name) = root.unwrap_or_default();

    let path_of = |start: &str| {
        let mut parts = vec![];
        let mut handle = start.to_string();
        while let Some(n) = map.get(&handle) {
            if handle == root_handle {
                break;
            }
            parts.push(n.name.clone());
            handle = n.parent.clone();
        }
        parts.reverse();
        parts.join("/")
    };

    let mut files: Vec<FolderFile> = map
        .iter()
        .filter(|(_, n)| n.is_file)
        .filter_map(|(h, n)| {
            Some(FolderFile {
                handle: h.clone(),
                path: path_of(h),
                size: n.size,
                key: FileKey::from_full(&n.key).ok()?,
            })
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((root_name, files))
}

/// Download URL for a file node inside a public folder.
pub async fn node_download_url(client: &reqwest::Client, folder_id: &str, handle: &str) -> Result<String> {
    let r = api(client, json!({"a": "g", "g": 1, "n": handle, "ssl": 2}), Some(folder_id)).await?;
    Ok(r["g"].as_str().context("MEGA no devolvió URL de descarga")?.to_string())
}

/// Streaming AES-128-CTR decryptor (128-bit big-endian counter, nonce in the high half).
pub struct CtrDecryptor {
    cipher: Aes128,
    nonce: [u8; 8],
    offset: u64,
    keystream: [u8; 16],
}

impl CtrDecryptor {
    pub fn new(key: FileKey) -> Self {
        Self::at(key, 0)
    }

    /// Decryptor for data that starts `offset` bytes into the file.
    pub fn at(key: FileKey, offset: u64) -> Self {
        let mut d = Self { cipher: cipher(&key.aes), nonce: key.nonce, offset, keystream: [0; 16] };
        if !offset.is_multiple_of(16) {
            d.refill();
        }
        d
    }

    fn refill(&mut self) {
        let mut block = [0u8; 16];
        block[..8].copy_from_slice(&self.nonce);
        block[8..].copy_from_slice(&(self.offset / 16).to_be_bytes());
        let mut b = Array::from(block);
        self.cipher.encrypt_block(&mut b);
        self.keystream.copy_from_slice(&b);
    }

    pub fn apply(&mut self, data: &mut [u8]) {
        for byte in data {
            let pos = (self.offset % 16) as usize;
            if pos == 0 {
                self.refill();
            }
            *byte ^= self.keystream[pos];
            self.offset += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctr_is_chunk_independent() {
        let key = FileKey { aes: [7; 16], nonce: [3; 8] };
        let plain: Vec<u8> = (0..100u8).collect();

        let mut whole = plain.clone();
        CtrDecryptor::new(key).apply(&mut whole);

        let mut pieces = plain.clone();
        let mut d = CtrDecryptor::new(key);
        let (a, b) = pieces.split_at_mut(21);
        d.apply(a);
        d.apply(b);
        assert_eq!(whole, pieces);

        let mut tail = plain[37..].to_vec();
        CtrDecryptor::at(key, 37).apply(&mut tail);
        assert_eq!(tail, pieces[37..]);

        CtrDecryptor::new(key).apply(&mut whole);
        assert_eq!(whole, plain);
    }
}
