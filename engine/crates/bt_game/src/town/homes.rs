//! Houses and the trailer park.
//!
//! A residential block holds six lots, three facing each of its two long streets. Each lot is about 16.7 × 25 m
//! (55 × 82 ft); real small-town codes ask for at least 50 ft of frontage, a 25 ft front yard and 5 ft side yards.
//! Every house is one of four real American types:
//!
//! - **Ranch:** one storey, long and low, a shallow side-gable roof, an attached garage.
//! - **Cape Cod:** one and a half storeys, a steep side gable, two dormers, shutters, a centre door.
//! - **Craftsman bungalow:** a front-gable roof and a full-width front porch on posts.
//! - **Front-gabled vernacular house:** narrow and deep, a steep front gable, a porch.
//!
//! Each house has a walkway, foundation shrubs and a curbside mailbox. All but the ranch have a driveway down one
//! side to a detached garage. The walls are the same 1 m panels as before, so condemned houses still come apart.
//!
//! Trailers are real single-wides: 4.3 × 16 m (14 × 52 ft), at the small end of the 12–18 × 40–80 ft range. They
//! stand on pads along a private drive, with skirting, steps and carports.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Ranch,
    Cape,
    Bungalow,
    GableFront,
}

struct Plan {
    w: usize,
    d: usize,
    rise: f32,
    front_gable: bool,
    setback: f32,
}

fn plan(style: Style) -> Plan {
    match style {
        Style::Ranch => Plan { w: 11, d: 8, rise: 1.8, front_gable: false, setback: 7.0 },
        Style::Cape => Plan { w: 9, d: 8, rise: 3.4, front_gable: false, setback: 6.5 },
        Style::Bungalow => Plan { w: 8, d: 11, rise: 2.5, front_gable: true, setback: 6.5 },
        Style::GableFront => Plan { w: 7, d: 10, rise: 3.1, front_gable: true, setback: 6.0 },
    }
}

/// Lot frontage and depth.
pub const LOT_W: f32 = 50.0 / 3.0;
pub const LOT_D: f32 = 25.0;

/// The six lots of a residential block (the lot rectangle inside its sidewalks): each lot's frame sits on its front
/// lot line, facing the street (local -z).
pub fn lots(l: [f32; 4]) -> Vec<Frame> {
    let fw = (l[2] - l[0]) / 3.0;
    let mut out = Vec::new();
    for k in 0..3 {
        out.push(Frame::new(Vec3::new(l[0] + (k as f32 + 0.5) * fw, 0.0, l[1]), 0.0));
    }
    for k in 0..3 {
        out.push(Frame::new(Vec3::new(l[2] - (k as f32 + 0.5) * fw, 0.0, l[3]), PI));
    }
    out
}

const SIDINGS: [u32; 9] = [0xe8e4da, 0xd9c8a5, 0xa9bccb, 0xb7c2a3, 0xc9c5bd, 0xe6d59a, 0xd8b8a0, 0x8fa3b0, 0x9aa58a];
const BRICKS: [u32; 4] = [0x9c5a45, 0x8e4f3d, 0xa8674f, 0x7d5546];
const ROOFS: [u32; 6] = [0x3d3f44, 0x5a4a3f, 0x4a3b36, 0x2f3338, 0x55524c, 0x4b5245];
const DOORS: [u32; 6] = [0x7a3b2e, 0x2f4a5c, 0x3c5a3a, 0x5b4636, 0xb59c5a, 0x1f2a36];
const SHUTTERS: [u32; 5] = [0x1f2a22, 0x2d3b52, 0x5a2a2a, 0x2f2f2f, 0x3c5a3a];

impl B {
    /// A residential block: six houses with their yards. `walk` is the width of the sidewalk zone in front.
    pub(super) fn res(&mut self, l: [f32; 4], walk: f32, condemned: &[bool], names: &[String]) {
        for (k, lot) in lots(l).iter().enumerate() {
            let c = condemned.get(k).copied().unwrap_or(false);
            let style = if c {
                *self.rng.pick(&[Style::Cape, Style::GableFront, Style::Bungalow])
            } else {
                *self.rng.pick(&[Style::Ranch, Style::Ranch, Style::Cape, Style::Bungalow, Style::GableFront])
            };
            let name = names.get(k).cloned().unwrap_or_else(|| "a house".into());
            self.lot(lot, style, c, name, walk);
        }
    }

