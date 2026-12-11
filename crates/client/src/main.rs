// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! `hotdog-client [its own options] [the game's options]`: brings the game up to the build the server publishes and
//! becomes it (src/lib.rs). Its own options, taken out before the rest is passed on to the game:
//!
//!   --update-from URL   the server to fetch from (HOTDOG_UPDATES; https://hotdog-simulator.chilos.dev)
//!   --update-dir DIR    where the builds are kept (HOTDOG_CLIENT_DIR; ~/.local/share/hotdog-simulator/client)
//!   --no-update         run the build already here without asking the server
//!   --update-only       fetch, say where the game is, and do not run it
//!   --cpu v2|v3         the build for that processor level, not the best this one runs (HOTDOG_CPU)
//!
//! The game is told which server it came from (HOTDOG_SERVER, unless that is set already), so PLAY ONLINE joins the
//! server whose build this is.
use hotdog_client::{Outcome, PUBLIC, home, installed, socket, update};
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;

fn fail(text: &str) -> ! {
    eprintln!("hotdog-client: {text}");
    std::process::exit(1)
}

fn main() {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut flag = |name: &str| args.iter().position(|a| a == name).map(|i| args.remove(i)).is_some();
    let (stay, only) = (flag("--no-update"), flag("--update-only"));
    let mut value = |name: &str, var: &str| match args.iter().position(|a| a == name) {
        Some(i) if i + 1 < args.len() => Some(args.drain(i..i + 2).nth(1).unwrap().to_string_lossy().into_owned()),
        Some(_) => fail(&format!("{name} needs a value")),
        None => std::env::var(var).ok().filter(|v| !v.is_empty()),
    };
    let source = value("--update-from", "HOTDOG_UPDATES").unwrap_or_else(|| PUBLIC.into());
    let dir = value("--update-dir", "HOTDOG_CLIENT_DIR").map(PathBuf::from);
    let forced = value("--cpu", "HOTDOG_CPU");
    let level = match forced.as_deref() {
        Some("v2" | "x86-64-v2") => "v2",
        Some("v3" | "x86-64-v3") => "v3",
        Some(other) => fail(&format!("--cpu takes v2 or v3, not \"{other}\".")),
        None => hotdog_launcher::level().unwrap_or_else(|| fail("This processor is older than x86-64-v2 (SSE4.2, SSSE3, POPCNT: about 2009), which the game needs.")),
    };
    if !source.starts_with("https://") && !source.starts_with("http://") {
        fail(&format!("--update-from takes an http:// or https:// address, not \"{source}\"."));
    }
    let home = home(dir).unwrap_or_else(|e| fail(&e));
    let kept = |why: &str| match installed(&home) {
        Some((folder, m)) => match m.game(level) {
            Some(game) if folder.join(&game.path).is_file() => {
                eprintln!("hotdog-client: {why}; running the build already here, {}", m.release);
                (folder.clone(), folder.join(&game.path))
            }
            _ => fail(&format!("{why}, and the build here has no game for x86-64-{level}.")),
        },
        None => fail(&format!("{why}, and no build has been fetched yet to {}.", home.display())),
    };
    let (folder, game) = if stay {
        kept("not asking the server (--no-update)")
    } else {
        eprintln!("hotdog-client: asking {source} for its build (x86-64-{level})");
        match update(&source, &home, level, &mut |line| eprintln!("hotdog-client: {line}")) {
            Ok((folder, game, Outcome::Current)) => {
                eprintln!("hotdog-client: up to date");
                (folder, game)
            }
            Ok((folder, game, Outcome::Updated { files, bytes })) => {
                eprintln!("hotdog-client: updated ({files} files, {:.1} MB)", bytes as f64 / 1e6);
                (folder, game)
            }
            Err(error) => kept(&format!("could not update ({error})")),
        }
    };
    if only {
        println!("{}", game.display());
        return;
    }
    let mut command = std::process::Command::new(&game);
    command.args(&args).current_dir(&folder).env("HOTDOG_CPU_CHOSEN", format!("x86-64-{level}, by the self-updating client"));
    if std::env::var_os("HOTDOG_SERVER").is_none_or(|v| v.is_empty()) {
        command.env("HOTDOG_SERVER", socket(&source));
    }
    let error = command.exec();
    fail(&format!("Cannot start {}: {error}", game.display()))
}
