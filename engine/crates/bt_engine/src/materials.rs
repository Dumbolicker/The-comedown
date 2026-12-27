//! Surface textures: eleven photo-sourced material sets (public domain; see `assets/pbr/SOURCES.md`) built into the
//! program and decoded at start-up into two texture arrays: colour (albedo, sRGB) and normal + roughness. Each set
//! knows how many metres one repeat covers and a few shading constants. The renderer's `Pattern` ids 1..=11 pick a
//! set (0 is a plain colour).

use image::{ImageFormat, RgbaImage};

pub struct MaterialInfo {
    pub name: &'static str,
    /// Metres one repeat of the texture covers.
    pub repeat_m: f32,
    pub normal_strength: f32,
    pub roughness_scale: f32,
    pub metallic: f32,
    albedo: &'static [u8],
    nrh: &'static [u8],
}

macro_rules! set {
    ($name:literal, $repeat:expr, $normal:expr, $rough:expr) => {
        MaterialInfo {
            name: $name,
            repeat_m: $repeat,
            normal_strength: $normal,
            roughness_scale: $rough,
            metallic: 0.0,
            albedo: include_bytes!(concat!("../assets/pbr/", $name, "_albedo.jpg")),
            nrh: include_bytes!(concat!("../assets/pbr/", $name, "_nrh.jpg")),
        }
    };
}

/// In `Pattern` order: index 0 is pattern 1.
pub const MATERIALS: [MaterialInfo; 11] = [
    set!("brick", 1.65, 1.0, 1.0),
    set!("siding", 1.2, 0.8, 1.0),
    set!("asphalt", 3.0, 0.7, 1.0),
    set!("grass", 2.0, 0.8, 1.0),
    set!("shingles", 1.0, 1.0, 1.0),
    set!("planks", 1.9, 0.8, 0.9),
    set!("tile", 1.8, 0.8, 0.75),
    set!("metal", 2.0, 0.6, 0.85),
    set!("leaves", 1.2, 1.0, 1.0),
    set!("concrete", 3.0, 0.6, 1.0),
    set!("plaster", 2.5, 0.5, 1.0),
];

/// Decoded textures with their mipmaps, ready to upload.
pub struct MaterialSet {
    /// Texels per side of the full-size level.
    pub size: u32,
    /// Per mip level, largest first: every layer's RGBA8 texels, one layer after another.
    pub albedo: Vec<Vec<u8>>,
    pub nrh: Vec<Vec<u8>>,
    /// Each layer's average colour, in linear light.
    pub means: Vec<[f32; 3]>,
}

impl MaterialSet {
    pub fn layers(&self) -> u32 {
        MATERIALS.len() as u32
    }
    pub fn mips(&self) -> u32 {
        self.albedo.len() as u32
    }
}

/// Decodes every set at `size` texels per side (a power of two up to 512; the files are 512).
pub fn load(size: u32) -> Result<MaterialSet, String> {
    let size = size.clamp(16, 512).next_power_of_two().min(512);
    let mips = size.ilog2() as usize + 1;
    let mut set = MaterialSet { size, albedo: vec![Vec::new(); mips], nrh: vec![Vec::new(); mips], means: Vec::new() };
    let table = srgb_table();
    for m in &MATERIALS {
        let a = decode(m.albedo, size).map_err(|e| format!("{} colour: {e}", m.name))?;
        let n = decode(m.nrh, size).map_err(|e| format!("{} normals: {e}", m.name))?;
        let mut sum = [0.0f64; 3];
        for px in a.pixels() {
            for k in 0..3 {
                sum[k] += table[px[k] as usize] as f64;
            }
        }
        let count = (size * size) as f64;
        set.means.push([(sum[0] / count) as f32, (sum[1] / count) as f32, (sum[2] / count) as f32]);
        push_mips(&mut set.albedo, a.into_raw(), size, Some(&table));
        push_mips(&mut set.nrh, n.into_raw(), size, None);
    }
    Ok(set)
}

fn decode(bytes: &[u8], size: u32) -> Result<RgbaImage, String> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).map_err(|e| e.to_string())?.to_rgba8();
    Ok(if img.width() != size || img.height() != size {
        image::imageops::resize(&img, size, size, image::imageops::FilterType::Triangle)
    } else {
        img
    })
}

/// sRGB byte to linear light.
fn srgb_table() -> [f32; 256] {
    let mut t = [0.0; 256];
    for (k, v) in t.iter_mut().enumerate() {
        let c = k as f32 / 255.0;
        *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    }
    t
}

fn srgb_byte(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let e = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (e * 255.0 + 0.5) as u8
}

/// Appends a layer's whole mip chain, each level a 2x2 box average of the one above (in linear light for colour).
fn push_mips(levels: &mut [Vec<u8>], mut texels: Vec<u8>, size: u32, srgb: Option<&[f32; 256]>) {
    let mut s = size as usize;
    for level in levels.iter_mut() {
        level.extend_from_slice(&texels);
        if s == 1 {
            break;
        }
        let h = s / 2;
        let mut next = vec![0u8; h * h * 4];
        for y in 0..h {
            for x in 0..h {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| texels[((y * 2 + dy) * s + x * 2 + dx) * 4 + c];
                    let o = (y * h + x) * 4 + c;
                    next[o] = match srgb {
                        Some(t) if c < 3 => srgb_byte((t[at(0, 0) as usize] + t[at(1, 0) as usize] + t[at(0, 1) as usize] + t[at(1, 1) as usize]) * 0.25),
                        _ => ((at(0, 0) as u32 + at(1, 0) as u32 + at(0, 1) as u32 + at(1, 1) as u32 + 2) / 4) as u8,
                    };
                }
            }
        }
        texels = next;
        s = h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every set decodes, has a full mip chain, and its normals point mostly out of the surface.
    #[test]
    fn every_set_decodes_with_mips() {
        let set = load(64).expect("the built-in textures decode");
        assert_eq!(set.size, 64);
        assert_eq!(set.mips(), 7);
        assert_eq!(set.albedo[0].len(), 64 * 64 * 4 * MATERIALS.len());
        assert_eq!(set.albedo[6].len(), 4 * MATERIALS.len());
        for (k, m) in MATERIALS.iter().enumerate() {
            let mean = set.means[k];
            assert!(mean.iter().all(|&v| v > 0.005 && v < 0.9), "{}: odd mean colour {mean:?}", m.name);
            // the smallest level of the normal map: x and y average near the middle (a flat surface)
            let t = &set.nrh[6][k * 4..k * 4 + 4];
            for c in 0..2 {
                assert!((t[c] as i32 - 128).abs() < 24, "{}: normals lean ({}, {})", m.name, t[0], t[1]);
            }
        }
    }
}
