//! People: walkers on the sidewalks, residents at home and cops. Standing, each is a kinematic capsule moved by a
//! character controller, drawn with a procedural gait; knocked down, each becomes a jointed ragdoll and later gets
//! back up. Speeds are human: a comfortable walk is about 1.4 m/s (Bohannon 1997), a jog 3–4, a run 5–6.

use std::f32::consts::{PI, TAU};

use bt_engine::physics::{ColliderHandle, Quat, RigidBodyHandle, Vec3};
use bt_engine::ragdoll::{PartShape, Ragdoll};
use bt_engine::render::{DrawItem, Pattern, PointLight, Shape};
use bt_engine::rng::Rng;
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::prelude::*;

use crate::town::rgb;
use crate::world::{G_PEOPLE, G_PLAYER, G_PROP, G_RAGDOLL, G_WORLD, Owner, World, groups};

pub const HALF_H: f32 = 0.55;
pub const RADIUS: f32 = 0.28;
/// Feet to capsule centre.
pub const CENTER_Y: f32 = HALF_H + RADIUS + 0.04;
/// People get the full controller within this distance of the player; farther ones just follow their route.
const NEAR: f32 = 48.0;
/// At most this many people lie in ragdolls at once; the oldest get up early.
const MAX_DOWN: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Walker,
    Resident,
    Cop,
}

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub skin: [f32; 4],
    pub shirt: [f32; 4],
    pub pants: [f32; 4],
    pub hair: [f32; 4],
    pub shoes: [f32; 4],
    pub hat: Option<[f32; 4]>,
    pub bald: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Walk,
    /// Standing still for a while (a phone, a chat).
    Idle(f32),
    /// Running from something until the timer runs out.
    Flee,
    /// Cops: after the player.
    Chase,
    /// Cops: going to where a flyer will land.
    Ambush,
    /// Leaving the house for the street.
    Leave,
    /// Stopped to stare (at a folded player).
    Stare,
    /// Cops the heat no longer needs: they walk off to a patrol point (their `home`) and sign off there, or once
    /// well out of sight. Called back first if the heat comes back up.
    OffDuty,
}

pub struct Down {
    pub ragdoll: Ragdoll,
    pub t: f32,
    pub up_at: f32,
}

pub struct Person {
    pub role: Role,
    pub look: Look,
    pub pos: Vec3,
    pub yaw: f32,
    pub vel: Vec3,
    /// Preferred walking speed.
    pub pace: f32,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub down: Option<Down>,
    pub mode: Mode,
    pub mode_t: f32,
    pub threat: Vec3,
    pub ring: usize,
    pub wp: usize,
    pub dir: i32,
    pub side: f32,
    pub path: Vec<(f32, f32)>,
    pub path_i: usize,
    pub repath: f32,
    /// The path is one leg of a longer trip (the search ran out of budget): plan the next leg at its end.
    pub leg: bool,
    /// Seconds spent walking into something (a car the grid doesn't know about yet, a crowd, a ragdoll).
    pub blocked_t: f32,
    /// A sidestep round whatever blocked them: direction and seconds left.
    pub detour: Option<(Vec3, f32)>,
    pub phase: f32,
    pub say: Option<(String, f32)>,
    pub knocks: u32,
    pub vy: f32,
    pub home: Option<Vec3>,
    pub gone: bool,
    pub grounded: bool,
}

#[derive(Clone, Debug)]
pub enum PEv {
    /// Someone went down. `by_player`: the player's body did it; `prop`: something thrown or knocked.
    Knocked {
        who: usize,
        role: Role,
        pos: Vec3,
        by_player: bool,
        prop: Option<usize>,
        speed: f32,
    },
    Busted {
        by: usize,
    },
    DroneDown {
        pos: Vec3,
    },
    Spotted {
        by: usize,
    },
}

pub struct Drone {
    pub pos: Vec3,
    pub vel: Vec3,
    pub active: bool,
    pub crashed: Option<RigidBodyHandle>,
    pub t: f32,
}

pub struct People {
    pub list: Vec<Person>,
    pub kcc: KinematicCharacterController,
    pub events: Vec<PEv>,
    pub drone: Drone,
    pub rng: Rng,
    pub cops_wanted: usize,
    /// The player's feet, velocity and whether cops can see them at all.
    pub target: Vec3,
    pub target_vel: Vec3,
    pub target_hidden: bool,
    pub target_airborne: bool,
    pub bust_immune: f32,
    /// Nav-grid searches run since the review bot last read it (a cost counter).
    pub plans: u32,
    /// Where the camera points (unit vector; zero when unknown), so cops can sign off out of the picture.
    pub cam_look: Vec3,
    pub cop_speed: f32,
    tick: u32,
}

const SKINS: [u32; 8] = [0x8d5524, 0xc68642, 0xe0ac69, 0xf1c27d, 0xffdbac, 0x5c3a21, 0xa56b46, 0xd9a066];
const SHIRTS: [u32; 12] = [0xd64545, 0x3f7cc4, 0x5aa35a, 0xe2b33c, 0x8e5bb5, 0xe07b39, 0x2f2f33, 0xf0f0ea, 0x4ab0b0, 0xc75a8a, 0x7b8a3a, 0x9aa5b1];
const PANTS: [u32; 6] = [0x2d3a5a, 0x3b3b3f, 0x6b5a45, 0x1f2329, 0x4a5a6e, 0x8a7a5a];
const HAIR: [u32; 6] = [0x1b1410, 0x3b2a1a, 0x6b4a2b, 0xb08a50, 0x8a8a8a, 0x2a1a12];

pub const LINES_HIT: [&str; 8] = ["OW!", "Hey!", "My spine!", "What is WRONG with you", "I'm calling someone!", "Not again", "My good jeans!", "Unbelievable."];
pub const LINES_SCARED: [&str; 6] = ["Run!", "He's at it again!", "Not today!", "AAAH", "Somebody do something", "I didn't see anything!"];
pub const LINES_COP: [&str; 5] = ["Stop right there!", "On the ground!", "Dispatch, I've got eyes on him", "Don't make me run", "You're coming with me"];
pub const LINES_OFF: [&str; 4] = ["Dispatch, I lost him", "He's gone. Whatever.", "Not paid enough for this", "I'm going back to the car"];
pub const LINES_WORRY: [&str; 4] = ["Buddy? You good?", "Should I call someone?", "Sir? Sir!", "Oh no. Oh no no no"];

