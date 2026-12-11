//! A small synthesizer: every sound is made from oscillators, noise, envelopes and one-pole filters, so the game ships
//! no audio files. It has a mixer with master, music, effects and ambience buses; a 94 BPM procedural score that
//! follows the game's heat and comedown; an ambience bed (traffic, wind, birds); and positional effects with
//! inverse-distance falloff and equal-power panning.
//!
//! The synth runs on the audio thread. The game talks to it through [`Command`]s.

use std::f32::consts::{PI, TAU};

use crate::physics::Vec3;
use crate::rng::Rng;

/// Reference distance for falloff, metres. Closer than this a sound plays at full volume; beyond it the gain is
/// `REF / distance` (the inverse-distance law, about -6 dB per doubling), so a sound 60 m away plays at 14%.
pub const REF_DISTANCE: f32 = 8.5;
pub const BPM: f32 = 94.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Music,
    Sfx,
    Ambience,
    Ui,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub ambience: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self { master: 0.8, music: 0.55, sfx: 0.85, ambience: 0.5 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Square,
    Saw,
    Triangle,
    Noise,
}

/// One voice: an oscillator (or noise) gliding from `f0` to `f1`, shaped by an attack/decay envelope and filtered.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub wave: Wave,
    pub f0: f32,
    pub f1: f32,
    pub dur: f32,
    pub attack: f32,
    /// Exponential decay time constant; the envelope also fades linearly to zero at `dur`.
    pub decay: f32,
    pub gain: f32,
    /// One-pole low-pass cutoff, Hz (0: off).
    pub lowpass: f32,
    /// One-pole high-pass cutoff, Hz (0: off).
    pub highpass: f32,
    /// Vibrato depth (fraction of the frequency) and rate (Hz).
    pub vibrato: (f32, f32),
    /// Seconds to wait before starting.
    pub delay: f32,
}

impl Tone {
    pub const fn new(wave: Wave, f0: f32, f1: f32, dur: f32, gain: f32) -> Self {
        Self { wave, f0, f1, dur, attack: 0.004, decay: dur * 0.5, gain, lowpass: 0.0, highpass: 0.0, vibrato: (0.0, 0.0), delay: 0.0 }
    }
    pub const fn lp(mut self, hz: f32) -> Self {
        self.lowpass = hz;
        self
    }
    pub const fn hp(mut self, hz: f32) -> Self {
        self.highpass = hz;
        self
    }
    pub const fn env(mut self, attack: f32, decay: f32) -> Self {
        self.attack = attack;
        self.decay = decay;
        self
    }
    pub const fn after(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }
    pub const fn vib(mut self, depth: f32, rate: f32) -> Self {
        self.vibrato = (depth, rate);
        self
    }
}

/// Messages from the game to the audio thread.
#[derive(Clone, Debug)]
pub enum Command {
    /// Play tones together. `at` is a world position (None: not positional, such as UI sounds).
    Play {
        tones: Vec<Tone>,
        bus: Bus,
        at: Option<Vec3>,
        gain: f32,
    },
    Listener {
        pos: Vec3,
        right: Vec3,
    },
    Volumes(Volumes),
    /// Music intensity 0..1 (heat), comedown 0..1, and whether the score plays at all.
    Music {
        intensity: f32,
        comedown: f32,
        on: bool,
    },
    /// Ambience level 0..1 (lower indoors).
    Ambience(f32),
    /// Slow-motion factor for the score's pitch and tempo (1 = normal).
    TimeScale(f32),
}

/// Gain and pan (-1 left .. 1 right) for a sound at `src` heard at `listener` facing so that `right` is its right.
pub fn spatial(listener: Vec3, right: Vec3, src: Vec3) -> (f32, f32) {
    let d = src - listener;
    let dist = d.length();
    let gain = if dist <= REF_DISTANCE { 1.0 } else { REF_DISTANCE / dist };
    let pan = if dist < 0.5 { 0.0 } else { (d.dot(right) / dist).clamp(-1.0, 1.0) * 0.85 };
    (gain, pan)
}

/// Equal-power pan law: left and right gains for a pan in -1..1.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    (a.cos(), a.sin())
}

