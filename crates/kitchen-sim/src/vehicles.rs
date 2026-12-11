// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! **Vehicles** (`vehicles` among the rules: `mode=ffa vehicles`, the sandbox's `sandbox vehicles`): toys left on the
//! counter that a hotdog can ride and drive. A set of three is parked near the middle of the map when the round has
//! them: a **tank** (slow, turns on the spot, its turret looks where its driver looks and the trigger fires its
//! cannon: a relish glob), a **4x4** (fast, steers only while it rolls) and an **airplane** (rolls like the 4x4 until
//! it is fast enough, then climbs and dives with its pilot's look and banks with the stick; too slow in the air, it
//! sinks). A hotdog rides on top, in the open: it can be shot there like anybody, and from the 4x4 and the airplane
//! it fires its own gun.
//!
//! **Inputs** (net.rs `Command`, no new bits): the use key (`button::GRAB`) beside a vehicle nobody drives gets on
//! (`Feast::board`), and pressed again gets off, beside it. While riding the whole command goes to `Feast::drive`:
//! the stick is the throttle (ahead and back) and the steering, the look is where the turret points and how the
//! airplane climbs, the trigger fires. Nothing else a hotdog does on foot is done from the seat.
//!
//! **Moving.** A vehicle is a disc of its radius on the ground: a step is taken when every point round its rim may
//! stand where it would be (`Level::walkable`) and its middle may step there (`Level::can_step`: ramps are climbed,
//! ledges are not); otherwise it slides along whichever axis is free, or stops. The airplane in the air is stopped by
//! anything it would fly into, by the edge of the counter and by a ceiling CEILING above it. A hotdog a moving vehicle
//! runs into is hurt for as long as it is under it, more the faster it goes (`VEHICLE` on the kill feed, its driver's
//! kill); hotdogs otherwise walk past a vehicle as if it were not there, and vehicles pass through each other and
//! through the loose objects: this is the first cut.
//!
//! **Told.** `Feast::vehicles` is the whole state. The frames do not carry it: online the server says it beside them
//! whenever it changes (`{type:'vehicles',list}`, crates/server hub.rs), and a client shows each vehicle eased towards
//! the last it heard (src/vehicles.rs). A rider's hotdog is where the seat is, in the frames as in the simulation.
use crate::feast::{FLOOR, Feast, HOTDOG_RADIUS, sightline};
use crate::net::{Command, button};
use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const TANK: u8 = 0;
pub const TRUCK: u8 = 1;
pub const PLANE: u8 = 2;
pub const KINDS: usize = 3;
pub const NAMES: [&str; KINDS] = ["tank", "4x4", "airplane"];
/// A kind's footprint (the radius of its disc), where its rider sits (behind its middle, above its feet), its top
/// speed ahead and in reverse (m/s), how fast it gets there (m/s²) and how fast it turns (radians a second).
pub struct Spec {
    pub radius: f32,
    pub seat: [f32; 2],
    pub speed: f32,
    pub reverse: f32,
    pub thrust: f32,
    pub turn: f32,
}
pub const SPECS: [Spec; KINDS] = [
    Spec { radius: 0.085, seat: [0.02, 0.075], speed: 0.42, reverse: 0.25, thrust: 1.2, turn: 1.5 },
    Spec { radius: 0.075, seat: [0.015, 0.06], speed: 1.25, reverse: 0.45, thrust: 1.8, turn: 2.6 },
    Spec { radius: 0.085, seat: [0.0, 0.05], speed: 1.7, reverse: 0.2, thrust: 1.4, turn: 1.9 },
];
/// How near a vehicle's rim a hotdog must be to get on, and seconds between two uses of the seat by one hotdog.
pub const REACH: f32 = 0.09;
/// The tank's cannon: seconds between shots, its muzzle above the tank's feet and ahead of its middle.
pub const RELOAD: f32 = 1.4;
pub const MUZZLE: [f32; 2] = [0.085, 0.13];
/// The airplane: the speed it leaves the ground at and below which it sinks in the air (m/s), how fast it then
/// sinks, the steepest it climbs or dives (radians), and how high above the counter it may go.
pub const LIFT_OFF: f32 = 0.85;
pub const SINK: f32 = 0.5;
pub const STEEP: f32 = 0.6;
pub const CEILING: f32 = 0.85;
/// What a hotdog under a moving vehicle is hurt by, each second, for each metre a second the vehicle goes; and the
/// slowest a vehicle hurts at.
pub const CRUSH: f32 = 220.;
pub const CRUSH_FROM: f32 = 0.25;
/// The kill feed's kind for somebody run over (after feast.rs's: TITAN is 17).
pub const VEHICLE: u8 = 18;

