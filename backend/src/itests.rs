//! Integration tests: real host/download/API code paths against a mock HTTP
//! server (wiremock), with every external endpoint pointed at it.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use aes::Aes128;
use aes::cipher::{Array, BlockCipherEncrypt, KeyInit};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use tower::ServiceExt;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::api::{AppState, HostPolicy, router};
use crate::downloads::{Manager, Status};
use crate::hosts;
use crate::http::{Endpoints, Http};
use crate::links::parse_link;
use crate::search::{BlogStore, Searcher};
use crate::torrent_client::TorrentClient;
use crate::util::tokens;

/// One MPEG-1 Layer III frame header at 320 kbps / 44.1 kHz, padded.
fn mp3_320() -> Vec<u8> {
    let mut f = vec![0xFF, 0xFB, 0xE0, 0x00];
    f.resize(4096, 0x55);
    f
}

async fn mock() -> (MockServer, Http) {
    let server = MockServer::start().await;
    let http = Http::new(reqwest::Client::new(), Endpoints::all_at(&server.uri()));
    (server, http)
}

// ---------------------------------------------------------------- MediaFire

fn mf_info(name: &str, size: usize) -> Value {
    json!({"response": {"result": "Success", "file_info": {
        "filename": name, "size": size.to_string(), "password_protected": "no"
    }}})
}

