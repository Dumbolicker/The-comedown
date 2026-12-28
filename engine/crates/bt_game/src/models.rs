//! The town's models, grown in code once at start-up: trees (a branching trunk in bark, a crown of leaf cards cut
//! from photo-scanned leaves), conifers and bushes. Every model is a `MeshData` in `library()`; scenery draws copies
//! with `Shape::Mesh(id)`, turned and scaled so no two trees look alike.
//!
//! How a tree grows: the trunk rises with a slight lean and a root flare; main branches leave it in a spiral (the
//! golden angle) and run out to an envelope (an ellipsoid, or a cone for conifers), bending toward the light;
//! smaller branches fork off those; leaf cards sit along the outer branches with their normals leaning out of the
//! crown, so the canopy shades as one soft mass, darker inside (ambient occlusion baked into the vertices). The wind
//! weights grow with height, so trunks stand and crowns sway.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use bt_engine::mesh::{MeshData, Sway, perpendicular};
use bt_engine::physics::{Quat, Vec3};
use bt_engine::render::Pattern;
use bt_engine::rng::Rng;
use glam::Vec2;

const GOLDEN: f32 = 2.399_963; // radians: 137.5 degrees

/// A kind of tree or bush: its two meshes (wood may be absent) and how to draw and place it.
#[derive(Clone, Copy, Debug)]
pub struct Plant {
    pub name: &'static str,
    pub wood: Option<u16>,
    pub leaves: u16,
    pub leaf: Pattern,
    /// Leaf and bark colours (linear RGB); the textures add their detail around these.
    pub tint: [f32; 4],
    pub bark: [f32; 4],
    pub height: f32,
    pub trunk_r: f32,
    pub crown_r: f32,
}

