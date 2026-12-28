//! The game: screens, the fixed 60 Hz loop, world/people/player events turned into chaos, heat and sound, the
//! camera, the look of each effect, and the frame the renderer draws. Platforms feed it input and present its frame.

use std::f32::consts::{PI, TAU};

use bt_engine::audio::{Command, Volumes};
use bt_engine::physics::{DT, Mat4, Quat, Vec3};
use bt_engine::render::{Camera, DrawItem, Frame, Lighting, Pattern, PointLight, PostFx, Quality, Renderer, Shape};
use bt_engine::ui::Ui;

use crate::input::{Controls, MenuNav, RawInput, StickRepeat, TouchPad, controls, menu_nav, pad};
use crate::menu::{self, MenuState};
use crate::people::{LINES_WORRY, Mode, People, Role};
use crate::player::{self, Player};
use crate::props::PropKind;
use crate::run::{self, Fx, Run, SUBS, Stash, cops_for};
use crate::save::{PROFILE_KEY, Profile, SETTINGS_KEY, Store, load_json, save_json};
use crate::settings::{Governor, Settings};
use crate::sound::Sfx;
use crate::town::{StructKind, rgb};
use crate::world::{Ev, Owner, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Warning,
    Title,
    Play,
    Pause,
    Settings,
    Results,
    Feats,
    Outfit,
    Dailies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Keyboard,
    Pad,
    Touch,
}

/// People out walking, shared out by how busy each block's sidewalks are.
pub const WALKERS: usize = 44;

/// Where the frame's time went, ms, summed since the last `take` (the review bot reads it once a second).
#[derive(Clone, Copy, Default, Debug)]
pub struct Prof {
    pub player: f64,
    pub physics: f64,
    pub people: f64,
    /// the whole fixed tick, including the three above
    pub tick: f64,
    pub scene: f64,
    pub ui: f64,
}

/// A bystander phoning it in: when the timer runs out the heat lands, unless they get knocked down first.
#[derive(Clone, Copy, Debug)]
pub struct Call {
    pub witness: usize,
    pub t: f32,
    pub heat: f32,
}

/// How high (m above the ground) and how long (s) someone has to fly before the drone goes up.
pub const DRONE_HEIGHT: f32 = 6.0;
pub const DRONE_AFTER: f32 = 2.5;
/// Seconds a bystander spends on the phone before the call counts.
pub const CALL_SECS: f32 = 2.5;
/// Heat a knockdown adds: seen by a cop, phoned in by a bystander, or nobody saw.
pub const HEAT_COP_SAW: f32 = 0.45;
pub const HEAT_CALLED_IN: f32 = 0.4;
pub const HEAT_UNSEEN: f32 = 0.1;

pub const LINES_CALL: [&str; 6] =
    ["Yeah, police? Hi.", "I'm calling the cops!", "911? There's a maniac on Main.", "I'm filming this!", "Somebody stop that guy!", "Officer! OFFICER!"];

/// What a renderer was last given (see `App::sync_renderer`).
#[derive(Clone, Copy, Debug, Default)]
pub struct RenderSync {
    meshes: bool,
    statics: u64,
    quality: Option<Quality>,
}

/// What the platform should do after a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Requests {
    pub pointer_lock: bool,
    pub fullscreen: Option<bool>,
    pub quit: bool,
}

/// Seconds a tutorial step waits for the player before moving on anyway.
pub const TUT_PATIENCE: f32 = 15.0;
/// How far the third-person camera keeps from walls and props, m (a swept ball this size).
const CAM_MARGIN: f32 = 0.2;
/// The clear ball any camera needs round it: the near plane is 0.1 m out and reaches 0.13 m to its corners at 16:9.
const CAM_CLEAR: f32 = 0.15;
/// Extra gain on touch devices: +5 dB, from the home-platform loudness target (-24 +/-2 LKFS) to the portable one
/// (-18 +/-2), per ITU-R BS.2434.
pub const PHONE_TRIM: f32 = 1.778;
pub const TUTORIAL: [&str; 7] = [
    "Move with WASD (left stick, or the left of the screen)",
    "Jump with Space. Press it again in the air to double jump",
    "Hold Space in the air to fly",
    "Find a stash: follow the arrows at the edge of the screen",
    "Click or F to tackle",
    "E grabs things; click throws them",
    "Chaos and stashes keep the clock going. Don't let it reach zero.",
];

pub struct App {
    pub settings: Settings,
    pub profile: Profile,
    pub store: Box<dyn Store>,
    pub world: World,
    pub people: People,
    pub player: Player,
    pub run: Run,
    pub screen: Screen,
    pub back_to: Screen,
    /// The interface: draw list, font and glyph atlas. Lent out with `Option::take` while the HUD or a menu draws
    /// (they read the rest of the app), so it is never None between frames. (`mem::take` on a bare `Ui` built a
    /// fresh one each frame to leave behind: the font parsed again and a 1 MB atlas allocated, about 0.5 ms.)
    pub ui: Option<Ui>,
    pub touch: TouchPad,
    pub governor: Governor,
    pub sfx: Sfx,
    pub time: f32,
    acc: f32,
    latched: Controls,
    pub items: Vec<DrawItem>,
    pub lights: Vec<PointLight>,
    /// What pushes the grass aside this frame (the player, people, props): position and radius.
    pub pushers: Vec<(Vec3, f32)>,
    /// A fixed camera (eye, target) in place of the game's own, for the review bot's showcase shots.
    pub camera_override: Option<(Vec3, Vec3)>,
    /// The renderer draws in high dynamic range, so bloom, light shafts and reflections are on offer.
    pub hdr: bool,
    pub camera: Camera,
    pub post: PostFx,
    pub lighting: Lighting,
    pub cam_eye: Vec3,
    pub trauma: f32,
    pub menu: MenuState,
    pub seed: u64,
    pub tutorial: Option<usize>,
    tut_progress: f32,
    /// Seconds on the current tutorial step (it moves on by itself after `TUT_PATIENCE`).
    tut_t: f32,
    /// Tutorial steps the player has already shown they can do (bit per step), so the hint skips them.
    tut_done: u8,
    pub deposit: u32,
    pub new_feats: Vec<String>,
    pub requests: Requests,
    pub device: Device,
    seen_t: f32,
    pub seen: bool,
    siren_t: f32,
    drone_t: f32,
    /// Seconds the player has been flying more than `DRONE_HEIGHT` up; the drone goes up past `DRONE_AFTER`.
    high_t: f32,
    crackle_t: f32,
    heartbeat_t: f32,
    pub web: bool,
    pub touch_device: bool,
    pub prof: Prof,
    /// A falling roof or hard rubble floors the player (on by default; the review bot can switch it off to compare).
    pub rubble_floors: bool,
    /// Times that happened (a review counter).
    pub floored_by_rubble: u32,
    settings_dirty: f32,
    pub view_proj: Mat4,
    pub screen_px: (f32, f32),
    stick: StickRepeat,
    pub inside: Option<usize>,
    pub fps: f32,
    pub prompt: Option<String>,
    pub hide_hud: bool,
    music_on: bool,
    last_volumes: Option<Volumes>,
    flash: f32,
    flash_color: [f32; 3],
    title_t: f32,
    pub quality_override: Option<Quality>,
    /// Goes up whenever the town is rebuilt, so the renderer re-uploads the static scenery.
    pub statics_version: u64,
    worry_t: f32,
    /// Bystanders on the phone to the police about something they saw.
    pub calls: Vec<Call>,
    was_comedown: bool,
}

