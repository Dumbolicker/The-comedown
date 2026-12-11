//! The player: a character controller with human numbers (jog 4.6 m/s, sprint 7.4 m/s, a 1 m jump), double jump
//! and hold-to-fly (climb about 7 m/s, glide down about 3.8 m/s, ceiling 64 m), the tackle (about 4.5 m), grab and
//! throw (a strong human throw puts about 450 J into a thing, so a 3 kg cone flies at 17 m/s and a 25 kg crate at
//! 6), the flop into a ragdoll, the holler, and the cameras.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bt_engine::physics::{ColliderHandle, Quat, RigidBodyHandle, Vec3};
use bt_engine::ragdoll::Ragdoll;
use bt_engine::render::{DrawItem, Shape};
use rapier3d::control::{CharacterAutostep, CharacterCollision, CharacterLength, KinematicCharacterController};
use rapier3d::prelude::*;

use crate::input::Controls;
use crate::people::{self, Look, People, Role};
use crate::props::PropKind;
use crate::save::Outfit;
use crate::town::rgb;
use crate::world::{G_PEOPLE, G_PLAYER, G_PROP, G_RAGDOLL, G_WORLD, Owner, World, groups};

pub const HALF_H: f32 = 0.55;
pub const RADIUS: f32 = 0.32;
pub const CENTER_Y: f32 = HALF_H + RADIUS + 0.04;
pub const EYE: f32 = 1.62;
pub const JOG: f32 = 4.6;
pub const SPRINT: f32 = 7.4;
pub const JUMP_H: f32 = 1.0;
pub const DOUBLE_H: f32 = 0.8;
pub const CLIMB: f32 = 7.2;
pub const GLIDE: f32 = 3.8;
pub const CEILING: f32 = 64.0;
pub const THROW_J: f32 = 450.0;
pub const LIFT_KG: f32 = 40.0;
pub const DRAG_KG: f32 = 150.0;

/// What the active effects do to the body this tick.
#[derive(Clone, Copy, Debug)]
pub struct Mods {
    pub speed: f32,
    pub gravity: f32,
    pub jugg: bool,
    pub jelly: bool,
    pub glitch: bool,
    pub magnet: bool,
    pub object: bool,
    pub focus: bool,
    pub folded: bool,
    /// 0..1: shaky controls (the shakes, juggernaut's sway).
    pub wobble: f32,
    pub hit: f32,
    /// The aim-assist setting: tackles and throws bend a little toward the person they're nearly aimed at.
    pub assist: bool,
}

