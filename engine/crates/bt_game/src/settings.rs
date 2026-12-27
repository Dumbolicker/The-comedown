//! Player settings: graphics presets (with an automatic resolution governor), the mixer, controls and safety options.

use bt_engine::audio::Volumes;
use bt_engine::grade::Look;
use bt_engine::render::Quality;
use serde::{Deserialize, Serialize};

use crate::input::Bindings;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Low,
    Medium,
    High,
    Ultra,
    Custom,
}

impl Preset {
    pub const PICKS: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];
    pub fn label(self) -> &'static str {
        match self {
            Preset::Low => "Low",
            Preset::Medium => "Medium",
            Preset::High => "High",
            Preset::Ultra => "Ultra",
            Preset::Custom => "Custom",
        }
    }
    /// What the preset sets. Phones start on Low and browsers on Medium.
    pub fn values(self) -> Graphics {
        match self {
            Preset::Low => Graphics {
                render_scale: 0.6,
                shadows: 0,
                anti_alias: false,
                lights: 2,
                bloom: false,
                light_shafts: 0,
                reflections: false,
                grass: 0,
                textures: 256,
            },
            Preset::Medium => Graphics {
                render_scale: 0.8,
                shadows: 1024,
                anti_alias: false,
                lights: 4,
                bloom: true,
                light_shafts: 0,
                reflections: false,
                grass: GRASS[1],
                textures: 512,
            },
            Preset::High | Preset::Custom => Graphics {
                render_scale: 1.0,
                shadows: 2048,
                anti_alias: true,
                lights: 8,
                bloom: true,
                light_shafts: 16,
                reflections: true,
                grass: GRASS[2],
                textures: 512,
            },
            Preset::Ultra => Graphics {
                render_scale: 1.0,
                shadows: 4096,
                anti_alias: true,
                lights: 8,
                bloom: true,
                light_shafts: 24,
                reflections: true,
                grass: GRASS[3],
                textures: 512,
            },
        }
    }
}

/// Grass grid sizes (cells of 0.3 m per side): off, then out to about 14, 22 and 29 m.
pub const GRASS: [u32; 4] = [0, 96, 144, 192];
/// Light shaft march steps: off, on, high.
pub const SHAFTS: [u32; 3] = [0, 16, 24];
/// Surface texture sizes: plain colours, 256 and 512 texels.
pub const TEXTURES: [u32; 3] = [0, 256, 512];

/// The graphics values a preset sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Graphics {
    pub render_scale: f32,
    pub shadows: u32,
    pub anti_alias: bool,
    pub lights: u32,
    pub bloom: bool,
    pub light_shafts: u32,
    pub reflections: bool,
    pub grass: u32,
    pub textures: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub preset: Preset,
    /// Lowers the render scale when frames run long, and raises it back when there's headroom.
    pub auto_resolution: bool,
    pub render_scale: f32,
    pub shadows: u32,
    pub anti_alias: bool,
    pub lights: u32,
    /// Bright lights spill a soft glow.
    pub bloom: bool,
    /// Steps of the light-shaft march, 0 for off.
    pub light_shafts: u32,
    /// Reflections in puddles and polished floors.
    pub reflections: bool,
    /// Grass grid size around the camera (see `GRASS`), 0 for off.
    pub grass: u32,
    /// Surface texture size (see `TEXTURES`), 0 for plain colours.
    pub textures: u32,
    /// The colour grade: an index into `Look::PRESETS`.
    pub look: u32,
    /// Vertical field of view, degrees.
    pub fov: f32,
    pub fullscreen: bool,
    pub volumes: VolumeSettings,
    pub look_speed: f32,
    pub invert_y: bool,
    pub aim_assist: bool,
    pub rumble: bool,
    pub bindings: Bindings,
    /// Tones down strobes, the kaleidoscope, glitch bars and flashes.
    pub reduced_flashing: bool,
    /// Camera shake, 0..1.
    pub shake: f32,
    /// A gentle "take a break" note every hour of play.
    pub break_reminder: bool,
    pub ui_scale: f32,
    /// The first-launch flashing-lights warning has been shown and acknowledged.
    pub warning_seen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeSettings {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub ambience: f32,
}

impl Default for VolumeSettings {
    fn default() -> Self {
        let v = Volumes::default();
        Self { master: v.master, music: v.music, sfx: v.sfx, ambience: v.ambience }
    }
}

