// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The fridge and its games for a client without a page (the native one): on a server with a fridge
//! (crates/server/src/hub.rs) everybody arrives in the fridge, and the server says beside its frames where this client
//! is and, in the fridge, the games there are (`{type:'room',room:{id,name,hall},games?}`; `hear`). A panel at the
//! left says it, and three keys do what the page's panel does in a browser (lobby.js):
//!
//! - in the fridge: **G** starts a game, **J** joins the game the panel points at, **L** points at the next;
//! - in a game: **Backspace** twice goes back to the fridge.
//!
//! They go to the server as the page's own words, on the game socket (`{type:'game',action:'create'|'join'|'leave'}`:
//! `network::send` takes them from `Rooms::take`). What the server refuses comes back as a notice, shown for a while.
//! A game this client starts has nobody leading it until somebody with a page joins (a client without one chooses no
//! mode or map), so it plays what the server was started with.
//!
//! **The intro, then the fridge** (`Intro`): started with nothing asked of it, the native game plays the breakfast
//! intro and then joins the server, in the fridge; Enter skips the intro. The game was started as single player's, so
//! it starts itself again as the server's (`again`: the same program and arguments, with `--connect`).
use bevy::prelude::*;

pub struct Plugin;

impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rooms>().add_systems(Update, (keys, panel).chain()).add_systems(Update, intro);
    }
}

/// A game there is to join, as the server lists it.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Row {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub map: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub players: u32,
    #[serde(default)]
    pub capacity: u32,
}

/// Where this client is on a server with a fridge, and what it has asked.
#[derive(Resource, Default)]
pub struct Rooms {
    /// The server has said where this is (a server without a fridge never does, and nothing is shown).
    pub known: bool,
    pub hall: bool,
    pub name: String,
    pub games: Vec<Row>,
    /// The game the panel points at.
    pick: usize,
    asks: Vec<String>,
    /// What the server refused, and until when it is shown; until when a second Backspace leaves.
    notice: String,
    notice_until: f32,
    leaving: f32,
    shown: Option<Entity>,
}

impl Rooms {
    /// What has been asked since the last call, for `network::send`.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.asks)
    }
    fn ask(&mut self, action: &str, id: Option<u64>) {
        let mut message = serde_json::json!({"type": "game", "action": action});
        if let Some(id) = id {
            message["id"] = id.into();
        }
        self.asks.push(message.to_string());
    }
    /// The server's word on where this is.
    pub fn hear(&mut self, message: &serde_json::Value) {
        self.known = true;
        self.hall = message["room"]["hall"].as_bool().unwrap_or(false);
        self.name = message["room"]["name"].as_str().unwrap_or("").into();
        self.games = serde_json::from_value(message["games"].clone()).unwrap_or_default();
        self.pick = self.pick.min(self.games.len().saturating_sub(1));
        self.leaving = 0.;
    }
    /// Something the server refused.
    pub fn refused(&mut self, message: &serde_json::Value, now: f32) {
        (self.notice, self.notice_until) = (message["text"].as_str().unwrap_or("").into(), now + 5.);
    }
    /// A key was pressed: G, J and L in the fridge, Backspace (twice within three seconds) in a game.
    fn press(&mut self, key: KeyCode, now: f32) {
        match (self.hall, key) {
            (true, KeyCode::KeyG) => self.ask("create", None),
            (true, KeyCode::KeyJ) => {
                if let Some(id) = self.games.get(self.pick).map(|game| game.id) {
                    self.ask("join", Some(id));
                }
            }
            (true, KeyCode::KeyL) if !self.games.is_empty() => self.pick = (self.pick + 1) % self.games.len(),
            (false, KeyCode::Backspace) if now < self.leaving => {
                self.ask("leave", None);
                self.leaving = 0.;
            }
            (false, KeyCode::Backspace) => self.leaving = now + 3.,
            _ => {}
        }
    }
    /// The panel's words.
    fn words(&self, now: f32) -> String {
        let mut lines = vec![];
        if self.hall {
            lines.push("THE FRIDGE".to_string());
            lines.push("G   START A GAME".into());
            match self.games.get(self.pick) {
                Some(game) => {
                    let doing = if game.stage == "Lobby" { "getting ready" } else { "playing" };
                    lines.push(format!("J   JOIN  {}", game.name.to_uppercase()));
                    lines.push(format!("    {} ON {}, {} OF {}, {}", game.mode.to_uppercase(), game.map.to_uppercase(), game.players, game.capacity, doing.to_uppercase()));
                    if self.games.len() > 1 {
                        lines.push(format!("L   NEXT GAME ({} OF {})", self.pick + 1, self.games.len()));
                    }
                }
                None => lines.push("    NO GAMES YET".into()),
            }
        } else {
            lines.push(self.name.to_uppercase());
            lines.push(if now < self.leaving { "BACKSPACE AGAIN: BACK TO THE FRIDGE".into() } else { "BACKSPACE   BACK TO THE FRIDGE".into() });
        }
        if now < self.notice_until && !self.notice.is_empty() {
            lines.push(String::new());
            lines.push(self.notice.to_uppercase());
        }
        lines.join("\n")
    }
}