struct Species {
    name: &'static str,
    height: f32,
    /// Where the crown starts and where the trunk itself ends, as fractions of the height.
    crown_base: f32,
    trunk_top: f32,
    crown_r: f32,
    trunk_r: f32,
    branches: usize,
    /// Elevation of the main branches above the horizontal: lowest .. highest (radians).
    rise: (f32, f32),
    subs: usize,
    cards: usize,
    card: f32,
    shape: Crown,
    leaf: Pattern,
    tint: u32,
    bark: u32,
    seed: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Crown {
    /// Broadleaf: an ellipsoid.
    Round,
    /// Conifer: whorls of drooping branches inside a cone, the trunk running to the tip.
    Cone,
    /// A bush: leaf cards on a low dome, no trunk.
    Bush,
}

const SPECIES: [Species; 6] = [
    Species {
        name: "maple",
        height: 8.5,
        crown_base: 0.3,
        trunk_top: 0.72,
        crown_r: 3.6,
        trunk_r: 0.2,
        branches: 9,
        rise: (0.35, 1.05),
        subs: 4,
        cards: 700,
        card: 1.0,
        shape: Crown::Round,
        leaf: Pattern::LeavesMaple,
        tint: 0x4a7a32,
        bark: 0x5a4e44,
        seed: 11,
    },
    Species {
        name: "oak",
        height: 9.5,
        crown_base: 0.26,
        trunk_top: 0.55,
        crown_r: 4.6,
        trunk_r: 0.3,
        branches: 8,
        rise: (0.15, 0.85),
        subs: 5,
        cards: 820,
        card: 1.1,
        shape: Crown::Round,
        leaf: Pattern::LeavesOak,
        tint: 0x52782e,
        bark: 0x4e463e,
        seed: 23,
    },
    Species {
        name: "linden",
        height: 10.0,
        crown_base: 0.25,
        trunk_top: 0.85,
        crown_r: 2.7,
        trunk_r: 0.19,
        branches: 12,
        rise: (0.45, 1.15),
        subs: 3,
        cards: 640,
        card: 0.9,
        shape: Crown::Round,
        leaf: Pattern::LeavesBroad,
        tint: 0x4f8436,
        bark: 0x625a52,
        seed: 37,
    },
    Species {
        name: "street tree",
        height: 5.6,
        crown_base: 0.4,
        trunk_top: 0.8,
        crown_r: 1.9,
        trunk_r: 0.11,
        branches: 7,
        rise: (0.5, 1.15),
        subs: 3,
        cards: 340,
        card: 0.8,
        shape: Crown::Round,
        leaf: Pattern::LeavesBroad,
        tint: 0x5a8c3a,
        bark: 0x6a5e52,
        seed: 41,
    },
    Species {
        name: "spruce",
        height: 9.0,
        crown_base: 0.12,
        trunk_top: 1.0,
        crown_r: 2.4,
        trunk_r: 0.17,
        branches: 6,
        rise: (-0.35, -0.1),
        subs: 0,
        cards: 0,
        card: 1.0,
        shape: Crown::Cone,
        leaf: Pattern::Needles,
        tint: 0x2e5a2c,
        bark: 0x4a3e36,
        seed: 53,
    },
    Species {
        name: "bush",
        height: 1.1,
        crown_base: 0.0,
        trunk_top: 0.0,
        crown_r: 0.85,
        trunk_r: 0.0,
        branches: 0,
        rise: (0.0, 0.0),
        subs: 0,
        cards: 90,
        card: 0.55,
        shape: Crown::Bush,
        leaf: Pattern::LeavesBroad,
        tint: 0x3f6e2c,
        bark: 0x4a3e36,
        seed: 61,
    },
];

pub const MAPLE: usize = 0;
pub const OAK: usize = 1;
pub const LINDEN: usize = 2;
pub const STREET_TREE: usize = 3;
pub const SPRUCE: usize = 4;
pub const BUSH: usize = 5;

struct Library {
    meshes: Vec<MeshData>,
    plants: Vec<Plant>,
    octagon: u16,
}

fn build() -> Library {
    let mut meshes = Vec::new();
    let mut plants = Vec::new();
    for sp in &SPECIES {
        let (wood, leaves) = grow(sp);
        let wood_id = (!wood.indices.is_empty()).then(|| {
            meshes.push(wood);
            (meshes.len() - 1) as u16
        });
        meshes.push(leaves);
        let leaves_id = (meshes.len() - 1) as u16;
        plants.push(Plant {
            name: sp.name,
            wood: wood_id,
            leaves: leaves_id,
            leaf: sp.leaf,
            tint: linear(sp.tint),
            bark: linear(sp.bark),
            height: sp.height,
            trunk_r: sp.trunk_r,
            crown_r: sp.crown_r,
        });
    }
    // a flat octagon, 1 m across the flats and 1 m thick (scaled down for sign faces)
    let r = 0.5 / (PI / 8.0).cos();
    let outline: Vec<Vec2> = (0..8)
        .map(|k| {
            let a = PI / 8.0 + k as f32 * PI / 4.0;
            Vec2::new(a.cos() * r, a.sin() * r)
        })
        .collect();
    let mut oct = MeshData::new();
    oct.extrude(&outline, -0.5, 0.5, 0.3, Sway::default());
    meshes.push(oct);
    let octagon = (meshes.len() - 1) as u16;
    Library { meshes, plants, octagon }
}

fn lib() -> &'static Library {
    static LIB: OnceLock<Library> = OnceLock::new();
    LIB.get_or_init(build)
}

/// Every model, in `Shape::Mesh` order: hand this to `Renderer::set_meshes`.
pub fn library() -> &'static [MeshData] {
    &lib().meshes
}

/// The flat octagon mesh (stop signs): 1 m across the flats, faces along ±z.
pub fn octagon() -> u16 {
    lib().octagon
}

pub fn plant(kind: usize) -> &'static Plant {
    &lib().plants[kind.min(SPECIES.len() - 1)]
}

