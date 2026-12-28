//! The town, built from code, after a real small American county-seat town. It is a grid of 56 m (184 ft) blocks,
//! small for an American town (Portland's famously short blocks are 200 ft), cut by 10 m local streets and an 18 m
//! Main Street with angle parking. Downtown is three blocks of two-part commercial buildings round the town square
//! and its town hall. Houses stand on 55 × 82 ft lots behind tree lawns. The gas station, the motel and the trailer
//! park are at the edges, where the highways and the cheap land are. The railroad and the grain elevator are just
//! outside town.
//!
//! The pieces:
//!
//! - `kit`: wall dressing (casings, sills, shutters, corner boards), gable roofs, porches and garage doors.
//! - `homes`: ranch, Cape Cod, bungalow and gable-front houses on their lots, and the trailer park.
//! - `streets`: sidewalks, tree lawns, street trees and lights, crosswalks, signs, the signal and parking.
//! - `downtown`: the commercial blocks, the office tower's block, the gas station and strip mall, and the motel.
//! - `civic`: the town square and town hall, the park, the fire station and post office, the construction site,
//!   the railroad and the grain elevator.
//!
//! This module only describes the town; `world.rs` turns the description into physics bodies.
//!
//! Five structures are condemned (an orange X marks them): the two houses nearest the trailer park, one other house,
//! one trailer and the water tower. Only those, the gas canopy and the fences can break; everything else stands.

mod civic;
mod downtown;
mod homes;
mod kit;
mod streets;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bt_engine::destruct::{self, Material};
use bt_engine::physics::{Quat, Vec3};
use bt_engine::render::{DrawItem, Pattern, Shape};
use bt_engine::rng::Rng;

use crate::models;
use crate::props::PropKind;

use kit::Gable;
pub use kit::{Dress, dress_panel};
pub use streets::LAWN;
use streets::Strip;

/// A block, curb to curb.
pub const BLOCK: f32 = 56.0;
/// A local street, curb to curb: two 10 ft lanes and a parking lane on each side.
pub const ROAD: f32 = 10.0;
/// Main Street: two lanes and 45° angle parking on each side.
pub const MAIN_W: f32 = 18.0;
pub const NB: usize = 4;
/// Which east–west street is Main Street, counting from the north edge of town.
pub const MAIN: usize = 2;
pub const ROADS_X: [f32; NB + 1] = [ROAD; NB + 1];
pub const ROADS_Z: [f32; NB + 1] = [ROAD, ROAD, MAIN_W, ROAD, ROAD];
const fn span(roads: &[f32; NB + 1]) -> f32 {
    let mut s = NB as f32 * BLOCK;
    let mut i = 0;
    while i <= NB {
        s += roads[i];
        i += 1;
    }
    s
}
pub const HALF_X: f32 = span(&ROADS_X) / 2.0;
pub const HALF_Z: f32 = span(&ROADS_Z) / 2.0;
/// Half the side of the square that holds the town.
pub const HALF: f32 = if HALF_X > HALF_Z { HALF_X } else { HALF_Z };
pub const CURB: f32 = 0.15;
pub const WALL_H: f32 = 3.0;

/// The centre and width of the `i`-th north–south street (0 is the west edge of town).
pub fn road_x(i: usize) -> (f32, f32) {
    let x = -HALF_X + ROADS_X[..i].iter().sum::<f32>() + i as f32 * BLOCK;
    (x + ROADS_X[i] * 0.5, ROADS_X[i])
}

/// The centre and width of the `j`-th east–west street (0 is the north edge of town).
pub fn road_z(j: usize) -> (f32, f32) {
    let z = -HALF_Z + ROADS_Z[..j].iter().sum::<f32>() + j as f32 * BLOCK;
    (z + ROADS_Z[j] * 0.5, ROADS_Z[j])
}

