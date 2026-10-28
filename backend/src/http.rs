//! Shared HTTP client plus the base URLs of every external service, so tests
//! can point the whole app at mock servers.

use std::ops::Deref;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub mega_api: String,
    pub mediafire_api: String,
    pub mediafire_web: String,
    pub pixeldrain_api: String,
    pub apibay: String,
    pub ipify: String,
    pub gdrive_web: String,
    pub gdrive_download: String,
    pub archive: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            mega_api: "https://g.api.mega.co.nz/cs".into(),
            mediafire_api: "https://www.mediafire.com/api/1.5".into(),
            mediafire_web: "https://www.mediafire.com".into(),
            pixeldrain_api: "https://pixeldrain.com/api".into(),
            apibay: "https://apibay.org".into(),
            ipify: "https://api.ipify.org".into(),
            gdrive_web: "https://drive.google.com".into(),
            gdrive_download: "https://drive.usercontent.google.com".into(),
            archive: "https://archive.org".into(),
        }
    }
}

impl Endpoints {
    /// Every service rooted at one base URL (a mock server in tests).
    #[cfg(test)]
    pub fn all_at(base: &str) -> Self {
        Self {
            mega_api: format!("{base}/mega/cs"),
            mediafire_api: format!("{base}/mediafire/api/1.5"),
            mediafire_web: format!("{base}/mediafire"),
            pixeldrain_api: format!("{base}/pixeldrain/api"),
            apibay: format!("{base}/apibay"),
            ipify: format!("{base}/ipify"),
            gdrive_web: format!("{base}/gdrive"),
            gdrive_download: format!("{base}/gdrive-dl"),
            archive: format!("{base}/archive"),
        }
    }
}

/// `reqwest::Client` plus endpoints; derefs to the client.
#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    pub ep: Arc<Endpoints>,
}

impl Http {
    pub fn new(client: reqwest::Client, ep: Endpoints) -> Self {
        Self { client, ep: Arc::new(ep) }
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

impl Deref for Http {
    type Target = reqwest::Client;
    fn deref(&self) -> &reqwest::Client {
        &self.client
    }
}