#[derive(Clone, Copy)]
struct Voice {
    tone: Tone,
    t: f32,
    phase: f32,
    lp: f32,
    hp_in: f32,
    hp_out: f32,
    gl: f32,
    gr: f32,
    bus: Bus,
}

/// Midi note to Hz.
pub fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

struct Score {
    step: u32,
    until_step: f32,
    intensity: f32,
    comedown: f32,
    on: bool,
}

pub struct Synth {
    pub sample_rate: f32,
    voices: Vec<Voice>,
    volumes: Volumes,
    listener: Vec3,
    right: Vec3,
    score: Score,
    time_scale: f32,
    ambience: f32,
    amb_lp: [f32; 3],
    bird_timer: f32,
    rng: Rng,
    /// Peak absolute sample of the last rendered block, for tests and meters.
    pub last_peak: f32,
    /// The output limiter: a short delay line, so the gain is already down when a peak arrives.
    lim_buf: Vec<[f32; 2]>,
    lim_i: usize,
    lim_target: f32,
    lim_hold: usize,
    lim_gain: f32,
    /// The lowest limiter gain in the last rendered block (1: it didn't act), for tests and meters.
    pub last_reduction: f32,
}

const MAX_VOICES: usize = 96;
/// Make-up gain ahead of the limiter (+3.3 dB): with the default volumes a run measures about -23 LUFS integrated, inside
/// the -24 +/-2 LKFS home-platform target (ITU-R BS.2434), while the limiter keeps stacked explosions under the ceiling.
/// Phones add their own trim on top (see the game's audio frame) for the -18 portable target.
pub const MAKEUP: f32 = 1.46;
/// The limiter's ceiling: -1 dBFS (sample peak), the maximum peak the mobile loudness guidance asks for.
pub const CEILING: f32 = 0.891;

/// The safety behind the limiter: straight up to 0.95, then bent smoothly so nothing passes 1.0.
fn knee(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.95 { x } else { x.signum() * (0.95 + 0.05 * ((a - 0.95) / 0.05).tanh()) }
}
/// Look-ahead, samples at 48 kHz (1.3 ms).
const LOOKAHEAD: usize = 64;

