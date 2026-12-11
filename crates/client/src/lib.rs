// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The Linux client that keeps itself current (`hotdog-client`): the one program a player keeps. At every start it asks
//! the server which build of the game it publishes, fetches whatever of it this machine has not got, and runs it; when
//! the server cannot be reached it runs the build it fetched last. A new build of the game is therefore played at its
//! next start with nothing reinstalled, and this program itself changes only when what is below changes.
//!
//! **What the server publishes** (tools/publish-native.sh writes it from the Linux package; the server hands it out
//! under `/native/`, crates/server statics.rs), at `SOURCE/native/linux-x86_64/`:
//!
//! - `manifest.json`: `{format: "hotdog-native", version: 1, release, files: [{path, size, sha256, exec?, cpu?}]}`.
//!   `release` names the build; each file of the package has its path in it, its length, the SHA-256 of its bytes,
//!   whether it is a program, and for the game's two builds which processors it is for (`cpu`: "v2" or "v3", the
//!   launchers' levels; a file for the other level is not fetched);
//! - `blobs/SHA256.gz`: each file's bytes, gzipped, named by their SHA-256, so a file that a new build did not change
//!   (most of the assets, usually) is never fetched again.
//!
//! **What this keeps**, in `$XDG_DATA_HOME/hotdog-simulator/client` (`~/.local/share/...`; `--update-dir` or
//! `HOTDOG_CLIENT_DIR` names another):
//!
//! - `blobs/SHA256`: each file fetched, checked against its SHA-256 and length before it is kept under that name;
//! - `versions/RELEASE/`: the build as a folder, its files hard links to the blobs (copies where links cannot be made),
//!   with `manifest.json` written last: a folder without one was interrupted and is made again;
//! - `current`: the release to run. The one before it is kept too; older ones, and blobs no kept release uses, go.
//!
//! **Trust**: the manifest comes over https from the server whose address is compiled in (or the one the player
//! named), and every file must match the manifest's SHA-256, so what runs is what that server published. Nothing is
//! signed beyond that: whoever controls the server controls what this runs, as with the web page.
//!
//! Paths in a manifest are checked before anything is written: relative, of plain characters, no part starting with a
//! dot, so nothing outside the release's folder can be named.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The public server (the game's own: src/runtime.rs `PUBLIC_SERVER`).
pub const PUBLIC: &str = "https://hotdog-simulator.chilos.dev";
pub const PLATFORM: &str = "linux-x86_64";
/// The most a manifest may be, hold and add up to; and the seconds the manifest and one file may take to arrive.
const MANIFEST_MOST: u64 = 4 << 20;
const FILES_MOST: usize = 8192;
const BYTES_MOST: u64 = 4 << 30;
const ASK_SECONDS: u64 = 12;
const FETCH_SECONDS: u64 = 3600;

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub exec: bool,
    #[serde(default)]
    pub cpu: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub release: String,
    pub files: Vec<Entry>,
}

fn plain(part: &str) -> bool {
    !part.is_empty() && !part.starts_with('.') && part.len() <= 120 && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// A manifest out of its text, or what is wrong with it.
pub fn manifest(text: &str) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_str(text).map_err(|e| format!("the manifest cannot be read: {e}"))?;
    if m.format != "hotdog-native" || m.version != 1 {
        return Err(format!("the manifest is of a kind this client does not know ({} {}): a newer client is needed", m.format, m.version));
    }
    if !plain(&m.release) || m.release.len() > 80 {
        return Err(format!("the manifest's release has no usable name: {:?}", m.release));
    }
    if m.files.is_empty() || m.files.len() > FILES_MOST || m.files.iter().map(|f| f.size).fold(0u64, u64::saturating_add) > BYTES_MOST {
        return Err("the manifest lists no files, or too many, or too much".into());
    }
    let mut seen = HashSet::new();
    for f in &m.files {
        if f.path.len() > 400 || !f.path.split('/').all(plain) || f.path == "manifest.json" || !seen.insert(f.path.as_str()) {
            return Err(format!("the manifest names a file this client will not write: {:?}", f.path));
        }
        if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(format!("the manifest's SHA-256 of {} is not one", f.path));
        }
        if f.cpu.as_deref().is_some_and(|c| c != "v2" && c != "v3") {
            return Err(format!("the manifest's processor level of {} is not v2 or v3", f.path));
        }
    }
    Ok(m)
}

impl Manifest {
    /// The files a machine of this level needs: all but those for another level.
    pub fn wanted<'a>(&'a self, level: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.files.iter().filter(move |f| f.cpu.as_deref().is_none_or(|c| c == level))
    }
    /// The game for this level: the program in `bin/` that is for it.
    pub fn game(&self, level: &str) -> Option<&Entry> {
        self.files.iter().find(|f| f.exec && f.cpu.as_deref() == Some(level) && f.path.starts_with("bin/hotdog-simulator"))
    }
}