fn look(rng: &mut Rng, role: Role) -> Look {
    if role == Role::Cop {
        return Look {
            skin: rgb(*rng.pick(&SKINS)),
            shirt: rgb(0x22325a),
            pants: rgb(0x1a1f2e),
            hair: rgb(*rng.pick(&HAIR)),
            shoes: rgb(0x111111),
            hat: Some(rgb(0x1a2440)),
            bald: false,
        };
    }
    Look {
        skin: rgb(*rng.pick(&SKINS)),
        shirt: rgb(*rng.pick(&SHIRTS)),
        pants: rgb(*rng.pick(&PANTS)),
        hair: rgb(*rng.pick(&HAIR)),
        shoes: rgb(*rng.pick(&[0x222222, 0xf0f0f0, 0x6b4a2b, 0x8a2b2b])),
        hat: if rng.chance(0.15) { Some(rgb(*rng.pick(&[0xd64545, 0x3f7cc4, 0x222222, 0xe2b33c]))) } else { None },
        bald: rng.chance(0.08),
    }
}

impl People {
    pub fn new(world: &mut World, seed: u64, walkers: usize) -> Self {
        let kcc = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.02),
            autostep: Some(CharacterAutostep {
                max_height: CharacterLength::Absolute(0.32),
                min_width: CharacterLength::Absolute(0.15),
                include_dynamic_bodies: false,
            }),
            snap_to_ground: Some(CharacterLength::Absolute(0.3)),
            max_slope_climb_angle: 50f32.to_radians(),
            ..Default::default()
        };
        let mut p = People {
            list: Vec::new(),
            kcc,
            events: Vec::new(),
            drone: Drone { pos: Vec3::ZERO, vel: Vec3::ZERO, active: false, crashed: None, t: 0.0 },
            rng: Rng::new(seed ^ 0xbeef),
            cops_wanted: 0,
            target: Vec3::ZERO,
            target_vel: Vec3::ZERO,
            target_hidden: false,
            target_airborne: false,
            bust_immune: 0.0,
            plans: 0,
            cam_look: Vec3::ZERO,
            cop_speed: 5.0,
            tick: 0,
        };
        let rings = world.town.rings.len();
        // shared out by how busy each ring is: each walker goes to the ring furthest below its share so far
        let weight: Vec<f32> = (0..rings).map(|r| world.town.ring_weight.get(r).copied().unwrap_or(1.0)).collect();
        let total: f32 = weight.iter().sum();
        let mut given = vec![0usize; rings];
        for k in 0..walkers {
            if rings == 0 {
                break;
            }
            let short = |r: usize| weight[r] / total * (k + 1) as f32 - given[r] as f32;
            let ring = (0..rings).max_by(|&a, &b| short(a).total_cmp(&short(b))).unwrap_or(0);
            given[ring] += 1;
            let n = world.town.rings[ring].len();
            let wp = p.rng.below(n);
            let a = world.town.rings[ring][wp];
            let b = world.town.rings[ring][(wp + 1) % n];
            let t = p.rng.f32();
            let pos = a + (b - a) * t;
            p.spawn(world, Role::Walker, pos, ring, (wp + 1) % n);
        }
        let homes = world.town.residents.clone();
        for h in homes {
            let i = p.spawn(world, Role::Resident, h, 0, 0);
            p.list[i].home = Some(h);
            p.list[i].mode = Mode::Idle(1.0e6);
        }
        p
    }

    fn spawn(&mut self, world: &mut World, role: Role, pos: Vec3, ring: usize, wp: usize) -> usize {
        let body = RigidBodyBuilder::kinematic_position_based().translation(pos + Vec3::Y * CENTER_Y);
        let col = ColliderBuilder::capsule_y(HALF_H, RADIUS)
            .collision_groups(groups(G_PEOPLE, G_WORLD | G_PROP | G_RAGDOLL | G_PLAYER))
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(60.0)
            .mass(75.0);
        let (b, c) = world.physics.world.insert(body, col);
        let i = self.list.len();
        world.own(c, Owner::Person(i));
        let look = look(&mut self.rng, role);
        let pace = if role == Role::Cop { 1.5 } else { self.rng.range(1.15, 1.55) };
        self.list.push(Person {
            role,
            look,
            pos,
            yaw: self.rng.range(0.0, TAU),
            vel: Vec3::ZERO,
            pace,
            body: b,
            collider: c,
            down: None,
            mode: Mode::Walk,
            mode_t: 0.0,
            threat: Vec3::ZERO,
            ring,
            wp,
            dir: if self.rng.chance(0.5) { 1 } else { -1 },
            side: self.rng.range(0.35, 0.8),
            path: Vec::new(),
            path_i: 0,
            repath: 0.0,
            leg: false,
            blocked_t: 0.0,
            detour: None,
            phase: self.rng.range(0.0, TAU),
            say: None,
            knocks: 0,
            vy: 0.0,
            home: None,
            gone: false,
            grounded: true,
        });
        i
    }

    pub fn say(&mut self, i: usize, line: &str, secs: f32) {
        if let Some(p) = self.list.get_mut(i) {
            p.say = Some((line.to_string(), secs));
        }
    }

    /// Moves person `i` to stand at `at` (feet), still and with no path: for tests and set pieces.
    pub fn put(&mut self, world: &mut World, i: usize, at: Vec3) {
        let p = &mut self.list[i];
        p.pos = at;
        p.vel = Vec3::ZERO;
        p.vy = 0.0;
        p.path.clear();
        p.path_i = 0;
        world.physics.world.bodies[p.body].set_translation(at + Vec3::Y * CENTER_Y, true);
    }

    pub fn count(&self, role: Role) -> usize {
        self.list.iter().filter(|p| p.role == role && !p.gone).count()
    }

    /// Knocks someone over: they go limp and fly with `vel`.
    pub fn knock(&mut self, world: &mut World, i: usize, vel: Vec3, by_player: bool, prop: Option<usize>) {
        let p = &mut self.list[i];
        if p.down.is_some() || p.gone {
            return;
        }
        let v = (p.vel + vel).clamp_length_max(16.0);
        let mut r = Ragdoll::spawn_facing(&mut world.physics, p.pos, p.yaw, v);
        r.set_strength(&mut world.physics, 0.06);
        r.set_groups(&mut world.physics, groups(G_RAGDOLL, G_WORLD | G_PROP | G_RAGDOLL | G_PLAYER | G_PEOPLE));
        // tumble
        for part in &r.parts {
            let b = &mut world.physics.world.bodies[part.body];
            let w = Vec3::new(v.z, 0.0, -v.x) * 0.35;
            b.set_angvel(w, true);
        }
        for part in &r.parts {
            let cs: Vec<ColliderHandle> = world.physics.world.bodies[part.body].colliders().to_vec();
            for c in cs {
                world.own(c, Owner::Person(i));
            }
        }
        if let Some(c) = world.physics.world.colliders.get_mut(p.collider) {
            c.set_enabled(false);
        }
        p.knocks += 1;
        let up_at = 3.6 + self.rng.range(0.0, 2.5) + (p.knocks as f32 - 1.0).min(3.0) * 0.8;
        p.down = Some(Down { ragdoll: r, t: 0.0, up_at });
        p.say = Some((self.rng.pick(&LINES_HIT).to_string(), 2.0));
        let role = p.role;
        let pos = p.pos;
        self.events.push(PEv::Knocked { who: i, role, pos, by_player, prop, speed: v.length() });
        // too many bodies on the ground: the oldest gets up
        let down: Vec<(usize, f32)> = self.list.iter().enumerate().filter_map(|(k, q)| q.down.as_ref().map(|d| (k, d.t))).collect();
        if down.len() > MAX_DOWN
            && let Some(&(oldest, _)) = down.iter().max_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.get_up(world, oldest);
        }
    }

    fn get_up(&mut self, world: &mut World, i: usize) {
        let p = &mut self.list[i];
        let Some(d) = p.down.take() else { return };
        let c = d.ragdoll.center(&world.physics);
        for part in &d.ragdoll.parts {
            for &col in world.physics.world.bodies[part.body].colliders() {
                world.owners.remove(&col);
            }
        }
        d.ragdoll.despawn(&mut world.physics);
        let x = c.x;
        let z = c.z;
        let y = world.ground_y(x, z, c.y + 0.5);
        p.pos = Vec3::new(x, y, z);
        p.vel = Vec3::ZERO;
        p.vy = 0.0;
        world.physics.world.bodies[p.body].set_translation(p.pos + Vec3::Y * CENTER_Y, true);
        if let Some(col) = world.physics.world.colliders.get_mut(p.collider) {
            col.set_enabled(true);
        }
        if p.role != Role::Cop {
            p.mode = Mode::Flee;
            p.mode_t = 5.0;
            p.threat = self.target;
            p.path.clear();
        }
    }

    /// Scares everyone (not cops) within `radius` of `at` into running away.
    pub fn scare(&mut self, at: Vec3, radius: f32, secs: f32) {
        for p in &mut self.list {
            if p.role == Role::Cop || p.down.is_some() || p.gone {
                continue;
            }
            if p.pos.distance(at) < radius {
                if p.mode != Mode::Flee && self.rng.chance(0.5) {
                    p.say = Some((self.rng.pick(&LINES_SCARED).to_string(), 1.8));
                }
                p.mode = Mode::Flee;
                p.mode_t = p.mode_t.max(secs);
                p.threat = at;
                p.path.clear();
            }
        }
    }

    /// Residents of a house come out (it's on fire, it's falling, someone's inside).
    pub fn evacuate(&mut self, near: Vec3, radius: f32) {
        for p in &mut self.list {
            if p.role == Role::Resident && p.down.is_none() && matches!(p.mode, Mode::Idle(_)) && p.pos.distance(near) < radius {
                p.mode = Mode::Leave;
                p.path.clear();
                p.repath = 0.0;
            }
        }
    }

    /// Cops on the map follow the heat: more stars, more cops. They arrive from the road, out of sight.
    fn manage_cops(&mut self, world: &mut World, cam: Vec3) {
        let on_duty = |p: &Person| p.role == Role::Cop && !p.gone && p.mode != Mode::OffDuty;
        let cops = self.list.iter().filter(|p| on_duty(p)).count();
        // a cop walking off comes back before a new one is sent
        let recall = if cops < self.cops_wanted {
            self.list.iter().position(|p| p.role == Role::Cop && !p.gone && p.mode == Mode::OffDuty && p.down.is_none())
        } else {
            None
        };
        if let Some(i) = recall {
            let p = &mut self.list[i];
            p.mode = Mode::Chase;
            p.home = None;
            p.path.clear();
            p.repath = 0.0;
        } else if cops < self.cops_wanted {
            // the spawn farthest from the camera but within 70 m of the player
            let target = self.target;
            let best = world
                .town
                .cop_spawns
                .iter()
                .filter(|s| s.distance(target) < 70.0 && s.distance(target) > 22.0)
                .max_by(|a, b| a.distance(cam).total_cmp(&b.distance(cam)))
                .copied();
            if let Some(s) = best {
                let i = self.spawn(world, Role::Cop, s, 0, 0);
                self.list[i].mode = Mode::Chase;
                let line = self.rng.pick(&LINES_COP).to_string();
                self.list[i].say = Some((line, 2.0));
            }
        } else if cops > self.cops_wanted {
            // extra cops give up and walk off: to the nearest patrol point that takes them away from the player and
            // past 45 m (out of the way, and soon out of sight), or failing that the one farthest from him
            let target = self.target;
            let line = self.rng.pick(&LINES_OFF).to_string();
            if let Some(p) = self.list.iter_mut().find(|p| on_duty(p) && p.down.is_none()) {
                let (pos, spawns) = (p.pos, &world.town.cop_spawns);
                let off = 45.0f32.max(pos.distance(target));
                let dest = spawns
                    .iter()
                    .filter(|s| s.distance(target) > off)
                    .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
                    .or_else(|| spawns.iter().max_by(|a, b| a.distance(target).total_cmp(&b.distance(target))))
                    .copied();
                p.mode = Mode::OffDuty;
                p.home = Some(dest.unwrap_or(p.pos));
                p.path.clear();
                p.repath = 0.0;
                p.say = Some((line, 2.0));
            }
        }
        // they sign off where the camera can't see it happen: past the draw distance, or (at the patrol point, or
        // well away from the player) out of its line of sight or out of the picture. Out of the picture is over 65°
        // off where the camera points: the corners of a 70° view are 55° off at 16:9 and 62° at 21:9.
        let look = self.cam_look;
        let target = self.target;
        for i in 0..self.list.len() {
            let p = &self.list[i];
            if p.role != Role::Cop || p.gone || p.mode != Mode::OffDuty || p.down.is_some() {
                continue;
            }
            let d = p.pos.distance(cam);
            let there = p.home.is_none_or(|h| Vec3::new(h.x - p.pos.x, 0.0, h.z - p.pos.z).length() < 2.0);
            let off_screen = look != Vec3::ZERO && (p.pos + Vec3::Y * 1.2 - cam).normalize_or_zero().dot(look) < 0.42;
            let unseen = || off_screen || (!world.clear_line(cam, p.pos + Vec3::Y * 1.0) && !world.clear_line(cam, p.pos + Vec3::Y * 1.8));
            if d > crate::world::DRAW_DISTANCE || ((there || d > 35.0) && unseen()) {
                let p = &mut self.list[i];
                p.gone = true;
                if let Some(c) = world.physics.world.colliders.get_mut(p.collider) {
                    c.set_enabled(false);
                }
            } else if there {
                // made it, but in plain view: keep walking, to the nearest patrol point at least 10 m farther from the
                // player (so it never doubles back)
                let here = p.pos.distance(target);
                let pos = p.pos;
                let next = world
                    .town
                    .cop_spawns
                    .iter()
                    .filter(|s| s.distance(target) > here + 10.0)
                    .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
                    .copied();
                if let Some(n) = next {
                    let p = &mut self.list[i];
                    p.home = Some(n);
                    p.path.clear();
                    p.repath = 0.0;
                }
            }
        }
    }

    /// Starts a game tick: clears last tick's events. Called before anything (the player's tackles included) can
    /// add this tick's.
    pub fn begin_tick(&mut self) {
        self.events.clear();
    }

    /// One fixed tick of everyone. `dt` is world time (slow motion makes people slow too).
    pub fn update(&mut self, world: &mut World, dt: f32, cam: Vec3) {
        self.tick = self.tick.wrapping_add(1);
        self.bust_immune -= dt;
        // hits from the world
        let hits = world.body_hits.clone();
        for h in hits {
            if let Owner::Person(i) = h.who {
                if i >= self.list.len() || self.list[i].down.is_some() {
                    continue;
                }
                let dv = h.impulse / 75.0;
                if dv > 1.6 || h.vel.length() > 7.0 {
                    let dir = h.vel.normalize_or_zero();
                    let v = dir * (dv * 1.6).clamp(3.0, 14.0) + Vec3::Y * 1.5;
                    let by_player = h.prop.is_some() || h.by_body.is_some_and(|b| world.wall_immune.contains(&b));
                    self.knock(world, i, v, by_player, h.prop);
                }
            }
        }
        for &(at, radius, power) in &world.blasts.clone() {
            for i in 0..self.list.len() {
                if self.list[i].down.is_some() || self.list[i].gone {
                    continue;
                }
                if let Some(v) = world.blast_push(at, radius, power, self.list[i].pos + Vec3::Y * 1.2) {
                    self.knock(world, i, v, true, None);
                }
            }
            self.scare(at, 30.0, 7.0);
            self.evacuate(at, 18.0);
        }
        self.manage_cops(world, cam);

        let kcc = self.kcc;
        for i in 0..self.list.len() {
            if self.list[i].gone {
                continue;
            }
            // speech fades
            if let Some((_, t)) = &mut self.list[i].say {
                *t -= dt;
                if *t <= 0.0 {
                    self.list[i].say = None;
                }
            }
            // lying down
            let mut rise = false;
            if let Some(d) = &mut self.list[i].down {
                d.t += dt;
                let settled = d.ragdoll.max_speed(&world.physics) < 1.2;
                let c = d.ragdoll.center(&world.physics);
                rise = (d.t > d.up_at && settled) || d.t > d.up_at + 6.0 || c.y < -5.0;
                self.list[i].pos = Vec3::new(c.x, (c.y - 0.95).max(0.0), c.z);
            }
            if self.list[i].down.is_some() {
                if rise {
                    self.get_up(world, i);
                }
                continue;
            }
            let dist = self.list[i].pos.distance(self.target);
            let near = dist < NEAR || self.list[i].role == Role::Cop;
            // far people think and move less often
            let step_dt = if near {
                dt
            } else if self.tick % 4 == (i as u32 % 4) {
                dt * 4.0
            } else {
                continue;
            };
            let mut desired = self.steer(world, i, step_dt);
            // walked into something for over half a second: step aside, half forward and the freer way round, for
            // most of a second, then plan again from there
            let p = &mut self.list[i];
            if let Some((dir, t)) = &mut p.detour {
                *t -= step_dt;
                desired = *dir * desired.length().max(1.4);
                if *t <= 0.0 {
                    p.detour = None;
                    p.repath = 0.0;
                }
            } else if p.blocked_t > 0.6 && desired.length() > 0.3 {
                let fwd = Vec3::new(desired.x, 0.0, desired.z).normalize_or_zero();
                let left = Vec3::new(fwd.z, 0.0, -fwd.x);
                let knee = p.pos + Vec3::Y * 0.5;
                let room = |d: Vec3| world.ray(knee, d, 2.0, Some(p.body)).map_or(2.0, |h| h.0);
                let side = if room(left) >= room(-left) { left } else { -left };
                p.detour = Some(((side * 0.85 + fwd * 0.5).normalize_or_zero(), 0.8));
                p.blocked_t = 0.0;
            }
            self.move_person(world, &kcc, i, desired, step_dt, near);
        }
        self.update_drone(world, dt);
    }

    /// Picks a velocity for a standing person from their mode.
    fn steer(&mut self, world: &mut World, i: usize, dt: f32) -> Vec3 {
        let target = self.target;
        let p = &mut self.list[i];
        let mut want = Vec3::ZERO;
        match p.mode {
            Mode::Idle(t) => {
                let t = t - dt;
                p.mode = if t <= 0.0 { Mode::Walk } else { Mode::Idle(t) };
            }
            Mode::Stare => {
                p.mode_t -= dt;
                let to = target - p.pos;
                p.yaw = to.x.atan2(to.z);
                if p.mode_t <= 0.0 {
                    p.mode = Mode::Walk;
                }
            }
            Mode::Walk => {
                if p.role == Role::Resident {
                    // pottering about at home
                    if let Some(h) = p.home {
                        let to = h - p.pos;
                        if to.length() > 1.5 {
                            want = to.normalize_or_zero() * 0.8;
                        } else {
                            p.mode = Mode::Idle(self.rng.range(2.0, 6.0));
                        }
                    }
                } else if let Some(ring) = world.town.rings.get(p.ring) {
                    let n = ring.len();
                    if n > 1 {
                        let a = ring[p.wp % n];
                        let prev = ring[(p.wp + n - p.dir.rem_euclid(n as i32) as usize) % n];
                        // keep to one side of the sidewalk
                        let along = (a - prev).normalize_or_zero();
                        let right = Vec3::new(-along.z, 0.0, along.x);
                        let goal = a + right * (p.side - 0.55);
                        let to = goal - p.pos;
                        let flat = Vec3::new(to.x, 0.0, to.z);
                        if flat.length() < 0.6 {
                            p.wp = ((p.wp as i32 + p.dir).rem_euclid(n as i32)) as usize;
                            if self.rng.chance(0.06) {
                                p.mode = Mode::Idle(self.rng.range(2.0, 5.0));
                            }
                        }
                        want = flat.normalize_or_zero() * p.pace;
                    }
                }
            }
            Mode::Flee => {
                p.mode_t -= dt;
                let away = p.pos - p.threat;
                let flat = Vec3::new(away.x, 0.0, away.z).normalize_or_zero();
                want = flat * 4.6;
                if p.mode_t <= 0.0 {
                    p.mode = Mode::Walk;
                    if p.role == Role::Walker {
                        // rejoin the nearest corner of their sidewalk
                        if let Some(ring) = world.town.rings.get(p.ring) {
                            let pos = p.pos;
                            if let Some((k, _)) = ring.iter().enumerate().min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos))) {
                                p.wp = k;
                            }
                        }
                    } else if p.role == Role::Resident {
                        p.mode = Mode::Walk;
                    }
                }
            }
            Mode::Leave => {
                // out through the door to the nearest sidewalk corner, then walk like anyone else
                p.repath -= dt;
                if p.repath <= 0.0 || (p.leg && p.path_i >= p.path.len() && p.repath < 3.5) {
                    let pos = p.pos;
                    let mut best: Option<(usize, usize, f32)> = None;
                    for (ri, ring) in world.town.rings.iter().enumerate() {
                        for (k, w) in ring.iter().enumerate() {
                            let d = w.distance(pos);
                            if best.is_none_or(|b| d < b.2) {
                                best = Some((ri, k, d));
                            }
                        }
                    }
                    if let Some((ri, k, _)) = best {
                        let goal = world.town.rings[ri][k];
                        p.ring = ri;
                        p.wp = k;
                        self.plans += 1;
                        let route = world.nav.find_path_toward((pos.x, pos.z), (goal.x, goal.z), 6000);
                        p.leg = matches!(route, Some((_, false)));
                        p.path = route.map(|r| r.0).unwrap_or_default();
                        p.path_i = 0;
                    }
                    p.repath = 4.0;
                }
                want = follow(p, 1.9);
                if p.path_i >= p.path.len() && !p.path.is_empty() && !p.leg {
                    p.role = Role::Walker;
                    p.home = None;
                    p.mode = Mode::Walk;
                    p.path.clear();
                }
            }
            Mode::OffDuty => {
                // a walk back, not a run
                let goal = p.home.unwrap_or(p.pos);
                p.repath -= dt;
                // a long walk comes in legs: the search's budget covers a few blocks, the next leg is planned at
                // the end of this one (never sooner than half a second, so a dead end can't plan every tick)
                if p.repath <= 0.0 || (p.leg && p.path_i >= p.path.len() && p.repath < 3.5) {
                    let pos = p.pos;
                    self.plans += 1;
                    let route = world.nav.find_path_toward((pos.x, pos.z), (goal.x, goal.z), 9000);
                    p.leg = matches!(route, Some((_, false)));
                    p.path = route.map(|r| r.0).unwrap_or_default();
                    p.path_i = 0;
                    p.repath = 4.0;
                }
                want = follow(p, 1.7);
                if p.path.is_empty() {
                    let to = goal - p.pos;
                    want = Vec3::new(to.x, 0.0, to.z).normalize_or_zero() * 1.7;
                }
            }
            Mode::Chase | Mode::Ambush => {
                let goal = if p.mode == Mode::Ambush { self.target + self.target_vel * 1.2 } else { self.target };
                let to = goal - p.pos;
                let flat = Vec3::new(to.x, 0.0, to.z);
                let d = flat.length();
                let speed = self.cop_speed;
                if self.target_hidden {
                    // lost him: wander toward the last place
                    want = Vec3::ZERO;
                } else if d < 12.0 && world.clear_line(p.pos + Vec3::Y * 1.5, goal + Vec3::Y * 1.0) {
                    want = flat.normalize_or_zero() * speed;
                    p.path.clear();
                    // plan the moment he's out of sight again
                    p.repath = 0.0;
                } else {
                    p.repath -= dt;
                    if p.repath <= 0.0 || (p.leg && p.path_i >= p.path.len() && p.repath < 0.3) {
                        let pos = p.pos;
                        self.plans += 1;
                        let route = world.nav.find_path_toward((pos.x, pos.z), (goal.x, goal.z), 9000);
                        // no route at all (he's on a roof, say): run straight at him for a while before trying again
                        p.repath = if route.is_some() { 0.6 + self.rng.range(0.0, 0.4) } else { 1.2 + self.rng.range(0.0, 0.4) };
                        p.leg = matches!(route, Some((_, false)));
                        p.path = route.map(|r| r.0).unwrap_or_default();
                        p.path_i = 0;
                    }
                    want = follow(p, speed);
                    if p.path.is_empty() {
                        want = flat.normalize_or_zero() * speed;
                    }
                }
                // the bust
                if p.mode == Mode::Chase && d < 1.15 && (self.target.y - p.pos.y).abs() < 1.4 && self.bust_immune <= 0.0 && !self.target_hidden {
                    self.events.push(PEv::Busted { by: i });
                    self.bust_immune = 4.0;
                }
            }
        }
        want
    }

    fn move_person(&mut self, world: &mut World, kcc: &KinematicCharacterController, i: usize, want: Vec3, dt: f32, near: bool) {
        let p = &mut self.list[i];
        // accelerate toward the wanted velocity like a person (about 4 m/s²; cops sprint off at 6)
        let accel = if p.role == Role::Cop || p.mode == Mode::Flee { 7.0 } else { 4.0 };
        let dv = want - Vec3::new(p.vel.x, 0.0, p.vel.z);
        let step = dv.clamp_length_max(accel * dt);
        p.vel.x += step.x;
        p.vel.z += step.z;
        let flat_speed = Vec3::new(p.vel.x, 0.0, p.vel.z).length();
        if flat_speed > 0.05 {
            let target_yaw = p.vel.x.atan2(p.vel.z);
            let mut d = target_yaw - p.yaw;
            while d > PI {
                d -= TAU;
            }
            while d < -PI {
                d += TAU;
            }
            p.yaw += d.clamp(-8.0 * dt, 8.0 * dt);
        }
        let stride = 1.2 + 0.28 * flat_speed;
        p.phase = (p.phase + TAU * flat_speed / stride * dt) % TAU;
        p.vy = if p.grounded { -1.0 } else { (p.vy - 9.81 * dt).max(-30.0) };
        let mut delta = Vec3::new(p.vel.x, p.vy, p.vel.z) * dt;
        if near {
            let shape = Capsule::new_y(HALF_H, RADIUS);
            let pose = Pose::from_parts(p.pos + Vec3::Y * CENTER_Y, Quat::IDENTITY);
            let filter = QueryFilter::default().groups(groups(G_PEOPLE, G_WORLD | G_PROP)).exclude_rigid_body(p.body);
            let qp = world.physics.world.query_pipeline_with_filter(filter);
            let mv = kcc.move_shape(dt, &qp, &shape, &pose, delta, |_| {});
            delta = mv.translation;
            p.grounded = mv.grounded;
            // blocked: slow down so the gait matches
            if dt > 0.0 {
                let real = Vec3::new(delta.x, 0.0, delta.z) / dt;
                if want.length() > 0.3 && real.length() < want.length() * 0.35 {
                    p.blocked_t += dt;
                } else {
                    p.blocked_t = (p.blocked_t - dt).max(0.0);
                }
                if real.length() < flat_speed * 0.5 {
                    p.vel *= 0.8;
                    // stuck walkers turn around
                    if p.mode == Mode::Walk && p.role == Role::Walker && self.rng.chance(0.02) {
                        p.dir = -p.dir;
                    }
                }
            }
        } else {
            // far away: walk the route at street level
            delta.y = 0.0;
            p.grounded = true;
            let y = if p.pos.y > 0.5 { p.pos.y } else { crate::town::CURB };
            p.pos.y = y;
        }
        p.pos += delta;
        if p.pos.y < -2.0 {
            p.pos.y = 0.2;
        }
        world.physics.world.bodies[p.body].set_next_kinematic_translation(p.pos + Vec3::Y * CENTER_Y);
    }

    fn update_drone(&mut self, world: &mut World, dt: f32) {
        let d = &mut self.drone;
        if let Some(b) = d.crashed {
            d.t += dt;
            d.pos = world.physics.pose(b).0;
            if d.t > 12.0 {
                world.physics.remove_body(b);
                d.crashed = None;
                d.active = false;
            }
            return;
        }
        if !d.active {
            return;
        }
        d.t += dt;
        let goal = self.target + Vec3::new(-2.0 * (d.t * 0.7).sin(), 4.5, -2.0 * (d.t * 0.7).cos());
        let to = goal - d.pos;
        let want = to.clamp_length_max(14.0);
        d.vel += (want - d.vel) * (2.5 * dt).min(1.0);
        d.pos += d.vel * dt;
        // anything thrown hard enough knocks it out of the sky
        for (pi, prop) in world.props.iter().enumerate() {
            if prop.gone {
                continue;
            }
            let (pp, _) = world.physics.pose(prop.body);
            if pp.distance_squared(d.pos) < 1.0 {
                let v = world.physics.velocity(prop.body);
                if v.length() > 5.0 {
                    let _ = pi;
                    let (b, _) = world.physics.add_box(d.pos, Vec3::new(0.35, 0.08, 0.35), 900.0);
                    world.physics.set_velocity(b, d.vel + v * 0.4);
                    d.crashed = Some(b);
                    d.t = 0.0;
                    self.events.push(PEv::DroneDown { pos: d.pos });
                    break;
                }
            }
        }
    }

    /// Hits the drone directly (a flying tackle). Returns whether it came down.
    pub fn hit_drone(&mut self, world: &mut World, from: Vec3, vel: Vec3) -> bool {
        let d = &mut self.drone;
        if !d.active || d.crashed.is_some() || d.pos.distance(from) > 1.4 {
            return false;
        }
        let (b, _) = world.physics.add_box(d.pos, Vec3::new(0.35, 0.08, 0.35), 900.0);
        world.physics.set_velocity(b, vel * 0.8 + Vec3::Y * 2.0);
        d.crashed = Some(b);
        d.t = 0.0;
        self.events.push(PEv::DroneDown { pos: d.pos });
        true
    }

    /// Sends the drone up from `from` (a cop on the ground); it flies to the target at up to 14 m/s.
    pub fn launch_drone(&mut self, from: Vec3) {
        if !self.drone.active && self.drone.crashed.is_none() {
            self.drone = Drone { pos: from, vel: Vec3::Y * 4.0, active: true, crashed: None, t: 0.0 };
        }
    }

    pub fn recall_drone(&mut self) {
        if self.drone.crashed.is_none() {
            self.drone.active = false;
        }
    }

    /// Cops go where a flyer is about to come down.
    pub fn ambush(&mut self, on: bool) {
        for p in &mut self.list {
            if p.role == Role::Cop && p.down.is_none() && !p.gone && p.mode != Mode::OffDuty {
                let m = if on { Mode::Ambush } else { Mode::Chase };
                if p.mode != m {
                    p.mode = m;
                    p.path.clear();
                }
            }
        }
    }

    pub fn draw(&self, world: &World, items: &mut Vec<DrawItem>, lights: &mut Vec<PointLight>, cam: Vec3, time: f32) {
        for p in &self.list {
            if p.gone {
                continue;
            }
            if p.pos.distance_squared(cam) > crate::world::DRAW_DISTANCE * crate::world::DRAW_DISTANCE {
                continue;
            }
            if let Some(d) = &p.down {
                draw_ragdoll(&d.ragdoll, &p.look, world, items);
            } else {
                let speed = Vec3::new(p.vel.x, 0.0, p.vel.z).length();
                draw_person(items, &p.look, p.pos, p.yaw, p.phase, speed, p.role == Role::Cop, 1.0);
            }
        }
        let d = &self.drone;
        if d.active || d.crashed.is_some() {
            let (pos, rot) = match d.crashed {
                Some(b) => world.physics.pose(b),
                None => (d.pos, Quat::from_rotation_y(d.t * 0.3) * Quat::from_rotation_x(d.vel.z * 0.03) * Quat::from_rotation_z(-d.vel.x * 0.03)),
            };
            items.push(DrawItem::new(Shape::Box, pos, rot, Vec3::new(0.34, 0.12, 0.34), rgb(0x2b2e33)).pattern(Pattern::Metal));
            for k in 0..4 {
                let a = k as f32 * PI * 0.5 + PI * 0.25;
                let arm = rot * Vec3::new(a.cos() * 0.36, 0.04, a.sin() * 0.36);
                items.push(DrawItem::new(Shape::Cylinder, pos + arm, rot, Vec3::new(0.3, 0.015, 0.3), [0.1, 0.1, 0.1, 0.55]));
            }
            if d.crashed.is_none() {
                let blink = if (time * 4.0).fract() < 0.5 { [1.0, 0.1, 0.1, 1.0] } else { [0.1, 0.3, 1.0, 1.0] };
                items.push(DrawItem::new(Shape::Ball, pos - rot * Vec3::new(0.0, 0.08, 0.0), rot, Vec3::splat(0.08), blink).glow(1.0).emit(3.0));
                lights.push(PointLight { position: pos - Vec3::Y * 0.5, radius: 9.0, color: [blink[0] * 2.0, blink[1] * 2.0, blink[2] * 2.0] });
            }
        }
    }
}