/// What a driver asks of its vehicle, from its last command.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub throttle: f32,
    pub steer: f32,
    pub fire: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vehicle {
    pub id: u32,
    pub kind: u8,
    /// Its feet (the ground under its middle, or where it flies), its heading (as a hotdog's yaw), and for the
    /// airplane its climb and its bank.
    pub p: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Metres a second along its heading (negative in reverse).
    pub speed: f32,
    /// The hotdog that drives it, or 0.
    pub driver: u32,
    /// Where its driver looks: the tank's turret points there.
    pub aim: [f32; 2],
    #[serde(skip)]
    pub input: Input,
    #[serde(skip)]
    pub cooldown: f32,
}
impl Vehicle {
    pub fn spec(&self) -> &'static Spec {
        &SPECS[(self.kind as usize).min(KINDS - 1)]
    }
    /// The way it heads, flat.
    pub fn ahead(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0., -self.yaw.cos())
    }
    /// Where its rider's feet are.
    pub fn seat(&self) -> Vec3 {
        let [back, up] = self.spec().seat;
        Vec3::from_array(self.p) - self.ahead() * back + Vec3::Y * up
    }
    /// The tank's muzzle, and the way its cannon points.
    pub fn muzzle(&self) -> (Vec3, Vec3) {
        let along = sightline(self.aim[0], self.aim[1].clamp(-0.25, 0.6));
        (Vec3::from_array(self.p) + Vec3::Y * MUZZLE[0] + along * MUZZLE[1], along)
    }
}

