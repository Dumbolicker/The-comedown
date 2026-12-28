//! The building kit: the parts that make a box read as a building.
//!
//! Walls are dressed panel by panel, so a condemned wall's trim falls with it. Each panel can get window casings,
//! sills, muntins and shutters, door casings beside and over an opening, corner boards and a foundation band.
//!
//! Gable roofs are a wedge filled in the wall material, so the gable ends read as wall. Over it go shingled slabs
//! that overhang the eaves and rakes, with fascia, soffits, gutters, downspouts, a ridge cap, a chimney and
//! dormers. Porches and garages are built from the same parts.
//!
//! Proportions follow real wood-frame houses: casings about 9 cm wide (3½ in), eaves overhanging about 45 cm
//! (18 in), and a fascia board and gutter at every eave.

use super::*;

/// How a wall's panels are dressed. `out` says which side faces the street: -1 is the panel's local -z, the outside
/// of every wall the town's builders make.
#[derive(Clone, Copy, Debug)]
pub struct Dress {
    pub trim: [f32; 4],
    pub shutters: Option<[f32; 4]>,
    pub muntins: bool,
    /// A corner board where the wall starts (each wall of a house starts at a different corner).
    pub corner: bool,
    /// A foundation band along the bottom row: its colour and height.
    pub base: Option<([f32; 4], f32)>,
    pub out: f32,
}

impl Dress {
    pub fn plain(trim: [f32; 4]) -> Self {
        Self { trim, shutters: None, muntins: false, corner: false, base: None, out: -1.0 }
    }
}

const CASING: f32 = 0.09;
const CASING_D: f32 = 0.035;

/// Dresses one panel at its pose (standing or falling): casings, a sill, muntins and shutters around glass; jambs
/// and a head where the panel borders an opening; a corner board on the wall's first column; a foundation band on
/// the bottom row.
pub fn dress_panel(w: &WallSpec, col: usize, row: usize, center: Vec3, rot: Quat, out: &mut Vec<DrawItem>) {
    let Some(d) = w.dress else { return };
    let Some(m) = w.mat(col, row) else { return };
    let h = Vec3::new(w.panel.0 * 0.5, w.panel.1 * 0.5, w.thickness * 0.5);
    let o = d.out;
    let at = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);
    let mut push = |p: Vec3, size: Vec3, color: [f32; 4], pattern: Pattern| {
        out.push(DrawItem::new(Shape::Box, p, rot, size, color).pattern(pattern).rough(0.5));
    };
    let cell = |c: isize, r: isize| -> Option<Option<Material>> {
        (c >= 0 && r >= 0 && (c as usize) < w.cols && (r as usize) < w.rows).then(|| w.mat(c as usize, r as usize))
    };
    let (c, r) = (col as isize, row as isize);
    let zf = o * (h.z + CASING_D * 0.5 - 0.004);
    if m.name == "glass" {
        push(at(0.0, h.y - CASING * 0.5, zf), Vec3::new(w.panel.0 + 0.05, CASING, CASING_D), d.trim, Pattern::Trim);
        push(at(0.0, -h.y + CASING * 0.5, zf), Vec3::new(w.panel.0, CASING, CASING_D), d.trim, Pattern::Trim);
        push(at(-h.x + CASING * 0.5, 0.0, zf), Vec3::new(CASING, w.panel.1, CASING_D), d.trim, Pattern::Trim);
        push(at(h.x - CASING * 0.5, 0.0, zf), Vec3::new(CASING, w.panel.1, CASING_D), d.trim, Pattern::Trim);
        // a sill that sticks out past the casing, under windows above the ground
        if row > 0 && !matches!(cell(c, r - 1), Some(Some(mm)) if mm.name == "glass") {
            push(at(0.0, -h.y - 0.025, o * (h.z + 0.055)), Vec3::new(w.panel.0 + 0.14, 0.05, 0.13), d.trim, Pattern::Trim);
        }
        if d.muntins {
            let zm = o * (h.z + 0.006);
            push(at(0.0, 0.0, zm), Vec3::new(w.panel.0 - 2.0 * CASING, 0.03, 0.014), d.trim, Pattern::Trim);
            push(at(0.0, 0.0, zm), Vec3::new(0.03, w.panel.1 - 2.0 * CASING, 0.014), d.trim, Pattern::Trim);
        }
        if let Some(s) = d.shutters {
            // a shutter on each side that has solid wall beside it to fold back onto
            for side in [-1isize, 1] {
                if matches!(cell(c + side, r), Some(Some(mm)) if mm.name != "glass") {
                    let x = side as f32 * (h.x + 0.22);
                    push(at(x, 0.0, o * (h.z + 0.02)), Vec3::new(0.38, w.panel.1 + 0.02, 0.03), s, Pattern::Siding);
                }
            }
        }
    }
    // door casings: jambs beside an opening and a head over it
    if matches!(cell(c - 1, r), Some(None)) {
        push(at(-h.x + CASING * 0.5, 0.0, zf), Vec3::new(CASING, w.panel.1, CASING_D), d.trim, Pattern::Trim);
    }
    if matches!(cell(c + 1, r), Some(None)) {
        push(at(h.x - CASING * 0.5, 0.0, zf), Vec3::new(CASING, w.panel.1, CASING_D), d.trim, Pattern::Trim);
    }
    if matches!(cell(c, r - 1), Some(None)) {
        push(at(0.0, -h.y + CASING * 0.65, zf), Vec3::new(w.panel.0 + 0.1, CASING * 1.3, CASING_D * 1.3), d.trim, Pattern::Trim);
    }
    if d.corner && col == 0 {
        // covers the notch where this wall's end meets the face of the wall it butts against
        push(at(-h.x - h.z + 0.035, 0.0, o * (h.z - 0.035)), Vec3::new(0.15, w.panel.1, 0.15), d.trim, Pattern::Trim);
    }
    if row == 0
        && let Some((color, height)) = d.base
    {
        let ext = if col == 0 { w.thickness + 0.05 } else { 0.0 };
        push(at(-ext * 0.5, -h.y + height * 0.5, o * (h.z + 0.022)), Vec3::new(w.panel.0 + ext, height, 0.05), color, Pattern::Concrete);
    }
}

