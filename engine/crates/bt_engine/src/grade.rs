//! Colour grading: the scene is rendered in linear light with no upper limit (HDR); a "look" turns that into the
//! picture on screen. The look is baked on the CPU into a 32x32x32 lookup table (a 3D texture) that the post pass
//! samples once per pixel, so a look costs the same whatever it does.
//!
//! The table is indexed by log2 exposure around mid grey (0.18): from 10 stops below it to 6.5 stops above, which
//! covers deep shadow to the brightest emissive signs and fireballs. Each entry holds the final display colour
//! (sRGB-encoded): white balance, exposure, contrast, saturation, split toning, a filmic tone curve, then lift, gamma
//! and gain.
//!
//! Tone curves, all published as maths:
//! - AgX: Troy Sobotka's AgX, using Benjamin Wrensch's minimal polynomial fit ("Minimal AgX Implementation", 2023).
//! - ACES: Stephen Hill's fit of the ACES reference rendering and output transforms (BakingLab, 2016).
//! - Neutral: the Khronos PBR Neutral tone mapper (Khronos Group, 2024).

/// Entries along each side of the lookup table.
pub const LUT_SIZE: u32 = 32;
/// The table's input range in stops around mid grey (see the post shader, which must use the same numbers).
pub const EV_MIN: f32 = -10.0;
pub const EV_RANGE: f32 = 16.5;
const MID_GREY: f32 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tonemap {
    Agx,
    Aces,
    Neutral,
}

/// A grade. `Look::default()` is the game's own look; [`Look::PRESETS`] are the choices in Settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub name: &'static str,
    pub tonemap: Tonemap,
    /// Stops; +1 doubles the light.
    pub exposure: f32,
    /// -1 cool (blue) .. +1 warm (amber).
    pub temperature: f32,
    /// -1 green .. +1 magenta.
    pub tint: f32,
    /// Contrast around mid grey, as a power in log space: 1 leaves it, above 1 is punchier.
    pub contrast: f32,
    pub saturation: f32,
    /// Colour multipliers for the shadows and the highlights (split toning), 1 is neutral.
    pub shadows: [f32; 3],
    pub highlights: [f32; 3],
    /// Applied after the tone curve, in display light: lift raises blacks, gamma bends the midtones, gain scales.
    pub lift: f32,
    pub gamma: f32,
    pub gain: f32,
}

impl Look {
    /// The game's own look: the ACES film curve with a little extra exposure, rich but true to the scene.
    pub const FILMIC: Look = Look {
        name: "Filmic",
        tonemap: Tonemap::Aces,
        exposure: 0.5,
        temperature: 0.04,
        tint: 0.0,
        contrast: 1.0,
        saturation: 1.05,
        shadows: [1.0, 1.0, 1.0],
        highlights: [1.0, 1.0, 1.0],
        lift: 0.0,
        gamma: 1.0,
        gain: 1.0,
    };
    /// AgX: softer contrast and highlights that fade gently to white, like a modern camera's log profile graded.
    pub const NATURAL: Look = Look {
        name: "Natural",
        tonemap: Tonemap::Agx,
        exposure: 0.35,
        temperature: 0.06,
        tint: 0.0,
        contrast: 1.12,
        saturation: 1.22,
        shadows: [1.0, 1.0, 1.0],
        highlights: [1.0, 1.0, 1.0],
        lift: 0.0,
        gamma: 1.0,
        gain: 1.0,
    };
    /// Saturated and contrasty, like the original web build's +10% saturation and S-curve.
    pub const PUNCHY: Look = Look {
        name: "Punchy",
        tonemap: Tonemap::Aces,
        exposure: 0.5,
        temperature: 0.03,
        tint: 0.0,
        contrast: 1.12,
        saturation: 1.25,
        shadows: [1.0, 1.0, 1.02],
        highlights: [1.02, 1.0, 0.98],
        lift: 0.0,
        gamma: 1.0,
        gain: 1.0,
    };
    /// Late-afternoon warmth: amber highlights over teal shadows.
    pub const GOLDEN: Look = Look {
        name: "Golden hour",
        tonemap: Tonemap::Aces,
        exposure: 0.45,
        temperature: 0.3,
        tint: 0.03,
        contrast: 1.08,
        saturation: 1.12,
        shadows: [0.9, 1.0, 1.08],
        highlights: [1.08, 1.0, 0.9],
        // a faint film fade: black shows as about 13/255
        lift: 0.004,
        gamma: 1.0,
        gain: 1.0,
    };
    /// True colour for comparison: the neutral curve and nothing else.
    pub const NEUTRAL: Look = Look {
        name: "Neutral",
        tonemap: Tonemap::Neutral,
        exposure: 0.0,
        temperature: 0.0,
        tint: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        shadows: [1.0, 1.0, 1.0],
        highlights: [1.0, 1.0, 1.0],
        lift: 0.0,
        gamma: 1.0,
        gain: 1.0,
    };
    pub const PRESETS: [Look; 5] = [Look::FILMIC, Look::NATURAL, Look::PUNCHY, Look::GOLDEN, Look::NEUTRAL];

