//! The town, built from code: a 4 × 4 grid of blocks (the same layout as the web game) with houses, downtown, a gas
//! station, a plaza, a park with the water tower, a trailer park, a lobby tower with stairs to the roof, and a
//! construction site. This module only describes the town; `world.rs` turns the description into physics bodies.
//!
//! Five structures are condemned (an orange X marks them): the two houses nearest the trailer park, one other house,
//! one trailer and the water tower. Only those, the gas canopy and the fences can break; everything else stands.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bt_engine::destruct::{self, Material};
use bt_engine::physics::{Quat, Vec3};
use bt_engine::render::{DrawItem, Pattern, Shape};
use bt_engine::rng::Rng;

use crate::models;
use crate::props::PropKind;

pub const BLOCK: f32 = 28.0;
pub const ROAD: f32 = 9.0;
pub const NB: usize = 4;
pub const HALF: f32 = (NB as f32 * BLOCK + (NB as f32 + 1.0) * ROAD) / 2.0;
pub const WALK: f32 = 2.5;
pub const CURB: f32 = 0.15;
pub const WALL_H: f32 = 3.0;

/// Picket fences: thin wood that gives way to anything.
pub const FENCE: Material = Material { name: "fence", density: 450.0, strength: 220.0, chunk: 0.4, burns: true };
/// Trailer skin: aluminium over light framing.
pub const SHEET: Material = Material { name: "sheet metal", density: 2700.0, strength: 1400.0, chunk: 0.7, burns: false };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Res,
    Down,
    Gas,
    Plaza,
    Park,
    Trailer,
    Tower,
    Constr,
}

pub const LAYOUT: [[Kind; 4]; 4] = [
    [Kind::Res, Kind::Down, Kind::Down, Kind::Res],
    [Kind::Gas, Kind::Plaza, Kind::Park, Kind::Down],
    [Kind::Res, Kind::Trailer, Kind::Res, Kind::Tower],
    [Kind::Res, Kind::Constr, Kind::Down, Kind::Res],
];

/// sRGB hex to linear RGBA.
pub fn rgb(hex: u32) -> [f32; 4] {
    let c = |v: u32| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    [c((hex >> 16) & 255), c((hex >> 8) & 255), c(hex & 255), 1.0]
}

pub const GLASS_TINT: [f32; 4] = [0.45, 0.62, 0.72, 0.38];

/// Unbreakable scenery collider: a box turned `yaw` about Y.
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub center: Vec3,
    pub half: Vec3,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub center: Vec3,
    pub half_h: f32,
    pub r: f32,
}

/// A breakable wall: `mats` holds each panel's material (row by row), None for an opening.
#[derive(Clone, Debug)]
pub struct WallSpec {
    pub start: Vec3,
    pub yaw: f32,
    pub cols: usize,
    pub rows: usize,
    pub panel: (f32, f32),
    pub thickness: f32,
    pub mats: Vec<Option<Material>>,
    pub color: [f32; 4],
    pub pattern: Pattern,
}

impl WallSpec {
    pub fn mat(&self, col: usize, row: usize) -> Option<Material> {
        self.mats[row * self.cols + col]
    }
    fn along(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::X
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructKind {
    House,
    Trailer,
    WaterTower,
    Canopy,
    Fence,
}

/// The part a structure's walls carry: a roof, a tank or a canopy. It falls when the walls under it give way.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub shape: Shape,
    pub center: Vec3,
    pub size: Vec3,
    pub rotation: Quat,
    pub color: [f32; 4],
    pub pattern: Pattern,
    pub mass: f32,
}

#[derive(Clone, Debug)]
pub struct StructureSpec {
    pub kind: StructKind,
    pub name: String,
    pub condemned: bool,
    pub walls: Vec<WallSpec>,
    pub load: Option<Load>,
    pub center: Vec3,
    /// Index into `Town::interiors` for walk-in structures.
    pub interior: Option<usize>,
}

/// A doorway the walking grid cuts back open through its wall: the middle of the opening, the direction the wall
/// runs, and half the opening's width.
#[derive(Clone, Copy, Debug)]
pub struct NavDoor {
    pub mid: Vec3,
    pub along: Vec3,
    pub half_w: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// Bottom of the hinge edge.
    pub hinge: Vec3,
    /// Yaw of the closed door (it runs along this direction from the hinge).
    pub yaw: f32,
    pub width: f32,
    pub height: f32,
    /// +1 or -1: which way it swings to open inward.
    pub swing: f32,
    pub glass: bool,
    pub condemned: bool,
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct PropSpec {
    pub kind: PropKind,
    pub pos: Vec3,
    pub yaw: f32,
}

/// A walk-in space: inside it the roof hides (cutaway) and the outdoors gets quieter.
#[derive(Clone, Debug)]
pub struct Interior {
    pub name: String,
    pub x0: f32,
    pub z0: f32,
    pub x1: f32,
    pub z1: f32,
    pub top: f32,
}

impl Interior {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x > self.x0 && p.x < self.x1 && p.z > self.z0 && p.z < self.z1 && p.y < self.top
    }
}

pub struct Town {
    pub statics: Vec<DrawItem>,
    /// Roofs over walk-in spaces, drawn each frame unless the player is inside (interior index).
    pub roofs: Vec<(DrawItem, usize)>,
    pub solids: Vec<Solid>,
    pub columns: Vec<Column>,
    /// Convex roof prisms (six corners each).
    pub hulls: Vec<[Vec3; 6]>,
    pub structures: Vec<StructureSpec>,
    pub doors: Vec<Door>,
    pub props: Vec<PropSpec>,
    pub interiors: Vec<Interior>,
    pub spots: Vec<Vec3>,
    pub rings: Vec<Vec<Vec3>>,
    pub cop_spawns: Vec<Vec3>,
    pub nav_blocks: Vec<[f32; 4]>,
    pub nav_doors: Vec<NavDoor>,
    pub residents: Vec<Vec3>,
    pub signs: Vec<(Vec3, f32)>,
    pub spawn: Vec3,
    pub spawn_yaw: f32,
    pub shop: Vec3,
    pub tower_rect: [f32; 4],
    pub tower_roof_y: f32,
    pub water_tower_top: Vec3,
    pub blocks: Vec<([f32; 4], Kind)>,
}

/// A building's local frame: x across the front, z from front (-) to back (+).
#[derive(Clone, Copy)]
struct Frame {
    c: Vec3,
    yaw: f32,
    rot: Quat,
}

impl Frame {
    fn new(c: Vec3, yaw: f32) -> Self {
        Self { c, yaw, rot: Quat::from_rotation_y(yaw) }
    }
    fn p(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.c + self.rot * Vec3::new(x, y, z)
    }
}

/// Yaw that makes a wall run along a local direction: +x 0, -x π, +z -π/2, -z π/2.
const ALONG_PX: f32 = 0.0;
const ALONG_NX: f32 = PI;
const ALONG_PZ: f32 = -FRAC_PI_2;
const ALONG_NZ: f32 = FRAC_PI_2;

struct B {
    t: Town,
    rng: Rng,
}

impl B {
    fn deco(&mut self, center: Vec3, size: Vec3, color: [f32; 4], pattern: Pattern) {
        self.t.statics.push(DrawItem::cuboid(center, size, color).pattern(pattern));
    }

    fn deco_yaw(&mut self, shape: Shape, center: Vec3, size: Vec3, yaw: f32, color: [f32; 4], pattern: Pattern) {
        self.t.statics.push(DrawItem::new(shape, center, Quat::from_rotation_y(yaw), size, color).pattern(pattern));
    }

    /// Footprint of a box turned by a multiple of 90°.
    fn footprint(center: Vec3, half: Vec3, yaw: f32) -> [f32; 4] {
        let q = Quat::from_rotation_y(yaw);
        let a = (q * Vec3::new(half.x, 0.0, 0.0)).abs() + (q * Vec3::new(0.0, 0.0, half.z)).abs();
        [center.x - a.x, center.z - a.z, center.x + a.x, center.z + a.z]
    }

    /// Visible and solid; blocks walkers when `block` (low things like sidewalks don't).
    fn solid(&mut self, center: Vec3, size: Vec3, yaw: f32, color: [f32; 4], pattern: Pattern, block: bool) {
        let half = size * 0.5;
        // see-through solids are glass: glossy
        let rough = if color[3] < 0.999 { 0.04 } else { 0.65 };
        self.t.statics.push(DrawItem::new(Shape::Box, center, Quat::from_rotation_y(yaw), size, color).pattern(pattern).rough(rough));
        self.t.solids.push(Solid { center, half, yaw });
        if block {
            self.t.nav_blocks.push(Self::footprint(center, half, yaw));
        }
    }

    fn column(&mut self, center: Vec3, h: f32, r: f32, color: [f32; 4], pattern: Pattern) {
        self.t.statics.push(DrawItem::new(Shape::Cylinder, center, Quat::IDENTITY, Vec3::new(2.0 * r, h, 2.0 * r), color).pattern(pattern));
        self.t.columns.push(Column { center, half_h: h * 0.5, r });
        self.t.nav_blocks.push([center.x - r, center.z - r, center.x + r, center.z + r]);
    }