fn keys(time: Res<Time<Real>>, pressed: Res<ButtonInput<KeyCode>>, menu: Option<Res<crate::menu::Menu>>, mut rooms: ResMut<Rooms>) {
    if !rooms.known || menu.is_some_and(|menu| menu.open) {
        return;
    }
    for key in [KeyCode::KeyG, KeyCode::KeyJ, KeyCode::KeyL, KeyCode::Backspace] {
        if pressed.just_pressed(key) {
            rooms.press(key, time.elapsed_secs());
        }
    }
}

#[derive(Component)]
struct Panel;

fn panel(mut commands: Commands, time: Res<Time<Real>>, mut rooms: ResMut<Rooms>, mut texts: Query<(&mut Text, &mut Visibility), With<Panel>>) {
    // (In a browser the page's own panel says all this.)
    if cfg!(target_arch = "wasm32") || !rooms.known {
        return;
    }
    let entity = *rooms.shown.get_or_insert_with(|| {
        commands
            .spawn((
                Panel,
                Text::new(""),
                TextFont { font_size: FontSize::Px(15.), ..default() },
                TextColor(Color::srgb(0.96, 0.95, 0.87)),
                Node { position_type: PositionType::Absolute, left: Val::Px(28.), top: Val::Percent(38.), padding: UiRect::all(Val::Px(12.)), border_radius: BorderRadius::all(Val::Px(8.)), ..default() },
                BackgroundColor(Color::srgba(0.05, 0.105, 0.105, 0.82)),
                GlobalZIndex(5),
            ))
            .id()
    });
    if let Ok((mut text, mut visibility)) = texts.get_mut(entity) {
        let words = rooms.words(time.elapsed_secs());
        if text.0 != words {
            text.0 = words;
        }
        *visibility = Visibility::Visible;
    }
}

/// The intro is played before the server is joined (runtime.rs, `Options::then`): the server to join when it is over.
#[derive(Resource)]
pub struct Intro {
    pub server: String,
    hint: Option<Entity>,
}

impl Intro {
    pub fn new(server: String) -> Self {
        Self { server, hint: None }
    }
}

/// Set when the game is to start itself again as the server's (`again`, after the app has closed).
static AGAIN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// While the intro plays before the fridge: says that Enter skips it, and when it is over, or skipped, closes the game
/// to start it again as the server's.
fn intro(mut commands: Commands, time: Res<Time<Real>>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, menu: Option<Res<crate::menu::Menu>>, shift: Option<Res<crate::maya::BreakfastShift>>, intro: Option<ResMut<Intro>>, mut exit: MessageWriter<AppExit>) {
    let Some(mut intro) = intro else { return };
    if intro.hint.is_none() {
        intro.hint = Some(
            commands
                .spawn((
                    Text::new("ENTER   SKIP TO THE FRIDGE"),
                    TextFont { font_size: FontSize::Px(15.), ..default() },
                    TextColor(Color::srgb(0.96, 0.95, 0.87)),
                    Node { position_type: PositionType::Absolute, right: Val::Px(28.), bottom: Val::Px(24.), padding: UiRect::all(Val::Px(10.)), border_radius: BorderRadius::all(Val::Px(8.)), ..default() },
                    BackgroundColor(Color::srgba(0.05, 0.105, 0.105, 0.82)),
                    GlobalZIndex(5),
                ))
                .id(),
        );
    }
    let skipped = !menu.is_some_and(|menu| menu.open) && (keys.just_pressed(KeyCode::Enter) || pads.iter().any(|pad| pad.just_pressed(GamepadButton::Start)));
    // (A check's switch: HOTDOG_INTRO_SECONDS ends the intro after so long, where nobody can press a key.)
    let timed = std::env::var("HOTDOG_INTRO_SECONDS").ok().and_then(|s| s.parse::<f32>().ok()).is_some_and(|after| time.elapsed_secs() > after);
    if skipped || timed || shift.is_some_and(|shift| shift.finished()) {
        *AGAIN.lock().unwrap() = Some(intro.server.clone());
        exit.write(AppExit::Success);
    }
}