impl Feast {
    /// The vehicle a hotdog drives, as its place among `vehicles`.
    pub fn riding(&self, id: u32) -> Option<usize> {
        self.vehicles.iter().position(|v| v.driver == id && id != 0)
    }
    /// The vehicle a hotdog on foot could get on now: the nearest nobody drives within REACH of its rim.
    pub fn boardable(&self, id: u32) -> Option<usize> {
        let p = self.player(id).filter(|p| p.alive && p.carry < 0)?;
        let at = Vec3::from_array(p.p);
        self.vehicles
            .iter()
            .enumerate()
            .filter(|(_, v)| v.driver == 0)
            .map(|(i, v)| (i, Vec3::from_array(v.p).distance(at) - v.spec().radius))
            .filter(|(_, gap)| *gap < REACH + HOTDOG_RADIUS as f32)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// The use key: gets off the vehicle the hotdog rides, or on the one beside it. Returns whether it did either
    /// (if not, the key is free for what it does on foot).
    pub fn board(&mut self, id: u32) -> bool {
        if let Some(i) = self.riding(id) {
            self.alight(i);
            return true;
        }
        let Some(i) = self.boardable(id) else { return false };
        self.vehicles[i].driver = id;
        self.vehicles[i].input = Input::default();
        self.set_prone(id, false);
        self.set_crouch(id, false);
        self.set_aimed(id, false);
        self.seat_riders();
        true
    }
    /// The rider of vehicle `i` steps off: beside it, on whichever side there is room, or where it sat.
    fn alight(&mut self, i: usize) {
        let v = &mut self.vehicles[i];
        let (id, at, ahead, out) = (std::mem::take(&mut v.driver), Vec3::from_array(v.p), v.ahead(), v.spec().radius + HOTDOG_RADIUS as f32 + 0.02);
        v.input = Input::default();
        let side = Vec3::new(ahead.z, 0., -ahead.x);
        let room = [side, -side, -ahead, ahead].into_iter().map(|d| at + d * out).find(|p| {
            let ground = self.level.ground(p.x as f64, p.z as f64);
            self.level.walkable(p.x as f64, ground + 0.001, p.z as f64) && (ground as f32 - at.y).abs() < 0.12
        });
        if let Some(p) = self.player_mut(id) {
            let to = room.unwrap_or(at);
            p.p = [to.x, p.p[1].min(to.y + 0.3), to.z];
        }
    }
    /// A rider's command: the stick drives, the look aims, the trigger fires (the tank's cannon; from the others the
    /// hotdog's own gun); the use key gets off. Nothing else is heard.
    pub fn drive(&mut self, id: u32, c: &Command, _dt: f32) {
        let Some(i) = self.riding(id) else { return };
        if c.has(button::GRAB) {
            self.alight(i);
            return;
        }
        let stick = c.stick();
        let v = &mut self.vehicles[i];
        v.input = Input { throttle: -stick.y, steer: stick.x, fire: c.has(button::FIRE) };
        v.aim = [c.yaw(), c.pitch()];
        let tank = v.kind == TANK;
        if let Some(p) = self.player_mut(id) {
            p.yaw = c.yaw();
        }
        self.look(id, c.pitch());
        if (1..crate::feast::GUNS).contains(&(c.weapon as usize)) {
            self.select(id, c.weapon as usize);
        }
        if c.has(button::FIRE) && !tank {
            let weapon = self.player(id).map_or(0, |p| p.weapon);
            self.fire(id, c.direction(), weapon);
        }
    }
    /// Whether a disc of `radius` whose feet are at `p` may be there: its middle and eight points of its rim.
    fn fits(&self, p: Vec3, radius: f32) -> bool {
        let y = p.y as f64 + crate::map::STEP;
        (0..8).map(|k| k as f32 * std::f32::consts::FRAC_PI_4).map(|a| p + Vec3::new(a.cos(), 0., a.sin()) * radius).chain([p]).all(|q| self.level.walkable(q.x as f64, y, q.z as f64))
    }
    /// Parks a set of vehicles (one of each kind) near the middle of the map, each where it fits and clear of the others.
    pub(crate) fn park(&mut self) {
        self.vehicles.clear();
        let (cx, cz) = ((self.level.x0 + self.level.x1) as f32 / 2., (self.level.z0 + self.level.z1) as f32 / 2.);
        let (wide, deep) = ((self.level.x1 - self.level.x0) as f32, (self.level.z1 - self.level.z0) as f32);
        let mut spots: Vec<Vec3> = vec![];
        let (nx, nz) = ((wide / 0.06) as i32, (deep / 0.06) as i32);
        for j in 0..=nz {
            for i in 0..=nx {
                let (x, z) = (self.level.x0 as f32 + i as f32 * 0.06, self.level.z0 as f32 + j as f32 * 0.06);
                spots.push(Vec3::new(x, self.level.ground(x as f64, z as f64) as f32, z));
            }
        }
        spots.sort_by(|a, b| ((a.x - cx).hypot(a.z - cz) + (a.y - FLOOR as f32).abs() * 4.).total_cmp(&((b.x - cx).hypot(b.z - cz) + (b.y - FLOOR as f32).abs() * 4.)));
        for kind in [TANK, TRUCK, PLANE] {
            let radius = SPECS[kind as usize].radius;
            let free = spots.iter().copied().find(|p| {
                self.fits(*p, radius + 0.015) && (self.level.ground(p.x as f64, p.z as f64) as f32 - p.y).abs() < 1e-3 && self.vehicles.iter().all(|v| Vec3::from_array(v.p).distance(*p) > v.spec().radius + radius + 0.06)
            });
            if let Some(p) = free {
                let yaw = (-(cx - p.x)).atan2(-(cz - p.z)) + std::f32::consts::FRAC_PI_2;
                self.vehicles.push(Vehicle { id: self.vehicles.len() as u32 + 1, kind, p: p.to_array(), yaw, aim: [yaw, 0.], ..Default::default() });
            }
        }
    }
    /// Puts every rider's hotdog on its seat; a rider that died, left or is at a card table has got off.
    fn seat_riders(&mut self) {
        for i in 0..self.vehicles.len() {
            let (id, seat) = (self.vehicles[i].driver, self.vehicles[i].seat());
            if id == 0 {
                continue;
            }
            match self.players.iter_mut().find(|p| p.id == id && p.alive) {
                Some(p) => (p.p, p.v, p.prone, p.crouch) = (seat.to_array(), [0.; 3], false, false),
                None => (self.vehicles[i].driver, self.vehicles[i].input) = (0, Input::default()),
            }
        }
    }
    /// A step of every vehicle: the rules' set parked when the round has none, each moved as its driver asks (or
    /// rolling to a stop), the tank's cannon, whoever is run over, and the riders on their seats.
    pub(crate) fn vehicles_tick(&mut self, dt: f32) {
        if !self.rules.vehicles || self.cards.is_some() || self.kungfu.is_some() {
            self.vehicles.clear();
            return;
        }
        if self.vehicles.is_empty() {
            self.park();
        }
        for i in 0..self.vehicles.len() {
            let mut v = self.vehicles[i].clone();
            let (spec, input) = (v.spec(), if v.driver == 0 { Input::default() } else { v.input });
            let grounded = v.p[1] <= self.level.ground(v.p[0] as f64, v.p[2] as f64) as f32 + 0.004;
            // The throttle: towards the speed asked for; with nobody at it, to a stop (an airplane in the air glides on).
            let want = if input.throttle >= 0. { input.throttle * spec.speed } else { input.throttle * spec.reverse };
            let want = if v.kind == PLANE && !grounded { want.max(0.) } else { want };
            let rate = if v.driver == 0 && !(v.kind == PLANE && !grounded) { spec.thrust * 1.5 } else if v.kind == PLANE && !grounded { spec.thrust * 0.5 } else { spec.thrust };
            v.speed += (want - v.speed).clamp(-rate * dt, rate * dt);
            // The steering: the tank on the spot, the others by how fast they roll.
            let grip = if v.kind == TANK { 1. } else { (v.speed / (spec.speed * 0.4)).clamp(-1., 1.) };
            v.yaw = wrap(v.yaw - input.steer * spec.turn * grip * dt);
            v.roll += ((if v.kind == PLANE && !grounded { input.steer * 0.6 } else { 0. }) - v.roll) * (1. - (-dt * 6.).exp());
            let from = Vec3::from_array(v.p);
            if v.kind == PLANE && (!grounded || v.speed >= LIFT_OFF) {
                // In the air (or leaving the ground): climbing and diving with the pilot's look, sinking when too slow.
                let climb = if v.driver != 0 && v.speed >= LIFT_OFF { v.aim[1].clamp(-STEEP, STEEP) } else { 0. };
                v.pitch += (climb - v.pitch) * (1. - (-dt * 4.).exp());
                let sink = if v.speed < LIFT_OFF { SINK * (1. - v.speed / LIFT_OFF).clamp(0.2, 1.) } else { 0. };
                let mut to = from + (v.ahead() * v.pitch.cos() + Vec3::Y * v.pitch.sin()) * v.speed * dt - Vec3::Y * sink * dt;
                to.y = to.y.min(FLOOR as f32 + CEILING);
                let ground = self.level.ground(to.x as f64, to.z as f64) as f32;
                if !self.fits(Vec3::new(to.x, to.y.max(ground), to.z), spec.radius) {
                    // Into a wall, a block or off the counter: it stops dead and drops where it was.
                    (v.speed, v.pitch) = (0., 0.);
                    to = from - Vec3::Y * SINK * dt;
                    to.y = to.y.max(self.level.ground(from.x as f64, from.z as f64) as f32);
                } else if to.y <= ground {
                    (to.y, v.pitch) = (ground, 0.);
                }
                v.p = to.to_array();
            } else {
                // On the ground: a step where it fits, else along whichever axis is free, else none.
                v.pitch = 0.;
                let step = v.ahead() * v.speed * dt;
                let tries = [step, Vec3::new(step.x, 0., 0.), Vec3::new(0., 0., step.z)];
                let moved = tries.into_iter().filter(|s| s.length_squared() > 0.).map(|s| from + s).find(|to| {
                    let ground = self.level.ground(to.x as f64, to.z as f64) as f32;
                    self.level.can_step([from.x as f64, from.y as f64, from.z as f64], [to.x as f64, ground as f64, to.z as f64]) && self.fits(Vec3::new(to.x, ground, to.z), spec.radius)
                });
                match moved {
                    Some(to) => {
                        let ground = self.level.ground(to.x as f64, to.z as f64) as f32;
                        // (Down a ledge it falls, a little faster than it rolled off.)
                        v.p = [to.x, if from.y > ground + 0.02 { (from.y - 1.5 * dt).max(ground) } else { ground }, to.z];
                    }
                    None => {
                        if step.length_squared() > 0. {
                            v.speed = 0.;
                        }
                        let ground = self.level.ground(from.x as f64, from.z as f64) as f32;
                        v.p[1] = if from.y > ground + 0.02 { (from.y - 1.5 * dt).max(ground) } else { ground };
                    }
                }
            }
            // The tank's cannon.
            v.cooldown = (v.cooldown - dt).max(0.);
            let shot = (v.kind == TANK && v.driver != 0 && input.fire && v.cooldown <= 0.).then(|| v.muzzle());
            if shot.is_some() {
                v.cooldown = RELOAD;
            }
            // Whoever it runs into.
            let (at, speed, driver, reach) = (Vec3::from_array(v.p), v.speed.abs(), v.driver, spec.radius + HOTDOG_RADIUS as f32);
            let heading = v.ahead() * v.speed.signum();
            self.vehicles[i] = v;
            if let Some((muzzle, along)) = shot {
                self.launch(driver, muzzle, along, 4);
            }
            if speed >= CRUSH_FROM {
                let under: Vec<u32> = self.players.iter().filter(|p| p.alive && p.id != driver && self.riding(p.id).is_none()).filter(|p| (Vec3::new(p.p[0], at.y, p.p[2]) - at).length() < reach && (p.p[1] - at.y).abs() < 0.16).map(|p| p.id).collect();
                for id in under {
                    self.harm(id, CRUSH * speed * dt, driver != 0, crate::feast::Damage::by(VEHICLE, driver, at, heading));
                    self.nudge(id, heading, 12. * speed * dt * 60.);
                }
            }
        }
        self.seat_riders();
    }
}

/// The vehicles as they are told beside the frames (`{type:'vehicles',list}`): each a row of numbers, lengths to the
/// millimetre and angles to the thousandth of a radian (id, kind, x, y, z, yaw, pitch, roll, speed, driver, where the
/// driver looks: yaw, pitch).
pub fn told(list: &[Vehicle]) -> String {
    let r = |v: f32| (v * 1000.).round() / 1000.;
    let rows: Vec<serde_json::Value> = list.iter().map(|v| serde_json::json!([v.id, v.kind, r(v.p[0]), r(v.p[1]), r(v.p[2]), r(v.yaw), r(v.pitch), r(v.roll), r(v.speed), v.driver, r(v.aim[0]), r(v.aim[1])])).collect();
    serde_json::json!({"type": "vehicles", "list": rows}).to_string()
}
/// What `told` said, read back; None for anything else.
pub fn heard(message: &serde_json::Value) -> Option<Vec<Vehicle>> {
    message["list"]
        .as_array()?
        .iter()
        .map(|row| {
            let n: Vec<f64> = row.as_array()?.iter().map(|v| v.as_f64()).collect::<Option<_>>()?;
            (n.len() >= 12 && (n[1] as usize) < KINDS).then(|| {
                let f = |i: usize| n[i] as f32;
                Vehicle { id: n[0] as u32, kind: n[1] as u8, p: [f(2), f(3), f(4)], yaw: f(5), pitch: f(6), roll: f(7), speed: f(8), driver: n[9] as u32, aim: [f(10), f(11)], ..Default::default() }
            })
        })
        .collect()
}

fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;
    use glam::Vec2;