fn linear(hex: u32) -> [f32; 4] {
    let c = |v: u32| {
        let s = ((hex >> v) & 0xff) as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    [c(16), c(8), c(0), 1.0]
}

/// How far from `p` along `d` the ellipsoid (centre `c`, radii `r`) ends.
fn to_envelope(p: Vec3, d: Vec3, c: Vec3, r: Vec3) -> f32 {
    let (o, v) = ((p - c) / r, d / r);
    let a = v.dot(v);
    let b = 2.0 * o.dot(v);
    let k = o.dot(o) - 1.0;
    let disc = b * b - 4.0 * a * k;
    if disc <= 0.0 || a <= 1e-9 { 0.0 } else { ((-b + disc.sqrt()) / (2.0 * a)).max(0.0) }
}

/// A point along a path of (point, radius) by the fraction of its length.
fn along(path: &[(Vec3, f32)], t: f32) -> (Vec3, f32, Vec3) {
    let n = path.len() - 1;
    let x = (t.clamp(0.0, 1.0) * n as f32).min(n as f32 - 1e-4);
    let i = x.floor() as usize;
    let f = x - i as f32;
    let (a, b) = (path[i], path[i + 1]);
    (a.0.lerp(b.0, f), a.1 + (b.1 - a.1) * f, (b.0 - a.0).normalize_or(Vec3::Y))
}

/// Rotates `d` by `angle` about a random axis square to it.
fn fork(rng: &mut Rng, d: Vec3, angle: f32) -> Vec3 {
    let side = perpendicular(d);
    let axis = Quat::from_axis_angle(d, rng.range(0.0, TAU)) * side;
    (Quat::from_axis_angle(axis, angle) * d).normalize()
}

struct Grower<'a> {
    sp: &'a Species,
    rng: Rng,
    wood: MeshData,
    /// Where leaves grow: a point on an outer branch and the branch's direction there.
    tips: Vec<(Vec3, Vec3)>,
    centre: Vec3,
    radii: Vec3,
}

