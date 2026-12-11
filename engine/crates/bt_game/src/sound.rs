//! The game's sounds, all synthesized: each event becomes a few tones for the engine's synth. Positional sounds fall
//! off with distance (60 m plays at 14%) and pan with the listener.

use bt_engine::audio::{Bus, Command, Tone, Wave, midi};
use bt_engine::physics::Vec3;
use bt_engine::rng::Rng;

pub struct Sfx {
    pub out: Vec<Command>,
    rng: Rng,
    /// Voice pitch (balloon float makes it squeaky).
    pub voice: f32,
}

impl Default for Sfx {
    fn default() -> Self {
        Self { out: Vec::new(), rng: Rng::new(0x50d), voice: 1.0 }
    }
}

use Wave::*;

impl Sfx {
    fn play(&mut self, tones: Vec<Tone>, at: Option<Vec3>, gain: f32) {
        self.out.push(Command::Play { tones, bus: Bus::Sfx, at, gain });
    }

    fn ui_tones(&mut self, tones: Vec<Tone>) {
        self.out.push(Command::Play { tones, bus: Bus::Ui, at: None, gain: 1.0 });
    }

    fn r(&mut self, lo: f32, hi: f32) -> f32 {
        self.rng.range(lo, hi)
    }

    pub fn step(&mut self, at: Vec3, run: bool) {
        let lp = self.r(700.0, 1100.0);
        let g = if run { 0.16 } else { 0.1 };
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.07, g).lp(lp).hp(120.0).env(0.002, 0.02)], Some(at), 1.0);
    }

    pub fn jump(&mut self, at: Vec3, double: bool) {
        let f = if double { 380.0 } else { 260.0 } * self.voice;
        self.play(vec![Tone::new(Sine, f, f * 2.0, 0.12, 0.1), Tone::new(Noise, 0.0, 0.0, 0.12, 0.08).hp(900.0).lp(4000.0)], Some(at), 1.0);
    }

    pub fn fly(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.4, 0.14).hp(500.0).lp(2500.0).env(0.08, 0.2), Tone::new(Sine, 200.0, 420.0, 0.35, 0.06)], Some(at), 1.0);
    }

    pub fn land(&mut self, at: Vec3, speed: f32) {
        let g = (speed / 10.0).clamp(0.15, 1.0);
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.18, 0.3 * g).lp(260.0), Tone::new(Sine, 95.0, 45.0, 0.16, 0.25 * g)], Some(at), 1.0);
    }

    pub fn whoosh(&mut self, at: Vec3) {
        let lo = self.r(1200.0, 1800.0);
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.28, 0.18).hp(lo).lp(5200.0).env(0.04, 0.12)], Some(at), 1.0);
    }

    /// Something hit something. `energy` in joules; metal clangs.
    pub fn thump(&mut self, at: Vec3, energy: f32, metal: bool) {
        let g = (energy.sqrt() / 40.0).clamp(0.08, 0.9);
        let lp = 250.0 + (energy.sqrt() * 8.0).min(1500.0);
        let mut t = vec![Tone::new(Noise, 0.0, 0.0, 0.14, 0.35 * g).lp(lp), Tone::new(Sine, 130.0, 60.0, 0.12, 0.25 * g)];
        if metal {
            let f = self.r(380.0, 620.0);
            t.push(Tone::new(Square, f, f * 0.92, 0.35, 0.07 * g).lp(2600.0).env(0.002, 0.12));
            t.push(Tone::new(Triangle, f * 2.9, f * 2.85, 0.45, 0.05 * g).env(0.002, 0.2));
        }
        self.play(t, Some(at), 1.0);
    }

    pub fn glass(&mut self, at: Vec3) {
        let mut t = vec![Tone::new(Noise, 0.0, 0.0, 0.4, 0.32).hp(2800.0).env(0.001, 0.12)];
        for k in 0..5 {
            let f = self.r(2300.0, 5600.0);
            let d = self.r(0.15, 0.5);
            t.push(Tone::new(Sine, f, f * 0.98, d, 0.05).after(k as f32 * 0.035).env(0.001, d * 0.4));
        }
        self.play(t, Some(at), 1.0);
    }

    pub fn wood(&mut self, at: Vec3) {
        let lp = self.r(900.0, 1500.0);
        self.play(
            vec![Tone::new(Noise, 0.0, 0.0, 0.26, 0.4).lp(lp).hp(180.0).env(0.001, 0.08), Tone::new(Noise, 0.0, 0.0, 0.12, 0.25).lp(480.0).after(0.05)],
            Some(at),
            1.0,
        );
    }

    pub fn boom(&mut self, at: Vec3) {
        self.play(
            vec![
                Tone::new(Noise, 0.0, 0.0, 1.8, 0.9).lp(170.0).env(0.002, 0.55),
                Tone::new(Sine, 58.0, 28.0, 1.3, 0.75).env(0.002, 0.5),
                Tone::new(Noise, 0.0, 0.0, 0.3, 0.35).hp(1800.0).env(0.001, 0.08),
                Tone::new(Noise, 0.0, 0.0, 1.4, 0.2).lp(700.0).after(0.25).env(0.2, 0.6),
            ],
            Some(at),
            1.4,
        );
    }

    pub fn collapse(&mut self, at: Vec3) {
        self.play(
            vec![
                Tone::new(Saw, 90.0, 60.0, 0.9, 0.07).lp(500.0).vib(0.04, 6.0),
                Tone::new(Noise, 0.0, 0.0, 2.4, 0.8).lp(150.0).env(0.3, 0.9).after(0.4),
                Tone::new(Noise, 0.0, 0.0, 1.3, 0.35).lp(650.0).after(0.55),
            ],
            Some(at),
            1.3,
        );
    }

    pub fn crash(&mut self, at: Vec3, energy: f32) {
        let g = (energy / 60_000.0).clamp(0.3, 1.2);
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 1.2, 0.7 * g).lp(220.0).env(0.002, 0.4), Tone::new(Sine, 70.0, 35.0, 0.8, 0.5 * g)], Some(at), 1.2);
    }

    pub fn ignite(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.6, 0.22).hp(300.0).lp(2800.0).env(0.12, 0.3), Tone::new(Sine, 80.0, 170.0, 0.5, 0.12)], Some(at), 1.0);
    }

    pub fn crackle(&mut self, at: Vec3) {
        let hp = self.r(1500.0, 3000.0);
        let d = self.r(0.0, 0.2);
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.04, 0.12).hp(hp).after(d)], Some(at), 1.0);
    }

    pub fn pickup(&mut self, golden: bool) {
        let mut t: Vec<Tone> = [72.0, 76.0, 79.0, 84.0]
            .iter()
            .enumerate()
            .map(|(k, n)| Tone::new(Square, midi(*n), midi(*n), 0.1, 0.09).lp(3200.0).after(k as f32 * 0.06))
            .collect();
        if golden {
            for k in 0..6 {
                t.push(Tone::new(Sine, midi(88.0 + k as f32 * 2.0), midi(88.0 + k as f32 * 2.0), 0.15, 0.05).after(0.25 + k as f32 * 0.04));
            }
        }
        self.ui_tones(t);
    }

    pub fn laced(&mut self) {
        self.ui_tones(vec![Tone::new(Saw, 320.0, 70.0, 1.4, 0.18).lp(900.0).vib(0.05, 5.0), Tone::new(Sine, 110.0, 55.0, 1.4, 0.15)]);
    }

    pub fn bust(&mut self) {
        let mut t = Vec::new();
        for k in 0..3 {
            t.push(Tone::new(Square, 880.0, 660.0, 0.22, 0.1).lp(2200.0).after(k as f32 * 0.24));
        }
        t.push(Tone::new(Noise, 0.0, 0.0, 0.3, 0.4).lp(300.0));
        self.ui_tones(t);
    }

    pub fn siren(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Saw, 650.0, 860.0, 0.45, 0.05).lp(1800.0), Tone::new(Saw, 860.0, 650.0, 0.45, 0.05).lp(1800.0).after(0.45)], Some(at), 1.0);
    }

    pub fn drone(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Saw, 185.0, 185.0, 0.5, 0.045).lp(1300.0).vib(0.03, 31.0).env(0.05, 0.4)], Some(at), 1.0);
    }

    pub fn holler(&mut self, at: Vec3) {
        let v = self.voice;
        self.play(
            vec![
                Tone::new(Saw, 180.0 * v, 270.0 * v, 0.4, 0.24).lp(1500.0 * v).vib(0.06, 7.0).env(0.02, 0.2),
                Tone::new(Square, 360.0 * v, 540.0 * v, 0.35, 0.06).lp(1100.0 * v),
            ],
            Some(at),
            1.2,
        );
    }

    pub fn oof(&mut self, at: Vec3, cop: bool) {
        let f = if cop { 210.0 } else { self.r(240.0, 380.0) };
        self.play(vec![Tone::new(Saw, f, f * 0.45, 0.26, 0.2).lp(1200.0).vib(0.08, 17.0), Tone::new(Noise, 0.0, 0.0, 0.14, 0.3).lp(320.0)], Some(at), 1.0);
    }

    pub fn splat(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.25, 0.45).lp(420.0), Tone::new(Saw, 210.0, 70.0, 0.3, 0.15).lp(650.0)], Some(at), 1.0);
    }

    pub fn door(&mut self, at: Vec3) {
        let f = self.r(280.0, 360.0);
        self.play(vec![Tone::new(Saw, f, f * 1.15, 0.35, 0.025).lp(900.0).vib(0.05, 9.0).env(0.05, 0.2)], Some(at), 1.0);
    }

    pub fn car(&mut self, at: Vec3) {
        self.play(vec![Tone::new(Noise, 0.0, 0.0, 0.7, 0.5).lp(900.0).env(0.002, 0.25), Tone::new(Square, 170.0, 110.0, 0.5, 0.08).lp(600.0)], Some(at), 1.1);
    }

    pub fn glitch(&mut self) {
        let f = self.r(900.0, 1600.0);
        self.ui_tones(vec![Tone::new(Square, f, 180.0, 0.08, 0.05).lp(4000.0)]);
    }

    pub fn rush(&mut self) {
        let t = [72.0, 76.0, 79.0].iter().map(|n| Tone::new(Triangle, midi(*n), midi(*n + 12.0), 0.45, 0.07).env(0.01, 0.25)).collect();
        self.ui_tones(t);
    }

    pub fn feat(&mut self) {
        let t = [76.0, 79.0, 83.0, 88.0]
            .iter()
            .enumerate()
            .map(|(k, n)| Tone::new(Triangle, midi(*n), midi(*n), 0.3, 0.08).after(k as f32 * 0.09).env(0.005, 0.2))
            .collect();
        self.ui_tones(t);
    }

    pub fn comedown(&mut self) {
        self.ui_tones(vec![Tone::new(Sine, 440.0, 200.0, 1.1, 0.09).lp(700.0)]);
    }

    pub fn heartbeat(&mut self) {
        self.ui_tones(vec![Tone::new(Sine, 62.0, 44.0, 0.12, 0.3), Tone::new(Sine, 58.0, 42.0, 0.12, 0.22).after(0.22)]);
    }

    pub fn ui_move(&mut self) {
        self.ui_tones(vec![Tone::new(Sine, 880.0, 880.0, 0.035, 0.045)]);
    }

    pub fn ui_select(&mut self) {
        self.ui_tones(vec![Tone::new(Sine, 660.0, 990.0, 0.08, 0.07)]);
    }

    pub fn ui_back(&mut self) {
        self.ui_tones(vec![Tone::new(Sine, 660.0, 440.0, 0.08, 0.06)]);
    }

    pub fn too_heavy(&mut self, at: Vec3) {
        let v = self.voice;
        self.play(vec![Tone::new(Saw, 150.0 * v, 120.0 * v, 0.4, 0.14).lp(800.0).vib(0.1, 9.0)], Some(at), 1.0);
    }
}