impl Synth {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            voices: Vec::with_capacity(MAX_VOICES),
            volumes: Volumes::default(),
            listener: Vec3::ZERO,
            right: Vec3::X,
            score: Score { step: 0, until_step: 0.0, intensity: 0.0, comedown: 0.0, on: false },
            time_scale: 1.0,
            ambience: 0.0,
            amb_lp: [0.0; 3],
            bird_timer: 2.0,
            rng: Rng::new(0xb0b),
            last_peak: 0.0,
            lim_buf: vec![[0.0; 2]; LOOKAHEAD],
            lim_i: 0,
            lim_target: 1.0,
            lim_hold: 0,
            lim_gain: 1.0,
            last_reduction: 1.0,
        }
    }

    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }

    pub fn handle(&mut self, cmd: Command) {
        match cmd {
            Command::Play { tones, bus, at, gain } => {
                let (g, pan) = match at {
                    Some(p) => spatial(self.listener, self.right, p),
                    None => (1.0, 0.0),
                };
                self.start(&tones, bus, g * gain, pan);
            }
            Command::Listener { pos, right } => {
                self.listener = pos;
                self.right = if right.length_squared() > 1e-6 { right.normalize() } else { Vec3::X };
            }
            Command::Volumes(v) => self.volumes = v,
            Command::Music { intensity, comedown, on } => {
                self.score.intensity = intensity.clamp(0.0, 1.0);
                self.score.comedown = comedown.clamp(0.0, 1.0);
                self.score.on = on;
            }
            Command::Ambience(a) => self.ambience = a.clamp(0.0, 1.0),
            Command::TimeScale(s) => self.time_scale = s.clamp(0.2, 2.0),
        }
    }

    fn start(&mut self, tones: &[Tone], bus: Bus, gain: f32, pan: f32) {
        if gain < 0.003 {
            return;
        }
        let (l, r) = pan_gains(pan);
        for t in tones {
            if self.voices.len() >= MAX_VOICES {
                // steal the quietest-looking (oldest relative to its length) voice
                if let Some((i, _)) = self.voices.iter().enumerate().max_by(|a, b| (a.1.t / a.1.tone.dur).total_cmp(&(b.1.t / b.1.tone.dur))) {
                    self.voices.swap_remove(i);
                }
            }
            self.voices.push(Voice { tone: *t, t: -t.delay, phase: self.rng.f32(), lp: 0.0, hp_in: 0.0, hp_out: 0.0, gl: l * gain, gr: r * gain, bus });
        }
    }

    fn bus_gain(&self, bus: Bus) -> f32 {
        let v = &self.volumes;
        v.master
            * match bus {
                Bus::Music => v.music,
                Bus::Sfx | Bus::Ui => v.sfx,
                Bus::Ambience => v.ambience,
            }
    }

    /// The score: one 16th-note step. A minor, i-VI-III-VII (Am F C G), a bar per chord.
    fn score_step(&mut self) {
        let s = self.score.step;
        self.score.step = s.wrapping_add(1);
        let i = self.score.intensity;
        let cd = self.score.comedown;
        let in_bar = s % 16;
        let bar = (s / 16) % 4;
        let roots = [57.0, 53.0, 48.0, 55.0]; // A3 F3 C3 G3
        let thirds = [3.0, 4.0, 4.0, 4.0];
        let root = roots[bar as usize] - 12.0 * cd * 0.08;
        let mut tones: Vec<Tone> = Vec::new();
        let lp_all = 9000.0 - 7500.0 * cd;
        // kick on 1 and 3, plus the "and" of 3 when it's hot
        if in_bar == 0 || in_bar == 8 || (i > 0.55 && in_bar == 10) {
            tones.push(Tone::new(Wave::Sine, 140.0, 42.0, 0.32, 0.9).env(0.002, 0.09));
        }
        if cd < 0.5 {
            if i > 0.25 && (in_bar == 4 || in_bar == 12) {
                tones.push(Tone::new(Wave::Noise, 0.0, 0.0, 0.18, 0.32).env(0.001, 0.05).hp(900.0).lp(lp_all));
                tones.push(Tone::new(Wave::Triangle, 220.0, 160.0, 0.08, 0.25).env(0.001, 0.03));
            }
            let hat_every = if i > 0.75 { 1 } else { 2 };
            if i > 0.12 && in_bar.is_multiple_of(hat_every) {
                let accent = if in_bar % 4 == 2 { 1.0 } else { 0.6 };
                tones.push(Tone::new(Wave::Noise, 0.0, 0.0, 0.05, 0.08 * accent).env(0.001, 0.012).hp(7000.0));
            }
        }
        // bass on 1, the "and" of 2, and 4
        if in_bar == 0 || in_bar == 6 || in_bar == 12 {
            let n = root - 12.0 + if in_bar == 12 { 7.0 } else { 0.0 };
            tones.push(Tone::new(Wave::Saw, midi(n), midi(n), 0.3, 0.22).env(0.004, 0.12).lp(380.0 + 600.0 * i - 250.0 * cd));
        }
        // pad: a soft triad at the top of each bar
        if in_bar == 0 {
            for (k, iv) in [0.0, thirds[bar as usize], 7.0].iter().enumerate() {
                let f = midi(root + iv);
                tones.push(Tone::new(Wave::Triangle, f, f, 2.4, 0.06).env(0.35, 1.4).lp(1800.0 - 1200.0 * cd).vib(0.004 + 0.01 * cd, 4.5 + k as f32));
            }
        }
        // arpeggio when the heat is up
        if i > 0.6 && cd < 0.3 && in_bar % 2 == 1 {
            let pattern = [0.0, 7.0, 12.0, thirds[bar as usize] + 12.0];
            let n = root + 12.0 + pattern[((in_bar / 2) % 4) as usize];
            tones.push(Tone::new(Wave::Square, midi(n), midi(n), 0.12, 0.05).env(0.002, 0.05).lp(3200.0));
        }
        if !tones.is_empty() {
            self.start(&tones, Bus::Music, 1.0, 0.0);
        }
    }

    /// Renders interleaved stereo samples into `out` (length a multiple of 2).
    pub fn render(&mut self, out: &mut [f32]) {
        let sr = self.sample_rate;
        let dt = 1.0 / sr;
        let mut peak: f32 = 0.0;
        let mut reduction: f32 = 1.0;
        // the limiter's gain gets where it's going within the look-ahead, and lets go over about 150 ms
        let attack = 1.0 - (-5.0 / LOOKAHEAD as f32).exp();
        let release = 1.0 - (-dt / 0.15).exp();
        let gains = [self.bus_gain(Bus::Music), self.bus_gain(Bus::Sfx), self.bus_gain(Bus::Ambience), self.bus_gain(Bus::Ui)];
        let amb_gain = gains[2] * self.ambience;
        for frame in out.chunks_exact_mut(2) {
            // score clock
            if self.score.on {
                self.score.until_step -= dt * self.time_scale * (1.0 - 0.18 * self.score.comedown);
                if self.score.until_step <= 0.0 {
                    self.score.until_step += 60.0 / BPM / 4.0;
                    self.score_step();
                }
            }
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let mut k = 0;
            while k < self.voices.len() {
                let v = &mut self.voices[k];
                v.t += dt;
                if v.t < 0.0 {
                    k += 1;
                    continue;
                }
                if v.t >= v.tone.dur {
                    self.voices.swap_remove(k);
                    continue;
                }
                let tn = &v.tone;
                let u = v.t / tn.dur;
                let mut f = tn.f0 + (tn.f1 - tn.f0) * u;
                if tn.vibrato.0 > 0.0 {
                    f *= 1.0 + tn.vibrato.0 * (TAU * tn.vibrato.1 * v.t).sin();
                }
                if v.bus == Bus::Music {
                    f *= self.time_scale.powf(0.5);
                }
                v.phase = (v.phase + f * dt).fract();
                let p = v.phase;
                let mut s = match tn.wave {
                    Wave::Sine => (TAU * p).sin(),
                    Wave::Square => {
                        if p < 0.5 {
                            0.7
                        } else {
                            -0.7
                        }
                    }
                    Wave::Saw => 2.0 * p - 1.0,
                    Wave::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
                    Wave::Noise => self.rng.f32() * 2.0 - 1.0,
                };
                if tn.lowpass > 0.0 {
                    let a = 1.0 - (-TAU * tn.lowpass / sr).exp();
                    v.lp += a * (s - v.lp);
                    s = v.lp;
                }
                if tn.highpass > 0.0 {
                    let rc = 1.0 / (TAU * tn.highpass);
                    let a = rc / (rc + dt);
                    let o = a * (v.hp_out + s - v.hp_in);
                    v.hp_in = s;
                    v.hp_out = o;
                    s = o;
                }
                let attack = if tn.attack > 0.0 { (v.t / tn.attack).min(1.0) } else { 1.0 };
                let env = attack * (-(v.t - tn.attack).max(0.0) / tn.decay.max(1e-4)).exp() * (1.0 - u);
                let g = tn.gain * env * gains[v.bus as usize];
                l += s * g * v.gl;
                r += s * g * v.gr;
                k += 1;
            }
            // ambience bed: traffic rumble and wind from filtered noise
            if amb_gain > 0.0005 {
                let n = self.rng.f32() * 2.0 - 1.0;
                self.amb_lp[0] += 0.004 * (n - self.amb_lp[0]);
                self.amb_lp[1] += 0.0006 * (self.amb_lp[0] - self.amb_lp[1]);
                let n2 = self.rng.f32() * 2.0 - 1.0;
                self.amb_lp[2] += 0.02 * (n2 - self.amb_lp[2]);
                let rumble = self.amb_lp[1] * 3.2 + self.amb_lp[0] * 0.5;
                let wind = self.amb_lp[2] * 0.12;
                l += (rumble + wind) * amb_gain * 0.35;
                r += (rumble * 0.9 - wind) * amb_gain * 0.35;
            }
            // make-up gain, then a look-ahead peak limiter: the gain needed for the newest sample is held for the
            // look-ahead and eased toward, so it is already down when that sample comes out of the delay line
            let (l, r) = (l * MAKEUP, r * MAKEUP);
            let level = l.abs().max(r.abs());
            let need = if level > CEILING { CEILING / level } else { 1.0 };
            if need <= self.lim_target {
                self.lim_target = need;
                self.lim_hold = LOOKAHEAD;
            } else if self.lim_hold > 0 {
                self.lim_hold -= 1;
            } else {
                self.lim_target += (need - self.lim_target) * release;
            }
            let k = if self.lim_target < self.lim_gain { attack } else { 1.0 };
            self.lim_gain += (self.lim_target - self.lim_gain) * k;
            let [dl, dr] = std::mem::replace(&mut self.lim_buf[self.lim_i], [l, r]);
            self.lim_i = (self.lim_i + 1) % LOOKAHEAD;
            reduction = reduction.min(self.lim_gain);
            // and a knee behind it, for anything the limiter couldn't catch in time
            let (l, r) = (knee(dl * self.lim_gain), knee(dr * self.lim_gain));
            frame[0] = l;
            frame[1] = r;
            peak = peak.max(l.abs()).max(r.abs());
        }
        self.last_reduction = reduction;
        // birds: a chirp every few seconds while there's ambience
        let block = out.len() as f32 / 2.0 / sr;
        self.bird_timer -= block;
        if self.bird_timer <= 0.0 {
            self.bird_timer = self.rng.range(1.5, 5.0);
            if self.ambience > 0.2 {
                let base = self.rng.range(2600.0, 4200.0);
                let n = 2 + self.rng.below(3);
                let chirps: Vec<Tone> = (0..n).map(|k| Tone::new(Wave::Sine, base, base * 1.35, 0.07, 0.05).env(0.005, 0.03).after(k as f32 * 0.11)).collect();
                let pan = self.rng.range(-0.8, 0.8);
                self.start(&chirps, Bus::Ambience, self.ambience, pan);
            }
        }
        self.last_peak = peak;
    }
}