impl From<VolumeSettings> for Volumes {
    fn from(v: VolumeSettings) -> Self {
        Volumes { master: v.master, music: v.music, sfx: v.sfx, ambience: v.ambience }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let g = Preset::High.values();
        Self {
            preset: Preset::High,
            auto_resolution: true,
            render_scale: g.render_scale,
            shadows: g.shadows,
            anti_alias: g.anti_alias,
            lights: g.lights,
            bloom: g.bloom,
            light_shafts: g.light_shafts,
            reflections: g.reflections,
            grass: g.grass,
            textures: g.textures,
            look: 0,
            fov: 70.0,
            fullscreen: false,
            volumes: VolumeSettings::default(),
            look_speed: 1.0,
            invert_y: false,
            aim_assist: true,
            rumble: true,
            bindings: Bindings::default(),
            reduced_flashing: false,
            shake: 0.7,
            break_reminder: true,
            ui_scale: 1.0,
            warning_seen: false,
        }
    }
}

impl Settings {
    /// Phones and the browser start one step lower.
    pub fn for_device(touch: bool, web: bool) -> Self {
        let mut s = Self::default();
        if touch || web {
            s.apply_preset(if touch { Preset::Low } else { Preset::Medium });
        }
        s
    }

    pub fn apply_preset(&mut self, p: Preset) {
        self.preset = p;
        self.set_graphics(p.values());
    }

    pub fn graphics(&self) -> Graphics {
        Graphics {
            render_scale: self.render_scale,
            shadows: self.shadows,
            anti_alias: self.anti_alias,
            lights: self.lights,
            bloom: self.bloom,
            light_shafts: self.light_shafts,
            reflections: self.reflections,
            grass: self.grass,
            textures: self.textures,
        }
    }

    fn set_graphics(&mut self, g: Graphics) {
        self.render_scale = g.render_scale;
        self.shadows = g.shadows;
        self.anti_alias = g.anti_alias;
        self.lights = g.lights;
        self.bloom = g.bloom;
        self.light_shafts = g.light_shafts;
        self.reflections = g.reflections;
        self.grass = g.grass;
        self.textures = g.textures;
    }

    /// Marks the graphics as hand-tuned when they no longer match the preset.
    pub fn touch_graphics(&mut self) {
        if self.preset != Preset::Custom && self.preset.values() != self.graphics() {
            self.preset = Preset::Custom;
        }
    }

    /// The renderer quality for these settings, with the governor's current scale on top.
    pub fn quality(&self, governor_scale: f32) -> Quality {
        Quality {
            shadow_size: self.shadows,
            msaa: if self.anti_alias { 4 } else { 1 },
            render_scale: (self.render_scale * governor_scale).clamp(0.4, 1.0),
            lights: self.lights,
            bloom: self.bloom,
            volumetric: self.light_shafts,
            reflections: self.reflections,
            grass: self.grass,
            textures: self.textures,
        }
    }

    /// The chosen colour grade.
    pub fn look(&self) -> Look {
        Look::PRESETS[(self.look as usize).min(Look::PRESETS.len() - 1)]
    }

    /// Settings read back from storage: unknown or out-of-range values are fixed, missing ones take defaults.
    pub fn sanitized(mut self) -> Self {
        let d = Settings::default();
        let fix = |v: f32, lo: f32, hi: f32, def: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
        self.render_scale = fix(self.render_scale, 0.4, 1.0, d.render_scale);
        self.shadows = [0, 1024, 2048, 4096].into_iter().min_by_key(|s| (*s as i64 - self.shadows as i64).abs()).unwrap_or(2048);
        self.lights = self.lights.min(8);
        let nearest = |v: u32, opts: &[u32]| opts.iter().copied().min_by_key(|o| (*o as i64 - v as i64).abs()).unwrap_or(0);
        self.light_shafts = nearest(self.light_shafts, &SHAFTS);
        self.grass = nearest(self.grass, &GRASS);
        self.textures = nearest(self.textures, &TEXTURES);
        self.look = self.look.min(Look::PRESETS.len() as u32 - 1);
        // a named preset always means its current values (older saves lack the newer options)
        if self.preset != Preset::Custom {
            self.set_graphics(self.preset.values());
        }
        self.fov = fix(self.fov, 55.0, 100.0, d.fov);
        self.look_speed = fix(self.look_speed, 0.2, 3.0, 1.0);
        self.shake = fix(self.shake, 0.0, 1.0, d.shake);
        self.ui_scale = fix(self.ui_scale, 0.75, 1.5, 1.0);
        for v in [&mut self.volumes.master, &mut self.volumes.music, &mut self.volumes.sfx, &mut self.volumes.ambience] {
            *v = fix(*v, 0.0, 1.0, 0.7);
        }
        self
    }
}