    /// A shade tree: maple, oak or linden.
    fn tree(&mut self, x: f32, z: f32, scale: f32) {
        let kind = *self.rng.pick(&[models::MAPLE, models::MAPLE, models::OAK, models::LINDEN]);
        self.plant(kind, x, z, scale);
    }

    /// A tree or bush from the model library, turned and sized at random, its leaves a shade of their own. Trunks
    /// are solid up to the crown; bushes can be walked through.
    fn plant(&mut self, kind: usize, x: f32, z: f32, scale: f32) {
        let p = models::plant(kind);
        let s = scale * self.rng.range(0.88, 1.12);
        let rot = Quat::from_rotation_y(self.rng.range(0.0, TAU));
        let at = Vec3::new(x, 0.0, z);
        let v = self.rng.range(0.82, 1.15);
        let tint = [p.tint[0] * v * self.rng.range(0.85, 1.15), p.tint[1] * v, p.tint[2] * v * self.rng.range(0.8, 1.15), 1.0];
        if let Some(w) = p.wood {
            self.t.statics.push(DrawItem::new(Shape::Mesh(w), at, rot, Vec3::splat(s), p.bark).pattern(Pattern::Bark).uv().sway(1.0).rough(0.9));
            let h = p.height * 0.4 * s;
            let r = p.trunk_r * s * 1.15;
            self.t.columns.push(Column { center: Vec3::new(x, h * 0.5, z), half_h: h * 0.5, r });
            self.t.nav_blocks.push([x - r, z - r, x + r, z + r]);
        }
        self.t.statics.push(DrawItem::new(Shape::Mesh(p.leaves), at, rot, Vec3::splat(s), tint).pattern(p.leaf).cutout().sway(1.0));
    }

    fn lamp(&mut self, x: f32, z: f32, y: f32, dx: f32, dz: f32) {
        let pole = rgb(0x3b3f45);
        self.column(Vec3::new(x, y + 2.6, z), 5.2, 0.07, pole, Pattern::Metal);
        self.deco(Vec3::new(x + dx * 0.5, y + 5.15, z + dz * 0.5), Vec3::new(0.12 + dx.abs() * 1.0, 0.1, 0.12 + dz.abs() * 1.0), pole, Pattern::Metal);
        self.t.statics.push(DrawItem::cuboid(Vec3::new(x + dx * 1.0, y + 5.05, z + dz * 1.0), Vec3::new(0.45, 0.12, 0.25), rgb(0xfff3cf)).glow(0.6).emit(0.8));
    }

    fn sign_x(&mut self, at: Vec3, yaw: f32) {
        // a plywood sign on a post with an orange X: "condemned"
        let f = Frame::new(at, yaw);
        self.deco_yaw(Shape::Box, f.p(0.0, 0.7, 0.0), Vec3::new(0.08, 1.4, 0.08), yaw, rgb(0x6b5137), Pattern::Planks);
        self.deco_yaw(Shape::Box, f.p(0.0, 1.55, 0.0), Vec3::new(0.95, 0.75, 0.04), yaw, rgb(0xe8e2d0), Pattern::Plain);
        for s in [-1.0f32, 1.0] {
            self.t.statics.push(
                DrawItem::new(
                    Shape::Box,
                    f.p(0.0, 1.55, -0.03),
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_z(s * 0.62),
                    Vec3::new(0.95, 0.11, 0.02),
                    rgb(0xff6a00),
                )
                .glow(0.35),
            );
        }
        self.t.signs.push((at, yaw));
    }

    fn prop(&mut self, kind: PropKind, pos: Vec3, yaw: f32) {
        self.t.props.push(PropSpec { kind, pos, yaw });
    }

    /// A wall in a building's frame. `start` is local, `local_yaw` one of the ALONG constants.
    #[allow(clippy::too_many_arguments)]
    fn wall(
        f: &Frame,
        start: Vec3,
        local_yaw: f32,
        cols: usize,
        rows: usize,
        panel: (f32, f32),
        thickness: f32,
        color: [f32; 4],
        pattern: Pattern,
        mat: impl Fn(usize, usize) -> Option<Material>,
    ) -> WallSpec {
        let mut mats = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for c in 0..cols {
                mats.push(mat(c, r));
            }
        }
        WallSpec { start: f.p(start.x, start.y, start.z), yaw: f.yaw + local_yaw, cols, rows, panel, thickness, mats, color, pattern }
    }

    /// An unbreakable wall: runs of identical panels merge into one box each; glass stays see-through.
    fn static_wall(&mut self, w: &WallSpec) {
        let along = w.along();
        for row in 0..w.rows {
            let mut c = 0;
            while c < w.cols {
                let Some(m) = w.mat(c, row) else {
                    c += 1;
                    continue;
                };
                let mut e = c + 1;
                while e < w.cols && w.mat(e, row) == Some(m) {
                    e += 1;
                }
                let len = (e - c) as f32 * w.panel.0;
                let center = w.start + along * ((c as f32) * w.panel.0 + len * 0.5) + Vec3::Y * ((row as f32 + 0.5) * w.panel.1);
                let size = Vec3::new(len, w.panel.1, w.thickness);
                if m.name == "glass" {
                    self.t.statics.push(DrawItem::new(Shape::Box, center, Quat::from_rotation_y(w.yaw), size * Vec3::new(1.0, 1.0, 0.5), GLASS_TINT).rough(0.04));
                    self.t.solids.push(Solid { center, half: size * 0.5, yaw: w.yaw });
                    self.t.nav_blocks.push(Self::footprint(center, size * 0.5, w.yaw));
                } else {
                    self.solid(center, size, w.yaw, w.color, w.pattern, true);
                }
                c = e;
            }
        }
    }

    fn roof_prism(&mut self, f: &Frame, base_y: f32, width: f32, depth: f32, rise: f32, color: [f32; 4], interior: Option<usize>) -> Load {
        // ridge along local x: the wedge's triangle lies across the depth
        let center = f.p(0.0, base_y + rise * 0.5, 0.0);
        let rotation = Quat::from_rotation_y(f.yaw + FRAC_PI_2);
        let size = Vec3::new(depth, rise, width);
        let item = DrawItem::new(Shape::Wedge, center, rotation, size, color).pattern(Pattern::Shingles);
        if let Some(i) = interior {
            self.t.roofs.push((item, i));
        }
        Load { shape: Shape::Wedge, center, size, rotation, color, pattern: Pattern::Shingles, mass: 900.0 }
    }

    fn hull_of(load: &Load) -> [Vec3; 6] {
        let s = load.size * 0.5;
        let pts = [
            Vec3::new(-s.x, -s.y, -s.z),
            Vec3::new(s.x, -s.y, -s.z),
            Vec3::new(0.0, s.y, -s.z),
            Vec3::new(-s.x, -s.y, s.z),
            Vec3::new(s.x, -s.y, s.z),
            Vec3::new(0.0, s.y, s.z),
        ];
        pts.map(|p| load.center + load.rotation * p)
    }