/// A two-pole IIR filter section (direct form I).
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    const fn new(b: [f64; 3], a: [f64; 2]) -> Self {
        Self { b, a, x: [0.0; 2], y: [0.0; 2] }
    }

    fn run(&mut self, v: f64) -> f64 {
        let o = self.b[0] * v + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [v, self.x[0]];
        self.y = [o, self.y[0]];
        o
    }
}

/// A loudness meter after ITU-R BS.1770-4 for stereo at 48 kHz: K-weighting (the head's high-shelf and a low cut),
/// mean square in 100 ms steps, 400 ms blocks with 75% overlap, gated at -70 LUFS and then 10 LU under the ungated
/// level. LUFS and LKFS are the same unit.
pub struct Loudness {
    k: [[Biquad; 2]; 2],
    acc: f64,
    n: usize,
    /// Mean square per 100 ms, both channels summed (the standard weights left and right 1.0).
    steps: Vec<f64>,
}

impl Default for Loudness {
    fn default() -> Self {
        Self::new()
    }
}

impl Loudness {
    pub fn new() -> Self {
        let shelf = Biquad::new([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]);
        let low_cut = Biquad::new([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]);
        Self { k: [[shelf, low_cut]; 2], acc: 0.0, n: 0, steps: Vec::new() }
    }

