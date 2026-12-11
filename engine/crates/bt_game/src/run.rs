//! The run's rules, from the brief: the clock (30 s start, 240 s cap, 1 s/s), chaos with a ×4 combo and +5 s per
//! 3,000, dollas = points ÷ 8, heat to 5 stars, nine made-up substances (satire) with tolerance (×0.62 a repeat,
//! floor 0.2, one stack fades per 20 s), the comedown, overamped, the shakes, golden/laced/mercy stashes, hidden
//! feats, three daily challenges with a streak, and the chrome bank (10% in, up to Ð250 out).

use bt_engine::physics::Vec3;
use bt_engine::rng::Rng;

use crate::player::Mods;
use crate::save::Profile;

pub const START_CLOCK: f32 = 30.0;
pub const MAX_CLOCK: f32 = 240.0;
pub const RUSH_EVERY: u64 = 3000;
pub const BUST_TIME: f32 = 10.0;
pub const BUST_CUT: f32 = 0.25;
pub const TOLERANCE: f32 = 0.62;
pub const TOLERANCE_FLOOR: f32 = 0.2;
pub const TOLERANCE_FADE: f32 = 20.0;
pub const COMEDOWN: f32 = 5.0;
pub const SHAKES_BELOW: f32 = 8.0;
pub const GOLDEN: f32 = 0.085;
pub const LACED: f32 = 0.08;
pub const LACED_FOLD: f32 = 10.0;
pub const BANK_IN: f32 = 0.10;
pub const BANK_OUT: u32 = 250;
/// Heat lost per second unseen: from one star up, and below one star (reports on file).
pub const HEAT_FADE: f32 = 0.16;
pub const HEAT_FADE_LOW: f32 = 0.04;
pub const LIVE_STASHES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fx {
    Ffwd,
    Jelly,
    Kalei,
    Float,
    Jugg,
    Glitch,
    Magnet,
    Object,
    Focus,
}

pub struct Sub {
    pub name: &'static str,
    pub category: &'static str,
    pub fx: Fx,
    pub label: &'static str,
    pub time: f32,
    pub dur: f32,
    pub color: u32,
    pub blurb: &'static str,
}

/// The nine stashes. All satire; every effect is invented.
pub const SUBS: [Sub; 9] = [
    Sub {
        name: "COKE",
        category: "Stimulant",
        fx: Fx::Ffwd,
        label: "FAST FORWARD",
        time: 12.0,
        dur: 8.0,
        color: 0xf2f2f2,
        blurb: "you ×1.85, the world ×0.32",
    },
    Sub {
        name: "XANAX",
        category: "Depressant",
        fx: Fx::Jelly,
        label: "JELLY LEGS",
        time: 10.0,
        dur: 9.0,
        color: 0x6fb7e6,
        blurb: "bump anything and you spiral; slower drain",
    },
    Sub {
        name: "BLOTTER",
        category: "Hallucinogen",
        fx: Fx::Kalei,
        label: "KALEIDOSCOPE",
        time: 11.0,
        dur: 10.0,
        color: 0xe86bd0,
        blurb: "the colours go; chaos counts ×1.5",
    },
    Sub { name: "SALTS", category: "Inhalant", fx: Fx::Float, label: "BALLOON FLOAT", time: 9.0, dur: 9.0, color: 0xa6f0ff, blurb: "0.2× gravity" },
    Sub {
        name: "HENNY",
        category: "Numbing",
        fx: Fx::Jugg,
        label: "JUGGERNAUT",
        time: 10.0,
        dur: 7.0,
        color: 0xc77a2a,
        blurb: "plow through walls; no busts; you sway",
    },
    Sub {
        name: "BADDERALL",
        category: "Energy-crash",
        fx: Fx::Glitch,
        label: "GLITCH STUTTER",
        time: 10.0,
        dur: 8.0,
        color: 0xff8a3d,
        blurb: "freeze, then snap ahead",
    },
    Sub {
        name: "ECSTASY",
        category: "Euphoric",
        fx: Fx::Magnet,
        label: "MAGNET HANDS",
        time: 11.0,
        dur: 9.0,
        color: 0xff6fa8,
        blurb: "loose things fly to you",
    },
    Sub {
        name: "SALVIA",
        category: "Dissociative",
        fx: Fx::Object,
        label: "INANIMATE",
        time: 13.0,
        dur: 15.0,
        color: 0x7bd67b,
        blurb: "you're furniture; the world ×2.6; cops can't see you",
    },
    Sub {
        name: "JOINT",
        category: "Cannabis",
        fx: Fx::Focus,
        label: "TUNNEL VISION",
        time: 10.0,
        dur: 14.0,
        color: 0x5fae4a,
        blurb: "narrow view; throws and tackles lock on",
    },
];