#[tokio::test]
async fn mediafire_live_file_reports_quality_from_audio() {
    let (server, http) = mock().await;
    let direct = format!("{}/dl/song.mp3", server.uri());
    Mock::given(path("/mediafire/api/1.5/file/get_info.php"))
        .and(query_param("quick_key", "abcdefghijk"))
        .respond_with(ResponseTemplate::new(200).set_body_json(mf_info("song.mp3", 4096)))
        .mount(&server)
        .await;
    // The page hides the link base64-encoded, as MediaFire does nowadays.
    let page = format!(r#"<a id="downloadButton" data-scrambled-url="{}">x</a>"#, STANDARD.encode(&direct));
    Mock::given(path("/mediafire/file/abcdefghijk/file"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page))
        .mount(&server)
        .await;
    Mock::given(path("/dl/song.mp3"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(mp3_320()))
        .mount(&server)
        .await;

    let link = parse_link("https://www.mediafire.com/file/abcdefghijk/song.mp3/file").unwrap();
    let info = hosts::check(&http, &link).await.expect("link should be live");
    assert_eq!((info.name.as_str(), info.size), ("song.mp3", 4096));
    assert_eq!(info.audio.and_then(|a| a.bitrate), Some(320));
}

#[tokio::test]
async fn mediafire_blocked_file_is_rejected_even_if_api_says_ready() {
    let (server, http) = mock().await;
    Mock::given(path("/mediafire/api/1.5/file/get_info.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(mf_info("album.rar", 10)))
        .mount(&server)
        .await;
    Mock::given(path("/mediafire/file/abcdefghijk/file"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/mediafire/error.php?errno=388"))
        .mount(&server)
        .await;
    Mock::given(path("/mediafire/error.php")).respond_with(ResponseTemplate::new(200)).mount(&server).await;

    let link = parse_link("https://www.mediafire.com/file/abcdefghijk").unwrap();
    let err = hosts::check(&http, &link).await.unwrap_err().to_string();
    assert!(err.contains("bloqueó"), "{err}");
}

#[tokio::test]
async fn mediafire_unknown_key_is_rejected() {
    let (server, http) = mock().await;
    let invalid = json!({"response": {"result": "Error", "message": "Unknown or Invalid QuickKey", "error": 110}});
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200).set_body_json(invalid)).mount(&server).await;

    let link = parse_link("https://www.mediafire.com/?abcdefghijk").unwrap();
    assert!(hosts::check(&http, &link).await.is_err());
}

// --------------------------------------------------------------------- MEGA

/// A MEGA file key plus the attribute blob and content encrypted with it.
struct MegaFixture {
    key_b64: String,
    attr_b64: String,
    plain: Vec<u8>,
    encrypted: Vec<u8>,
}

fn mega_fixture(name: &str) -> MegaFixture {
    let full: Vec<u8> = (0u8..32).map(|i| i.wrapping_mul(37).wrapping_add(11)).collect();
    let mut aes_key = [0u8; 16];
    for i in 0..16 {
        aes_key[i] = full[i] ^ full[i + 16];
    }
    let nonce: [u8; 8] = full[16..24].try_into().unwrap();

    // Attributes: "MEGA{json}" zero-padded, AES-128-CBC with a zero IV.
    let mut attr = format!("MEGA{}", json!({ "n": name })).into_bytes();
    attr.resize(attr.len().div_ceil(16) * 16, 0);
    let cipher = Aes128::new(&Array::from(aes_key));
    let mut prev = [0u8; 16];
    for chunk in attr.chunks_exact_mut(16) {
        for (b, p) in chunk.iter_mut().zip(prev) {
            *b ^= p;
        }
        let mut block = Array::try_from(&*chunk).unwrap();
        cipher.encrypt_block(&mut block);
        chunk.copy_from_slice(&block);
        prev.copy_from_slice(chunk);
    }

    // AES-128-CTR done by hand here (not with the app's CtrDecryptor), so a
    // bug in the decryptor can't cancel itself out in this fixture.
    let plain = mp3_320();
    let encrypted: Vec<u8> = plain
        .chunks(16)
        .enumerate()
        .flat_map(|(i, chunk)| {
            let mut counter = [0u8; 16];
            counter[..8].copy_from_slice(&nonce);
            counter[8..].copy_from_slice(&(i as u64).to_be_bytes());
            let mut block = Array::from(counter);
            cipher.encrypt_block(&mut block);
            chunk.iter().zip(block).map(|(b, k)| b ^ k).collect::<Vec<_>>()
        })
        .collect();
    MegaFixture { key_b64: URL_SAFE_NO_PAD.encode(&full), attr_b64: URL_SAFE_NO_PAD.encode(&attr), plain, encrypted }
}

#[tokio::test]
async fn mega_file_verifies_decrypts_name_and_downloads_intact() {
    let (server, http) = mock().await;
    let fx = mega_fixture("Álbum (1982).mp3");
    let dl_url = format!("{}/megadl/blob", server.uri());
    Mock::given(method("POST"))
        .and(path("/mega/cs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "s": fx.encrypted.len(), "at": fx.attr_b64, "g": dl_url
        }])))
        .mount(&server)
        .await;
    Mock::given(path("/megadl/blob"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fx.encrypted.clone()))
        .mount(&server)
        .await;

    let link = parse_link(&format!("https://mega.nz/file/AbCdEfGh#{}", fx.key_b64)).unwrap();
    let info = hosts::check(&http, &link).await.expect("link should be live");
    assert_eq!(info.name, "Álbum (1982).mp3");
    assert_eq!(info.audio.and_then(|a| a.bitrate), Some(320), "peek must decrypt before reading");

    // Full download through the manager: bytes on disk must equal the original.
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("destino");
    let manager = Arc::new(Manager::new(
        http.clone(),
        Arc::new(TorrentClient::new(tmp.path().to_path_buf())),
        tmp.path().to_path_buf(),
        tmp.path().join("settings.json"),
    ));
    let job = manager.start(link, Some("Álbum".into()), Some(dest.clone()), Some("cover-id".into())).unwrap();
    let done = wait_for_job(&manager, &job.id).await;
    assert_eq!(done.status, Status::Done, "{:?}", done.error);
    let written = std::fs::read(dest.join("Álbum (1982).mp3")).unwrap();
    assert!(written == fx.plain, "downloaded file differs from the original");

    // The history survives a restart: a new manager on the same data folder
    // sees the finished job, cover included.
    let reopened = Manager::new(
        http.clone(),
        Arc::new(TorrentClient::new(tmp.path().to_path_buf())),
        tmp.path().to_path_buf(),
        tmp.path().join("settings.json"),
    );
    let restored = reopened.list().into_iter().find(|j| j.id == job.id).expect("job persisted");
    assert_eq!((restored.status, restored.cover.as_deref()), (Status::Done, Some("cover-id")));
    assert!(restored.finished_at.is_some());
    assert_eq!(reopened.clear_finished(), 1);
    assert!(reopened.list().is_empty());
}

#[tokio::test]
async fn running_jobs_come_back_as_interrupted_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let job = json!([{
        "id": "j1", "url": "https://mega.nz/file/AbCdEfGh#x", "name": "Disco", "status": "running",
        "bytes_total": 100, "bytes_done": 40, "files_total": 1, "files_done": 0, "current_file": "",
        "path": "", "dest": tmp.path(), "error": null, "created_at": 1
    }]);
    std::fs::write(tmp.path().join("downloads.json"), job.to_string()).unwrap();
    let (_server, http) = mock().await;
    let manager = Manager::new(
        http,
        Arc::new(TorrentClient::new(tmp.path().to_path_buf())),
        tmp.path().to_path_buf(),
        tmp.path().join("settings.json"),
    );
    let j = manager.list().pop().unwrap();
    assert_eq!(j.status, Status::Error);
    assert!(j.error.unwrap().contains("Interrumpida"));
}

