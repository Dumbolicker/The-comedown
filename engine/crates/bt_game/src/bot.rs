//! The review bot: plays the real game headlessly through the same input path as a person (keys and mouse
//! movement), screenshots the moments worth looking at, and records per-second metrics and anything that looks
//! wrong (falling through the world, getting stuck, NaNs, slow ticks, things flung into orbit).
//!
//! `borrowed_time --bot <out-dir> [--secs 240] [--size 1280x720] [--seed 7] [--no-render]`
//! (`--showcase`, `--town`, `--hud` and `--boom` take fixed shots instead of playing)

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use bt_engine::audio::{Bus, Command, Synth, spatial};
use bt_engine::destruct::State;
use bt_engine::physics::{DT, Quat, Vec3};
use bt_engine::render::Renderer;
use rapier3d::prelude::{Ball, Capsule, Pose, QueryFilter, Ray};

use crate::game::{App, RenderSync, Screen};
use crate::input::RawInput;
use crate::people::Role;
use crate::save::MemStore;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Stash(usize),
    Person(usize),
    Prop(usize),
    Throw(usize),
    Fly,
    Wander(Vec3),
}

/// What the bot did, kept across runs (each run gets a fresh brain).
#[derive(Clone, Copy, Default)]
struct Tally {
    /// Routes planned on the nav grid, and how many found none.
    plans: usize,
    plan_fails: usize,
    /// Frames spent walking somewhere, and how many of those were on a planned route.
    walk_frames: usize,
    path_frames: usize,
    /// Goals dropped because it got stuck on the way.
    gave_up: usize,
}