impl Default for Mods {
    fn default() -> Self {
        Self {
            speed: 1.0,
            gravity: 1.0,
            jugg: false,
            jelly: false,
            glitch: false,
            magnet: false,
            object: false,
            focus: false,
            folded: false,
            wobble: 0.0,
            hit: 1.0,
            assist: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum PlEv {
    Jump,
    DoubleJump,
    Fly,
    Land { speed: f32 },
    Splat { speed: f32 },
    Step { run: bool },
    Tackle,
    TackleHit { pos: Vec3, mass: f32 },
    Grab { prop: usize },
    TooHeavy,
    Throw { prop: usize, speed: f32 },
    Drop,
    Flop,
    GetUp,
    Holler,
    Bump { who: usize },
    Glitch,
    WallHit { pos: Vec3 },
}

pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub look_yaw: f32,
    pub look_pitch: f32,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub grounded: bool,
    pub coyote: f32,
    pub jumps: u8,
    pub flying: bool,
    pub jump_hold: f32,
    pub air_t: f32,
    pub fall_from: f32,
    pub tackle_t: f32,
    pub tackle_cd: f32,
    pub tackle_dir: Vec3,
    /// A tackle pressed up to 0.2 s before the cooldown ends still happens (input buffering).
    pub tackle_buffer: f32,
    pub held: Option<usize>,
    pub dragging: bool,
    pub flop: Option<Ragdoll>,
    pub flop_t: f32,
    pub holler_cd: f32,
    pub holler_t: f32,
    pub phase: f32,
    pub step_side: bool,
    pub first_person: bool,
    pub zoom: f32,
    pub glitch_t: f32,
    pub frozen_t: f32,
    /// Seconds spent pushing to move while caught inside something (a roof came down on him, rubble settled into
    /// him): the controller can't climb out of an overlap, so after a second he's eased out to the nearest spot he
    /// fits.
    pub pinned_t: f32,
    pub fold_t: f32,
    pub object_kind: PropKind,
    pub look: Look,
    pub item: String,
    pub events: Vec<PlEv>,
    pub kcc: KinematicCharacterController,
    // run measurements
    pub distance: f32,
    pub hang: f32,
    pub best_hang: f32,
    pub fly_time: f32,
    pub max_height: f32,
    pub tackle_hits: Vec<usize>,
    pub time: f32,
}

pub const OUTFIT_SHIRTS: [u32; 8] = [0x3a6b8f, 0x8a2b2b, 0x2f2f33, 0x5a7a3a, 0xc7a23a, 0x7a3a8a, 0xe07b39, 0xd8d8d0];
pub const OUTFIT_PANTS: [u32; 5] = [0x2d3a5a, 0x3b3b3f, 0x6b5a45, 0x1f2329, 0x7a7a72];
pub const OUTFIT_SKINS: [u32; 6] = [0x8d5524, 0xc68642, 0xe0ac69, 0xf1c27d, 0xffdbac, 0x5c3a21];

/// Outfit items: id, name, the feat that unlocks it ("" is free).
pub const ITEMS: [(&str, &str, &str); 7] = [
    ("", "Nothing", ""),
    ("cap", "Backwards cap", ""),
    ("shades", "Gas station shades", "Frequent Flyer"),
    ("cone", "Traffic cone hat", "Lawn Darts"),
    ("vest", "Hi-vis vest", "People Person"),
    ("chain", "Gold chain", "High Roller"),
    ("halo", "Burnt-out halo", "Full Medicine Cabinet"),
];

pub fn outfit_look(o: &Outfit) -> Look {
    Look {
        skin: rgb(OUTFIT_SKINS[o.skin % OUTFIT_SKINS.len()]),
        shirt: rgb(OUTFIT_SHIRTS[o.shirt % OUTFIT_SHIRTS.len()]),
        pants: rgb(OUTFIT_PANTS[o.pants % OUTFIT_PANTS.len()]),
        hair: rgb(0x2a1d14),
        shoes: rgb(0xe8e8e8),
        hat: None,
        bald: false,
    }
}

fn wrap(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a < -PI {
        a += TAU;
    }
    a
}

impl Player {
    pub fn new(world: &mut World, at: Vec3, yaw: f32, outfit: &Outfit) -> Self {
        let body = RigidBodyBuilder::kinematic_position_based().translation(at + Vec3::Y * CENTER_Y);
        let col = ColliderBuilder::capsule_y(HALF_H, RADIUS)
            .collision_groups(groups(G_PLAYER, G_WORLD | G_PROP | G_RAGDOLL | G_PEOPLE))
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(80.0)
            .mass(75.0);
        let (b, c) = world.physics.world.insert(body, col);
        world.own(c, Owner::Player);
        world.wall_immune.insert(b);
        let kcc = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.02),
            autostep: Some(CharacterAutostep {
                max_height: CharacterLength::Absolute(0.36),
                min_width: CharacterLength::Absolute(0.12),
                include_dynamic_bodies: false,
            }),
            snap_to_ground: Some(CharacterLength::Absolute(0.25)),
            max_slope_climb_angle: 52f32.to_radians(),
            min_slope_slide_angle: 40f32.to_radians(),
            ..Default::default()
        };
        Player {
            pos: at,
            vel: Vec3::ZERO,
            yaw,
            look_yaw: yaw,
            look_pitch: -0.18,
            body: b,
            collider: c,
            grounded: true,
            coyote: 0.0,
            jumps: 0,
            flying: false,
            jump_hold: 0.0,
            air_t: 0.0,
            fall_from: at.y,
            tackle_t: 0.0,
            tackle_cd: 0.0,
            tackle_buffer: 0.0,
            tackle_dir: Vec3::Z,
            held: None,
            dragging: false,
            flop: None,
            flop_t: 0.0,
            holler_cd: 0.0,
            holler_t: 0.0,
            phase: 0.0,
            step_side: false,
            first_person: false,
            zoom: 4.4,
            glitch_t: 0.0,
            frozen_t: 0.0,
            pinned_t: 0.0,
            fold_t: 0.0,
            object_kind: PropKind::Armchair,
            look: outfit_look(outfit),
            item: outfit.item.clone(),
            events: Vec::new(),
            kcc,
            distance: 0.0,
            hang: 0.0,
            best_hang: 0.0,
            fly_time: 0.0,
            max_height: 0.0,
            tackle_hits: Vec::new(),
            time: 0.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.look_yaw.sin(), 0.0, self.look_yaw.cos())
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(-self.look_yaw.cos(), 0.0, self.look_yaw.sin())
    }

    /// The direction the camera looks, pitch included.
    pub fn aim(&self) -> Vec3 {
        let cp = self.look_pitch.cos();
        Vec3::new(self.look_yaw.sin() * cp, self.look_pitch.sin(), self.look_yaw.cos() * cp)
    }

