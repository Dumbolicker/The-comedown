//! Downtown: Main Street's commercial blocks, the office tower, the gas station and the motel.
//!
//! Main Street is lined with Longstreth's two-part commercial blocks. Each one is 2–3 storeys, built to the
//! sidewalk, wall to wall with its neighbours. The ground floor is a storefront: a bulkhead, display windows, a
//! transom and a sign band, with piers at each end. Above it is the upper facade, with regular windows, sills and
//! lintels, then a cornice on a parapet. Bays are 25 ft (7.6 m) wide.
//!
//! Each block gets one of four real period styles:
//!
//! - Italianate, with a bracketed metal cornice and hooded windows
//! - Commercial brick, with a corbelled cornice and paired windows
//! - Art Deco, in stucco, with pilasters and a stepped parapet
//! - a 1950s slipcover front, with a big sign
//!
//! A service alley runs behind the buildings, and the municipal lot behind that has 9 × 18 ft stalls on 24 ft aisles.
//!
//! The gas station stands on the corner where Main Street leaves town. Its pumps sit 5 m in from the lot lines,
//! under a canopy with about 4.5 m (15 ft) of clearance. The store is behind, with its own parking. A strip mall
//! shares the block. The motel, on the town's south-east corner, is a single-storey row of rooms behind a parking
//! court, with a walkway canopy, an air-conditioner under every window and a neon pylon on the street.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Facade {
    Italianate,
    Commercial,
    Deco,
    Slipcover,
}

const BRICK_FACES: [u32; 7] = [0x9c5a45, 0x8e4f3d, 0xb07a5a, 0xa45f4a, 0xc9a27a, 0x8a6a55, 0xb98f6a];
const STUCCO: [u32; 5] = [0xe3d7bf, 0xd6c9b0, 0xcfd6d3, 0xe8d9c2, 0xd9c4a8];
const ACCENTS: [u32; 6] = [0x2f4a3c, 0x5a2a2a, 0x1f2a36, 0x3a3a38, 0x6b4f3a, 0x2d3b52];
const SIGNS: [u32; 6] = [0xff5a5f, 0x4ac2e8, 0xffc43d, 0x7bd389, 0xc792ea, 0xff8c42];
const FABRIC: [u32; 6] = [0x2f5e3a, 0x8a2f2a, 0x1f3f66, 0x6b3b5a, 0xc0a040, 0x2f2f2f];
const SHOP_GLASS: [f32; 4] = [0.1, 0.13, 0.16, 1.0];

impl B {
    /// A downtown block: commercial buildings along the Main Street side, the alley behind them, the municipal lot
    /// behind that. `main` is the side Main Street is on: -1 for the block's north edge, +1 for its south edge.
    pub(super) fn down(&mut self, l: [f32; 4], main: f32) {
        let (front_z, yaw) = if main < 0.0 { (l[1], 0.0) } else { (l[3], PI) };
        let cx = (l[0] + l[2]) * 0.5;
        let f = Frame::new(Vec3::new(cx, 0.0, front_z), yaw);
        let span = l[2] - l[0];
        let depth_all = l[3] - l[1];
        let style = *self.rng.pick(&[Facade::Italianate, Facade::Commercial, Facade::Commercial, Facade::Deco]);
        let mut x = -span * 0.5;
        let mut k = 0;
        while x < span * 0.5 - 0.5 {
            let left = span * 0.5 - x;
            let w = if left < 13.0 { left } else { *self.rng.pick(&[7.6, 7.6, 7.6, 11.4, 15.2]) };
            let w = w.min(left);
            let storeys = if k == 0 || left <= w + 0.1 { 3 } else { *self.rng.pick(&[2, 2, 3, 2, 1]) };
            // most of a block shares a period; a few fronts were remodelled in the fifties
            let st = if self.rng.chance(0.18) { Facade::Slipcover } else { style };
            let corner = if k == 0 {
                Some(-1.0)
            } else if left <= w + 0.1 {
                Some(1.0)
            } else {
                None
            };
            self.commercial(&f, x, w, 18.0, storeys, st, corner);
            x += w;
            k += 1;
        }
        // the alley behind, with dumpsters and back doors
        let alley = f.p(0.0, 0.013, 18.0 + 3.0);
        self.deco_yaw(Shape::Box, alley, Vec3::new(span, 0.02, 6.0), yaw, rgb(0x4a4b50), Pattern::Asphalt);
        for k in 0..3 {
            let ax = -span * 0.5 + 6.0 + k as f32 * (span - 12.0) / 2.0;
            let color = rgb(*self.rng.pick(&[0x2f6b45, 0x2f4a6b, 0x6b5a2f]));
            self.solid(f.p(ax, 0.65, 18.9), Vec3::new(2.0, 1.3, 1.2), yaw, color, Pattern::Metal, true);
        }
        self.prop(PropKind::Barrel, f.p(span * 0.5 - 3.0, 0.0, 19.0), 0.0);
        for k in 0..3 {
            self.prop(PropKind::Crate, f.p(-span * 0.5 + 9.0 + k as f32 * 0.9, 0.0, 19.4), yaw + 0.2 * k as f32);
        }
        self.t.spots.push(f.p(-span * 0.5 + 11.0, 0.1, 21.0));
        // the municipal lot behind the alley
        let lot_d = depth_all - 24.0;
        if lot_d > 12.0 {
            self.parking(&f, 0.0, 24.0 + lot_d * 0.5, span - 2.0, lot_d - 1.0);
        }
    }