/// Where the builds are kept: `named`, or the user's data directory.
pub fn home(named: Option<PathBuf>) -> Result<PathBuf, String> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    named
        .or_else(|| var("HOTDOG_CLIENT_DIR"))
        .or_else(|| var("XDG_DATA_HOME").filter(|p| p.is_absolute()).map(|p| p.join("hotdog-simulator/client")))
        .or_else(|| var("HOME").map(|p| p.join(".local/share/hotdog-simulator/client")))
        .ok_or_else(|| "there is nowhere to keep the game: set HOME, or name a folder with --update-dir".into())
}

/// The server's address as the game's WebSocket: `https://HOST` is `wss://HOST/ws`.
pub fn socket(source: &str) -> String {
    let source = source.trim_end_matches('/');
    let address = source.strip_prefix("https://").map(|rest| format!("wss://{rest}")).or_else(|| source.strip_prefix("http://").map(|rest| format!("ws://{rest}")));
    format!("{}/ws", address.unwrap_or_else(|| source.into()))
}

fn get(url: &str, seconds: u64) -> Result<Box<dyn Read>, String> {
    // (rustls is told once which cryptography it has: ring.)
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(seconds)))
        .timeout_connect(Some(std::time::Duration::from_secs(ASK_SECONDS)))
        .max_redirects(4)
        .http_status_as_error(false)
        .user_agent("hotdog-client")
        .build()
        .into();
    let response = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    if response.status().as_u16() != 200 {
        return Err(format!("{url}: the server answered {}", response.status().as_u16()));
    }
    Ok(Box::new(response.into_body().into_reader()))
}

fn io<T>(what: &str, path: &Path, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("cannot {what} {}: {e}", path.display()))
}

/// Writes `bytes` to `path` whole or not at all (a file beside it, renamed over it).
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = path.with_extension(format!("part-{}", std::process::id()));
    io("write", &part, fs::write(&part, bytes))?;
    io("write", path, fs::rename(&part, path))
}

/// The installed release that `current` names, if its folder is whole.
pub fn installed(home: &Path) -> Option<(PathBuf, Manifest)> {
    let release = fs::read_to_string(home.join("current")).ok()?;
    let dir = home.join("versions").join(release.trim());
    let m = manifest(&fs::read_to_string(dir.join("manifest.json")).ok()?).ok()?;
    (m.release == release.trim()).then_some((dir, m))
}