/// A gable roof over a frame whose local x runs along the ridge. `w` and `d` are measured to the walls' outer faces.
#[derive(Clone, Copy, Debug)]
pub struct Gable {
    pub base_y: f32,
    pub w: f32,
    pub d: f32,
    pub rise: f32,
    /// Overhang past the walls at the eaves and at the gable ends (horizontal metres).
    pub eave: f32,
    pub rake: f32,
    pub shingles: [f32; 4],
    /// The gable ends: the walls' own colour and pattern.
    pub gable: [f32; 4],
    pub gable_pattern: Pattern,
    pub trim: [f32; 4],
    pub gutters: bool,
    /// A chimney through the back slope, this far along the ridge (-1 .. 1 of half its length).
    pub chimney: Option<f32>,
    pub dormers: usize,
    pub mass: f32,
}

/// A roof's parts: the load (the wedge physics knows), what sits on the slopes, and the eave trim.
pub struct RoofParts {
    pub load: Load,
    pub roof: Vec<DrawItem>,
    pub eaves: Vec<DrawItem>,
}

impl Frame {
    /// A box at a point in this frame, turned `rot` within it.
    pub(super) fn item(&self, shape: Shape, local: Vec3, rot: Quat, size: Vec3, color: [f32; 4]) -> DrawItem {
        DrawItem::new(shape, self.p(local.x, local.y, local.z), self.rot * rot, size, color)
    }
}

pub const GUTTER: [f32; 4] = [0.86, 0.86, 0.84, 1.0];