/// A block's rectangle, curb to curb: [x0, z0, x1, z1].
pub fn block_rect(bx: usize, bz: usize) -> [f32; 4] {
    let (cx, wx) = road_x(bx);
    let (cz, wz) = road_z(bz);
    let (x0, z0) = (cx + wx * 0.5, cz + wz * 0.5);
    [x0, z0, x0 + BLOCK, z0 + BLOCK]
}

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
    Civic,
    Motel,
}

/// The blocks, rows from north to south. Main Street runs between the second and third rows.
pub const LAYOUT: [[Kind; NB]; NB] = [
    [Kind::Res, Kind::Civic, Kind::Res, Kind::Trailer],
    [Kind::Res, Kind::Down, Kind::Down, Kind::Gas],
    [Kind::Park, Kind::Plaza, Kind::Down, Kind::Tower],
    [Kind::Res, Kind::Res, Kind::Constr, Kind::Motel],
];

/// The sidewalk zone round a block (west, north, east, south) and whether it has a tree lawn. Downtown walks are
/// paved curb to building, wider on Main Street; everywhere else a grass strip separates the walk from the curb.
fn walks(kind: Kind, bz: usize) -> ([f32; 4], bool) {
    let paved = matches!(kind, Kind::Down | Kind::Plaza | Kind::Gas | Kind::Tower);
    let mut w = [if paved { 4.0 } else { 3.0 }; 4];
    if paved {
        if bz + 1 == MAIN {
            w[3] = 4.5;
        }
        if bz == MAIN {
            w[1] = 4.5;
        }
    }
    (w, !paved)
}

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
    /// Trim drawn on each panel, which falls with it.
    pub dress: Option<Dress>,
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
    /// Index into `Town::decor`: the trim that rides with the load, in its own frame.
    pub decor: Option<usize>,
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
    /// Trim that moves with a load (see `Load::decor`), in the load's own frame.
    pub decor: Vec<Vec<DrawItem>>,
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
    /// How busy each ring's sidewalks are, relative to a residential block's.
    pub ring_weight: Vec<f32>,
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
    /// Driveway aprons across the tree lawns: centre and half width.
    aprons: Vec<(Vec3, f32)>,
    /// Tree lawns to fill once every apron is known.
    lawns: Vec<Strip>,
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
        WallSpec { start: f.p(start.x, start.y, start.z), yaw: f.yaw + local_yaw, cols, rows, panel, thickness, mats, color, pattern, dress: None }
    }

    /// An unbreakable wall: runs of identical panels merge into one box each; glass stays see-through. Its trim is
    /// drawn panel by panel, as it would be on a breakable wall.
    fn static_wall(&mut self, w: &WallSpec) {
        let along = w.along();
        if w.dress.is_some() {
            let rot = Quat::from_rotation_y(w.yaw);
            for row in 0..w.rows {
                for col in 0..w.cols {
                    let center = w.start + along * ((col as f32 + 0.5) * w.panel.0) + Vec3::Y * ((row as f32 + 0.5) * w.panel.1);
                    dress_panel(w, col, row, center, rot, &mut self.t.statics);
                }
            }
        }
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
                    self.t
                        .statics
                        .push(DrawItem::new(Shape::Box, center, Quat::from_rotation_y(w.yaw), size * Vec3::new(1.0, 1.0, 0.5), GLASS_TINT).rough(0.04));
                    self.t.solids.push(Solid { center, half: size * 0.5, yaw: w.yaw });
                    self.t.nav_blocks.push(Self::footprint(center, size * 0.5, w.yaw));
                } else {
                    self.solid(center, size, w.yaw, w.color, w.pattern, true);
                }
                c = e;
            }
        }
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

    /// The office tower: five floors over a glass lobby, and stairs round a core up to a hatch in the roof.
    fn tower(&mut self, cx: f32, cz: f32) {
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
    }
}