/// After the app has closed: if the intro handed over to the server, the game starts again as the server's, with the
/// arguments it was given and `--connect SERVER`. Otherwise nothing.
pub fn again() {
    let Some(server) = AGAIN.lock().unwrap().take() else { return };
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let Ok(program) = std::env::current_exe() else { return };
        let mut command = std::process::Command::new(program);
        command.args(std::env::args_os().skip(1)).arg("--connect").arg(&server);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let error = command.exec();
            eprintln!("hotdog-simulator: could not start again for {server}: {error}");
        }
        #[cfg(not(unix))]
        if let Err(error) = command.spawn() {
            eprintln!("hotdog-simulator: could not start again for {server}: {error}");
        }
    }
    let _ = server;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_fridge_lists_its_games_and_its_keys_start_join_and_point_at_the_next() {
        let mut rooms = Rooms::default();
        rooms.hear(&json!({"type": "room", "room": {"id": 0, "name": "The Fridge", "hall": true}, "games": []}));
        assert!(rooms.known && rooms.hall && rooms.words(0.).contains("NO GAMES YET"));
        rooms.press(KeyCode::KeyJ, 0.);
        rooms.press(KeyCode::KeyL, 0.);
        assert!(rooms.take().is_empty(), "nothing to join");
        rooms.press(KeyCode::KeyG, 0.);
        assert_eq!(rooms.take(), vec![json!({"type": "game", "action": "create"}).to_string()]);
        rooms.hear(&json!({"type": "room", "room": {"id": 0, "name": "The Fridge", "hall": true}, "games": [
            {"id": 3, "name": "Cy's table", "mode": "siege", "map": "Counter Siege", "stage": "Lobby", "players": 2, "capacity": 5, "host": null},
            {"id": 7, "name": "Late", "mode": "ffa", "map": "Toaster Alley", "stage": "FreeForAll", "players": 5, "capacity": 5, "host": "Di"}]}));
        let words = rooms.words(0.);
        assert!(words.contains("JOIN  CY'S TABLE") && words.contains("SIEGE ON COUNTER SIEGE, 2 OF 5, GETTING READY") && words.contains("NEXT GAME (1 OF 2)"), "{words}");
        rooms.press(KeyCode::KeyL, 0.);
        assert!(rooms.words(0.).contains("JOIN  LATE") && rooms.words(0.).contains("PLAYING"));
        rooms.press(KeyCode::KeyJ, 0.);
        assert_eq!(rooms.take(), vec![json!({"type": "game", "action": "join", "id": 7}).to_string()]);
        rooms.press(KeyCode::KeyL, 0.);
        assert!(rooms.words(0.).contains("CY'S TABLE"), "round to the first again");
        // A list that got shorter leaves the panel pointing at a game there is.
        rooms.press(KeyCode::KeyL, 0.);
        rooms.hear(&json!({"type": "room", "room": {"id": 0, "name": "The Fridge", "hall": true}, "games": [{"id": 3, "name": "Cy's table"}]}));
        rooms.press(KeyCode::KeyJ, 0.);
        assert_eq!(rooms.take(), vec![json!({"type": "game", "action": "join", "id": 3}).to_string()]);
        rooms.refused(&json!({"type": "notice", "text": "That game is full."}), 10.);
        assert!(rooms.words(12.).contains("THAT GAME IS FULL.") && !rooms.words(16.).contains("FULL"));
    }

    #[test]
    fn in_a_game_backspace_twice_goes_back_to_the_fridge_and_the_fridges_keys_do_nothing() {
        let mut rooms = Rooms::default();
        rooms.hear(&json!({"type": "room", "room": {"id": 3, "name": "Cy's table", "hall": false}}));
        assert!(rooms.words(0.).starts_with("CY'S TABLE\nBACKSPACE   BACK TO THE FRIDGE"));
        for key in [KeyCode::KeyG, KeyCode::KeyJ, KeyCode::KeyL] {
            rooms.press(key, 0.);
        }
        rooms.press(KeyCode::Backspace, 1.);
        assert!(rooms.take().is_empty() && rooms.words(2.).contains("BACKSPACE AGAIN"));
        rooms.press(KeyCode::Backspace, 9.);
        assert!(rooms.take().is_empty(), "too late: that was a first press again");
        rooms.press(KeyCode::Backspace, 10.);
        assert_eq!(rooms.take(), vec![json!({"type": "game", "action": "leave"}).to_string()]);
    }
}