    /// One lot: the house, its garage and driveway, the walk, shrubs, a mailbox, the back yard.
    fn lot(&mut self, lot: &Frame, style: Style, condemned: bool, name: String, walk: f32) {
        let p = plan(style);
        let (hw, hd) = (p.w as f32 * 0.5, p.d as f32 * 0.5);
        let half = LOT_W * 0.5;
        let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        let house_x = match style {
            Style::Ranch => -side * 1.8,
            _ => -side * 1.35,
        };
        let c = lot.p(house_x, 0.0, p.setback + hd);
        let door_x = self.house(c, lot.yaw, style, condemned, name);
        let f = Frame::new(c, lot.yaw);
        let roof = rgb(*self.rng.pick(&ROOFS));
        let trim = rgb(*self.rng.pick(&[0xf2efe6, 0xf2efe6, 0xe9e2cf, 0x3a3a38]));
        // garage and driveway
        let (gx, gz_front) = match style {
            Style::Ranch => {
                let gw = 3.6;
                let gx = house_x + side * (hw + gw * 0.5);
                let gd = 6.5;
                let front = p.setback + 0.5;
                let gc = lot.p(gx, 0.0, front + gd * 0.5);
                let wall = rgb(*self.rng.pick(&SIDINGS));
                self.garage(&Frame::new(gc, lot.yaw), gw, gd, 2.8, 1.3, wall, roof, trim);
                (gx, front)
            }
            _ => {
                let gw = if self.rng.chance(0.5) { 6.0 } else { 3.8 };
                let gd = 6.0;
                let gx = side * (half - 0.9 - gw * 0.5);
                let gz = LOT_D - 1.4 - gd * 0.5;
                let gc = lot.p(gx, 0.0, gz);
                let wall = rgb(*self.rng.pick(&SIDINGS));
                self.garage(&Frame::new(gc, lot.yaw), gw, gd, 2.6, 1.6, wall, roof, trim);
                (gx, gz - gd * 0.5)
            }
        };
        let drive_w = 3.0;
        self.deco_yaw(Shape::Box, lot.p(gx, 0.02, gz_front * 0.5), Vec3::new(drive_w, 0.03, gz_front), lot.yaw, rgb(0xb8b3a9), Pattern::Concrete);
        // the apron over the tree lawn, flush with the sidewalk
        self.deco_yaw(
            Shape::Box,
            lot.p(gx, CURB + 0.012, -walk + LAWN * 0.5),
            Vec3::new(drive_w + 0.8, 0.02, LAWN + 0.02),
            lot.yaw,
            rgb(0xb8b3a9),
            Pattern::Concrete,
        );
        self.aprons.push((lot.p(gx, 0.0, -walk + LAWN * 0.5), drive_w * 0.5 + 0.6));
        if self.rng.chance(0.55) {
            let turn = if self.rng.chance(0.5) { 0.0 } else { PI };
            self.prop(PropKind::Car, lot.p(gx, 0.0, gz_front - 3.4), lot.yaw + turn);
        }
        // walk from the sidewalk to the door
        let walk_to = p.setback - if matches!(style, Style::Bungalow | Style::GableFront) { 2.6 } else { 1.3 };
        let wx = house_x + door_x;
        self.deco_yaw(Shape::Box, lot.p(wx, 0.022, walk_to * 0.5), Vec3::new(1.1, 0.03, walk_to), lot.yaw, rgb(0xb9b4aa), Pattern::Concrete);
        // foundation shrubs along the front, clear of the walk
        let shrubs = if condemned { 1.25 } else { 1.0 };
        for k in 0..p.w {
            let x = -hw + k as f32 + 0.5;
            if (x - door_x).abs() < 1.6 || self.rng.chance(0.3) {
                continue;
            }
            let at = f.p(x, 0.0, -hd - if matches!(style, Style::Bungalow | Style::GableFront) { 2.9 } else { 0.6 });
            let s = shrubs * self.rng.range(0.6, 0.85);
            self.plant(models::BUSH, at.x, at.z, s);
        }
        // a curbside mailbox on the tree lawn by the drive, and bins by the garage
        let mb = lot.p(gx - side * (drive_w * 0.5 + 0.8), 0.0, -walk + 0.55);
        self.column(Vec3::new(mb.x, CURB + 0.55, mb.z), 1.1, 0.05, rgb(0x404040), Pattern::Metal);
        let box_c = rgb(*self.rng.pick(&[0x2c3e66, 0x2f2f2f, 0x8a2f2a, 0xd8d4cc]));
        self.deco_yaw(Shape::Box, Vec3::new(mb.x, CURB + 1.2, mb.z), Vec3::new(0.25, 0.25, 0.48), lot.yaw, box_c, Pattern::Metal);
        self.prop(PropKind::TrashCan, lot.p(gx + side * (drive_w * 0.5 + 0.5), 0.0, gz_front - 0.6), lot.yaw);
        // a tree in the front or back yard, a picket fence on some
        if self.rng.chance(0.6) {
            let (tx, tz) = if self.rng.chance(0.5) { (-side * (half - 2.4), 2.6) } else { (-side * self.rng.range(1.0, half - 2.5), LOT_D - 4.0) };
            let t = lot.p(tx, 0.0, tz);
            let kind = *self.rng.pick(&[models::MAPLE, models::OAK, models::LINDEN, models::SPRUCE, models::STREET_TREE]);
            let s = if kind == models::SPRUCE { self.rng.range(0.7, 0.95) } else { self.rng.range(0.75, 1.0) };
            self.plant(kind, t.x, t.z, s);
        }
        if self.rng.chance(0.4) && !matches!(style, Style::Ranch) {
            let fz = 0.6;
            let (x0, x1) = if side > 0.0 { (-half + 0.5, wx - 0.9) } else { (wx + 0.9, half - 0.5) };
            let len = x1 - x0;
            if len > 2.5 {
                let cols = ((len / 1.2).floor() as usize).max(1);
                let start = Vec3::new(x0, 0.0, fz);
                let fence = B::wall(lot, start, ALONG_PX, cols, 1, (1.2, 0.95), 0.07, rgb(0xf2efe6), Pattern::Planks, |_, _| Some(FENCE));
                self.t.structures.push(StructureSpec {
                    kind: StructKind::Fence,
                    name: "fence".into(),
                    condemned: false,
                    walls: vec![fence],
                    load: None,
                    center: lot.p(x0, 0.0, fz),
                    interior: None,
                });
            }
        }
        // the back yard: a grill, a gnome, a clothesline, a stash spot
        let by = LOT_D - 3.5;
        if self.rng.chance(0.35) {
            self.prop(PropKind::Grill, lot.p(house_x + 1.5, 0.0, p.setback + p.d as f32 + 2.0), lot.yaw);
        }
        if self.rng.chance(0.25) {
            self.prop(PropKind::Gnome, lot.p(-side * (half - 1.2), 0.0, 1.6), lot.yaw + PI);
        }
        if self.rng.chance(0.3) {
            let cx = -side * 3.0;
            for e in [-1.0f32, 1.0] {
                self.column(lot.p(cx + e * 2.0, 1.0, by), 2.0, 0.035, rgb(0x8a8f94), Pattern::Metal);
            }
            for k in 0..3 {
                self.deco_yaw(Shape::Box, lot.p(cx, 1.9, by - 0.25 + k as f32 * 0.25), Vec3::new(4.0, 0.012, 0.012), lot.yaw, rgb(0xdedad2), Pattern::Plain);
            }
        }
        self.t.spots.push(lot.p(-side * self.rng.range(1.0, 4.0), 0.1, by + 0.5));
    }

