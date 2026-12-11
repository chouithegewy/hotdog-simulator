// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The game loop: one task owns the lobbies, their games and every socket's place in them, so nothing is shared and
//! nothing is locked. Sockets (transport.rs) hand it what they receive as events; it answers through each socket's
//! outbox.
//!
//! **Time.** The loop steps the game at a fixed rate (`Net::tick`, 60 a second) by a monotonic clock: each step is
//! due at a moment of its own, and a loop that wakes late takes every step it owes at once, so a slow step never slows
//! the game. It owes at most CATCH_UP steps; further behind than that (a machine stalled for seconds), it lets the
//! time go and says so. Steps are numbered from the server's start (`tick`); every `Net::every()`th step it sends each
//! game socket a frame, and ticks the lobby.
//!
//! **Frames.** Each game socket is sent its own frame (kitchen_sim::net): the shared state of the game, encoded against
//! the last frame that client acknowledged (`Stream`), with the last of its commands applied and its own body; a
//! client that has acknowledged nothing yet, has fallen too far behind or asked for it is sent a whole one, and so is
//! every client after a new map. The state is made once a frame for everyone; only the encoding is per socket. A
//! socket that asked for JSON is sent the frame whole, as JSON.
//!
//! **The card table.** Fully Loaded (kitchen_sim::cards) travels as JSON text beside the frames, which are as they
//! always were: every game socket is sent `{type:'cards',table:View}` when it sits down while there is a table and
//! whenever the table's `version` has moved since the last it was sent (checked every frame step; the clock running
//! does not move it). A game socket sends `{type:'cards',action:'flip'|'stop'|'target',seat?}`: the seat that acts is
//! always its own hotdog's place among the players (never one it names; `seat` is only the hotdog `target` picks), and
//! the game refuses whatever is not that seat's go (game.rs `cards`). A message that is none of these is passed over.
//!
//! **The griddle.** A map with an electric griddle (kitchen_sim::griddle) has its state travel as JSON text beside the frames too:
//! every game socket is sent `{type:'griddle',griddles:[State]}` when it sits down, whenever a griddle is flipped or a new round
//! begins, and every `griddle::SYNC` seconds (a client carries each temperature on between by the same law). A game socket sends
//! `{type:'griddle'}` for use pressed: the game flips the griddle in reach of that socket's own hotdog, if there is one.
//!
//! **Kung Fu.** The fight (kitchen_sim::kungfu `View`: every fighter's style, move, when it began, its block, stun, chi
//! and guard, and the events of the last half second) travels as JSON text beside the frames too: every game socket is
//! sent `{type:'kungfu', ...View}` when it sits down and at every frame step at which the view has changed since it was
//! last sent (a move running on does not change it: the client works out the time into it from `started`).
//!
//! **Titan.** The titan (kitchen_sim::titan `View`: who it is, its health, its move and when it began, its crouch, its
//! cooldowns, its stagger, the reinforcements, each small hotdog's damage dealt, and the events of the last
//! `titan::EVENT_LIFE` seconds) travels as JSON text beside the frames too: every game socket is sent
//! `{type:'titan', ...View}` when it sits down, at every frame step at which the view has changed since it was last sent
//! (its clock left out), and at least every `titan::SYNC` seconds.
//!
//! **Reserves and reloads.** A frame carries each gun's magazine as it always has; each hotdog's reserve and the reload
//! under way (kitchen_sim::magazine `Stock`) travel as JSON text beside the frames: every game socket is sent
//! `{type:'ammo',hotdogs:[Stock]}` when it sits down and at every frame step at which any of it has changed (a reload
//! running on does not change it: `at` and `of` say when it began and how long it takes). Not in Kung Fu or at the card
//! table, which have no guns. A reload is asked for in a command (`button::RELOAD`).
//!
//! **The fridge and its games.** A server holds rooms (`Room`), each a lobby with its game, all stepped by this one
//! loop; a socket is in one room at a time. Everybody arrives in the first: the fridge (the hall: lobby.rs), where up
//! to `lobby::HALL` hotdogs walk about and talk, played by `Rules::hall`. A page there starts a game (a new room, which
//! whoever starts it leads) or joins one, and leaves a game for the fridge again (`{type:'game',action:'create'|'join'|
//! 'leave'}`: `arrange`); its member goes with its page and its game socket (`transfer`), which is told the new map as
//! when a round starts on another. The fridge's roster lists the games (`games`), every roster says which room it is
//! (`room`), and a game nobody is left in goes (`tidy`). A game socket without a page (the native client) is put in a
//! game waiting in its lobby, or a new one. With `--one-game` (and in tests: `Hub::new`) there is the one room, as the
//! server always was.
//!
//! **Smoke.** The clouds the bug spray leaves (kitchen_sim::feast `Smoke`) travel as JSON text beside the frames too:
//! every game socket is sent `{type:'smoke',clouds:[{id,p,r,born}]}` when it sits down while any hangs, and at every
//! frame step at which any has begun, swollen or gone.
//!
//! A socket is a game socket (the game, in a browser or native: join, then commands) or a page's lobby socket (hello,
//! then the lobby's messages: names, colours, ready, team, the leader's choice, chat, voice signalling).
use crate::config::Net;
use crate::lobby::{self, Lobby};
use crate::text::clean_name;
use crate::outbox::Outbox;
use crate::protocol::{self, PROTOCOL, is, truthy};
use kitchen_sim::cards;
use kitchen_sim::griddle;
use kitchen_sim::kungfu;
use kitchen_sim::titan;
use kitchen_sim::net::{self as wire, Batch, Events, Frame, Header, Mine, State};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

/// A socket that has not joined (or said hello) within HANDSHAKE is cut off.
pub const HANDSHAKE: Duration = Duration::from_secs(5);
/// The most steps the loop takes at once to catch up.
pub const CATCH_UP: u32 = 12;
/// How many frames sent to a socket are kept to encode against: a client whose newest ack is older than that (two
/// seconds of frames, at 30 a second) is sent a whole frame.
pub const KEPT: usize = 64;