    /// Linear scene light to the display colour (sRGB-encoded, 0..1).
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut c = rgb.map(|v| v.max(0.0));
        // white balance: a warm/cool and a green/magenta axis, normalized so grey keeps its brightness
        let t = self.temperature.clamp(-1.0, 1.0);
        let tn = self.tint.clamp(-1.0, 1.0);
        let wb = [1.0 + 0.16 * t, 1.0 - 0.1 * tn, 1.0 - 0.16 * t];
        let wb_l = luma(wb);
        for k in 0..3 {
            c[k] *= wb[k] / wb_l * 2f32.powf(self.exposure);
        }
        // contrast in log space around mid grey, per channel on the luminance so hues hold
        let l = luma(c).max(1e-6);
        let l2 = MID_GREY * (l / MID_GREY).powf(self.contrast);
        c = c.map(|v| v * l2 / l);
        // saturation around the luminance
        let l = luma(c);
        c = c.map(|v| (l + (v - l) * self.saturation).max(0.0));
        // split toning: shadows below mid grey, highlights above, blended in stops
        let w = ((l.max(1e-6) / MID_GREY).log2() / 4.0 * 0.5 + 0.5).clamp(0.0, 1.0);
        for ((v, sh), hi) in c.iter_mut().zip(self.shadows).zip(self.highlights) {
            *v *= sh * (1.0 - w) + hi * w;
        }
        let mut d = match self.tonemap {
            Tonemap::Agx => agx(c),
            Tonemap::Aces => aces(c),
            Tonemap::Neutral => neutral(c),
        };
        for v in &mut d {
            let y = (*v + self.lift * (1.0 - *v)) * self.gain;
            *v = y.clamp(0.0, 1.0).powf(1.0 / self.gamma.max(0.1));
        }
        d.map(srgb_encode)
    }
}

impl Default for Look {
    fn default() -> Self {
        Look::FILMIC
    }
}

