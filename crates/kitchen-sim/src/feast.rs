// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Render-independent five-player survival rules. Positions are in metres.
use crate::{Navigation, Obstacle, ray_box, ray_sphere};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub const FLOOR: f32 = 0.9025;
pub const DECK: f32 = FLOOR + 0.28;
pub const NAMES: [&str; 5] = ["BUNNER", "FRANKIE", "MUSTARD", "REDDOG", "SESAME"];
pub const COLORS: [[f32; 3]; 5] = [
    [0.22, 0.79, 0.89],
    [1.0, 0.52, 0.23],
    [0.98, 0.82, 0.22],
    [0.91, 0.27, 0.42],
    [0.63, 0.48, 0.96],
];

pub fn obstacles() -> Vec<Obstacle> {
    vec![
        Obstacle {
            min: Vec2::new(-1.46, 3.10),
            max: Vec2::new(-0.96, 3.43),
        },
        Obstacle {
            min: Vec2::new(1.29, 3.17),
            max: Vec2::new(1.66, 3.43),
        },
        Obstacle {
            min: Vec2::new(-0.45, 2.70),
            max: Vec2::new(-0.23, 2.92),
        },
        Obstacle {
            min: Vec2::new(0.34, 2.45),
            max: Vec2::new(0.58, 2.64),
        },
    ]
}
pub fn ground(x: f32, z: f32) -> f32 {
    if (1.25..=1.76).contains(&x) && (3.16..=3.61).contains(&z) {
        return DECK;
    }
    if (0.55..=1.25).contains(&x) && (3.45..=3.61).contains(&z) {
        return FLOOR + (x - 0.55) / 0.70 * 0.28;
    }
    if (1.55..=1.75).contains(&x) && (2.46..=3.16).contains(&z) {
        return FLOOR + (z - 2.46) / 0.70 * 0.28;
    }
    FLOOR
}
pub fn walkable(p: Vec3) -> bool {
    p.x >= -1.8
        && p.x < 1.8
        && p.z >= 2.27
        && p.z < 3.63
        && obstacles().iter().all(|o| {
            p.y >= FLOOR + 0.255
                || p.x < o.min.x - 0.03
                || p.x > o.max.x + 0.03
                || p.z < o.min.y - 0.03
                || p.z > o.max.y + 0.03
        })
}
pub fn can_step(from: Vec3, to: Vec3) -> bool {
    let height = ground(to.x, to.z);
    height <= from.y + 0.045 && walkable(Vec3::new(to.x, height.max(to.y), to.z))
}
pub fn cover(o: Vec3, d: Vec3) -> f32 {
    obstacles()
        .iter()
        .filter_map(|b| {
            ray_box(
                o,
                d,
                Vec3::new(b.min.x, FLOOR, b.min.y),
                Vec3::new(b.max.x, FLOOR + 0.25, b.max.y),
            )
        })
        .fold(12., f32::min)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    Warmup,
    Wave,
    FreeForAll,
    RoundOver,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub p: [f32; 3],
    pub yaw: f32,
    pub hp: f32,
    pub alive: bool,
    pub bot: bool,
    pub consumed: bool,
    pub score: u32,
    pub kills: u32,
    pub meals: u32,
    pub weapon: usize,
    pub ammo: [i32; 5],
    pub owned: [bool; 5],
    pub infected: bool,
    #[serde(skip)]
    pub cooldown: f32,
    #[serde(skip)]
    pub bite_cooldown: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Zombie {
    pub id: u32,
    pub p: [f32; 3],
    pub yaw: f32,
    pub hp: f32,
    pub born: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Shot {
    pub id: u32,
    pub owner: u32,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub time: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pickup {
    pub id: usize,
    pub p: [f32; 3],
    pub weapon: usize,
    pub ammo: i32,
    pub ready: f32,
}
pub struct Feast {
    pub players: Vec<Player>,
    pub enemies: Vec<Zombie>,
    pub pickups: Vec<Pickup>,
    pub shots: Vec<Shot>,
    pub stage: Stage,
    pub elapsed: f32,
    pub famine_at: f32,
    pub warmup: f32,
    pub wave_spawned: u32,
    pub wave_kills: u32,
    pub winner: Option<u32>,
    pub alert: String,
    pub friendly_fire_events: u32,
    pub demo: bool,
    pub round: u32,
    pub over_at: f32,
    spawn_in: f32,
    next_shot: u32,
    demo_shot: bool,
    nav: Navigation,
}
impl Feast {
    pub fn new(demo: bool) -> Self {
        let starts = [
            (0.83, 3.23),
            (0.30, 3.08),
            (-0.05, 2.52),
            (0.94, 2.48),
            (-0.65, 3.55),
        ];
        let players = starts
            .iter()
            .enumerate()
            .map(|(i, &(x, z))| Player {
                id: i as u32 + 1,
                name: NAMES[i].into(),
                p: [x, FLOOR, z],
                yaw: 0.9,
                hp: 100.,
                alive: true,
                bot: demo || i > 0,
                ammo: [-1, if demo || i > 0 { 60 } else { 3 }, 0, 0, 0],
                owned: [true, true, false, false, false],
                weapon: 1,
                ..Default::default()
            })
            .collect();
        let items = [
            (-0.70, 2.45, 2, 6),
            (0.06, 3.40, 3, 90),
            (1.60, 2.38, 4, 4),
            (-1.65, 2.40, 1, 12),
            (-0.06, 2.38, 1, 12),
            (1.10, 2.55, 2, 4),
        ];
        Self {
            players,
            enemies: vec![],
            pickups: items
                .iter()
                .enumerate()
                .map(|(id, &(x, z, weapon, ammo))| Pickup {
                    id,
                    p: [x, FLOOR + 0.04, z],
                    weapon,
                    ammo,
                    ready: 0.,
                })
                .collect(),
            shots: vec![],
            stage: Stage::Warmup,
            elapsed: 0.,
            famine_at: 0.,
            warmup: if demo { 3. } else { 12. },
            wave_spawned: 0,
            wave_kills: 0,
            winner: None,
            alert: "ONE WAVE. FIVE HOTDOGS. STAY TOGETHER.".into(),
            friendly_fire_events: 0,
            demo,
            round: 1,
            over_at: 0.,
            spawn_in: 0.,
            next_shot: 1,
            demo_shot: false,
            nav: Navigation::new(
                Vec2::new(-1.8, 2.27),
                Vec2::new(1.8, 3.63),
                0.04,
                0.035,
                &obstacles(),
            ),
        }
    }
    pub fn reset(&mut self) {
        let round = self.round + 1;
        *self = Self::new(self.demo);
        self.round = round;
    }
    pub fn player(&self, id: u32) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }
    pub fn player_mut(&mut self, id: u32) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }
    fn shot(&mut self, owner: u32, a: Vec3, b: Vec3) {
        self.shots.push(Shot {
            id: self.next_shot,
            owner,
            a: a.to_array(),
            b: b.to_array(),
            time: self.elapsed,
        });
        self.next_shot += 1;
    }
    pub fn move_player(&mut self, id: u32, to: Vec3, yaw: f32) {
        if let Some(p) = self.player_mut(id) {
            if p.alive && can_step(Vec3::from_array(p.p), to) {
                p.p = to.to_array();
                p.yaw = yaw;
            }
        }
    }
    pub fn pickup(&mut self, id: u32, item: usize) -> bool {
        let Some(p) = self.player(id) else {
            return false;
        };
        let Some(item) = self.pickups.get(item) else {
            return false;
        };
        if !p.alive
            || item.ready > self.elapsed
            || Vec3::from_array(item.p).distance(Vec3::from_array(p.p) + Vec3::Y * 0.04) > 0.17
        {
            return false;
        }
        let (index, w, ammo) = (item.id, item.weapon, item.ammo);
        let time = self.elapsed;
        if let Some(p) = self.player_mut(id) {
            p.owned[w] = true;
            p.ammo[w] += ammo;
            p.weapon = w;
        }
        self.pickups[index].ready = time + 18.;
        true
    }
    pub fn eat(&mut self, id: u32) -> bool {
        if self.stage != Stage::FreeForAll {
            return false;
        }
        let Some(p) = self.player(id) else {
            return false;
        };
        if !p.alive || p.bite_cooldown > 0. {
            return false;
        }
        let pos = Vec3::from_array(p.p);
        let target = self
            .players
            .iter()
            .filter(|t| t.id != id && !t.consumed && Vec3::from_array(t.p).distance(pos) < 0.17)
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
            .map(|p| p.id);
        let Some(target) = target else {
            return false;
        };
        let alive = self.player(target).unwrap().alive;
        let meal = if alive {
            let old = self.player(target).unwrap().hp;
            self.hurt(target, 24.);
            old.min(24.) * 0.8
        } else {
            self.player_mut(target).unwrap().consumed = true;
            38.
        };
        if let Some(p) = self.player_mut(id) {
            p.hp = (p.hp + meal).min(100.);
            p.bite_cooldown = 0.8;
            p.meals += 1;
            p.weapon = 0;
            p.score += 25;
        }
        self.friendly_fire_events += 1;
        true
    }
    pub fn hurt(&mut self, id: u32, amount: f32) {
        if let Some(p) = self.player_mut(id) {
            if p.alive {
                p.hp = (p.hp - amount).max(0.);
                p.alive = p.hp > 0.;
            }
        }
    }
    pub fn fire(&mut self, id: u32, direction: Vec3, weapon: usize) -> bool {
        if self.stage == Stage::RoundOver || weapon > 4 {
            return false;
        }
        let Some(p) = self.player(id) else {
            return false;
        };
        if !p.alive || p.cooldown > 0. || !p.owned[weapon] || (weapon > 0 && p.ammo[weapon] <= 0) {
            return false;
        }
        if weapon == 0 && self.stage == Stage::FreeForAll {
            return self.eat(id);
        }
        let origin = Vec3::from_array(p.p) + Vec3::Y * 0.135;
        let dir = direction.normalize_or_zero();
        if dir.length_squared() < 0.9 {
            return false;
        }
        let max = cover(origin, dir).min(if weapon == 0 {
            0.21
        } else if weapon == 3 {
            0.65
        } else {
            12.
        });
        let p = self.player_mut(id).unwrap();
        p.cooldown = [0.48, 0.35, 1.05, 0.1, 1.2][weapon];
        p.weapon = weapon;
        if weapon > 0 {
            p.ammo[weapon] -= 1;
        }
        let mut nearest = max;
        let mut zombie = None;
        let mut opponent = None;
        for e in &self.enemies {
            if let Some(t) = ray_sphere(origin, dir, Vec3::from_array(e.p) + Vec3::Y * 0.075, 0.065)
            {
                if t < nearest {
                    nearest = t;
                    zombie = Some(e.id);
                }
            }
        }
        if self.stage == Stage::FreeForAll {
            for p in &self.players {
                if p.id != id && p.alive {
                    if let Some(t) =
                        ray_sphere(origin, dir, Vec3::from_array(p.p) + Vec3::Y * 0.105, 0.055)
                    {
                        if t < nearest {
                            nearest = t;
                            opponent = Some(p.id);
                            zombie = None;
                        }
                    }
                }
            }
        }
        if weapon > 0 {
            self.shot(id, origin, origin + dir * nearest);
        }
        if let Some(target) = zombie {
            if let Some(e) = self.enemies.iter_mut().find(|e| e.id == target) {
                e.hp -= [30., 35., 100., 12., 100.][weapon];
            }
            let before = self.enemies.len();
            self.enemies.retain(|e| e.hp > 0.);
            if self.enemies.len() < before {
                self.wave_kills += 1;
                let p = self.player_mut(id).unwrap();
                p.kills += 1;
                p.score += 100;
            }
        }
        if let Some(target) = opponent {
            self.hurt(target, [24., 18., 55., 4., 70.][weapon]);
            self.friendly_fire_events += 1;
        }
        true
    }
    fn begin_famine(&mut self) {
        self.stage = Stage::FreeForAll;
        self.famine_at = self.elapsed;
        self.alert = "FOOD EMERGENCY: ONLY HOTDOGS REMAIN. FREE FOR ALL. EAT TO SURVIVE.".into();
    }
    fn advance_actor(&mut self, id: u32, target: Vec3, dt: f32) {
        let Some(p) = self.player(id) else {
            return;
        };
        let old = Vec3::from_array(p.p);
        let mut goal = target;
        if target.y > FLOOR + 0.12 && old.y < FLOOR + 0.24 {
            goal = if old.x > 1.48 {
                Vec3::new(1.65, FLOOR, 2.48)
            } else {
                Vec3::new(0.58, FLOOR, 3.53)
            };
            if old.distance(goal) < 0.10 || old.y > FLOOR + 0.01 {
                goal = if old.x > 1.48 {
                    Vec3::new(1.65, DECK, 3.3)
                } else {
                    Vec3::new(1.40, DECK, 3.53)
                };
            }
        }
        let a = Vec2::new(old.x, old.z);
        let b = Vec2::new(goal.x, goal.z);
        let mut route = vec![];
        let direction = if self.nav.path(a, b, &mut route) && !route.is_empty() {
            route[0] - a
        } else {
            b - a
        };
        let step = direction.normalize_or_zero() * dt * 0.34;
        let mut next = old;
        for candidate in [
            Vec3::new(old.x + step.x, old.y, old.z + step.y),
            Vec3::new(old.x + step.x, old.y, old.z),
            Vec3::new(old.x, old.y, old.z + step.y),
        ] {
            if can_step(old, candidate) {
                next = Vec3::new(candidate.x, ground(candidate.x, candidate.z), candidate.z);
                break;
            }
        }
        if let Some(p) = self.player_mut(id) {
            p.p = next.to_array();
            p.yaw = (-direction.x).atan2(-direction.y);
        }
    }
    pub fn tick(&mut self, seconds: f32) {
        let mut remaining = seconds.clamp(0., 10.);
        while remaining > 0.00001 {
            let dt = remaining.min(1. / 30.);
            self.step(dt);
            remaining -= dt;
        }
    }
    fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        self.shots.retain(|s| self.elapsed - s.time < 0.4);
        for p in &mut self.players {
            p.cooldown = (p.cooldown - dt).max(0.);
            p.bite_cooldown = (p.bite_cooldown - dt).max(0.);
        }
        if self.stage == Stage::RoundOver {
            if self.demo && self.elapsed - self.over_at > 8. {
                self.reset();
            }
            return;
        }
        if self.stage == Stage::Warmup && self.elapsed >= self.warmup {
            self.stage = Stage::Wave;
            self.alert = "ZOMBIE WAVE 1 / 1. COOPERATE WHILE YOU CAN.".into();
        }
        if self.stage == Stage::Wave {
            self.spawn_in -= dt;
            if self.spawn_in <= 0. && self.wave_spawned < 6 {
                self.wave_spawned += 1;
                self.spawn_in = 1.2;
                self.enemies.push(Zombie {
                    id: self.wave_spawned,
                    p: [-1.23 + (self.wave_spawned % 3) as f32 * 0.035, FLOOR, 3.02],
                    yaw: 0.,
                    hp: 70.,
                    born: self.elapsed,
                });
            }
            let zombies = self.enemies.clone();
            for z in zombies {
                let target = self
                    .players
                    .iter()
                    .filter(|p| p.alive)
                    .min_by(|a, b| {
                        Vec3::from_array(a.p)
                            .distance_squared(Vec3::from_array(z.p))
                            .total_cmp(
                                &Vec3::from_array(b.p).distance_squared(Vec3::from_array(z.p)),
                            )
                    })
                    .cloned();
                if let Some(target) = target {
                    let delta = Vec3::from_array(target.p) - Vec3::from_array(z.p);
                    if delta.length() < 0.09 {
                        self.hurt(target.id, dt * 14.);
                    }
                    let mut route = vec![];
                    self.nav.path(
                        Vec2::new(z.p[0], z.p[2]),
                        Vec2::new(target.p[0], target.p[2]),
                        &mut route,
                    );
                    if let Some(next) = route.first() {
                        let step =
                            (*next - Vec2::new(z.p[0], z.p[2])).normalize_or_zero() * dt * 0.10;
                        if let Some(e) = self.enemies.iter_mut().find(|e| e.id == z.id) {
                            e.p[0] += step.x;
                            e.p[2] += step.y;
                            e.yaw = (-step.x).atan2(-step.y);
                        }
                    }
                }
            }
            if self.wave_spawned == 6 && self.enemies.is_empty() {
                self.begin_famine();
            }
        }
        if self.stage == Stage::FreeForAll {
            let ids: Vec<u32> = self
                .players
                .iter()
                .filter(|p| p.alive)
                .map(|p| p.id)
                .collect();
            for id in ids {
                self.hurt(id, dt * 2.2);
            }
            // A visible opening betrayal demonstrates that friendly fire is now enabled.
            if self.demo && !self.demo_shot && self.elapsed - self.famine_at > 3. {
                let a = Vec3::from_array(self.players[1].p) + Vec3::Y * 0.105;
                let b = Vec3::from_array(self.players[2].p) + Vec3::Y * 0.105;
                self.shot(2, a, b);
                self.hurt(3, 18.);
                self.friendly_fire_events += 1;
                self.demo_shot = true;
            }
        }
        if matches!(self.stage, Stage::Wave | Stage::FreeForAll)
            && (self.elapsed * 5.).floor() != ((self.elapsed - dt) * 5.).floor()
        {
            let origin = Vec3::new(1.47, 1.20, 3.10);
            let direction = (Vec3::new(1.47, FLOOR + 0.08, 2.40) - origin).normalize();
            let range = cover(origin, direction).min(1.4);
            self.shot(0, origin, origin + direction * range);
            let hit: Vec<u32> = self
                .players
                .iter()
                .filter(|p| {
                    p.alive
                        && ray_sphere(
                            origin,
                            direction,
                            Vec3::from_array(p.p) + Vec3::Y * 0.08,
                            0.04,
                        )
                        .is_some_and(|d| d < range)
                })
                .map(|p| p.id)
                .collect();
            for id in hit {
                self.hurt(id, 4.);
            }
        }
        let bots: Vec<Player> = self
            .players
            .iter()
            .filter(|p| p.bot && p.alive)
            .cloned()
            .collect();
        for p in bots {
            let origin = Vec3::from_array(p.p);
            if self.stage == Stage::Wave {
                let target = self
                    .enemies
                    .iter()
                    .min_by(|a, b| {
                        Vec3::from_array(a.p)
                            .distance_squared(origin)
                            .total_cmp(&Vec3::from_array(b.p).distance_squared(origin))
                    })
                    .cloned();
                if let Some(target) = target {
                    let goal = Vec3::from_array(target.p);
                    let aim =
                        (goal + Vec3::Y * 0.075 - origin - Vec3::Y * 0.135).normalize_or_zero();
                    if cover(origin + Vec3::Y * 0.135, aim) + 0.02 >= origin.distance(goal) {
                        if let Some(actor) = self.player_mut(p.id) {
                            actor.yaw = (-aim.x).atan2(-aim.z);
                        }
                        self.fire(p.id, aim, 1);
                    } else {
                        self.advance_actor(p.id, goal, dt);
                    }
                }
            } else if self.stage == Stage::FreeForAll && self.elapsed - self.famine_at > 4. {
                let target = self
                    .players
                    .iter()
                    .filter(|t| t.id != p.id && !t.consumed && (t.alive || p.hp < 80.))
                    .min_by(|a, b| {
                        Vec3::from_array(a.p)
                            .distance_squared(origin)
                            .total_cmp(&Vec3::from_array(b.p).distance_squared(origin))
                    })
                    .cloned();
                if let Some(target) = target {
                    if origin.distance(Vec3::from_array(target.p)) < 0.15 {
                        self.eat(p.id);
                    } else {
                        self.advance_actor(p.id, Vec3::from_array(target.p), dt);
                    }
                }
            } else if self.stage == Stage::Warmup {
                // All five actors move during the demo's preparation period.
                let angle = self.elapsed * 0.7 + p.id as f32;
                let goal = Vec3::new(
                    p.p[0] + angle.cos() * 0.12,
                    FLOOR,
                    p.p[2] + angle.sin() * 0.12,
                );
                self.advance_actor(p.id, goal, dt);
            }
        }
        if self.stage == Stage::FreeForAll {
            let living: Vec<u32> = self
                .players
                .iter()
                .filter(|p| p.alive)
                .map(|p| p.id)
                .collect();
            if living.len() <= 1 {
                self.stage = Stage::RoundOver;
                self.over_at = self.elapsed;
                self.winner = living.first().copied();
                self.alert = self
                    .winner
                    .and_then(|id| self.player(id))
                    .map(|p| format!("{} IS THE LAST HOTDOG STANDING", p.name))
                    .unwrap_or_else(|| "NO SURVIVORS. THE KITCHEN GOES QUIET.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_active_demo_players() {
        let mut s = Feast::new(true);
        let old = s.players[0].p;
        s.tick(1.);
        assert_eq!(s.players.len(), 5);
        assert!(s.players.iter().all(|p| p.bot && p.alive));
        assert_ne!(s.players[0].p, old);
    }
    #[test]
    fn friendly_fire_is_gated_by_wave_completion() {
        let mut s = Feast::new(false);
        s.players[0].p = [0., FLOOR, 2.4];
        s.players[1].p = [0., FLOOR, 2.7];
        s.stage = Stage::Wave;
        assert!(s.fire(1, Vec3::Z, 1));
        assert_eq!(s.players[1].hp, 100.);
        s.players[0].cooldown = 0.;
        s.begin_famine();
        assert!(s.fire(1, Vec3::Z, 1));
        assert_eq!(s.players[1].hp, 82.);
    }
    #[test]
    fn demo_produces_one_last_survivor() {
        let mut s = Feast::new(true);
        for _ in 0..3600 {
            s.tick(1. / 30.);
            if s.stage == Stage::RoundOver {
                break;
            }
        }
        assert_eq!(s.stage, Stage::RoundOver);
        assert_eq!(s.players.iter().filter(|p| p.alive).count(), 1);
        assert!(s.winner.is_some());
    }
    #[test]
    fn one_wave_then_famine() {
        let mut s = Feast::new(true);
        for _ in 0..1800 {
            s.tick(1. / 30.);
            if s.stage == Stage::FreeForAll {
                break;
            }
        }
        assert_eq!(s.wave_spawned, 6);
        assert_eq!(s.wave_kills, 6);
        assert_eq!(s.stage, Stage::FreeForAll);
        assert!(s.alert.contains("ONLY HOTDOGS"));
    }
    #[test]
    fn hunger_and_eating_transfer_health() {
        let mut s = Feast::new(false);
        s.begin_famine();
        s.players[0].hp = 40.;
        s.players[1].p = s.players[0].p;
        let before = s.players[1].hp;
        assert!(s.eat(1));
        assert!(s.players[0].hp > 40.);
        assert!(s.players[1].hp < before);
        assert!(!s.eat(1));
    }
    #[test]
    fn corpses_are_food_only_once() {
        let mut s = Feast::new(false);
        s.begin_famine();
        s.players[0].hp = 20.;
        s.players[1].p = s.players[0].p;
        s.hurt(2, 100.);
        assert!(s.eat(1));
        assert!(s.players[1].consumed);
        assert_eq!(s.players[0].hp, 58.);
    }
    #[test]
    fn both_ramps_reach_deck_without_jumping() {
        for route in [((0.55, 3.53), (1.40, 3.53)), ((1.65, 2.46), (1.65, 3.30))] {
            let mut p = Vec3::new(route.0.0, FLOOR, route.0.1);
            for i in 1..=100 {
                let t = i as f32 / 100.;
                let q = Vec3::new(
                    route.0.0 + (route.1.0 - route.0.0) * t,
                    p.y,
                    route.0.1 + (route.1.1 - route.0.1) * t,
                );
                assert!(can_step(p, q));
                p = Vec3::new(q.x, ground(q.x, q.z), q.z);
            }
            assert!((p.y - DECK).abs() < 0.0001);
        }
    }
    #[test]
    fn cannot_snap_up_side_of_turret() {
        assert!(!can_step(
            Vec3::new(1.2, FLOOR, 3.3),
            Vec3::new(1.26, FLOOR, 3.3)
        ));
    }
    #[test]
    fn demo_shows_friendly_fire_and_a_meal() {
        let mut s = Feast::new(true);
        for _ in 0..3600 {
            s.tick(1. / 30.);
            if s.players.iter().any(|p| p.meals > 0) {
                break;
            }
        }
        assert!(s.friendly_fire_events > 0);
        assert!(s.players.iter().any(|p| p.meals > 0));
    }
}