    /// Adds interleaved stereo samples at 48 kHz.
    pub fn push(&mut self, interleaved: &[f32]) {
        for f in interleaved.chunks_exact(2) {
            for (c, &v) in f.iter().enumerate() {
                let [a, b] = &mut self.k[c];
                let w = b.run(a.run(v as f64));
                self.acc += w * w;
            }
            self.n += 1;
            if self.n == 4800 {
                self.steps.push(self.acc / 4800.0);
                self.acc = 0.0;
                self.n = 0;
            }
        }
    }

    fn lufs(z: f64) -> f64 {
        -0.691 + 10.0 * z.max(1e-12).log10()
    }

    /// Mean squares of every window of `len` steps, sliding one step (100 ms) at a time.
    fn windows(&self, len: usize) -> Vec<f64> {
        if self.steps.len() < len {
            return Vec::new();
        }
        self.steps.windows(len).map(|w| w.iter().sum::<f64>() / len as f64).collect()
    }

    /// Integrated (programme) loudness so far, LUFS; -70 if it's all silence.
    pub fn integrated(&self) -> f32 {
        let blocks: Vec<f64> = self.windows(4).into_iter().filter(|&z| Self::lufs(z) > -70.0).collect();
        if blocks.is_empty() {
            return -70.0;
        }
        let gate = Self::lufs(blocks.iter().sum::<f64>() / blocks.len() as f64) - 10.0;
        let kept: Vec<f64> = blocks.into_iter().filter(|&z| Self::lufs(z) > gate).collect();
        Self::lufs(kept.iter().sum::<f64>() / kept.len().max(1) as f64) as f32
    }