    fn round() -> Feast {
        let mut f = Feast::new(false);
        f.set_rules(Rules::parse("sandbox mode=ffa vehicles bots=0 god"));
        for p in &mut f.players {
            p.bot = false;
        }
        f.tick(1. / 60.);
        f
    }
    fn command(seq: u32, stick: Vec2, yaw: f32, pitch: f32, buttons: u16) -> Command {
        Command::new(seq, stick, yaw, pitch, buttons, 1, None)
    }
    /// Hotdog 1 put beside vehicle `i` and on it.
    fn aboard(f: &mut Feast, kind: u8) -> usize {
        let i = f.vehicles.iter().position(|v| v.kind == kind).unwrap();
        // (On the side away from the other vehicles, so that this is the nearest.)
        let (here, others) = (Vec3::from_array(f.vehicles[i].p), f.vehicles.iter().filter(|v| v.kind != kind).map(|v| Vec3::from_array(v.p)).sum::<Vec3>() / 2.);
        let at = here + (here - others).normalize_or(Vec3::X) * (f.vehicles[i].spec().radius + 0.06);
        f.player_mut(1).unwrap().p = at.to_array();
        assert!(f.board(1) && f.vehicles[i].driver == 1, "{} is in reach", NAMES[kind as usize]);
        i
    }
    fn run(f: &mut Feast, seconds: f32, mut each: impl FnMut(&mut Feast, u32)) {
        for step in 0..(seconds * 60.) as u32 {
            each(f, step + 1);
            f.tick(1. / 60.);
        }
    }