/// The lookup table as RGBA8 texels, red fastest, then green, then blue (a 3D texture's x, y, z).
pub fn build_lut(look: &Look) -> Vec<u8> {
    let n = LUT_SIZE as usize;
    let mut out = vec![0u8; n * n * n * 4];
    let level = |i: usize| MID_GREY * 2f32.powf(EV_MIN + EV_RANGE * i as f32 / (n - 1) as f32);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let d = look.apply([level(r), level(g), level(b)]);
                let o = ((b * n + g) * n + r) * 4;
                for k in 0..3 {
                    out[o + k] = (d[k] * 255.0 + 0.5) as u8;
                }
                out[o + 3] = 255;
            }
        }
    }
    out
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn srgb_encode(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// Column-major 3x3 times a vector (columns as given).
fn mul(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

/// AgX: inset into a wider gamut, a log2 encoding, a sigmoid, then back out; returns linear display light.
fn agx(c: [f32; 3]) -> [f32; 3] {
    const INSET: [[f32; 3]; 3] = [
        [0.842_479_06, 0.042_328_24, 0.042_375_655],
        [0.078_433_6, 0.878_468_6, 0.078_433_6],
        [0.079_223_745, 0.079_166_13, 0.879_143],
    ];
    const OUTSET: [[f32; 3]; 3] = [
        [1.196_879, -0.052_896_85, -0.052_971_635],
        [-0.098_020_88, 1.151_903_1, -0.098_043_45],
        [-0.099_029_74, -0.098_961_18, 1.151_073_7],
    ];
    const MIN_EV: f32 = -12.473_93;
    const MAX_EV: f32 = 4.026_069;
    let v = mul(INSET, c).map(|x| (x.max(1e-10).log2().clamp(MIN_EV, MAX_EV) - MIN_EV) / (MAX_EV - MIN_EV));
    let s = v.map(|x| {
        let x2 = x * x;
        let x4 = x2 * x2;
        15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232
    });
    mul(OUTSET, s).map(|x| x.max(0.0).powf(2.2))
}

/// The ACES fit: into the ACES working space, the RRT+ODT curve, back to sRGB primaries.
fn aces(c: [f32; 3]) -> [f32; 3] {
    // rows of Hill's matrices, written here as columns for `mul`
    const IN: [[f32; 3]; 3] = [[0.59719, 0.07600, 0.02840], [0.35458, 0.90834, 0.13383], [0.04823, 0.01566, 0.83777]];
    const OUT: [[f32; 3]; 3] = [[1.60475, -0.10208, -0.00327], [-0.53108, 1.10813, -0.07276], [-0.07367, -0.00605, 1.07602]];
    let v = mul(IN, c).map(|x| (x * (x + 0.024_578_6) - 0.000_090_537) / (x * (0.983_729 * x + 0.432_951) + 0.238_081));
    mul(OUT, v).map(|x| x.clamp(0.0, 1.0))
}

/// Khronos PBR Neutral: keeps hues and saturation, only compresses the highlights.
fn neutral(mut c: [f32; 3]) -> [f32; 3] {
    const START: f32 = 0.8 - 0.04;
    const DESAT: f32 = 0.15;
    let x = c[0].min(c[1]).min(c[2]);
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    c = c.map(|v| v - offset);
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < START {
        return c.map(|v| v.max(0.0));
    }
    let d = 1.0 - START;
    let new_peak = 1.0 - d * d / (peak + d - START);
    c = c.map(|v| v * new_peak / peak);
    let g = 1.0 - 1.0 / (DESAT * (peak - new_peak) + 1.0);
    c.map(|v| (v * (1.0 - g) + new_peak * g).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every look keeps a grey ramp grey (within rounding), in order, from near black to near white.
    #[test]
    fn grey_stays_grey_and_in_order() {
        for look in Look::PRESETS {
            let mut last = -1.0;
            for k in 0..=40 {
                let v = MID_GREY * 2f32.powf(-10.0 + 16.5 * k as f32 / 40.0);
                let d = look.apply([v, v, v]);
                let chroma = d[0].max(d[1]).max(d[2]) - d[0].min(d[1]).min(d[2]);
                // split toning and white balance tint greys on purpose in some looks; the neutral one must not
                if look.name == "Neutral" {
                    assert!(chroma < 0.01, "{}: grey {v} came out {d:?}", look.name);
                }
                let y = luma(d);
                assert!(y >= last - 1e-4, "{}: the ramp went down at {v}: {y} after {last}", look.name);
                last = y;
            }
            assert!(last > 0.85, "{}: the top of the range only reaches {last}", look.name);
            let black = look.apply([0.0; 3]);
            assert!(luma(black) < 0.08, "{}: black came out {black:?}", look.name);
        }
    }

    /// Mid grey lands in the middle of the display range, as a camera exposed for it would show it.
    #[test]
    fn mid_grey_reads_as_mid_grey() {
        for look in Look::PRESETS {
            let d = look.apply([MID_GREY; 3]);
            let y = luma(d);
            assert!((0.33..0.62).contains(&y), "{}: mid grey shows as {y:.3}", look.name);
        }
    }

    /// The baked table matches the look at its grid points, and its corners are black and white.
    #[test]
    fn the_table_matches_the_look() {
        let look = Look::FILMIC;
        let lut = build_lut(&look);
        let n = LUT_SIZE as usize;
        assert_eq!(lut.len(), n * n * n * 4);
        let at = |r: usize, g: usize, b: usize| {
            let o = ((b * n + g) * n + r) * 4;
            [lut[o], lut[o + 1], lut[o + 2]]
        };
        let level = |i: usize| MID_GREY * 2f32.powf(EV_MIN + EV_RANGE * i as f32 / (n - 1) as f32);
        let d = look.apply([level(20), level(9), level(27)]);
        let t = at(20, 9, 27);
        for k in 0..3 {
            assert!((t[k] as f32 / 255.0 - d[k]).abs() < 0.003);
        }
        assert!(at(0, 0, 0).iter().all(|&v| v < 20));
        assert!(at(n - 1, n - 1, n - 1).iter().all(|&v| v > 230));
    }
}