impl B {
    pub(super) fn gable(&mut self, f: &Frame, g: &Gable) -> RoofParts {
        let hz = g.d * 0.5;
        let theta = g.rise.atan2(hz);
        let (s, c) = theta.sin_cos();
        let slope = (hz * hz + g.rise * g.rise).sqrt();
        let ls = slope + g.eave / c;
        let wide = g.w + 2.0 * g.rake;
        let ridge = Vec3::new(0.0, g.base_y + g.rise, 0.0);
        let th = 0.1;
        let mut roof = Vec::new();
        let mut eaves = Vec::new();
        let dark = [g.shingles[0] * 0.7, g.shingles[1] * 0.7, g.shingles[2] * 0.7, 1.0];
        for side in [-1.0f32, 1.0] {
            let down = Vec3::new(0.0, -s, side * c);
            let n = Vec3::new(0.0, c, side * s);
            let tilt = Quat::from_rotation_x(side * theta);
            let top_mid = ridge + down * (ls * 0.5) + n * 0.015;
            roof.push(
                f.item(Shape::Box, top_mid - n * (th * 0.5), tilt, Vec3::new(wide, th, ls), g.shingles).pattern(Pattern::Shingles).rough(0.85).bevel(0.0),
            );
            for e in [-1.0f32, 1.0] {
                // rake (barge) boards along the gable ends
                let p = top_mid - n * 0.06 + Vec3::X * (e * (wide * 0.5 + 0.022));
                roof.push(f.item(Shape::Box, p, tilt, Vec3::new(0.045, th + 0.14, ls + 0.02), g.trim).pattern(Pattern::Trim));
            }
            let edge = ridge + down * ls + n * 0.015;
            eaves.push(
                f.item(Shape::Box, Vec3::new(0.0, edge.y - 0.1, edge.z + side * 0.025), Quat::IDENTITY, Vec3::new(wide + 0.09, 0.22, 0.045), g.trim)
                    .pattern(Pattern::Trim),
            );
            let reach = edge.z.abs() - hz;
            eaves.push(
                f.item(Shape::Box, Vec3::new(0.0, edge.y - 0.205, side * (hz + reach * 0.5)), Quat::IDENTITY, Vec3::new(wide - 0.02, 0.025, reach), g.trim)
                    .pattern(Pattern::Trim),
            );
            if g.gutters {
                let gy = edge.y - 0.17;
                let gz = edge.z + side * 0.1;
                eaves.push(f.item(Shape::Box, Vec3::new(0.0, gy, gz), Quat::IDENTITY, Vec3::new(wide, 0.12, 0.13), GUTTER).pattern(Pattern::Metal).rough(0.35));
                // one downspout per eave, at opposite corners: down the wall, with an elbow back to the gutter
                let x = side * (g.w * 0.5 - 0.12);
                let wall_z = side * (hz + 0.06);
                let top = gy - 0.06;
                eaves.push(
                    f.item(Shape::Box, Vec3::new(x, top * 0.5, wall_z), Quat::IDENTITY, Vec3::new(0.08, top, 0.08), GUTTER).pattern(Pattern::Metal).rough(0.35),
                );
                let run = (gz - wall_z).abs();
                eaves.push(
                    f.item(Shape::Box, Vec3::new(x, top - 0.04, (gz + wall_z) * 0.5), Quat::IDENTITY, Vec3::new(0.08, 0.08, run), GUTTER)
                        .pattern(Pattern::Metal)
                        .rough(0.35),
                );
            }
        }
        roof.push(f.item(Shape::Box, ridge + Vec3::Y * 0.05, Quat::IDENTITY, Vec3::new(wide, 0.08, 0.34), dark).pattern(Pattern::Shingles));
        if let Some(k) = g.chimney {
            let x = k.clamp(-1.0, 1.0) * (g.w * 0.5 - 0.9);
            let z = hz * 0.42;
            let y_slope = g.base_y + g.rise * (1.0 - 0.42);
            let (y0, y1) = (y_slope - 0.3, ridge.y + 0.85);
            let brick = rgb(*self.rng.pick(&[0x8e4f3d, 0x9c5a45, 0x7d4a3a, 0xa8674f]));
            roof.push(
                f.item(Shape::Box, Vec3::new(x, (y0 + y1) * 0.5, z), Quat::IDENTITY, Vec3::new(0.62, y1 - y0, 0.78), brick).pattern(Pattern::Brick).bevel(0.0),
            );
            roof.push(f.item(Shape::Box, Vec3::new(x, y1 + 0.05, z), Quat::IDENTITY, Vec3::new(0.76, 0.1, 0.92), rgb(0x9a968e)).pattern(Pattern::Concrete));
            roof.push(f.item(Shape::Cylinder, Vec3::new(x, y1 + 0.22, z), Quat::IDENTITY, Vec3::new(0.2, 0.25, 0.2), rgb(0x3a3633)).pattern(Pattern::Metal));
        }
        // dormers on the front slope: a little gabled box with a window, set into the roof
        for k in 0..g.dormers {
            let span = (g.w - 3.2).max(0.0);
            let x = if g.dormers == 1 { 0.0 } else { -span * 0.5 + span * k as f32 / (g.dormers - 1) as f32 };
            let zf = -hz * 0.55;
            let yf = g.base_y + g.rise * 0.45;
            let yt = (yf + 1.25).min(ridge.y - 0.45);
            let zb = -hz * (1.0 - (yt - g.base_y) / g.rise) + 0.25;
            let depth = zb - zf;
            let body = Vec3::new(x, (yf - 0.25 + yt) * 0.5, zf + depth * 0.5);
            roof.push(f.item(Shape::Box, body, Quat::IDENTITY, Vec3::new(1.3, yt - yf + 0.25, depth), g.gable).pattern(g.gable_pattern));
            let wy = yf + (yt - yf) * 0.5 + 0.05;
            roof.push(f.item(Shape::Box, Vec3::new(x, wy, zf - 0.02), Quat::IDENTITY, Vec3::new(0.62, 0.72, 0.05), GLASS_TINT).rough(0.05));
            for (p, size) in [
                (Vec3::new(x, wy + 0.4, zf - 0.035), Vec3::new(0.82, 0.08, 0.04)),
                (Vec3::new(x, wy - 0.4, zf - 0.035), Vec3::new(0.82, 0.08, 0.04)),
                (Vec3::new(x - 0.37, wy, zf - 0.035), Vec3::new(0.08, 0.88, 0.04)),
                (Vec3::new(x + 0.37, wy, zf - 0.035), Vec3::new(0.08, 0.88, 0.04)),
                (Vec3::new(x, wy, zf - 0.03), Vec3::new(0.03, 0.72, 0.03)),
            ] {
                roof.push(f.item(Shape::Box, p, Quat::IDENTITY, size, g.trim).pattern(Pattern::Trim));
            }
            // its own little gable roof, ridge running back into the main roof
            let rise = 0.55;
            roof.push(
                f.item(Shape::Wedge, Vec3::new(x, yt + rise * 0.5, zf + depth * 0.5 - 0.12), Quat::IDENTITY, Vec3::new(1.55, rise, depth + 0.24), g.shingles)
                    .pattern(Pattern::Shingles),
            );
        }
        let load = Load {
            shape: Shape::Wedge,
            center: f.p(0.0, g.base_y + g.rise * 0.5, 0.0),
            size: Vec3::new(g.d, g.rise, g.w),
            rotation: Quat::from_rotation_y(f.yaw + FRAC_PI_2),
            color: g.gable,
            pattern: g.gable_pattern,
            mass: g.mass,
            decor: None,
        };
        RoofParts { load, roof, eaves }
    }