impl App {
    pub fn new(store: Box<dyn Store>, touch_device: bool, web: bool, seed: u64) -> App {
        let settings: Settings = if store.load(SETTINGS_KEY).is_some() {
            load_json::<Settings>(store.as_ref(), SETTINGS_KEY).sanitized()
        } else {
            Settings::for_device(touch_device, web)
        };
        let profile: Profile = load_json(store.as_ref(), PROFILE_KEY);
        let mut world = World::new(seed);
        let people = People::new(&mut world, seed, WALKERS);
        let spawn = world.town.spawn;
        let yaw = world.town.spawn_yaw;
        let player = Player::new(&mut world, spawn, yaw, &profile.outfit);
        let mut touch = TouchPad::default();
        touch.enabled = touch_device;
        let screen = if settings.warning_seen { Screen::Title } else { Screen::Warning };
        let cam_eye = spawn + Vec3::new(0.0, 3.0, -5.0);
        App {
            settings,
            profile,
            store,
            world,
            people,
            player,
            run: Run::new(seed, 0),
            screen,
            back_to: Screen::Title,
            ui: Some(Ui::new()),
            touch,
            governor: Governor::default(),
            sfx: Sfx::default(),
            time: 0.0,
            acc: 0.0,
            latched: Controls::default(),
            items: Vec::with_capacity(4096),
            lights: Vec::new(),
            camera: Camera { eye: cam_eye, target: spawn, fov_y: 70f32.to_radians() },
            post: PostFx::default(),
            lighting: Lighting::default(),
            cam_eye,
            trauma: 0.0,
            menu: MenuState::default(),
            seed,
            tutorial: None,
            tut_progress: 0.0,
            tut_t: 0.0,
            tut_done: 0,
            deposit: 0,
            new_feats: Vec::new(),
            requests: Requests::default(),
            device: if touch_device { Device::Touch } else { Device::Keyboard },
            seen_t: 0.0,
            seen: false,
            siren_t: 0.0,
            drone_t: 0.0,
            high_t: 0.0,
            crackle_t: 0.0,
            heartbeat_t: 0.0,
            web,
            touch_device,
            prof: Prof::default(),
            rubble_floors: true,
            floored_by_rubble: 0,
            settings_dirty: 0.0,
            view_proj: Mat4::IDENTITY,
            screen_px: (1280.0, 720.0),
            stick: StickRepeat::default(),
            inside: None,
            fps: 60.0,
            prompt: None,
            hide_hud: false,
            music_on: false,
            last_volumes: None,
            flash: 0.0,
            flash_color: [1.0; 3],
            title_t: 0.0,
            quality_override: None,
            statics_version: 1,
            worry_t: 0.0,
            calls: Vec::new(),
            was_comedown: false,
            pushers: Vec::new(),
            camera_override: None,
            hdr: true,
        }
    }

    /// The renderer quality the settings and the resolution governor want.
    pub fn quality(&self) -> Quality {
        self.quality_override.unwrap_or_else(|| self.settings.quality(self.governor.scale))
    }

    pub fn save_settings(&mut self) {
        let _ = save_json(self.store.as_mut(), SETTINGS_KEY, &self.settings);
    }

    pub fn save_profile(&mut self) {
        let _ = save_json(self.store.as_mut(), PROFILE_KEY, &self.profile);
    }

    pub fn settings_changed(&mut self) {
        self.settings_dirty = 0.6;
    }

    /// A fresh run in a fresh town (the old one is rebuilt so the condemned buildings stand again).
    pub fn new_run(&mut self) {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let town_seed = self.seed % 1000;
        self.world = World::new(town_seed);
        self.statics_version += 1;
        self.people = People::new(&mut self.world, self.seed, WALKERS);
        let spawn = self.world.town.spawn;
        let yaw = self.world.town.spawn_yaw;
        self.player = Player::new(&mut self.world, spawn, yaw, &self.profile.outfit);
        let bank = self.profile.chrome.min(run::BANK_OUT);
        self.profile.chrome -= bank;
        self.run = Run::new(self.seed, bank);
        if bank > 0 {
            self.run.toast("CHROME BANK", &format!("Ð{bank} carried in from last time"), 0xc0d8e8);
        }
        let spots = self.world.town.spots.clone();
        let p = self.player.pos;
        while self.run.stashes.len() < run::LIVE_STASHES {
            if self.run.spawn_stash(&spots, p, false).is_none() {
                break;
            }
        }
        self.calls.clear();
        self.high_t = 0.0;
        // the tutorial picks up where the last run left it
        self.tutorial = if self.profile.tutorial_done { None } else { Some(self.profile.tutorial_step.min(TUTORIAL.len() - 1)) };
        self.tut_progress = 0.0;
        self.tut_t = 0.0;
        self.tut_done = self.profile.tutorial_seen;
        self.acc = 0.0;
        self.trauma = 0.0;
        self.new_feats.clear();
        self.screen = Screen::Play;
        self.cam_eye = spawn - self.player.forward() * 4.0 + Vec3::Y * 2.5;
        self.save_profile();
    }

    fn end_run(&mut self) {
        let today = bt_engine::clock::today();
        let before: Vec<String> = self.profile.feats.iter().cloned().collect();
        self.deposit = self.run.finish(&mut self.profile, today);
        self.new_feats = self.run.feats.iter().map(|s| s.to_string()).filter(|f| !before.contains(f)).collect();
        if self.player.flop.is_some() {
            self.player.get_up(&mut self.world);
        }
        self.save_profile();
        self.screen = Screen::Results;
        self.menu = self.menu.fresh();
        self.sfx.comedown();
    }

    /// One displayed frame: input, the fixed-step simulation, the scene, the interface and the sound commands.
    /// `w`, `h`: the surface in physical pixels; `dpr`: physical pixels per logical pixel.
    pub fn update(&mut self, raw: &RawInput, dt: f32, w: u32, h: u32, dpr: f32) {
        // smoothed over about half a second of real time, however few frames that is (and before the clamp below,
        // so a 3 fps machine reads 3)
        let real = dt.max(1e-3);
        self.fps += (1.0 / real - self.fps) * (1.0 - (-real / 0.5).exp());
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        let lw = w as f32 / dpr;
        let lh = h as f32 / dpr;
        self.screen_px = (lw, lh);
        self.touch.feed(&raw.touches, lw, lh, self.screen == Screen::Play);
        let mut nav = menu_nav(raw, &self.touch);
        let stick = self.stick.update(&raw.pad, dt);
        nav.up |= stick & pad::UP != 0;
        nav.down |= stick & pad::DOWN != 0;
        nav.left |= stick & pad::LEFT != 0;
        nav.right |= stick & pad::RIGHT != 0;
        let ctl = controls(raw, &self.settings.bindings, &self.touch, self.settings.look_speed, self.settings.invert_y, dt);
        // which device spoke last (for prompts and the touch buttons)
        if !raw.touches.is_empty() {
            self.device = Device::Touch;
            self.touch.enabled = true;
        } else if raw.pad.pressed != 0 || raw.pad.lx.abs() > 0.4 || raw.pad.ly.abs() > 0.4 {
            self.device = Device::Pad;
        } else if !raw.pressed.is_empty() || raw.mouse_delta.0.abs() + raw.mouse_delta.1.abs() > 2.0 {
            self.device = Device::Keyboard;
        }
        self.requests = Requests { pointer_lock: self.screen == Screen::Play && self.device == Device::Keyboard, ..Default::default() };

        match self.screen {
            Screen::Play => {
                if ctl.pause {
                    self.screen = Screen::Pause;
                    self.menu = self.menu.fresh();
                    self.sfx.ui_back();
                } else if ctl.restart {
                    self.new_run();
                } else {
                    self.play(dt, &ctl);
                }
            }
            Screen::Title => {
                self.title_t += dt;
            }
            _ => {}
        }
        if self.settings_dirty > 0.0 {
            self.settings_dirty -= dt;
            if self.settings_dirty <= 0.0 {
                self.save_settings();
            }
        }
        // a gentle break reminder every hour of play
        if self.screen == Screen::Play {
            self.profile.since_break += dt;
            if self.settings.break_reminder && self.profile.since_break > 3600.0 {
                self.profile.since_break = 0.0;
                self.run.toast("You've played for an hour", "Stretch, drink some water, look at something far away.", 0x9ad0ff);
            }
        }
        let t0 = bt_engine::clock::now();
        self.scene(dt);
        self.audio_frame();
        let t1 = bt_engine::clock::now();
        self.prof.scene += (t1 - t0) * 1000.0;
        // interface
        let mut ui = self.ui.take().unwrap_or_default();
        ui.begin(w, h, dpr * self.settings.ui_scale);
        match self.screen {
            Screen::Play => {
                if !self.hide_hud {
                    let _ = crate::hud::draw(&mut ui, self);
                }
            }
            _ => menu::draw(&mut ui, self, &nav),
        }
        self.ui = Some(ui);
        self.prof.ui += (bt_engine::clock::now() - t1) * 1000.0;
    }

