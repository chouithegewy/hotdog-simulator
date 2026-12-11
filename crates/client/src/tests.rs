// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
use super::*;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("hotdog-client-test-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Publishes `files` (path, bytes) as `release` under `root`, as tools/publish-native.sh does.
fn publish(root: &Path, release: &str, files: &[(&str, &[u8])]) {
    let base = root.join("native").join(PLATFORM);
    fs::create_dir_all(base.join("blobs")).unwrap();
    let mut entries = vec![];
    for (path, bytes) in files {
        let sha = sum(bytes);
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        gz.write_all(bytes).unwrap();
        fs::write(base.join("blobs").join(format!("{sha}.gz")), gz.finish().unwrap()).unwrap();
        let cpu = path.rsplit('-').next().filter(|c| path.starts_with("bin/") && (*c == "v2" || *c == "v3"));
        entries.push(serde_json::json!({"path": path, "size": bytes.len(), "sha256": sha, "exec": path.starts_with("bin/"), "cpu": cpu}));
    }
    fs::write(base.join("manifest.json"), serde_json::json!({"format": "hotdog-native", "version": 1, "release": release, "files": entries}).to_string()).unwrap();
}

/// A server of the files under `root`, which also says what was asked of it. Returns its address.
fn serve(root: PathBuf) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let log = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = vec![];
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                request.push(byte[0]);
            }
            let path = String::from_utf8_lossy(&request).split(' ').nth(1).unwrap_or("/").to_string();
            log.lock().unwrap().push(path.clone());
            match fs::read(root.join(path.trim_start_matches('/'))) {
                Ok(body) => {
                    let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes());
                    let _ = stream.write_all(&body);
                }
                Err(_) => {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                }
            }
        }
    });
    (address, asked)
}

fn quiet() -> impl FnMut(&str) {
    |_| {}
}

#[test]
fn a_first_start_fetches_the_build_for_this_processor_and_the_next_fetches_nothing() {
    let (root, home) = (scratch("root"), scratch("home"));
    publish(&root, "one", &[("bin/hotdog-simulator-v2", b"game for v2"), ("bin/hotdog-simulator-v3", b"game for v3"), ("assets/maps/a.json", b"{}"), ("README.md", b"read me")]);
    let (address, asked) = serve(root);
    let (folder, game, outcome) = update(&address, &home, "v3", &mut quiet()).unwrap();
    assert_eq!(outcome, Outcome::Updated { files: 3, bytes: 11 + 2 + 7 });
    assert_eq!(game, folder.join("bin/hotdog-simulator-v3"));
    assert_eq!(fs::read(&game).unwrap(), b"game for v3");
    assert_eq!(fs::read(folder.join("assets/maps/a.json")).unwrap(), b"{}");
    assert!(!folder.join("bin/hotdog-simulator-v2").exists(), "the other level's build is not fetched");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(&game).unwrap().permissions().mode() & 0o111, 0o111);
    assert_eq!(fs::metadata(folder.join("README.md")).unwrap().permissions().mode() & 0o111, 0);
    assert_eq!(installed(&home).unwrap().0, folder);

    asked.lock().unwrap().clear();
    assert_eq!(update(&address, &home, "v3", &mut quiet()).unwrap().2, Outcome::Current);
    assert_eq!(*asked.lock().unwrap(), vec![format!("/native/{PLATFORM}/manifest.json")]);
}

#[test]
fn a_new_build_fetches_only_what_changed_and_keeps_one_build_back() {
    let (root, home) = (scratch("root"), scratch("home"));
    let asset = vec![7u8; 100_000];
    publish(&root, "one", &[("bin/hotdog-simulator-v3", b"first game"), ("assets/big.png", &asset), ("assets/gone.txt", b"only in one")]);
    let (address, asked) = serve(root.clone());
    update(&address, &home, "v3", &mut quiet()).unwrap();
    let gone = sum(b"only in one");

    publish(&root, "two", &[("bin/hotdog-simulator-v3", b"second game"), ("assets/big.png", &asset)]);
    asked.lock().unwrap().clear();
    let (folder, game, outcome) = update(&address, &home, "v3", &mut quiet()).unwrap();
    assert_eq!(outcome, Outcome::Updated { files: 1, bytes: 11 });
    assert_eq!(asked.lock().unwrap().len(), 2, "the manifest and the one changed file: {:?}", asked.lock().unwrap());
    assert_eq!(fs::read(&game).unwrap(), b"second game");
    assert_eq!(fs::read(folder.join("assets/big.png")).unwrap(), asset);
    assert!(home.join("versions/one/bin/hotdog-simulator-v3").is_file(), "the build before is kept");
    assert!(home.join("blobs").join(&gone).is_file(), "and what it alone uses");

    publish(&root, "three", &[("bin/hotdog-simulator-v3", b"third game"), ("assets/big.png", &asset)]);
    update(&address, &home, "v3", &mut quiet()).unwrap();
    assert!(!home.join("versions/one").exists(), "two builds back is removed");
    assert!(!home.join("blobs").join(&gone).exists(), "with the files only it used");
    assert!(home.join("versions/two").is_dir() && home.join("blobs").join(sum(b"second game")).is_file());
}