/// Fetches one file's bytes into `blobs/SHA256`, checked; nothing is kept under that name otherwise.
fn fetch(base: &str, blobs: &Path, entry: &Entry) -> Result<(), String> {
    let (kept, part) = (blobs.join(&entry.sha256), blobs.join(format!("{}.part-{}", entry.sha256, std::process::id())));
    let url = format!("{base}/blobs/{}.gz", entry.sha256);
    let result = (|| {
        let mut from = flate2::read::GzDecoder::new(get(&url, FETCH_SECONDS)?);
        let mut file = io("write", &part, fs::File::create(&part))?;
        let (mut hash, mut length, mut buffer) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
        loop {
            let n = from.read(&mut buffer).map_err(|e| format!("{url}: {e}"))?;
            if n == 0 {
                break;
            }
            length += n as u64;
            if length > entry.size {
                return Err(format!("{url}: longer than the {} bytes the manifest says", entry.size));
            }
            hash.update(&buffer[..n]);
            io("write", &part, file.write_all(&buffer[..n]))?;
        }
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if length != entry.size || sum != entry.sha256 {
            return Err(format!("{url}: not the file the manifest names ({length} bytes, SHA-256 {sum})"));
        }
        io("write", &part, file.sync_all())?;
        drop(file);
        if entry.exec {
            use std::os::unix::fs::PermissionsExt;
            io("mark as a program", &part, fs::set_permissions(&part, fs::Permissions::from_mode(0o755)))?;
        }
        io("keep", &kept, fs::rename(&part, &kept))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// A blob already kept is the file wanted if its length is (it was checked when it was fetched) and, a program, it may run.
fn have(blobs: &Path, entry: &Entry) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(blobs.join(&entry.sha256)).is_ok_and(|info| info.is_file() && info.len() == entry.size && (!entry.exec || info.permissions().mode() & 0o100 != 0))
}

/// Makes `versions/RELEASE` of the blobs: every file a hard link (a copy where that cannot be), the manifest last.
fn assemble(home: &Path, m: &Manifest, text: &str, level: &str) -> Result<PathBuf, String> {
    let (versions, blobs) = (home.join("versions"), home.join("blobs"));
    let (dir, making) = (versions.join(&m.release), versions.join(format!(".{}.part-{}", m.release, std::process::id())));
    let _ = fs::remove_dir_all(&making);
    for entry in m.wanted(level) {
        let (to, from) = (making.join(&entry.path), blobs.join(&entry.sha256));
        let parent = to.parent().unwrap_or(&making);
        io("make", parent, fs::create_dir_all(parent))?;
        if fs::hard_link(&from, &to).is_err() {
            io("copy to", &to, fs::copy(&from, &to).map(|_| ()))?;
        }
    }
    put(&making.join("manifest.json"), text.as_bytes())?;
    // (A folder of this name that is not whole, or was made for another processor level, gives way.)
    if dir.exists() {
        let old = versions.join(format!(".{}.old-{}", m.release, std::process::id()));
        io("replace", &dir, fs::rename(&dir, &old))?;
        let _ = fs::remove_dir_all(&old);
    }
    io("keep", &dir, fs::rename(&making, &dir))?;
    Ok(dir)
}

/// Removes every release but `keep`, and every blob none of them uses. What cannot be removed is left.
fn tidy(home: &Path, keep: &[&str]) {
    let mut used = HashSet::new();
    for entry in fs::read_dir(home.join("versions")).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !keep.contains(&name.as_str()) {
            // (Another start's half-made folder is left alone for a day.)
            let fresh = name.starts_with('.') && entry.metadata().and_then(|i| i.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() < 86_400));
            if !fresh {
                let _ = fs::remove_dir_all(entry.path());
            }
        } else if let Some(m) = fs::read_to_string(entry.path().join("manifest.json")).ok().and_then(|text| manifest(&text).ok()) {
            used.extend(m.files.into_iter().map(|f| f.sha256));
        }
    }
    for entry in fs::read_dir(home.join("blobs")).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stale = entry.metadata().and_then(|i| i.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() >= 86_400));
        if !used.contains(&name) && (name.len() == 64 || stale) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// What a start found.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The server's build was already here.
    Current,
    /// It was fetched: this many files and bytes (as they are on disk) came from the server.
    Updated { files: usize, bytes: u64 },
}

/// Brings `home` up to the build `source` publishes, for a processor of `level`; `say` hears what is going on.
/// Returns the build's folder and the game's program in it.
pub fn update(source: &str, home: &Path, level: &str, say: &mut dyn FnMut(&str)) -> Result<(PathBuf, PathBuf, Outcome), String> {
    let base = format!("{}/native/{PLATFORM}", source.trim_end_matches('/'));
    let mut text = String::new();
    get(&format!("{base}/manifest.json"), ASK_SECONDS)?.take(MANIFEST_MOST + 1).read_to_string(&mut text).map_err(|e| format!("{base}/manifest.json: {e}"))?;
    if text.len() as u64 > MANIFEST_MOST {
        return Err(format!("{base}/manifest.json is too long"));
    }
    let m = manifest(&text)?;
    let game = m.game(level).ok_or_else(|| format!("the server publishes no game for x86-64-{level}"))?.path.clone();
    let before = installed(home);
    if let Some((dir, old)) = &before {
        if *old == m && m.wanted(level).all(|f| dir.join(&f.path).is_file()) {
            return Ok((dir.clone(), dir.join(game), Outcome::Current));
        }
    }
    let blobs = home.join("blobs");
    io("make", &blobs, fs::create_dir_all(&blobs))?;
    io("make", &home.join("versions"), fs::create_dir_all(home.join("versions")))?;
    let missing: Vec<&Entry> = {
        let mut seen = HashSet::new();
        m.wanted(level).filter(|f| !have(&blobs, f) && seen.insert(f.sha256.as_str())).collect()
    };
    let total: u64 = missing.iter().map(|f| f.size).sum();
    say(&format!("build {}: fetching {} of its {} files ({:.1} MB)", m.release, missing.len(), m.wanted(level).count(), total as f64 / 1e6));
    let mut done = 0u64;
    for entry in &missing {
        fetch(&base, &blobs, entry)?;
        done += entry.size;
        if entry.size > 4 << 20 {
            say(&format!("  {} ({:.0} of {:.0} MB)", entry.path, done as f64 / 1e6, total as f64 / 1e6));
        }
    }
    let dir = assemble(home, &m, &text, level)?;
    put(&home.join("current"), m.release.as_bytes())?;
    let previous = before.as_ref().map(|(_, old)| old.release.as_str()).unwrap_or(&m.release);
    tidy(home, &[&m.release, previous]);
    Ok((dir.clone(), dir.join(game), Outcome::Updated { files: missing.len(), bytes: total }))
}

#[cfg(test)]
mod tests;