    fn play(&mut self, dt: f32, ctl: &Controls) {
        // look is applied every frame for a responsive camera; the rest waits for the next fixed tick
        self.player.look_yaw -= ctl.look.0;
        self.player.look_pitch = (self.player.look_pitch + ctl.look.1).clamp(-1.35, 1.2);
        let l = &mut self.latched;
        l.mv = ctl.mv;
        l.jump = ctl.jump;
        l.sprint = ctl.sprint;
        l.jump_pressed |= ctl.jump_pressed;
        l.tackle |= ctl.tackle;
        l.grab |= ctl.grab;
        l.flop |= ctl.flop;
        l.holler |= ctl.holler;
        l.camera |= ctl.camera;
        l.zoom += ctl.zoom;
        self.acc += dt;
        let mut steps = 0;
        while self.acc >= DT && steps < 4 {
            let c = self.latched;
            let t0 = bt_engine::clock::now();
            self.tick(&c);
            self.prof.tick += (bt_engine::clock::now() - t0) * 1000.0;
            let l = &mut self.latched;
            l.jump_pressed = false;
            l.tackle = false;
            l.grab = false;
            l.flop = false;
            l.holler = false;
            l.camera = false;
            l.zoom = 0.0;
            self.acc -= DT;
            steps += 1;
            if self.screen != Screen::Play {
                break;
            }
        }
        if steps == 4 {
            self.acc = 0.0;
        }
    }

    /// One fixed 1/60 s tick of the whole game.
    pub fn tick(&mut self, c: &Controls) {
        self.world.begin_tick();
        self.people.begin_tick();
        let mut mods = self.run.mods();
        mods.assist = self.settings.aim_assist;
        let ws = self.run.world_scale();
        let ps = if self.run.comedown > 0.0 { 0.8 } else { 1.0 };
        self.sfx.voice = if mods.gravity < 0.5 { 1.8 } else { 1.0 };
        if mods.jugg {
            self.people.bust_immune = self.people.bust_immune.max(0.2);
        }
        let t0 = bt_engine::clock::now();
        self.player.update(&mut self.world, &mut self.people, c, DT * ps, &mods);
        let t1 = bt_engine::clock::now();
        self.prof.player += (t1 - t0) * 1000.0;
        let mut movers = Vec::with_capacity(48);
        movers.push(self.player.pos);
        for p in &self.people.list {
            if !p.gone && p.down.is_none() && p.pos.distance_squared(self.player.pos) < 70.0 * 70.0 {
                movers.push(p.pos);
            }
        }
        self.world.step(ws, &movers);
        let t2 = bt_engine::clock::now();
        self.prof.physics += (t2 - t1) * 1000.0;
        let ground = self.world.ground_y(self.player.pos.x, self.player.pos.z, self.player.pos.y + 0.5);
        let high = self.player.airborne() && self.player.pos.y - ground > 3.0;
        self.people.target = self.player.center(&self.world) - Vec3::Y * 1.0;
        self.people.target_vel = self.player.vel;
        self.people.target_hidden = mods.object;
        self.people.target_airborne = high;
        let cam = self.cam_eye;
        self.people.cam_look = (self.camera.target - self.camera.eye).normalize_or_zero();
        self.people.update(&mut self.world, DT * ws, cam);
        let t3 = bt_engine::clock::now();
        self.prof.people += (t3 - t2) * 1000.0;
        // a blast in the open throws the player too, unless they're a juggernaut or hiding as an object
        if self.player.flop.is_none() && !mods.jugg && !mods.object {
            let chest = self.player.pos + Vec3::Y * 1.2;
            let push =
                self.world.blasts.iter().filter_map(|&(at, r, pw)| self.world.blast_push(at, r, pw, chest)).max_by(|a, b| a.length().total_cmp(&b.length()));
            if let Some(v) = push {
                self.player.start_flop(&mut self.world, self.player.vel + v, true);
            }
        }
        // and so does a roof coming down on them, or rubble coming down hard: the same hits floor people. (Props
        // don't count: one the player threw or tackled bouncing back would floor him for his own move.)
        if self.rubble_floors && self.player.flop.is_none() && !mods.jugg && !mods.object {
            let w = &self.world;
            let hit = w
                .body_hits
                .iter()
                .filter(|h| h.who == Owner::Player && h.prop.is_none())
                .filter_map(|h| {
                    let roof = h.by_body.is_some_and(|b| w.structures.iter().any(|s| s.load.as_ref().is_some_and(|l| l.body == b)));
                    let dv = h.impulse / 75.0;
                    (roof || dv > 2.5).then(|| {
                        let away = Vec3::new(self.player.pos.x - h.pos.x, 0.0, self.player.pos.z - h.pos.z).normalize_or_zero();
                        let along = Vec3::new(h.vel.x, 0.0, h.vel.z) * 0.3;
                        away * dv.clamp(2.5, 7.0) + along + Vec3::Y * 1.5
                    })
                })
                .max_by(|a, b| a.length().total_cmp(&b.length()));
            if let Some(v) = hit {
                self.player.start_flop(&mut self.world, v, false);
                self.floored_by_rubble += 1;
            }
        }
        self.events(&mods);
        self.update_calls();
        // stashes
        if self.player.flop.is_none()
            && !mods.object
            && let Some(s) = self.run.collect(self.player.pos)
        {
            self.took(s);
        }
        // heat: are cops looking?
        self.seen_t -= DT;
        if self.seen_t <= 0.0 {
            self.seen_t = 0.25;
            self.seen = self.cop_sees();
        }
        let held = self.people.drone.active && self.people.drone.crashed.is_none() && high;
        let spots = std::mem::take(&mut self.world.town.spots);
        self.run.tick(DT, self.seen && !mods.object, held, &spots, self.player.pos);
        self.world.town.spots = spots;
        let (n, speed) = cops_for(self.run.stars());
        self.people.cops_wanted = n;
        self.people.cop_speed = speed;
        // the drone: only for someone who's really up there, launched by the nearest cop, and it has to fly over
        if self.player.flying && self.player.pos.y - ground > DRONE_HEIGHT {
            self.high_t += DT;
        } else if !self.player.airborne() {
            self.high_t = 0.0;
        }
        if self.high_t > DRONE_AFTER && self.run.stars() >= 2 && !self.people.drone.active {
            let me = self.player.pos;
            let from = self
                .people
                .list
                .iter()
                .filter(|p| p.role == Role::Cop && p.down.is_none() && !p.gone)
                .map(|p| p.pos)
                .min_by(|a, b| a.distance_squared(me).total_cmp(&b.distance_squared(me)))
                .unwrap_or(me + Vec3::new(55.0, 0.0, 0.0).with_y(me.y.max(25.0)));
            self.people.launch_drone(from + Vec3::Y * 1.5);
        }
        if self.run.stars() == 0 {
            self.people.recall_drone();
        }
        self.people.ambush(high && self.people.drone.active);
        // laced: people stop and worry
        if self.run.laced > 0.0 {
            self.worry_t -= DT;
            if self.worry_t <= 0.0 {
                self.worry_t = 2.0;
                let me = self.player.pos;
                if let Some(i) = (0..self.people.list.len())
                    .filter(|&i| {
                        let p = &self.people.list[i];
                        p.role != Role::Cop && p.down.is_none() && !p.gone && p.pos.distance(me) < 12.0
                    })
                    .min_by(|&a, &b| self.people.list[a].pos.distance(me).total_cmp(&self.people.list[b].pos.distance(me)))
                {
                    let line = LINES_WORRY[(self.time * 7.0) as usize % LINES_WORRY.len()];
                    self.people.say(i, line, 2.0);
                    self.people.list[i].mode = Mode::Stare;
                    self.people.list[i].mode_t = 3.0;
                }
            }
        }
        // comedown cue
        if self.run.comedown > 0.0 && !self.was_comedown {
            self.sfx.comedown();
        }
        self.was_comedown = self.run.comedown > 0.0;
        self.measure_feats();
        self.tutorial_step(c);
        // ambient cues: sirens, the drone's buzz, fire crackle, the shakes' heartbeat
        self.siren_t -= DT;
        if self.siren_t <= 0.0 {
            self.siren_t = 0.9;
            let me = self.player.pos;
            if let Some(p) = self
                .people
                .list
                .iter()
                .filter(|p| p.role == Role::Cop && !p.gone && p.down.is_none() && p.mode != Mode::OffDuty)
                .min_by(|a, b| a.pos.distance(me).total_cmp(&b.pos.distance(me)))
            {
                let at = p.pos;
                self.sfx.siren(at);
            }
        }
        self.drone_t -= DT;
        if self.drone_t <= 0.0 && self.people.drone.active && self.people.drone.crashed.is_none() {
            self.drone_t = 0.45;
            let at = self.people.drone.pos;
            self.sfx.drone(at);
        }
        self.crackle_t -= DT;
        if self.crackle_t <= 0.0 && !self.world.burns.is_empty() {
            self.crackle_t = 0.12;
            let k = (self.time * 1000.0) as usize % self.world.burns.len();
            if let Some(at) = self.world.burn_pos(self.world.burns[k]) {
                self.sfx.crackle(at);
            }
        }
        self.heartbeat_t -= DT;
        if self.run.shakes() && self.heartbeat_t <= 0.0 {
            self.heartbeat_t = 0.85;
            self.sfx.heartbeat();
        }
        if self.run.over {
            self.end_run();
        }
    }