/// Walks a nav path; returns the velocity toward the next waypoint.
fn follow(p: &mut Person, speed: f32) -> Vec3 {
    while p.path_i < p.path.len() {
        let (x, z) = p.path[p.path_i];
        let to = Vec3::new(x - p.pos.x, 0.0, z - p.pos.z);
        if to.length() < 0.45 {
            p.path_i += 1;
            continue;
        }
        return to.normalize_or_zero() * speed;
    }
    Vec3::ZERO
}

fn limb(items: &mut Vec<DrawItem>, root: Vec3, rot: Quat, joint: Vec3, swing: f32, len: f32, radius: f32, color: [f32; 4]) -> Vec3 {
    // a capsule hanging from `joint` (body-local), swung `swing` radians forward about the body's X axis
    let q = rot * Quat::from_rotation_x(-swing);
    let top = root + rot * joint;
    let center = top + q * Vec3::new(0.0, -len * 0.5, 0.0);
    items.push(DrawItem::new(Shape::Capsule { half_height: (len * 0.5 - radius).max(0.01), radius }, center, q, Vec3::ONE, color));
    top + q * Vec3::new(0.0, -len, 0.0)
}

/// A standing person with a walking or running gait. `phase` runs 0..2π per stride; `speed` in m/s.
#[allow(clippy::too_many_arguments)]
pub fn draw_person(items: &mut Vec<DrawItem>, look: &Look, feet: Vec3, yaw: f32, phase: f32, speed: f32, cop: bool, scale: f32) {
    let run = (speed / 5.0).clamp(0.0, 1.0);
    let amp = (speed / 1.4).clamp(0.0, 1.0) * (0.42 + 0.38 * run);
    let bob = phase.sin().abs() * 0.035 * (speed / 1.4).min(1.0);
    let lean = 0.16 * run;
    let rot = Quat::from_rotation_y(yaw);
    let s = scale;
    let root = feet + Vec3::Y * bob * s;
    let body = rot * Quat::from_rotation_x(lean);
    let pelvis = root + Vec3::Y * 0.98 * s;
    items.push(DrawItem::new(Shape::Box, pelvis, rot, Vec3::new(0.32, 0.18, 0.2) * s, look.pants));
    let chest = pelvis + body * Vec3::new(0.0, 0.33 * s, 0.0);
    items.push(DrawItem::new(Shape::Box, chest, body, Vec3::new(0.36, 0.44, 0.22) * s, look.shirt));
    let head = pelvis + body * Vec3::new(0.0, 0.68 * s, 0.0);
    items.push(DrawItem::new(Shape::Ball, head, body, Vec3::new(0.21, 0.24, 0.22) * s, look.skin));
    // eyes, so you can tell which way someone faces
    for side in [-1.0f32, 1.0] {
        items.push(DrawItem::new(Shape::Ball, head + body * Vec3::new(0.045 * side, 0.02, 0.1) * s, body, Vec3::splat(0.035 * s), [0.02, 0.02, 0.02, 1.0]));
    }
    if !look.bald {
        items.push(DrawItem::new(Shape::Ball, head + body * Vec3::new(0.0, 0.06, -0.02) * s, body, Vec3::new(0.23, 0.15, 0.23) * s, look.hair));
    }
    if let Some(h) = look.hat {
        if cop {
            items.push(DrawItem::new(Shape::Cylinder, head + body * Vec3::new(0.0, 0.11, 0.0) * s, body, Vec3::new(0.25, 0.08, 0.25) * s, h));
            items.push(DrawItem::new(Shape::Box, head + body * Vec3::new(0.0, 0.08, 0.12) * s, body, Vec3::new(0.2, 0.02, 0.1) * s, [0.02, 0.02, 0.03, 1.0]));
        } else {
            items.push(DrawItem::new(Shape::Ball, head + body * Vec3::new(0.0, 0.09, 0.0) * s, body, Vec3::new(0.24, 0.12, 0.24) * s, h));
            items.push(DrawItem::new(Shape::Box, head + body * Vec3::new(0.0, 0.07, 0.13) * s, body, Vec3::new(0.18, 0.02, 0.1) * s, h));
        }
    }
    if cop {
        items.push(
            DrawItem::new(Shape::Box, chest + body * Vec3::new(0.09, 0.08, 0.115) * s, body, Vec3::new(0.06, 0.07, 0.01) * s, rgb(0xe6c35c))
                .glow(0.05)
                .rough(0.3)
                .metal(1.0),
        );
        items.push(DrawItem::new(Shape::Box, pelvis + rot * Vec3::new(0.0, 0.06, 0.0) * s, rot, Vec3::new(0.34, 0.06, 0.22) * s, rgb(0x111111)));
    }
    // legs: thighs swing about the hip; shins bend at the knee on the forward swing
    for (side, ph) in [(-1.0f32, phase), (1.0, phase + PI)] {
        let a = ph.sin() * amp;
        let knee_bend = (ph + 0.6).cos().max(0.0) * amp * 1.3 + 0.05;
        let hip = Vec3::new(0.1 * side, 0.9, 0.0) * s;
        let knee = limb(items, root, rot, hip, a, 0.43 * s, 0.075 * s, look.pants);
        let shin_top_local = rot.inverse() * (knee - root);
        let ankle = limb(items, root, rot, shin_top_local, a - knee_bend, 0.43 * s, 0.058 * s, look.pants);
        let foot = ankle + rot * Vec3::new(0.0, -0.01, 0.05) * s;
        items.push(DrawItem::new(Shape::Box, foot, rot, Vec3::new(0.11, 0.07, 0.25) * s, look.shoes));
    }
    // arms swing against the legs
    for (side, ph) in [(-1.0f32, phase + PI), (1.0, phase)] {
        let a = ph.sin() * amp * 0.8;
        let shoulder_local = Vec3::new(0.24 * side, 1.47, 0.0) * s + Vec3::new(0.0, 0.0, lean * 0.3);
        let elbow = limb(items, root, rot, shoulder_local, a, 0.29 * s, 0.055 * s, look.shirt);
        let elbow_local = rot.inverse() * (elbow - root);
        let hand = limb(items, root, rot, elbow_local, a + 0.25 + run * 0.9, 0.27 * s, 0.045 * s, look.skin);
        items.push(DrawItem::new(Shape::Ball, hand, rot, Vec3::splat(0.09 * s), look.skin));
    }
}