    /// A walk-in house: 8 × 7 m, 3 m walls of 1 m panels, a door in front, windows, a shingled gable roof and furniture.
    fn house(&mut self, c: Vec3, yaw: f32, condemned: bool, name: String) {
        let f = Frame::new(c, yaw);
        let (w, d) = (8usize, 7usize);
        let (hw, hd) = (w as f32 * 0.5, d as f32 * 0.5);
        let sidings = [0xe8e4da, 0xd9c8a5, 0xa9bccb, 0xb7c2a3, 0xc9c5bd, 0xe6d59a, 0xd8b8a0];
        let brick = self.rng.chance(0.25) && !condemned;
        let color = if brick { rgb(*self.rng.pick(&[0x9c5a45, 0x8e4f3d, 0xa8674f])) } else { rgb(*self.rng.pick(&sidings)) };
        let pattern = if brick { Pattern::Brick } else { Pattern::Siding };
        let base = if brick { destruct::BRICK } else { destruct::WOOD };
        let door_col = 2 + self.rng.below(3);
        let t = 0.16;
        let front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if cc == door_col && r < 2 {
                None
            } else if r == 1 && (cc == 1 || cc == w - 2) && cc != door_col {
                Some(destruct::GLASS)
            } else {
                Some(base)
            }
        });
        let back = B::wall(&f, Vec3::new(hw, 0.0, hd), ALONG_NX, w, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && (cc == 2 || cc == 5) { Some(destruct::GLASS) } else { Some(base) }
        });
        let left = B::wall(&f, Vec3::new(-hw, 0.0, hd), ALONG_NZ, d, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && cc == 3 { Some(destruct::GLASS) } else { Some(base) }
        });
        let right = B::wall(&f, Vec3::new(hw, 0.0, -hd), ALONG_PZ, d, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && cc == 3 { Some(destruct::GLASS) } else { Some(base) }
        });
        let walls = vec![front, back, left, right];
        // interior
        let (x0, z0) = (f.p(-hw, 0.0, -hd), f.p(hw, 0.0, hd));
        let interior = self.t.interiors.len();
        self.t.interiors.push(Interior {
            name: name.clone(),
            x0: x0.x.min(z0.x) + t,
            z0: x0.z.min(z0.z) + t,
            x1: x0.x.max(z0.x) - t,
            z1: x0.z.max(z0.z) - t,
            top: WALL_H,
        });
        self.deco_yaw(Shape::Box, f.p(0.0, 0.02, 0.0), Vec3::new(w as f32 - 0.2, 0.04, d as f32 - 0.2), yaw, rgb(0x9b7653), Pattern::Planks);
        let roofs = [0x3d3f44, 0x5a4a3f, 0x4a3b36, 0x6b3b2f, 0x2f3338];
        let roof_color = rgb(*self.rng.pick(&roofs));
        let load = self.roof_prism(&f, WALL_H, w as f32 + 0.8, d as f32 + 0.8, 2.3, roof_color, Some(interior));
        // the door, and a path to the sidewalk
        let hinge = f.p(-hw + door_col as f32, 0.0, -hd);
        let doors = [0x7a3b2e, 0x2f4a5c, 0x3c5a3a, 0x5b4636, 0xb59c5a];
        self.t.doors.push(Door {
            hinge,
            yaw: yaw + ALONG_PX,
            width: 1.0,
            height: 2.0,
            swing: -1.0,
            glass: false,
            condemned,
            color: rgb(*self.rng.pick(&doors)),
        });
        let door_mid = f.p(-hw + door_col as f32 + 0.5, 0.0, -hd);
        self.t.nav_doors.push(NavDoor { mid: door_mid, along: f.rot * Vec3::X, half_w: 0.5 });
        let path_len = 2.6;
        self.deco_yaw(
            Shape::Box,
            f.p(-hw + door_col as f32 + 0.5, 0.03, -hd - path_len * 0.5 - 0.1),
            Vec3::new(1.2, 0.06, path_len),
            yaw,
            rgb(0xb9b4aa),
            Pattern::Asphalt,
        );
        // furniture
        let furniture: [(PropKind, f32, f32, f32); 7] = [
            (PropKind::Couch, -2.2, 2.4, PI),
            (PropKind::Armchair, -3.0, 0.6, FRAC_PI_2),
            (PropKind::CoffeeTable, -2.0, 1.2, 0.0),
            (PropKind::Tv, -2.1, -0.4, 0.0),
            (PropKind::Table, 2.0, 1.5, 0.0),
            (PropKind::Chair, 2.0, 0.6, 0.0),
            (PropKind::Fridge, 3.3, 3.0, PI),
        ];
        for (k, lx, lz, ly) in furniture {
            self.prop(k, f.p(lx, 0.05, lz), yaw + ly);
        }
        if self.rng.chance(0.5) {
            self.prop(PropKind::Chair, f.p(2.0, 0.05, 2.4), yaw + PI);
        }
        self.t.spots.push(f.p(0.5, 0.1, 1.0));
        self.t.residents.push(f.p(1.0, 0.0, 0.5));
        if condemned {
            self.sign_x(f.p(-hw + door_col as f32 + 1.6, 0.0, -hd - 1.6), yaw);
            self.t.structures.push(StructureSpec {
                kind: StructKind::House,
                name,
                condemned: true,
                walls,
                load: Some(load),
                center: c,
                interior: Some(interior),
            });
        } else {
            for wsp in &walls {
                self.static_wall(wsp);
            }
            let hull = B::hull_of(&load);
            self.t.hulls.push(hull);
        }
        // a picket fence across part of the front yard
        if self.rng.chance(0.55) {
            let fy = -hd - 2.9;
            let side = if door_col <= 3 { 1.0 } else { -1.0 };
            let start_x = if side > 0.0 { -hw + door_col as f32 + 1.3 } else { -hw - 0.2 };
            let len = if side > 0.0 { hw - (-hw + door_col as f32 + 1.3) } else { door_col as f32 - 0.3 };
            let cols = ((len / 1.2).floor() as usize).max(1);
            let fence = B::wall(&f, Vec3::new(start_x, 0.0, fy), ALONG_PX, cols, 1, (1.2, 0.95), 0.07, rgb(0xf2efe6), Pattern::Planks, |_, _| Some(FENCE));
            self.t.structures.push(StructureSpec {
                kind: StructKind::Fence,
                name: "fence".into(),
                condemned: false,
                walls: vec![fence],
                load: None,
                center: f.p(0.0, 0.0, fy),
                interior: None,
            });
        }
        // foundation shrubs along the front, clear of the door (bigger and shaggier at a condemned house)
        for k in 0..w {
            if (k as i32 - door_col as i32).abs() <= 1 || self.rng.chance(0.3) {
                continue;
            }
            let at = f.p(-hw + k as f32 + 0.5, 0.0, -hd - 0.55);
            let s = if condemned { self.rng.range(1.0, 1.3) } else { self.rng.range(0.6, 0.85) };
            self.plant(models::BUSH, at.x, at.z, s);
        }
        // mailbox and a bin out front
        let mb = f.p(hw - 0.6, 0.0, -hd - 3.0);
        self.column(Vec3::new(mb.x, 0.55, mb.z), 1.1, 0.05, rgb(0x404040), Pattern::Metal);
        self.deco_yaw(Shape::Box, Vec3::new(mb.x, 1.2, mb.z), Vec3::new(0.25, 0.25, 0.45), yaw, rgb(0x2c3e66), Pattern::Metal);
        self.prop(PropKind::TrashCan, f.p(hw + 0.7, 0.0, -hd + 0.6), yaw);
    }

    /// A single-wide trailer: 10 × 3.4 m, sheet-metal walls, a door on the long side.
    fn trailer(&mut self, c: Vec3, yaw: f32, condemned: bool, name: String) {
        let f = Frame::new(c, yaw);
        let (w, d) = (10usize, 3.4f32);
        let (hw, hd) = (w as f32 * 0.5, d * 0.5);
        let colors = [0xe9e4d4, 0xd6e0d2, 0xe3d2b4, 0xcfd8dc];
        let color = rgb(*self.rng.pick(&colors));
        let t = 0.1;
        let door_col = 3;
        let front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 2, (1.0, 1.3), t, color, Pattern::Metal, |cc, r| {
            if cc == door_col && r < 2 {
                None
            } else if r == 1 && (cc == 1 || cc == 6 || cc == 8) {
                Some(destruct::GLASS)
            } else {
                Some(SHEET)
            }
        });
        let back = B::wall(&f, Vec3::new(hw, 0.0, hd), ALONG_NX, w, 2, (1.0, 1.3), t, color, Pattern::Metal, |cc, r| {
            if r == 1 && (cc == 2 || cc == 7) { Some(destruct::GLASS) } else { Some(SHEET) }
        });
        let left = B::wall(&f, Vec3::new(-hw, 0.0, hd), ALONG_NZ, 2, 2, (1.7, 1.3), t, color, Pattern::Metal, |_, _| Some(SHEET));
        let right = B::wall(&f, Vec3::new(hw, 0.0, -hd), ALONG_PZ, 2, 2, (1.7, 1.3), t, color, Pattern::Metal, |_, _| Some(SHEET));
        let walls = vec![front, back, left, right];
        let (a, b) = (f.p(-hw, 0.0, -hd), f.p(hw, 0.0, hd));
        let interior = self.t.interiors.len();
        self.t.interiors.push(Interior {
            name: name.clone(),
            x0: a.x.min(b.x) + t,
            z0: a.z.min(b.z) + t,
            x1: a.x.max(b.x) - t,
            z1: a.z.max(b.z) - t,
            top: 2.6,
        });
        self.deco_yaw(Shape::Box, f.p(0.0, 0.02, 0.0), Vec3::new(w as f32 - 0.1, 0.04, d - 0.1), yaw, rgb(0x8c7b5e), Pattern::Planks);
        let roof = DrawItem::new(Shape::Box, f.p(0.0, 2.68, 0.0), Quat::from_rotation_y(yaw), Vec3::new(w as f32 + 0.2, 0.16, d + 0.2), rgb(0xb9bdbf))
            .pattern(Pattern::Metal);
        self.t.roofs.push((roof, interior));
        let load = Load {
            shape: Shape::Box,
            center: roof.position,
            size: roof.scale,
            rotation: roof.rotation,
            color: roof.color,
            pattern: Pattern::Metal,
            mass: 500.0,
        };
        let hinge = f.p(-hw + door_col as f32, 0.0, -hd);
        self.t.doors.push(Door { hinge, yaw: yaw + ALONG_PX, width: 1.0, height: 2.1, swing: -1.0, glass: false, condemned, color: rgb(0x8a8f94) });
        let dm = f.p(-hw + door_col as f32 + 0.5, 0.0, -hd);
        self.t.nav_doors.push(NavDoor { mid: dm, along: f.rot * Vec3::X, half_w: 0.5 });
        self.deco_yaw(Shape::Box, f.p(-hw + door_col as f32 + 0.5, 0.2, -hd - 0.5), Vec3::new(1.2, 0.4, 0.8), yaw, rgb(0x7d7468), Pattern::Planks);
        for (k, lx, lz, ly) in [
            (PropKind::Couch, 2.5, 1.0, PI),
            (PropKind::Tv, 2.5, -1.1, 0.0),
            (PropKind::Table, -3.2, 0.2, 0.0),
            (PropKind::Chair, -3.2, -0.6, 0.0),
            (PropKind::Fridge, -4.4, 1.0, PI),
        ] {
            self.prop(k, f.p(lx, 0.05, lz), yaw + ly);
        }
        self.t.spots.push(f.p(0.0, 0.1, 0.3));
        if condemned {
            self.sign_x(f.p(-hw + door_col as f32 + 1.7, 0.0, -hd - 1.4), yaw);
            self.t.structures.push(StructureSpec {
                kind: StructKind::Trailer,
                name,
                condemned: true,
                walls,
                load: Some(load),
                center: c,
                interior: Some(interior),
            });
        } else {
            for wsp in &walls {
                self.static_wall(wsp);
            }
            self.t.solids.push(Solid { center: load.center, half: load.size * 0.5, yaw });
        }
    }

    fn sidewalks(&mut self, x0: f32, z0: f32, x1: f32, z1: f32) {
        let c = rgb(0xb5b0a6);
        let y = CURB * 0.5;
        self.solid(Vec3::new((x0 + x1) * 0.5, y, z0 + WALK * 0.5), Vec3::new(x1 - x0, CURB, WALK), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new((x0 + x1) * 0.5, y, z1 - WALK * 0.5), Vec3::new(x1 - x0, CURB, WALK), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new(x0 + WALK * 0.5, y, (z0 + z1) * 0.5), Vec3::new(WALK, CURB, z1 - z0 - 2.0 * WALK), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new(x1 - WALK * 0.5, y, (z0 + z1) * 0.5), Vec3::new(WALK, CURB, z1 - z0 - 2.0 * WALK), 0.0, c, Pattern::Concrete, false);
        // walking loop along the middle of the sidewalk
        let m = WALK * 0.5;
        let corners = [Vec3::new(x0 + m, CURB, z0 + m), Vec3::new(x1 - m, CURB, z0 + m), Vec3::new(x1 - m, CURB, z1 - m), Vec3::new(x0 + m, CURB, z1 - m)];
        let mut ring = Vec::new();
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            for s in 0..4 {
                ring.push(a.lerp(b, s as f32 / 4.0));
            }
        }
        self.t.rings.push(ring);
    }

    fn res(&mut self, l: [f32; 4], condemned: &[bool; 4], names: &[String; 4]) {
        let mut k = 0;
        for b in 0..2 {
            for a in 0..2 {
                let cx = l[0] + 5.75 + a as f32 * 11.5;
                let cz = l[1] + 5.75 + b as f32 * 11.5 + if b == 0 { 0.9 } else { -0.9 };
                // front row faces -z, back row +z (toward their streets)
                let yaw = if b == 0 { 0.0 } else { PI };
                self.house(Vec3::new(cx, 0.0, cz), yaw, condemned[k], names[k].clone());
                k += 1;
            }
        }
        // a tree in the middle and a few in the yards
        self.tree((l[0] + l[2]) * 0.5, (l[1] + l[3]) * 0.5, 1.2);
        for z in [l[1] + 7.5, l[3] - 7.5] {
            let kind = if self.rng.chance(0.35) { models::SPRUCE } else { models::STREET_TREE };
            let s = if kind == models::SPRUCE { self.rng.range(0.7, 0.9) } else { self.rng.range(0.9, 1.15) };
            self.plant(kind, l[2] - 4.2, z, s);
        }
        if self.rng.chance(0.6) {
            self.prop(PropKind::Grill, Vec3::new((l[0] + l[2]) * 0.5 + 2.2, 0.0, (l[1] + l[3]) * 0.5 + 0.8), 0.0);
        }
        if self.rng.chance(0.5) {
            self.prop(PropKind::Gnome, Vec3::new((l[0] + l[2]) * 0.5 - 1.8, 0.0, (l[1] + l[3]) * 0.5 - 0.5), 0.0);
        }
    }

    fn down(&mut self, l: [f32; 4]) {
        // two or three storefront buildings along each of the two long sides
        let facades = [0x9c5a45, 0xc9b79c, 0x8a8f97, 0xb07a5a, 0xd4c7a1, 0x6f7a6b, 0xa45f4a];
        let signs = [0xff5a5f, 0x4ac2e8, 0xffc43d, 0x7bd389, 0xc792ea];
        for side in 0..2 {
            let mut x = l[0];
            while x < l[2] - 4.0 {
                let w = (l[2] - x).min(self.rng.range(6.5, 9.5));
                let d = 9.0;
                let h = self.rng.range(6.0, 10.5);
                let (cz, face) = if side == 0 { (l[1] + d * 0.5, -1.0) } else { (l[3] - d * 0.5, 1.0) };
                let col = rgb(*self.rng.pick(&facades));
                let brick = self.rng.chance(0.55);
                self.solid(Vec3::new(x + w * 0.5, h * 0.5, cz), Vec3::new(w - 0.2, h, d), 0.0, col, if brick { Pattern::Brick } else { Pattern::Plaster }, true);
                // storefront glass and a sign over it
                let fz = cz + face * (d * 0.5 + 0.02);
                self.deco(Vec3::new(x + w * 0.5, 1.4, fz), Vec3::new(w - 1.4, 2.2, 0.06), [0.30, 0.42, 0.50, 1.0], Pattern::Plain);
                self.t.statics.push(
                    DrawItem::cuboid(Vec3::new(x + w * 0.5, 3.0, fz + face * 0.05), Vec3::new(w * 0.6, 0.6, 0.1), rgb(*self.rng.pick(&signs))).glow(0.45).emit(0.9),
                );
                // upper windows
                let floors = ((h - 3.6) / 3.0).floor().max(0.0) as usize;
                for fl in 0..floors {
                    let y = 4.9 + fl as f32 * 3.0;
                    let n = ((w - 1.0) / 1.8).floor() as usize;
                    for k in 0..n {
                        let wx = x + 1.0 + (k as f32 + 0.5) * (w - 2.0) / n as f32;
                        self.deco(Vec3::new(wx, y, fz), Vec3::new(0.9, 1.3, 0.05), [0.24, 0.32, 0.40, 1.0], Pattern::Plain);
                    }
                }
                self.deco(Vec3::new(x + w * 0.5, h + 0.25, cz), Vec3::new(w - 0.1, 0.5, d + 0.1), rgb(0x55575c), Pattern::Plain);
                x += w;
            }
        }
        // an alley between with a dumpster and crates
        let ay = (l[1] + l[3]) * 0.5;
        self.solid(Vec3::new(l[0] + 3.0, 0.65, ay), Vec3::new(2.0, 1.3, 1.2), 0.0, rgb(0x2f6b45), Pattern::Metal, true);
        for k in 0..3 {
            self.prop(PropKind::Crate, Vec3::new(l[0] + 6.0 + k as f32 * 0.9, 0.0, ay + 0.3), 0.2 * k as f32);
        }
        self.prop(PropKind::Barrel, Vec3::new(l[2] - 3.0, 0.0, ay), 0.0);
        self.t.spots.push(Vec3::new(l[0] + 8.5, 0.1, ay - 0.8));
    }

    fn gas(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        // canopy over two pumps, on four breakable concrete pillars
        let (px, pz) = (cx - 2.0, cz - 3.5);
        let mut walls = Vec::new();
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let start = Vec3::new(px + sx * 5.0 - 0.25, 0.0, pz + sz * 3.0);
            let mut mats = vec![Some(destruct::CONCRETE); 3];
            mats.shrink_to_fit();
            walls.push(WallSpec { start, yaw: 0.0, cols: 1, rows: 3, panel: (0.5, 1.5), thickness: 0.5, mats, color: rgb(0xd9d6cf), pattern: Pattern::Plain });
        }
        let load = Load {
            shape: Shape::Box,
            center: Vec3::new(px, 4.8, pz),
            size: Vec3::new(12.0, 0.6, 8.0),
            rotation: Quat::IDENTITY,
            color: rgb(0xe8e6e1),
            pattern: Pattern::Metal,
            mass: 5000.0,
        };
        self.t.structures.push(StructureSpec {
            kind: StructKind::Canopy,
            name: "gas canopy".into(),
            condemned: false,
            walls,
            load: Some(load),
            center: Vec3::new(px, 0.0, pz),
            interior: None,
        });
        for k in [-1.0f32, 1.0] {
            let p = Vec3::new(px + k * 2.2, 0.0, pz);
            self.solid(p + Vec3::new(0.0, 0.1, 0.0), Vec3::new(1.4, 0.2, 2.8), 0.0, rgb(0xcfcac0), Pattern::Concrete, false);
            self.solid(p + Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.7, 1.5, 0.5), 0.0, rgb(0xc8312b), Pattern::Plain, true);
            self.t.statics.push(DrawItem::cuboid(p + Vec3::new(0.0, 1.35, -0.26), Vec3::new(0.45, 0.3, 0.02), rgb(0x9fe0ff)).glow(0.5).emit(1.1).rough(0.08));
        }
        // the shop: walk in, buy time at the counter
        let sc = Vec3::new(cx + 3.0, 0.0, l[3] - 4.5);
        let f = Frame::new(sc, PI);
        let (w, d) = (9usize, 6usize);
        let (hw, hd) = (w as f32 * 0.5, d as f32 * 0.5);
        let col = rgb(0xece7dc);
        let front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 3, (1.0, 1.0), 0.18, col, Pattern::Plaster, |c, r| {
            if (c == 4) && r < 2 {
                None
            } else if r < 2 && c != 0 && c != w - 1 {
                Some(destruct::GLASS)
            } else {
                Some(destruct::BRICK)
            }
        });
        let back = B::wall(&f, Vec3::new(hw, 0.0, hd), ALONG_NX, w, 3, (1.0, 1.0), 0.18, col, Pattern::Plaster, |_, _| Some(destruct::BRICK));
        let left = B::wall(&f, Vec3::new(-hw, 0.0, hd), ALONG_NZ, d, 3, (1.0, 1.0), 0.18, col, Pattern::Plaster, |_, _| Some(destruct::BRICK));
        let right = B::wall(&f, Vec3::new(hw, 0.0, -hd), ALONG_PZ, d, 3, (1.0, 1.0), 0.18, col, Pattern::Plaster, |_, _| Some(destruct::BRICK));
        for wsp in [front, back, left, right] {
            self.static_wall(&wsp);
        }
        let (a, b) = (f.p(-hw, 0.0, -hd), f.p(hw, 0.0, hd));
        let interior = self.t.interiors.len();
        self.t.interiors.push(Interior {
            name: "Gas 'n' Go".into(),
            x0: a.x.min(b.x) + 0.2,
            z0: a.z.min(b.z) + 0.2,
            x1: a.x.max(b.x) - 0.2,
            z1: a.z.max(b.z) - 0.2,
            top: WALL_H,
        });
        let roof = DrawItem::new(Shape::Box, f.p(0.0, 3.1, 0.0), Quat::from_rotation_y(PI), Vec3::new(w as f32 + 0.4, 0.2, d as f32 + 0.4), rgb(0x6d6f73));
        self.t.roofs.push((roof, interior));
        self.t.solids.push(Solid { center: roof.position, half: roof.scale * 0.5, yaw: 0.0 });
        self.t.statics.push(DrawItem::cuboid(f.p(0.0, 3.5, -hd - 0.1), Vec3::new(5.5, 0.7, 0.15), rgb(0xffc43d)).glow(0.5).emit(1.2));
        self.deco_yaw(Shape::Box, f.p(0.0, 0.02, 0.0), Vec3::new(w as f32 - 0.3, 0.04, d as f32 - 0.3), PI, rgb(0xdedad2), Pattern::Tile);
        self.t.doors.push(Door {
            hinge: f.p(-hw + 4.0, 0.0, -hd),
            yaw: PI,
            width: 1.0,
            height: 2.0,
            swing: -1.0,
            glass: true,
            condemned: false,
            color: GLASS_TINT,
        });
        let dm = f.p(-hw + 4.5, 0.0, -hd);
        self.t.nav_doors.push(NavDoor { mid: dm, along: f.rot * Vec3::X, half_w: 0.5 });
        let counter = f.p(1.8, 0.5, 1.4);
        self.solid(counter, Vec3::new(3.0, 1.0, 0.8), PI, rgb(0x6b4f3a), Pattern::Planks, true);
        self.t.shop = f.p(1.8, 0.0, 0.5);
        for k in 0..3 {
            self.solid(f.p(-2.5 + k as f32 * 1.6, 0.8, 2.3), Vec3::new(1.2, 1.6, 0.5), PI, rgb(0x8fb4c9), Pattern::Metal, true);
        }
        self.t.spots.push(f.p(-2.5, 0.1, 0.5));
        // propane cage: four tanks that explode when hit hard or set alight
        for k in 0..4 {
            self.prop(PropKind::Propane, Vec3::new(l[0] + 1.5 + k as f32 * 0.7, 0.0, l[3] - 1.4), 0.0);
        }
        self.prop(PropKind::Tire, Vec3::new(l[2] - 1.5, 0.0, l[1] + 1.5), 0.0);
        self.prop(PropKind::Tire, Vec3::new(l[2] - 1.9, 0.0, l[1] + 2.4), 0.6);
        self.t.spots.push(Vec3::new(px, 0.1, pz + 2.0));
    }

    fn plaza(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        let stone = rgb(0xc8c2b4);
        // fountain
        self.column(Vec3::new(cx, 0.3, cz), 0.6, 3.0, stone, Pattern::Brick);
        self.t.statics.push(DrawItem::new(Shape::Cylinder, Vec3::new(cx, 0.62, cz), Quat::IDENTITY, Vec3::new(5.6, 0.05, 5.6), [0.25, 0.45, 0.6, 0.7]));
        self.deco_yaw(Shape::Cylinder, Vec3::new(cx, 1.3, cz), Vec3::new(0.5, 1.4, 0.5), 0.0, stone, Pattern::Plain);
        self.t.statics.push(DrawItem::new(Shape::Cone, Vec3::new(cx, 2.4, cz), Quat::IDENTITY, Vec3::new(1.4, 1.0, 1.4), [0.75, 0.88, 1.0, 0.45]));
        // benches, planters with trees, a statue of a pigeon
        for (dx, dz, yaw) in [(0.0, -6.5, 0.0), (0.0, 6.5, PI), (-6.5, 0.0, FRAC_PI_2), (6.5, 0.0, -FRAC_PI_2)] {
            self.solid(Vec3::new(cx + dx, 0.45, cz + dz), Vec3::new(2.2, 0.12, 0.6), yaw, rgb(0x8a6a4a), Pattern::Planks, true);
            self.deco_yaw(Shape::Box, Vec3::new(cx + dx, 0.2, cz + dz), Vec3::new(1.8, 0.4, 0.4), yaw, rgb(0x3e3e42), Pattern::Metal);
        }
        for (dx, dz) in [(-8.5, -8.5), (8.5, -8.5), (-8.5, 8.5), (8.5, 8.5)] {
            self.solid(Vec3::new(cx + dx, 0.35, cz + dz), Vec3::new(2.2, 0.7, 2.2), 0.0, stone, Pattern::Brick, true);
            self.plant(models::STREET_TREE, cx + dx, cz + dz, 1.0);
        }
        self.solid(Vec3::new(cx + 6.0, 0.6, cz - 9.0), Vec3::new(1.2, 1.2, 1.2), 0.0, stone, Pattern::Plain, true);
        self.deco(Vec3::new(cx + 6.0, 1.55, cz - 9.0), Vec3::new(0.6, 0.7, 0.9), rgb(0x8a8f97), Pattern::Metal);
        self.t
            .statics
            .push(DrawItem::new(Shape::Ball, Vec3::new(cx + 6.0, 2.05, cz - 8.75), Quat::IDENTITY, Vec3::splat(0.45), rgb(0x8a8f97)).pattern(Pattern::Metal));
        for k in 0..4 {
            self.prop(PropKind::Cone, Vec3::new(cx - 5.0 + k as f32 * 1.2, 0.0, cz + 10.0), 0.0);
        }
        self.prop(PropKind::TrashCan, Vec3::new(cx + 3.0, 0.0, cz - 7.0), 0.0);
        self.t.spots.push(Vec3::new(cx - 4.0, 0.1, cz + 4.0));
        self.t.spots.push(Vec3::new(cx + 9.5, 0.1, cz + 1.0));
        self.t.spawn = Vec3::new(cx, 0.2, cz - 9.0);
        self.t.spawn_yaw = 0.0;
    }

    fn park(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        // paths
        self.deco(Vec3::new(cx, 0.025, cz), Vec3::new(l[2] - l[0], 0.03, 1.6), rgb(0xc2b8a3), Pattern::Concrete);
        self.deco(Vec3::new(cx, 0.026, cz), Vec3::new(1.6, 0.03, l[3] - l[1]), rgb(0xc2b8a3), Pattern::Concrete);
        // pond
        self.t.statics.push(DrawItem::new(
            Shape::Cylinder,
            Vec3::new(cx - 6.0, 0.03, cz + 6.0),
            Quat::IDENTITY,
            Vec3::new(7.0, 0.04, 5.0),
            [0.2, 0.38, 0.5, 0.75],
        ));
        for (dx, dz, s) in [(-9.0, -8.0, 1.3), (-3.5, -9.0, 1.0), (8.5, 3.0, 1.15), (3.0, 9.0, 1.4), (-9.5, 0.5, 0.9), (9.0, 9.0, 1.0), (-2.0, 3.0, 0.8)] {
            self.tree(cx + dx, cz + dz, s);
        }
        for (dx, dz, s) in [(9.5, -9.5, 0.95), (-10.0, 10.0, 0.8), (6.0, -10.5, 0.7)] {
            self.plant(models::SPRUCE, cx + dx, cz + dz, s);
        }
        // shrubs around the pond and along the paths
        for k in 0..9 {
            let a = k as f32 / 9.0 * TAU + self.rng.range(-0.2, 0.2);
            let (px, pz) = (cx - 6.0 + a.cos() * 4.3, cz + 6.0 + a.sin() * 3.3);
            if (pz - cz).abs() > 1.6 && (px - cx).abs() > 1.6 {
                let s = self.rng.range(0.7, 1.1);
                self.plant(models::BUSH, px, pz, s);
            }
        }
        for dx in [-11.5f32, -7.5, 7.5, 11.5] {
            for dz in [1.6, -1.6] {
                let s = self.rng.range(0.6, 0.9);
                self.plant(models::BUSH, cx + dx, cz + dz, s);
            }
        }
        for (dx, dz, yaw) in [(-4.0, -1.6, 0.0), (4.0, 1.6, PI)] {
            self.solid(Vec3::new(cx + dx, 0.45, cz + dz), Vec3::new(2.0, 0.12, 0.55), yaw, rgb(0x8a6a4a), Pattern::Planks, true);
        }
        self.prop(PropKind::Gnome, Vec3::new(cx - 3.0, 0.0, cz + 3.0), 0.5);
        // the water tower (condemned): a steel tank on four legs that give way to explosions
        let (tx, tz) = (cx + 6.0, cz - 6.0);
        let leg_h = 2.75;
        let mut walls = Vec::new();
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            walls.push(WallSpec {
                start: Vec3::new(tx + sx * 2.2 - 0.2, 0.0, tz + sz * 2.2),
                yaw: 0.0,
                cols: 1,
                rows: 4,
                panel: (0.4, leg_h),
                thickness: 0.4,
                mats: vec![Some(destruct::STEEL); 4],
                color: rgb(0x8f9aa3),
                pattern: Pattern::Metal,
            });
        }
        let tank_y = leg_h * 4.0 + 2.3;
        let load = Load {
            shape: Shape::Cylinder,
            center: Vec3::new(tx, tank_y, tz),
            size: Vec3::new(6.4, 4.6, 6.4),
            rotation: Quat::IDENTITY,
            color: rgb(0x9fb3bf),
            pattern: Pattern::Metal,
            mass: 4000.0,
        };
        self.t.structures.push(StructureSpec {
            kind: StructKind::WaterTower,
            name: "water tower".into(),
            condemned: true,
            walls,
            load: Some(load),
            center: Vec3::new(tx, 0.0, tz),
            interior: None,
        });
        self.t.water_tower_top = Vec3::new(tx, tank_y + 2.3, tz);
        self.sign_x(Vec3::new(tx - 3.6, 0.0, tz - 3.0), 0.0);
        for k in 0..2 {
            self.prop(PropKind::Propane, Vec3::new(tx - 1.0 + k as f32 * 0.8, 0.0, tz + 3.4), 0.0);
        }
        self.t.spots.push(Vec3::new(tx, 0.1, tz));
        self.t.spots.push(Vec3::new(cx + 2.0, 0.1, cz + 7.0));
    }

    fn trailer_park(&mut self, l: [f32; 4], condemned_idx: usize, names: &mut impl Iterator<Item = String>) {
        let mut k = 0;
        for row in 0..2 {
            for col in 0..2 {
                let cx = l[0] + 6.0 + col as f32 * 11.5;
                let cz = l[1] + 4.0 + row as f32 * 14.5;
                let yaw = if row == 0 { 0.0 } else { PI };
                self.trailer(Vec3::new(cx, 0.0, cz), yaw, k == condemned_idx, names.next().unwrap_or_else(|| "trailer".into()));
                k += 1;
            }
        }
        // fences along the middle, a fire pit, lawn chairs
        let fz = (l[1] + l[3]) * 0.5;
        for seg in 0..3 {
            let start = Vec3::new(l[0] + 1.0 + seg as f32 * 7.5, 0.0, fz + 1.5);
            let fence = WallSpec {
                start,
                yaw: 0.0,
                cols: 5,
                rows: 1,
                panel: (1.2, 1.0),
                thickness: 0.07,
                mats: vec![Some(FENCE); 5],
                color: rgb(0xc9b28f),
                pattern: Pattern::Planks,
            };
            self.t.structures.push(StructureSpec {
                kind: StructKind::Fence,
                name: "fence".into(),
                condemned: false,
                walls: vec![fence],
                load: None,
                center: start,
                interior: None,
            });
        }
        let pit = Vec3::new((l[0] + l[2]) * 0.5, 0.0, fz - 1.0);
        self.column(pit + Vec3::new(0.0, 0.2, 0.0), 0.4, 0.8, rgb(0x6d6a66), Pattern::Brick);
        for (dx, dz) in [(1.6, 0.6), (-1.6, 0.4)] {
            self.prop(PropKind::Chair, pit + Vec3::new(dx, 0.0, dz), 0.0);
        }
        self.prop(PropKind::Barrel, pit + Vec3::new(3.0, 0.0, -0.5), 0.0);
        // a scruffy spruce and some overgrown bushes
        self.plant(models::SPRUCE, l[2] - 2.5, fz - 3.5, 0.75);
        for (x, z) in [(l[0] + 1.5, fz - 3.0), (l[2] - 1.5, fz + 3.5), (l[0] + 12.0, fz + 3.2)] {
            let s = self.rng.range(0.9, 1.3);
            self.plant(models::BUSH, x, z, s);
        }
        self.t.spots.push(pit + Vec3::new(0.0, 0.1, -2.0));
    }

    fn tower(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        let (hw, hd) = (6.5f32, 6.5f32);
        let floors = 5;
        let fh = 3.4;
        let top = floors as f32 * fh;
        let t = 0.3;
        let shell = rgb(0xb7b9b6);
        let glass = [0.32, 0.45, 0.55, 1.0];
        self.t.tower_rect = [cx - hw, cz - hd, cx + hw, cz + hd];
        self.t.tower_roof_y = top + 0.15;
        // shell: back and sides full height; the front (facing -z) has a 2.4 m glass double door in the lobby
        self.solid(Vec3::new(cx, top * 0.5, cz + hd), Vec3::new(2.0 * hw, top, t), 0.0, shell, Pattern::Concrete, true);
        self.solid(Vec3::new(cx - hw, top * 0.5, cz), Vec3::new(t, top, 2.0 * hd), 0.0, shell, Pattern::Concrete, true);
        self.solid(Vec3::new(cx + hw, top * 0.5, cz), Vec3::new(t, top, 2.0 * hd), 0.0, shell, Pattern::Concrete, true);
        let door_w = 2.4;
        let side_w = hw - door_w * 0.5;
        self.solid(Vec3::new(cx - hw + side_w * 0.5, 1.3, cz - hd), Vec3::new(side_w, 2.6, t * 0.5), 0.0, GLASS_TINT, Pattern::Plain, true);
        self.solid(Vec3::new(cx + hw - side_w * 0.5, 1.3, cz - hd), Vec3::new(side_w, 2.6, t * 0.5), 0.0, GLASS_TINT, Pattern::Plain, true);
        self.solid(Vec3::new(cx, (2.6 + top) * 0.5, cz - hd), Vec3::new(2.0 * hw, top - 2.6, t), 0.0, shell, Pattern::Concrete, true);
        // window bands on every side above the lobby
        for fl in 1..floors {
            let y = fl as f32 * fh + 1.6;
            for (p, size) in [
                (Vec3::new(cx, y, cz - hd - 0.16), Vec3::new(2.0 * hw - 1.0, 1.4, 0.05)),
                (Vec3::new(cx, y, cz + hd + 0.16), Vec3::new(2.0 * hw - 1.0, 1.4, 0.05)),
                (Vec3::new(cx - hw - 0.16, y, cz), Vec3::new(0.05, 1.4, 2.0 * hd - 1.0)),
                (Vec3::new(cx + hw + 0.16, y, cz), Vec3::new(0.05, 1.4, 2.0 * hd - 1.0)),
            ] {
                self.deco(p, size, glass, Pattern::Plain);
            }
        }
        self.t.statics.push(DrawItem::cuboid(Vec3::new(cx, 3.1, cz - hd - 0.2), Vec3::new(5.0, 0.5, 0.1), rgb(0x4ac2e8)).glow(0.5).emit(1.2));
        let interior = self.t.interiors.len();
        self.t.interiors.push(Interior { name: "the tower lobby".into(), x0: cx - hw + t, z0: cz - hd + t, x1: cx + hw - t, z1: cz + hd - t, top });
        self.deco(Vec3::new(cx, 0.02, cz), Vec3::new(2.0 * hw - 0.4, 0.04, 2.0 * hd - 0.4), rgb(0xd8d4cc), Pattern::Tile);
        // glass double doors
        for (hx, yaw, swing) in [(cx - door_w * 0.5, 0.0f32, -1.0f32), (cx + door_w * 0.5, PI, 1.0)] {
            self.t.doors.push(Door {
                hinge: Vec3::new(hx, 0.0, cz - hd),
                yaw,
                width: door_w * 0.5,
                height: 2.5,
                swing,
                glass: true,
                condemned: false,
                color: GLASS_TINT,
            });
        }
        self.t.nav_doors.push(NavDoor { mid: Vec3::new(cx, 0.0, cz - hd), along: Vec3::X, half_w: door_w * 0.5 });
        // reception desk and a couple of chairs
        self.solid(Vec3::new(cx - 2.0, 0.55, cz - 2.0), Vec3::new(3.0, 1.1, 0.8), 0.0, rgb(0x3a3d42), Pattern::Metal, true);
        self.prop(PropKind::Chair, Vec3::new(cx - 2.0, 0.0, cz - 1.2), PI);
        self.prop(PropKind::Armchair, Vec3::new(cx + 3.5, 0.0, cz - 4.0), 0.0);
        self.prop(PropKind::Armchair, Vec3::new(cx + 1.8, 0.0, cz - 4.0), 0.0);
        // stairwell in the back-right corner: four flights per floor around a core, up to a hatch in the roof
        let (sx, sz) = (cx + hw - t * 0.5 - 4.0, cz + hd - t * 0.5 - 4.0);
        let core = rgb(0x9a9c9a);
        let step_c = rgb(0x8d8f8c);
        self.solid(Vec3::new(sx + 2.0, top * 0.5, sz + 2.0), Vec3::new(1.6, top, 1.6), 0.0, core, Pattern::Plain, true);
        let rise = 0.17;
        let steps = 5;
        let flight_h = rise * steps as f32;
        let flights = (top / flight_h).round() as usize;
        // corners (landings) and the run of each side, going counter-clockwise: south +x, east +z, north -x, west -z
        let corner = [(0.6, 0.6), (3.4, 0.6), (3.4, 3.4), (0.6, 3.4)];
        for k in 0..flights {
            let side = k % 4;
            let base = k as f32 * flight_h;
            let (lx, lz) = corner[side];
            if base > 0.01 {
                self.solid(Vec3::new(sx + lx, base - 0.08, sz + lz), Vec3::new(1.2, 0.16, 1.2), 0.0, step_c, Pattern::Plain, false);
            }
            for s in 0..steps {
                let u = 1.2 + (s as f32 + 0.5) * 0.32;
                let y = base + (s as f32 + 1.0) * rise;
                let (px, pz, size) = match side {
                    0 => (sx + u, sz + 0.6, Vec3::new(0.32, 0.16, 1.2)),
                    1 => (sx + 3.4, sz + u, Vec3::new(1.2, 0.16, 0.32)),
                    2 => (sx + 4.0 - u, sz + 3.4, Vec3::new(0.32, 0.16, 1.2)),
                    _ => (sx + 0.6, sz + 4.0 - u, Vec3::new(1.2, 0.16, 0.32)),
                };
                self.solid(Vec3::new(px, y - 0.08, pz), size, 0.0, step_c, Pattern::Plain, false);
            }
        }
        // lobby ceiling (with the stairwell left open) and the roof (with the hatch), parapets
        let ceil = rgb(0xe9e7e2);
        for (y, color) in [(fh, ceil), (top, rgb(0x6d6f73))] {
            self.solid(Vec3::new((cx - hw + sx) * 0.5, y + 0.075, cz), Vec3::new(sx - (cx - hw), 0.15, 2.0 * hd), 0.0, color, Pattern::Plain, false);
            self.solid(Vec3::new(sx + 2.0, y + 0.075, (cz - hd + sz) * 0.5), Vec3::new(4.0, 0.15, sz - (cz - hd)), 0.0, color, Pattern::Plain, false);
        }
        let _ = interior;
        for (p, size) in [
            (Vec3::new(cx, top + 0.6, cz - hd), Vec3::new(2.0 * hw, 0.9, 0.25)),
            (Vec3::new(cx, top + 0.6, cz + hd), Vec3::new(2.0 * hw, 0.9, 0.25)),
            (Vec3::new(cx - hw, top + 0.6, cz), Vec3::new(0.25, 0.9, 2.0 * hd)),
            (Vec3::new(cx + hw, top + 0.6, cz), Vec3::new(0.25, 0.9, 2.0 * hd)),
        ] {
            self.solid(p, size, 0.0, shell, Pattern::Plain, false);
        }
        self.solid(Vec3::new(cx - 3.0, top + 0.9, cz + 2.0), Vec3::new(2.0, 1.5, 1.4), 0.0, rgb(0x9aa1a6), Pattern::Metal, false);
        self.t.spots.push(Vec3::new(cx - 3.0, top + 0.3, cz - 2.0));
        self.t.spots.push(Vec3::new(cx + 1.0, 0.1, cz - 4.5));
        // a little lawn around it
        self.tree(l[0] + 2.0, l[1] + 2.0, 1.0);
        self.tree(l[2] - 2.0, l[3] - 2.0, 1.1);
    }

    fn construction(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        let wood = rgb(0xc9a46b);
        // scaffolding: poles and two plank decks
        for i in 0..4 {
            for j in 0..2 {
                let p = Vec3::new(l[0] + 3.0 + i as f32 * 2.6, 3.0, l[1] + 3.0 + j as f32 * 1.6);
                self.column(p, 6.0, 0.05, rgb(0x8a8f94), Pattern::Metal);
            }
        }
        for y in [2.5f32, 5.0] {
            self.solid(Vec3::new(l[0] + 6.9, y, l[1] + 3.8), Vec3::new(8.2, 0.1, 1.9), 0.0, wood, Pattern::Planks, false);
        }
        // a half-built frame
        let fx = l[2] - 7.0;
        for i in 0..6 {
            self.column(Vec3::new(fx - 4.0 + i as f32 * 1.6, 1.5, cz + 3.5), 3.0, 0.06, wood, Pattern::Planks);
            self.column(Vec3::new(fx - 4.0 + i as f32 * 1.6, 1.5, cz + 9.5), 3.0, 0.06, wood, Pattern::Planks);
        }
        self.deco(Vec3::new(fx, 3.05, cz + 3.5), Vec3::new(8.4, 0.12, 0.12), wood, Pattern::Planks);
        self.deco(Vec3::new(fx, 3.05, cz + 9.5), Vec3::new(8.4, 0.12, 0.12), wood, Pattern::Planks);
        // materials to throw around
        for k in 0..6 {
            self.prop(PropKind::Plank, Vec3::new(cx - 6.0, 0.05 + k as f32 * 0.12, cz - 4.0), 0.0);
        }
        for k in 0..4 {
            self.prop(PropKind::Crate, Vec3::new(cx + k as f32 * 0.85, 0.0, cz - 6.5), 0.0);
        }
        self.prop(PropKind::Crate, Vec3::new(cx + 0.4, 0.62, cz - 6.5), 0.4);
        for k in 0..5 {
            self.prop(PropKind::Cone, Vec3::new(l[0] + 2.0 + k as f32 * 1.5, 0.0, l[3] - 1.5), 0.0);
        }
        self.prop(PropKind::Barrel, Vec3::new(cx + 5.0, 0.0, cz - 2.0), 0.0);
        self.prop(PropKind::Propane, Vec3::new(cx + 5.8, 0.0, cz - 2.6), 0.0);
        self.solid(Vec3::new(l[2] - 2.5, 0.7, l[1] + 2.0), Vec3::new(3.0, 1.4, 1.8), 0.0, rgb(0xc65a1e), Pattern::Metal, true);
        self.solid(Vec3::new(l[0] + 2.0, 1.15, cz + 2.0), Vec3::new(1.2, 2.3, 1.2), 0.0, rgb(0x2f6aa8), Pattern::Plain, true);
        self.t.spots.push(Vec3::new(l[0] + 6.0, 5.1, l[1] + 3.8));
        self.t.spots.push(Vec3::new(cx + 2.0, 0.1, cz + 6.0));
    }
}