impl Grower<'_> {
    fn sway(&self, p: Vec3) -> Sway {
        let h = (p.y / self.sp.height).clamp(0.0, 1.2);
        let out = Vec3::new(p.x, 0.0, p.z).length();
        Sway { bend: h * h * 0.32 + out * 0.035, flutter: 0.0, ao: (0.55 + 0.45 * (p.y / 1.2).min(1.0)).min(1.0) }
    }

    /// A branch from `start` along `dir` for `len` metres, thinning from `r0`, bending toward `bend` as it goes.
    fn limb(&mut self, start: Vec3, dir: Vec3, len: f32, r0: f32, bend: Vec3, segs: usize) -> Vec<(Vec3, f32)> {
        let mut path = vec![(start, r0)];
        let (mut p, mut d) = (start, dir);
        for k in 1..=segs {
            let t = k as f32 / segs as f32;
            let wiggle = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.5, 0.5), self.rng.range(-1.0, 1.0)) * 0.2;
            d = (d + bend * (0.9 / segs as f32) + wiggle).normalize();
            p += d * (len / segs as f32);
            path.push((p, (r0 * (1.0 - 0.8 * t)).max(0.012)));
        }
        let sides = if r0 > 0.08 {
            8
        } else if r0 > 0.035 {
            6
        } else {
            4
        };
        let sways: Vec<Sway> = path.iter().map(|q| self.sway(q.0)).collect();
        self.wood.tube(&path, sides, 1.1, false, |i, _| sways[i]);
        path
    }

    fn round_crown(&mut self) {
        let sp = self.sp;
        let h = sp.height;
        let base = sp.crown_base * h;
        self.radii = Vec3::new(sp.crown_r, (h - base) * 0.5, sp.crown_r);
        self.centre = Vec3::new(0.0, base + self.radii.y, 0.0);
        // the trunk: a slight lean and wobble, flared at the roots
        let lean_dir = Vec3::new(self.rng.range(-1.0, 1.0), 0.0, self.rng.range(-1.0, 1.0)).normalize_or(Vec3::X);
        let (ph1, ph2) = (self.rng.range(0.0, TAU), self.rng.range(0.0, TAU));
        let top = sp.trunk_top * h;
        let mut trunk = Vec::new();
        for i in 0..=12 {
            let t = i as f32 / 12.0;
            let wobble = Vec3::new((t * 6.0 + ph1).sin(), 0.0, (t * 5.0 + ph2).cos()) * (0.04 * h * t);
            let p = Vec3::new(0.0, t * top, 0.0) + lean_dir * (0.035 * h * t * t) + wobble;
            let flare = 1.0 + 0.7 * (-t * 16.0).exp();
            trunk.push((p, (sp.trunk_r * (1.0 - 0.7 * t) * flare).max(0.03)));
        }
        let sways: Vec<Sway> = trunk.iter().map(|q| self.sway(q.0)).collect();
        self.wood.tube(&trunk, 12, 1.1, false, |i, _| sways[i]);
        // the trunk's top keeps going as a leader into the crown
        let (tp, tr, td) = along(&trunk, 1.0);
        let up_len = to_envelope(tp, td, self.centre, self.radii) * 0.85;
        let leader = self.limb(tp, td, up_len, tr, Vec3::Y, 5);
        for t in [0.5f32, 0.75, 1.0] {
            let (p, _, d) = along(&leader, t);
            self.tips.push((p, d));
        }
        // main branches in a spiral up the upper trunk
        let start = (sp.crown_base / sp.trunk_top).clamp(0.2, 0.9);
        for k in 0..sp.branches {
            let f = (k as f32 + self.rng.range(0.0, 0.8)) / sp.branches as f32;
            let t = start + (1.0 - start) * f;
            let (origin, r_parent, _) = along(&trunk, t);
            let az = k as f32 * GOLDEN + self.rng.range(-0.35, 0.35);
            let elev = sp.rise.0 + (sp.rise.1 - sp.rise.0) * f + self.rng.range(-0.12, 0.12);
            let dir = Vec3::new(az.cos() * elev.cos(), elev.sin(), az.sin() * elev.cos());
            let len = to_envelope(origin, dir, self.centre, self.radii) * self.rng.range(0.8, 0.95);
            if len < 0.4 {
                continue;
            }
            let r0 = (r_parent * 0.62).min(sp.trunk_r * 0.5);
            let main = self.limb(origin, dir, len, r0, Vec3::Y * 0.6, 6);
            for t in [0.45f32, 0.6, 0.7, 0.8, 0.9, 1.0] {
                let (p, _, d) = along(&main, t);
                self.tips.push((p, d));
            }
            for j in 0..sp.subs {
                let s = 0.3 + 0.62 * (j as f32 + self.rng.range(0.0, 0.7)) / sp.subs as f32;
                let (o, r, d) = along(&main, s);
                let angle = self.rng.range(0.55, 1.0);
                let sd = (fork(&mut self.rng, d, angle) + Vec3::Y * 0.25).normalize();
                let room = to_envelope(o, sd, self.centre, self.radii);
                let sl = (room * self.rng.range(0.75, 0.92)).min(len * 0.7);
                if sl < 0.3 {
                    continue;
                }
                let sub = self.limb(o, sd, sl, (r * 0.6).max(0.015), Vec3::Y * 0.3, 4);
                for k in 2..=10 {
                    let (p, _, d) = along(&sub, k as f32 / 10.0);
                    self.tips.push((p, d));
                }
                // twigs: short forks near the end, which carry leaves of their own
                for _ in 0..2 {
                    let (o2, r2, d2) = along(&sub, self.rng.range(0.45, 0.9));
                    let angle = self.rng.range(0.6, 1.1);
                    let td = fork(&mut self.rng, d2, angle);
                    let tl = (sl * self.rng.range(0.3, 0.45)).max(0.25);
                    let twig = self.limb(o2, td, tl, (r2 * 0.5).max(0.012), Vec3::Y * 0.2, 2);
                    for t in [0.5f32, 1.0] {
                        let (p, _, d) = along(&twig, t);
                        self.tips.push((p, d));
                    }
                }
            }
        }
    }

    fn cone_crown(&mut self, leaves: &mut MeshData) {
        let sp = self.sp;
        let h = sp.height;
        self.centre = Vec3::new(0.0, h * 0.5, 0.0);
        self.radii = Vec3::new(sp.crown_r, h * 0.5, sp.crown_r);
        let mut trunk = Vec::new();
        for i in 0..=14 {
            let t = i as f32 / 14.0;
            let flare = 1.0 + 0.5 * (-t * 16.0).exp();
            trunk.push((Vec3::new(0.0, t * h, 0.0), (sp.trunk_r * (1.0 - 0.95 * t) * flare).max(0.012)));
        }
        let sways: Vec<Sway> = trunk.iter().map(|q| self.sway(q.0)).collect();
        self.wood.tube(&trunk, 10, 1.1, false, |i, _| sways[i]);
        let y0 = sp.crown_base * h;
        let mut y = y0;
        let mut whorl = 0;
        while y < h - 0.35 {
            let f = (y - y0) / (h - y0);
            let reach = sp.crown_r * (1.0 - f).powf(0.95) + 0.3;
            let count = if f > 0.8 { 4 } else { sp.branches };
            for k in 0..count {
                let az = k as f32 * TAU / count as f32 + whorl as f32 * GOLDEN + self.rng.range(-0.25, 0.25);
                let droop = sp.rise.0 + (sp.rise.1 - sp.rise.0) * f + self.rng.range(-0.08, 0.08);
                let dir = Vec3::new(az.cos() * droop.cos(), droop.sin(), az.sin() * droop.cos());
                let origin = Vec3::new(0.0, y, 0.0);
                let len = reach * self.rng.range(0.85, 1.05);
                let r0 = (sp.trunk_r * 0.28 * (1.0 - f * 0.7)).max(0.012);
                // drooping, then the tip turns up
                let branch = self.limb(origin, dir, len, r0, Vec3::Y * 0.5, 4);
                // needle sprigs along it: flat-ish, facing up, stems toward the trunk
                let n = ((len / 0.55).ceil() as usize).max(1);
                for c in 0..n {
                    let t = (c as f32 + 0.6) / n as f32;
                    let (p, _, d) = along(&branch, t * 0.85);
                    let size = self.sp.card * (0.75 + 0.35 * (1.0 - f)) * self.rng.range(0.85, 1.1);
                    for tilt in [0.0f32, 0.55] {
                        let side = Vec3::Y.cross(d).normalize_or(perpendicular(d));
                        let roll = self.rng.range(-0.35, 0.35) + if tilt > 0.0 { self.rng.range(-1.0, 1.0).signum() * tilt } else { 0.0 };
                        let right = Quat::from_axis_angle(d, roll) * side;
                        self.card(leaves, p - d * (size * 0.12), d, right, size * 0.8, size);
                    }
                }
            }
            y += 0.42 + 0.12 * (1.0 - f);
            whorl += 1;
        }
        // the leader at the very top
        for k in 0..3 {
            let a = k as f32 * TAU / 3.0;
            let right = Vec3::new(a.cos(), 0.0, a.sin());
            self.card(leaves, Vec3::new(0.0, h - 0.55, 0.0), Vec3::Y, right, 0.5, 0.9);
        }
    }

    /// One leaf card with its stem at `stem`, growing along `up`, spanning `right`.
    fn card(&mut self, leaves: &mut MeshData, stem: Vec3, up: Vec3, right: Vec3, w: f32, h: f32) {
        let up = up.normalize_or(Vec3::Y);
        let right = (right - up * right.dot(up)).normalize_or(perpendicular(up));
        let centre = stem + up * (h * 0.46);
        let plane = right.cross(up);
        let corners = [
            centre - right * (w * 0.5) - up * (h * 0.5),
            centre + right * (w * 0.5) - up * (h * 0.5),
            centre + right * (w * 0.5) + up * (h * 0.5),
            centre - right * (w * 0.5) + up * (h * 0.5),
        ];
        let mut normals = [Vec3::Y; 4];
        let mut sway = [Sway::default(); 4];
        for (k, c) in corners.iter().enumerate() {
            let rel = (*c - self.centre) / self.radii;
            let out = (*c - self.centre).normalize_or(Vec3::Y);
            let facing = if plane.dot(out) >= 0.0 { plane } else { -plane };
            normals[k] = (facing * 0.35 + out * 0.65).normalize();
            // darker deep in the crown and underneath it
            let depth = rel.length().clamp(0.0, 1.2);
            let below = (0.5 - 0.5 * rel.y.clamp(-1.0, 1.0)).clamp(0.0, 1.0);
            let ao = ((0.32 + 0.68 * depth.powf(1.6)) * (1.0 - 0.25 * below)).clamp(0.22, 1.0);
            let base = self.sway(*c);
            sway[k] = Sway { bend: base.bend, flutter: 1.0, ao };
        }
        let mirror = self.rng.chance(0.5);
        leaves.card(centre, right, up, w, h, normals, sway, mirror);
    }

    fn leaf_cards(&mut self, leaves: &mut MeshData) {
        let sp = self.sp;
        if self.tips.is_empty() {
            return;
        }
        for _ in 0..sp.cards {
            let (p, d) = self.tips[self.rng.below(self.tips.len())];
            // leaves fill out from the twig toward the outside of the crown
            let out = (p - self.centre).normalize_or(Vec3::Y);
            let jitter = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.6, 1.0), self.rng.range(-1.0, 1.0));
            let mut up = (d * 0.45 + out * 0.55 + jitter * 0.45).normalize_or(Vec3::Y);
            if up.y < -0.45 {
                up.y = -0.45;
                up = up.normalize();
            }
            let right = Quat::from_axis_angle(up, self.rng.range(0.0, TAU)) * perpendicular(up);
            let size = sp.card * self.rng.range(0.8, 1.2);
            let spread = sp.card * 0.35;
            let stem = p + Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.6, 0.6), self.rng.range(-1.0, 1.0)) * spread;
            self.card(leaves, stem, up, right, size, size);
        }
    }

    fn bush(&mut self, leaves: &mut MeshData) {
        let sp = self.sp;
        self.radii = Vec3::new(sp.crown_r, sp.height * 0.55, sp.crown_r);
        self.centre = Vec3::new(0.0, sp.height * 0.4, 0.0);
        for k in 0..sp.cards {
            // points spread over the dome (a golden spiral), stems toward its middle
            let f = (k as f32 + 0.5) / sp.cards as f32;
            let y = 1.0 - f * 1.15;
            let rad = (1.0 - y * y).max(0.0).sqrt();
            let a = k as f32 * GOLDEN;
            let dir = Vec3::new(a.cos() * rad, y, a.sin() * rad);
            let depth = self.rng.range(0.45, 0.95);
            let p = self.centre + dir * self.radii * depth;
            if p.y < 0.05 {
                continue;
            }
            let up = (dir + Vec3::new(self.rng.range(-0.4, 0.4), 0.25, self.rng.range(-0.4, 0.4))).normalize();
            let right = Quat::from_axis_angle(up, self.rng.range(0.0, TAU)) * perpendicular(up);
            let size = sp.card * self.rng.range(0.85, 1.15);
            self.card(leaves, p - up * (size * 0.35), up, right, size, size);
        }
    }
}