    fn took(&mut self, s: Stash) {
        self.sfx.pickup(s.golden);
        let sub = &SUBS[s.sub];
        if sub.fx == Fx::Object {
            let kinds =
                [PropKind::Armchair, PropKind::Fridge, PropKind::Cone, PropKind::Tv, PropKind::Gnome, PropKind::TrashCan, PropKind::Couch, PropKind::Grill];
            self.player.object_kind = kinds[(self.time * 13.0) as usize % kinds.len()];
            if let Some(pi) = self.player.held {
                let _ = pi;
            }
        }
        if s.laced {
            self.sfx.laced();
        }
        if s.golden {
            let p = s.pos;
            self.world.confetti(p, 30);
        }
        self.flash = 0.35;
        self.flash_color = {
            let c = rgb(sub.color);
            [c[0], c[1], c[2]]
        };
        self.tut_did(3);
    }

    fn cop_sees(&self) -> bool {
        let me = self.player.center(&self.world) + Vec3::Y * 0.5;
        self.people.list.iter().any(|p| {
            p.role == Role::Cop
                && !p.gone
                && p.down.is_none()
                && p.mode != Mode::OffDuty
                && p.pos.distance(me) < 40.0
                && self.world.clear_line(p.pos + Vec3::Y * 1.6, me)
        }) || (self.people.drone.active && self.people.drone.crashed.is_none())
    }

    /// A knockdown: a cop who sees it brings heat at once; a bystander who sees it phones it in (stop them and the
    /// call drops); if nobody saw, a little.
    fn report(&mut self, victim: usize, at: Vec3) {
        let eye = at + Vec3::Y * 0.8;
        let sees = |p: &crate::people::Person, range: f32| p.pos.distance(at) < range && self.world.clear_line(p.pos + Vec3::Y * 1.6, eye);
        let cop = self.people.list.iter().any(|p| p.role == Role::Cop && !p.gone && p.down.is_none() && sees(p, 40.0));
        if cop {
            self.run.add_heat(HEAT_COP_SAW);
            return;
        }
        // already on the phone? they add it to the same call
        if let Some(c) = self.calls.iter_mut().find(|c| {
            let p = &self.people.list[c.witness];
            p.down.is_none() && !p.gone && p.pos.distance(at) < 30.0
        }) {
            c.heat += HEAT_CALLED_IN;
            return;
        }
        let witness = (0..self.people.list.len())
            .filter(|&i| {
                let p = &self.people.list[i];
                i != victim && p.role != Role::Cop && p.down.is_none() && !p.gone && sees(p, 30.0)
            })
            .min_by(|&a, &b| self.people.list[a].pos.distance(at).total_cmp(&self.people.list[b].pos.distance(at)));
        match witness {
            Some(w) => {
                let line = LINES_CALL[(self.time * 13.0) as usize % LINES_CALL.len()];
                self.people.say(w, line, CALL_SECS);
                self.people.list[w].mode = Mode::Stare;
                self.people.list[w].mode_t = CALL_SECS;
                self.calls.push(Call { witness: w, t: CALL_SECS, heat: HEAT_CALLED_IN });
            }
            None => self.run.add_heat(HEAT_UNSEEN),
        }
    }

    /// Calls in progress: they land after a few seconds unless the caller is knocked down first.
    fn update_calls(&mut self) {
        let mut landed = 0.0;
        let mut dropped = Vec::new();
        for c in &mut self.calls {
            c.t -= DT;
            let p = &self.people.list[c.witness];
            if p.down.is_some() || p.gone {
                dropped.push(p.pos);
                c.t = -1.0;
                c.heat = 0.0;
            } else if c.t <= 0.0 {
                landed += c.heat;
            }
        }
        self.calls.retain(|c| c.t > 0.0);
        for at in dropped {
            self.run.chaos(80, "CALL DROPPED", Some(at));
        }
        if landed > 0.0 {
            self.run.add_heat(landed);
            self.run.toast("Someone called it in", "The police are on their way.", 0x7fb2ff);
        }
    }

    fn shake(&mut self, at: Vec3, amount: f32) {
        let d = at.distance(self.player.pos);
        self.trauma = (self.trauma + amount / (1.0 + d / 15.0)).min(1.0);
    }