/// Builds the town. `seed` varies colours, house types, fences, parked cars and which third house is condemned.
pub fn build(seed: u64) -> Town {
    let t = Town {
        statics: Vec::new(),
        decor: Vec::new(),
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
        ring_weight: Vec::new(),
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
    let mut b = B { t, rng: Rng::new(seed), aprons: Vec::new(), lawns: Vec::new() };
    // ground: fields round the town, asphalt under it
    let field = rgb(0x6e7845);
    // out past where the haze hides everything (480 m) from anywhere in town, so the edge never shows
    let fw = 520.0;
    for (x, z, hx, hz) in [
        (0.0, -(HALF_Z + fw / 2.0), HALF_X + fw, fw / 2.0),
        (0.0, HALF_Z + fw / 2.0, HALF_X + fw, fw / 2.0),
        (-(HALF_X + fw / 2.0), 0.0, fw / 2.0, HALF_Z),
        (HALF_X + fw / 2.0, 0.0, fw / 2.0, HALF_Z),
    ] {
        b.deco(Vec3::new(x, -0.05, z), Vec3::new(hx * 2.0, 0.1, hz * 2.0), field, Pattern::Grass);
    }
    b.deco(Vec3::new(0.0, -0.05, 0.0), Vec3::new(2.0 * HALF_X, 0.1, 2.0 * HALF_Z), rgb(0x3a3b40), Pattern::Asphalt);
    // which blocks are where, and the house lots (to pick the condemned houses first)
    let mut lots: Vec<(usize, Vec3)> = Vec::new();
    let mut trailer_center = Vec3::ZERO;
    for (bz, row) in LAYOUT.iter().enumerate() {
        for (bx, &kind) in row.iter().enumerate() {
            let r = block_rect(bx, bz);
            b.t.blocks.push((r, kind));
            let (w, _) = walks(kind, bz);
            let l = [r[0] + w[0], r[1] + w[1], r[2] - w[2], r[3] - w[3]];
            if kind == Kind::Res {
                for f in homes::lots(l) {
                    lots.push((b.t.blocks.len() - 1, f.p(0.0, 0.0, homes::LOT_D * 0.5)));
                }
            }
            if kind == Kind::Trailer {
                trailer_center = Vec3::new((r[0] + r[2]) * 0.5, 0.0, (r[1] + r[3]) * 0.5);
            }
        }
    }
    let mut by_dist: Vec<usize> = (0..lots.len()).collect();
    by_dist.sort_by(|&a, &c| lots[a].1.distance(trailer_center).total_cmp(&lots[c].1.distance(trailer_center)));
    let mut condemned = vec![by_dist[0], by_dist[1]];
    condemned.push(*b.rng.pick(&by_dist[2..]));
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
        "Halvorsen",
        "Ferreira",
        "Kaminski",
        "Osei",
        "Lindgren",
        "Takahashi",
    ];
    let mut names = surnames.iter().map(|s| format!("the {s} house"));
    for (bi, (rect, kind)) in b.t.blocks.clone().into_iter().enumerate() {
        let bz = bi / NB;
        let [x0, z0, x1, z1] = rect;
        let (w, lawn) = walks(kind, bz);
        let ground = match kind {
            Kind::Down | Kind::Gas => (rgb(0xbdb7ab), Pattern::Concrete),
            Kind::Constr => (rgb(0x8a6e4e), Pattern::Dirt),
            _ => (rgb(0x5f8a3e), Pattern::Grass),
        };
        b.deco(Vec3::new((x0 + x1) * 0.5, 0.005, (z0 + z1) * 0.5), Vec3::new(BLOCK - 0.05, 0.02, BLOCK - 0.05), ground.0, ground.1);
        b.sidewalks(rect, w, lawn);
        // downtown is busier than the side streets
        b.t.ring_weight.push(match kind {
            Kind::Down | Kind::Plaza => 3.0,
            Kind::Gas | Kind::Tower | Kind::Park => 2.0,
            _ => 1.0,
        });
        let can_x = x0 + b.rng.range(8.0, BLOCK - 8.0);
        b.prop(PropKind::TrashCan, Vec3::new(can_x, CURB, z1 - 0.6), 0.0);
        b.t.spots.push(Vec3::new(x0 + 1.3, CURB + 0.1, z1 - 1.3));
        b.t.spots.push(Vec3::new(x1 - 1.3, CURB + 0.1, z0 + 2.2));
        let l = [x0 + w[0], z0 + w[1], x1 - w[2], z1 - w[3]];
        match kind {
            Kind::Res => {
                let here: Vec<usize> = (0..lots.len()).filter(|&i| lots[i].0 == bi).collect();
                let c: Vec<bool> = here.iter().map(|i| condemned.contains(i)).collect();
                let n: Vec<String> = here.iter().map(|_| names.next().unwrap_or_else(|| "a house".into())).collect();
                b.res(l, w[1], &c, &n);
            }
            Kind::Down => b.down(l, if bz + 1 == MAIN { 1.0 } else { -1.0 }),
            Kind::Gas => b.gas(l),
            Kind::Plaza => b.plaza(l),
            Kind::Park => b.park(l),
            Kind::Trailer => {
                let pick = b.rng.below(6);
                let mut names =
                    ["the Hollis trailer", "the Pruitt trailer", "the Szabo trailer", "the Reyes trailer", "the Dunbar trailer", "the Kozak trailer"]
                        .into_iter()
                        .map(String::from);
                b.trailer_park(l, pick, &mut names);
            }
            Kind::Tower => b.tower_block(l),
            Kind::Constr => b.construction(l),
            Kind::Civic => b.civic(l),
            Kind::Motel => b.motel(l),
        }
    }
    b.finish_lawns();
    b.streets();
    b.outskirts();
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
        let houses = t.residents.len();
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
        assert_eq!(houses, 30, "five residential blocks of six lots");
        assert!(t.structures.iter().any(|s| s.kind == StructKind::Canopy));
        assert!(t.structures.iter().filter(|s| s.kind == StructKind::Fence).count() >= 3);
        assert!(t.doors.len() >= 30, "doors: {}", t.doors.len());
        assert!(t.spots.len() >= 40);
        assert!(t.tower_roof_y > 16.0);
        // the two condemned houses nearest the trailer park are on the next block over
        let trailer = t.blocks.iter().find(|b| b.1 == Kind::Trailer).unwrap().0;
        let tc = Vec3::new((trailer[0] + trailer[2]) * 0.5, 0.0, (trailer[1] + trailer[3]) * 0.5);
        let near = t.structures.iter().filter(|s| s.condemned && s.kind == StructKind::House && s.center.distance(tc) < BLOCK + ROAD).count();
        assert!(near >= 2, "{near} condemned houses near the trailer park");
        // the same seed builds the same town
        let again = build(1);
        assert_eq!(again.props.len(), t.props.len());
        assert_eq!(again.statics.len(), t.statics.len());
    }

    #[test]
    fn the_grid_adds_up() {
        let (w, ww) = road_x(0);
        assert!((w - ww * 0.5 + HALF_X).abs() < 1e-4, "the west street starts at the edge");
        let (e, ew) = road_x(NB);
        assert!((e + ew * 0.5 - HALF_X).abs() < 1e-4, "the east street ends at the edge");
        let (m, mw) = road_z(MAIN);
        assert_eq!(mw, MAIN_W);
        let north = block_rect(0, MAIN - 1);
        let south = block_rect(0, MAIN);
        assert!((north[3] - (m - mw * 0.5)).abs() < 1e-4 && (south[1] - (m + mw * 0.5)).abs() < 1e-4, "Main Street fits between its blocks");
        // every lot in a residential block is at least 50 ft wide and 25 ft deeper than the house setback
        let r = block_rect(0, 0);
        let (wk, _) = walks(Kind::Res, 0);
        let l = [r[0] + wk[0], r[1] + wk[1], r[2] - wk[2], r[3] - wk[3]];
        assert!((l[2] - l[0]) / 3.0 >= 50.0 * 0.3048);
    }
}
