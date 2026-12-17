//! Release list, selection, download and verification against a local HTTP
//! server (no network).
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::thread;

use semver::Version;
use sha2::{Digest, Sha256};
use svelpix_update::{Arch, Client, Error, InstallKind, Source, newer_releases, select_asset};

const PAYLOAD: &[u8] = b"pretend this is an installer";
const LIST: &str = "/repos/o/r/releases?per_page=30";

/// Serve `routes(base)` (path -> body) for up to `requests` connections and
/// return the base URL.
fn serve(routes: impl FnOnce(&str) -> Vec<(&'static str, Vec<u8>)>, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let routes = routes(&base);
    thread::spawn(move || {
        for stream in listener.incoming().take(requests) {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).map_or(true, |n| n == 0) || header == "\r\n" {
                    break;
                }
            }
            let (status, body) = match routes.iter().find(|(p, _)| *p == path) {
                Some((_, b)) => ("200 OK", b.clone()),
                None => ("404 Not Found", Vec::new()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    base
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn releases_json(base: &str, digest: Option<&str>) -> Vec<u8> {
    let digest = digest.map_or("null".to_owned(), |d| format!("\"sha256:{d}\""));
    format!(
        r#"[{{"tag_name":"v9.0.0","name":"9.0.0","body":"New things","html_url":"{base}/r","draft":false,"prerelease":false,
             "assets":[{{"name":"svelpix-9.0.0-windows-x64-unsigned.msi","browser_download_url":"{base}/f.msi","size":{size},"digest":{digest}}},
                       {{"name":"svelpix-9.0.0-windows-x64-unsigned.msi.sha256","browser_download_url":"{base}/f.msi.sha256","size":80}}]}}]"#,
        size = PAYLOAD.len()
    )
    .into_bytes()
}

fn source() -> Source {
    Source {
        owner: "o".into(),
        repo: "r".into(),
    }
}

#[test]
fn a_newer_release_downloads_and_verifies() {
    let digest = sha256_hex(PAYLOAD);
    let d2 = digest.clone();
    let base = serve(
        move |b| {
            vec![
                (LIST, releases_json(b, Some(&d2))),
                ("/f.msi", PAYLOAD.to_vec()),
            ]
        },
        2,
    );
    let client = Client::with_api(source(), &base, false);
    let releases = client.releases().expect("list");
    let newer = newer_releases(&releases, &Version::new(0, 1, 0), false);
    let asset =
        select_asset(&newer[0], "svelpix", &InstallKind::WindowsMsi, Arch::X64).expect("asset");
    let mut seen = 0;
    let d = client
        .download(
            &newer[0],
            asset,
            &mut |done, _| seen = done,
            &AtomicBool::new(false),
        )
        .expect("download");
    assert_eq!(std::fs::read(&d.path).expect("file"), PAYLOAD);
    assert_eq!(d.sha256, digest);
    assert_eq!(seen as usize, PAYLOAD.len());
    let dir = d.dir.clone();
    d.discard();
    assert!(!dir.exists());
}

#[test]
fn a_tampered_file_is_rejected_and_removed() {
    let wrong = sha256_hex(b"something else");
    let base = serve(
        move |b| {
            vec![
                (LIST, releases_json(b, None)),
                ("/f.msi.sha256", format!("{wrong}  f.msi\n").into_bytes()),
                ("/f.msi", PAYLOAD.to_vec()),
            ]
        },
        3,
    );
    let client = Client::with_api(source(), &base, false);
    let releases = client.releases().expect("list");
    let asset =
        select_asset(&releases[0], "svelpix", &InstallKind::WindowsMsi, Arch::X64).expect("asset");
    let err = client
        .download(&releases[0], asset, &mut |_, _| {}, &AtomicBool::new(false))
        .expect_err("mismatch");
    assert!(matches!(err, Error::ChecksumMismatch), "{err}");
}

#[test]
fn without_any_checksum_nothing_is_downloaded() {
    let json = String::from_utf8(releases_json("http://x", None))
        .expect("utf8")
        .replace(".msi.sha256", ".msi.sig");
    let base = serve(move |_| vec![(LIST, json.into_bytes())], 1);
    let client = Client::with_api(source(), &base, false);
    let releases = client.releases().expect("list");
    let asset =
        select_asset(&releases[0], "svelpix", &InstallKind::WindowsMsi, Arch::X64).expect("asset");
    let err = client
        .download(&releases[0], asset, &mut |_, _| {}, &AtomicBool::new(false))
        .expect_err("no checksum");
    assert!(matches!(err, Error::NoChecksum), "{err}");
}

#[test]
fn cancelling_stops_the_download() {
    let digest = sha256_hex(PAYLOAD);
    let base = serve(
        move |b| {
            vec![
                (LIST, releases_json(b, Some(&digest))),
                ("/f.msi", PAYLOAD.to_vec()),
            ]
        },
        2,
    );
    let client = Client::with_api(source(), &base, false);
    let releases = client.releases().expect("list");
    let asset =
        select_asset(&releases[0], "svelpix", &InstallKind::WindowsMsi, Arch::X64).expect("asset");
    let err = client
        .download(&releases[0], asset, &mut |_, _| {}, &AtomicBool::new(true))
        .expect_err("cancelled");
    assert!(matches!(err, Error::Cancelled), "{err}");
}

#[test]
fn plain_http_is_refused_by_default() {
    let base = serve(|_| Vec::new(), 1);
    let strict = Client::with_api(source(), &base, true);
    assert!(matches!(strict.releases(), Err(Error::Network(_))));
}

/// Real GitHub over TLS with the system certificate store:
/// `cargo test -p svelpix-update -- --ignored`.
#[test]
#[ignore = "network"]
fn live_github_release_list() {
    let client = Client::new(Source {
        owner: "sn4k3".into(),
        repo: "UVtools".into(),
    });
    let releases = client.releases().expect("GitHub reachable over TLS");
    assert!(!releases.is_empty());
    assert!(
        releases
            .iter()
            .any(|r| r.assets.iter().any(|a| a.digest.is_some()))
    );
}