/// What the sockets tell the game loop.
pub enum Event {
    /// A socket has opened: a page's lobby socket, or a game socket.
    Open { peer: u64, page: bool, outbox: Outbox },
    Message { peer: u64, message: Value },
    /// A binary message: from a game socket, a batch of commands.
    Binary { peer: u64, bytes: Vec<u8> },
    Closed { peer: u64 },
    /// The status JSON, for /status.
    Status { reply: oneshot::Sender<Value> },
}
/// What a game socket has been sent of the game: the states of the frames it was sent lately, by step, the newest
/// of them it has acknowledged, whether it asked for a whole frame, the newest shot, splat and knock it has been
/// told of and in which game and round they were numbered, and how many bytes and frames it has been sent.
#[derive(Default)]
struct Stream {
    json: bool,
    sent: VecDeque<(u32, Arc<State>)>,
    acked: u32,
    resync: bool,
    told: [u32; 3],
    era: (u64, u32),
    bytes: u64,
    frames: u64,
    whole: u64,
}
impl Stream {
    /// Everything a new map makes old.
    fn restart(&mut self) {
        (self.sent, self.acked, self.resync, self.told) = (VecDeque::new(), 0, false, [0; 3]);
    }
    /// The frame to encode against: the newest the client has acknowledged, while it is kept.
    fn base(&self) -> Option<&(u32, Arc<State>)> {
        if self.resync || self.acked == 0 {
            return None;
        }
        self.sent.iter().find(|(tick, _)| *tick == self.acked)
    }
    /// The client acknowledges the frame of step `tick`: one it was sent and that is still kept.
    fn ack(&mut self, tick: u32) {
        if tick > self.acked && self.sent.iter().any(|(t, _)| *t == tick) {
            self.acked = tick;
        }
    }
    /// After a frame of step `tick`: it is kept, and the frames older than the acknowledged one are dropped.
    fn keep(&mut self, tick: u32, state: Arc<State>) {
        self.sent.push_back((tick, state));
        while self.sent.len() > 1 && self.sent.front().is_some_and(|(t, _)| *t < self.acked) {
            self.sent.pop_front();
        }
        while self.sent.len() > KEPT {
            self.sent.pop_front();
        }
    }
}
struct Peer {
    page: bool,
    outbox: Outbox,
    /// The room it is in (`Room::id`).
    room: u32,
    /// The hotdog a game socket plays, and the member a socket belongs to.
    player: Option<u32>,
    member: Option<u32>,
    opened: Instant,
    stream: Stream,
}
/// What the loop has cost since it last said (`--stats`).
#[derive(Default)]
struct Stats {
    steps: u64,
    step: Duration,
    worst: Duration,
    /// Of the steps' time: the games, the lobbies, and what was told beside the frames.
    parts: [Duration; 3],
    sends: u64,
    send: Duration,
    behind: u64,
    since: Option<Instant>,
}
/// One lobby and its game, and what its game sockets have been told beside the frames. A server with a fridge to
/// arrive in has many (see the module's documentation); any other has one.
pub struct Room {
    /// Its number among the server's rooms, which pages name it by, and what it is called.
    pub id: u32,
    pub name: String,
    /// Whether it is the fridge everybody arrives in.
    pub hall: bool,
    pub lobby: Lobby,
    /// The number of the game being played here: every game the server builds has one of its own (a new map's numbers
    /// its shots afresh).
    game: u64,
    /// The version of the card table (kitchen_sim::cards) every game socket has been sent last; None before the first
    /// (and after a new game is built, whose table's versions count afresh).
    cards_sent: Option<u64>,
    /// What every game socket has been told of the griddles last: the round and how many times each was flipped in it, and the
    /// step it was told at; None before the first (and when the map has none).
    griddles_sent: Option<((u32, Vec<u32>), u32)>,
    /// The fight (kitchen_sim::kungfu) as every game socket was last told it, its clock left out; None before the first.
    kungfu_sent: Option<String>,
    /// The titan (kitchen_sim::titan) as every game socket was last told it, its clock left out, and the step it was told
    /// at; None before the first.
    titan_sent: Option<(String, u32)>,
    /// The hotdogs' reserves and reloads (kitchen_sim::magazine) as every game socket was last told them; None before
    /// the first.
    ammo_sent: Option<String>,
    /// The smoke (kitchen_sim::feast `Smoke`) as every game socket was last told it; None before the first.
    smoke_sent: Option<String>,
    /// The vehicles (kitchen_sim::vehicles) as every game socket was last told them.
    vehicles_sent: Option<String>,
    /// Every match recorded, from a spectator's view (replay.rs): off unless the server gives it a folder.
    pub replays: crate::replay::Replays,
}
impl Room {
    fn new(id: u32, name: String, hall: bool, lobby: Lobby, game: u64) -> Room {
        Room { id, name, hall, lobby, game, cards_sent: None, griddles_sent: None, kungfu_sent: None, titan_sent: None, ammo_sent: None, smoke_sent: None, vehicles_sent: None, replays: crate::replay::Replays::off() }
    }
    /// A new game has been built here: it is game number `game`, and nothing has been said of it yet.
    fn renew(&mut self, game: u64) {
        self.game = game;
        (self.cards_sent, self.griddles_sent, self.kungfu_sent, self.titan_sent, self.ammo_sent, self.smoke_sent, self.vehicles_sent) = (None, None, None, None, None, None, None);
    }
    /// Whether the tuning may be changed from a game socket: in the sandbox, on a --dev server.
    fn tunable(&self) -> bool {
        self.lobby.dev() && self.lobby.game.rules().sandbox && !self.hall
    }
    /// The tuning as a game socket is told it: what differs from the constants, and whether it may change it.
    fn tuning(&self) -> String {
        protocol::encode(&json!({"type": "tuning", "text": self.lobby.game.feast.tune.text(), "editable": self.tunable()}))
    }
    /// A text for every game socket here, which the recording keeps too.
    fn everyone(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32, told: &str) {
        for peer in peers.values().filter(|peer| peer.room == self.id && peer.player.is_some()) {
            peer.outbox.send_text(told.to_string());
        }
        self.replays.text(self.game, tick, told);
    }
    /// What a game socket is told of the game as it sits down, beside its frames: the tuning (when it is not the
    /// constants' or may be changed), the card table, the griddles, the fight, the titan and the reserves, each where
    /// the game has one.
    fn context(&self) -> Vec<String> {
        let (feast, mut out) = (&self.lobby.game.feast, vec![]);
        if self.tunable() || !feast.tune.text().is_empty() {
            out.push(self.tuning());
        }
        if let Some(table) = feast.cards.as_ref() {
            out.push(table_text(table));
        }
        if !feast.griddles.is_empty() {
            out.push(griddle_text(&feast.griddle_states()));
        }
        if let Some(view) = feast.kungfu_view() {
            out.push(kungfu_text(&view));
        }
        if let Some(view) = feast.titan_view() {
            out.push(titan_text(&view));
        }
        if feast.kungfu.is_none() && feast.cards.is_none() && !feast.players.is_empty() {
            out.push(ammo_text(&feast.stocks()));
        }
        if !feast.smokes.is_empty() {
            out.push(smoke_text(&feast.smokes));
        }
        if !feast.vehicles.is_empty() {
            out.push(kitchen_sim::vehicles::told(&feast.vehicles));
        }
        out
    }
    /// Every frame step: the card table to every game socket if it has changed since it was last sent. A game with no
    /// table has nothing to send.
    fn tell_cards(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32) {
        let Some(table) = self.lobby.game.feast.cards.as_ref() else {
            self.cards_sent = None;
            return;
        };
        if self.cards_sent == Some(table.version()) {
            return;
        }
        self.cards_sent = Some(table.version());
        let told = table_text(table);
        self.everyone(peers, tick, &told);
    }
    /// Every frame step: the griddles' states to every game socket when one has been flipped or a round has begun since they were
    /// last sent, and every SYNC seconds otherwise. A map without a griddle has nothing to send.
    fn tell_griddles(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32, hz: u32) {
        let game = &self.lobby.game;
        if game.feast.griddles.is_empty() {
            self.griddles_sent = None;
            return;
        }
        let key = (game.feast.round, game.feast.griddles.iter().map(|g| g.flips).collect::<Vec<_>>());
        let every = (griddle::SYNC * hz as f32).max(1.) as u32;
        if self.griddles_sent.as_ref().is_some_and(|(sent, at)| *sent == key && tick.wrapping_sub(*at) < every) {
            return;
        }
        self.griddles_sent = Some((key, tick));
        let told = griddle_text(&game.feast.griddle_states());
        self.everyone(peers, tick, &told);
    }
    /// Every frame step: the fight (Kung Fu) to every game socket if it has changed since it was last sent. A game that is
    /// not Kung Fu has nothing to send.
    fn tell_kungfu(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32) {
        let Some(view) = self.lobby.game.feast.kungfu_view() else {
            self.kungfu_sent = None;
            return;
        };
        let key = serde_json::to_string(&kungfu::View { elapsed: 0., ..view.clone() }).unwrap_or_default();
        if self.kungfu_sent.as_ref() == Some(&key) {
            return;
        }
        self.kungfu_sent = Some(key);
        let told = kungfu_text(&view);
        self.everyone(peers, tick, &told);
    }
    /// Every frame step: the titan (Titan) to every game socket if it has changed since it was last sent, or SYNC seconds
    /// have passed. A game that is not Titan has nothing to send.
    fn tell_titan(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32, hz: u32) {
        let Some(view) = self.lobby.game.feast.titan_view() else {
            self.titan_sent = None;
            return;
        };
        // (The clock and the stride run on all the time: a client carries them on between views.)
        let key = serde_json::to_string(&titan::View { elapsed: 0., stride: 0., drive: 0., ..view.clone() }).unwrap_or_default();
        let every = (titan::SYNC * hz as f32).max(1.) as u32;
        if self.titan_sent.as_ref().is_some_and(|(sent, at)| *sent == key && tick.wrapping_sub(*at) < every) {
            return;
        }
        self.titan_sent = Some((key, tick));
        let told = titan_text(&view);
        self.everyone(peers, tick, &told);
    }
    /// Every frame step: every hotdog's reserves and the reload under way (kitchen_sim::magazine `Stock`), what a frame
    /// does not carry, to every game socket when any of it has changed since it was last sent. Kung Fu and the card table
    /// have no guns, and nothing to send.
    fn tell_ammo(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32) {
        let feast = &self.lobby.game.feast;
        if feast.kungfu.is_some() || feast.cards.is_some() || feast.players.is_empty() {
            self.ammo_sent = None;
            return;
        }
        let told = ammo_text(&feast.stocks());
        if self.ammo_sent.as_ref() == Some(&told) {
            return;
        }
        self.ammo_sent = Some(told.clone());
        self.everyone(peers, tick, &told);
    }
    /// Every frame step: the smoke the bug spray has left (kitchen_sim::feast `Smoke`), which a frame does not carry, to
    /// every game socket when any of it has changed (a cloud begun, swollen or gone) since it was last sent.
    fn tell_smoke(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32) {
        let told = smoke_text(&self.lobby.game.feast.smokes);
        if self.smoke_sent.as_ref().is_none_or(|sent| *sent != told) && !(self.smoke_sent.is_none() && self.lobby.game.feast.smokes.is_empty()) {
            self.smoke_sent = Some(told.clone());
            self.everyone(peers, tick, &told);
        }
    }
    /// Every frame step: the vehicles there are to ride (kitchen_sim::vehicles), which a frame does not carry, to every
    /// game socket when any of them has moved or changed hands since they were last sent.
    fn tell_vehicles(&mut self, peers: &BTreeMap<u64, Peer>, tick: u32) {
        let list = &self.lobby.game.feast.vehicles;
        if list.is_empty() && self.vehicles_sent.is_none() {
            return;
        }
        let told = kitchen_sim::vehicles::told(list);
        if self.vehicles_sent.as_ref() != Some(&told) {
            self.vehicles_sent = Some(told.clone());
            self.everyone(peers, tick, &told);
        }
    }
    /// The game as the fridge's list shows it: its number and name, the mode and the map chosen for its next round, its
    /// stage, how many are in it of how many it holds, and who leads it.
    fn listing(&mut self) -> Value {
        let host = self.lobby.lead().and_then(|id| self.lobby.member(id)).map(|m| m.name.clone());
        let choice = &self.lobby.choice;
        json!({
            "id": self.id,
            "name": self.name,
            "mode": choice.mode,
            "map": if choice.random { "Random map" } else { choice.title.as_str() },
            "stage": self.lobby.game.stage(),
            "players": self.lobby.members.len(),
            "capacity": self.lobby.capacity,
            "host": host,
        })
    }
}
/// How a new game's lobby is made (lib.rs: the map, the mode and the settings the server was started with).
pub type Maker = Box<dyn FnMut() -> Lobby + Send>;
pub struct Hub {
    /// The lobbies and their games. The first is the one a page arrives in and is never taken away: the fridge (the
    /// hall) on a server with one, and otherwise the only one there is.
    pub rooms: Vec<Room>,
    peers: BTreeMap<u64, Peer>,
    pub net: Net,
    /// The steps taken since the server started (the step a frame is taken at), and the games built.
    pub tick: u32,
    games: u64,
    next_room: u32,
    /// The id the next member is given, in whichever lobby it arrives.
    next_member: u32,
    /// How a new game's lobby is made, on a server with a fridge to arrive in; None where there is one lobby.
    maker: Option<Maker>,
    /// Where a new game's matches are recorded, and how many recordings are kept (replay.rs); None: not recorded.
    pub recording: Option<(std::path::PathBuf, usize)>,
    stats: Stats,
}
impl Hub {
    /// One lobby and its game, for everybody who arrives: the server as it was before the fridge (`--one-game`).
    pub fn new(lobby: Lobby, net: Net) -> Hub {
        Hub { rooms: vec![Room::new(0, String::new(), false, lobby, 0)], peers: BTreeMap::new(), net, tick: 0, games: 0, next_room: 1, next_member: 1, maker: None, recording: None, stats: Stats::default() }
    }
    /// A fridge everybody arrives in (`hall`, a lobby whose game is played by `Rules::hall`), where games are started
    /// (`maker` makes each one's lobby) and joined.
    pub fn with_hall(mut hall: Lobby, maker: Maker, net: Net) -> Hub {
        (hall.hall, hall.capacity) = (true, hall.game.seats().min(lobby::HALL));
        let mut hub = Hub::new(hall, net);
        (hub.rooms[0].hall, hub.rooms[0].name, hub.maker) = (true, FRIDGE.into(), Some(maker));
        hub.tidy();
        hub
    }
    /// The number of the game being played in the first room (a new map's game is a new one).
    pub fn game(&self) -> u64 {
        self.rooms[0].game
    }
    /// Where the room numbered `id` is among the rooms.
    fn at(&self, id: u32) -> Option<usize> {
        self.rooms.iter().position(|room| room.id == id)
    }
    /// Runs the loop until every sender of events has gone.
    pub async fn run(mut self, mut events: mpsc::UnboundedReceiver<Event>) {
        let step = Duration::from_secs_f64(1. / self.net.tick as f64);
        let mut next = Instant::now() + step;
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => self.event(event),
                    None => break,
                },
                _ = tokio::time::sleep_until(tokio::time::Instant::from_std(next)) => {
                    let (steps, due, lost) = owed(next, Instant::now(), step);
                    next = due;
                    let mut send = false;
                    for _ in 0..steps {
                        send |= self.advance();
                    }
                    if let Some(lost) = lost {
                        eprintln!("The game loop fell {} ms behind and let that time go: the game slowed down", lost.as_millis());
                        self.stats.behind += 1;
                    }
                    if send {
                        self.send();
                    }
                    self.report();
                }
            }
        }
    }
    pub fn event(&mut self, event: Event) {
        match event {
            Event::Open { peer, page, outbox } => {
                let stream = Stream { json: self.net.json, ..Default::default() };
                self.peers.insert(peer, Peer { page, outbox, room: self.rooms[0].id, player: None, member: None, opened: Instant::now(), stream });
            }
            Event::Message { peer, message } => self.receive(peer, &message),
            Event::Binary { peer, bytes } => self.binary(peer, &bytes),
            Event::Closed { peer } => self.closed(peer),
            Event::Status { reply } => {
                let _ = reply.send(self.status());
            }
        }
    }
    /// A new member in room `r`, made by `admit` (the lobby's `enter` or `guest`), with an id no member of any room has.
    fn admit(&mut self, r: usize, admit: impl FnOnce(&mut Lobby) -> Option<u32>) -> Option<u32> {
        let lobby = &mut self.rooms[r].lobby;
        lobby.next_member = lobby.next_member.max(self.next_member);
        let member = admit(lobby);
        self.next_member = self.next_member.max(lobby.next_member);
        member
    }
    /// One message from a socket.
    fn receive(&mut self, id: u64, message: &Value) {
        let Some(peer) = self.peers.get(&id) else {
            return;
        };
        let outbox = peer.outbox.clone();
        let Some(r) = self.at(peer.room) else {
            return;
        };
        if peer.page {
            match peer.member {
                Some(member) if self.maker.is_some() && is(message, "game") => self.arrange(member, r, message),
                Some(member) => self.rooms[r].lobby.handle(member, message),
                None if !lobby::hello(message) => outbox.destroy(),
                None => {
                    // (A page that was lost comes back, by its token, to the room its member is still in.)
                    let token = message.get("token").and_then(Value::as_str);
                    let r = token.and_then(|token| self.rooms.iter().position(|room| room.lobby.members.values().any(|m| m.token == token && m.voice && m.send.is_none()))).unwrap_or(0);
                    match self.admit(r, |lobby| lobby.enter(outbox.clone(), message)) {
                        Some(member) => {
                            let room = self.rooms[r].id;
                            let peer = self.peers.get_mut(&id).unwrap();
                            (peer.member, peer.room) = (Some(member), room);
                        }
                        None => outbox.end(),
                    }
                }
            }
            return;
        }
        let Some(player) = peer.player else {
            // (A card command or a use at the griddle before the join is nobody's: passed over, as one that is wrong is. The
            // handshake's time limit still cuts the socket off if it never joins.)
            if is(message, "cards") || is(message, "griddle") {
                return;
            }
            return self.join(id, message);
        };
        let member = peer.member;
        // A client without a page starts, joins and leaves games here, as a page does on its lobby socket.
        if is(message, "game") {
            if let Some(member) = member.filter(|_| self.maker.is_some()) {
                self.arrange(member, r, message);
            }
            return;
        }
        let (tick, hz) = (self.tick, self.net.tick);
        let Hub { rooms, peers, .. } = self;
        let room = &mut rooms[r];
        if is(message, "ready") {
            if let Some(member) = member {
                room.lobby.ready(member, message.get("ready") == Some(&Value::Bool(true)));
            }
        } else if is(message, "tune") {
            // The dev sandbox's tuning (`{type:'tune',text}`, kitchen_sim::tune: `mustard.speed=1.1`, `reset sniper`,
            // `reset`): taken in the sandbox on a --dev server, and every game socket is told the tuning now; otherwise
            // only the sender is told the tuning as it stands.
            let text = message.get("text").and_then(Value::as_str).unwrap_or("");
            if room.tunable() && text.len() <= 4000 {
                room.lobby.game.feast.tune.apply(text);
                let told = room.tuning();
                room.everyone(peers, tick, &told);
            } else {
                outbox.send_text(room.tuning());
            }
        } else if is(message, "cards") {
            cards(&mut room.lobby.game, player, message);
        } else if is(message, "griddle") {
            // Use, at a griddle: the game says whether one flips; if so every socket is told at once.
            if room.lobby.game.use_griddle(player) {
                room.tell_griddles(peers, tick, hz);
            }
        } else if is(message, "pov") {
            // The player's own view, for the recording (replay.rs): checked, kept or refused, never played.
            room.replays.pov(room.game, tick, hz, player, message);
        } else if is(message, "input") {
            // The debug encoding's commands (protocol.rs), and its ack.
            let commands = protocol::commands(message);
            room.lobby.game.commands(player, &commands);
            if let Some(ack) = protocol::integer(&message["ack"]) {
                peers.get_mut(&id).unwrap().stream.ack(ack as u32);
            }
        }
    }
    /// A page's `game` (`{type:'game',action:'create',name?}`, `{action:'join',id}` or `{action:'leave'}`), from `member`
    /// in room `from`, on a server with a fridge: a game is started from the fridge, and whoever starts it is its first
    /// member (and so leads it); a game is joined from the fridge or from another game; leaving a game goes back to the
    /// fridge. Whoever is refused is told why.
    fn arrange(&mut self, member: u32, from: usize, message: &Value) {
        let notice = |hub: &Hub, text: &str| hub.notice(from, member, text);
        match message.get("action").and_then(Value::as_str) {
            Some("create") => {
                if !self.rooms[from].hall {
                    return notice(self, "Leave this game first: a game is started from the fridge.");
                }
                let asked = clean_name(message.get("name"));
                let name = if asked.is_empty() { format!("{}'s game", self.rooms[from].lobby.member(member).map_or("A", |m| m.name.as_str())) } else { asked };
                match self.open(name) {
                    Some(to) => {
                        self.transfer(member, from, to);
                    }
                    None => notice(self, "The server holds no more games: join one of those there are."),
                }
            }
            Some("join") => {
                let to = message.get("id").and_then(protocol::integer).filter(|n| *n >= 0. && *n <= u32::MAX as f64).and_then(|n| self.at(n as u32));
                match to.filter(|to| !self.rooms[*to].hall) {
                    Some(to) => {
                        self.transfer(member, from, to);
                    }
                    None => notice(self, "That game is over."),
                }
            }
            Some("leave") => {
                if let Some(hall) = self.rooms.iter().position(|room| room.hall).filter(|_| !self.rooms[from].hall) {
                    self.transfer(member, from, hall);
                }
            }
            _ => {}
        }
    }
    /// Tells a member something: on its page, and on a game socket that came without one.
    fn notice(&self, r: usize, member: u32, text: &str) {
        self.rooms[r].lobby.notice(member, text);
        if !self.peers.values().any(|peer| peer.page && peer.member == Some(member)) {
            for peer in self.peers.values().filter(|peer| !peer.page && peer.member == Some(member)) {
                peer.outbox.send_text(protocol::encode(&json!({"type": "notice", "text": text})));
            }
        }
    }
    /// A new game's room, called `name`: where it is among the rooms, or None when the server holds no more.
    fn open(&mut self, name: String) -> Option<usize> {
        if self.rooms.len() > lobby::ROOMS {
            return None;
        }
        let lobby = (self.maker.as_mut()?)();
        self.games += 1;
        let mut room = Room::new(self.next_room, name, false, lobby, self.games);
        if let Some((dir, keep)) = &self.recording {
            room.replays = crate::replay::Replays::new(dir.clone(), *keep);
        }
        self.next_room += 1;
        self.rooms.push(room);
        self.tidy_info();
        Some(self.rooms.len() - 1)
    }
    /// A member goes from one room to another, with its page and its game socket: its hotdog there is handed back to a
    /// bot, and its game socket is given a hotdog in the other room's game and told its map, as when a round starts on
    /// another map. Returns whether it went (a room that is full takes nobody, and the member is told).
    fn transfer(&mut self, member: u32, from: usize, to: usize) -> bool {
        if from == to {
            return false;
        }
        if self.rooms[to].lobby.full() {
            let text = if self.rooms[to].hall { "The fridge is full." } else { "That game is full." };
            self.notice(from, member, text);
            return false;
        }
        let socket = self.peers.iter().find(|(_, peer)| !peer.page && peer.member == Some(member)).map(|(id, peer)| (*id, peer.player));
        if let Some((_, Some(player))) = socket {
            let room = &mut self.rooms[from];
            room.replays.forget(player);
            room.lobby.game.leave(player);
            self.vacated(from);
        }
        let name = if self.rooms[to].hall { "the fridge".to_string() } else { self.rooms[to].name.clone() };
        let Some(taken) = self.rooms[from].lobby.release(member, &name) else {
            return false;
        };
        self.rooms[to].lobby.adopt(taken);
        let room = self.rooms[to].id;
        for peer in self.peers.values_mut().filter(|peer| peer.member == Some(member)) {
            peer.room = room;
        }
        if let Some((id, _)) = socket {
            self.seat(id, member, to);
        }
        self.tidy_info();
        true
    }
    /// A game socket that came with its member to room `r` is given a hotdog in its game and told the map (and what
    /// else a socket sitting down is told); its next frame is whole. One there is no place for is told so and let go.
    fn seat(&mut self, id: u64, member: u32, r: usize) {
        let room = &mut self.rooms[r];
        let Some(peer) = self.peers.get_mut(&id) else {
            return;
        };
        peer.stream.restart();
        match room.lobby.game.join() {
            Some(player) => {
                peer.player = Some(player);
                room.lobby.seat(member, player);
                peer.outbox.send_text(protocol::map(player, &room.lobby.game.text));
                for told in room.context() {
                    peer.outbox.send_text(told);
                }
                peer.outbox.send_text(room_text(&room.lobby.info));
            }
            None => {
                peer.player = None;
                peer.outbox.send_text(protocol::error(protocol::NO_PLACE));
                peer.outbox.end();
            }
        }
    }
    /// A hotdog's player has left room `r`'s game. The dev sandbox lasts while somebody plays it.
    fn vacated(&mut self, r: usize) {
        let room = &mut self.rooms[r];
        if room.lobby.game.rules().sandbox && !room.hall && room.lobby.game.players() == 0 {
            room.lobby.unsandbox();
            self.games += 1;
            room.renew(self.games);
            println!("Sandbox over: back to {}", lobby::played(&room.lobby.game));
        }
    }
    /// A binary message: from a game socket that has joined, a batch of commands; anything else ends the socket.
    fn binary(&mut self, id: u64, bytes: &[u8]) {
        let Some(peer) = self.peers.get_mut(&id) else {
            return;
        };
        let (Some(player), false) = (peer.player, peer.page) else {
            return peer.outbox.destroy();
        };
        let Ok(batch) = Batch::decode(bytes) else {
            return peer.outbox.destroy();
        };
        peer.stream.ack(batch.ack);
        if batch.resync {
            // Whole frames until the client acknowledges one: what it had may be no use.
            (peer.stream.resync, peer.stream.acked) = (true, 0);
        }
        let room = peer.room;
        if let Some(r) = self.at(room) {
            self.rooms[r].lobby.game.commands(player, &batch.commands);
        }
    }
    /// The room a game socket that came without a page (the native client) arrives in: the only one there is; or, on a
    /// server with a fridge, the fridge, like everybody else (it starts and joins games with `game` messages on its
    /// game socket, and is told the games there are: `room_text`); with the fridge full, the first game still in its
    /// lobby with a place free, or else a new one.
    fn guest_room(&mut self) -> usize {
        if self.maker.is_none() {
            return 0;
        }
        if let Some(hall) = self.rooms.iter().position(|room| room.hall && !room.lobby.full()) {
            return hall;
        }
        let waiting = self.rooms.iter().position(|room| !room.hall && room.lobby.game.phase == crate::game::Phase::Lobby && !room.lobby.full());
        waiting.or_else(|| self.open(format!("Game {}", self.next_room))).unwrap_or(0)
    }
    /// A game socket's first message: the join handshake. The page's lobby socket was given a token and the game
    /// hands it over here, so the hotdog is that member's, in the room that member is in; a client without a page joins
    /// as a guest, with the name and colours it asks for. The welcome says which hotdog it plays, on which map, and how
    /// often the game is stepped and sent; a whole frame follows at once.
    fn join(&mut self, id: u64, message: &Value) {
        let outbox = self.peers[&id].outbox.clone();
        let refuse = |text: &str| {
            outbox.send_text(protocol::error(text));
            outbox.end();
        };
        if !is(message, "join") || message.get("version").and_then(Value::as_f64) != Some(PROTOCOL as f64) {
            return refuse(protocol::MISMATCH);
        }
        let found = match message.get("token") {
            None => {
                let r = self.guest_room();
                self.admit(r, |lobby| lobby.guest(message)).map(|member| (r, member))
            }
            Some(token) => self.rooms.iter().enumerate().find_map(|(r, room)| room.lobby.claim(token).map(|member| (r, member))),
        };
        let Some((mut r, member)) = found else {
            return refuse(if message.get("token").is_none() { protocol::FULL } else { protocol::UNKNOWN_PAGE });
        };
        // The dev sandbox (--dev): the first to join a game nobody plays may ask for it, and everyone after plays it. On a
        // server with a fridge it is a game of its own, started for whoever asks.
        if let Some(asked) = message.get("sandbox").filter(|asked| asked.is_object())
            && self.rooms[r].lobby.dev()
        {
            if self.rooms[r].hall
                && let Some(to) = self.open("Sandbox".into())
                && self.transfer(member, r, to)
            {
                r = to;
            }
            let room = &mut self.rooms[r];
            if !room.hall && room.lobby.game.players() == 0 && room.lobby.sandbox(asked) {
                self.games += 1;
                room.renew(self.games);
                println!("Sandbox: {} on {}", room.lobby.game.rules().text(), lobby::played(&room.lobby.game));
            }
        }
        let room = &mut self.rooms[r];
        let Some(player) = room.lobby.game.join() else {
            if !room.lobby.member(member).is_some_and(|m| m.voice) {
                room.lobby.remove(member);
            }
            return refuse(protocol::FULL);
        };
        let peer = self.peers.get_mut(&id).unwrap();
        (peer.member, peer.player, peer.room) = (Some(member), Some(player), room.id);
        peer.stream.json |= truthy(&message["json"]);
        room.lobby.seat(member, player);
        outbox.send_text(protocol::welcome(player, &room.lobby.game.text, self.net.tick, self.net.send));
        for told in room.context() {
            outbox.send_text(told);
        }
        if self.maker.is_some() {
            outbox.send_text(room_text(&room.lobby.info));
        }
        let frame = room.lobby.frame();
        let state = Arc::new(frame.state());
        let game = &room.lobby.game;
        let (ack, mine) = (game.applied(player), game.player(player).filter(|p| p.alive).and(game.feast.body(player)).map(Mine::of));
        send_frame(peer, &frame, &state, state.checksum(), self.tick, room.game, ack, mine);
    }
    fn closed(&mut self, id: u64) {
        let Some(peer) = self.peers.remove(&id) else {
            return;
        };
        let Some(r) = self.at(peer.room) else {
            return;
        };
        let room = &mut self.rooms[r];
        if peer.page {
            if let Some(member) = peer.member {
                room.lobby.leave(member);
            }
        } else if let Some(player) = peer.player {
            room.replays.forget(player);
            room.lobby.game.leave(player);
            if let Some(member) = peer.member {
                room.lobby.unseat(member);
            }
            self.vacated(r);
        } else if let Some(member) = peer.member {
            // (A game socket there was no place for when its member changed rooms.)
            room.lobby.unseat(member);
        }
    }
    /// The games nobody is left in go, and every lobby is told where it is among the rest (`tidy_info`).
    fn tidy(&mut self) {
        let mut r = 1;
        while r < self.rooms.len() {
            let room = &self.rooms[r];
            if !room.hall && room.lobby.members.is_empty() && !self.peers.values().any(|peer| peer.room == room.id) {
                self.rooms.remove(r).replays.finish();
            } else {
                r += 1;
            }
        }
        self.tidy_info();
    }
    /// On a server with a fridge, what each lobby's roster says of where it is: its room, and in the fridge the games
    /// there are to join.
    fn tidy_info(&mut self) {
        if self.maker.is_none() {
            return;
        }
        let games: Vec<Value> = self.rooms.iter_mut().filter(|room| !room.hall).map(Room::listing).collect();
        for room in &mut self.rooms {
            let mut info = json!({"room": {"id": room.id, "name": room.name, "hall": room.hall}});
            if room.hall {
                info["games"] = json!(games);
            }
            if room.lobby.info != info {
                room.lobby.info = info;
                // (The pages read it in their roster; a game socket is told beside its frames.)
                let told = room_text(&room.lobby.info);
                for peer in self.peers.values().filter(|peer| !peer.page && peer.player.is_some() && peer.room == room.id) {
                    peer.outbox.send_text(told.clone());
                }
            }
        }
    }
    /// One step: in every room the commands due and the game (`Game::tick`); every `Net::every()`th step the lobby too.
    /// A round starting on another map is told to every game socket of the room at once: the map, and the hotdog it now
    /// plays there; what each was sent of the old map is forgotten, so its next frame is whole. Returns whether a frame
    /// is due.
    pub fn advance(&mut self) -> bool {
        let started = Instant::now();
        self.tick += 1;
        let due = self.tick % self.net.every() == 0;
        if due {
            self.tidy();
        }
        let (tick, hz) = (self.tick, self.net.tick);
        let Hub { rooms, peers, games, .. } = self;
        // (Where a step's time goes, for --stats: the games, the lobbies, and what is told beside the frames.)
        let mut parts = [Duration::ZERO; 3];
        for room in rooms.iter_mut() {
            let before = Instant::now();
            room.lobby.game.tick(1. / hz as f32);
            parts[0] += before.elapsed();
            if !due {
                continue;
            }
            let before = Instant::now();
            let next = room.lobby.tick();
            parts[1] += before.elapsed();
            if let Some(seats) = next {
                *games += 1;
                room.renew(*games);
                let told = (!room.lobby.game.feast.tune.text().is_empty()).then(|| room.tuning());
                let game = &room.lobby.game;
                println!("Next round: {}", lobby::played(game));
                for peer in peers.values_mut().filter(|peer| peer.room == room.id && peer.player.is_some()) {
                    peer.stream.restart();
                    match peer.member.and_then(|member| seats.get(&member)) {
                        Some(&player) => {
                            peer.player = Some(player);
                            peer.outbox.send_text(protocol::map(player, &game.text));
                            if let Some(told) = &told {
                                peer.outbox.send_text(told.clone());
                            }
                        }
                        None => {
                            peer.player = None;
                            peer.outbox.send_text(protocol::error(protocol::NO_PLACE));
                            peer.outbox.end();
                        }
                    }
                }
            }
            let before = Instant::now();
            room.tell_cards(peers, tick);
            room.tell_griddles(peers, tick, hz);
            room.tell_kungfu(peers, tick);
            room.tell_titan(peers, tick, hz);
            room.tell_ammo(peers, tick);
            room.tell_smoke(peers, tick);
            room.tell_vehicles(peers, tick);
            parts[2] += before.elapsed();
        }
        for (total, part) in self.stats.parts.iter_mut().zip(parts) {
            *total += part;
        }
        let spent = started.elapsed();
        self.stats.steps += 1;
        self.stats.step += spent;
        self.stats.worst = self.stats.worst.max(spent);
        due
    }
    /// A frame to every game socket: in each room the state made once, encoded for each against what it acknowledged. A
    /// socket that never said who it is goes.
    pub fn send(&mut self) {
        let started = Instant::now();
        let (tick, hz) = (self.tick, self.net.tick);
        let Hub { rooms, peers, .. } = self;
        for room in rooms.iter_mut() {
            let playing = peers.values().filter(|peer| peer.room == room.id && peer.player.is_some()).count();
            // (The fridge with nobody in it has nobody to tell, and is never recorded.)
            if playing == 0 && room.hall {
                continue;
            }
            let frame = room.lobby.frame();
            let state = Arc::new(frame.state());
            let checksum = state.checksum();
            // What each is told of its own hotdog is read here; the encoding, which is nearly all of the work, is shared
            // out over a few threads when there are many to encode for (a round of many hotdogs: each frame is
            // encoded against what its own socket acknowledged, so there is one encoding a socket).
            let game = &room.lobby.game;
            let mut work: Vec<(&mut Peer, u32, Option<Mine>)> = peers
                .values_mut()
                .filter(|peer| peer.room == room.id)
                .filter_map(|peer| peer.player.map(|player| (player, peer)))
                .map(|(player, peer)| (peer, game.applied(player), game.player(player).filter(|p| p.alive).and(game.feast.body(player)).map(Mine::of)))
                .collect();
            let threads = if work.len() < SHARED_FROM { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, ENCODERS) };
            let (frame, state, era) = (&frame, &state, room.game);
            if threads == 1 {
                for (peer, ack, mine) in work {
                    send_frame(peer, frame, state, checksum, tick, era, ack, mine);
                }
            } else {
                let share = work.len().div_ceil(threads);
                std::thread::scope(|scope| {
                    for part in work.chunks_mut(share) {
                        scope.spawn(move || {
                            for (peer, ack, mine) in part.iter_mut() {
                                send_frame(peer, frame, state, checksum, tick, era, *ack, *mine);
                            }
                        });
                    }
                });
            }
            // The replay: the same shared frame, for a spectator (replay.rs), while anybody plays.
            room.replays.frame(&room.lobby, room.game, tick, hz, playing, &frame, &state);
        }
        for peer in self.peers.values().filter(|peer| peer.player.is_none() && peer.member.is_none() && peer.opened.elapsed() > HANDSHAKE) {
            peer.outbox.destroy();
        }
        self.stats.sends += 1;
        self.stats.send += started.elapsed();
    }
    /// Every `--stats` seconds: the cost of a step and of a round of frames, how many bytes each game socket was sent
    /// a second, and the server's resident memory.
    fn report(&mut self) {
        let Some(every) = self.net.stats else {
            return;
        };
        let since = *self.stats.since.get_or_insert_with(Instant::now);
        let wall = since.elapsed();
        if wall < every {
            return;
        }
        let s = &self.stats;
        let ms = |d: Duration, n: u64| d.as_secs_f64() * 1000. / n.max(1) as f64;
        let streams: Vec<&Stream> = self.peers.values().filter(|p| p.player.is_some()).map(|p| &p.stream).collect();
        let rates: Vec<String> = streams.iter().map(|s| format!("{:.1}", s.bytes as f64 / wall.as_secs_f64() / 1024.)).collect();
        let frames: u64 = streams.iter().map(|s| s.frames).sum();
        let whole: u64 = streams.iter().map(|s| s.whole).sum();
        let bytes: u64 = streams.iter().map(|s| s.bytes).sum();
        println!(
            "stats: {} steps, {:.3} ms a step (worst {:.3}; the games {:.3}, the lobbies {:.3}, told beside the frames {:.3}), {:.3} ms a round of frames, {} late; {} rooms, {} game sockets, KB/s each [{}], {:.0} bytes a frame, {} whole of {}; {} enemies; rss {:.1} MB",
            s.steps,
            ms(s.step, s.steps),
            s.worst.as_secs_f64() * 1000.,
            ms(s.parts[0], s.steps),
            ms(s.parts[1], s.steps),
            ms(s.parts[2], s.steps),
            ms(s.send, s.sends),
            s.behind,
            self.rooms.len(),
            streams.len(),
            rates.join(" "),
            bytes as f64 / frames.max(1) as f64,
            whole,
            frames,
            self.rooms.iter().map(|room| room.lobby.game.feast.enemies.len()).sum::<usize>(),
            resident() / 1048576.,
        );
        self.stats = Stats { since: Some(Instant::now()), ..Stats::default() };
        for peer in self.peers.values_mut() {
            (peer.stream.bytes, peer.stream.frames, peer.stream.whole) = (0, 0, 0);
        }
    }
    /// The first room (the fridge, or the only lobby): what is being played now (`map`, `mode`, `stage`), what the next
    /// round plays (`choice`) and who chooses it (`leader`, a name), how many maps there are and its players. And of the
    /// whole server: everybody playing (`humans`) and in a lobby (`lobby`), the games beside the fridge (`games`, 0
    /// without one; `fridge` says whether there is one), the protocol and the rates.
    pub fn status(&mut self) -> Value {
        let humans = self.peers.values().filter(|peer| peer.player.is_some()).count();
        let members: usize = self.rooms.iter().map(|room| room.lobby.members.len()).sum();
        let (games, fridge) = (self.rooms.iter().filter(|room| !room.hall).count() - usize::from(self.maker.is_none()), self.maker.is_some());
        let (tick, send, step) = (self.net.tick, self.net.send, self.tick);
        let lobby = &mut self.rooms[0].lobby;
        let leader = lobby.lead().and_then(|id| lobby.member(id)).map(|m| m.name.clone());
        let game = &lobby.game;
        json!({
            "game": "hotdog-simulator",
            "players": game.players(),
            "humans": humans,
            "lobby": members,
            "stage": game.stage(),
            "capacity": lobby.capacity,
            "protocol": PROTOCOL,
            "tick": tick,
            "send": send,
            "step": step,
            "map": game.map.name,
            "mode": game.feast.mode().name(),
            "rules": game.rules().text(),
            "dev": lobby.dev(),
            "choice": lobby.choice.shown(),
            "leader": leader,
            "maps": lobby.maps.len(),
            "fridge": fridge,
            "games": games,
        })
    }
}
/// What the fridge everybody arrives in is called.
pub const FRIDGE: &str = "The fridge";
/// Where a game socket is, on a server with a fridge (`{type:'room',room:{id,name,hall},games?}`: `Hub::tidy_info`'s
/// words; in the fridge the games there are to join), for a client without a page to show and choose from.
pub fn room_text(info: &Value) -> String {
    let mut told = info.clone();
    if told.is_object() {
        told["type"] = json!("room");
    }
    protocol::encode(&told)
}
/// A game socket's `cards` (`{type:'cards',action:'flip'|'stop'|'target',seat?}`) from the hotdog `player`: the seat
/// that acts is that hotdog's own place among the players, whatever the message says; `seat` is only the hotdog a
/// `target` picks, a whole number below the number of seats. Anything else (another action, a `seat` that is
/// missing, not whole or out of range) is passed over; so is what the game refuses (not that seat's go, no table).
fn cards(game: &mut crate::game::Game, player: u32, message: &Value) {
    let Some(seat) = game.seat(player) else {
        return;
    };
    let command = match message.get("action").and_then(Value::as_str) {
        Some("flip") => cards::Command::Flip,
        Some("stop") => cards::Command::Stop,
        Some("target") => {
            let picked = message.get("seat").and_then(protocol::integer).filter(|n| *n >= 0. && *n < game.seats() as f64);
            let Some(picked) = picked else {
                return;
            };
            cards::Command::Target(picked as usize)
        }
        _ => return,
    };
    game.cards(seat, command);
}
/// The card table as game sockets are told it: `{type:'cards',table}` with the table's view (kitchen_sim::cards).
fn table_text(table: &cards::Table) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        table: &'a cards::View,
    }
    protocol::encode(&Told { r#type: "cards", table: &table.view() })
}
/// The griddles as game sockets are told them: `{type:'griddle',griddles}` with each one's state (kitchen_sim::griddle).
fn griddle_text(states: &[griddle::State]) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        griddles: &'a [griddle::State],
    }
    protocol::encode(&Told { r#type: "griddle", griddles: states })
}
/// The fight as game sockets are told it: `{type:'kungfu', ...View}` (kitchen_sim::kungfu).
pub fn kungfu_text(view: &kungfu::View) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        #[serde(flatten)]
        view: &'a kungfu::View,
    }
    protocol::encode(&Told { r#type: "kungfu", view })
}
/// The titan as game sockets are told it: `{type:'titan', ...View}` (kitchen_sim::titan).
pub fn titan_text(view: &titan::View) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        #[serde(flatten)]
        view: &'a titan::View,
    }
    protocol::encode(&Told { r#type: "titan", view })
}
/// The hotdogs' reserves and reloads as game sockets are told them: `{type:'ammo',hotdogs}` with each one's
/// kitchen_sim::magazine `Stock` (its id, its reserve by gun, and the reload under way: `gun`, 0 for none, `at` the round's
/// clock it began, `of` how long it takes).
pub fn ammo_text(stocks: &[kitchen_sim::magazine::Stock]) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        hotdogs: &'a [kitchen_sim::magazine::Stock],
    }
    protocol::encode(&Told { r#type: "ammo", hotdogs: stocks })
}
/// The smoke as game sockets are told it: `{type:'smoke',clouds}` with each cloud's id, middle, radius and the round's
/// clock at the last puff into it (kitchen_sim::feast `Smoke`).
pub fn smoke_text(clouds: &[kitchen_sim::feast::Smoke]) -> String {
    #[derive(Serialize)]
    struct Told<'a> {
        r#type: &'static str,
        clouds: &'a [kitchen_sim::feast::Smoke],
    }
    protocol::encode(&Told { r#type: "smoke", clouds })
}
/// One game socket's frame: the shared `frame` (and its `state`) with this client's ack and body, encoded against
/// what it acknowledged (or as JSON), with the shots, splats and knocks it has not been told of yet.
/// How many game sockets in a room before their frames are encoded on several threads, and on how many at most.
const SHARED_FROM: usize = 32;
const ENCODERS: usize = 8;
#[allow(clippy::too_many_arguments)]
fn send_frame(peer: &mut Peer, frame: &Frame, state: &Arc<State>, checksum: u32, tick: u32, game: u64, ack: u32, mine: Option<Mine>) {
    let stream = &mut peer.stream;
    if stream.json {
        let mut value = serde_json::to_value(frame).unwrap_or_default();
        (value["tick"], value["ack"]) = (json!(tick), json!(ack));
        if let Some(mine) = mine {
            value["mine"] = json!(mine);
        }
        let text = protocol::encode(&value);
        (stream.bytes, stream.frames, stream.whole) = (stream.bytes + text.len() as u64, stream.frames + 1, stream.whole + 1);
        peer.outbox.send_text(text);
        return;
    }
    if stream.era != (game, frame.round) {
        (stream.era, stream.told) = ((game, frame.round), [0; 3]);
    }
    let events = Events {
        shots: frame.shots.iter().filter(|s| s.id > stream.told[0]).cloned().collect(),
        splats: frame.splats.iter().filter(|s| s.id > stream.told[1]).cloned().collect(),
        knocks: frame.knocks.iter().filter(|k| k.id > stream.told[2]).cloned().collect(),
    };
    stream.told = [
        events.shots.iter().map(|s| s.id).fold(stream.told[0], u32::max),
        events.splats.iter().map(|s| s.id).fold(stream.told[1], u32::max),
        events.knocks.iter().map(|k| k.id).fold(stream.told[2], u32::max),
    ];
    let base = stream.base().cloned();
    let header = Header { tick, base: base.as_ref().map_or(0, |(t, _)| *t), ack, checksum, elapsed: frame.elapsed, mine };
    let bytes = wire::encode_frame(&header, base.as_ref().map(|(_, s)| &**s), state, &events);
    stream.bytes += bytes.len() as u64;
    stream.frames += 1;
    if base.is_none() {
        stream.whole += 1;
        stream.resync = false;
    }
    stream.keep(tick, state.clone());
    peer.outbox.send_binary(bytes);
}
/// The steps owed at `now` when the next was due at `next`, each `step` long: every one that has come due (CATCH_UP at
/// most), when the next is due after them, and the time let go when more than CATCH_UP were owed (the next is then
/// due a step from now).
pub fn owed(next: Instant, now: Instant, step: Duration) -> (u32, Instant, Option<Duration>) {
    let (mut steps, mut next) = (0, next);
    while next <= now && steps < CATCH_UP {
        next += step;
        steps += 1;
    }
    if next <= now {
        return (steps, now + step, Some(now - next));
    }
    (steps, next, None)
}
/// The server's resident memory in bytes (Linux; 0 elsewhere).
pub fn resident() -> f64 {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1)?.parse::<f64>().ok()).map_or(0., |pages| pages * 4096.)
}