    pub fn body_forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }

    /// Where the body is: the feet, or the ragdoll's pelvis when flopped.
    pub fn center(&self, world: &World) -> Vec3 {
        match &self.flop {
            Some(r) => r.center(&world.physics),
            None => self.pos + Vec3::Y * 1.0,
        }
    }

    pub fn airborne(&self) -> bool {
        !self.grounded && self.flop.is_none()
    }

    /// One fixed tick. `dt` is the player's own time (fast forward speeds the player, not the clock).
    pub fn update(&mut self, world: &mut World, people: &mut People, c: &Controls, dt: f32, m: &Mods) {
        self.events.clear();
        self.time += dt;
        self.tackle_cd -= dt;
        self.tackle_buffer -= dt;
        self.holler_cd -= dt;
        self.holler_t -= dt;
        // look
        self.look_yaw = wrap(self.look_yaw - c.look.0);
        self.look_pitch = (self.look_pitch + c.look.1).clamp(-1.35, 1.2);
        if c.camera {
            self.first_person = !self.first_person;
        }
        if c.zoom != 0.0 {
            self.zoom = (self.zoom + c.zoom * 0.6).clamp(2.2, 9.0);
        }
        // flopped: the ragdoll does the moving
        if self.flop.is_some() {
            self.flop_t += dt;
            let center = self.flop.as_ref().unwrap().center(&world.physics);
            let moving = c.mv.0.abs() + c.mv.1.abs() > 0.3 || c.jump_pressed;
            if (c.flop && self.flop_t > 0.4) || (moving && self.flop_t > 1.1) || self.flop_t > 7.0 || center.y < -5.0 {
                self.get_up(world);
            } else {
                self.pos = Vec3::new(center.x, (center.y - 0.95).max(0.0), center.z);
                // nudge the flop along with the stick
                let push = (self.right() * c.mv.0 + self.forward() * c.mv.1) * 6.0 * dt;
                if let Some(r) = &self.flop
                    && let Some(p) = r.part("chest")
                {
                    let b = &mut world.physics.world.bodies[p.body];
                    let v = b.linvel() + push;
                    b.set_linvel(v, true);
                }
            }
            return;
        }
        if c.flop && !m.object && !m.folded {
            self.start_flop(world, self.vel, false);
            return;
        }
        // laced: folded in half, can't move
        if m.folded {
            self.fold_t += dt;
            self.vel = Vec3::new(0.0, self.vel.y, 0.0);
        } else {
            self.fold_t = 0.0;
        }
        let frozen = m.object || m.folded || self.frozen_t > 0.0;
        self.frozen_t -= dt;

        // glitch: freeze, then snap ahead
        if m.glitch && !frozen {
            self.glitch_t += dt;
            if self.glitch_t > 1.3 {
                self.glitch_t = 0.0;
                self.frozen_t = 0.3;
            }
        }
        let snapping = m.glitch && self.frozen_t <= 0.0 && self.frozen_t > -dt * 1.5;

        // input to a wanted velocity
        let wob = if m.wobble > 0.0 { (self.time * 2.3).sin() * 0.45 * m.wobble } else { 0.0 };
        let dir_in = {
            let raw = self.right() * c.mv.0 + self.forward() * c.mv.1;
            let len = raw.length().min(1.0);
            if len > 0.01 { Quat::from_rotation_y(wob) * raw.normalize() * len } else { Vec3::ZERO }
        };
        let drag_slow = if self.dragging { 0.55 } else { 1.0 };
        let top = if c.sprint { SPRINT } else { JOG } * m.speed * drag_slow * if self.flying { 1.4 } else { 1.0 };
        let want = dir_in * top;
        let flat = Vec3::new(self.vel.x, 0.0, self.vel.z);
        let new_flat;
        if frozen {
            new_flat = Vec3::ZERO;
        } else if self.tackle_t > 0.0 {
            self.tackle_t -= dt;
            new_flat = self.tackle_dir * 10.0 * m.speed.min(1.5);
        } else {
            let accel = if self.grounded {
                if want.length() > 0.1 { 14.0 } else { 18.0 }
            } else if self.flying {
                8.0
            } else {
                3.5
            } * m.speed.max(1.0);
            let dv = want - flat;
            new_flat = flat + dv.clamp_length_max(accel * dt);
        }
        // vertical
        let g = 9.81 * m.gravity;
        let mut vy = self.vel.y;
        if self.grounded {
            self.coyote = 0.12;
            self.jumps = 0;
            self.flying = false;
        } else {
            self.coyote -= dt;
        }
        if c.jump_pressed && !frozen {
            if self.grounded || self.coyote > 0.0 {
                vy = (2.0 * g * JUMP_H).sqrt();
                self.jumps = 1;
                self.grounded = false;
                self.coyote = 0.0;
                self.jump_hold = 0.0;
                self.events.push(PlEv::Jump);
            } else if self.jumps < 2 {
                vy = vy.max((2.0 * g * DOUBLE_H).sqrt());
                self.jumps = 2;
                self.jump_hold = 0.0;
                self.events.push(PlEv::DoubleJump);
            }
        }
        if !self.grounded && c.jump && !frozen {
            self.jump_hold += dt;
            if !self.flying && self.jump_hold > 0.25 && (self.jumps >= 2 || vy < 0.5) {
                self.flying = true;
                self.events.push(PlEv::Fly);
            }
        }
        if self.flying {
            // climbing eases into the ceiling instead of overshooting it
            let target_vy = if c.jump { ((CEILING - self.pos.y) * 1.5).clamp(-GLIDE, CLIMB) } else { -GLIDE };
            vy += (target_vy - vy) * (3.0 * dt).min(1.0);
            self.fly_time += dt;
        } else if !self.grounded {
            vy = (vy - g * dt).max(-55.0);
        }
        if frozen {
            vy = if self.grounded { 0.0 } else { (vy - g * dt).max(-55.0) };
        }
        self.vel = Vec3::new(new_flat.x, vy, new_flat.z);

        // tackle or throw
        if c.tackle && self.held.is_none() && self.tackle_cd > 0.0 {
            self.tackle_buffer = 0.2;
        }
        let tackle = c.tackle || (self.tackle_buffer > 0.0 && self.tackle_cd <= 0.0);
        if tackle && !frozen {
            if let Some(pi) = self.held {
                self.throw(world, pi, people, m);
            } else if self.tackle_cd <= 0.0 {
                let mut dir = if dir_in.length() > 0.2 { dir_in.normalize() } else { self.forward() };
                let cone = if m.focus {
                    Some((25.0, 30.0))
                } else if m.assist {
                    Some((14.0, 6.0))
                } else {
                    None
                };
                if let Some((deg, range)) = cone
                    && let Some(t) = auto_aim(self.pos, dir, people, deg, range)
                {
                    dir = Vec3::new(t.x, 0.0, t.z).normalize_or(dir);
                }
                self.tackle_dir = dir;
                self.tackle_t = 0.42;
                self.tackle_cd = 0.75;
                self.tackle_buffer = 0.0;
                self.tackle_hits.clear();
                if self.grounded {
                    self.vel.y = 2.2;
                    self.grounded = false;
                }
                self.events.push(PlEv::Tackle);
            }
        }
        if c.grab && !frozen {
            match self.held {
                Some(pi) => self.release(world, pi, Vec3::ZERO),
                None => self.try_grab(world),
            }
        }
        if c.holler && self.holler_cd <= 0.0 && !frozen {
            self.holler_cd = 1.2;
            self.holler_t = 0.6;
            people.scare(self.pos, 14.0, 4.0);
            self.events.push(PlEv::Holler);
        }

        // move through the world
        let mut delta = self.vel * dt;
        if snapping {
            delta += Vec3::new(self.vel.x, 0.0, self.vel.z) * 0.55;
            self.events.push(PlEv::Glitch);
        }
        let mut hits: Vec<CharacterCollision> = Vec::new();
        let shape = Capsule::new_y(HALF_H, RADIUS);
        let pose = Pose::from_parts(self.pos + Vec3::Y * CENTER_Y, Quat::IDENTITY);
        let held_body = self.held.map(|pi| world.props[pi].body);
        let mv = {
            let mut filter = QueryFilter::default().groups(groups(G_PLAYER, G_WORLD | G_PROP)).exclude_rigid_body(self.body);
            if let Some(hb) = held_body {
                filter = filter.exclude_rigid_body(hb);
            }
            let qp = world.physics.world.query_pipeline_with_filter(filter);
            self.kcc.move_shape(dt, &qp, &shape, &pose, delta, |h| hits.push(h))
        };
        let was_grounded = self.grounded;
        let fall_speed = -self.vel.y;
        self.pos += mv.translation;
        self.grounded = mv.grounded && self.vel.y <= 0.1;
        if self.grounded {
            if !was_grounded {
                let fell = self.fall_from - self.pos.y;
                if fall_speed > 14.0 && !self.flying && !m.jugg {
                    self.events.push(PlEv::Splat { speed: fall_speed });
                    self.start_flop(world, Vec3::new(self.vel.x, -fall_speed * 0.3, self.vel.z), false);
                    return;
                }
                if fall_speed > 2.0 || fell > 0.4 {
                    self.events.push(PlEv::Land { speed: fall_speed });
                }
                if self.hang > self.best_hang {
                    self.best_hang = self.hang;
                }
                self.hang = 0.0;
            }
            self.vel.y = 0.0;
            self.air_t = 0.0;
            self.fall_from = self.pos.y;
        } else {
            self.air_t += dt;
            if !self.flying {
                self.hang += dt;
            }
            if self.vel.y > 0.0 {
                self.fall_from = self.fall_from.max(self.pos.y);
            }
            // bonked the ceiling
            if self.vel.y > 0.0 && mv.translation.y < delta.y * 0.3 {
                self.vel.y = 0.0;
            }
        }
        self.max_height = self.max_height.max(self.pos.y);
        if self.pos.y < -10.0 {
            self.pos = world.town.spawn + Vec3::Y * 0.5;
            self.vel = Vec3::ZERO;
        }
        let moved = Vec3::new(mv.translation.x, 0.0, mv.translation.z).length();
        // pinned: pushing to move, going nowhere, and overlapping something (not just standing against a wall)
        let wanted = Vec3::new(delta.x, 0.0, delta.z).length();
        if wanted > 1.5 * dt && moved < wanted * 0.1 && !frozen {
            self.pinned_t += dt;
            if self.pinned_t > 1.0 && !self.fits(world, self.pos) {
                let dir = Vec3::new(delta.x, 0.0, delta.z).normalize_or_zero();
                if let Some(at) = self.free_spot(world, self.pos, dir) {
                    self.pos = at;
                    self.vel = Vec3::ZERO;
                    world.physics.world.bodies[self.body].set_translation(self.pos + Vec3::Y * CENTER_Y, true);
                }
                self.pinned_t = 0.0;
            }
        } else {
            self.pinned_t = 0.0;
        }
        if self.grounded {
            self.distance += moved;
        }
        // what we ran into
        let speed = Vec3::new(self.vel.x, 0.0, self.vel.z).length();
        for h in &hits {
            let Some(owner) = world.owners.get(&h.handle).copied() else { continue };
            let body = world.physics.body_of(h.handle);
            match owner {
                Owner::Prop(pi) => {
                    let Some(b) = body else { continue };
                    let mass = world.physics.mass(b).max(1.0);
                    let push = if self.tackle_t > 0.0 || m.jugg {
                        // a tackle or a juggernaut: light things fly, heavy things budge
                        (7.5 * 80.0 * m.hit / mass).min(11.0)
                    } else {
                        (speed * 0.6 * 75.0 / mass).min(speed)
                    };
                    let dir = (self.vel.normalize_or_zero() + Vec3::Y * 0.25).normalize_or_zero();
                    if push > 0.3 {
                        let rb = &mut world.physics.world.bodies[b];
                        let v = rb.linvel() + dir * push;
                        rb.set_linvel(v, true);
                        world.props[pi].disturbed = true;
                        if (self.tackle_t > 0.0 || m.jugg) && !self.tackle_hits.contains(&usize::MAX) {
                            self.events.push(PlEv::TackleHit { pos: h.character_pos.translation, mass });
                        }
                    }
                    if m.jelly && speed > 3.0 {
                        self.start_flop(world, self.vel * 1.2 + Vec3::Y * 2.0, true);
                        return;
                    }
                }
                Owner::Panel(si, wi) => {
                    // the wall rule: only JUGGERNAUT breaks condemned walls with its body
                    if m.jugg && speed > 2.5 {
                        let w = &mut world.structures[si].walls[wi].wall;
                        if let Some(p) = w.panel_of(h.handle) {
                            let e = w.panels[p].strength * 3.0;
                            let _ = w.damage(&mut world.physics, p, e, self.vel.normalize_or_zero());
                            let r = w.settle(&mut world.physics, true);
                            let _ = r;
                            self.events.push(PlEv::WallHit { pos: h.character_pos.translation });
                        }
                    } else if m.jelly && speed > 3.0 {
                        self.start_flop(world, -self.vel * 0.6 + Vec3::Y * 2.0, true);
                        return;
                    }
                }
                _ => {
                    if m.jelly && speed > 3.5 {
                        self.start_flop(world, -self.vel * 0.6 + Vec3::Y * 2.0, true);
                        return;
                    }
                }
            }
        }
        // people aren't in the controller's way; bump or bowl them
        let reach = RADIUS + people::RADIUS + if self.tackle_t > 0.0 { 0.55 } else { 0.05 };
        for i in 0..people.list.len() {
            let p = &people.list[i];
            if p.down.is_some() || p.gone {
                continue;
            }
            let d = Vec3::new(p.pos.x - self.pos.x, 0.0, p.pos.z - self.pos.z);
            if d.length() > reach || (p.pos.y - self.pos.y).abs() > 1.6 {
                continue;
            }
            if self.tackle_t > 0.0 || m.jugg || speed > SPRINT * 0.85 {
                let dir = (d.normalize_or_zero() * 0.4 + self.vel.normalize_or_zero()).normalize_or_zero();
                let v = dir * (speed * 0.9 * m.hit).clamp(5.0, 14.0) + Vec3::Y * 2.5;
                people.knock(world, i, v, true, None);
                self.tackle_hits.push(i);
            } else if p.role != Role::Cop {
                self.events.push(PlEv::Bump { who: i });
                // step around each other
                let push = d.normalize_or_zero() * (reach - d.length()).max(0.0);
                self.pos -= push * 0.5;
            }
        }
        // a flying tackle can take the drone down
        if self.tackle_t > 0.0 && !self.grounded {
            let at = self.pos + Vec3::Y * 1.2;
            if people.hit_drone(world, at, self.vel) {
                self.events.push(PlEv::TackleHit { pos: at, mass: 4.0 });
            }
        }
        // facing
        if self.first_person {
            self.yaw = self.look_yaw;
        } else if speed > 0.3 {
            let target = self.vel.x.atan2(self.vel.z);
            let d = wrap(target - self.yaw);
            self.yaw = wrap(self.yaw + d.clamp(-12.0 * dt, 12.0 * dt));
        }
        // gait and footsteps
        if self.grounded && speed > 0.3 {
            let stride = 1.2 + 0.28 * speed;
            let before = self.phase;
            self.phase = (self.phase + TAU * speed / stride * dt) % TAU;
            if (before < PI) != (self.phase < PI) {
                self.events.push(PlEv::Step { run: speed > 5.5 });
            }
        }
        world.physics.world.bodies[self.body].set_next_kinematic_translation(self.pos + Vec3::Y * CENTER_Y);
        self.carry(world, m);
        if m.magnet {
            self.magnet(world, dt);
        }
    }

    fn try_grab(&mut self, world: &mut World) {
        let chest = self.pos + Vec3::Y * 1.0;
        let fwd = if self.first_person { self.aim() } else { self.body_forward() };
        let mut best: Option<(usize, f32)> = None;
        for (i, p) in world.props.iter().enumerate() {
            if p.gone || p.held {
                continue;
            }
            let at = world.physics.pose(p.body).0;
            let to = at - chest;
            let d = to.length();
            if d > 2.4 {
                continue;
            }
            let facing = to.normalize_or_zero().dot(fwd);
            if facing < 0.1 && d > 1.0 {
                continue;
            }
            let score = d - facing;
            if best.is_none_or(|b| score < b.1) {
                best = Some((i, score));
            }
        }
        let Some((i, _)) = best else { return };
        let mass = world.physics.mass(world.props[i].body);
        if mass > DRAG_KG {
            self.events.push(PlEv::TooHeavy);
            return;
        }
        self.dragging = mass > LIFT_KG;
        self.held = Some(i);
        world.props[i].held = true;
        world.props[i].disturbed = true;
        if let Some(c) = world.physics.world.colliders.get_mut(world.props[i].collider) {
            c.set_collision_groups(groups(G_PROP, Group::ALL & !G_PLAYER));
        }
        world.physics.world.bodies[world.props[i].body].wake_up(true);
        self.events.push(PlEv::Grab { prop: i });
    }

    fn release(&mut self, world: &mut World, pi: usize, vel: Vec3) {
        self.held = None;
        self.dragging = false;
        // a propane tank that went off in the hands has no body left to let go of
        if world.props[pi].gone || world.physics.world.bodies.get(world.props[pi].body).is_none() {
            return;
        }
        let p = &mut world.props[pi];
        p.held = false;
        if let Some(c) = world.physics.world.colliders.get_mut(p.collider) {
            c.set_collision_groups(groups(G_PROP, Group::ALL));
        }
        if vel != Vec3::ZERO {
            world.physics.set_velocity(p.body, vel);
        } else {
            self.events.push(PlEv::Drop);
        }
    }

    fn throw(&mut self, world: &mut World, pi: usize, people: &People, m: &Mods) {
        let mass = world.physics.mass(world.props[pi].body).max(0.5);
        let mut aim = self.aim();
        if !self.first_person {
            // from behind the shoulder the camera looks down at the player; throw a little higher than that
            aim = (aim + Vec3::Y * 0.22).normalize();
        }
        let cone = if m.focus {
            Some((25.0, 30.0))
        } else if m.assist {
            Some((8.0, 25.0))
        } else {
            None
        };
        if let Some((deg, range)) = cone
            && let Some(t) = auto_aim(self.pos, aim, people, deg, range)
        {
            aim = (t + Vec3::Y * 0.12).normalize();
        }
        let speed = (2.0 * THROW_J * m.hit / mass).sqrt().min(18.0 * m.hit.min(1.5));
        let v = aim * speed + Vec3::new(self.vel.x, 0.0, self.vel.z) * 0.5;
        world.props[pi].thrown_from = Some(self.pos);
        self.release(world, pi, v);
        let b = &mut world.physics.world.bodies[world.props[pi].body];
        b.set_angvel(Vec3::new(self.aim().z, 0.0, -self.aim().x) * 4.0, true);
        self.events.push(PlEv::Throw { prop: pi, speed });
    }

    /// Keeps a held prop in the hands: its velocity chases the hold point, so it still collides with the world.
    fn carry(&mut self, world: &mut World, _m: &Mods) {
        let Some(pi) = self.held else { return };
        if world.props[pi].gone {
            self.held = None;
            self.dragging = false;
            return;
        }
        let body = world.props[pi].body;
        let (pos, _) = world.physics.pose(body);
        let target = if self.dragging {
            self.pos + self.body_forward() * 1.25 + Vec3::Y * 0.6
        } else if self.first_person {
            self.pos + Vec3::Y * (EYE - 0.35) + self.aim() * 1.15
        } else {
            self.pos + Vec3::Y * 1.3 + self.body_forward() * 0.95
        };
        let to = target - pos;
        if to.length() > 3.0 {
            // snagged on something: let go
            self.release(world, pi, Vec3::ZERO);
            return;
        }
        let v = (to * if self.dragging { 6.0 } else { 14.0 }).clamp_length_max(14.0) + self.vel * 0.5;
        let b = &mut world.physics.world.bodies[body];
        b.set_linvel(v, true);
        let w = b.angvel() * 0.7;
        b.set_angvel(w, true);
    }

    fn magnet(&self, world: &mut World, dt: f32) {
        let hands = self.pos + Vec3::Y * 1.2;
        for p in &world.props {
            if p.gone || p.held {
                continue;
            }
            let (at, _) = world.physics.pose(p.body);
            let to = hands - at;
            let d = to.length();
            if d < 9.0 && d > 1.2 {
                let b = &mut world.physics.world.bodies[p.body];
                if b.mass() > 90.0 {
                    continue;
                }
                let v = b.linvel() + to / d * 14.0 * dt;
                b.set_linvel(v.clamp_length_max(9.0), true);
            }
        }
    }

    /// Goes limp: a ragdoll with the body's speed. `spin` adds a tumble (jelly legs).
    pub fn start_flop(&mut self, world: &mut World, vel: Vec3, spin: bool) {
        if self.flop.is_some() {
            return;
        }
        if let Some(pi) = self.held {
            let v = self.vel;
            self.release(world, pi, v);
        }
        let mut r = Ragdoll::spawn_facing(&mut world.physics, self.pos, self.yaw, vel);
        r.set_strength(&mut world.physics, 0.08);
        r.set_groups(&mut world.physics, groups(G_RAGDOLL, G_WORLD | G_PROP | G_PEOPLE | G_RAGDOLL));
        for p in &r.parts {
            world.wall_immune.insert(p.body);
            if spin {
                world.physics.world.bodies[p.body].set_angvel(Vec3::new(3.0, 9.0, 2.0), true);
            }
        }
        if let Some(c) = world.physics.world.colliders.get_mut(self.collider) {
            c.set_enabled(false);
        }
        self.flop = Some(r);
        self.flop_t = 0.0;
        self.flying = false;
        self.tackle_t = 0.0;
        self.events.push(PlEv::Flop);
    }

    /// Whether the player's body fits standing at `feet`: overlapping nothing solid (the held prop aside). A touch
    /// slimmer than the real capsule, as the controller keeps a small gap to whatever it stands against.
    pub fn fits(&self, world: &World, feet: Vec3) -> bool {
        let pose = Pose::from_parts(feet + Vec3::Y * CENTER_Y, Quat::IDENTITY);
        let mut filter = QueryFilter::default().groups(groups(G_PLAYER, G_WORLD | G_PROP)).exclude_rigid_body(self.body);
        if let Some(pi) = self.held {
            filter = filter.exclude_rigid_body(world.props[pi].body);
        }
        world.physics.world.intersect_shape(pose, &Capsule::new_y(HALF_H, RADIUS - 0.03), filter).next().is_none()
    }

    /// The nearest spot within 4 m of `from` where the player fits, on the ground (or the floor) there, leaning
    /// toward `prefer` among spots equally near. None when there's nowhere.
    pub fn free_spot(&self, world: &World, from: Vec3, prefer: Vec3) -> Option<Vec3> {
        if self.fits(world, from) {
            return Some(from);
        }
        for ring in 1..=10 {
            let r = ring as f32 * 0.4;
            let mut best: Option<(Vec3, f32)> = None;
            for k in 0..16 {
                let a = k as f32 * TAU / 16.0;
                let d = Vec3::new(a.sin(), 0.0, a.cos());
                let (x, z) = (from.x + d.x * r, from.z + d.z * r);
                let at = Vec3::new(x, world.ground_y(x, z, from.y + 1.2) + 0.02, z);
                if (at.y - from.y).abs() > 1.5 || !self.fits(world, at) {
                    continue;
                }
                let score = -d.dot(prefer);
                if best.is_none_or(|b| score < b.1) {
                    best = Some((at, score));
                }
            }
            if let Some((at, _)) = best {
                return Some(at);
            }
        }
        None
    }

    pub fn get_up(&mut self, world: &mut World) {
        let Some(r) = self.flop.take() else { return };
        let c = r.center(&world.physics);
        for p in &r.parts {
            world.wall_immune.remove(&p.body);
        }
        r.despawn(&mut world.physics);
        let y = world.ground_y(c.x, c.z, c.y + 0.6);
        self.pos = Vec3::new(c.x, y + 0.02, c.z);
        // not inside whatever the body came to rest against (under a fallen roof, say)
        if let Some(at) = self.free_spot(world, self.pos, Vec3::ZERO) {
            self.pos = at;
        }
        self.vel = Vec3::ZERO;
        self.grounded = true;
        self.fall_from = self.pos.y;
        world.physics.world.bodies[self.body].set_translation(self.pos + Vec3::Y * CENTER_Y, true);
        if let Some(col) = world.physics.world.colliders.get_mut(self.collider) {
            col.set_enabled(true);
        }
        self.events.push(PlEv::GetUp);
    }

    /// Back to the start of a run.
    pub fn reset(&mut self, world: &mut World, at: Vec3, yaw: f32) {
        if self.flop.is_some() {
            self.get_up(world);
        }
        if let Some(pi) = self.held {
            self.release(world, pi, Vec3::ZERO);
        }
        self.pos = at;
        self.vel = Vec3::ZERO;
        self.yaw = yaw;
        self.look_yaw = yaw;
        self.look_pitch = -0.18;
        self.flying = false;
        self.distance = 0.0;
        self.hang = 0.0;
        self.best_hang = 0.0;
        self.fly_time = 0.0;
        self.max_height = 0.0;
        world.physics.world.bodies[self.body].set_translation(at + Vec3::Y * CENTER_Y, true);
    }

    pub fn draw(&self, world: &World, items: &mut Vec<DrawItem>, m: &Mods, hide_body: bool) {
        if let Some(r) = &self.flop {
            people::draw_ragdoll(r, &self.look, world, items);
            return;
        }
        if m.object {
            let d = crate::props::def(self.object_kind, 0);
            let rot = Quat::from_rotation_y(self.yaw);
            let c = self.pos + Vec3::Y * d.half_height();
            for part in &d.parts {
                items.push(DrawItem {
                    shape: part.shape,
                    position: c + rot * part.offset,
                    rotation: rot * part.rot,
                    scale: part.size,
                    color: part.color,
                    glow: 0.0,
                    pattern: part.pattern,
                });
            }
            return;
        }
        if hide_body {
            return;
        }
        let start = items.len();
        let speed = Vec3::new(self.vel.x, 0.0, self.vel.z).length();
        let shown_speed = if self.grounded { speed } else { 0.0 };
        people::draw_person(items, &self.look, self.pos, self.yaw, self.phase, shown_speed, false, 1.0);
        let rot = Quat::from_rotation_y(self.yaw);
        let head = self.pos + Vec3::Y * 1.66;
        match self.item.as_str() {
            "cap" => {
                items.push(DrawItem::new(Shape::Ball, head + Vec3::Y * 0.09, rot, Vec3::new(0.24, 0.12, 0.24), rgb(0xd64545)));
                items.push(DrawItem::new(Shape::Box, head + rot * Vec3::new(0.0, 0.07, -0.13), rot, Vec3::new(0.18, 0.02, 0.1), rgb(0xd64545)));
            }
            "shades" => {
                items.push(DrawItem::new(Shape::Box, head + rot * Vec3::new(0.0, 0.02, 0.105), rot, Vec3::new(0.2, 0.05, 0.02), rgb(0x0a0a0a)).glow(0.1))
            }
            "cone" => items.push(DrawItem::new(Shape::Cone, head + Vec3::Y * 0.26, rot, Vec3::new(0.26, 0.42, 0.26), rgb(0xff6a13))),
            "vest" => items.push(DrawItem::new(Shape::Box, self.pos + Vec3::Y * 1.3, rot, Vec3::new(0.38, 0.4, 0.235), rgb(0xd9ff1a)).glow(0.25)),
            "chain" => items.push(
                DrawItem::new(Shape::Box, self.pos + Vec3::Y * 1.42 + rot * Vec3::new(0.0, 0.0, 0.115), rot, Vec3::new(0.2, 0.03, 0.01), rgb(0xf2c84b))
                    .glow(0.3),
            ),
            "halo" => items.push(DrawItem::new(Shape::Cylinder, head + Vec3::Y * 0.28, rot, Vec3::new(0.3, 0.03, 0.3), rgb(0xffe27a)).glow(0.9)),
            _ => {}
        }
        // whole-body poses: the dive, the superhero flight, the laced fold
        let pitch = if self.tackle_t > 0.0 {
            1.15
        } else if self.flying && speed > 3.0 {
            1.1
        } else if m.folded {
            0.9 + 0.6 * (self.fold_t * 2.6).sin().abs()
        } else {
            0.0
        };
        if pitch != 0.0 {
            let pivot = self.pos + Vec3::Y * 0.95;
            let q = rot * Quat::from_rotation_x(pitch) * rot.inverse();
            for it in &mut items[start..] {
                it.position = pivot + q * (it.position - pivot);
                it.rotation = q * it.rotation;
            }
        }
        // holding something: arms up
        if self.held.is_some() && !self.dragging {
            for side in [-1.0f32, 1.0] {
                let sh = self.pos + Vec3::Y * 1.47 + rot * Vec3::new(0.24 * side, 0.0, 0.0);
                let q = rot * Quat::from_rotation_x(-FRAC_PI_2 * 0.9);
                items.push(DrawItem::new(
                    Shape::Capsule { half_height: 0.22, radius: 0.05 },
                    sh + q * Vec3::new(0.0, -0.27, 0.0),
                    q,
                    Vec3::ONE,
                    self.look.shirt,
                ));
            }
        }
    }
}

