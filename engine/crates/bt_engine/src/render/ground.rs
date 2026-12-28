//! The ground mask that grass and litter grow from, read from the static scenery. Each texel keeps the topmost
//! surface at ground level over it: grass lots and fields grow grass (and pass on their colour), paving gathers
//! litter, and anything else on the ground (floors, walls, paths, footings) grows nothing.

use super::{DrawItem, Pattern, Shape};
use crate::physics::Vec3;

/// The mask's alpha for grass; litter is `LITTER + centimetres of height` (up to 191); 0 grows nothing.
pub(super) const GRASS: u8 = 255;
pub(super) const LITTER: u8 = 64;
/// Metres per texel at the finest, the most texels on a side, and the widest the mask gets. A town wider than
/// 320 m gets coarser texels rather than a bigger texture.
const TEXEL: f32 = 0.25;
const MAX_TEXELS: f32 = 1280.0;
const MAX_SIDE: f32 = 420.0;

pub(super) struct GroundMask {
    /// World x and z of texel (0, 0)'s corner.
    pub origin: [f32; 2],
    /// Metres per texel.
    pub texel: f32,
    pub size: u32,
    /// RGBA8 rows: the ground's colour (sRGB) and what grows there.
    pub texels: Vec<u8>,
}

impl GroundMask {
    pub fn empty() -> Self {
        Self { origin: [0.0; 2], texel: 1.0, size: 1, texels: vec![0; 4] }
    }

    pub fn build(items: &[DrawItem]) -> Self {
        // everything that stands on the ground, lowest top first, so higher surfaces cover lower ones
        let mut on_ground: Vec<(f32, &DrawItem, [f32; 4])> = Vec::new();
        let mut paved = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for it in items {
            if matches!(it.shape, Shape::Capsule { .. } | Shape::Mesh(_)) {
                continue;
            }
            let (lo, hi) = bounds(it);
            if lo.y > 0.3 {
                continue;
            }
            if matches!(it.pattern, Pattern::Asphalt | Pattern::Concrete) && hi.y < 0.3 {
                paved = [paved[0].min(lo.x), paved[1].min(lo.z), paved[2].max(hi.x), paved[3].max(hi.z)];
            }
            on_ground.push((hi.y, it, [lo.x, lo.z, hi.x, hi.z]));
        }
        if on_ground.is_empty() {
            return Self::empty();
        }
        if paved[0] > paved[2] {
            // no paving: centre on everything instead
            for (_, _, b) in &on_ground {
                paved = [paved[0].min(b[0]), paved[1].min(b[1]), paved[2].max(b[2]), paved[3].max(b[3])];
            }
        }
        // the town plus a margin of the fields around it
        let side = ((paved[2] - paved[0]).max(paved[3] - paved[1]) + 80.0).min(MAX_SIDE);
        let center = [(paved[0] + paved[2]) * 0.5, (paved[1] + paved[3]) * 0.5];
        let texel = (side / MAX_TEXELS).max(TEXEL);
        let size = (side / texel).ceil() as u32;
        let origin = [center[0] - size as f32 * texel * 0.5, center[1] - size as f32 * texel * 0.5];
        on_ground.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut texels = vec![0u8; (size * size * 4) as usize];
        let n = size as i32;
        for (top, it, b) in on_ground {
            let kind = match it.pattern {
                Pattern::Grass if top < 0.3 => GRASS,
                Pattern::Asphalt | Pattern::Concrete if top < 0.3 => LITTER + (top * 100.0).round().clamp(0.0, 127.0) as u8,
                _ => 0,
            };
            let color = [srgb_byte(it.color[0]), srgb_byte(it.color[1]), srgb_byte(it.color[2]), kind];
            let inv = it.rotation.inverse();
            let half = it.scale * 0.5;
            let round = matches!(it.shape, Shape::Ball | Shape::Cylinder | Shape::Cone);
            let x0 = (((b[0] - origin[0]) / texel).floor() as i32).max(0);
            let z0 = (((b[1] - origin[1]) / texel).floor() as i32).max(0);
            let x1 = (((b[2] - origin[0]) / texel).ceil() as i32).min(n);
            let z1 = (((b[3] - origin[1]) / texel).ceil() as i32).min(n);
            for z in z0..z1 {
                for x in x0..x1 {
                    let p = Vec3::new(origin[0] + (x as f32 + 0.5) * texel, it.position.y, origin[1] + (z as f32 + 0.5) * texel);
                    let l = inv * (p - it.position);
                    let inside = if round { (l.x / half.x).powi(2) + (l.z / half.z).powi(2) <= 1.0 } else { l.x.abs() <= half.x && l.z.abs() <= half.z };
                    if inside {
                        let o = ((z * n + x) * 4) as usize;
                        texels[o..o + 4].copy_from_slice(&color);
                    }
                }
            }
        }
        Self { origin, texel, size, texels }
    }

    /// What grows at a world point (the mask's alpha), for tests.
    #[cfg(test)]
    pub fn kind_at(&self, x: f32, z: f32) -> u8 {
        let tx = ((x - self.origin[0]) / self.texel).floor() as i64;
        let tz = ((z - self.origin[1]) / self.texel).floor() as i64;
        if tx < 0 || tz < 0 || tx >= self.size as i64 || tz >= self.size as i64 {
            return 0;
        }
        self.texels[((tz * self.size as i64 + tx) * 4 + 3) as usize]
    }
}

/// World-space bounds of an item's unit mesh (every shape fits the unit cube around its centre).
fn bounds(it: &DrawItem) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for k in 0..8 {
        let c = Vec3::new(if k & 1 == 0 { -0.5 } else { 0.5 }, if k & 2 == 0 { -0.5 } else { 0.5 }, if k & 4 == 0 { -0.5 } else { 0.5 });
        let p = it.position + it.rotation * (c * it.scale);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn srgb_byte(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let e = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (e * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Quat;

    /// Grass grows on the lawn but not on the floor laid over it; the sidewalk gets litter at its own height.
    #[test]
    fn higher_surfaces_cover_lower_ones() {
        let lawn = DrawItem::cuboid(Vec3::new(0.0, 0.005, 0.0), Vec3::new(20.0, 0.02, 20.0), [0.2, 0.4, 0.1, 1.0]).pattern(Pattern::Grass);
        let floor = DrawItem::cuboid(Vec3::new(4.0, 0.02, 4.0), Vec3::new(6.0, 0.04, 6.0), [0.5, 0.4, 0.3, 1.0]).pattern(Pattern::Planks);
        let walk = DrawItem::cuboid(Vec3::new(0.0, 0.075, -11.25), Vec3::new(20.0, 0.15, 2.5), [0.6, 0.6, 0.6, 1.0]).pattern(Pattern::Concrete);
        let canopy = DrawItem::new(Shape::Ball, Vec3::new(-5.0, 4.0, -5.0), Quat::IDENTITY, Vec3::splat(3.0), [0.1, 0.3, 0.1, 1.0]);
        let m = GroundMask::build(&[floor, walk, lawn, canopy]);
        assert_eq!(m.kind_at(-6.0, 6.0), GRASS);
        assert_eq!(m.kind_at(4.0, 4.0), 0, "no grass through a floor");
        assert_eq!(m.kind_at(-5.0, -5.0), GRASS, "a tree's canopy doesn't stop grass under it");
        assert_eq!(m.kind_at(3.0, -11.25), LITTER + 15, "litter on the sidewalk, 15 cm up");
        assert_eq!(m.kind_at(500.0, 0.0), 0, "nothing outside the mask");
    }
}