    fn events(&mut self, mods: &player::Mods) {
        let now = self.run.elapsed;
        let evs = std::mem::take(&mut self.world.events);
        for e in &evs {
            match *e {
                Ev::Smash { pos, glass, .. } => {
                    if glass {
                        self.run.stats.windows += 1;
                        self.run.chaos(60, "SMASH", Some(pos));
                        self.run.add_heat(0.04);
                        self.sfx.glass(pos);
                        if self.run.stats.windows >= 20 {
                            self.run.feat("Glass Act");
                        }
                    } else {
                        self.run.stats.panels += 1;
                        self.run.chaos(45, "WRECKED", Some(pos));
                        self.run.add_heat(0.02);
                        self.sfx.wood(pos);
                    }
                    self.people.evacuate(pos, 10.0);
                }
                Ev::Wreck { pos, energy, .. } => {
                    let pts = (15.0 + energy.sqrt() * 1.5).min(160.0) as u32;
                    self.run.chaos(pts, "WRECK", Some(pos));
                }
                Ev::Clatter { pos, energy, metal } => self.sfx.thump(pos, energy, metal),
                Ev::Collapse { pos, kind, .. } => {
                    let (pts, label) = match kind {
                        StructKind::House => (1500, "HOUSE CALL"),
                        StructKind::Trailer => (1000, "TRAILER TRASHED"),
                        StructKind::WaterTower => (2500, "TIMBER!"),
                        StructKind::Canopy => (1200, "CANOPY DOWN"),
                        StructKind::Fence => (200, "FENCE DOWN"),
                    };
                    self.run.chaos(pts, label, Some(pos));
                    self.run.stats.collapses += 1;
                    self.run.add_heat(0.8);
                    match kind {
                        StructKind::House => self.run.feat("House Call"),
                        StructKind::WaterTower => self.run.feat("Water Under the Bridge"),
                        _ => {}
                    }
                    self.shake(pos, 0.9);
                    self.sfx.collapse(pos);
                    self.people.scare(pos, 25.0, 6.0);
                    self.people.evacuate(pos, 16.0);
                }
                Ev::Crash { pos, energy } => {
                    self.sfx.crash(pos, energy);
                    self.shake(pos, (energy / 80_000.0).clamp(0.2, 0.8));
                }
                Ev::Boom { pos } => {
                    self.run.stats.booms += 1;
                    self.run.chaos(400, "BOOM", Some(pos));
                    self.run.add_heat(0.5);
                    self.sfx.boom(pos);
                    self.shake(pos, 1.0);
                    let d = pos.distance(self.player.pos);
                    self.flash = self.flash.max(0.5 / (1.0 + d / 10.0));
                    self.flash_color = [1.0, 0.85, 0.6];
                }
                Ev::Ignite { pos } => {
                    self.run.stats.fires += 1;
                    self.run.chaos(60, "FIRE", Some(pos));
                    self.run.add_heat(0.08);
                    self.sfx.ignite(pos);
                    if self.run.stats.fires >= 10 {
                        self.run.feat("Pyromaniac");
                    }
                }
                Ev::DoorBreak { pos } => {
                    self.run.chaos(120, "DOOR", Some(pos));
                    self.sfx.wood(pos);
                }
                Ev::CarFlip { pos, .. } => {
                    self.run.stats.cars += 1;
                    self.run.chaos(500, "CAR TROUBLE", Some(pos));
                    self.run.add_heat(0.3);
                    self.run.feat("Car Trouble");
                    self.sfx.car(pos);
                }
                Ev::Landed { prop, from, at } => {
                    if self.world.props[prop].kind == PropKind::Gnome && Vec3::new(at.x - from.x, 0.0, at.z - from.z).length() >= 25.0 {
                        self.run.feat("Gnome Away");
                    }
                }
            }
        }
        let pevs = std::mem::take(&mut self.people.events);
        for e in pevs {
            match e {
                crate::people::PEv::Knocked { who, role, pos, prop, speed, .. } => {
                    let cop = role == Role::Cop;
                    if cop {
                        self.run.chaos(320, "COP DOWN", Some(pos));
                        self.run.add_heat(0.9);
                    } else {
                        self.run.chaos(150 + (speed * 8.0) as u32, "KNOCKDOWN", Some(pos));
                        self.report(who, pos);
                    }
                    self.run.knocked(now, cop);
                    if let Some(pi) = prop
                        && self.world.props[pi].kind == PropKind::Gnome
                    {
                        self.run.feat("Lawn Darts");
                    }
                    self.sfx.oof(pos, cop);
                }
                crate::people::PEv::Busted { .. } => {
                    if mods.jugg {
                        continue;
                    }
                    self.run.busted();
                    self.sfx.bust();
                    self.flash = 0.6;
                    self.flash_color = [1.0, 0.2, 0.2];
                    self.people.recall_drone();
                    if self.player.flop.is_some() {
                        self.player.get_up(&mut self.world);
                    }
                }
                crate::people::PEv::DroneDown { pos } => {
                    self.run.stats.drones += 1;
                    self.run.chaos(600, "DRONE DOWN", Some(pos));
                    self.run.add_heat(1.0);
                    self.sfx.thump(pos, 3000.0, true);
                }
                crate::people::PEv::Spotted { .. } => {}
            }
        }
        let plevs = std::mem::take(&mut self.player.events);
        let me = self.player.pos;
        for e in plevs {
            match e {
                player::PlEv::Step { run } => self.sfx.step(me, run),
                player::PlEv::Jump => self.sfx.jump(me, false),
                player::PlEv::DoubleJump => {
                    self.sfx.jump(me, true);
                    self.tut_did(1);
                }
                player::PlEv::Fly => self.sfx.fly(me),
                player::PlEv::Land { speed } => {
                    self.sfx.land(me, speed);
                    let hang = self.player.best_hang.max(self.player.hang);
                    let _ = hang;
                }
                player::PlEv::Splat { speed } => {
                    self.run.chaos(150 + (speed * 5.0) as u32, "SPLAT", Some(me));
                    self.sfx.splat(me);
                    self.shake(me, 0.5);
                }
                player::PlEv::Tackle => {
                    self.sfx.whoosh(me);
                    self.tut_did(4);
                }
                player::PlEv::TackleHit { pos, mass } => {
                    self.sfx.thump(pos, mass * 30.0, false);
                    self.shake(pos, 0.15);
                }
                player::PlEv::Grab { .. } => self.sfx.ui_select(),
                player::PlEv::TooHeavy => {
                    self.sfx.too_heavy(me);
                    self.run.popup("Too heavy to lift".into(), Some(me + Vec3::Y * 2.0), 0xdddddd, false);
                }
                player::PlEv::Throw { .. } => {
                    self.run.stats.thrown += 1;
                    self.sfx.whoosh(me);
                    self.tut_did(5);
                }
                player::PlEv::Drop => {}
                player::PlEv::Flop => {
                    self.run.chaos(40, "FLOP", Some(me));
                    self.sfx.splat(me);
                }
                player::PlEv::GetUp => {}
                player::PlEv::Holler => {
                    self.run.chaos(10, "HOLLER", Some(me));
                    self.sfx.holler(me);
                }
                player::PlEv::Bump { who } => {
                    if self.people.list[who].say.is_none() && ((self.time * 10.0) as u32).is_multiple_of(3) {
                        self.people.say(who, "Watch it!", 1.5);
                    }
                }
                player::PlEv::Glitch => self.sfx.glitch(),
                player::PlEv::WallHit { pos } => self.shake(pos, 0.25),
            }
        }
        // airtime: points for long hops, not for flying
        if self.player.grounded && self.player.best_hang > 1.0 {
            let h = self.player.best_hang;
            self.run.chaos((h * 60.0) as u32, "AIRTIME", Some(me));
            self.run.stats.hang = self.run.stats.hang.max(h);
            if h >= 3.0 {
                self.run.feat("Hang Time");
            }
            self.player.best_hang = 0.0;
        }
    }