#[tokio::test]
async fn mega_removed_file_is_rejected() {
    let (server, http) = mock().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([-9])))
        .mount(&server)
        .await;
    let fx = mega_fixture("x.rar");
    let link = parse_link(&format!("https://mega.nz/#!AbCdEfGh!{}", fx.key_b64)).unwrap();
    let err = hosts::check(&http, &link).await.unwrap_err().to_string();
    assert!(err.contains("ya no existe"), "{err}");
}

async fn wait_for_job(manager: &Manager, id: &str) -> crate::downloads::Job {
    for _ in 0..100 {
        let job = manager.list().into_iter().find(|j| j.id == id).unwrap();
        if matches!(job.status, Status::Done | Status::Error | Status::Cancelled) {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("download did not finish in time");
}

// --------------------------------------------------------------- Pixeldrain

#[tokio::test]
async fn pixeldrain_live_and_missing_files() {
    let (server, http) = mock().await;
    Mock::given(path("/pixeldrain/api/file/AbC123xy/info"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"name": "Disco.mp3", "size": 4096})))
        .mount(&server)
        .await;
    Mock::given(path("/pixeldrain/api/file/AbC123xy"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(mp3_320()))
        .mount(&server)
        .await;
    Mock::given(path("/pixeldrain/api/file/Gone0000/info"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let ok = hosts::check(&http, &parse_link("https://pixeldrain.com/u/AbC123xy").unwrap()).await.unwrap();
    assert_eq!((ok.name.as_str(), ok.audio.and_then(|a| a.bitrate)), ("Disco.mp3", Some(320)));
    assert!(hosts::check(&http, &parse_link("https://pixeldrain.com/u/Gone0000").unwrap()).await.is_err());
}

// ----------------------------------------------------------------- Torrents

#[tokio::test]
async fn torrent_search_keeps_relevant_hits_only() {
    let (server, http) = mock().await;
    let spam = format!("2TB VIP LINKS {} perkele", "palabra ".repeat(30));
    Mock::given(path("/apibay/q.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "1", "name": "Perkele - Längtan (2008) FLAC", "info_hash": "14F5395943F671EB5E7A5BFF15199878228E7257",
             "size": "300000000", "seeders": "3", "leechers": "1"},
            {"id": "2", "name": spam, "info_hash": "E770B1E0C598BB8E88ADA1A9937111E5DFFC4208",
             "size": "10", "seeders": "9", "leechers": "0"},
            {"id": "3", "name": "Otra banda - Disco", "info_hash": "70366A6934000000000000000000000000000000",
             "size": "10", "seeders": "5", "leechers": "0"},
            {"id": "0", "name": "No results returned", "info_hash": "0000000000000000000000000000000000000000"}
        ])))
        .mount(&server)
        .await;

    let hits = crate::torrents::search(&http, None, &["perkele".into()], &tokens("perkele")).await;
    assert_eq!(hits.len(), 1, "{:?}", hits.iter().map(|h| &h.title).collect::<Vec<_>>());
    assert_eq!(hits[0].hash, "14f5395943f671eb5e7a5bff15199878228e7257");
    assert!(hits[0].magnet.contains("tr="), "magnet should carry our trackers");
}

// ---------------------------------------------------------------------- API

fn app(tmp: &Path, http: Http) -> axum::Router {
    let torrents = Arc::new(TorrentClient::new(tmp.to_path_buf()));
    let state = AppState {
        genres: Arc::new(crate::genres::Genres::new(reqwest::Client::new(), tmp.to_path_buf())),
        searcher: Arc::new(Searcher::new(http.clone(), BlogStore::load(tmp.join("blogs.txt")))),
        downloads: Arc::new(Manager::new(http, torrents.clone(), tmp.to_path_buf(), tmp.join("settings.json"))),
        torrents,
    };
    router(state, None, HostPolicy::default())
}