struct Brain {
    tally: Tally,
    /// Each goal it gave up on as stuck: what it was after, how far off, and what the body was pressed against.
    give_ups: Vec<(&'static str, f32, Vec<String>)>,
    /// Off with `--no-routes`, for comparing against steering straight at everything.
    routes: bool,
    /// Its own copy of the town's nav grid (A* needs scratch space), routes round walls to the goal.
    nav: Option<bt_engine::nav::NavGrid>,
    path: Vec<(f32, f32)>,
    path_for: Option<(Goal, Vec3)>,
    replan_t: f32,
    goal: Goal,
    think_t: f32,
    held: HashSet<&'static str>,
    taps: Vec<&'static str>,
    prev: HashSet<&'static str>,
    stuck_ref: (Vec3, f32),
    stuck_n: u32,
    unstick_t: f32,
    unstick_dir: f32,
    blacklist: Vec<(Goal, f32)>,
    fly_t: f32,
    rng: u64,
    pitch_goal: f32,
}

impl Brain {
    fn new(seed: u64) -> Self {
        Brain {
            tally: Tally::default(),
            give_ups: Vec::new(),
            routes: true,
            nav: None,
            path: Vec::new(),
            path_for: None,
            replan_t: 0.0,
            goal: Goal::Wander(Vec3::ZERO),
            think_t: 0.0,
            held: HashSet::new(),
            taps: Vec::new(),
            prev: HashSet::new(),
            stuck_ref: (Vec3::ZERO, 0.0),
            stuck_n: 0,
            unstick_t: 0.0,
            unstick_dir: 1.0,
            blacklist: Vec::new(),
            fly_t: 0.0,
            rng: seed | 1,
            pitch_goal: -0.15,
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    fn banned(&self, g: Goal) -> bool {
        self.blacklist.iter().any(|(b, _)| *b == g)
    }

    fn target(&self, app: &App) -> Option<Vec3> {
        match self.goal {
            Goal::Stash(i) => app.run.stashes.get(i).map(|s| s.pos),
            Goal::Person(i) => app.people.list.get(i).filter(|p| !p.gone && p.down.is_none()).map(|p| p.pos),
            Goal::Prop(i) => app.world.props.get(i).filter(|p| !p.gone).map(|p| app.world.physics.pose(p.body).0),
            // the nearest panel still standing low on that building's walls
            Goal::Throw(s) => app.world.structures.get(s).and_then(|st| {
                let me = app.player.pos;
                st.walls
                    .iter()
                    .flat_map(|w| w.wall.panels.iter())
                    .filter(|p| p.state == State::Standing && p.row <= 1)
                    .map(|p| p.center)
                    .min_by(|a, b| a.distance_squared(me).total_cmp(&b.distance_squared(me)))
            }),
            Goal::Fly => None,
            Goal::Wander(p) => Some(p),
        }
    }

    fn think(&mut self, app: &App) {
        let me = app.player.pos;
        self.blacklist.retain(|(_, t)| *t > app.time);
        let near_stash = app
            .run
            .stashes
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.banned(Goal::Stash(*i)))
            .min_by(|a, b| a.1.pos.distance(me).total_cmp(&b.1.pos.distance(me)));
        let clock = app.run.clock;
        if app.player.held.is_some() {
            // carry it to the nearest condemned structure that still stands, if one is within reach, and throw it;
            // otherwise throw it at someone nearby (the Person goal throws whatever is held)
            let s = app
                .world
                .structures
                .iter()
                .enumerate()
                .filter(|(i, s)| s.condemned && !s.collapsed && !self.banned(Goal::Throw(*i)) && s.center.distance(me) < 70.0)
                .min_by(|a, b| a.1.center.distance(me).total_cmp(&b.1.center.distance(me)));
            if let Some((i, _)) = s {
                self.goal = Goal::Throw(i);
                return;
            }
            let person = app
                .people
                .list
                .iter()
                .enumerate()
                .filter(|(i, p)| !p.gone && p.down.is_none() && p.role != Role::Cop && !self.banned(Goal::Person(*i)))
                .map(|(i, p)| (i, p.pos.distance(me)))
                .filter(|(_, d)| *d < 40.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = person {
                self.goal = Goal::Person(i);
                return;
            }
        }
        if let Some((i, s)) = near_stash
            && (clock < 14.0 || s.pos.distance(me) < 22.0)
        {
            self.goal = Goal::Stash(i);
            return;
        }
        let r = self.rand();
        if r < 0.05 {
            self.goal = Goal::Fly;
            self.fly_t = 4.0 + self.rand() * 5.0;
            return;
        }
        if r < 0.5 {
            // a liftable prop nearby
            let p = app
                .world
                .props
                .iter()
                .enumerate()
                .filter(|(i, p)| !p.gone && app.world.def_of(*i).liftable && !self.banned(Goal::Prop(*i)))
                .map(|(i, p)| (i, app.world.physics.pose(p.body).0.distance(me)))
                .filter(|(_, d)| *d < 30.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = p {
                self.goal = Goal::Prop(i);
                return;
            }
        }
        let person = app
            .people
            .list
            .iter()
            .enumerate()
            .filter(|(i, p)| !p.gone && p.down.is_none() && p.role != Role::Cop && !self.banned(Goal::Person(*i)))
            .map(|(i, p)| (i, p.pos.distance(me)))
            .filter(|(_, d)| *d < 35.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = person {
            self.goal = Goal::Person(i);
            return;
        }
        if let Some((i, _)) = near_stash {
            self.goal = Goal::Stash(i);
            return;
        }
        let a = self.rand() * std::f32::consts::TAU;
        self.goal = Goal::Wander(me + Vec3::new(a.sin(), 0.0, a.cos()) * 30.0);
    }

    /// One frame of input.
    fn act(&mut self, app: &App, raw: &mut RawInput) {
        let dt = DT;
        self.held.clear();
        self.taps.clear();
        let me = app.player.pos;
        self.think_t -= dt;
        // a flight runs its course; anything else is reconsidered every 0.6 s or when its target goes away
        let flying_on = self.goal == Goal::Fly && self.fly_t > 0.0;
        if !flying_on && (self.think_t <= 0.0 || self.target(app).is_none() && self.goal != Goal::Fly) {
            self.think(app);
            self.think_t = 0.6;
        }
        if app.player.flop.is_some() {
            // flopped: wait, then any movement gets up
            if app.player.flop_t > 1.5 {
                self.held.insert("KeyW");
            }
            self.emit(raw, 0.0, 0.0);
            return;
        }
        {
            // the laced fold and the INANIMATE trip hold the player still on purpose: wait them out instead of
            // pushing on the stick and counting it as stuck
            let m = app.run.mods();
            if m.folded || m.object {
                self.stuck_ref = (me, app.time);
                self.stuck_n = 0;
                self.emit(raw, 0.0, 0.0);
                return;
            }
        }
        let mut yaw_to: Option<f32> = None;
        let mut want_move = true;
        match self.goal {
            Goal::Fly => {
                self.fly_t -= dt;
                self.held.insert("Space");
                self.held.insert("KeyW");
                if self.fly_t <= 0.0 {
                    self.think_t = 0.0;
                }
            }
            g => {
                if let Some(t) = self.target(app) {
                    let d = t - me;
                    let flat = Vec3::new(d.x, 0.0, d.z);
                    let dist = flat.length();
                    // walls in the way: follow a route on the nav grid (through doors and round corners) instead
                    let steer = self.route(app, g, me, t, dist);
                    let sd = steer - me;
                    yaw_to = Some(sd.x.atan2(sd.z));
                    if dist > 10.0 {
                        self.held.insert("ShiftLeft");
                    }
                    match g {
                        Goal::Person(_) if dist < 3.2 => {
                            self.taps.push("Mouse0");
                            self.think_t = 0.4;
                        }
                        Goal::Prop(i) if dist < 1.9 => {
                            want_move = false;
                            if app.player.held.is_some() {
                                // got it (E again would drop it): off to throw it
                                self.think_t = 0.0;
                            } else {
                                self.taps.push("KeyE");
                                if self.think_t < 0.1 {
                                    // couldn't lift it (too heavy, or not facing): try something else
                                    self.blacklist.push((Goal::Prop(i), app.time + 30.0));
                                }
                            }
                        }
                        Goal::Throw(_) if dist < 5.5 && app.player.held.is_some() => {
                            // lob it at the panel: the low ballistic angle for the throw's speed, less the lift the
                            // third-person throw adds (+0.22 on the aim)
                            want_move = false;
                            let mass = app.player.held.map(|pi| app.world.physics.mass(app.world.props[pi].body)).unwrap_or(20.0).max(0.5);
                            let v = (2.0 * crate::player::THROW_J / mass).sqrt().min(18.0);
                            let (g, rise) = (9.81, t.y - (me.y + 1.3));
                            let disc = v.powi(4) - g * (g * dist * dist + 2.0 * rise * v * v);
                            let theta = if disc > 0.0 { ((v * v - disc.sqrt()) / (g * dist.max(0.5))).atan() } else { 0.7 };
                            self.pitch_goal = theta - 0.22f32.atan();
                            yaw_to = Some(d.x.atan2(d.z));
                            let yaw_err = crate::game::wrap_angle(d.x.atan2(d.z) - app.player.look_yaw).abs();
                            if yaw_err < 0.06 && (self.pitch_goal - app.player.look_pitch).abs() < 0.06 {
                                self.taps.push("Mouse0");
                                self.think_t = 0.4;
                            }
                        }
                        Goal::Stash(_) | Goal::Wander(_) if dist < 0.8 => {
                            self.think_t = 0.0;
                        }
                        _ => {}
                    }
                    // jump over low things and gaps now and then; holler now and then
                    if app.player.grounded && self.rand() < 0.004 {
                        self.taps.push("Space");
                    }
                    if self.rand() < 0.0015 {
                        self.taps.push("KeyH");
                    }
                }
                if want_move {
                    self.held.insert("KeyW");
                    self.tally.walk_frames += 1;
                    if !self.path.is_empty() {
                        self.tally.path_frames += 1;
                    }
                }
            }
        }
        // getting stuck: jump and strafe, then give up on that goal
        if app.time - self.stuck_ref.1 > 1.5 {
            let moved = me.distance(self.stuck_ref.0);
            if want_move && moved < 0.6 && self.goal != Goal::Fly {
                self.stuck_n += 1;
                self.unstick_t = 0.8;
                self.unstick_dir = if self.rand() < 0.5 { -1.0 } else { 1.0 };
                if self.stuck_n >= 3 {
                    self.tally.gave_up += 1;
                    let kind = match self.goal {
                        Goal::Stash(_) => "stash",
                        Goal::Person(_) => "person",
                        Goal::Prop(_) => "prop",
                        Goal::Throw(_) => "throw",
                        Goal::Fly => "fly",
                        Goal::Wander(_) => "wander",
                    };
                    let gap = self.target(app).map(|g| Vec3::new(g.x - me.x, 0.0, g.z - me.z).length()).unwrap_or(-1.0);
                    let mut why = touching(app, me);
                    let m = app.run.mods();
                    let v = app.player.vel;
                    why.push(format!(
                        "[flop {} fold {} object {} frozen {} held {} speed x{:.2} vel {:.1} screen {:?}]",
                        app.player.flop.is_some(),
                        m.folded,
                        m.object,
                        app.player.frozen_t > 0.0,
                        app.player.held.is_some(),
                        m.speed,
                        Vec3::new(v.x, 0.0, v.z).length(),
                        app.screen
                    ));
                    why.push(format!("at ({:.1}, {:.1}, {:.1}) t={:.1}", me.x, me.y, me.z, app.time));
                    if let Some(g) = self.target(app) {
                        why.push(format!("goal at ({:.1}, {:.1}, {:.1})", g.x, g.y, g.z));
                    }
                    self.give_ups.push((kind, gap, why));
                    self.path.clear();
                    self.path_for = None;
                    self.blacklist.push((self.goal, app.time + 25.0));
                    self.think_t = 0.0;
                    self.stuck_n = 0;
                }
            } else {
                self.stuck_n = 0;
            }
            self.stuck_ref = (me, app.time);
        }
        if self.unstick_t > 0.0 {
            self.unstick_t -= dt;
            self.held.insert(if self.unstick_dir > 0.0 { "KeyD" } else { "KeyA" });
            if app.player.grounded {
                self.taps.push("Space");
            }
        }
        // turn toward the target with the mouse
        let mut dx = 0.0;
        if let Some(y) = yaw_to {
            let diff = crate::game::wrap_angle(y - app.player.look_yaw).clamp(-0.12, 0.12);
            dx = -diff / (0.0022 * app.settings.look_speed);
        }
        let pd = (self.pitch_goal - app.player.look_pitch).clamp(-0.05, 0.05);
        let dy = -pd / (0.0022 * app.settings.look_speed);
        if !matches!(self.goal, Goal::Throw(_)) {
            self.pitch_goal += (-0.15 - self.pitch_goal) * 0.02;
        }
        self.emit(raw, dx, dy);
    }

    /// Where to head for target `t`: straight at it when nothing fixed is in the way, otherwise the next waypoint of
    /// a route planned on the nav grid (replanned when the goal moves 2 m, or every 2 s).
    fn route(&mut self, app: &App, g: Goal, me: Vec3, t: Vec3, dist: f32) -> Vec3 {
        self.replan_t -= DT;
        let eye = Vec3::Y * 0.9;
        if !self.routes || dist < 2.5 || app.world.clear_line(me + eye, t + eye) {
            self.path.clear();
            return t;
        }
        let stale = match self.path_for {
            Some((pg, pt)) => pg != g || pt.distance(t) > 2.0 || self.replan_t <= 0.0,
            None => true,
        };
        if stale {
            let nav = self.nav.get_or_insert_with(|| app.world.nav.clone());
            self.tally.plans += 1;
            self.path = nav.find_path((me.x, me.z), (t.x, t.z), 30_000).unwrap_or_default();
            if self.path.is_empty() {
                self.tally.plan_fails += 1;
            }
            self.path_for = Some((g, t));
            self.replan_t = 2.0;
        }
        while self.path.len() > 1 && Vec3::new(self.path[0].0 - me.x, 0.0, self.path[0].1 - me.z).length() < 1.0 {
            self.path.remove(0);
        }
        match self.path.first() {
            Some(&(x, z)) => Vec3::new(x, t.y, z),
            None => t,
        }
    }

    fn emit(&mut self, raw: &mut RawInput, dx: f32, dy: f32) {
        raw.held.clear();
        raw.pressed.clear();
        for k in &self.held {
            raw.held.insert(k.to_string());
            if !self.prev.contains(k) {
                raw.pressed.push(k.to_string());
            }
        }
        for k in &self.taps {
            raw.held.insert(k.to_string());
            if !self.prev.contains(k) {
                raw.pressed.push(k.to_string());
            }
        }
        self.prev = self.held.clone();
        raw.mouse_delta = (dx, dy);
        raw.pointer_locked = true;
    }
}

#[derive(Default)]
struct Second {
    sim_ms: Vec<f32>,
}

/// A spot by a building where a blast has someone in the open and someone round the corner at about the same distance.
/// Returns (blast, exposed feet, sheltered feet, another exposed spot for the player).
/// What the player's body at `p` is pressed against (a slightly fat capsule): its owner (a prop, panel, door,
/// person), rubble, the fixed town, or "nothing"; each with the top of its box.
fn touching(app: &App, p: Vec3) -> Vec<String> {
    use crate::player::{CENTER_Y, HALF_H, RADIUS};
    let w = &app.world;
    let pose = Pose::from_parts(p + Vec3::Y * CENTER_Y, Quat::IDENTITY);
    let filter = QueryFilter::default().exclude_rigid_body(app.player.body);
    let mut out = Vec::new();
    for (h, c) in w.physics.world.intersect_shape(pose, &Capsule::new_y(HALF_H, RADIUS + 0.1), filter) {
        let body = w.physics.body_of(h);
        let what = match w.owners.get(&h) {
            Some(o) => format!("{o:?}"),
            None if body.is_some_and(|b| w.debris.iter().any(|d| d.body == b)) => "rubble".into(),
            None if c.parent().is_none_or(|b| w.physics.world.bodies[b].is_fixed()) => "town".into(),
            None => "other".into(),
        };
        out.push(format!("{what} (top {:.2})", c.compute_aabb().maxs.y));
    }
    if out.is_empty() {
        out.push("nothing".into());
    }
    out
}

pub fn blast_corner(w: &crate::world::World) -> Option<(Vec3, Vec3, Vec3, Vec3)> {
    let g0 = w.ground_y(w.town.spawn.x, w.town.spawn.z, w.town.spawn.y + 1.0);
    let flat = |x: f32, z: f32| -> Option<Vec3> {
        let y = w.ground_y(x, z, g0 + 1.4);
        let feet = Vec3::new(x, y, z);
        ((y - g0).abs() < 0.3 && !w.solid_at(feet + Vec3::Y * 1.2, 0.35) && !w.solid_at(feet + Vec3::Y * 0.5, 0.3)).then_some(feet)
    };
    for b in &w.town.nav_blocks {
        let (cx, cz) = ((b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5);
        let (hx, hz) = ((b[2] - b[0]) * 0.5, (b[3] - b[1]) * 0.5);
        if hx < 3.0 || hz < 3.0 || hx > 14.0 || hz > 14.0 {
            continue;
        }
        // just outside each corner, on the diagonal
        for (sx, sz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            for side in 0..2 {
                // 1.5 m out from one face, 2 m short of the corner
                let (x, z) = if side == 0 { (cx + sx * (hx + 1.5), cz + sz * (hz - 2.0)) } else { (cx + sx * (hx - 2.0), cz + sz * (hz + 1.5)) };
                let Some(feet) = flat(x, z) else { continue };
                let blast = feet + Vec3::Y * 0.4;
                let (mut exposed, mut sheltered, mut other) = (None, None, None);
                for k in 0..72 {
                    let ang = k as f32 * std::f32::consts::TAU / 72.0;
                    for r in [5.0f32, 5.5, 6.0] {
                        let Some(p) = flat(blast.x + ang.cos() * r, blast.z + ang.sin() * r) else { continue };
                        let chest = p + Vec3::Y * 1.2;
                        if w.clear_line(blast + Vec3::Y * 0.3, chest) {
                            if exposed.is_none() {
                                exposed = Some(p);
                            } else if other.is_none() && exposed.is_some_and(|e: Vec3| e.distance(p) > 3.0) {
                                other = Some(p);
                            }
                        } else if sheltered.is_none() && w.clear_line(chest, chest + (blast - chest).normalize() * 0.6) {
                            sheltered = Some(p);
                        }
                    }
                }
                if let (Some(e), Some(s), Some(o)) = (exposed, sheltered, other) {
                    return Some((blast, e, s, o));
                }
            }
        }
    }
    None
}

/// What the renderer drew for one screenshot.
struct Drawn {
    /// Scenery pieces drawn in the camera, shadow and mirror passes, and how many there are.
    passes: [u32; 3],
    total: u32,
    /// Instanced draws, and triangles (the scenery's, then everything else's), all passes together.
    calls: u32,
    tris: [u64; 2],
    /// The frame's own items: people, props, breakable walls.
    items: usize,
}

fn shots_taken(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "png")).count()).unwrap_or(0)
}

/// Settings with the keys of a JSON object put over them: a preset first (all of its values), then the other keys
/// (graphics values make it Custom).
fn apply_settings(base: &crate::settings::Settings, json: &str) -> Result<crate::settings::Settings, String> {
    use crate::settings::{Preset, Settings};
    let patch: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let serde_json::Value::Object(mut patch) = patch else { return Err("not a JSON object".into()) };
    let mut s = base.clone();
    if let Some(p) = patch.remove("preset") {
        let p: Preset = serde_json::from_value(p).map_err(|e| e.to_string())?;
        s.apply_preset(p);
    }
    let graphics = ["render_scale", "shadows", "anti_alias", "lights", "bloom", "light_shafts", "reflections", "grass", "textures"];
    let custom = graphics.iter().any(|k| patch.contains_key(*k));
    let mut merged = serde_json::to_value(&s).map_err(|e| e.to_string())?;
    if let serde_json::Value::Object(m) = &mut merged {
        m.extend(patch);
        if custom {
            m.insert("preset".into(), "Custom".into());
        }
    }
    let s: Settings = serde_json::from_value(merged).map_err(|e| e.to_string())?;
    Ok(s.sanitized())
}

pub fn main(args: &[String]) {
    let out = PathBuf::from(args.first().map(String::as_str).unwrap_or("bot-out"));
    let get = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let secs: f32 = get("--secs").and_then(|s| s.parse().ok()).unwrap_or(240.0);
    let seed: u64 = get("--seed").and_then(|s| s.parse().ok()).unwrap_or(7);
    let (w, h) = get("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(720)))).unwrap_or((1280u32, 720u32));
    let render = !args.iter().any(|a| a == "--no-render");
    std::fs::create_dir_all(&out).expect("output folder");

    let mut renderer = if render {
        match Renderer::new_headless(w, h) {
            Ok(r) => {
                println!("renderer: {} at {w}x{h}", r.adapter());
                Some(r)
            }
            Err(e) => {
                println!("no renderer ({e}); running without screenshots");
                None
            }
        }
    } else {
        None
    };
    let mut quality = RenderSync::default();
    let mut shots: Vec<(String, f32)> = Vec::new();
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut shoot = |app: &App, name: &str, renderer: &mut Option<Renderer>, sync: &mut RenderSync| {
        let Some(r) = renderer else { return };
        app.sync_renderer(r, sync);
        let t0 = bt_engine::clock::now();
        let px = r.capture(&app.frame());
        let ms = ((bt_engine::clock::now() - t0) * 1000.0) as f32;
        if let Some(img) = image::RgbaImage::from_raw(r.width, r.height, px) {
            let _ = img.save(out.join(format!("{name}.png")));
        }
        shots.push((name.to_string(), ms));
        drawn.push(Drawn { passes: r.statics_drawn, total: r.statics_total, calls: r.draw_calls, tris: r.triangles, items: app.frame().items.len() });
    };

    let t_build = bt_engine::clock::now();
    let touch = args.iter().any(|a| a == "--touch");
    let mut app = App::new(Box::new(MemStore::default()), touch, false, seed);
    if let Some(r) = &renderer {
        app.hdr = r.hdr();
    }
    // `--settings '{"preset": "Low"}'` or `'{"bloom": false, "look": 2}'`: settings for the run (graphics values given
    // without a preset make it Custom)
    if let Some(json) = get("--settings") {
        match apply_settings(&app.settings, &json) {
            Ok(s) => app.settings = s,
            Err(e) => println!("--settings ignored: {e}"),
        }
    }
    let build_ms = (bt_engine::clock::now() - t_build) * 1000.0;
    let mut raw = RawInput::default();
    let frame = |app: &mut App, raw: &RawInput| {
        let t0 = bt_engine::clock::now();
        app.update(raw, DT, w, h, 1.0);
        ((bt_engine::clock::now() - t0) * 1000.0) as f32
    };

    // `--hud`: a busy moment in one spot (six popups, two big ones, three people talking), shot once, then stop
    if args.iter().any(|a| a == "--hud") {
        app.settings.warning_seen = true;
        app.profile.tutorial_done = true;
        app.new_run();
        app.run.clock = 200.0;
        for _ in 0..30 {
            frame(&mut app, &raw);
        }
        let ahead = app.player.pos + app.player.forward() * 7.0;
        let walkers: Vec<usize> =
            (0..app.people.list.len()).filter(|&i| app.people.list[i].role == crate::people::Role::Walker && !app.people.list[i].gone).take(3).collect();
        for (k, &i) in walkers.iter().enumerate() {
            let at = ahead + app.player.right() * (k as f32 * 0.6 - 0.6);
            let y = app.world.ground_y(at.x, at.z, at.y + 2.0);
            app.people.put(&mut app.world, i, Vec3::new(at.x, y, at.z));
            app.people.list[i].say = Some((["I didn't see anything!", "Not today!", "Somebody call somebody!"][k].to_string(), 3.0));
        }
        for (k, text) in ["+10 FIRE ×1.50", "+94 WRECK ×2.75", "+110 KNOCKDOWN ×2.75", "+44 WRECK ×1.25", "+30 AIRTIME", "+12 WINDOW"].iter().enumerate() {
            app.run.popup(text.to_string(), Some(ahead + Vec3::Y * (k as f32 * 0.05)), 0xffe27a, false);
        }
        app.run.popup("+400 BOOM".into(), Some(ahead), 0xffe27a, true);
        app.run.popup("ADRENALINE RUSH +5 s".into(), None, 0x7dffb0, true);
        frame(&mut app, &raw);
        shoot(&app, "hud_busy", &mut renderer, &mut quality);
        return;
    }

    // `--boom`: a propane tank by a building, filmed from 14 m at fixed times after it goes off, then stop
    // `--showcase`: fixed views that show off one graphics feature each (a lawn, a wet street, the sun through the
    // trees, glass and paint, the skyline), for before/after comparisons with `--settings`
    if args.iter().any(|a| a == "--showcase") {
        use crate::town::{BLOCK, Kind, ROAD};
        app.settings.warning_seen = true;
        app.profile.tutorial_done = true;
        app.new_run();
        app.run.clock = 200.0;
        app.run.stashes.clear();
        for _ in 0..60 {
            frame(&mut app, &raw);
        }
        let blocks = app.world.town.blocks.clone();
        let block = |want: &[Kind]| blocks.iter().find(|(_, k)| want.contains(k)).map(|(r, _)| *r);
        let mut shots: Vec<(&str, Vec3, Vec3)> = Vec::new();
        if let Some([x0, z0, x1, z1]) = block(&[Kind::Park, Kind::Res]) {
            let c = Vec3::new((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
            shots.push(("lawn", Vec3::new(x0 + 3.2, 1.0, z0 + 3.2), c + Vec3::Y * 0.2));
        }
        if let Some([x0, z0, _, z1]) = block(&[Kind::Down]) {
            // down the street in front of the shops, low over the wet asphalt
            let x = x0 - ROAD * 0.5;
            shots.push(("street", Vec3::new(x, 0.8, z1 + 2.0), Vec3::new(x + 0.6, 0.6, z0 + 2.0)));
        }
        let sun = app.lighting.sun_dir;
        let toward = Vec3::new(sun.x, 0.0, sun.z).normalize_or_zero();
        if let Some([x0, z0, x1, z1]) = block(&[Kind::Park]) {
            // into the sun through the park's trees
            let c = Vec3::new((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
            let eye = c - toward * (BLOCK * 0.45) + Vec3::Y * 1.6;
            shots.push(("into_the_sun", eye, eye + toward * 20.0 + Vec3::Y * 7.0));
        }
        let [tx0, tz0, tx1, _] = app.world.town.tower_rect;
        let tc = Vec3::new((tx0 + tx1) * 0.5, 0.0, tz0);
        shots.push(("glass", tc + Vec3::new(-9.0, 1.7, -9.0), tc + Vec3::new(0.0, 2.5, 0.0)));
        let spawn = app.world.town.spawn;
        shots.push(("skyline", spawn + Vec3::new(-30.0, 26.0, -30.0), spawn + Vec3::new(10.0, 0.0, 10.0)));
        for (name, eye, target) in shots {
            app.camera_override = Some((eye, target));
            for _ in 0..20 {
                frame(&mut app, &raw);
            }
            shoot(&app, &format!("sc_{name}"), &mut renderer, &mut quality);
        }
        println!("showcase: {} shots", shots_taken(&out));
        return;
    }
    // `--town`: one view of each kind of place in town (Main Street, the square, a side street, the gas station...),
    // for checking the layout against the real thing
    if args.iter().any(|a| a == "--town") {
        use crate::town::{self, Kind};
        app.settings.warning_seen = true;
        app.profile.tutorial_done = true;
        app.new_run();
        app.run.clock = 200.0;
        // the buildings, not the game: no HUD, and the stashes (topped up every tick) parked under the ground
        app.hide_hud = true;
        for _ in 0..60 {
            frame(&mut app, &raw);
        }
        let blocks = app.world.town.blocks.clone();
        let first = |want: Kind| blocks.iter().find(|(_, k)| *k == want).map(|(r, _)| *r);
        let mid = |r: [f32; 4]| Vec3::new((r[0] + r[2]) * 0.5, 0.0, (r[1] + r[3]) * 0.5);
        let (mz, mw) = town::road_z(town::MAIN);
        let eye_h = 1.7 + town::CURB;
        let mut views: Vec<(&str, Vec3, Vec3)> = Vec::new();
        views.push(("aerial", Vec3::new(-town::HALF_X - 70.0, 150.0, town::HALF_Z + 70.0), Vec3::new(15.0, 0.0, -15.0)));
        if let Some(r) = first(Kind::Down) {
            // Main Street from the north sidewalk at the west end of downtown
            let eye = Vec3::new(r[0] - 1.0, eye_h, mz - mw * 0.5 - 2.5);
            views.push(("main_street", eye, eye + Vec3::new(30.0, -1.2, 5.0)));
            views.push(("main_high", Vec3::new(r[0] - 6.0, 14.0, mz + 2.0), Vec3::new(r[2], 2.0, mz - 6.0)));
        }
        if let Some(r) = first(Kind::Plaza) {
            let c = mid(r);
            views.push(("town_hall", Vec3::new(c.x - 9.0, 2.4, r[1] + 1.5), Vec3::new(c.x, 6.0, r[3] - 12.0)));
        }
        if let Some(r) = first(Kind::Res) {
            let c = mid(r);
            let eye = Vec3::new(r[0] + 4.0, 1.7, r[3] + 2.2);
            views.push(("side_street", eye, eye + Vec3::new(30.0, -0.8, -5.0)));
            views.push(("houses", Vec3::new(c.x - 9.0, 3.2, r[1] - 3.0), Vec3::new(c.x + 2.0, 2.2, r[1] + 14.0)));
        }
        if let Some(r) = first(Kind::Gas) {
            views.push(("gas", Vec3::new(r[2] + 6.0, 3.0, r[3] + 7.0), Vec3::new(r[2] - 17.0, 2.0, r[3] - 15.0)));
        }
        if let Some(r) = first(Kind::Motel) {
            views.push(("motel", Vec3::new(r[0] + 34.0, 2.4, r[1] + 30.0), Vec3::new(r[0] + 16.0, 2.2, r[1] + 6.0)));
        }
        if let Some(r) = first(Kind::Trailer) {
            let c = mid(r);
            views.push(("trailers", Vec3::new(c.x + 3.0, 7.0, r[3] + 7.0), Vec3::new(c.x, 0.0, r[1] + 22.0)));
        }
        if let Some(r) = first(Kind::Civic) {
            let c = mid(r);
            views.push(("civic", Vec3::new(c.x + 2.0, 3.0, r[3] + 9.0), Vec3::new(c.x, 4.0, r[3] - 14.0)));
        }
        if let Some(r) = first(Kind::Park) {
            let c = mid(r);
            views.push(("park", Vec3::new(r[2] - 1.0, 3.5, r[1] + 1.0), Vec3::new(c.x - 4.0, 2.0, c.z + 6.0)));
        }
        if let Some(r) = first(Kind::Constr) {
            let c = mid(r);
            views.push(("construction", Vec3::new(r[0] - 6.0, 9.0, r[3] + 10.0), Vec3::new(c.x, 7.0, c.z)));
        }
        if let Some(r) = first(Kind::Tower) {
            views.push(("tower", Vec3::new(r[0] - 4.0, eye_h, r[1] - 12.0), Vec3::new(r[0] + 15.0, 8.0, r[1] + 10.0)));
        }
        views.push(("outskirts", Vec3::new(30.0, 6.0, -town::HALF_Z + 3.0), Vec3::new(60.0, 14.0, -town::HALF_Z - 40.0)));
        for (name, eye, target) in views {
            app.camera_override = Some((eye, target));
            for _ in 0..20 {
                frame(&mut app, &raw);
            }
            for st in &mut app.run.stashes {
                st.pos.y = -50.0;
            }
            frame(&mut app, &raw);
            shoot(&app, &format!("tw_{name}"), &mut renderer, &mut quality);
        }
        println!("town: {} shots", shots_taken(&out));
        for ((name, ms), d) in shots.iter().zip(&drawn) {
            println!(
                "  {name}: {ms:.0} ms; scenery drawn: camera {}, shadow {}, mirror {} of {}; {} other items; {} draw calls; triangles: scenery {:.2} M, other {:.2} M",
                d.passes[0],
                d.passes[1],
                d.passes[2],
                d.total,
                d.items,
                d.calls,
                d.tris[0] as f64 / 1e6,
                d.tris[1] as f64 / 1e6
            );
        }
        return;
    }
    if args.iter().any(|a| a == "--boom") {
        app.settings.warning_seen = true;
        app.profile.tutorial_done = true;
        app.new_run();
        app.run.clock = 200.0;
        app.run.stashes.clear();
        // open ground near the start: a 12 m ball round the blast with nothing solid in it
        let spawn = app.world.town.spawn;
        let g0 = app.world.ground_y(spawn.x, spawn.z, spawn.y + 1.0);
        let around = |c: Vec3| -> Vec<Vec3> {
            (0..24)
                .map(|k| {
                    let a = k as f32 * 2.4;
                    let y = 1.0 - (k as f32 + 0.5) / 12.0;
                    let r = (1.0 - y * y).max(0.0).sqrt();
                    c + Vec3::Y * 3.0 + Vec3::new(a.cos() * r, y, a.sin() * r) * 6.0
                })
                .collect()
        };
        let open = (1..40).flat_map(|ring| (0..(ring * 6)).map(move |k| (ring, k))).find_map(|(ring, k)| {
            let a = k as f32 * std::f32::consts::TAU / (ring * 6) as f32;
            let r = ring as f32 * 4.0;
            let x = spawn.x + a.cos() * r;
            let z = spawn.z + a.sin() * r;
            let y = app.world.ground_y(x, z, g0 + 1.4);
            let c = Vec3::new(x, y + 0.4, z);
            ((y - g0).abs() < 0.3 && around(c).iter().all(|&b| b.y < y + 0.2 || (!app.world.solid_at(b, 0.4) && app.world.clear_line(c + Vec3::Y * 0.5, b))))
                .then_some(c)
        });
        let Some(blast) = open else {
            println!("no open ground found");
            return;
        };
        // the spot whose camera (4 m behind, 2.5 m up) sees the most of that ball
        let ball = around(blast);
        let watch = (0..72)
            .map(|k| k as f32 * std::f32::consts::TAU / 72.0)
            .flat_map(|a| [14.0f32, 16.0, 18.0].map(|r| Vec3::new(blast.x + a.cos() * r, g0, blast.z + a.sin() * r)))
            .filter_map(|p| {
                let y = app.world.ground_y(p.x, p.z, g0 + 1.4);
                let feet = Vec3::new(p.x, y, p.z);
                if (y - g0).abs() > 0.3 || app.world.solid_at(feet + Vec3::Y * 1.2, 0.35) {
                    return None;
                }
                let back = (feet - blast).normalize_or_zero();
                let cam = feet + back * 4.0 + Vec3::Y * 2.5;
                if app.world.solid_at(cam, 0.3) {
                    return None;
                }
                let seen = ball.iter().filter(|&&b| app.world.clear_line(cam, b)).count();
                Some((seen, feet))
            })
            .max_by_key(|&(seen, _)| seen)
            .map(|(seen, feet)| {
                println!("watching from a spot that sees {seen} of 24 points round the blast");
                feet
            });
        let Some(watch) = watch else {
            println!("no clear spot to watch from");
            return;
        };
        let d = blast - watch;
        // turned a little away, so the player isn't standing in front of it
        app.player.reset(&mut app.world, watch, d.x.atan2(d.z) + 0.38);
        for _ in 0..90 {
            frame(&mut app, &raw);
            app.run.clock = 200.0;
        }
        let tank = (0..app.world.props.len()).find(|&i| app.world.defs[app.world.props[i].def].explosive && !app.world.props[i].gone).expect("a tank");
        let body = app.world.props[tank].body;
        app.world.physics.world.bodies[body].set_translation(blast, true);
        app.world.physics.world.bodies[body].set_linvel(Vec3::ZERO, true);
        app.world.props[tank].fuse = 0.001;
        let marks = [0.03f32, 0.12, 0.3, 0.55, 0.85, 1.3, 2.0, 3.5];
        let mut t = 0.0f32;
        let mut booms = 0;
        let mut next = 0;
        while next < marks.len() {
            frame(&mut app, &raw);
            app.run.clock = 200.0;
            if booms == 0 && app.world.stats.booms > 0 {
                booms = 1;
                t = 0.0;
            }
            if booms > 0 {
                t += DT;
                if t >= marks[next] {
                    shoot(&app, &format!("boom_{:02}_{:04}ms", next, (marks[next] * 1000.0) as u32), &mut renderer, &mut quality);
                    next += 1;
                }
            }
        }
        println!("boom at ({:.1}, {:.1}, {:.1}) watched from {:.1} m; {} shots", blast.x, blast.y, blast.z, d.length(), shots.len());
        return;
    }

    // the menus first
    frame(&mut app, &raw);
    shoot(&app, "00_warning", &mut renderer, &mut quality);
    app.settings.warning_seen = true;
    app.go(Screen::Title);
    for _ in 0..90 {
        frame(&mut app, &raw);
    }
    shoot(&app, "01_title", &mut renderer, &mut quality);
    // a few feats earned, so the screen shows both kinds of row (taken back off before the run)
    for f in crate::run::FEATS.iter().step_by(3) {
        app.profile.feats.insert(f.name.to_string());
    }
    for (s, name) in [(Screen::Feats, "02_feats"), (Screen::Outfit, "03_outfit"), (Screen::Dailies, "04_dailies"), (Screen::Settings, "05_settings")] {
        app.go(s);
        for _ in 0..20 {
            frame(&mut app, &raw);
        }
        shoot(&app, name, &mut renderer, &mut quality);
    }
    // the last graphics row selected: on a short screen the list scrolls to it
    app.menu.sel = app.menu.count.saturating_sub(1);
    for _ in 0..3 {
        frame(&mut app, &raw);
    }
    shoot(&app, "06_settings_end", &mut renderer, &mut quality);
    app.go(Screen::Title);
    app.profile.feats.clear();
    app.go(Screen::Title);
    app.new_run();

    let routes = !args.iter().any(|a| a == "--no-routes");
    app.rubble_floors = !args.iter().any(|a| a == "--no-rubble");
    let mut brain = Brain::new(seed);
    brain.routes = routes;
    let mut anomalies: Vec<String> = Vec::new();
    let mut csv = String::from(
        "t,sim_ms_avg,sim_ms_max,items,lights,bodies,awake,debris,particles,people,down,cops,px,py,pz,speed,grounded,clock,chaos,stars,effects,screen,player_ms,physics_ms,people_ms,rules_ms,scene_ms,ui_ms,plans,glyphs_new,ui_quads\n",
    );
    let mut sec = Second::default();
    let mut atlas_v = 0u64;
    let mut all_ms: Vec<f32> = Vec::new();
    let mut t = 0.0f32;
    let mut next_row = 1.0f32;
    let mut runs = 1;
    let mut run_summaries: Vec<String> = Vec::new();
    let mut seen_events: HashSet<&'static str> = HashSet::new();
    let mut pending_shots: Vec<(f32, String)> = vec![(1.5, "10_start".into()), (6.0, "11_running".into())];
    let mut periodic = 30.0f32;
    let mut menus_done = false;
    let mut fp_done = false;
    let mut flop_done = false;
    let mut last_pos = app.player.pos;
    let mut stuck_t = 0.0f32;
    let mut max_alt = 0.0f32;
    let mut prev_stats = app.run.stats;
    let (mut thrown, mut aimed, mut dropped, mut lost, mut went_off, mut held_prop) = (0usize, 0usize, 0usize, 0usize, 0usize, None::<usize>);
    // what the bot spent its time on, and how often it got something in its hands
    let mut goal_secs = [0.0f32; 6];
    let (mut grabs, mut was_holding) = (0usize, false);
    // the camera: frames with the eye inside something solid, or with a wall between it and the player
    let (mut play_frames, mut cam_inside, mut cam_blocked) = (0usize, 0usize, 0usize);
    // the sound, rendered offline at 48 kHz exactly as the audio thread would
    let mut synth = Synth::new(48_000.0);
    let mut abuf = vec![0.0f32; 1600];
    let (mut peak, mut clipped, mut samples) = (0.0f32, 0usize, 0usize);
    let mut sec_sq = 0.0f64;
    let mut rms_secs: Vec<f32> = Vec::new();
    let mut meter = bt_engine::audio::Loudness::new();
    let mut least_gain = 1.0f32;
    let mut limited_frames = 0usize;
    let mut audio_frames = 0usize;
    let mut played = [0usize; 4];
    let (mut listener, mut right) = (Vec3::ZERO, Vec3::X);
    let mut near_quiet = 0usize;
    let mut near_total = 0usize;

    while t < secs {
        if app.screen == Screen::Results {
            shoot(&app, &format!("9{runs}_results"), &mut renderer, &mut quality);
            let r = &app.run;
            run_summaries.push(format!(
                "run {runs}: lasted {:.1} s, chaos {}, dollas {}, knockdowns {}, cops down {}, windows {}, panels {}, collapses {}, booms {}, fires {}, stashes {}, busts {}, max stars {}, feats {:?}",
                r.elapsed, r.points, r.dollas(), r.stats.knockdowns, r.stats.cops_down, r.stats.windows, r.stats.panels, r.stats.collapses, r.stats.booms, r.stats.fires, r.stats.stashes, r.stats.busts, r.stats.max_stars, r.feats
            ));
            runs += 1;
            app.new_run();
            let tally = brain.tally;
            let give_ups = std::mem::take(&mut brain.give_ups);
            brain = Brain::new(seed + runs as u64);
            brain.tally = tally;
            brain.give_ups = give_ups;
            brain.routes = routes;
            prev_stats = app.run.stats;
            last_pos = app.player.pos;
        }
        brain.act(&app, &mut raw);
        // scripted moments: first person, a flop, the pause and settings menus
        if !fp_done && app.run.elapsed > 40.0 {
            raw.pressed.push("KeyX".into());
            pending_shots.push((t + 1.0, "30_first_person".into()));
            pending_shots.push((t + 4.0, "31_back_to_third".into()));
            fp_done = true;
        }
        if pending_shots.iter().any(|(_, n)| n == "31_back_to_third")
            && app.player.first_person
            && pending_shots.iter().any(|(at, n)| n == "31_back_to_third" && *at - 0.1 <= t)
        {
            raw.pressed.push("KeyX".into());
        }
        if !flop_done && app.run.elapsed > 25.0 && app.player.grounded {
            raw.pressed.push("KeyQ".into());
            pending_shots.push((t + 0.8, "20_flop".into()));
            flop_done = true;
        }
        let ms = frame(&mut app, &raw);
        sec.sim_ms.push(ms);
        all_ms.push(ms);
        t += DT;
        goal_secs[match brain.goal {
            Goal::Stash(_) => 0,
            Goal::Person(_) => 1,
            Goal::Prop(_) => 2,
            Goal::Throw(_) => 3,
            Goal::Fly => 4,
            Goal::Wander(_) => 5,
        }] += DT;
        let holding = app.player.held.is_some();
        if holding && !was_holding {
            grabs += 1;
        }
        // a release: thrown (left faster than 5 m/s), went off in the hands (a tank: no body left), lost in a fall, or
        // just dropped
        if let (Some(pi), None) = (held_prop, app.player.held) {
            let body = app.world.props.get(pi).and_then(|p| app.world.physics.world.bodies.get(p.body));
            match body.map(|b| b.linvel().length()) {
                None => went_off += 1,
                Some(v) if v > 5.0 => {
                    thrown += 1;
                    if matches!(brain.goal, Goal::Throw(_)) {
                        aimed += 1;
                    }
                }
                _ if app.player.flop.is_some() => lost += 1,
                _ => dropped += 1,
            }
        }
        held_prop = app.player.held;
        was_holding = holding;

        // sound: feed this frame's commands to the synth and render 1/60 s
        for c in app.take_audio() {
            match &c {
                Command::Listener { pos, right: r } => {
                    listener = *pos;
                    right = *r;
                }
                Command::Play { bus, at, gain, .. } => {
                    played[match bus {
                        Bus::Music => 0,
                        Bus::Sfx => 1,
                        Bus::Ambience => 2,
                        Bus::Ui => 3,
                    }] += 1;
                    if let Some(at) = at
                        && at.distance(listener) < 20.0
                    {
                        near_total += 1;
                        if spatial(listener, right, *at).0 * gain < 0.05 {
                            near_quiet += 1;
                        }
                    }
                }
                _ => {}
            }
            synth.handle(c);
        }
        synth.render(&mut abuf);
        meter.push(&abuf);
        audio_frames += 1;
        least_gain = least_gain.min(synth.last_reduction);
        if synth.last_reduction < 0.99 {
            limited_frames += 1;
        }
        for v in &abuf {
            peak = peak.max(v.abs());
            if v.abs() > 1.0 {
                clipped += 1;
            }
            sec_sq += (*v as f64) * (*v as f64);
        }
        samples += abuf.len();
        if samples >= 96_000 {
            rms_secs.push((sec_sq / samples as f64).sqrt() as f32);
            sec_sq = 0.0;
            samples = 0;
        }

        // camera: inside a solid, or a wall between it and the player's head
        if app.screen == Screen::Play {
            play_frames += 1;
            let eye = app.camera.eye;
            let phys = &app.world.physics.world;
            // a ball round the near plane (0.1 m out, 0.13 m to its corners): anything solid in it shows as a cut-open wall
            let inside = phys.intersect_shape(Pose::from_parts(eye, Quat::IDENTITY), &Ball::new(0.13), QueryFilter::only_fixed()).next().is_some();
            let head = app.player.center(&app.world) + Vec3::Y * 0.6;
            let to = eye - head;
            let len = to.length();
            let blocked = len > 0.3 && phys.cast_ray(&Ray::new(head, to / len), len - 0.15, true, QueryFilter::only_fixed()).is_some();
            if inside {
                cam_inside += 1;
                if seen_events.insert("cam_inside") {
                    pending_shots.push((t, "24_camera_inside".into()));
                }
            } else if blocked {
                cam_blocked += 1;
                if seen_events.insert("cam_blocked") {
                    pending_shots.push((t, "25_camera_blocked".into()));
                }
            }
        }

        if !menus_done && app.run.elapsed > 55.0 && app.screen == Screen::Play {
            menus_done = true;
            app.screen = Screen::Pause;
            app.menu = Default::default();
            let r0 = RawInput::default();
            frame(&mut app, &r0);
            shoot(&app, "40_pause", &mut renderer, &mut quality);
            app.go(Screen::Settings);
            for tab in 0..4 {
                app.menu.tab = tab;
                frame(&mut app, &r0);
                shoot(&app, &format!("4{}_settings_tab{tab}", tab + 1), &mut renderer, &mut quality);
            }
            app.screen = Screen::Play;
            app.menu = Default::default();
        }

        // event shots
        let s = &app.run.stats;
        let mut ev = |key: &'static str, cond: bool, delay: f32, name: &str, pending: &mut Vec<(f32, String)>| {
            if cond && seen_events.insert(key) {
                pending.push((t + delay, name.to_string()));
            }
        };
        ev("knock", s.knockdowns > prev_stats.knockdowns, 0.35, "12_first_knockdown", &mut pending_shots);
        ev("window", s.windows > prev_stats.windows, 0.2, "13_first_window", &mut pending_shots);
        ev("collapse", s.collapses > prev_stats.collapses, 1.2, "14_first_collapse", &mut pending_shots);
        ev("stash", s.stashes > prev_stats.stashes, 1.0, "15_first_stash_effect", &mut pending_shots);
        ev("boom", s.booms > prev_stats.booms, 0.15, "16_first_boom", &mut pending_shots);
        ev("fire", s.fires > prev_stats.fires, 1.5, "17_first_fire", &mut pending_shots);
        ev("bust", s.busts > prev_stats.busts, 0.2, "18_first_bust", &mut pending_shots);
        ev("stars3", s.max_stars >= 3, 0.5, "19_three_stars", &mut pending_shots);
        ev("high", app.player.pos.y > 14.0, 0.0, "21_flying_high", &mut pending_shots);
        ev("comedown", app.run.comedown > 0.0, 0.5, "22_comedown", &mut pending_shots);
        ev("overamped", app.run.overamped(), 0.5, "23_overamped", &mut pending_shots);
        prev_stats = app.run.stats;
        if t >= periodic {
            pending_shots.push((t, format!("5{}_t{:03.0}", (periodic / 30.0) as u32, periodic)));
            periodic += 30.0;
        }
        let due: Vec<String> = pending_shots.iter().filter(|(at, _)| *at <= t).map(|(_, n)| n.clone()).collect();
        pending_shots.retain(|(at, _)| *at > t);
        for name in due {
            if app.screen == Screen::Play {
                shoot(&app, &name, &mut renderer, &mut quality);
            }
        }

        // checks
        let p = app.player.pos;
        max_alt = max_alt.max(p.y);
        if !p.is_finite() {
            anomalies.push(format!("t={t:.1}: player position is not finite"));
            break;
        }
        if p.y < -3.0 {
            anomalies.push(format!("t={t:.1}: player fell through the world at {p:?}"));
            app.new_run();
        }
        // (a laced stash folds the player in half and the OBJECT trip turns him into a lamp: held still on purpose)
        let held_still = {
            let m = app.run.mods();
            m.folded || m.object
        };
        if app.screen == Screen::Play && app.player.flop.is_none() && raw.held.contains("KeyW") && brain.goal != Goal::Fly && !held_still {
            if p.distance(last_pos) < 0.02 {
                stuck_t += DT;
                if stuck_t > 4.0 {
                    // what it was pushing on: how far the goal is, who it is, whether the feet were on something
                    let gap = brain.target(&app).map(|g| format!("{:.1} m away", Vec3::new(g.x - p.x, 0.0, g.z - p.z).length())).unwrap_or_default();
                    let who = match brain.goal {
                        Goal::Person(i) => {
                            app.people.list.get(i).map(|q| format!(" ({:?}, {:?}, {:.1} m up)", q.role, q.mode, q.pos.y - p.y)).unwrap_or_default()
                        }
                        _ => String::new(),
                    };
                    // and what the body is pressed against (a slightly fat capsule): town, props, rubble, walls
                    let touching = touching(&app, p);
                    anomalies.push(format!(
                        "t={t:.1}: player stuck 4 s at ({:.1}, {:.1}, {:.1}) going for {:?}{who} {gap}, grounded {}, holding {}; touching {}",
                        p.x,
                        p.y,
                        p.z,
                        brain.goal,
                        app.player.grounded,
                        app.player.held.is_some(),
                        touching.join(", ")
                    ));
                    stuck_t = -20.0;
                }
            } else {
                stuck_t = stuck_t.min(0.0);
            }
        }
        last_pos = p;
        if ms > 33.0 {
            anomalies.push(format!("t={t:.1}: slow frame {ms:.1} ms"));
        }
        for (i, q) in app.people.list.iter().enumerate() {
            if !q.gone && (q.pos.y < -3.0 || !q.pos.is_finite()) {
                anomalies.push(format!("t={t:.1}: person {i} fell through the world at {:?}", q.pos));
            }
        }
        if t >= next_row {
            next_row += 1.0;
            let frames = sec.sim_ms.len().max(1) as f64;
            let pf = std::mem::take(&mut app.prof);
            let avg = sec.sim_ms.iter().sum::<f32>() / sec.sim_ms.len().max(1) as f32;
            let max = sec.sim_ms.iter().cloned().fold(0.0, f32::max);
            sec.sim_ms.clear();
            let bodies = app.world.physics.world.bodies.len();
            let awake = app.world.physics.world.bodies.iter().filter(|(_, b)| b.is_dynamic() && !b.is_sleeping()).count();
            let people = app.people.list.iter().filter(|q| !q.gone).count();
            let down = app.people.list.iter().filter(|q| !q.gone && q.down.is_some()).count();
            let cops = app.people.list.iter().filter(|q| !q.gone && q.role == Role::Cop).count();
            let far = app.world.props.iter().filter(|q| !q.gone).map(|q| app.world.physics.pose(q.body).0).filter(|v| v.y > 150.0 || !v.is_finite()).count();
            if far > 0 {
                anomalies.push(format!("t={t:.1}: {far} props flung above 150 m"));
            }
            let _ = writeln!(
                csv,
                "{t:.0},{avg:.2},{max:.2},{},{},{bodies},{awake},{},{},{people},{down},{cops},{:.1},{:.1},{:.1},{:.1},{},{:.1},{},{},{},{:?},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{}",
                app.items.len(),
                app.lights.len(),
                app.world.debris.len(),
                app.world.particles.len(),
                p.x,
                p.y,
                p.z,
                Vec3::new(app.player.vel.x, 0.0, app.player.vel.z).length(),
                app.player.grounded as u8,
                app.run.clock,
                app.run.points,
                app.run.stars(),
                app.run.effects.len(),
                app.screen,
                pf.player / frames,
                pf.physics / frames,
                pf.people / frames,
                (pf.tick - pf.player - pf.physics - pf.people) / frames,
                pf.scene / frames,
                pf.ui / frames,
                std::mem::take(&mut app.people.plans),
                {
                    let v = app.ui.as_ref().map_or(0, |u| u.atlas().1);
                    let n = v - atlas_v;
                    atlas_v = v;
                    n
                },
                app.ui.as_ref().map_or(0, |u| u.verts.len() / 6)
            );
        }
    }
    let r = &app.run;
    run_summaries.push(format!(
        "run {runs} (cut off at the time limit): {:.1} s in, clock {:.1}, chaos {}, knockdowns {}, cops down {}, windows {}, panels {}, collapses {}, booms {}, fires {}, stashes {}, busts {}, max stars {}, feats {:?}",
        r.elapsed, r.clock, r.points, r.stats.knockdowns, r.stats.cops_down, r.stats.windows, r.stats.panels, r.stats.collapses, r.stats.booms, r.stats.fires, r.stats.stashes, r.stats.busts, r.stats.max_stars, r.feats
    ));
    let _ = std::fs::write(out.join("metrics.csv"), &csv);
    all_ms.sort_by(|a, b| a.total_cmp(b));
    let pct = |q: f32| all_ms.get(((all_ms.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(0.0);
    let mut report = String::new();
    let _ = writeln!(report, "Bot playthrough: seed {seed}, {secs:.0} s of game time, {w}x{h}");
    let _ = writeln!(report, "world build {build_ms:.0} ms");
    let _ = writeln!(
        report,
        "frame (simulation + scene + interface, no GPU): median {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms over {} frames",
        pct(0.5),
        pct(0.95),
        pct(0.99),
        pct(1.0),
        all_ms.len()
    );
    if !shots.is_empty() {
        let avg = shots.iter().map(|s| s.1).sum::<f32>() / shots.len() as f32;
        let _ = writeln!(report, "screenshots: {} (render+readback {:.0} ms each on this machine's software GPU)", shots.len(), avg);
    }
    if let Some(total) = drawn.first().map(|d| d.total) {
        let mean = |k: usize| drawn.iter().map(|d| d.passes[k] as f32).sum::<f32>() / drawn.len() as f32;
        let share = |k: usize| 100.0 * mean(k) / total.max(1) as f32;
        let _ = writeln!(
            report,
            "scenery drawn per shot, of {total} pieces: camera {:.0} ({:.0}%), sun's shadow map {:.0} ({:.0}%), mirror {:.0} ({:.0}%); {:.0} draw calls and {:.2} M triangles a frame ({:.2} M of them the scenery's)",
            mean(0),
            share(0),
            mean(1),
            share(1),
            mean(2),
            share(2),
            drawn.iter().map(|d| d.calls as f32).sum::<f32>() / drawn.len() as f32,
            drawn.iter().map(|d| (d.tris[0] + d.tris[1]) as f32).sum::<f32>() / drawn.len() as f32 / 1e6,
            drawn.iter().map(|d| d.tris[0] as f32).sum::<f32>() / drawn.len() as f32 / 1e6
        );
    }
    let tl = brain.tally;
    let _ = writeln!(
        report,
        "highest point reached: {max_alt:.1} m; grabs: {grabs}, thrown {thrown} ({aimed} aimed at walls), lost in a fall {lost}, went off in the hands {went_off}, dropped {dropped}; floored by roofs or rubble {}",
        app.floored_by_rubble
    );
    let _ = writeln!(
        report,
        "bot routes: {} planned on the nav grid ({} found none); on a route {:.0}% of its walking; goals given up as stuck: {}",
        tl.plans,
        tl.plan_fails,
        100.0 * tl.path_frames as f32 / tl.walk_frames.max(1) as f32,
        tl.gave_up
    );
    for (kind, gap, touch) in &brain.give_ups {
        let _ = writeln!(report, "  gave up on a {kind} {gap:.1} m off; pressed against {}", touch.join(", "));
    }
    let _ = writeln!(
        report,
        "time on goals: stash {:.0} s, person {:.0} s, prop {:.0} s, throw {:.0} s, fly {:.0} s, wander {:.0} s",
        goal_secs[0], goal_secs[1], goal_secs[2], goal_secs[3], goal_secs[4], goal_secs[5]
    );
    let _ = writeln!(
        report,
        "camera ({play_frames} frames in play, both views): near plane inside something solid {cam_inside} ({:.2}%), a wall between it and the player {cam_blocked} ({:.2}%)",
        100.0 * cam_inside as f32 / play_frames.max(1) as f32,
        100.0 * cam_blocked as f32 / play_frames.max(1) as f32
    );
    rms_secs.sort_by(|a, b| a.total_cmp(b));
    let _ = writeln!(
        report,
        "sound (offline synth, 48 kHz): integrated loudness {:.1} LUFS (BS.1770), loudest 3 s {:.1} LUFS; peak {peak:.3} ({:.1} dBFS), samples over 1.0: {clipped}; limiter acting in {:.1}% of frames, deepest {:.1} dB; loudness per second (RMS) median {:.3}, max {:.3}; sounds played: music {}, sfx {}, ambience {}, ui {}; within 20 m but under 5% gain: {near_quiet} of {near_total}",
        meter.integrated(),
        meter.short_term_max(),
        20.0 * peak.max(1e-6).log10(),
        100.0 * limited_frames as f32 / audio_frames.max(1) as f32,
        20.0 * least_gain.max(1e-6).log10(),
        rms_secs.get(rms_secs.len() / 2).copied().unwrap_or(0.0),
        rms_secs.last().copied().unwrap_or(0.0),
        played[0],
        played[1],
        played[2],
        played[3]
    );
    for s in &run_summaries {
        let _ = writeln!(report, "{s}");
    }
    let _ = writeln!(report, "anomalies: {}", anomalies.len());
    let mut counted: Vec<(String, usize)> = Vec::new();
    for a in &anomalies {
        let key = a.split_once(": ").map(|x| x.1).unwrap_or(a).split(" at ").next().unwrap_or("").to_string();
        // numbers become N, so "stuck 4 s" and "slow frame 12.3 ms" group by kind
        let mut k = String::new();
        let mut in_num = false;
        for c in key.chars() {
            if c.is_ascii_digit() || (in_num && c == '.') {
                if !in_num {
                    k.push('N');
                }
                in_num = true;
            } else {
                in_num = false;
                k.push(c);
            }
        }
        let key = k;
        match counted.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counted.push((key, 1)),
        }
    }
    for (k, n) in &counted {
        let _ = writeln!(report, "  {n}× {k}");
    }
    for a in anomalies.iter().take(40) {
        let _ = writeln!(report, "  - {a}");
    }
    let _ = std::fs::write(out.join("report.txt"), &report);
    print!("{report}");
}