    fn measure_feats(&mut self) {
        self.run.stats.fly = self.player.fly_time;
        self.run.stats.distance = self.player.distance;
        if self.player.fly_time >= 3.0 {
            self.run.feat("Frequent Flyer");
        }
        if self.player.distance >= 1000.0 {
            self.run.feat("Marathon");
        }
        let top = self.world.town.water_tower_top;
        let wt_up = self.world.structures.iter().any(|s| s.kind == StructKind::WaterTower && !s.collapsed);
        if wt_up
            && self.player.grounded
            && Vec3::new(self.player.pos.x - top.x, 0.0, self.player.pos.z - top.z).length() < 3.6
            && self.player.pos.y > top.y - 1.2
        {
            self.run.feat("Top of the World");
        }
    }

    /// Tutorial steps shown done so far (a bit each); for tests.
    #[cfg(test)]
    pub fn tut_done_mask(&self) -> u8 {
        self.tut_done
    }

    /// The player just did tutorial step `step`'s thing (whenever that was).
    fn tut_did(&mut self, step: usize) {
        self.tut_done |= 1 << step;
        // remembered with the profile (written when a step moves on and at the end of the run)
        self.profile.tutorial_seen |= 1 << step;
    }

    fn advance_tutorial(&mut self) {
        if let Some(s) = self.tutorial {
            self.tut_progress = 0.0;
            self.tut_t = 0.0;
            if s + 1 >= TUTORIAL.len() {
                self.tutorial = None;
                self.profile.tutorial_done = true;
                self.save_profile();
            } else {
                self.tutorial = Some(s + 1);
                self.profile.tutorial_step = s + 1;
                self.profile.tutorial_seen = self.tut_done;
                self.save_profile();
                self.sfx.ui_select();
            }
        }
    }

    fn tutorial_step(&mut self, c: &Controls) {
        let Some(s) = self.tutorial else { return };
        if c.mv.0.abs() + c.mv.1.abs() > 0.3 {
            self.tut_progress += DT;
            if self.tut_progress > 1.2 {
                self.tut_did(0);
            }
        }
        if self.player.flying && self.player.fly_time > 0.8 {
            // flying means they've got jumping too
            self.tut_did(1);
            self.tut_did(2);
        }
        self.tut_t += DT;
        let done = self.tut_done & (1 << s) != 0;
        // the last line just has to be read; any other step moves on once done, or after a while regardless
        let patience = if s + 1 == TUTORIAL.len() { 6.0 } else { TUT_PATIENCE };
        if (done && self.tut_t > 0.6) || self.tut_t > patience {
            self.advance_tutorial();
        }
    }