/// Watches frame times and nudges the render scale: down 10% after 2 s of slow frames (over 18 ms), back up 5% after
/// 5 s of fast ones (under 12 ms). The scale never drops below half of the chosen one.
#[derive(Clone, Debug)]
pub struct Governor {
    pub scale: f32,
    slow: f32,
    fast: f32,
    avg_ms: f32,
}

impl Default for Governor {
    fn default() -> Self {
        Self { scale: 1.0, slow: 0.0, fast: 0.0, avg_ms: 16.7 }
    }
}

impl Governor {
    pub fn average_ms(&self) -> f32 {
        self.avg_ms
    }

    /// Feeds one frame's time; returns true when the scale changed.
    pub fn update(&mut self, frame_ms: f32, dt: f32, enabled: bool) -> bool {
        self.avg_ms += (frame_ms.min(100.0) - self.avg_ms) * 0.1;
        if !enabled {
            let changed = self.scale != 1.0;
            self.scale = 1.0;
            return changed;
        }
        if self.avg_ms > 18.0 {
            self.slow += dt;
            self.fast = 0.0;
        } else if self.avg_ms < 12.0 {
            self.fast += dt;
            self.slow = 0.0;
        } else {
            self.slow = 0.0;
            self.fast = 0.0;
        }
        if self.slow > 2.0 && self.scale > 0.5 {
            self.scale = (self.scale - 0.1).max(0.5);
            self.slow = 0.0;
            return true;
        }
        if self.fast > 5.0 && self.scale < 1.0 {
            self.scale = (self.scale + 0.05).min(1.0);
            self.fast = 0.0;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_sanitizing() {
        let mut s = Settings::default();
        s.apply_preset(Preset::Low);
        let q = s.quality(1.0);
        assert_eq!((q.shadow_size, q.msaa, q.lights), (0, 1, 2));
        let bad: Settings = serde_json::from_str(r#"{"render_scale": 7.0, "fov": -3, "shadows": 3000, "volumes": {"music": 2.0}}"#).unwrap();
        let s = bad.sanitized();
        assert_eq!(s.render_scale, 1.0);
        assert_eq!(s.fov, 55.0);
        assert_eq!(s.shadows, 2048);
        assert_eq!(s.volumes.music, 1.0);
        assert_eq!(s.volumes.sfx, VolumeSettings::default().sfx, "missing values take defaults");
    }

    /// A save from before bloom and grass existed gets its preset's values for them; hand-tuned values stay put.
    #[test]
    fn older_saves_and_custom_graphics() {
        let old: Settings = serde_json::from_str(r#"{"preset": "Low", "render_scale": 0.6, "shadows": 0, "anti_alias": false, "lights": 2}"#).unwrap();
        let s = old.sanitized();
        assert_eq!(s.graphics(), Preset::Low.values());
        assert_eq!(s.quality(1.0).grass, 0);
        let mut s = Settings { grass: GRASS[3], ..Default::default() };
        s.touch_graphics();
        assert_eq!(s.preset, Preset::Custom);
        let s = s.sanitized();
        assert_eq!(s.grass, GRASS[3]);
        let odd: Settings = serde_json::from_str(r#"{"preset": "Custom", "grass": 100, "light_shafts": 99, "look": 40}"#).unwrap();
        let s = odd.sanitized();
        assert_eq!((s.grass, s.light_shafts, s.look().name), (GRASS[1], SHAFTS[2], "Neutral"));
    }

    #[test]
    fn governor_steps_down_then_recovers() {
        let mut g = Governor::default();
        let dt = 1.0 / 30.0;
        let mut t = 0.0;
        while t < 3.0 {
            g.update(33.0, dt, true);
            t += dt;
        }
        assert!((g.scale - 0.9).abs() < 1e-4, "after 3 s of 33 ms frames: {}", g.scale);
        let mut t = 0.0;
        while t < 12.0 {
            g.update(8.0, dt, true);
            t += dt;
        }
        assert!(g.scale > 0.95, "recovers: {}", g.scale);
    }
}