    #[test]
    fn what_is_told_of_the_vehicles_reads_back_to_the_millimetre_and_nonsense_reads_as_nothing() {
        let mut f = round();
        aboard(&mut f, PLANE);
        run(&mut f, 2., |f, seq| f.drive(1, &command(seq, Vec2::new(0.4, -1.), 1.1, 0.3, 0), 1. / 60.));
        let back = heard(&serde_json::from_str(&told(&f.vehicles)).unwrap()).unwrap();
        assert_eq!(back.len(), 3);
        for (a, b) in f.vehicles.iter().zip(&back) {
            assert!((a.id, a.kind, a.driver) == (b.id, b.kind, b.driver) && Vec3::from_array(a.p).distance(Vec3::from_array(b.p)) < 0.001 && (a.yaw - b.yaw).abs() < 0.001 && (a.speed - b.speed).abs() < 0.001 && (a.aim[0] - b.aim[0]).abs() < 0.001);
        }
        assert_eq!(heard(&serde_json::json!({"type": "vehicles", "list": []})), Some(vec![]));
        for bad in [serde_json::json!({"type": "vehicles"}), serde_json::json!({"list": [[1, 2]]}), serde_json::json!({"list": [[1, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]}), serde_json::json!({"list": ["tank"]})] {
            assert_eq!(heard(&bad), None, "{bad}");
        }
    }

    #[test]
    fn the_rules_park_one_of_each_on_the_counter_clear_of_each_other_and_only_when_asked() {
        let f = round();
        assert_eq!(f.vehicles.iter().map(|v| v.kind).collect::<Vec<_>>(), vec![TANK, TRUCK, PLANE]);
        for v in &f.vehicles {
            assert!(f.fits(Vec3::from_array(v.p), v.spec().radius) && v.driver == 0, "{:?}", v);
            assert!(f.vehicles.iter().all(|o| o.id == v.id || Vec3::from_array(o.p).distance(Vec3::from_array(v.p)) > o.spec().radius + v.spec().radius));
        }
        let mut plain = Feast::new(false);
        plain.set_rules(Rules::parse("mode=ffa"));
        plain.tick(1. / 60.);
        assert!(plain.vehicles.is_empty());
        assert!(Rules::parse("mode=ffa vehicles").vehicles && Rules::parse("sandbox vehicles").vehicles && !Rules::parse("vehicles").vehicles);
        assert_eq!(Rules::parse(&Rules::parse("mode=ffa vehicles").text()), Rules::parse("mode=ffa vehicles"));
    }

    #[test]
    fn a_hotdog_gets_on_what_is_in_reach_rides_on_its_seat_and_gets_off_beside_it() {
        let mut f = round();
        f.player_mut(1).unwrap().p = [f.level.x0 as f32 + 0.1, FLOOR as f32, f.level.z0 as f32 + 0.1];
        assert!(f.boardable(1).is_none() && !f.board(1), "nothing in reach: the key is free");
        let i = aboard(&mut f, TRUCK);
        assert_eq!((f.riding(1), f.vehicles[i].driver), (Some(i), 1));
        assert_eq!(f.boardable(2), None.or(f.boardable(2).filter(|other| *other != i)), "nobody else gets on it");
        run(&mut f, 0.5, |f, seq| f.drive(1, &command(seq, Vec2::ZERO, 0., 0., 0), 1. / 60.));
        let (seat, p) = (f.vehicles[i].seat(), Vec3::from_array(f.player(1).unwrap().p));
        assert!(seat.distance(p) < 0.01, "on the seat: {p} {seat}");
        f.drive(1, &command(99, Vec2::ZERO, 0., 0., button::GRAB), 1. / 60.);
        assert_eq!((f.riding(1), f.vehicles[i].driver), (None, 0));
        let p = Vec3::from_array(f.player(1).unwrap().p);
        let gap = Vec3::new(p.x, f.vehicles[i].p[1], p.z).distance(Vec3::from_array(f.vehicles[i].p));
        assert!(gap > f.vehicles[i].spec().radius && gap < 0.3, "{gap}");
        // A rider that dies has got off.
        aboard(&mut f, TRUCK);
        f.player_mut(1).unwrap().alive = false;
        f.tick(1. / 60.);
        assert_eq!(f.vehicles[i].driver, 0);
    }

    #[test]
    fn the_tank_turns_on_the_spot_crawls_and_fires_its_cannon_where_its_driver_looks() {
        let mut f = round();
        let i = aboard(&mut f, TANK);
        let (from, yaw) = (Vec3::from_array(f.vehicles[i].p), f.vehicles[i].yaw);
        run(&mut f, 0.5, |f, seq| f.drive(1, &command(seq, Vec2::new(1., 0.), 0., 0., 0), 1. / 60.));
        assert!(Vec3::from_array(f.vehicles[i].p).distance(from) < 1e-4 && wrap(f.vehicles[i].yaw - yaw) < -0.5, "turned right where it stood: {:?} from {from} {yaw}", f.vehicles[i]);
        let before = f.projectiles.len();
        run(&mut f, 1., |f, seq| f.drive(1, &command(100 + seq, Vec2::new(0., -1.), 0.3, 0.2, button::FIRE), 1. / 60.));
        let v = &f.vehicles[i];
        assert!(v.speed > 0. && v.speed <= SPECS[0].speed + 1e-4 && (v.aim[0] - 0.3).abs() < 1e-3);
        assert!(f.projectiles.len() > before || f.shots.len() + f.splats.len() > 0, "a glob left the cannon");
        assert!(f.projectiles.iter().all(|q| q.weapon != 4 || q.owner == 1));
        assert!(v.cooldown > 0., "and the next waits");
    }

    #[test]
    fn the_4x4_is_fast_steers_only_while_it_rolls_stops_at_what_is_in_its_way_and_runs_hotdogs_over() {
        let mut f = round();
        f.rules.god = false;
        let i = aboard(&mut f, TRUCK);
        let yaw = f.vehicles[i].yaw;
        run(&mut f, 0.3, |f, seq| f.drive(1, &command(seq, Vec2::new(1., 0.), 0., 0., 0), 1. / 60.));
        assert_eq!(f.vehicles[i].yaw, yaw, "standing, the wheel turns nothing");
        // Somebody in its way.
        let ahead = Vec3::from_array(f.vehicles[i].p) + f.vehicles[i].ahead() * 0.2;
        (f.player_mut(2).unwrap().p, f.player_mut(2).unwrap().hp) = (ahead.to_array(), 100.);
        let mut fastest = 0f32;
        run(&mut f, 4., |f, seq| {
            f.drive(1, &command(100 + seq, Vec2::new(0., -1.), 0., 0., 0), 1. / 60.);
            fastest = fastest.max(f.vehicles[i].speed);
        });
        assert!(fastest > SPECS[0].speed * 2. && fastest <= SPECS[1].speed + 1e-4, "{fastest}");
        let hit = f.player(2).unwrap();
        assert!(hit.hp < 100. || !hit.alive || hit.deaths > 0, "run over: {}", hit.hp);
        // Four seconds flat out end against something: it is still on the counter, where it fits.
        let v = &f.vehicles[i];
        assert!(f.fits(Vec3::from_array(v.p), v.spec().radius), "{:?}", v);
    }

    #[test]
    fn the_airplane_rolls_takes_off_climbs_with_its_pilots_look_and_comes_down_when_let_go() {
        let mut f = round();
        let i = aboard(&mut f, PLANE);
        let ground = f.vehicles[i].p[1];
        // Round and round at full throttle, looking up: it leaves the ground once it is fast enough.
        let mut highest = 0f32;
        run(&mut f, 6., |f, seq| {
            f.drive(1, &command(seq, Vec2::new(0.9, -1.), 0., 0.5, 0), 1. / 60.);
            highest = highest.max(f.vehicles[i].p[1] - ground);
        });
        assert!(highest > 0.05, "it flew: {highest}");
        assert!(highest <= CEILING + 1e-3 && f.vehicles.iter().all(|v| v.p[1] >= FLOOR as f32 - 0.2));
        let seat = f.vehicles[i].seat();
        assert!(Vec3::from_array(f.player(1).unwrap().p).distance(seat) < 0.02, "its pilot with it");
        // Let go of (the pilot gets off in the air): it glides down to the counter and stops.
        f.drive(1, &command(999, Vec2::ZERO, 0., 0., button::GRAB), 1. / 60.);
        run(&mut f, 8., |_, _| {});
        let v = &f.vehicles[i];
        assert!((v.p[1] - f.level.ground(v.p[0] as f64, v.p[2] as f64) as f32).abs() < 0.005 && v.speed.abs() < 0.01, "{:?}", v);
    }
}