/// Grows one species: its wood and its leaves.
fn grow(sp: &Species) -> (MeshData, MeshData) {
    let mut g = Grower { sp, rng: Rng::new(sp.seed), wood: MeshData::new(), tips: Vec::new(), centre: Vec3::ZERO, radii: Vec3::ONE };
    let mut leaves = MeshData::new();
    match sp.shape {
        Crown::Round => {
            g.round_crown();
            g.leaf_cards(&mut leaves);
        }
        Crown::Cone => g.cone_crown(&mut leaves),
        Crown::Bush => g.bush(&mut leaves),
    }
    (g.wood, leaves)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every plant grows, within its stated size, with a sensible number of triangles.
    #[test]
    fn plants_grow_to_their_size() {
        for (k, sp) in SPECIES.iter().enumerate() {
            let p = plant(k);
            let leaves = &library()[p.leaves as usize];
            assert!(leaves.triangles() > 50, "{}: {} leaf triangles", sp.name, leaves.triangles());
            let (lo, hi) = leaves.bounds();
            assert!(hi.y <= sp.height * 1.15 + 0.6, "{}: leaves reach {}", sp.name, hi.y);
            assert!(lo.y > -0.2, "{}: leaves below ground ({})", sp.name, lo.y);
            assert!(hi.x - lo.x < sp.crown_r * 2.6 + 1.5, "{}: crown {} wide", sp.name, hi.x - lo.x);
            if let Some(w) = p.wood {
                let wood = &library()[w as usize];
                assert!(wood.triangles() > 100 && wood.triangles() < 20_000, "{}: {} wood triangles", sp.name, wood.triangles());
            }
            let total: usize = library().iter().map(|m| m.triangles()).sum();
            assert!(total < 200_000, "{total} triangles in all");
            // the wind holds the roots still and moves the crown
            for v in &leaves.vertices {
                assert!(v.extra[2] > 0.0 && v.extra[2] <= 1.0);
            }
        }
    }
}
