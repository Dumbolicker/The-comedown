//! The review bot: plays the real game headlessly through the same input path as a person (keys and mouse
//! movement), screenshots the moments worth looking at, and records per-second metrics and anything that looks
//! wrong (falling through the world, getting stuck, NaNs, slow ticks, things flung into orbit).
//!
//! `borrowed_time --bot <out-dir> [--secs 240] [--size 1280x720] [--seed 7] [--no-render]`

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use bt_engine::audio::{Bus, Command, Synth, spatial};
use bt_engine::destruct::State;
use bt_engine::physics::{DT, Quat, Vec3};
use bt_engine::render::Renderer;
use rapier3d::prelude::{Ball, Pose, QueryFilter, Ray};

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

struct Brain {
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
    throws: usize,
}

impl Brain {
    fn new(seed: u64) -> Self {
        Brain {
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
            throws: 0,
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
        if let Some(held) = app.player.held {
            // carry it to the nearest condemned structure that still stands, and throw
            let _ = held;
            let s = app
                .world
                .structures
                .iter()
                .enumerate()
                .filter(|(i, s)| s.condemned && !s.collapsed && !self.banned(Goal::Throw(*i)))
                .min_by(|a, b| a.1.center.distance(me).total_cmp(&b.1.center.distance(me)));
            if let Some((i, _)) = s {
                self.goal = Goal::Throw(i);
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
                    yaw_to = Some(d.x.atan2(d.z));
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
                            let yaw_err = crate::game::wrap_angle(d.x.atan2(d.z) - app.player.look_yaw).abs();
                            if yaw_err < 0.06 && (self.pitch_goal - app.player.look_pitch).abs() < 0.06 {
                                self.taps.push("Mouse0");
                                self.throws += 1;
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
    };

    let t_build = bt_engine::clock::now();
    let mut app = App::new(Box::new(MemStore::default()), false, false, seed);
    let build_ms = (bt_engine::clock::now() - t_build) * 1000.0;
    let mut raw = RawInput::default();
    let frame = |app: &mut App, raw: &RawInput| {
        let t0 = bt_engine::clock::now();
        app.update(raw, DT, w, h, 1.0);
        ((bt_engine::clock::now() - t0) * 1000.0) as f32
    };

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
    for (s, name) in [(Screen::Feats, "02_feats"), (Screen::Outfit, "03_outfit"), (Screen::Dailies, "04_dailies")] {
        app.go(s);
        for _ in 0..20 {
            frame(&mut app, &raw);
        }
        shoot(&app, name, &mut renderer, &mut quality);
    }
    app.profile.feats.clear();
    app.go(Screen::Title);
    app.new_run();

    let mut brain = Brain::new(seed);
    let mut anomalies: Vec<String> = Vec::new();
    let mut csv = String::from(
        "t,sim_ms_avg,sim_ms_max,items,lights,bodies,awake,debris,particles,people,down,cops,px,py,pz,speed,grounded,clock,chaos,stars,effects,screen\n",
    );
    let mut sec = Second::default();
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
    let mut prev_stats = app.run.stats.clone();
    let mut throws = 0usize;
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
            brain = Brain::new(seed + runs as u64);
            prev_stats = app.run.stats.clone();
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
        throws = brain.throws;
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
        if app.screen == Screen::Play && !app.player.first_person {
            play_frames += 1;
            let eye = app.camera.eye;
            let phys = &app.world.physics.world;
            let inside = phys.intersect_shape(Pose::from_parts(eye, Quat::IDENTITY), &Ball::new(0.1), QueryFilter::only_fixed()).next().is_some();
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
        prev_stats = app.run.stats.clone();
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
        if app.screen == Screen::Play && app.player.flop.is_none() && raw.held.contains("KeyW") && brain.goal != Goal::Fly {
            if p.distance(last_pos) < 0.02 {
                stuck_t += DT;
                if stuck_t > 4.0 {
                    anomalies.push(format!("t={t:.1}: player stuck 4 s at ({:.1}, {:.1}, {:.1}) going for {:?}", p.x, p.y, p.z, brain.goal));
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
                "{t:.0},{avg:.2},{max:.2},{},{},{bodies},{awake},{},{},{people},{down},{cops},{:.1},{:.1},{:.1},{:.1},{},{:.1},{},{},{},{:?}",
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
                app.screen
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
    let _ = writeln!(report, "highest point reached: {max_alt:.1} m; grabs: {grabs}; aimed throws: {throws}");
    let _ = writeln!(
        report,
        "time on goals: stash {:.0} s, person {:.0} s, prop {:.0} s, throw {:.0} s, fly {:.0} s, wander {:.0} s",
        goal_secs[0], goal_secs[1], goal_secs[2], goal_secs[3], goal_secs[4], goal_secs[5]
    );
    let _ = writeln!(
        report,
        "camera (third person, {play_frames} frames): eye inside something solid {cam_inside} ({:.2}%), a wall between it and the player {cam_blocked} ({:.2}%)",
        100.0 * cam_inside as f32 / play_frames.max(1) as f32,
        100.0 * cam_blocked as f32 / play_frames.max(1) as f32
    );
    rms_secs.sort_by(|a, b| a.total_cmp(b));
    let _ = writeln!(
        report,
        "sound (offline synth, 48 kHz): peak {peak:.3}, samples over 1.0: {clipped}; loudness per second (RMS) median {:.3}, max {:.3}; sounds played: music {}, sfx {}, ambience {}, ui {}; within 20 m but under 5% gain: {near_quiet} of {near_total}",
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
        let key: String = key.chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect();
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
