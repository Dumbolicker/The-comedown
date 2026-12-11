//! Player settings: graphics presets (with an automatic resolution governor), the mixer, controls and safety options.

use bt_engine::audio::Volumes;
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
    /// (render scale, shadow map size, anti-aliasing, point lights)
    pub fn values(self) -> (f32, u32, bool, u32) {
        match self {
            Preset::Low => (0.6, 0, false, 2),
            Preset::Medium => (0.8, 1024, false, 4),
            Preset::High | Preset::Custom => (1.0, 2048, true, 8),
            Preset::Ultra => (1.0, 4096, true, 8),
        }
    }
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
        let (render_scale, shadows, anti_alias, lights) = Preset::High.values();
        Self {
            preset: Preset::High,
            auto_resolution: true,
            render_scale,
            shadows,
            anti_alias,
            lights,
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
        let (scale, shadows, aa, lights) = p.values();
        self.preset = p;
        self.render_scale = scale;
        self.shadows = shadows;
        self.anti_alias = aa;
        self.lights = lights;
    }

    /// Marks the graphics as hand-tuned when they no longer match the preset.
    pub fn touch_graphics(&mut self) {
        if self.preset != Preset::Custom && self.preset.values() != (self.render_scale, self.shadows, self.anti_alias, self.lights) {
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
        }
    }

    /// Settings read back from storage: unknown or out-of-range values are fixed, missing ones take defaults.
    pub fn sanitized(mut self) -> Self {
        let d = Settings::default();
        let fix = |v: f32, lo: f32, hi: f32, def: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
        self.render_scale = fix(self.render_scale, 0.4, 1.0, d.render_scale);
        self.shadows = [0, 1024, 2048, 4096].into_iter().min_by_key(|s| (*s as i64 - self.shadows as i64).abs()).unwrap_or(2048);
        self.lights = self.lights.min(8);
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