/// Builds the town. `seed` varies colours, fences, parked cars and which third house is condemned.
pub fn build(seed: u64) -> Town {
    let t = Town {
        statics: Vec::new(),
        roofs: Vec::new(),
        solids: Vec::new(),
        columns: Vec::new(),
        hulls: Vec::new(),
        structures: Vec::new(),
        doors: Vec::new(),
        props: Vec::new(),
        interiors: Vec::new(),
        spots: Vec::new(),
        rings: Vec::new(),
        cop_spawns: Vec::new(),
        nav_blocks: Vec::new(),
        nav_doors: Vec::new(),
        residents: Vec::new(),
        signs: Vec::new(),
        spawn: Vec3::ZERO,
        spawn_yaw: 0.0,
        shop: Vec3::ZERO,
        tower_rect: [0.0; 4],
        tower_roof_y: 0.0,
        water_tower_top: Vec3::ZERO,
        blocks: Vec::new(),
    };
    let mut b = B { t, rng: Rng::new(seed) };
    // ground: fields around the town, asphalt under it
    let field = rgb(0x6e7845);
    let fw = 160.0;
    for (x, z, hx, hz) in [
        (0.0, -(HALF + fw / 2.0), HALF + fw, fw / 2.0),
        (0.0, HALF + fw / 2.0, HALF + fw, fw / 2.0),
        (-(HALF + fw / 2.0), 0.0, fw / 2.0, HALF),
        (HALF + fw / 2.0, 0.0, fw / 2.0, HALF),
    ] {
        b.deco(Vec3::new(x, -0.05, z), Vec3::new(hx * 2.0, 0.1, hz * 2.0), field, Pattern::Grass);
    }
    b.deco(Vec3::new(0.0, -0.05, 0.0), Vec3::new(2.0 * HALF, 0.1, 2.0 * HALF), rgb(0x3a3b40), Pattern::Asphalt);
    // which blocks are where, and where the houses go (to pick the condemned ones first)
    let mut house_slots: Vec<(usize, usize, Vec3)> = Vec::new();
    let mut trailer_center = Vec3::ZERO;
    for (bz, row) in LAYOUT.iter().enumerate() {
        for (bx, &kind) in row.iter().enumerate() {
            let x0 = -HALF + ROAD + bx as f32 * (BLOCK + ROAD);
            let z0 = -HALF + ROAD + bz as f32 * (BLOCK + ROAD);
            b.t.blocks.push(([x0, z0, x0 + BLOCK, z0 + BLOCK], kind));
            let l = [x0 + WALK, z0 + WALK, x0 + BLOCK - WALK, z0 + BLOCK - WALK];
            if kind == Kind::Res {
                for k in 0..4 {
                    let (a, bb) = (k % 2, k / 2);
                    house_slots.push((b.t.blocks.len() - 1, k, Vec3::new(l[0] + 5.75 + a as f32 * 11.5, 0.0, l[1] + 5.75 + bb as f32 * 11.5)));
                }
            }
            if kind == Kind::Trailer {
                trailer_center = Vec3::new(x0 + BLOCK * 0.5, 0.0, z0 + BLOCK * 0.5);
            }
        }
    }
    let mut by_dist: Vec<usize> = (0..house_slots.len()).collect();
    by_dist.sort_by(|&a, &c| house_slots[a].2.distance(trailer_center).total_cmp(&house_slots[c].2.distance(trailer_center)));
    let mut condemned_houses = vec![by_dist[0], by_dist[1]];
    let others: Vec<usize> = by_dist[2..].to_vec();
    condemned_houses.push(*b.rng.pick(&others));
    let surnames = [
        "Okafor",
        "Lindqvist",
        "Delgado",
        "Brennan",
        "Nakamura",
        "Petrov",
        "Haddad",
        "Moreau",
        "Kowalski",
        "Abernathy",
        "Quintero",
        "Sato",
        "Mbeki",
        "Fairweather",
        "Castellanos",
        "Oyelaran",
        "Huang",
        "Vasquez",
        "McAllister",
        "Iyer",
        "Dubois",
        "Stavros",
        "Achterberg",
        "Nguyen",
    ];
    let mut name_iter = surnames.iter().map(|s| format!("the {s} house"));
    for (bi, (rect, kind)) in b.t.blocks.clone().into_iter().enumerate() {
        let [x0, z0, x1, z1] = rect;
        let lot = match kind {
            Kind::Res | Kind::Park | Kind::Trailer | Kind::Tower => (rgb(0x5f8a3e), Pattern::Grass),
            Kind::Down | Kind::Gas | Kind::Plaza => (rgb(0xbdb7ab), Pattern::Concrete),
            Kind::Constr => (rgb(0x8a6e4e), Pattern::Asphalt),
        };
        b.deco(Vec3::new((x0 + x1) * 0.5, 0.005, (z0 + z1) * 0.5), Vec3::new(BLOCK - 0.05, 0.02, BLOCK - 0.05), lot.0, lot.1);
        b.sidewalks(x0, z0, x1, z1);
        b.lamp(x0 + 0.6, z0 + 0.6, CURB, -std::f32::consts::FRAC_1_SQRT_2, -std::f32::consts::FRAC_1_SQRT_2);
        b.lamp(x1 - 0.6, z1 - 0.6, CURB, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
        let hyd = Vec3::new(x1 - 0.8, CURB, z0 + 0.8);
        b.column(hyd + Vec3::new(0.0, 0.35, 0.0), 0.7, 0.14, rgb(0xd23b2f), Pattern::Metal);
        let can_x = x0 + b.rng.range(6.0, BLOCK - 6.0);
        b.prop(PropKind::TrashCan, Vec3::new(can_x, CURB, z1 - 0.5), 0.0);
        b.t.spots.push(Vec3::new(x0 + 1.3, CURB + 0.1, z1 - 1.3));
        b.t.spots.push(Vec3::new(x1 - 1.3, CURB + 0.1, z0 + 2.2));
        let l = [x0 + WALK, z0 + WALK, x1 - WALK, z1 - WALK];
        match kind {
            Kind::Res => {
                let mut condemned = [false; 4];
                let mut names: [String; 4] = Default::default();
                for k in 0..4 {
                    let slot = house_slots.iter().position(|(blk, kk, _)| *blk == bi && *kk == k).unwrap();
                    condemned[k] = condemned_houses.contains(&slot);
                    names[k] = name_iter.next().unwrap_or_else(|| "a house".into());
                }
                b.res(l, &condemned, &names);
            }
            Kind::Down => b.down(l),
            Kind::Gas => b.gas(l),
            Kind::Plaza => b.plaza(l),
            Kind::Park => b.park(l),
            Kind::Trailer => {
                let pick = b.rng.below(4);
                let mut names = ["the Hollis trailer", "the Pruitt trailer", "the Szabo trailer", "the Reyes trailer"].into_iter().map(String::from);
                b.trailer_park(l, pick, &mut names);
            }
            Kind::Tower => b.tower(l),
            Kind::Constr => b.construction(l),
        }
    }
    // roads: center dashes, cop spawns and parked cars
    let yellow = rgb(0xe8c547);
    for i in 0..=NB {
        let c = -HALF + ROAD / 2.0 + i as f32 * (BLOCK + ROAD);
        for s in 0..NB {
            let a = -HALF + ROAD + s as f32 * (BLOCK + ROAD) + 1.0;
            let bb = a + BLOCK - 2.0;
            let mut t = a + 3.0;
            while t + 3.0 <= bb {
                b.deco(Vec3::new(t + 1.5, 0.012, c), Vec3::new(3.0, 0.02, 0.12), yellow, Pattern::Plain);
                b.deco(Vec3::new(c, 0.012, t + 1.5), Vec3::new(0.12, 0.02, 3.0), yellow, Pattern::Plain);
                t += 9.0;
            }
            b.t.cop_spawns.push(Vec3::new((a + bb) * 0.5, 0.0, c));
            b.t.cop_spawns.push(Vec3::new(c, 0.0, (a + bb) * 0.5));
            let mut t = a + 2.0;
            while t + 4.5 < bb {
                for sd in [-1.0f32, 1.0] {
                    if b.rng.chance(0.07) {
                        b.prop(PropKind::Car, Vec3::new(t + 2.2, 0.0, c + sd * 2.9), FRAC_PI_2);
                    }
                    if b.rng.chance(0.07) {
                        b.prop(PropKind::Car, Vec3::new(c + sd * 2.9, 0.0, t + 2.2), 0.0);
                    }
                }
                t += 6.0;
            }
        }
    }
    // crosswalks at the inner intersections
    let white = rgb(0xeeeeea);
    for i in 1..NB {
        for j in 1..NB {
            let cx = -HALF + ROAD / 2.0 + i as f32 * (BLOCK + ROAD);
            let cz = -HALF + ROAD / 2.0 + j as f32 * (BLOCK + ROAD);
            for k in 0..6 {
                let o = -3.0 + k as f32 * 1.2;
                b.deco(Vec3::new(cx + o, 0.013, cz - ROAD * 0.5 - 0.9), Vec3::new(0.5, 0.02, 1.6), white, Pattern::Plain);
                b.deco(Vec3::new(cx + o, 0.013, cz + ROAD * 0.5 + 0.9), Vec3::new(0.5, 0.02, 1.6), white, Pattern::Plain);
            }
        }
    }
    b.t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn town_has_everything_the_game_needs() {
        let t0 = std::time::Instant::now();
        let t = build(1);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let condemned = t.structures.iter().filter(|s| s.condemned).count();
        let houses = t.structures.iter().filter(|s| s.kind == StructKind::House).count() + t.hulls.len();
        println!(
            "town in {ms:.1} ms: {} static draws, {} solids, {} props, {} structures ({} condemned), {} doors, {} spots, {} interiors, {} houses",
            t.statics.len(),
            t.solids.len(),
            t.props.len(),
            t.structures.len(),
            condemned,
            t.doors.len(),
            t.spots.len(),
            t.interiors.len(),
            houses
        );
        assert_eq!(condemned, 5, "three houses, a trailer and the water tower");
        assert_eq!(t.signs.len(), 5);
        assert_eq!(houses, 24);
        assert!(t.structures.iter().any(|s| s.kind == StructKind::Canopy));
        assert!(t.structures.iter().filter(|s| s.kind == StructKind::Fence).count() >= 3);
        assert!(t.doors.len() >= 30, "doors: {}", t.doors.len());
        assert!(t.spots.len() >= 40);
        assert!(t.tower_roof_y > 16.0);
        // the two condemned houses nearest the trailer park are within one block of it
        let trailer = t.blocks.iter().find(|b| b.1 == Kind::Trailer).unwrap().0;
        let tc = Vec3::new((trailer[0] + trailer[2]) * 0.5, 0.0, (trailer[1] + trailer[3]) * 0.5);
        let near = t.structures.iter().filter(|s| s.condemned && s.kind == StructKind::House && s.center.distance(tc) < 45.0).count();
        assert!(near >= 2, "{near} condemned houses near the trailer park");
        // the same seed builds the same town
        let again = build(1);
        assert_eq!(again.props.len(), t.props.len());
        assert_eq!(again.statics.len(), t.statics.len());
    }
}