/// A person lying (or flying) in a ragdoll.
pub fn draw_ragdoll(r: &Ragdoll, look: &Look, world: &World, items: &mut Vec<DrawItem>) {
    for part in &r.parts {
        let (pos, rot) = world.physics.pose(part.body);
        let color = match part.name {
            "head" | "forearm L" | "forearm R" => look.skin,
            "chest" | "upper arm L" | "upper arm R" => look.shirt,
            _ => look.pants,
        };
        let (shape, scale) = match part.shape {
            PartShape::Box(h) => (Shape::Box, h * 2.0),
            PartShape::Ball(rad) => (Shape::Ball, Vec3::new(rad * 1.9, rad * 2.2, rad * 2.0)),
            PartShape::Capsule { half_height, radius } => (Shape::Capsule { half_height, radius }, Vec3::ONE),
        };
        items.push(DrawItem::new(shape, pos, rot, scale, color));
        if part.name == "head" {
            if !look.bald {
                items.push(DrawItem::new(Shape::Ball, pos + rot * Vec3::new(0.0, 0.06, -0.02), rot, Vec3::new(0.23, 0.15, 0.23), look.hair));
            }
            if let Some(h) = look.hat {
                items.push(DrawItem::new(Shape::Cylinder, pos + rot * Vec3::new(0.0, 0.11, 0.0), rot, Vec3::new(0.25, 0.08, 0.25), h));
            }
        }
        if part.name == "shin L" || part.name == "shin R" {
            items.push(DrawItem::new(Shape::Box, pos + rot * Vec3::new(0.0, -0.21, 0.05), rot, Vec3::new(0.11, 0.07, 0.25), look.shoes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkers_walk_and_knockdowns_recover() {
        let mut w = World::new(11);
        let mut people = People::new(&mut w, 11, 30);
        let start: Vec<Vec3> = people.list.iter().map(|p| p.pos).collect();
        people.target = w.town.spawn;
        let spawn = w.town.spawn;
        let t0 = std::time::Instant::now();
        for _ in 0..300 {
            w.begin_tick();
            people.begin_tick();
            w.step(1.0, &[]);
            people.update(&mut w, 1.0 / 60.0, spawn);
        }
        let ms = t0.elapsed().as_secs_f32() * 1000.0 / 300.0;
        let walkers: Vec<usize> = (0..people.list.len()).filter(|&i| people.list[i].role == Role::Walker).collect();
        let moved: Vec<f32> = walkers.iter().map(|&i| people.list[i].pos.distance(start[i])).collect();
        let mean = moved.iter().sum::<f32>() / moved.len() as f32;
        println!(
            "{} walkers, {} residents: mean distance in 5 s {mean:.1} m ({:.2} m/s); tick {ms:.2} ms",
            walkers.len(),
            people.count(Role::Resident),
            mean / 5.0
        );
        assert!(mean / 5.0 > 0.6 && mean / 5.0 < 1.8, "walkers move at {} m/s", mean / 5.0);
        // knock one down, see them fly and get back up
        let i = walkers[0];
        let before = people.list[i].pos;
        people.knock(&mut w, i, Vec3::new(6.0, 3.0, 0.0), true, None);
        let mut up_after = None;
        for k in 0..900 {
            w.begin_tick();
            people.begin_tick();
            w.step(1.0, &[]);
            people.update(&mut w, 1.0 / 60.0, spawn);
            if people.list[i].down.is_none() {
                up_after = Some(k as f32 / 60.0);
                break;
            }
        }
        let flew = people.list[i].pos.distance(before);
        println!("knockdown: carried {flew:.1} m, back up after {:?} s", up_after);
        assert!(up_after.is_some_and(|t| t > 3.0 && t < 13.0));
        assert!(flew > 1.0);
    }
}