    /// Puts a roof where it belongs. A condemned structure's roof keeps its parts with the load, so they fall with
    /// it; any other roof is solid, and its slopes hide when the camera is inside (`interior`).
    pub(super) fn place_roof(&mut self, parts: RoofParts, interior: Option<usize>, condemned: bool) -> Load {
        let mut load = parts.load;
        if condemned {
            let inv = load.rotation.inverse();
            let local: Vec<DrawItem> = parts
                .roof
                .iter()
                .chain(parts.eaves.iter())
                .map(|it| {
                    let mut l = *it;
                    l.position = inv * (it.position - load.center);
                    l.rotation = inv * it.rotation;
                    l
                })
                .collect();
            self.t.decor.push(local);
            load.decor = Some(self.t.decor.len() - 1);
        } else {
            let wedge = DrawItem::new(load.shape, load.center, load.rotation, load.size, load.color).pattern(load.pattern);
            match interior {
                Some(i) => {
                    self.t.roofs.push((wedge, i));
                    for it in parts.roof {
                        self.t.roofs.push((it, i));
                    }
                }
                None => {
                    self.t.statics.push(wedge);
                    self.t.statics.extend(parts.roof);
                }
            }
            self.t.statics.extend(parts.eaves);
            let hull = B::hull_of(&load);
            self.t.hulls.push(hull);
        }
        load
    }