    /// Camera, draw list, lights and the screen effects for this frame.
    fn scene(&mut self, dt: f32) {
        let mods = self.run.mods();
        let playing = matches!(self.screen, Screen::Play | Screen::Pause | Screen::Results);
        let (eye, target) = if let Some(shot) = self.camera_override {
            shot
        } else if playing {
            self.play_camera(dt, &mods)
        } else if self.screen == Screen::Outfit {
            self.outfit_camera()
        } else {
            self.title_camera()
        };
        let mut fov = self.settings.fov;
        if self.run.has(Fx::Ffwd) {
            fov += 10.0;
        }
        if self.run.has(Fx::Focus) {
            fov -= 18.0;
        }
        self.camera = Camera { eye, target, fov_y: fov.to_radians() };
        let aspect = (self.screen_px.0 / self.screen_px.1.max(1.0)).max(0.1);
        #[allow(deprecated)]
        let vp = Mat4::perspective_rh(self.camera.fov_y, aspect, 0.1, 500.0) * Mat4::look_at_rh(eye, target, Vec3::Y);
        self.view_proj = vp;
        self.items.clear();
        self.lights.clear();
        self.pushers.clear();
        self.inside = if playing { self.world.interior_at(self.player.pos + Vec3::Y * 1.0) } else { None };
        let hide_roof = self.inside;
        self.world.draw(&mut self.items, &mut self.lights, eye, hide_roof, self.time);
        self.people.draw(&self.world, &mut self.items, &mut self.lights, eye, self.time);
        // the grass bends under feet, bodies and anything resting on it near the camera
        let near = |p: Vec3| p.distance_squared(eye) < 30.0 * 30.0 && p.y < 2.5;
        if playing && near(self.player.pos) {
            self.pushers.push((self.player.pos, 0.55));
        }
        for person in &self.people.list {
            if !person.gone && near(person.pos) {
                self.pushers.push((person.pos, if person.down.is_some() { 0.9 } else { 0.5 }));
            }
        }
        for prop in &self.world.props {
            if prop.gone {
                continue;
            }
            let pos = self.world.physics.pose(prop.body).0;
            if near(pos) {
                self.pushers.push((pos, if prop.kind == PropKind::Car { 2.3 } else { 0.6 }));
            }
        }
        if playing {
            let fp = self.player.first_person && self.player.flop.is_none() && !mods.object;
            let first = self.items.len();
            self.player.draw(&self.world, &mut self.items, &mods, fp);
            // a camera squeezed in close (a small room, a wall behind) fades the player out instead of filling the
            // screen with the back of his head: see-through from 1.3 m in, a ghost at half a metre. Distance is to
            // his body's spine (feet to crown, or the ragdoll's middle while he's down).
            if !fp {
                let (a, b) = match &self.player.flop {
                    Some(r) => {
                        let c = r.center(&self.world.physics);
                        (c, c)
                    }
                    None => (self.player.pos + Vec3::Y * 0.3, self.player.pos + Vec3::Y * 1.75),
                };
                let ab = b - a;
                let t = if ab.length_squared() > 1e-6 { ((eye - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                let d = eye.distance(a + ab * t);
                if d < 1.3 {
                    let fade = ((d - 0.5) / 0.8).clamp(0.15, 1.0);
                    for it in &mut self.items[first..] {
                        it.color[3] *= fade;
                    }
                }
            }
        } else if self.screen == Screen::Outfit {
            self.player.draw(&self.world, &mut self.items, &player::Mods::default(), false);
        }
        self.draw_stashes();
        self.prompt = self.find_prompt();
        self.effects_look(dt, &mods);
    }

    fn play_camera(&mut self, dt: f32, mods: &player::Mods) -> (Vec3, Vec3) {
        self.trauma = (self.trauma - dt * 1.1).max(0.0);
        let p = &self.player;
        let aim = p.aim();
        let shake = self.trauma * self.trauma * self.settings.shake;
        let t = self.time;
        let jitter = Vec3::new((t * 37.0).sin() + (t * 23.0).cos() * 0.5, (t * 41.0).cos() * 0.7, (t * 29.0).sin()) * shake * 0.3;
        let sway = if mods.wobble > 0.0 { Vec3::new((t * 1.7).sin(), (t * 2.3).sin() * 0.3, 0.0) * 0.15 * mods.wobble } else { Vec3::ZERO };
        let fp = p.first_person && p.flop.is_none() && !mods.object;
        if fp {
            let speed = Vec3::new(p.vel.x, 0.0, p.vel.z).length();
            let bob = if p.grounded { (p.phase * 2.0).sin().abs() * 0.035 * (speed / 4.0).min(1.0) } else { 0.0 };
            let steady = p.pos + Vec3::Y * player::EYE;
            let mut eye = steady + Vec3::Y * bob + jitter + sway;
            // the near plane (0.1 m out, 0.13 m to the corners) must never reach into a wall or a low ceiling
            if self.world.solid_at(eye, CAM_CLEAR) {
                eye = steady;
                let mut drop = 0.0;
                while self.world.solid_at(eye, CAM_CLEAR) && drop < 0.6 {
                    drop += 0.1;
                    eye = steady - Vec3::Y * drop;
                }
            }
            self.cam_eye = eye;
            return (eye, eye + aim * 5.0);
        }
        let mut pivot = match &p.flop {
            Some(_) => p.center(&self.world) + Vec3::Y * 0.5,
            None => p.pos + Vec3::Y * if mods.object { 1.2 } else { 1.55 },
        };
        // a ragdoll wedged against a wall can put the pivot in it: lift it clear
        for _ in 0..6 {
            if !self.world.solid_at(pivot, CAM_CLEAR) {
                break;
            }
            pivot += Vec3::Y * 0.25;
        }
        let inside = self.world.interior_at(p.pos + Vec3::Y * 1.0).is_some();
        let dist = if inside { p.zoom.min(3.2) } else { p.zoom };
        let shoulder = p.right() * -0.35;
        let want = pivot + shoulder - aim * dist;
        let dir = want - pivot;
        let len = dir.length().max(0.01);
        let n = dir / len;
        let exclude = p.held.map(|pi| self.world.props[pi].body);
        // a ball the size of the camera's margin, swept out from the head: where it first touches is as far as it goes
        let hit = self.world.sphere_cast(pivot, n, len, CAM_MARGIN, exclude);
        let reach = hit.unwrap_or(len);
        let eye_now = pivot + n * reach;
        // ease out, but snap in when something gets between camera and player
        let k = 1.0 - (-14.0 * dt).exp();
        let mut eye =
            if hit.is_some() && eye_now.distance(pivot) < self.cam_eye.distance(pivot) { eye_now } else { self.cam_eye + (eye_now - self.cam_eye) * k };
        if eye.distance(eye_now) > 6.0 {
            eye = eye_now;
        }
        // the eased camera can lag round a corner: if the sweep to where it is now hits something, come in
        let to = eye - pivot;
        let tl = to.length();
        if tl > 0.01
            && let Some(t) = self.world.sphere_cast(pivot, to / tl, tl, CAM_MARGIN, exclude)
        {
            eye = pivot + to / tl * t;
        }
        self.cam_eye = eye;
        let target = pivot + aim * 3.0 - shoulder * 0.0;
        // shake only where it can't push the lens into something
        let shaken = eye + jitter + sway;
        let eye = if self.world.solid_at(shaken, CAM_CLEAR) { eye } else { shaken };
        (eye, target + jitter * 0.5)
    }

    /// The outfit screen: a camera in front of the player, swaying a little so the outfit reads in 3D, framing them in
    /// the part of the screen the menu doesn't cover (the right half when wide, the top when tall).
    fn outfit_camera(&mut self) -> (Vec3, Vec3) {
        let c = self.player.pos;
        let sway = Quat::from_rotation_y((self.time * 0.4).sin() * 0.55);
        let f = sway * self.player.forward();
        let (w, h) = self.screen_px;
        let (eye, target) = if w >= 700.0 && w >= h {
            let eye = c + f * 3.3 + Vec3::Y * 1.3;
            let look = c + Vec3::Y * 0.95;
            let right = (look - eye).normalize_or_zero().cross(Vec3::Y).normalize_or_zero();
            (eye, look - right * 1.0)
        } else {
            (c + f * 4.4 + Vec3::Y * 1.7, c + Vec3::Y * 0.05)
        };
        self.cam_eye = eye;
        (eye, target)
    }

    fn title_camera(&mut self) -> (Vec3, Vec3) {
        let t = self.time * 0.05;
        let c = Vec3::new(0.0, 0.0, 0.0);
        let r = 62.0;
        let eye = c + Vec3::new(t.cos() * r, 34.0, t.sin() * r);
        self.cam_eye = eye;
        (eye, c + Vec3::Y * 2.0)
    }

    fn draw_stashes(&mut self) {
        let t = self.time;
        let mut near: Vec<(f32, Vec3, [f32; 4])> = Vec::new();
        for s in &self.run.stashes {
            let sub = &SUBS[s.sub];
            let mut c = if s.golden { rgb(0xffcf3a) } else { rgb(sub.color) };
            let bob = (t * 2.2 + s.pos.x).sin() * 0.08;
            let at = s.pos + Vec3::Y * bob;
            let rot = Quat::from_rotation_y(t * 1.6 + s.pos.z);
            let shape = match sub.fx {
                Fx::Ffwd | Fx::Float => (Shape::Box, Vec3::new(0.2, 0.08, 0.14)),
                Fx::Jelly | Fx::Magnet => (Shape::Capsule { half_height: 0.04, radius: 0.06 }, Vec3::ONE),
                Fx::Kalei => (Shape::Box, Vec3::new(0.16, 0.02, 0.16)),
                Fx::Jugg => (Shape::Cylinder, Vec3::new(0.12, 0.32, 0.12)),
                Fx::Glitch => (Shape::Capsule { half_height: 0.06, radius: 0.05 }, Vec3::ONE),
                Fx::Object => (Shape::Ball, Vec3::new(0.24, 0.08, 0.16)),
                Fx::Focus => (Shape::Cylinder, Vec3::new(0.04, 0.24, 0.04)),
            };
            let tilt = if matches!(sub.fx, Fx::Focus) { Quat::from_rotation_z(1.2) } else { Quat::IDENTITY };
            c[3] = 1.0;
            self.items.push(DrawItem::new(shape.0, at, rot * tilt, shape.1, c).glow(0.55).emit(1.4).rough(0.3));
            // a soft beacon so stashes read from across the block
            let mut beam = c;
            beam[3] = 0.16;
            self.items.push(DrawItem::new(Shape::Cylinder, s.pos + Vec3::Y * 3.0, Quat::IDENTITY, Vec3::new(0.5, 6.0, 0.5), beam).glow(1.0).emit(0.8));
            self.items.push(
                DrawItem::new(Shape::Cylinder, s.pos - Vec3::Y * 0.33, Quat::IDENTITY, Vec3::new(0.9, 0.02, 0.9), [c[0], c[1], c[2], 0.45]).glow(1.0).emit(1.2),
            );
            near.push((s.pos.distance_squared(self.cam_eye), s.pos, c));
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p, c) in near.into_iter().take(2) {
            self.lights.push(PointLight { position: p + Vec3::Y * 0.6, radius: 6.0, color: [c[0] * 2.0, c[1] * 2.0, c[2] * 2.0] });
        }
    }

    /// "E  grab the crate" and the like, for what's in front of the player.
    fn find_prompt(&self) -> Option<String> {
        if self.screen != Screen::Play || self.player.flop.is_some() {
            return None;
        }
        let key = |a: crate::input::Action| -> String {
            match self.device {
                Device::Pad => match a {
                    crate::input::Action::Grab => "Y".into(),
                    crate::input::Action::Tackle => "X".into(),
                    _ => "?".into(),
                },
                Device::Touch => match a {
                    crate::input::Action::Grab => "GRAB".into(),
                    crate::input::Action::Tackle => "TACKLE".into(),
                    _ => "?".into(),
                },
                Device::Keyboard => crate::input::key_name(&self.settings.bindings.keys(a)[0]),
            }
        };
        if let Some(pi) = self.player.held {
            let d = self.world.def_of(pi);
            return Some(format!("{}  throw the {}    {}  drop it", key(crate::input::Action::Tackle), d.name, key(crate::input::Action::Grab)));
        }
        let chest = self.player.pos + Vec3::Y * 1.0;
        let fwd = if self.player.first_person { self.player.aim() } else { self.player.body_forward() };
        let mut best: Option<(usize, f32)> = None;
        for (i, p) in self.world.props.iter().enumerate() {
            if p.gone {
                continue;
            }
            let at = self.world.physics.pose(p.body).0;
            let to = at - chest;
            let d = to.length();
            if d > 2.4 || (to.normalize_or_zero().dot(fwd) < 0.1 && d > 1.0) {
                continue;
            }
            if best.is_none_or(|b| d < b.1) {
                best = Some((i, d));
            }
        }
        let (i, _) = best?;
        let d = self.world.def_of(i);
        let mass = self.world.physics.mass(self.world.props[i].body);
        let verb = if mass > player::DRAG_KG {
            "too heavy:"
        } else if mass > player::LIFT_KG {
            "drag the"
        } else {
            "grab the"
        };
        Some(format!("{}  {verb} {}", key(crate::input::Action::Grab), d.name))
    }

    fn effects_look(&mut self, dt: f32, mods: &player::Mods) {
        let r = &self.run;
        let reduced = self.settings.reduced_flashing;
        let t = self.time;
        let mut p = PostFx::default();
        if self.screen == Screen::Play || self.screen == Screen::Pause {
            if r.has(Fx::Kalei) {
                p.hue_shift = if reduced { t * 0.3 } else { t * 1.6 };
                p.wobble = if reduced { 0.25 } else { 0.7 };
                p.saturation = 1.45;
            }
            if r.has(Fx::Magnet) {
                p.saturation = p.saturation.max(1.23 + 0.23 * (t * 3.0).sin());
                p.vignette = 0.2;
            }
            if r.has(Fx::Glitch) {
                p.glitch = if self.player.frozen_t > 0.0 { 1.0 } else { 0.35 } * if reduced { 0.3 } else { 1.0 };
            }
            if r.has(Fx::Focus) {
                p.tint = [0.75, 1.15, 0.7];
                p.tint_amount = 0.3;
                p.vignette = 0.65;
            }
            if r.has(Fx::Ffwd) {
                p.saturation = p.saturation.max(1.18);
                p.contrast = 0.13;
                p.tint = [0.9, 0.97, 1.12];
                p.tint_amount = p.tint_amount.max(0.15);
            }
            if r.has(Fx::Jugg) {
                p.tint = [1.12, 0.95, 0.82];
                p.tint_amount = p.tint_amount.max(0.18);
                p.wobble = p.wobble.max(0.15);
            }
            if r.has(Fx::Float) {
                p.saturation = p.saturation.max(1.14);
            }
            if r.comedown > 0.0 {
                p.grey = 0.75;
                p.vignette = 0.5;
            }
            if r.laced > 0.0 {
                p.grey = 0.6;
                p.vignette = 0.9;
                p.tint = [0.6, 0.6, 0.65];
                p.tint_amount = 0.4;
            }
            if r.shakes() {
                p.wobble = p.wobble.max(0.35);
                p.tint = [1.2, 0.8, 0.8];
                p.tint_amount = 0.12 + 0.08 * (t * 6.0).sin().abs();
                self.trauma = self.trauma.max(0.35);
            }
            if r.overamped() {
                p.vignette = p.vignette.max(0.45);
                p.contrast = 0.18;
            }
            if mods.object {
                p.saturation = 0.73;
            }
        }
        self.flash = (self.flash - dt * 1.8).max(0.0);
        let f = self.flash.max(self.run.flash);
        p.flash = if self.run.flash > self.flash { if self.run.busted_t > 0.0 { [1.0, 0.2, 0.2] } else { [0.5, 1.0, 0.7] } } else { self.flash_color };
        p.flash_amount = if reduced { f * 0.25 } else { f };
        self.post = p;
        // salvia's time-lapse sky
        let mut l = Lighting::default();
        if self.run.has(Fx::Object) && self.screen == Screen::Play {
            let a = t * 0.6;
            l.sun_dir = Vec3::new(a.cos() * 0.6, 0.35 + 0.45 * a.sin().abs(), a.sin() * 0.6).normalize();
            let warm = 1.0 - l.sun_dir.y;
            l.sun_color = [1.1, 0.9 - warm * 0.3, 0.75 - warm * 0.4];
        }
        self.lighting = l;
    }

    fn audio_frame(&mut self) {
        let mut v: Volumes = self.settings.volumes.into();
        // phones and tablets play 5 dB hotter: the portable loudness target is -18 LUFS against -23 at a desk
        if self.touch_device {
            v.master *= PHONE_TRIM;
        }
        if self.last_volumes != Some(v) {
            self.sfx.out.push(Command::Volumes(v));
            self.last_volumes = Some(v);
        }
        let right = Vec3::new(self.camera.target.z - self.camera.eye.z, 0.0, -(self.camera.target.x - self.camera.eye.x)).normalize_or_zero();
        let right = -right;
        self.sfx.out.push(Command::Listener { pos: self.camera.eye, right });
        let playing = self.screen == Screen::Play;
        let intensity = if playing { (self.run.heat / 5.0 * 0.7 + (self.run.mult() - 1.0) / 3.0 * 0.3).clamp(0.0, 1.0) } else { 0.15 };
        let comedown = if self.run.comedown > 0.0 || self.run.laced > 0.0 || self.screen == Screen::Results { 1.0 } else { 0.0 };
        self.sfx.out.push(Command::Music { intensity, comedown, on: true });
        self.music_on = true;
        let amb = if self.inside.is_some() { 0.35 } else { 1.0 };
        self.sfx.out.push(Command::Ambience(amb));
        let ts = if playing { self.run.world_scale().clamp(0.5, 1.5) } else { 1.0 };
        self.sfx.out.push(Command::TimeScale(ts));
    }

    /// Projects a world point to logical screen pixels (None when behind the camera).
    pub fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        let c = self.view_proj * p.extend(1.0);
        if c.w <= 0.05 {
            return None;
        }
        let x = c.x / c.w;
        let y = c.y / c.w;
        Some(((x * 0.5 + 0.5) * self.screen_px.0, (0.5 - y * 0.5) * self.screen_px.1))
    }

    /// The frame for the renderer.
    pub fn frame(&self) -> Frame<'_> {
        Frame { camera: self.camera, items: &self.items, lights: &self.lights, post: self.post, ui: self.ui.as_ref(), time: self.time, pushers: &self.pushers }
    }

    /// Brings a renderer up to date with this frame: the static scenery when the town changed, the quality, the light.
    pub fn sync_renderer(&self, r: &mut Renderer, sync: &mut RenderSync) {
        if !sync.meshes {
            r.set_meshes(crate::models::library());
            sync.meshes = true;
            sync.statics = u64::MAX;
        }
        if sync.statics != self.statics_version {
            r.set_static(&self.world.town.statics);
            sync.statics = self.statics_version;
        }
        let q = self.quality();
        if sync.quality != Some(q) {
            r.set_quality(q);
            sync.quality = Some(q);
        }
        r.set_look(&self.settings.look());
        r.lighting = self.lighting;
    }

    /// Audio commands since the last call.
    pub fn take_audio(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.sfx.out)
    }

    /// Lost focus: pause a run in progress.
    pub fn focus_lost(&mut self) {
        if self.screen == Screen::Play {
            self.screen = Screen::Pause;
            self.menu = self.menu.fresh();
        }
    }

    pub fn go(&mut self, s: Screen) {
        if s == Screen::Settings {
            self.back_to = self.screen;
        }
        self.screen = s;
        self.menu = self.menu.fresh();
    }
}

/// An angle to the nearest multiple of 2π (for smooth turning).
pub fn wrap_angle(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    } else if a < -PI {
        a += TAU;
    }
    a
}

/// For tests and the bot: a quick way to press things.
pub fn nav_none() -> MenuNav {
    MenuNav::default()
}

#[allow(dead_code)]
fn unused(_: Pattern) {}