/// With FOCUS: the nearest person in a 25° cone within 30 m.
/// The direction to the nearest standing person within `deg` degrees of `dir` and `range` metres.
fn auto_aim(from: Vec3, dir: Vec3, people: &People, deg: f32, range: f32) -> Option<Vec3> {
    let mut best: Option<(f32, Vec3)> = None;
    for p in &people.list {
        if p.down.is_some() || p.gone {
            continue;
        }
        let to = p.pos + Vec3::Y * 1.0 - (from + Vec3::Y * 1.3);
        let d = to.length();
        if d > range || d < 0.5 {
            continue;
        }
        let n = to / d;
        let flat_dir = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
        let flat_n = Vec3::new(n.x, 0.0, n.z).normalize_or_zero();
        if flat_n.dot(flat_dir) > deg.to_radians().cos() && best.is_none_or(|b| d < b.0) {
            best = Some((d, n));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Controls;

    fn ctl() -> Controls {
        Controls::default()
    }

    #[test]
    fn human_numbers_run_jump_throw() {
        let mut w = World::new(5);
        let mut people = People::new(&mut w, 5, 0);
        let spawn = w.town.spawn;
        let mut p = Player::new(&mut w, spawn, 0.0, &Outfit::default());
        let m = Mods::default();
        let dt = 1.0 / 60.0;
        // settle onto the ground
        for _ in 0..30 {
            p.update(&mut w, &mut people, &ctl(), dt, &m);
            w.step(1.0, &[]);
        }
        // sprint for 2 s
        let mut c = ctl();
        c.mv = (0.0, 1.0);
        c.sprint = true;
        let x0 = p.pos;
        let mut top: f32 = 0.0;
        for _ in 0..120 {
            p.update(&mut w, &mut people, &c, dt, &m);
            w.step(1.0, &[]);
            top = top.max(Vec3::new(p.vel.x, 0.0, p.vel.z).length());
        }
        let ran = p.pos.distance(x0);
        // jump from standing
        let mut c = ctl();
        for _ in 0..40 {
            p.update(&mut w, &mut people, &c, dt, &m);
            w.step(1.0, &[]);
        }
        let y0 = p.pos.y;
        c.jump_pressed = true;
        c.jump = true;
        p.update(&mut w, &mut people, &c, dt, &m);
        w.step(1.0, &[]);
        c.jump_pressed = false;
        c.jump = false;
        let mut peak = y0;
        for _ in 0..90 {
            p.update(&mut w, &mut people, &c, dt, &m);
            w.step(1.0, &[]);
            peak = peak.max(p.pos.y);
        }
        println!("sprint: top {top:.2} m/s, {ran:.1} m in 2 s from standing; jump apex {:.2} m", peak - y0);
        assert!((top - SPRINT).abs() < 0.3);
        assert!((peak - y0 - JUMP_H).abs() < 0.12, "jump {}", peak - y0);
    }
}