    /// A two-part commercial block in frame `f`: from local x = `x` for `w` metres, front at z = 0, `d` deep.
    #[allow(clippy::too_many_arguments)]
    fn commercial(&mut self, f: &Frame, x: f32, w: f32, d: f32, storeys: usize, st: Facade, corner: Option<f32>) {
        let ground = 4.6;
        let upper = 3.8;
        let h = ground + (storeys.max(1) - 1) as f32 * upper;
        let xc = x + w * 0.5;
        let (face, pattern) = match st {
            Facade::Deco | Facade::Slipcover => (rgb(*self.rng.pick(&STUCCO)), Pattern::Plaster),
            _ => (rgb(*self.rng.pick(&BRICK_FACES)), Pattern::Brick),
        };
        let trim = match st {
            Facade::Italianate => rgb(*self.rng.pick(&[0xd9cfb8, 0x4a5a48, 0x6b5a46, 0xe8e2d0])),
            Facade::Commercial => rgb(0xd8d0bc),
            Facade::Deco => rgb(0xf0ead8),
            Facade::Slipcover => rgb(0xb8bcc0),
        };
        let accent = rgb(*self.rng.pick(&ACCENTS));
        let stone = rgb(0xcfc6b2);
        self.solid(f.p(xc, h * 0.5, d * 0.5), Vec3::new(w - 0.03, h, d), f.yaw, face, pattern, true);
        let it =
            |b: &mut B, p: Vec3, size: Vec3, color: [f32; 4], pat: Pattern| b.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, color).pattern(pat));
        // the storefront: piers, a bulkhead, display windows round a centre door, a transom, the sign band
        let pier = 0.5;
        it(self, Vec3::new(x + pier * 0.5, ground * 0.5, -0.07), Vec3::new(pier, ground, 0.14), if st == Facade::Commercial { stone } else { face }, pattern);
        it(
            self,
            Vec3::new(x + w - pier * 0.5, ground * 0.5, -0.07),
            Vec3::new(pier, ground, 0.14),
            if st == Facade::Commercial { stone } else { face },
            pattern,
        );
        let (xa, xb) = (x + pier, x + w - pier);
        let sw = xb - xa;
        it(self, Vec3::new(xc, 0.28, -0.05), Vec3::new(sw, 0.56, 0.1), accent, Pattern::Trim);
        let door_w = 1.1;
        let frame_c = if self.rng.chance(0.5) { rgb(0x2b2b2a) } else { accent };
        for (a, b) in [(xa, xc - door_w * 0.5), (xc + door_w * 0.5, xb)] {
            if b - a < 0.3 {
                continue;
            }
            self.t.statics.push(
                f.item(Shape::Box, Vec3::new((a + b) * 0.5, 1.85, -0.03), Quat::IDENTITY, Vec3::new(b - a, 2.6, 0.04), SHOP_GLASS).rough(0.04).metal(0.2),
            );
            for xx in [a + 0.035, b - 0.035] {
                it(self, Vec3::new(xx, 1.85, -0.06), Vec3::new(0.07, 2.6, 0.06), frame_c, Pattern::Metal);
            }
        }
        // the door: glass in a frame, a push bar
        self.t.statics.push(f.item(Shape::Box, Vec3::new(xc, 1.2, 0.05), Quat::IDENTITY, Vec3::new(door_w, 2.4, 0.04), SHOP_GLASS).rough(0.04));
        for (p, size) in [
            (Vec3::new(xc - door_w * 0.5 + 0.04, 1.2, 0.02), Vec3::new(0.08, 2.4, 0.06)),
            (Vec3::new(xc + door_w * 0.5 - 0.04, 1.2, 0.02), Vec3::new(0.08, 2.4, 0.06)),
            (Vec3::new(xc, 2.42, 0.02), Vec3::new(door_w, 0.08, 0.06)),
            (Vec3::new(xc, 0.1, 0.02), Vec3::new(door_w, 0.2, 0.06)),
            (Vec3::new(xc, 1.05, -0.01), Vec3::new(door_w - 0.25, 0.05, 0.04)),
        ] {
            it(self, p, size, frame_c, Pattern::Metal);
        }
        it(self, Vec3::new(xc, 3.15, -0.06), Vec3::new(sw, 0.1, 0.08), frame_c, Pattern::Metal);
        // transom lights (prism glass in a row of small panes)
        self.t.statics.push(f.item(Shape::Box, Vec3::new(xc, 3.55, -0.03), Quat::IDENTITY, Vec3::new(sw, 0.7, 0.04), [0.32, 0.36, 0.38, 1.0]).rough(0.1));
        let panes = (sw / 0.6).floor() as usize;
        for k in 1..panes {
            it(self, Vec3::new(xa + sw * k as f32 / panes as f32, 3.55, -0.055), Vec3::new(0.04, 0.7, 0.04), frame_c, Pattern::Metal);
        }
        it(self, Vec3::new(xc, 4.25, -0.06), Vec3::new(sw, 0.6, 0.1), accent, Pattern::Trim);
        let sign = rgb(*self.rng.pick(&SIGNS));
        self.t.statics.push(f.item(Shape::Box, Vec3::new(xc, 4.25, -0.13), Quat::IDENTITY, Vec3::new(sw * 0.62, 0.42, 0.05), sign).glow(0.45).emit(0.9));
        it(self, Vec3::new(xc, 4.7, -0.14), Vec3::new(w, 0.2, 0.28), trim, Pattern::Trim);
        if self.rng.chance(0.45) {
            // a canvas awning over the windows, with its valance
            let fabric = rgb(*self.rng.pick(&FABRIC));
            let tilt = Quat::from_rotation_x(-(0.55f32 / 1.6).atan());
            self.t
                .statics
                .push(f.item(Shape::Box, Vec3::new(xc, 3.0, -0.82), tilt, Vec3::new(sw - 0.1, 0.04, 1.72), fabric).pattern(Pattern::Fabric).rough(0.9));
            self.t.statics.push(
                f.item(Shape::Box, Vec3::new(xc, 2.62, -1.63), Quat::IDENTITY, Vec3::new(sw - 0.1, 0.26, 0.03), fabric).pattern(Pattern::Fabric).rough(0.9),
            );
        }
        // the upper facade
        if st == Facade::Slipcover {
            // a 1950s metal panel over the old front, with a big sign on it
            if storeys > 1 {
                let panel = rgb(*self.rng.pick(&[0xc9ccce, 0xd8c8a8, 0x9fb4b8]));
                it(self, Vec3::new(xc, (ground + h) * 0.5 + 0.2, -0.08), Vec3::new(w - 0.2, h - ground - 0.2, 0.1), panel, Pattern::Corrugated);
                let big = rgb(*self.rng.pick(&SIGNS));
                self.t.statics.push(
                    f.item(Shape::Box, Vec3::new(xc, (ground + h) * 0.5 + 0.3, -0.18), Quat::IDENTITY, Vec3::new(w * 0.7, 1.1, 0.08), big).glow(0.5).emit(1.0),
                );
            }
        } else {
            for s in 1..storeys {
                let fy = ground + (s - 1) as f32 * upper;
                let pair = st == Facade::Commercial;
                let n = if pair { ((w - 1.0) / 3.6).floor().max(1.0) as usize } else { ((w - 0.8) / 2.1).floor().max(1.0) as usize };
                for k in 0..n {
                    let wx = x + w * (k as f32 + 0.5) / n as f32;
                    let ww = if pair { 2.2 } else { 1.0 };
                    let wh = if st == Facade::Italianate { 2.1 } else { 1.8 };
                    let wy = fy + 0.9 + wh * 0.5;
                    self.t.statics.push(f.item(Shape::Box, Vec3::new(wx, wy, -0.02), Quat::IDENTITY, Vec3::new(ww, wh, 0.04), SHOP_GLASS).rough(0.05));
                    for (p, size) in [
                        (Vec3::new(wx - ww * 0.5 + 0.04, wy, -0.04), Vec3::new(0.08, wh, 0.06)),
                        (Vec3::new(wx + ww * 0.5 - 0.04, wy, -0.04), Vec3::new(0.08, wh, 0.06)),
                        (Vec3::new(wx, wy + wh * 0.5 - 0.04, -0.04), Vec3::new(ww, 0.08, 0.06)),
                        (Vec3::new(wx, wy, -0.045), Vec3::new(ww, 0.06, 0.05)),
                    ] {
                        it(self, p, size, trim, Pattern::Trim);
                    }
                    if pair {
                        it(self, Vec3::new(wx, wy, -0.045), Vec3::new(0.1, wh, 0.06), trim, Pattern::Trim);
                    }
                    it(self, Vec3::new(wx, wy - wh * 0.5 - 0.05, -0.07), Vec3::new(ww + 0.25, 0.1, 0.14), stone, Pattern::Concrete);
                    match st {
                        Facade::Italianate => {
                            // a hood mould: a crown over the window with a keystone
                            it(self, Vec3::new(wx, wy + wh * 0.5 + 0.14, -0.08), Vec3::new(ww + 0.35, 0.18, 0.16), trim, Pattern::Trim);
                            it(self, Vec3::new(wx, wy + wh * 0.5 + 0.28, -0.07), Vec3::new(ww + 0.15, 0.1, 0.12), trim, Pattern::Trim);
                            it(self, Vec3::new(wx, wy + wh * 0.5 + 0.12, -0.11), Vec3::new(0.16, 0.26, 0.06), stone, Pattern::Concrete);
                        }
                        Facade::Commercial => {
                            it(self, Vec3::new(wx, wy + wh * 0.5 + 0.12, -0.05), Vec3::new(ww + 0.3, 0.22, 0.1), stone, Pattern::Concrete);
                        }
                        _ => {}
                    }
                }
                // a belt course between storeys
                if st != Facade::Deco && s + 1 < storeys {
                    it(self, Vec3::new(xc, fy + upper - 0.05, -0.04), Vec3::new(w, 0.14, 0.08), stone, Pattern::Concrete);
                }
            }
            if st == Facade::Deco {
                // fluted pilasters between the windows, up to a stepped parapet
                let n = ((w - 0.8) / 2.1).floor().max(1.0) as usize;
                for k in 0..=n {
                    let px = x + 0.25 + (w - 0.5) * k as f32 / n as f32;
                    it(self, Vec3::new(px, (ground + h + 0.9) * 0.5, -0.08), Vec3::new(0.32, h + 0.9 - ground, 0.16), trim, Pattern::Plaster);
                }
            }
        }
        // the parapet and cornice, the roof and what's on it
        let par = 0.9;
        it(self, Vec3::new(xc, h + par * 0.5, 0.12), Vec3::new(w - 0.03, par, 0.24), face, pattern);
        it(self, Vec3::new(xc, h + 0.3, d - 0.12), Vec3::new(w - 0.03, 0.6, 0.24), face, pattern);
        for e in [x + 0.1, x + w - 0.1] {
            it(self, Vec3::new(e, h + 0.3, d * 0.5), Vec3::new(0.2, 0.6, d), face, pattern);
        }
        match st {
            Facade::Italianate => {
                it(self, Vec3::new(xc, h + par - 0.2, -0.28), Vec3::new(w + 0.1, 0.42, 0.56), trim, Pattern::Trim);
                it(self, Vec3::new(xc, h + par - 0.62, -0.06), Vec3::new(w, 0.45, 0.1), trim, Pattern::Trim);
                let n = (w / 0.95).floor() as usize;
                for k in 0..=n {
                    let bx = x + 0.15 + (w - 0.3) * k as f32 / n.max(1) as f32;
                    it(self, Vec3::new(bx, h + par - 0.6, -0.27), Vec3::new(0.14, 0.36, 0.42), trim, Pattern::Trim);
                }
            }
            Facade::Commercial => {
                // corbelled brick: three courses stepping out, under a stone coping
                for (dy, out) in [(0.15f32, 0.06f32), (0.32, 0.12), (0.49, 0.18)] {
                    it(self, Vec3::new(xc, h + dy, -out * 0.5), Vec3::new(w, 0.17, out), face, pattern);
                }
                it(self, Vec3::new(xc, h + par + 0.05, 0.05), Vec3::new(w + 0.05, 0.1, 0.4), stone, Pattern::Concrete);
            }
            Facade::Deco => {
                it(self, Vec3::new(xc, h + par + 0.4, 0.12), Vec3::new(w * 0.4, 0.8, 0.24), face, pattern);
                it(self, Vec3::new(xc, h + par + 0.05, 0.04), Vec3::new(w, 0.1, 0.32), trim, Pattern::Plaster);
            }
            Facade::Slipcover => {
                it(self, Vec3::new(xc, h + par + 0.04, 0.05), Vec3::new(w, 0.08, 0.34), rgb(0x9a9fa4), Pattern::Metal);
            }
        }
        it(self, Vec3::new(xc, h + 0.025, d * 0.5), Vec3::new(w - 0.4, 0.05, d - 0.4), rgb(0x3a3b3d), Pattern::Asphalt);
        if self.rng.chance(0.7) {
            let ax = xc + self.rng.range(-w * 0.25, w * 0.25);
            it(self, Vec3::new(ax, h + 0.55, d * 0.6), Vec3::new(1.6, 1.0, 1.2), rgb(0xb8bcbf), Pattern::Metal);
            self.t.statics.push(
                f.item(Shape::Cylinder, Vec3::new(ax + 1.2, h + 0.45, d * 0.6 + 1.0), Quat::IDENTITY, Vec3::new(0.5, 0.8, 0.5), rgb(0x9a9fa4))
                    .pattern(Pattern::Metal),
            );
        }
        // an exposed side wall: windows above, and sometimes a faded painted sign
        if let Some(side) = corner {
            let sx = if side < 0.0 { x - 0.02 } else { x + w + 0.02 };
            let out = side;
            for s in 1..storeys {
                let fy = ground + (s - 1) as f32 * upper;
                for k in 0..3 {
                    let z = 3.0 + k as f32 * 5.5;
                    let p = Vec3::new(sx + out * 0.01, fy + 1.8, z);
                    self.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, Vec3::new(0.04, 1.8, 1.0), SHOP_GLASS).rough(0.05));
                    it(self, p + Vec3::new(out * 0.02, -0.98, 0.0), Vec3::new(0.12, 0.1, 1.25), stone, Pattern::Concrete);
                    it(self, p + Vec3::new(out * 0.02, 1.0, 0.0), Vec3::new(0.1, 0.2, 1.3), stone, Pattern::Concrete);
                }
            }
            if storeys > 1 && self.rng.chance(0.6) {
                let ghost = rgb(*self.rng.pick(&[0xd8d0b0, 0xc9b9a0, 0xb8c0b0]));
                it(
                    self,
                    Vec3::new(sx + out * 0.012, h - 1.6, d - 4.5),
                    Vec3::new(0.02, 2.2, 6.5),
                    [ghost[0] * 0.9, ghost[1] * 0.9, ghost[2] * 0.85, 1.0],
                    Pattern::Plaster,
                );
            }
        }
        // the back: a steel door with a light, and a fire escape on the tall ones
        it(self, Vec3::new(xc + w * 0.2, 1.05, d + 0.03), Vec3::new(1.0, 2.1, 0.06), rgb(0x5a5f63), Pattern::Metal);
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(xc + w * 0.2, 2.45, d + 0.08), Quat::IDENTITY, Vec3::new(0.25, 0.18, 0.12), rgb(0xfff0c8)).glow(0.5).emit(1.2));
        if storeys >= 3 {
            let iron = rgb(0x2a2c2e);
            for s in 1..storeys {
                let fy = ground + (s - 1) as f32 * upper;
                it(self, Vec3::new(xc - w * 0.15, fy, d + 0.6), Vec3::new(2.6, 0.07, 1.1), iron, Pattern::Metal);
                it(self, Vec3::new(xc - w * 0.15, fy + 0.5, d + 1.13), Vec3::new(2.6, 0.04, 0.04), iron, Pattern::Metal);
                it(self, Vec3::new(xc - w * 0.15, fy + 0.95, d + 1.13), Vec3::new(2.6, 0.04, 0.04), iron, Pattern::Metal);
                let tilt = Quat::from_rotation_z(((upper - 0.2) / 2.2f32).atan());
                self.t.statics.push(
                    f.item(Shape::Box, Vec3::new(xc - w * 0.15, fy - upper * 0.5, d + 0.85), tilt, Vec3::new(3.0, 0.06, 0.6), iron).pattern(Pattern::Metal),
                );
            }
        }
    }

    /// A surface parking lot in frame `f`, centred at local (x, z): double-loaded rows of 9 × 18 ft stalls on 24 ft
    /// aisles, light poles, some parked cars.
    pub(super) fn parking(&mut self, f: &Frame, x: f32, z: f32, w: f32, d: f32) {
        self.deco_yaw(Shape::Box, f.p(x, 0.012, z), Vec3::new(w, 0.02, d), f.yaw, rgb(0x404146), Pattern::Asphalt);
        let white = rgb(0xe9e9e4);
        let stall_w = 2.75;
        let stall_d = 5.5;
        let bay = stall_d * 2.0 + 7.3;
        let bays = ((d - 2.0) / bay).floor().max(1.0) as usize;
        let z0 = z - d * 0.5 + 1.0;
        for b in 0..bays {
            let bz = z0 + b as f32 * bay;
            for (row_z, facing) in [(bz + stall_d * 0.5, 0.0f32), (bz + stall_d * 1.5 + 7.3, PI)] {
                let n = ((w - 2.0) / stall_w).floor() as usize;
                for k in 0..=n {
                    let sx = x - w * 0.5 + 1.0 + k as f32 * stall_w;
                    self.t.statics.push(f.item(Shape::Box, Vec3::new(sx, 0.025, row_z), Quat::IDENTITY, Vec3::new(0.1, 0.02, stall_d), white));
                    if k < n && self.rng.chance(0.3) {
                        let car = f.p(sx + stall_w * 0.5, 0.0, row_z);
                        self.prop(PropKind::Car, car, f.yaw + facing);
                    }
                }
            }
        }
        // light poles down the middle
        let n = ((w / 18.0).floor() as usize).max(1);
        for k in 0..n {
            let lx = x - w * 0.5 + w * (k as f32 + 0.5) / n as f32;
            let p = f.p(lx, 0.0, z0 + stall_d + 3.65);
            self.lamp(p.x, p.z, 0.0, 0.0, 0.0);
        }
        self.t.spots.push(f.p(x + w * 0.3, 0.1, z));
    }

    /// The office tower on its block: on the Main Street side, with a forecourt, and parking behind.
    pub(super) fn tower_block(&mut self, l: [f32; 4]) {
        let cx = l[0] + 11.5;
        let cz = l[1] + 3.5 + 6.5;
        self.tower(cx, cz);
        // the forecourt: pavers, planters, a flagpole
        self.deco(Vec3::new(cx, 0.02, l[1] + 1.75), Vec3::new(14.0, 0.03, 3.5), rgb(0xc9c0b0), Pattern::Pavers);
        for dx in [-5.0f32, 5.0] {
            self.solid(Vec3::new(cx + dx, 0.35, l[1] + 1.6), Vec3::new(2.4, 0.7, 1.2), 0.0, rgb(0xb8b0a0), Pattern::Concrete, true);
            for k in 0..3 {
                let s = self.rng.range(0.55, 0.75);
                self.plant(models::BUSH, cx + dx - 0.8 + k as f32 * 0.8, l[1] + 1.6, s);
            }
        }
        self.column(Vec3::new(cx + 8.5, 5.0, l[1] + 1.5), 10.0, 0.06, rgb(0xd8d8d4), Pattern::Metal);
        // parking on the east half, an office lawn with trees and benches behind the tower
        let f = Frame::new(Vec3::new((l[0] + l[2]) * 0.5, 0.0, l[1]), 0.0);
        let px = ((l[0] + 24.0) + l[2]) * 0.5 - (l[0] + l[2]) * 0.5;
        self.parking(&f, px, (l[3] - l[1]) * 0.5, l[2] - l[0] - 25.0, l[3] - l[1] - 2.0);
        for (x, z, s) in [(l[0] + 4.0, l[3] - 4.0, 1.1f32), (l[0] + 13.0, l[3] - 6.0, 1.2), (l[0] + 20.0, l[3] - 3.5, 0.95), (l[0] + 6.0, cz + 14.0, 1.0)] {
            self.tree(x, z, s);
        }
        self.bench(Vec3::new(l[0] + 9.0, 0.0, cz + 15.5), PI);
        self.bench(Vec3::new(l[0] + 16.0, 0.0, cz + 15.5), PI);
    }

    /// The gas station on the corner where Main Street leaves town, the store behind it, and a strip mall.
    /// `l` is the block's lot rectangle; Main Street is on its south side, the highway on its east.
    pub(super) fn gas(&mut self, l: [f32; 4]) {
        let (px, pz) = (l[2] - 13.0, l[3] - 9.5);
        // the forecourt: concrete under the canopy and round the pumps
        self.deco(Vec3::new(px, 0.012, pz - 3.0), Vec3::new(24.0, 0.02, 19.0), rgb(0xb3aea5), Pattern::Concrete);
        let mut walls = Vec::new();
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let start = Vec3::new(px + sx * 5.0 - 0.25, 0.0, pz + sz * 3.0);
            let mats = vec![Some(destruct::CONCRETE); 3];
            walls.push(WallSpec {
                start,
                yaw: 0.0,
                cols: 1,
                rows: 3,
                panel: (0.5, 1.5),
                thickness: 0.5,
                mats,
                color: rgb(0xd9d6cf),
                pattern: Pattern::Plain,
                dress: None,
            });
        }
        let load = Load {
            shape: Shape::Box,
            center: Vec3::new(px, 4.8, pz),
            size: Vec3::new(12.0, 0.6, 8.0),
            rotation: Quat::IDENTITY,
            color: rgb(0xe8e6e1),
            pattern: Pattern::Metal,
            mass: 5000.0,
            decor: None,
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
            self.t.statics.push(DrawItem::cuboid(p + Vec3::new(0.0, 1.35, 0.26), Vec3::new(0.45, 0.3, 0.02), rgb(0x9fe0ff)).glow(0.5).emit(1.1).rough(0.08));
            for e in [-1.0f32, 1.0] {
                self.column(p + Vec3::new(0.0, 0.5, e * 1.25), 0.8, 0.07, rgb(0xf0c020), Pattern::Metal);
            }
        }
        // the price sign on a pylon at the corner
        let pylon = Vec3::new(l[2] - 2.0, 0.0, l[3] - 2.0);
        self.column(pylon + Vec3::Y * 3.0, 6.0, 0.18, rgb(0x8a8f94), Pattern::Metal);
        self.t.statics.push(DrawItem::cuboid(pylon + Vec3::Y * 6.6, Vec3::new(2.6, 1.6, 0.35), rgb(0xc8312b)).glow(0.3).emit(0.6));
        for k in 0..3 {
            self.t.statics.push(DrawItem::cuboid(pylon + Vec3::new(0.0, 4.4 + k as f32 * 0.5, 0.0), Vec3::new(2.2, 0.38, 0.4), rgb(0x111214)));
            self.t
                .statics
                .push(DrawItem::cuboid(pylon + Vec3::new(0.3, 4.4 + k as f32 * 0.5, 0.0), Vec3::new(1.2, 0.26, 0.42), rgb(0xff6a3d)).glow(0.6).emit(1.8));
        }
        // the store: walk in, buy time at the counter
        let sc = Vec3::new(px, 0.0, l[3] - 25.0);
        let f = Frame::new(sc, PI);
        let (w, d) = (9usize, 6usize);
        let (hw, hd) = (w as f32 * 0.5, d as f32 * 0.5);
        let col = rgb(0xece7dc);
        let dress = Dress { trim: rgb(0x3a3d42), shutters: None, muntins: false, corner: false, base: Some((rgb(0x8a6a55), 0.5)), out: -1.0 };
        let mut front = B::wall(&f, Vec3::new(-hw, 0.0, -hd), ALONG_PX, w, 3, (1.0, 1.0), 0.18, col, Pattern::Plaster, |c, r| {
            if (c == 4) && r < 2 {
                None
            } else if r < 2 && c != 0 && c != w - 1 {
                Some(destruct::GLASS)
            } else {
                Some(destruct::BRICK)
            }
        });
        front.dress = Some(dress);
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
        // a parapet band all round with the store's colours, and a little canopy over the door
        for (p, size) in [
            (Vec3::new(0.0, 3.45, -hd - 0.05), Vec3::new(w as f32 + 0.5, 0.7, 0.2)),
            (Vec3::new(0.0, 3.45, hd + 0.05), Vec3::new(w as f32 + 0.5, 0.7, 0.2)),
            (Vec3::new(-hw - 0.05, 3.45, 0.0), Vec3::new(0.2, 0.7, d as f32 + 0.5)),
            (Vec3::new(hw + 0.05, 3.45, 0.0), Vec3::new(0.2, 0.7, d as f32 + 0.5)),
        ] {
            self.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, rgb(0xc8312b)).pattern(Pattern::Metal));
        }
        self.t.statics.push(f.item(Shape::Box, Vec3::new(0.0, 3.45, -hd - 0.17), Quat::IDENTITY, Vec3::new(5.5, 0.5, 0.06), rgb(0xffc43d)).glow(0.5).emit(1.2));
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(-hw + 4.5, 2.55, -hd - 0.7), Quat::IDENTITY, Vec3::new(2.6, 0.12, 1.3), rgb(0xd8d8d4)).pattern(Pattern::Metal));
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
        // stalls along the store front, an ice chest, an air pump, the propane cage
        for k in 0..4 {
            let sx = px - 5.5 + k as f32 * 2.75;
            self.deco(Vec3::new(sx, 0.025, sc.z + hd + 3.0), Vec3::new(0.1, 0.02, 5.5), rgb(0xe9e9e4), Pattern::Plain);
        }
        self.solid(f.p(hw - 1.0, 0.5, -hd - 0.5), Vec3::new(1.6, 1.0, 0.7), PI, rgb(0xe8eef2), Pattern::Metal, true);
        self.solid(Vec3::new(px + 8.0, 0.7, pz - 6.0), Vec3::new(0.6, 1.4, 0.5), 0.0, rgb(0x2f6aa8), Pattern::Metal, true);
        for k in 0..4 {
            self.prop(PropKind::Propane, Vec3::new(px - 9.0 + k as f32 * 0.7, 0.0, sc.z - 1.0), 0.0);
        }
        self.prop(PropKind::Tire, Vec3::new(px + 9.5, 0.0, sc.z), 0.0);
        self.prop(PropKind::Tire, Vec3::new(px + 9.1, 0.0, sc.z + 0.9), 0.6);
        self.prop(PropKind::TrashCan, Vec3::new(px - 3.6, 0.0, pz + 1.0), 0.0);
        self.t.spots.push(Vec3::new(px, 0.1, pz + 2.0));
        // the strip mall on the west half: one storey, four shops behind a parking lot facing Main Street
        let mall = Frame::new(Vec3::new((l[0] + px - 12.0) * 0.5, 0.0, l[3] - 22.0), PI);
        let mw = (px - 12.0 - l[0]) - 2.0;
        self.strip_mall(&mall, mw.max(12.0));
        let lot = Frame::new(Vec3::new((l[0] + px - 12.0) * 0.5, 0.0, l[3]), PI);
        self.parking(&lot, 0.0, 10.5, mw.max(12.0), 19.0);
    }

    /// A one-part commercial strip: a row of shopfronts under one flat roof, a canopy along the front.
    fn strip_mall(&mut self, f: &Frame, w: f32) {
        let d = 12.0;
        let h = 4.4;
        let wall = rgb(*self.rng.pick(&[0xd9cdb5, 0xc9c0b0, 0xe0d8c8]));
        self.solid(f.p(0.0, h * 0.5, -d * 0.5), Vec3::new(w, h, d), f.yaw, wall, Pattern::Plaster, true);
        let shops = ((w / 7.0).floor() as usize).max(2);
        for k in 0..shops {
            let sx = -w * 0.5 + w * (k as f32 + 0.5) / shops as f32;
            let sw = w / shops as f32 - 0.6;
            self.t.statics.push(f.item(Shape::Box, Vec3::new(sx, 1.6, 0.03), Quat::IDENTITY, Vec3::new(sw, 2.8, 0.05), SHOP_GLASS).rough(0.04));
            self.t.statics.push(
                f.item(Shape::Box, Vec3::new(sx, 3.6, 0.1), Quat::IDENTITY, Vec3::new(sw * 0.7, 0.55, 0.08), rgb(*self.rng.pick(&SIGNS))).glow(0.45).emit(1.0),
            );
            self.t
                .statics
                .push(f.item(Shape::Box, Vec3::new(sx - sw * 0.5 - 0.3, 1.6, 0.06), Quat::IDENTITY, Vec3::new(0.6, 3.2, 0.1), wall).pattern(Pattern::Plaster));
        }
        // the canopy on posts along the walk
        self.t.statics.push(f.item(Shape::Box, Vec3::new(0.0, 3.2, 1.3), Quat::IDENTITY, Vec3::new(w, 0.18, 2.6), rgb(0x8a6a4a)).pattern(Pattern::Planks));
        self.deco_yaw(Shape::Box, f.p(0.0, 0.07, 1.3), Vec3::new(w, 0.14, 2.6), f.yaw, rgb(0xb9b4aa), Pattern::Concrete);
        let posts = (w / 4.0).floor() as usize;
        for k in 0..=posts {
            let px = -w * 0.5 + 0.2 + (w - 0.4) * k as f32 / posts as f32;
            let p = f.p(px, 1.6, 2.45);
            self.t.statics.push(DrawItem::new(Shape::Box, p, f.rot, Vec3::new(0.16, 3.2, 0.16), rgb(0x6b4f3a)).pattern(Pattern::Planks));
            self.t.columns.push(Column { center: p, half_h: 1.6, r: 0.09 });
        }
        self.deco_yaw(Shape::Box, f.p(0.0, h + 0.3, 0.1), Vec3::new(w + 0.1, 0.6, 0.2), f.yaw, wall, Pattern::Plaster);
    }

    /// A highway motel: a single-storey row of rooms facing a parking court and the road, a walkway canopy, an AC
    /// unit under each window, an office at the road end and a neon pylon. `l` is the block's lot rectangle; the
    /// highway is on its east side.
    pub(super) fn motel(&mut self, l: [f32; 4]) {
        let rooms = 9;
        let bay = 4.0;
        let w = rooms as f32 * bay;
        let d = 9.0;
        let h = 3.2;
        let wing = Frame::new(Vec3::new(l[0] + 1.0 + w * 0.5, 0.0, l[1] + 2.0 + d * 0.5), 0.0);
        let wall = rgb(*self.rng.pick(&[0xe8d9b5, 0xd8e0d0, 0xe0c8b0]));
        let trim = rgb(0x2f5e5a);
        // the wing faces south (local +z here is the court side, so the front is at +d/2)
        self.solid(wing.p(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), 0.0, wall, Pattern::Plaster, true);
        let f = Frame::new(wing.p(0.0, 0.0, d * 0.5), PI);
        for k in 0..rooms {
            let rx = -w * 0.5 + bay * (k as f32 + 0.5);
            let door = rgb(*self.rng.pick(&[0x2f5e5a, 0xc8a040, 0x8a2f2a]));
            self.t.statics.push(f.item(Shape::Box, Vec3::new(rx - 1.0, 1.05, -0.03), Quat::IDENTITY, Vec3::new(0.95, 2.1, 0.06), door).pattern(Pattern::Trim));
            self.t.statics.push(f.item(Shape::Box, Vec3::new(rx + 0.8, 1.55, -0.02), Quat::IDENTITY, Vec3::new(1.5, 1.0, 0.04), SHOP_GLASS).rough(0.05));
            for (p, size) in [(Vec3::new(rx + 0.8, 2.1, -0.04), Vec3::new(1.62, 0.08, 0.06)), (Vec3::new(rx + 0.8, 1.0, -0.06), Vec3::new(1.7, 0.08, 0.12))] {
                self.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, trim).pattern(Pattern::Trim));
            }
            // the through-wall air conditioner and the room number light
            self.t
                .statics
                .push(f.item(Shape::Box, Vec3::new(rx + 0.8, 0.65, -0.25), Quat::IDENTITY, Vec3::new(0.75, 0.45, 0.5), rgb(0xd8dadc)).pattern(Pattern::Metal));
            self.t
                .statics
                .push(f.item(Shape::Box, Vec3::new(rx - 0.25, 2.25, -0.05), Quat::IDENTITY, Vec3::new(0.14, 0.2, 0.08), rgb(0xfff0c8)).glow(0.5).emit(1.2));
            if k % 3 == 1 {
                self.t.spots.push(f.p(rx, 0.1, -1.0));
            }
        }
        // the walkway: a slab, posts and a flat canopy with a fascia
        self.deco_yaw(Shape::Box, f.p(0.0, 0.07, -1.1), Vec3::new(w, 0.14, 2.2), PI, rgb(0xb9b4aa), Pattern::Concrete);
        self.t.statics.push(f.item(Shape::Box, Vec3::new(0.0, h - 0.1, -1.2), Quat::IDENTITY, Vec3::new(w, 0.16, 2.4), wall).pattern(Pattern::Plaster));
        self.t.statics.push(f.item(Shape::Box, Vec3::new(0.0, h - 0.2, -2.4), Quat::IDENTITY, Vec3::new(w, 0.34, 0.06), trim).pattern(Pattern::Trim));
        for k in 0..=rooms {
            let p = f.p(-w * 0.5 + bay * k as f32, (h - 0.2) * 0.5, -2.2);
            self.t.statics.push(DrawItem::new(Shape::Box, p, f.rot, Vec3::new(0.12, h - 0.2, 0.12), trim).pattern(Pattern::Metal));
            self.t.columns.push(Column { center: p, half_h: (h - 0.2) * 0.5, r: 0.07 });
        }
        self.t.statics.push(
            wing.item(Shape::Box, Vec3::new(0.0, h + 0.05, 0.0), Quat::IDENTITY, Vec3::new(w + 0.3, 0.1, d + 0.3), rgb(0x55524c)).pattern(Pattern::Asphalt),
        );
        // the office at the highway end, with its neon pylon at the road
        let oc = Vec3::new(l[2] - 6.5, 0.0, l[1] + 6.0);
        self.solid(oc + Vec3::Y * 1.8, Vec3::new(7.0, 3.6, 8.0), 0.0, wall, Pattern::Plaster, true);
        self.t.statics.push(DrawItem::cuboid(oc + Vec3::new(3.52, 1.5, 0.0), Vec3::new(0.05, 2.0, 4.0), SHOP_GLASS).rough(0.04));
        self.t.statics.push(DrawItem::cuboid(oc + Vec3::new(3.6, 2.9, 0.0), Vec3::new(0.08, 0.4, 3.0), rgb(0xff5a8a)).glow(0.7).emit(2.2));
        let pylon = Vec3::new(l[2] - 1.0, 0.0, l[1] + 12.5);
        self.column(pylon + Vec3::Y * 4.0, 8.0, 0.16, rgb(0x8a8f94), Pattern::Metal);
        self.t.statics.push(DrawItem::cuboid(pylon + Vec3::Y * 8.6, Vec3::new(0.5, 2.0, 4.4), rgb(0x2f5e5a)).glow(0.2).emit(0.3));
        self.t.statics.push(DrawItem::cuboid(pylon + Vec3::new(0.0, 8.6, 0.0), Vec3::new(0.56, 1.2, 3.6), rgb(0xff5a8a)).glow(0.8).emit(2.6));
        self.t.statics.push(DrawItem::cuboid(pylon + Vec3::new(0.0, 7.2, 0.0), Vec3::new(0.4, 0.6, 2.6), rgb(0x7bd3ff)).glow(0.8).emit(2.4));
        // the parking court and a fenced pool
        let court = Frame::new(Vec3::ZERO, 0.0);
        self.parking(&court, l[0] + 31.5, l[1] + 25.0, 35.0, 20.0);
        let pool = Vec3::new(l[0] + 7.0, 0.0, l[1] + 20.5);
        self.deco(pool + Vec3::Y * 0.012, Vec3::new(11.0, 0.02, 8.0), rgb(0xd8d4cc), Pattern::Tile);
        self.t.statics.push(DrawItem::new(Shape::Box, pool + Vec3::Y * 0.03, Quat::IDENTITY, Vec3::new(8.0, 0.03, 5.0), [0.18, 0.55, 0.7, 0.8]).rough(0.05));
        for (p, size) in [
            (pool + Vec3::new(0.0, 0.6, -4.0), Vec3::new(11.0, 1.2, 0.04)),
            (pool + Vec3::new(0.0, 0.6, 4.0), Vec3::new(11.0, 1.2, 0.04)),
            (pool + Vec3::new(-5.5, 0.6, 0.0), Vec3::new(0.04, 1.2, 8.0)),
            (pool + Vec3::new(5.5, 0.6, 0.0), Vec3::new(0.04, 1.2, 8.0)),
        ] {
            self.solid(p, size, 0.0, [0.55, 0.58, 0.6, 0.35], Pattern::Metal, true);
        }
        for (x, z, s) in [(l[0] + 3.0, l[3] - 4.0, 0.95f32), (l[0] + 14.0, l[3] - 5.0, 1.1), (l[0] + 27.0, l[3] - 4.0, 1.0), (l[0] + 40.0, l[3] - 5.5, 0.9)] {
            self.tree(x, z, s);
        }
        self.plant(models::SPRUCE, l[0] + 3.0, l[1] + 26.0, 0.8);
        self.solid(Vec3::new(l[2] - 4.0, 0.65, l[3] - 9.0), Vec3::new(2.0, 1.3, 1.2), 0.0, rgb(0x2f6b45), Pattern::Metal, true);
    }
}