    /// The loudest 3 s stretch (short-term loudness), LUFS.
    pub fn short_term_max(&self) -> f32 {
        self.windows(30).into_iter().map(Self::lufs).fold(-70.0, f64::max) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falloff_and_pan() {
        let (g10, _) = spatial(Vec3::ZERO, Vec3::X, Vec3::new(0.0, 0.0, 5.0));
        let (g60, _) = spatial(Vec3::ZERO, Vec3::X, Vec3::new(0.0, 0.0, 60.0));
        let (_, pan_r) = spatial(Vec3::ZERO, Vec3::X, Vec3::new(20.0, 0.0, 0.0));
        let (_, pan_l) = spatial(Vec3::ZERO, Vec3::X, Vec3::new(-20.0, 0.0, 0.0));
        println!("gain at 5 m {g10:.2}, at 60 m {g60:.3}; pan right {pan_r:.2}, left {pan_l:.2}");
        assert_eq!(g10, 1.0);
        assert!((g60 - 0.1417).abs() < 0.002, "60 m plays at {g60}");
        assert!(pan_r > 0.8 && pan_l < -0.8);
        // equal power: the total power stays the same across the pan range
        for p in [-1.0, -0.3, 0.0, 0.6, 1.0] {
            let (l, r) = pan_gains(p);
            assert!((l * l + r * r - 1.0).abs() < 1e-5);
        }
    }

    /// Ten explosions at once stay under the ceiling with the limiter doing the work (not the clip), and a lone quiet
    /// sound passes at the make-up gain, untouched.
    #[test]
    fn the_limiter_holds_the_ceiling_and_leaves_quiet_sounds_alone() {
        let sr = 48_000.0;
        let boom = || Tone::new(Wave::Noise, 0.0, 0.0, 0.8, 0.9).lp(900.0).env(0.002, 0.3);
        let mut s = Synth::new(sr);
        s.handle(Command::Volumes(Volumes { master: 1.0, music: 1.0, sfx: 1.0, ambience: 0.0 }));
        for _ in 0..10 {
            s.handle(Command::Play { tones: vec![boom(), Tone::new(Wave::Sine, 60.0, 40.0, 0.8, 0.9)], bus: Bus::Sfx, at: None, gain: 1.0 });
        }
        let mut buf = vec![0.0f32; 2 * 4800];
        let (mut peak, mut least) = (0.0f32, 1.0f32);
        for _ in 0..10 {
            s.render(&mut buf);
            peak = peak.max(s.last_peak);
            least = least.min(s.last_reduction);
        }
        // a quiet beep on its own, after everything has let go
        let mut q = Synth::new(sr);
        q.handle(Command::Volumes(Volumes { master: 1.0, music: 1.0, sfx: 1.0, ambience: 0.0 }));
        q.handle(Command::Play { tones: vec![Tone::new(Wave::Sine, 440.0, 440.0, 0.5, 0.1).env(0.01, 10.0)], bus: Bus::Sfx, at: None, gain: 1.0 });
        let mut b2 = vec![0.0f32; 2 * 4800];
        q.render(&mut b2);
        let qpeak = q.last_peak;
        println!(
            "10 booms at once: peak {peak:.3}, limiter down to {least:.3} ({:.1} dB); a quiet beep: peak {qpeak:.3}, limiter {:.3}",
            20.0 * least.log10(),
            q.last_reduction
        );
        assert!(peak <= 1.0, "peak {peak}");
        assert!(peak > CEILING - 0.05 && peak < CEILING + 0.04, "the limiter should hold it at the ceiling, peak {peak}");
        assert!(least < 0.5, "the limiter should have acted");
        assert_eq!(q.last_reduction, 1.0, "a quiet sound shouldn't move the limiter");
        // the beep: gain 0.1 x make-up, panned centre (equal power: x 0.707), passed straight through
        let want = 0.1 * MAKEUP * std::f32::consts::FRAC_1_SQRT_2;
        assert!((qpeak - want).abs() < want * 0.03, "quiet beep peak {qpeak}, expected {want}");
    }

    /// The meter against BS.1770's own calibration: a 997 Hz sine at 0 dBFS in one channel reads -3.01 LUFS; in both,
    /// 0. At -20 dBFS in both it reads -20, and silence stays out of the measurement.
    #[test]
    fn the_loudness_meter_reads_the_standard_tones() {
        let sine = |amp: f32, left: bool, right: bool, secs: f32| -> Vec<f32> {
            let n = (48_000.0 * secs) as usize;
            (0..n)
                .flat_map(|i| {
                    let v = amp * (TAU * 997.0 * i as f32 / 48_000.0).sin();
                    [if left { v } else { 0.0 }, if right { v } else { 0.0 }]
                })
                .collect()
        };
        let read = |buf: &[f32]| {
            let mut m = Loudness::new();
            m.push(buf);
            m.integrated()
        };
        let one = read(&sine(1.0, true, false, 5.0));
        let both = read(&sine(1.0, true, true, 5.0));
        let quiet = read(&sine(0.1, true, true, 5.0));
        // ten seconds of silence then the quiet tone: the gate keeps the silence out
        let mut gated = vec![0.0f32; 2 * 48_000 * 10];
        gated.extend(sine(0.1, true, true, 5.0));
        let with_silence = read(&gated);
        println!("997 Hz: one channel at 0 dBFS {one:.2} LUFS, both {both:.2}, both at -20 dBFS {quiet:.2}, after 10 s of silence {with_silence:.2}");
        assert!((one + 3.01).abs() < 0.1, "one channel read {one}");
        assert!(both.abs() < 0.1, "both channels read {both}");
        assert!((quiet + 20.0).abs() < 0.1, "-20 dBFS read {quiet}");
        assert!((with_silence - quiet).abs() < 0.2, "silence should be gated out: {with_silence} vs {quiet}");
    }

    #[test]
    fn score_plays_at_94_bpm_and_stays_in_range() {
        let sr = 48_000.0;
        let mut s = Synth::new(sr);
        s.handle(Command::Volumes(Volumes { master: 1.0, music: 1.0, sfx: 1.0, ambience: 1.0 }));
        s.handle(Command::Music { intensity: 0.8, comedown: 0.0, on: true });
        s.handle(Command::Ambience(1.0));
        let mut buf = vec![0.0f32; 2 * 4800];
        let mut peak: f32 = 0.0;
        let mut energy = 0.0f64;
        let secs = 60.0 / BPM * 16.0; // four bars
        let blocks = (secs * sr / 4800.0).ceil() as usize;
        for _ in 0..blocks {
            s.render(&mut buf);
            peak = peak.max(s.last_peak);
            energy += buf.iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
        }
        let rms = (energy / (blocks * buf.len()) as f64).sqrt();
        // 16 steps per bar
        println!("four bars at {BPM} BPM: {} steps, rms {rms:.3}, peak {peak:.2}", s.score.step);
        assert!((s.score.step as i32 - 64).abs() <= 1, "steps {}", s.score.step);
        assert!(peak <= 1.0 && rms > 0.01, "rms {rms} peak {peak}");
        // with everything muted it's silent (once the limiter's 1.3 ms look-ahead has played out)
        s.handle(Command::Volumes(Volumes { master: 0.0, ..Volumes::default() }));
        s.render(&mut buf);
        s.render(&mut buf);
        assert!(s.last_peak < 1e-6);
    }
}