async fn call(app: &axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn get(uri: &str, host: &str) -> Request<Body> {
    Request::get(uri).header("host", host).body(Body::empty()).unwrap()
}

fn json_req(m: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(m)
        .uri(uri)
        .header("host", "localhost:8787")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn api_refuses_foreign_host_headers() {
    let tmp = tempfile::tempdir().unwrap();
    let (_server, http) = mock().await;
    let app = app(tmp.path(), http);
    for ok in ["localhost:8787", "127.0.0.1:8787", "[::1]:8787", "localhost"] {
        assert_eq!(call(&app, get("/api/health", ok)).await.0, StatusCode::OK, "{ok}");
    }
    // DNS rebinding: an attacker domain resolving to 127.0.0.1.
    for bad in ["evil.example:8787", "127.0.0.1.evil.example", "localhost.evil.example", ""] {
        assert_eq!(call(&app, get("/api/health", bad)).await.0, StatusCode::FORBIDDEN, "{bad}");
    }
}

#[tokio::test]
async fn api_validates_links_and_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    let (_server, http) = mock().await;
    let app = app(tmp.path(), http);

    let (status, body) = call(&app, json_req("POST", "/api/check", json!({"url": "https://example.com/x"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // The app folder itself is never a valid destination.
    let inside = std::env::current_dir().unwrap().join("descargas");
    let (status, body) =
        call(&app, json_req("PUT", "/api/settings", json!({"download_dir": inside.display().to_string()}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("fuera"), "{body}");
    assert!(!inside.exists(), "a rejected folder must not be created");

    let (status, _) = call(&app, json_req("PUT", "/api/settings", json!({"download_dir": "relativa"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let outside = tmp.path().join("musica");
    let (status, body) =
        call(&app, json_req("PUT", "/api/settings", json!({"download_dir": outside.display().to_string()}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(outside.is_dir());
}

#[tokio::test]
async fn api_folder_browser_lists_and_creates_folders() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("Rock")).unwrap();
    std::fs::create_dir(tmp.path().join(".oculta")).unwrap();
    let (_server, http) = mock().await;
    let app = app(tmp.path(), http);

    let uri = format!("/api/fs?path={}", urlencoding::encode(&tmp.path().display().to_string()));
    let (status, body) = call(&app, get(&uri, "localhost:8787")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["dirs"], json!(["Rock"]), "hidden folders are skipped");

    let parent = tmp.path().display().to_string();
    let (status, _) =
        call(&app, json_req("POST", "/api/fs/mkdir", json!({"parent": parent, "name": "../fuera"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, json_req("POST", "/api/fs/mkdir", json!({"parent": parent, "name": "Punk"}))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(tmp.path().join("Punk").is_dir());
}

// ------------------------------------------------------------- Google Drive

fn drive_file(name: &str, len: usize) -> ResponseTemplate {
    ResponseTemplate::new(206)
        .insert_header("content-type", "audio/mpeg")
        .insert_header("content-disposition", format!("attachment; filename=\"{name}\"").as_str())
        .insert_header("content-range", format!("bytes 0-0/{len}").as_str())
        .set_body_bytes(mp3_320())
}

#[tokio::test]
async fn google_drive_public_and_private_files() {
    let (server, http) = mock().await;
    Mock::given(path("/gdrive-dl/download"))
        .and(query_param("id", "1PublicFileId0000000000"))
        .respond_with(drive_file("01 Ska.mp3", 7_340_032))
        .mount(&server)
        .await;
    Mock::given(path("/gdrive-dl/download"))
        .and(query_param("id", "1PrivateFileId000000000"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("<html>Sign in</html>", "text/html; charset=utf-8"))
        .mount(&server)
        .await;

    let ok = hosts::check(&http, &parse_link("https://drive.google.com/file/d/1PublicFileId0000000000/view").unwrap())
        .await
        .unwrap();
    assert_eq!((ok.name.as_str(), ok.size), ("01 Ska.mp3", 7_340_032));
    assert_eq!(ok.audio.and_then(|a| a.bitrate), Some(320));

    let err = hosts::check(&http, &parse_link("https://drive.google.com/file/d/1PrivateFileId000000000/view").unwrap())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Google Drive"), "{err}");
}

#[tokio::test]
async fn google_drive_folder_lists_subfolders_with_resource_keys() {
    let (server, http) = mock().await;
    let root = r#"<html><title>Cock Sparrer - Shock Troops</title>
        <div class="flip-entry" id="entry-1TrackOneId000000000"><a href="https://drive.google.com/file/d/1TrackOneId000000000/view?usp=drive_web&amp;resourcekey=0-abc"><div class="flip-entry-title">01 Where Are They Now.mp3</div></a></div>
        <div class="flip-entry" id="entry-1SubFolderId00000000"><a href="https://drive.google.com/drive/folders/1SubFolderId00000000"><div class="flip-entry-title">Bonus</div></a></div></html>"#;
    let sub = r#"<html><title>Bonus</title>
        <div class="flip-entry" id="entry-1TrackTwoId000000000"><a href="https://drive.google.com/file/d/1TrackTwoId000000000/view"><div class="flip-entry-title">02 Riot Squad.mp3</div></a></div></html>"#;
    Mock::given(path("/gdrive/embeddedfolderview"))
        .and(query_param("id", "1FolderId0000000000000"))
        .respond_with(ResponseTemplate::new(200).set_body_string(root))
        .mount(&server)
        .await;
    Mock::given(path("/gdrive/embeddedfolderview"))
        .and(query_param("id", "1SubFolderId00000000"))
        .respond_with(ResponseTemplate::new(200).set_body_string(sub))
        .mount(&server)
        .await;
    Mock::given(path("/gdrive-dl/download")).respond_with(drive_file("x.mp3", 4096)).mount(&server).await;

    let link = parse_link("https://drive.google.com/drive/folders/1FolderId0000000000000").unwrap();
    let info = hosts::check(&http, &link).await.unwrap();
    assert_eq!(info.name, "Cock Sparrer - Shock Troops");
    let names: Vec<&str> = info.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["01 Where Are They Now.mp3", "Bonus/02 Riot Squad.mp3"]);

    let plan = hosts::plan(&http, &link).await.unwrap();
    let hosts::Source::Direct { url } = &plan.files[0].source else { panic!("direct source expected") };
    assert!(url.contains("id=1TrackOneId000000000") && url.contains("resourcekey=0-abc"), "{url}");
}

// --------------------------------------------------------- Internet Archive

fn ia_item(restricted: bool) -> Value {
    json!({
        "metadata": { "title": "Shock Troops", "creator": "Cock Sparrer", "access-restricted-item": restricted.to_string() },
        "files": [
            { "name": "01.flac", "size": "31000000", "format": "Flac" },
            { "name": "02.flac", "size": "29000000", "format": "Flac" },
            { "name": "01.mp3", "size": "7000000", "format": "VBR MP3" },
            { "name": "02.mp3", "size": "6500000", "format": "VBR MP3" },
            { "name": "cover.png", "size": "90000", "format": "PNG" }
        ]
    })
}

#[tokio::test]
async fn internet_archive_items_split_by_format_and_skip_lending() {
    let (server, http) = mock().await;
    Mock::given(path("/archive/metadata/shock-troops"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ia_item(false)))
        .mount(&server)
        .await;
    Mock::given(path("/archive/metadata/lent-only"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ia_item(true)))
        .mount(&server)
        .await;
    Mock::given(path("/archive/download/shock-troops/01.flac"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"fLaC".to_vec()))
        .mount(&server)
        .await;
    Mock::given(path("/archive/download/shock-troops/01.mp3"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(mp3_320()))
        .mount(&server)
        .await;

    let flac =
        hosts::check(&http, &parse_link("https://archive.org/details/shock-troops#flac").unwrap()).await.unwrap();
    assert_eq!(flac.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["01.flac", "02.flac"]);
    assert_eq!(flac.size, 60_000_000);

    let mp3 = hosts::check(&http, &parse_link("https://archive.org/details/shock-troops#mp3").unwrap()).await.unwrap();
    assert_eq!(mp3.files.len(), 2);
    assert_eq!(mp3.audio.and_then(|a| a.bitrate), Some(320));

    let lent =
        hosts::check(&http, &parse_link("https://archive.org/details/lent-only#flac").unwrap()).await.unwrap_err();
    assert!(lent.to_string().contains("presta"), "{lent}");
}

#[tokio::test]
async fn internet_archive_search_keeps_the_artists_items() {
    let (server, http) = mock().await;
    Mock::given(path("/archive/advancedsearch.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"response": {"docs": [
            {"identifier": "shock-troops", "creator": "Cock Sparrer"},
            {"identifier": "tribute", "creator": ["Various", "Cock Sparrer"]},
            {"identifier": "other", "creator": "The Business"}
        ]}})))
        .mount(&server)
        .await;
    let ids = hosts::archive::search(&http, "Cock Sparrer", 10).await.unwrap();
    assert_eq!(ids, ["shock-troops", "tribute"]);
}