    /// A walk-in one-storey house of a real type, centred at `c` and facing local -z. Returns the door's local x.
    fn house(&mut self, c: Vec3, yaw: f32, style: Style, condemned: bool, name: String) -> f32 {
        let p = plan(style);
        let f = Frame::new(c, yaw);
        let (w, d) = (p.w, p.d);
        let (hw, hd) = (w as f32 * 0.5, d as f32 * 0.5);
        let brick = style == Style::Ranch && self.rng.chance(0.4) && !condemned;
        let color = if brick { rgb(*self.rng.pick(&BRICKS)) } else { rgb(*self.rng.pick(&SIDINGS)) };
        let pattern = if brick { Pattern::Brick } else { Pattern::Siding };
        let base = if brick { destruct::BRICK } else { destruct::WOOD };
        let trim = if brick { rgb(0xece8de) } else { rgb(*self.rng.pick(&[0xf2efe6, 0xf2efe6, 0xe9e2cf, 0x3a3a38, 0xf7f4ec])) };
        let shutters = match style {
            Style::Cape => Some(rgb(*self.rng.pick(&SHUTTERS))),
            _ if self.rng.chance(0.25) => Some(rgb(*self.rng.pick(&SHUTTERS))),
            _ => None,
        };
        let dress = Dress { trim, shutters, muntins: style != Style::Ranch, corner: !brick, base: Some((rgb(0x8f8a82), 0.36)), out: -1.0 };
        // the front wall's door and windows, by type
        let flip = self.rng.chance(0.5);
        let mirror = |k: usize| if flip { w - 1 - k } else { k };
        let (door_col, front_glass): (usize, Vec<usize>) = match style {
            Style::Ranch => (mirror(4), vec![mirror(1), mirror(2), mirror(7), mirror(9)]),
            Style::Cape => (4, vec![1, 2, 6, 7]),
            Style::Bungalow => (mirror(1), vec![mirror(4), mirror(5), mirror(6)]),
            Style::GableFront => (mirror(1), vec![mirror(3), mirror(5)]),
        };
        let t = 0.16;
        let front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if cc == door_col && r < 2 {
                None
            } else if r == 1 && front_glass.contains(&cc) {
                Some(destruct::GLASS)
            } else {
                Some(base)
            }
        });
        let back = B::wall(&f, Vec3::new(hw, 0.0, hd), ALONG_NX, w, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && (cc == w / 4 || cc == w - 1 - w / 4) { Some(destruct::GLASS) } else { Some(base) }
        });
        let side_glass = |cc: usize| cc % 3 == 1 && cc + 1 < d;
        let left = B::wall(&f, Vec3::new(-hw, 0.0, hd), ALONG_NZ, d, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && side_glass(cc) { Some(destruct::GLASS) } else { Some(base) }
        });
        let right = B::wall(&f, Vec3::new(hw, 0.0, -hd), ALONG_PZ, d, 3, (1.0, 1.0), t, color, pattern, |cc, r| {
            if r == 1 && side_glass(cc) { Some(destruct::GLASS) } else { Some(base) }
        });
        let mut walls = vec![front, back, left, right];
        for wsp in &mut walls {
            wsp.dress = Some(dress);
        }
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
        // the roof: side gables run along the front, front gables face the street
        let shingles = rgb(*self.rng.pick(&ROOFS));
        let rf = if p.front_gable { Frame::new(c, yaw + FRAC_PI_2) } else { f };
        let (rw, rd) = if p.front_gable { (d as f32 + t, w as f32 + t) } else { (w as f32 + t, d as f32 + t) };
        let gable = Gable {
            base_y: WALL_H,
            w: rw,
            d: rd,
            rise: p.rise,
            eave: if style == Style::Ranch { 0.55 } else { 0.42 },
            rake: 0.3,
            shingles,
            gable: if brick { rgb(*self.rng.pick(&SIDINGS)) } else { color },
            gable_pattern: Pattern::Siding,
            trim,
            gutters: true,
            chimney: self.rng.chance(0.6).then(|| self.rng.range(-1.0, 1.0)),
            dormers: if style == Style::Cape { 2 } else { 0 },
            mass: 900.0,
        };
        let parts = self.gable(&rf, &gable);
        let load = self.place_roof(parts, Some(interior), condemned);
        // the door, and what's in front of it
        let door_x = -hw + door_col as f32 + 0.5;
        let hinge = f.p(-hw + door_col as f32, 0.0, -hd);
        self.t.doors.push(Door {
            hinge,
            yaw: yaw + ALONG_PX,
            width: 1.0,
            height: 2.0,
            swing: -1.0,
            glass: false,
            condemned,
            color: rgb(*self.rng.pick(&DOORS)),
        });
        let door_mid = f.p(door_x, 0.0, -hd);
        self.t.nav_doors.push(NavDoor { mid: door_mid, along: f.rot * Vec3::X, half_w: 0.5 });
        self.porch_light(&f, door_x + 0.75, 1.9, -hd - t * 0.5);
        match style {
            Style::Bungalow | Style::GableFront => {
                self.porch(&f, 0.0, -hd - t * 0.5, w as f32, 2.4, 2.7, shingles, trim, Pattern::Planks, door_x);
            }
            Style::Cape => {
                // a stoop and a little gabled hood on brackets over the door
                self.solid(f.p(door_x, 0.075, -hd - 0.75), Vec3::new(1.8, 0.15, 1.3), yaw, rgb(0xb9b4aa), Pattern::Concrete, false);
                self.t.statics.push(
                    f.item(Shape::Wedge, Vec3::new(door_x, 2.45, -hd - 0.42), Quat::IDENTITY, Vec3::new(1.7, 0.45, 0.75), shingles).pattern(Pattern::Shingles),
                );
                for e in [-1.0f32, 1.0] {
                    self.t.statics.push(
                        f.item(Shape::Box, Vec3::new(door_x + e * 0.7, 2.15, -hd - 0.3), Quat::IDENTITY, Vec3::new(0.08, 0.35, 0.45), trim)
                            .pattern(Pattern::Trim),
                    );
                }
            }
            Style::Ranch => {
                self.solid(f.p(door_x, 0.075, -hd - 0.8), Vec3::new(2.2, 0.15, 1.4), yaw, rgb(0xb9b4aa), Pattern::Concrete, false);
            }
        }
        // furniture, placed from the corners so every size of house gets a living room and a kitchen
        let furniture: [(PropKind, f32, f32, f32); 6] = [
            (PropKind::Couch, -hw + 1.8, hd - 1.1, PI),
            (PropKind::Armchair, -hw + 1.0, hd - 2.9, FRAC_PI_2),
            (PropKind::CoffeeTable, -hw + 2.0, hd - 2.3, 0.0),
            (PropKind::Tv, -hw + 1.9, hd - 3.9, 0.0),
            (PropKind::Table, hw - 2.0, hd - 2.0, 0.0),
            (PropKind::Fridge, hw - 0.7, hd - 0.5, PI),
        ];
        for (k, lx, lz, ly) in furniture {
            if (lx - door_x).abs() < 1.0 && lz < -hd + 1.6 {
                continue;
            }
            self.prop(k, f.p(lx, 0.05, lz), yaw + ly);
        }
        self.prop(PropKind::Chair, f.p(hw - 2.0, 0.05, hd - 2.9), yaw);
        self.t.spots.push(f.p(0.5, 0.1, 1.0));
        self.t.residents.push(f.p(1.0, 0.0, 0.5));
        if condemned {
            self.sign_x(f.p(door_x + 1.6, 0.0, -hd - 1.8), yaw);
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
        }
        door_x
    }

    /// A garage (solid, not walk-in) facing local -z, with a gable roof and a sectional door.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn garage(&mut self, f: &Frame, w: f32, d: f32, h: f32, rise: f32, wall: [f32; 4], roof: [f32; 4], trim: [f32; 4]) {
        self.solid(f.p(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), f.yaw, wall, Pattern::Siding, true);
        let door_w = if w > 5.0 { w - 1.2 } else { w - 0.9 };
        self.garage_door(f, 0.0, -d * 0.5, door_w, 2.15, rgb(0xf2f0ea), trim);
        let base = Some((rgb(0x8f8a82), 0.3));
        let _ = base;
        let g = Gable {
            base_y: h,
            w,
            d,
            rise,
            eave: 0.3,
            rake: 0.2,
            shingles: roof,
            gable: wall,
            gable_pattern: Pattern::Siding,
            trim,
            gutters: false,
            chimney: None,
            dormers: 0,
            mass: 400.0,
        };
        let parts = self.gable(f, &g);
        self.place_roof(parts, None, false);
        for (x, z) in [(-w * 0.5, -d * 0.5), (w * 0.5, -d * 0.5), (-w * 0.5, d * 0.5), (w * 0.5, d * 0.5)] {
            self.t.statics.push(f.item(Shape::Box, Vec3::new(x, h * 0.5, z), Quat::IDENTITY, Vec3::new(0.14, h, 0.14), trim).pattern(Pattern::Trim));
        }
    }

    /// A single-wide trailer, 16 × 4.3 m: metal siding, skirting, a door on the long side.
    pub(super) fn trailer(&mut self, c: Vec3, yaw: f32, condemned: bool, name: String) {
        let f = Frame::new(c, yaw);
        let (w, d) = (16usize, 4.3f32);
        let (hw, hd) = (w as f32 * 0.5, d * 0.5);
        let colors = [0xe9e4d4, 0xd6e0d2, 0xe3d2b4, 0xcfd8dc, 0xd9d2c4, 0xc2cfd6];
        let color = rgb(*self.rng.pick(&colors));
        let pattern = if self.rng.chance(0.5) { Pattern::Corrugated } else { Pattern::Siding };
        let t = 0.1;
        let door_col = 4;
        let front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 2, (1.0, 1.3), t, color, pattern, |cc, r| {
            if cc == door_col && r < 2 {
                None
            } else if r == 1 && [1, 7, 8, 12, 14].contains(&cc) {
                Some(destruct::GLASS)
            } else {
                Some(SHEET)
            }
        });
        let back = B::wall(&f, Vec3::new(hw, 0.0, hd), ALONG_NX, w, 2, (1.0, 1.3), t, color, pattern, |cc, r| {
            if r == 1 && [2, 6, 11].contains(&cc) { Some(destruct::GLASS) } else { Some(SHEET) }
        });
        let left = B::wall(&f, Vec3::new(-hw, 0.0, hd), ALONG_NZ, 3, 2, (d / 3.0, 1.3), t, color, pattern, |cc, r| {
            if r == 1 && cc == 1 { Some(destruct::GLASS) } else { Some(SHEET) }
        });
        let right = B::wall(&f, Vec3::new(hw, 0.0, -hd), ALONG_PZ, 3, 2, (d / 3.0, 1.3), t, color, pattern, |_, _| Some(SHEET));
        let skirt = rgb(*self.rng.pick(&[0x8a8577, 0x6f6a60, 0xb8b0a0]));
        let dress = Dress { trim: rgb(0xd8dadc), shutters: None, muntins: false, corner: true, base: Some((skirt, 0.45)), out: -1.0 };
        let mut walls = vec![front, back, left, right];
        for wsp in &mut walls {
            wsp.dress = Some(dress);
        }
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
        let roof_c = rgb(0xc9cccd);
        let roof = DrawItem::new(Shape::Box, f.p(0.0, 2.68, 0.0), Quat::from_rotation_y(yaw), Vec3::new(w as f32 + 0.25, 0.16, d + 0.25), roof_c)
            .pattern(Pattern::Metal);
        self.t.roofs.push((roof, interior));
        // a slight crown down the middle of the roof, and the drip edge
        self.t.roofs.push((
            f.item(Shape::Box, Vec3::new(0.0, 2.79, 0.0), Quat::IDENTITY, Vec3::new(w as f32, 0.08, d * 0.6), roof_c).pattern(Pattern::Metal),
            interior,
        ));
        let load = Load {
            shape: Shape::Box,
            center: roof.position,
            size: roof.scale,
            rotation: roof.rotation,
            color: roof.color,
            pattern: Pattern::Metal,
            mass: 700.0,
            decor: None,
        };
        let hinge = f.p(-hw + door_col as f32, 0.0, -hd);
        self.t.doors.push(Door { hinge, yaw: yaw + ALONG_PX, width: 1.0, height: 2.1, swing: -1.0, glass: false, condemned, color: rgb(0x8a8f94) });
        let dm = f.p(-hw + door_col as f32 + 0.5, 0.0, -hd);
        self.t.nav_doors.push(NavDoor { mid: dm, along: f.rot * Vec3::X, half_w: 0.5 });
        // a wooden deck and steps at the door, a light, a propane tank at the end
        let dx = -hw + door_col as f32 + 0.5;
        self.solid(f.p(dx, 0.15, -hd - 0.9), Vec3::new(2.4, 0.3, 1.6), yaw, rgb(0x8a6a4a), Pattern::Planks, false);
        for e in [-1.0f32, 1.0] {
            self.column(f.p(dx + e * 1.1, 0.75, -hd - 1.6), 0.9, 0.04, rgb(0x7a5a3a), Pattern::Planks);
        }
        self.deco_yaw(Shape::Box, f.p(dx, 1.2, -hd - 1.6), Vec3::new(2.3, 0.06, 0.07), yaw, rgb(0x7a5a3a), Pattern::Planks);
        self.porch_light(&f, dx + 0.75, 1.9, -hd - t * 0.5);
        for (k, lx, lz, ly) in [
            (PropKind::Couch, hw - 3.5, hd - 0.9, PI),
            (PropKind::Tv, hw - 3.5, -hd + 0.9, 0.0),
            (PropKind::Table, -hw + 3.0, 0.3, 0.0),
            (PropKind::Chair, -hw + 3.0, -0.6, 0.0),
            (PropKind::Fridge, -hw + 0.8, hd - 0.7, PI),
        ] {
            self.prop(k, f.p(lx, 0.05, lz), yaw + ly);
        }
        self.t.spots.push(f.p(0.0, 0.1, 0.3));
        if condemned {
            self.sign_x(f.p(dx + 1.9, 0.0, -hd - 1.6), yaw);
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

    /// A mobile-home park: a private drive in from the street, pads on both sides with a trailer, a carport or a
    /// parked car on each, and a common area with a fire pit at the far end.
    pub(super) fn trailer_park(&mut self, l: [f32; 4], condemned_idx: usize, names: &mut impl Iterator<Item = String>) {
        let cx = (l[0] + l[2]) * 0.5;
        // the drive runs north from the block's south street
        let drive_w = 6.0;
        self.deco(Vec3::new(cx, 0.012, (l[1] + l[3]) * 0.5 + 4.0), Vec3::new(drive_w, 0.02, l[3] - l[1] - 8.0), rgb(0x45464b), Pattern::Asphalt);
        self.deco(Vec3::new(cx, CURB + 0.012, l[3] + 1.5), Vec3::new(drive_w + 1.0, 0.02, 3.1), rgb(0xb8b3a9), Pattern::Concrete);
        self.aprons.push((Vec3::new(cx, 0.0, l[3] + 1.5), drive_w * 0.5 + 0.5));
        let mut k = 0;
        for row in 0..3 {
            for e in [-1.0f32, 1.0] {
                // pads perpendicular to the drive: the trailer's long side faces the next pad's yard
                let z = l[3] - 9.0 - row as f32 * 14.0;
                let x = cx + e * (drive_w * 0.5 + 1.5 + 8.0);
                let yaw = if e < 0.0 { 0.0 } else { PI };
                self.deco(Vec3::new(x, 0.012, z), Vec3::new(17.5, 0.02, 5.5), rgb(0x9a958c), Pattern::Concrete);
                self.trailer(Vec3::new(x, 0.0, z), yaw, k == condemned_idx, names.next().unwrap_or_else(|| "a trailer".into()));
                // a carport or a car on the gravel beside it
                let pz = z - 5.0;
                if self.rng.chance(0.5) {
                    for (dx, dz) in [(-3.0, -1.4), (3.0, -1.4), (-3.0, 1.4), (3.0, 1.4)] {
                        self.column(Vec3::new(x + dx, 1.2, pz + dz), 2.4, 0.05, rgb(0x9aa1a6), Pattern::Metal);
                    }
                    self.solid(Vec3::new(x, 2.45, pz), Vec3::new(6.6, 0.08, 3.4), 0.0, rgb(0xc9cccd), Pattern::Corrugated, false);
                }
                self.deco(Vec3::new(x + e * 3.0, 0.011, pz), Vec3::new(6.0, 0.02, 3.2), rgb(0x8d8478), Pattern::Dirt);
                if self.rng.chance(0.6) {
                    self.prop(PropKind::Car, Vec3::new(x + e * 3.0, 0.0, pz), FRAC_PI_2);
                }
                if self.rng.chance(0.5) {
                    self.prop(PropKind::Propane, Vec3::new(x - e * 8.6, 0.0, z + 1.0), 0.0);
                }
                k += 1;
            }
        }
        // the common area at the far end: a fire pit, chairs, a fence, a scruffy spruce and some bushes
        let fz = l[1] + 4.0;
        let pit = Vec3::new(cx, 0.0, fz + 1.0);
        self.column(pit + Vec3::new(0.0, 0.2, 0.0), 0.4, 0.8, rgb(0x6d6a66), Pattern::Brick);
        for (dx, dz) in [(1.6, 0.6), (-1.6, 0.4)] {
            self.prop(PropKind::Chair, pit + Vec3::new(dx, 0.0, dz), 0.0);
        }
        self.prop(PropKind::Barrel, pit + Vec3::new(3.0, 0.0, -0.5), 0.0);
        self.t.spots.push(pit + Vec3::new(0.0, 0.1, 2.0));
        for seg in 0..3 {
            let start = Vec3::new(l[0] + 1.0 + seg as f32 * 7.5, 0.0, l[1] + 1.0);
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
                dress: None,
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
        self.plant(models::SPRUCE, l[2] - 3.0, fz + 2.0, 0.8);
        self.plant(models::MAPLE, l[0] + 4.0, fz + 3.0, 0.9);
        for (x, z) in [(l[0] + 1.5, fz + 6.0), (l[2] - 1.5, fz + 7.0), (cx + 6.0, fz + 1.5)] {
            let s = self.rng.range(0.9, 1.3);
            self.plant(models::BUSH, x, z, s);
        }
    }
}