#[derive(Clone, Copy, Debug)]
pub struct Active {
    pub sub: usize,
    pub left: f32,
    pub total: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Stash {
    pub pos: Vec3,
    pub sub: usize,
    pub golden: bool,
    pub laced: bool,
    pub mercy: bool,
    pub spot: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Popup {
    pub text: String,
    pub at: Option<Vec3>,
    pub t: f32,
    pub color: u32,
    pub big: bool,
    /// A score line: what scored, the points so far and how many hits were folded into it.
    pub tally: Option<(String, u64, u32)>,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub t: f32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub knockdowns: u32,
    pub cops_down: u32,
    pub windows: u32,
    pub panels: u32,
    pub thrown: u32,
    pub booms: u32,
    pub fires: u32,
    pub collapses: u32,
    pub cars: u32,
    pub stashes: u32,
    pub drones: u32,
    pub busts: u32,
    pub max_stars: u32,
    pub max_combo: f32,
    pub fly: f32,
    pub distance: f32,
    pub hang: f32,
    pub stars_lost: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Knockdowns,
    Windows,
    Stashes,
    Booms,
    Survive,
    Stars,
    Chaos,
    Fly,
    Fires,
    CopsDown,
    Thrown,
    Collapses,
}

pub struct Challenge {
    pub text: &'static str,
    pub measure: Measure,
    pub target: u32,
    /// Counts across the day's runs (true) or is the best single run (false).
    pub cumulative: bool,
}

pub const DAILY_POOL: [Challenge; 12] = [
    Challenge { text: "Knock down 15 people", measure: Measure::Knockdowns, target: 15, cumulative: true },
    Challenge { text: "Break 25 windows", measure: Measure::Windows, target: 25, cumulative: true },
    Challenge { text: "Take 6 stashes", measure: Measure::Stashes, target: 6, cumulative: true },
    Challenge { text: "Blow up 3 propane tanks", measure: Measure::Booms, target: 3, cumulative: true },
    Challenge { text: "Last 120 seconds in one run", measure: Measure::Survive, target: 120, cumulative: false },
    Challenge { text: "Reach 3 stars of heat", measure: Measure::Stars, target: 3, cumulative: false },
    Challenge { text: "Score 4,000 chaos in one run", measure: Measure::Chaos, target: 4000, cumulative: false },
    Challenge { text: "Fly for 20 seconds", measure: Measure::Fly, target: 20, cumulative: true },
    Challenge { text: "Set 8 things on fire", measure: Measure::Fires, target: 8, cumulative: true },
    Challenge { text: "Tackle 3 cops", measure: Measure::CopsDown, target: 3, cumulative: true },
    Challenge { text: "Throw 20 things", measure: Measure::Thrown, target: 20, cumulative: true },
    Challenge { text: "Bring down a condemned building", measure: Measure::Collapses, target: 1, cumulative: true },
];

/// The day's three challenges (the same for everyone on that day).
pub fn dailies(day: i64) -> [usize; 3] {
    let mut rng = Rng::new(day as u64 ^ 0xda11_1e5);
    let mut picks = [0usize; 3];
    let mut k = 0;
    while k < 3 {
        let i = rng.below(DAILY_POOL.len());
        if !picks[..k].contains(&i) {
            picks[k] = i;
            k += 1;
        }
    }
    picks
}

pub struct Feat {
    pub name: &'static str,
    pub how: &'static str,
    pub bonus: f32,
}

/// Hidden until earned: the feats screen shows "???" for the rest.
pub const FEATS: [Feat; 20] = [
    Feat { name: "Frequent Flyer", how: "Fly for 3 seconds", bonus: 5.0 },
    Feat { name: "Bowling Night", how: "Knock down 3 people within a second", bonus: 6.0 },
    Feat { name: "Polypharmacy", how: "Have 3 effects at once", bonus: 5.0 },
    Feat { name: "Full Medicine Cabinet", how: "Take all 9 stashes in one run", bonus: 15.0 },
    Feat { name: "Pyromaniac", how: "Set 10 things on fire in a run", bonus: 8.0 },
    Feat { name: "People Person", how: "Knock down 25 people in a run", bonus: 8.0 },
    Feat { name: "Thin Blue Linebacker", how: "Tackle a cop", bonus: 5.0 },
    Feat { name: "Top of the World", how: "Stand on the water tower", bonus: 10.0 },
    Feat { name: "Lawn Darts", how: "Hit someone with a thrown gnome", bonus: 5.0 },
    Feat { name: "High Roller", how: "Score 10,000 chaos in one run", bonus: 10.0 },
    Feat { name: "Marathon", how: "Run 1 km in one run", bonus: 6.0 },
    Feat { name: "Hang Time", how: "3 seconds in the air without flying", bonus: 5.0 },
    Feat { name: "Car Trouble", how: "Flip a car", bonus: 6.0 },
    Feat { name: "Rookie Mistake", how: "Get busted", bonus: 2.0 },
    Feat { name: "Gnome Away", how: "Throw a gnome 25 m", bonus: 5.0 },
    Feat { name: "House Call", how: "Bring down a condemned house", bonus: 10.0 },
    Feat { name: "Water Under the Bridge", how: "Topple the water tower", bonus: 12.0 },
    Feat { name: "Glass Act", how: "Break 20 windows in a run", bonus: 6.0 },
    Feat { name: "Five-Star Review", how: "Reach 5 stars of heat", bonus: 8.0 },
    Feat { name: "Clean Getaway", how: "Lose 3 stars of heat", bonus: 8.0 },
];

pub struct Run {
    pub clock: f32,
    pub elapsed: f32,
    pub over: bool,
    pub points: u64,
    pub chain: u32,
    pub combo_t: f32,
    pub next_rush: u64,
    pub heat: f32,
    pub unseen: f32,
    pub heat_peak: f32,
    pub effects: Vec<Active>,
    pub tolerance: [u32; 9],
    pub tolerance_t: f32,
    pub comedown: f32,
    pub laced: f32,
    pub stashes: Vec<Stash>,
    pub respawn: Vec<f32>,
    pub first_stash: bool,
    pub kinds_taken: [bool; 9],
    pub popups: Vec<Popup>,
    pub toasts: Vec<Toast>,
    pub feats: Vec<&'static str>,
    pub stats: Stats,
    pub bank_in: u32,
    pub spent: u32,
    pub rng: Rng,
    pub flash: f32,
    pub busted_t: f32,
    /// Recent knockdown times (for Bowling Night).
    recent_knocks: Vec<f32>,
    pub kalei_names: [usize; 9],
}

impl Run {
    pub fn new(seed: u64, bank_in: u32) -> Self {
        Run {
            clock: START_CLOCK,
            elapsed: 0.0,
            over: false,
            points: 0,
            chain: 0,
            combo_t: 0.0,
            next_rush: RUSH_EVERY,
            heat: 0.0,
            unseen: 0.0,
            heat_peak: 0.0,
            effects: Vec::new(),
            tolerance: [0; 9],
            tolerance_t: TOLERANCE_FADE,
            comedown: 0.0,
            laced: 0.0,
            stashes: Vec::new(),
            respawn: Vec::new(),
            first_stash: true,
            kinds_taken: [false; 9],
            popups: Vec::new(),
            toasts: Vec::new(),
            feats: Vec::new(),
            stats: Stats::default(),
            bank_in,
            spent: 0,
            rng: Rng::new(seed),
            flash: 0.0,
            busted_t: 0.0,
            recent_knocks: Vec::new(),
            kalei_names: [0, 1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    pub fn dollas(&self) -> u32 {
        (self.points / 8) as u32 + self.bank_in - self.spent.min((self.points / 8) as u32 + self.bank_in)
    }

    pub fn stars(&self) -> u32 {
        (self.heat.floor() as u32).min(5)
    }

    pub fn mult(&self) -> f32 {
        (1.0 + self.chain.saturating_sub(1) as f32 * 0.25).min(4.0)
    }

    pub fn has(&self, fx: Fx) -> bool {
        self.effects.iter().any(|a| SUBS[a.sub].fx == fx)
    }

    pub fn overamped(&self) -> bool {
        self.effects.len() >= 3
    }

    pub fn shakes(&self) -> bool {
        self.clock < SHAKES_BELOW && self.effects.is_empty() && !self.over
    }

    /// Seconds of clock per real second.
    pub fn drain(&self) -> f32 {
        let mut d = 1.0;
        if self.overamped() {
            d *= 1.6;
        }
        if self.has(Fx::Jelly) {
            d *= 0.7;
        }
        if self.comedown > 0.0 {
            d *= 1.5;
        }
        d
    }

    /// How fast the world runs: fast forward slows it, salvia speeds it up, the comedown drags it a little.
    pub fn world_scale(&self) -> f32 {
        let mut s = 1.0;
        if self.has(Fx::Ffwd) {
            s *= 0.32;
        }
        if self.has(Fx::Object) {
            s *= 2.6;
        }
        if self.comedown > 0.0 {
            s *= 0.8;
        }
        s
    }

    pub fn mods(&self) -> Mods {
        let mut m = Mods::default();
        for a in &self.effects {
            match SUBS[a.sub].fx {
                Fx::Ffwd => {
                    m.speed *= 1.85;
                    m.hit *= 1.5;
                }
                Fx::Jelly => m.jelly = true,
                Fx::Kalei => {}
                Fx::Float => m.gravity *= 0.2,
                Fx::Jugg => {
                    m.jugg = true;
                    m.wobble = m.wobble.max(0.6);
                    m.hit *= 2.0;
                }
                Fx::Glitch => m.glitch = true,
                Fx::Magnet => m.magnet = true,
                Fx::Object => m.object = true,
                Fx::Focus => m.focus = true,
            }
        }
        if self.shakes() {
            m.wobble = 1.0;
        }
        if self.laced > 0.0 {
            m.folded = true;
        }
        m
    }

    pub fn add_time(&mut self, s: f32) {
        self.clock = (self.clock + s).min(MAX_CLOCK);
    }

    /// Scores chaos. `base` is before the combo.
    pub fn chaos(&mut self, base: u32, label: &str, at: Option<Vec3>) {
        if self.over {
            return;
        }
        self.chain += 1;
        self.combo_t = 3.0;
        let mut m = self.mult();
        if self.has(Fx::Kalei) {
            m *= 1.5;
        }
        self.stats.max_combo = self.stats.max_combo.max(self.mult());
        let pts = (base as f32 * m).round() as u64;
        self.points += pts;
        let text = if self.chain > 1 { format!("+{pts} {label} ×{:.2}", self.mult()) } else { format!("+{pts} {label}") };
        let big = base >= 400;
        // the same kind of hit again, near the same spot, while the last line is fresh: fold it in ("WRECKED ×10
        // +1,800") instead of stacking ten identical lines
        let fold = (!big)
            .then(|| {
                self.popups.iter().rposition(|p| {
                    !p.big
                        && p.t > 0.4
                        && p.tally.as_ref().is_some_and(|(l, _, _)| l == label)
                        && match (p.at, at) {
                            (Some(a), Some(b)) => a.distance(b) < 8.0,
                            (None, None) => true,
                            _ => false,
                        }
                })
            })
            .flatten();
        if let Some(i) = fold {
            let p = &mut self.popups[i];
            if let Some((_, sum, n)) = &mut p.tally {
                *sum += pts;
                *n += 1;
                p.text = format!("{label} ×{n}  +{}", crate::hud::commas(*sum));
            }
            p.t = 1.4;
            if let Some(b) = at {
                p.at = Some(b);
            }
        } else {
            self.popup(text, at, 0xffe27a, big);
            if let Some(p) = self.popups.last_mut() {
                p.tally = Some((label.to_string(), pts, 1));
            }
        }
        let mut secs = 0u64;
        while self.points >= self.next_rush {
            self.next_rush += RUSH_EVERY;
            self.add_time(5.0);
            secs += 5;
        }
        if secs > 0 {
            // one line per rush: a huge hit that crosses two thresholds, or a second rush while the first is still
            // up, adds to the line on screen ("ADRENALINE RUSH +10 s") instead of stacking a copy under it
            const RUSH: &str = "ADRENALINE RUSH";
            let live = self.popups.iter_mut().rev().find(|p| p.big && p.t > 0.3 && p.tally.as_ref().is_some_and(|(l, _, _)| l == RUSH));
            if let Some(p) = live {
                if let Some((_, sum, n)) = &mut p.tally {
                    *sum += secs;
                    *n += 1;
                    p.text = format!("{RUSH} +{sum} s");
                }
                p.t = 2.2;
            } else {
                self.popup(format!("{RUSH} +{secs} s"), None, 0x7dffb0, true);
                if let Some(p) = self.popups.last_mut() {
                    p.tally = Some((RUSH.to_string(), secs, 1));
                }
            }
            self.flash = self.flash.max(0.25);
        }
    }

    pub fn popup(&mut self, text: String, at: Option<Vec3>, color: u32, big: bool) {
        if self.popups.len() > 10 {
            self.popups.remove(0);
        }
        self.popups.push(Popup { text, at, t: if big { 2.2 } else { 1.4 }, color, big, tally: None });
    }

    pub fn toast(&mut self, title: &str, body: &str, color: u32) {
        self.toasts.push(Toast { title: title.into(), body: body.into(), t: 4.0, color });
    }

    pub fn add_heat(&mut self, h: f32) {
        if self.over {
            return;
        }
        let before = self.stars();
        self.heat = (self.heat + h).min(5.99);
        self.unseen = 0.0;
        self.heat_peak = self.heat_peak.max(self.heat);
        let after = self.stars();
        if after > before {
            self.stats.max_stars = self.stats.max_stars.max(after);
            self.popup(format!("{} STAR{}", after, if after == 1 { "" } else { "S" }), None, 0xff5a5a, true);
            if after >= 5 {
                self.feat("Five-Star Review");
            }
        }
    }

    /// Hands out a feat once per run (with its bonus seconds) and shows a toast.
    pub fn feat(&mut self, name: &'static str) {
        if self.feats.contains(&name) || self.over {
            return;
        }
        let Some(f) = FEATS.iter().find(|f| f.name == name) else { return };
        self.feats.push(name);
        self.add_time(f.bonus);
        self.toast(&format!("FEAT: {}", f.name), &format!("{} · +{:.0} s", f.how, f.bonus), 0xffd34d);
    }

    pub fn knocked(&mut self, now: f32, cop: bool) {
        if cop {
            self.stats.cops_down += 1;
            self.feat("Thin Blue Linebacker");
        } else {
            self.stats.knockdowns += 1;
        }
        self.recent_knocks.push(now);
        self.recent_knocks.retain(|t| now - *t < 1.0);
        if self.recent_knocks.len() >= 3 {
            self.feat("Bowling Night");
        }
        if self.stats.knockdowns >= 25 {
            self.feat("People Person");
        }
    }

    pub fn busted(&mut self) {
        self.clock = (self.clock - BUST_TIME).max(0.0);
        let cut = ((self.points as f32) * BUST_CUT) as u64;
        self.points -= cut;
        self.heat = 0.0;
        self.chain = 0;
        self.stats.busts += 1;
        self.busted_t = 2.5;
        self.flash = 0.6;
        self.popup(format!("BUSTED  −{BUST_TIME:.0} s  −25% dollas"), None, 0xff4040, true);
        self.feat("Rookie Mistake");
    }

    /// Takes a stash: time, an effect (or extends it), tolerance, and maybe a laced fold.
    pub fn take(&mut self, s: Stash) {
        let sub = &SUBS[s.sub];
        let tol = TOLERANCE.powi(self.tolerance[s.sub] as i32).max(TOLERANCE_FLOOR);
        let gold = if s.golden { 2.0 } else { 1.0 };
        let time = sub.time * tol * gold;
        let dur = sub.dur * tol * if s.golden { 1.5 } else { 1.0 };
        self.add_time(time);
        self.tolerance[s.sub] += 1;
        self.stats.stashes += 1;
        self.kinds_taken[s.sub] = true;
        match self.effects.iter_mut().find(|a| a.sub == s.sub) {
            Some(a) => {
                a.left = a.left.max(dur);
                a.total = a.total.max(dur);
            }
            None => self.effects.push(Active { sub: s.sub, left: dur, total: dur }),
        }
        self.comedown = 0.0;
        let tol_note = if tol < 0.99 { format!(" (tolerance ×{tol:.2})") } else { String::new() };
        let gold_note = if s.golden { "GOLDEN " } else { "" };
        self.popup(format!("{gold_note}{} · {} +{:.0} s{tol_note}", sub.name, sub.label, time), None, sub.color, true);
        if s.laced {
            self.laced = LACED_FOLD;
            self.toast("CUT WITH SOMETHING", "You fold in half. Repeatedly. For 10 seconds.", 0xff6060);
        }
        if self.effects.len() >= 3 {
            self.feat("Polypharmacy");
        }
        if self.kinds_taken.iter().all(|k| *k) {
            self.feat("Full Medicine Cabinet");
        }
        if sub.fx == Fx::Kalei {
            // fake labels: shuffle what the stash names say
            for i in (1..9).rev() {
                let j = self.rng.below(i + 1);
                self.kalei_names.swap(i, j);
            }
        }
    }

    /// A new stash at one of the town's spots, away from `player` (or close by for the first one and mercy ones).
    pub fn spawn_stash(&mut self, spots: &[Vec3], player: Vec3, mercy: bool) -> Option<Stash> {
        let used: Vec<usize> = self.stashes.iter().filter_map(|s| s.spot).collect();
        let (lo, hi) = if self.first_stash || mercy { (6.0, 24.0) } else { (16.0, 95.0) };
        let candidates: Vec<usize> = (0..spots.len())
            .filter(|i| !used.contains(i))
            .filter(|&i| {
                let d = Vec3::new(spots[i].x - player.x, 0.0, spots[i].z - player.z).length();
                d > lo && d < hi
            })
            .collect();
        let spot = if candidates.is_empty() {
            (0..spots.len()).filter(|i| !used.contains(i)).min_by(|&a, &b| spots[a].distance(player).total_cmp(&spots[b].distance(player)))?
        } else if self.first_stash || mercy {
            *candidates.iter().min_by(|&&a, &&b| spots[a].distance(player).total_cmp(&spots[b].distance(player)))?
        } else {
            candidates[self.rng.below(candidates.len())]
        };
        let sub = self.rng.below(SUBS.len());
        let golden = self.rng.chance(GOLDEN);
        let laced = !self.first_stash && !mercy && !golden && self.rng.chance(LACED);
        self.first_stash = false;
        let s = Stash { pos: spots[spot] + Vec3::Y * 0.35, sub, golden, laced, mercy, spot: Some(spot) };
        self.stashes.push(s);
        Some(s)
    }

    /// Clock, combo, effects, tolerance, comedown, heat decay and stash respawns. `seen`: a cop can see the player.
    /// `held_heat`: the drone keeps the heat up while the player is in the air.
    pub fn tick(&mut self, dt: f32, seen: bool, held_heat: bool, spots: &[Vec3], player: Vec3) {
        if self.over {
            return;
        }
        self.elapsed += dt;
        self.clock -= dt * self.drain();
        self.flash = (self.flash - dt * 1.5).max(0.0);
        self.busted_t -= dt;
        if self.clock <= 0.0 {
            self.clock = 0.0;
            self.over = true;
            return;
        }
        self.combo_t -= dt;
        if self.combo_t <= 0.0 {
            self.chain = 0;
        }
        // effects wear off; the last one leaves a comedown
        let had = !self.effects.is_empty();
        for a in &mut self.effects {
            a.left -= dt;
        }
        self.effects.retain(|a| a.left > 0.0);
        if had && self.effects.is_empty() {
            self.comedown = COMEDOWN;
            self.popup("COMEDOWN".into(), None, 0x9a9a9a, true);
        }
        self.comedown = (self.comedown - dt).max(0.0);
        self.laced = (self.laced - dt).max(0.0);
        self.tolerance_t -= dt;
        if self.tolerance_t <= 0.0 {
            self.tolerance_t = TOLERANCE_FADE;
            if let Some(i) = (0..9).max_by_key(|&i| self.tolerance[i]) {
                if self.tolerance[i] > 0 {
                    self.tolerance[i] -= 1;
                }
            }
        }
        // heat cools when no cop has seen you for 6 s (not while the drone holds it)
        if seen && self.heat >= 1.0 {
            self.unseen = 0.0;
        } else {
            self.unseen += dt;
        }
        if self.unseen > 6.0 && !held_heat && self.heat > 0.0 {
            let before = self.stars();
            // a report on file fades slowly; a search that has lost you gives up faster
            let rate = if self.heat < 1.0 { HEAT_FADE_LOW } else { HEAT_FADE };
            self.heat = (self.heat - rate * dt).max(0.0);
            if self.stars() < before {
                self.stats.stars_lost += 1;
                if self.heat_peak >= 3.0 && self.heat < self.heat_peak - 3.0 {
                    self.feat("Clean Getaway");
                }
            }
        }
        // stashes come back elsewhere
        for t in &mut self.respawn {
            *t -= dt;
        }
        let due = self.respawn.iter().filter(|t| **t <= 0.0).count();
        self.respawn.retain(|t| *t > 0.0);
        for _ in 0..due {
            self.spawn_stash(spots, player, false);
        }
        while self.stashes.len() + self.respawn.len() < LIVE_STASHES {
            if self.spawn_stash(spots, player, false).is_none() {
                break;
            }
        }
        // mercy: nearly out of time with nothing nearby (on the ground: a player flying 60 m up has nothing within
        // 25 m in 3D, and used to get a new mercy stash every tick), and only one at a time
        let near = |s: &Stash| Vec3::new(s.pos.x - player.x, 0.0, s.pos.z - player.z).length() < 25.0;
        if self.clock < SHAKES_BELOW && !self.stashes.iter().any(|s| s.mercy || near(s)) {
            self.spawn_stash(spots, player, true);
        }
        for p in &mut self.popups {
            p.t -= dt;
        }
        self.popups.retain(|p| p.t > 0.0);
        for t in &mut self.toasts {
            t.t -= dt;
        }
        self.toasts.retain(|t| t.t > 0.0);
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
        if self.points >= 10_000 {
            self.feat("High Roller");
        }
    }

    /// Picks up any stash the player is touching.
    pub fn collect(&mut self, player: Vec3) -> Option<Stash> {
        let i = self.stashes.iter().position(|s| {
            let d = Vec3::new(s.pos.x - player.x, 0.0, s.pos.z - player.z).length();
            d < 1.15 && (s.pos.y - player.y).abs() < 1.8
        })?;
        let s = self.stashes.remove(i);
        self.respawn.push(3.0);
        self.take(s);
        Some(s)
    }

    /// Writes the run into the profile: records, feats, the bank, the day's challenges and the streak.
    /// Returns the bank deposit.
    pub fn finish(&self, profile: &mut Profile, today: i64) -> u32 {
        profile.runs += 1;
        profile.best_time = profile.best_time.max(self.elapsed);
        profile.best_chaos = profile.best_chaos.max(self.points);
        profile.total_time += self.elapsed;
        profile.total_chaos += self.points;
        profile.total_people += self.stats.knockdowns + self.stats.cops_down;
        profile.total_stashes += self.stats.stashes;
        let dollas = self.dollas();
        profile.total_dollas += dollas as u64;
        for f in &self.feats {
            profile.feats.insert((*f).to_string());
        }
        let deposit = (dollas as f32 * BANK_IN).floor() as u32;
        profile.chrome += deposit;
        // the day's challenges
        if profile.daily.day != today {
            profile.daily = crate::save::Daily { day: today, ..Default::default() };
        }
        let all_before = profile.daily.done.iter().all(|d| *d);
        for (k, &ci) in dailies(today).iter().enumerate() {
            let c = &DAILY_POOL[ci];
            let v = self.measure(c.measure);
            let p = &mut profile.daily.progress[k];
            *p = if c.cumulative { *p + v } else { (*p).max(v) };
            if *p >= c.target {
                profile.daily.done[k] = true;
            }
        }
        if !all_before && profile.daily.done.iter().all(|d| *d) {
            profile.streak = if profile.streak_day == today - 1 { profile.streak + 1 } else { 1 };
            profile.streak_day = today;
        }
        deposit
    }

    pub fn measure(&self, m: Measure) -> u32 {
        let s = &self.stats;
        match m {
            Measure::Knockdowns => s.knockdowns + s.cops_down,
            Measure::Windows => s.windows,
            Measure::Stashes => s.stashes,
            Measure::Booms => s.booms,
            Measure::Survive => self.elapsed as u32,
            Measure::Stars => s.max_stars,
            Measure::Chaos => self.points.min(u32::MAX as u64) as u32,
            Measure::Fly => s.fly as u32,
            Measure::Fires => s.fires,
            Measure::CopsDown => s.cops_down,
            Measure::Thrown => s.thrown,
            Measure::Collapses => s.collapses,
        }
    }
}

/// How many cops chase at each star level, and how fast they run (m/s).
pub fn cops_for(stars: u32) -> (usize, f32) {
    let n = [0, 1, 2, 4, 6, 8][stars.min(5) as usize];
    (n, 4.6 + 0.4 * stars as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_combo_rush_and_bust() {
        let mut r = Run::new(1, 0);
        assert_eq!(r.clock, 30.0);
        for _ in 0..60 {
            r.tick(1.0 / 60.0, false, false, &[], Vec3::ZERO);
        }
        assert!((r.clock - 29.0).abs() < 0.01, "drain 1 s/s: {}", r.clock);
        for _ in 0..13 {
            r.chaos(100, "TEST", None);
        }
        assert_eq!(r.mult(), 4.0);
        let before = r.clock;
        r.chaos(3000, "BIG", None);
        assert!(r.clock > before + 4.9, "adrenaline rush");
        let pts = r.points;
        let c = r.clock;
        r.busted();
        assert_eq!(r.points, pts - pts / 4);
        // the first bust also earns Rookie Mistake (+2 s)
        assert!((r.clock - (c - BUST_TIME + 2.0)).abs() < 1e-4, "{} vs {}", r.clock, c);
        assert_eq!(r.dollas() as u64, r.points / 8);
        r.add_time(1000.0);
        assert_eq!(r.clock, MAX_CLOCK);
    }

    #[test]
    fn tolerance_and_comedown() {
        let mut r = Run::new(2, 0);
        let s = Stash { pos: Vec3::ZERO, sub: 0, golden: false, laced: false, mercy: false, spot: None };
        let mut gains = Vec::new();
        for _ in 0..6 {
            let c = r.clock;
            r.take(s);
            gains.push(r.clock - c);
        }
        println!("COKE repeats: {:?}", gains.iter().map(|g| format!("{g:.2}")).collect::<Vec<_>>());
        assert!((gains[1] / gains[0] - TOLERANCE).abs() < 0.01);
        assert!((gains[5] / gains[0] - TOLERANCE_FLOOR).abs() < 0.01, "floor 0.2: {}", gains[5] / gains[0]);
        assert!(r.has(Fx::Ffwd));
        for _ in 0..(10 * 60) {
            r.tick(1.0 / 60.0, false, false, &[], Vec3::ZERO);
        }
        assert!(!r.has(Fx::Ffwd));
        assert!(r.comedown == 0.0 || r.comedown < COMEDOWN);
    }

    /// One huge hit that crosses two 3,000-point thresholds, and another rush while that line is still up, show as
    /// one line with the total, but every threshold still pays its 5 s.
    #[test]
    fn rushes_share_one_line() {
        let mut r = Run::new(3, 0);
        let c = r.clock;
        r.chaos(6500, "BIG", None);
        let rush = |r: &Run| r.popups.iter().filter(|p| p.text.starts_with("ADRENALINE RUSH")).map(|p| p.text.clone()).collect::<Vec<_>>();
        assert_eq!(rush(&r), ["ADRENALINE RUSH +10 s"]);
        assert!((r.clock - (c + 10.0)).abs() < 1e-3, "{} vs {}", r.clock, c + 10.0);
        r.chaos(3000, "BIG", None);
        assert_eq!(rush(&r), ["ADRENALINE RUSH +15 s"]);
        // once that line has gone, the next rush gets a fresh one
        for _ in 0..(3 * 60) {
            r.tick(1.0 / 60.0, false, false, &[], Vec3::ZERO);
        }
        r.chaos(3000, "BIG", None);
        assert_eq!(rush(&r).last().map(String::as_str), Some("ADRENALINE RUSH +5 s"));
    }

    /// A house coming down scores a dozen pieces at once: they fold into one line with a count and the sum, not a
    /// dozen lines; a different kind of hit, or one somewhere else, still gets its own.
    #[test]
    fn repeated_hits_fold_into_one_line() {
        let mut r = Run::new(3, 0);
        let at = Some(Vec3::new(10.0, 1.0, 10.0));
        for _ in 0..12 {
            r.chaos(45, "WRECKED", at);
        }
        r.chaos(30, "KNOCKDOWN", at);
        r.chaos(45, "WRECKED", Some(Vec3::new(60.0, 1.0, 10.0)));
        let lines: Vec<&str> = r.popups.iter().filter(|p| !p.big).map(|p| p.text.as_str()).collect();
        println!("{lines:?}; points {}", r.points);
        assert_eq!(lines.len(), 3, "{lines:?}");
        let (_, sum, n) = r.popups[0].tally.clone().unwrap();
        assert_eq!(n, 12);
        assert!(lines[0].starts_with("WRECKED ×12  +"), "{}", lines[0]);
        // the folded line adds up to what was scored for those twelve
        let knock_and_far: u64 = r.popups[1..].iter().filter(|p| !p.big).map(|p| p.tally.as_ref().unwrap().1).sum();
        assert_eq!(sum + knock_and_far, r.points);
    }

    /// The Shakes while flying high: one mercy stash below, not one a tick. (A review run ended with dozens of stashes
    /// and the screen full of arrows.)
    #[test]
    fn one_mercy_stash_even_when_flying_high() {
        let mut r = Run::new(7, 0);
        let spots: Vec<Vec3> = (0..400).map(|i| Vec3::new((i % 20) as f32 * 9.0 - 90.0, 0.0, (i / 20) as f32 * 9.0 - 90.0)).collect();
        let high = Vec3::new(3.0, 60.0, 3.0);
        r.tick(1.0 / 60.0, false, false, &spots, high);
        let normal = r.stashes.len();
        let mut most = 0;
        for _ in 0..600 {
            r.clock = 6.0;
            r.tick(1.0 / 60.0, false, false, &spots, high);
            most = most.max(r.stashes.len());
        }
        let mercy = r.stashes.iter().filter(|s| s.mercy).count();
        let nearest = r.stashes.iter().map(|s| Vec3::new(s.pos.x - high.x, 0.0, s.pos.z - high.z).length()).fold(f32::MAX, f32::min);
        println!("{normal} stashes in play; 10 s of the Shakes 60 m up: at most {most}, mercy {mercy}, nearest on the ground {nearest:.1} m");
        assert!(most <= LIVE_STASHES + 1, "{most} stashes");
        assert!(mercy <= 1, "{mercy} mercy stashes");
        // the promise: with the clock nearly out there's always one close by on the ground below
        assert!(nearest < 25.0, "nearest stash {nearest} m away");
        // and with the ordinary ones moved out of reach, the mercy one comes
        let far: Vec<Vec3> = spots.iter().copied().filter(|p| Vec3::new(p.x - high.x, 0.0, p.z - high.z).length() > 40.0).collect();
        let mut r = Run::new(9, 0);
        r.tick(1.0 / 60.0, false, false, &far, high);
        r.clock = 6.0;
        r.tick(1.0 / 60.0, false, false, &spots, high);
        assert_eq!(r.stashes.iter().filter(|s| s.mercy).count(), 1, "a mercy stash when nothing is near");
    }

    #[test]
    fn golden_and_laced_rates_over_many_spawns() {
        let mut r = Run::new(42, 0);
        let spots: Vec<Vec3> = (0..400).map(|i| Vec3::new((i % 20) as f32 * 9.0, 0.0, (i / 20) as f32 * 9.0)).collect();
        let (mut golden, mut laced, mut n) = (0, 0, 0);
        for _ in 0..3000 {
            r.stashes.clear();
            if let Some(s) = r.spawn_stash(&spots, Vec3::ZERO, false) {
                n += 1;
                golden += s.golden as u32;
                laced += s.laced as u32;
            }
        }
        let g = golden as f32 / n as f32;
        let l = laced as f32 / n as f32;
        println!("{n} spawns: golden {:.1}%, laced {:.1}%", g * 100.0, l * 100.0);
        assert!((g - GOLDEN).abs() < 0.015);
        assert!((l - LACED * (1.0 - GOLDEN)).abs() < 0.015);
    }

    #[test]
    fn dailies_streak_and_bank() {
        let d = dailies(20_000);
        assert_ne!(d[0], d[1]);
        assert_ne!(d[1], d[2]);
        let mut p = Profile::default();
        let mut r = Run::new(3, 0);
        r.points = 80_000;
        r.elapsed = 200.0;
        r.stats = Stats {
            knockdowns: 30,
            windows: 30,
            stashes: 9,
            booms: 5,
            max_stars: 5,
            fly: 30.0,
            fires: 10,
            cops_down: 4,
            thrown: 25,
            collapses: 2,
            ..Default::default()
        };
        let dep = r.finish(&mut p, 20_000);
        assert_eq!(dep, 1000, "10% of Ð10,000");
        assert_eq!(p.chrome, 1000);
        assert!(p.daily.done.iter().all(|x| *x));
        assert_eq!(p.streak, 1);
        let r2 = Run { stats: r.stats, points: r.points, elapsed: r.elapsed, ..Run::new(4, 0) };
        r2.finish(&mut p, 20_001);
        assert_eq!(p.streak, 2, "a second day in a row");
        let bank_in = p.chrome.min(BANK_OUT);
        assert_eq!(bank_in, 250);
    }
}