    /// A front porch across `width` (centred on local x = `x`), `depth` deep in front of the wall at local z = `z`:
    /// a slab, posts, a shed roof with fascia, and a rail between the posts (leaving the steps open).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn porch(&mut self, f: &Frame, x: f32, z: f32, width: f32, depth: f32, top: f32, roof: [f32; 4], trim: [f32; 4], deck: Pattern, open_at: f32) {
        let deck_c = if deck == Pattern::Planks { rgb(0x8a6a4a) } else { rgb(0xb9b4aa) };
        let slab = f.p(x, 0.075, z - depth * 0.5);
        self.solid(slab, Vec3::new(width, 0.15, depth), f.yaw, deck_c, deck, false);
        let posts = ((width / 2.6).round() as usize).max(1) + 1;
        let post_h = top - 0.15;
        for k in 0..posts {
            let px = x - width * 0.5 + 0.12 + (width - 0.24) * k as f32 / (posts - 1) as f32;
            let p = f.p(px, 0.15 + post_h * 0.5, z - depth + 0.12);
            self.t.statics.push(DrawItem::new(Shape::Box, p, f.rot, Vec3::new(0.16, post_h, 0.16), trim).pattern(Pattern::Trim));
            self.t.columns.push(Column { center: p, half_h: post_h * 0.5, r: 0.09 });
        }
        // the roof slopes down away from the wall
        let fall = 0.32;
        let tilt = Quat::from_rotation_x(-(fall / depth).atan());
        let mid = Vec3::new(x, top + 0.12 - fall * 0.5, z - depth * 0.5 - 0.15);
        self.t.statics.push(f.item(Shape::Box, mid, tilt, Vec3::new(width + 0.5, 0.09, depth + 0.4), roof).pattern(Pattern::Shingles).rough(0.85));
        self.t.statics.push(
            f.item(Shape::Box, Vec3::new(x, top - 0.06, z - depth - 0.24), Quat::IDENTITY, Vec3::new(width + 0.5, 0.24, 0.05), trim).pattern(Pattern::Trim),
        );
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(x, top - 0.02, z - depth + 0.12), Quat::IDENTITY, Vec3::new(width, 0.2, 0.14), trim).pattern(Pattern::Trim));
        // rails (top and bottom) and balusters, except across the steps
        let rail_y = 0.15 + 0.9;
        let y_mid = (0.25 + rail_y) * 0.5;
        let z_rail = z - depth + 0.12;
        let x0 = x - width * 0.5 + 0.2;
        let x1 = x + width * 0.5 - 0.2;
        for (a, b) in [(x0, open_at - 0.7), (open_at + 0.7, x1)] {
            if b - a < 0.4 {
                continue;
            }
            let cx = (a + b) * 0.5;
            for y in [rail_y, 0.28] {
                self.t.statics.push(f.item(Shape::Box, Vec3::new(cx, y, z_rail), Quat::IDENTITY, Vec3::new(b - a, 0.06, 0.07), trim).pattern(Pattern::Trim));
            }
            let n = ((b - a) / 0.16).floor() as usize;
            for k in 1..n {
                let bx = a + (b - a) * k as f32 / n as f32;
                self.t.statics.push(
                    f.item(Shape::Box, Vec3::new(bx, y_mid, z_rail), Quat::IDENTITY, Vec3::new(0.035, rail_y - 0.28, 0.035), trim).pattern(Pattern::Trim),
                );
            }
        }
        // steps down from the slab at the opening
        self.solid(f.p(open_at, 0.04, z - depth - 0.25), Vec3::new(1.3, 0.08, 0.5), f.yaw, deck_c, deck, false);
    }

    /// A garage door on a wall face at local z = `z` (facing -z): a white sectional door with its panel joints.
    pub(super) fn garage_door(&mut self, f: &Frame, x: f32, z: f32, width: f32, height: f32, color: [f32; 4], trim: [f32; 4]) {
        self.t.statics.push(
            f.item(Shape::Box, Vec3::new(x, height * 0.5, z - 0.02), Quat::IDENTITY, Vec3::new(width, height, 0.05), color).pattern(Pattern::Trim).rough(0.45),
        );
        let joint = [color[0] * 0.72, color[1] * 0.72, color[2] * 0.72, 1.0];
        for k in 1..4 {
            let y = height * k as f32 / 4.0;
            self.t.statics.push(f.item(Shape::Box, Vec3::new(x, y, z - 0.047), Quat::IDENTITY, Vec3::new(width - 0.04, 0.025, 0.01), joint));
        }
        for (p, size) in [
            (Vec3::new(x, height + 0.06, z - 0.03), Vec3::new(width + 0.3, 0.12, 0.06)),
            (Vec3::new(x - width * 0.5 - 0.07, height * 0.5, z - 0.03), Vec3::new(0.12, height, 0.06)),
            (Vec3::new(x + width * 0.5 + 0.07, height * 0.5, z - 0.03), Vec3::new(0.12, height, 0.06)),
        ] {
            self.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, trim).pattern(Pattern::Trim));
        }
    }

    /// A lamp by a door: a small warm fixture that lights up at dusk.
    pub(super) fn porch_light(&mut self, f: &Frame, x: f32, y: f32, z: f32) {
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(x, y + 0.12, z - 0.05), Quat::IDENTITY, Vec3::new(0.14, 0.04, 0.1), rgb(0x2a2a2a)).pattern(Pattern::Metal));
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(x, y, z - 0.07), Quat::IDENTITY, Vec3::new(0.12, 0.2, 0.12), rgb(0xffe2a8)).glow(0.5).emit(1.4).rough(0.2));
    }
}