#[test]
fn a_file_that_is_not_what_the_manifest_names_is_refused_and_the_build_here_stays() {
    let (root, home) = (scratch("root"), scratch("home"));
    publish(&root, "one", &[("bin/hotdog-simulator-v3", b"honest game")]);
    let (address, _) = serve(root.clone());
    update(&address, &home, "v3", &mut quiet()).unwrap();

    // The second build's game is swapped on the server for other bytes of the same length, then for longer ones.
    publish(&root, "two", &[("bin/hotdog-simulator-v3", b"another game")]);
    let blob = root.join("native").join(PLATFORM).join("blobs").join(format!("{}.gz", sum(b"another game")));
    for forged in [&b"tampered one"[..], &b"tampered and longer"[..]] {
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        gz.write_all(forged).unwrap();
        fs::write(&blob, gz.finish().unwrap()).unwrap();
        let error = update(&address, &home, "v3", &mut quiet()).unwrap_err();
        assert!(error.contains("manifest"), "{error}");
        let (folder, m) = installed(&home).unwrap();
        assert_eq!(m.release, "one");
        assert_eq!(fs::read(folder.join("bin/hotdog-simulator-v3")).unwrap(), b"honest game");
        assert_eq!(fs::read_dir(home.join("blobs")).unwrap().count(), 1, "nothing of the refused file is left");
    }
}

#[test]
fn a_server_that_cannot_be_reached_or_publishes_nothing_is_an_error_that_leaves_the_build_here() {
    let (root, home) = (scratch("root"), scratch("home"));
    publish(&root, "one", &[("bin/hotdog-simulator-v3", b"game")]);
    let (address, _) = serve(root.clone());
    update(&address, &home, "v3", &mut quiet()).unwrap();
    fs::remove_file(root.join("native").join(PLATFORM).join("manifest.json")).unwrap();
    assert!(update(&address, &home, "v3", &mut quiet()).unwrap_err().contains("404"));
    // (A port nothing listens on.)
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    assert!(update(&format!("http://{closed}"), &home, "v3", &mut quiet()).is_err());
    assert_eq!(installed(&home).unwrap().1.release, "one");
    // A build with no game for this processor's level is refused too.
    assert!(update(&address, &scratch("other"), "v2", &mut quiet()).is_err());
}

#[test]
fn a_build_folder_that_was_interrupted_or_lost_a_file_is_made_again() {
    let (root, home) = (scratch("root"), scratch("home"));
    publish(&root, "one", &[("bin/hotdog-simulator-v3", b"game"), ("assets/a.txt", b"a")]);
    let (address, asked) = serve(root);
    let (folder, ..) = update(&address, &home, "v3", &mut quiet()).unwrap();
    fs::remove_file(folder.join("assets/a.txt")).unwrap();
    asked.lock().unwrap().clear();
    assert_eq!(update(&address, &home, "v3", &mut quiet()).unwrap().2, Outcome::Updated { files: 0, bytes: 0 });
    assert_eq!(fs::read(folder.join("assets/a.txt")).unwrap(), b"a");
    assert_eq!(asked.lock().unwrap().len(), 1, "its bytes were still here");
    fs::remove_file(folder.join("manifest.json")).unwrap();
    assert!(installed(&home).is_none());
    update(&address, &home, "v3", &mut quiet()).unwrap();
    assert!(installed(&home).is_some());
}

#[test]
fn a_manifest_may_name_nothing_outside_its_folder() {
    let with = |path: &str, sha: &str, release: &str| serde_json::json!({"format": "hotdog-native", "version": 1, "release": release, "files": [{"path": path, "size": 1, "sha256": sha}]}).to_string();
    let sha = "a".repeat(64);
    assert!(manifest(&with("bin/hotdog-simulator-v3", &sha, "20261211T010203Z-abc1234")).is_ok());
    for path in ["../x", "/etc/passwd", "a//b", "a/../b", ".hidden", "a/.b", "", "a/", "a b", "a\\b", "manifest.json", "é"] {
        assert!(manifest(&with(path, &sha, "one")).is_err(), "{path:?}");
    }
    for release in ["", "..", ".x", "a/b", "a b"] {
        assert!(manifest(&with("a", &sha, release)).is_err(), "{release:?}");
    }
    for sha in ["", "abc", &"A".repeat(64), &"g".repeat(64), &format!("../{}", "a".repeat(61))] {
        assert!(manifest(&with("a", sha, "one")).is_err(), "{sha:?}");
    }
    assert!(manifest(&with("a", &sha, "one").replace("\"version\":1", "\"version\":2")).unwrap_err().contains("newer client"));
    let twice = serde_json::json!({"format": "hotdog-native", "version": 1, "release": "one", "files": [{"path": "a", "size": 1, "sha256": sha}, {"path": "a", "size": 1, "sha256": sha}]});
    assert!(manifest(&twice.to_string()).is_err());
}

#[test]
fn the_games_server_is_the_one_the_build_came_from() {
    assert_eq!(socket(PUBLIC), "wss://hotdog-simulator.chilos.dev/ws");
    assert_eq!(socket("http://192.168.1.20:8141/"), "ws://192.168.1.20:8141/ws");
}
