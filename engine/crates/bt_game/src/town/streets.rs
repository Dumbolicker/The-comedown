//! Streets: sidewalks, tree lawns, street trees and lights, crosswalks, stop signs, a traffic signal and parking.
//!
//! The dimensions are real ones:
//!
//! - **Local streets:** 10 m curb to curb. That is two 10 ft (3 m) travel lanes, which NACTO recommends for urban
//!   streets, plus a 7–9 ft (2.2 m) parking lane on each side.
//! - **Main Street:** 18 m wide, with 45° angle parking on both sides. Stalls are 9 × 18 ft (2.75 × 5.5 m), the
//!   common code minimum.
//! - **Residential sidewalks:** a 1.3 m tree lawn at the curb, then a 1.7 m walk (the 5 ft minimum plus a little).
//!   Street trees stand about every 30 ft (9 m), the spacing guides give for medium trees.
//! - **Downtown sidewalks:** 4–4.5 m of paving, with trees in grates and post-top lanterns.
//! - **Signs:** 30 in (0.76 m) stop signs, 7 ft (2.1 m) to the bottom, the MUTCD sizes for a single-lane approach.
//! - **Crosswalks:** continental (ladder) crosswalks, with a stop line ahead of each.

use super::*;

/// A stretch of tree lawn waiting for its trees: centre line from `a` to `b`, and which way the street is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Strip {
    pub a: Vec3,
    pub b: Vec3,
    pub to_street: Vec3,
}

pub const LAWN: f32 = 1.3;
const LAWN_GREEN: u32 = 0x5f8a3e;

impl B {
    /// The raised sidewalk zone round a block: `w` is its width on the west, north, east and south sides. With
    /// `lawn`, the first 1.3 m from the curb is a grass tree lawn (filled in by `finish_lawns` once the lots have cut
    /// their driveway aprons); otherwise the whole zone is paved, with street trees in grates.
    pub(super) fn sidewalks(&mut self, r: [f32; 4], w: [f32; 4], lawn: bool) {
        let c = rgb(0xb5b0a6);
        let y = CURB * 0.5;
        let [x0, z0, x1, z1] = r;
        let [ww, wn, we, ws] = w;
        self.solid(Vec3::new((x0 + x1) * 0.5, y, z0 + wn * 0.5), Vec3::new(x1 - x0, CURB, wn), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new((x0 + x1) * 0.5, y, z1 - ws * 0.5), Vec3::new(x1 - x0, CURB, ws), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new(x0 + ww * 0.5, y, (z0 + wn + z1 - ws) * 0.5), Vec3::new(ww, CURB, z1 - ws - z0 - wn), 0.0, c, Pattern::Concrete, false);
        self.solid(Vec3::new(x1 - we * 0.5, y, (z0 + wn + z1 - ws) * 0.5), Vec3::new(we, CURB, z1 - ws - z0 - wn), 0.0, c, Pattern::Concrete, false);
        // granite-grey curb faces along the street edge
        let curb = rgb(0x9d9a94);
        for (p, size) in [
            (Vec3::new((x0 + x1) * 0.5, y, z0 + 0.09), Vec3::new(x1 - x0, CURB + 0.002, 0.18)),
            (Vec3::new((x0 + x1) * 0.5, y, z1 - 0.09), Vec3::new(x1 - x0, CURB + 0.002, 0.18)),
            (Vec3::new(x0 + 0.09, y, (z0 + z1) * 0.5), Vec3::new(0.18, CURB + 0.002, z1 - z0)),
            (Vec3::new(x1 - 0.09, y, (z0 + z1) * 0.5), Vec3::new(0.18, CURB + 0.002, z1 - z0)),
        ] {
            self.deco(p, size, curb, Pattern::Concrete);
        }
        // the walking loop along the middle of the walk
        let mid = |wd: f32| if lawn { LAWN + (wd - LAWN) * 0.5 } else { wd * 0.5 + 0.4 };
        let corners = [
            Vec3::new(x0 + mid(ww), CURB, z0 + mid(wn)),
            Vec3::new(x1 - mid(we), CURB, z0 + mid(wn)),
            Vec3::new(x1 - mid(we), CURB, z1 - mid(ws)),
            Vec3::new(x0 + mid(ww), CURB, z1 - mid(ws)),
        ];
        let mut ring = Vec::new();
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let n = ((a.distance(b) / 7.0).ceil() as usize).max(2);
            for s in 0..n {
                ring.push(a.lerp(b, s as f32 / n as f32));
            }
        }
        self.t.rings.push(ring);
        // lawn strips (or tree grates) along each side, stopping short of the corners
        let inset = 3.0;
        let sides = [
            (Vec3::new(x0 + inset, CURB, z0), Vec3::new(x1 - inset, CURB, z0), Vec3::new(0.0, 0.0, -1.0)),
            (Vec3::new(x0 + inset, CURB, z1), Vec3::new(x1 - inset, CURB, z1), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(x0, CURB, z0 + inset), Vec3::new(x0, CURB, z1 - inset), Vec3::new(-1.0, 0.0, 0.0)),
            (Vec3::new(x1, CURB, z0 + inset), Vec3::new(x1, CURB, z1 - inset), Vec3::new(1.0, 0.0, 0.0)),
        ];
        for (a, b, out) in sides {
            if lawn {
                let half = LAWN * 0.5;
                self.lawns.push(Strip { a: a - out * half, b: b - out * half, to_street: out });
            } else {
                self.grates(a - out * 1.0, b - out * 1.0, out);
            }
        }
        // a hydrant at one corner
        let hyd = Vec3::new(x1 - 0.7, CURB, z0 + 0.7);
        self.hydrant(hyd);
    }

    fn hydrant(&mut self, at: Vec3) {
        let red = rgb(0xc8312b);
        self.column(at + Vec3::new(0.0, 0.3, 0.0), 0.6, 0.12, red, Pattern::Metal);
        self.t
            .statics
            .push(DrawItem::new(Shape::Cylinder, at + Vec3::new(0.0, 0.62, 0.0), Quat::IDENTITY, Vec3::new(0.3, 0.06, 0.3), red).pattern(Pattern::Metal));
        self.t.statics.push(DrawItem::new(Shape::Ball, at + Vec3::new(0.0, 0.66, 0.0), Quat::IDENTITY, Vec3::new(0.2, 0.14, 0.2), red).pattern(Pattern::Metal));
        for (dx, dz) in [(0.15, 0.0), (-0.15, 0.0), (0.0, 0.16)] {
            self.t.statics.push(
                DrawItem::new(
                    Shape::Cylinder,
                    at + Vec3::new(dx, 0.42, dz),
                    Quat::from_rotation_arc(Vec3::Y, Vec3::new(dx, 0.0, dz).normalize()),
                    Vec3::new(0.1, 0.1, 0.1),
                    red,
                )
                .pattern(Pattern::Metal),
            );
        }
    }

    /// Downtown: trees in iron grates and post-top lanterns, alternating along the curb.
    fn grates(&mut self, a: Vec3, b: Vec3, out: Vec3) {
        let len = a.distance(b);
        let n = (len / 7.5).floor() as usize;
        for k in 0..=n {
            let p = a.lerp(b, k as f32 / n.max(1) as f32);
            if k % 2 == 0 {
                self.deco(p + Vec3::Y * 0.005, Vec3::new(1.2, 0.012, 1.2), rgb(0x2b2b2d), Pattern::Metal);
                let sc = self.rng.range(0.85, 1.05);
                self.plant(models::STREET_TREE, p.x, p.z, sc);
            } else {
                self.lantern(p + out * 0.3);
            }
        }
    }

    /// A cast-iron post-top lantern: 4 m, a fluted post on a base, a glass lantern with a cap.
    pub(super) fn lantern(&mut self, at: Vec3) {
        let iron = rgb(0x1f2326);
        self.column(at + Vec3::Y * 1.9, 3.8, 0.06, iron, Pattern::Metal);
        self.t.statics.push(DrawItem::new(Shape::Cylinder, at + Vec3::Y * 0.35, Quat::IDENTITY, Vec3::new(0.3, 0.7, 0.3), iron).pattern(Pattern::Metal));
        self.t.statics.push(
            DrawItem::new(Shape::Cylinder, at + Vec3::Y * 4.05, Quat::IDENTITY, Vec3::new(0.34, 0.5, 0.34), rgb(0xfff1c8)).glow(0.6).emit(1.6).rough(0.15),
        );
        self.t.statics.push(DrawItem::new(Shape::Cone, at + Vec3::Y * 4.45, Quat::IDENTITY, Vec3::new(0.46, 0.3, 0.46), iron).pattern(Pattern::Metal));
    }

    /// Fills the tree lawns: grass between the driveway aprons, a street tree about every 9 m, a street light about
    /// every 28 m.
    pub(super) fn finish_lawns(&mut self) {
        let strips = std::mem::take(&mut self.lawns);
        let green = rgb(LAWN_GREEN);
        for s in strips {
            let along = (s.b - s.a).normalize_or(Vec3::X);
            let len = s.a.distance(s.b);
            // the cuts: driveway aprons that cross this strip
            let mut cuts: Vec<(f32, f32)> = self
                .aprons
                .iter()
                .filter(|(p, _)| {
                    let rel = *p - s.a;
                    let t = rel.dot(along);
                    let off = (rel - along * t).length();
                    off < 2.0 && t > -3.0 && t < len + 3.0
                })
                .map(|(p, hw)| {
                    let t = (*p - s.a).dot(along);
                    (t - hw, t + hw)
                })
                .collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut t = 0.0;
            let mut pieces = Vec::new();
            for (c0, c1) in cuts.iter().copied().chain(std::iter::once((len, len))) {
                if c0 > t + 0.3 {
                    pieces.push((t, c0.min(len)));
                }
                t = t.max(c1);
            }
            for (t0, t1) in &pieces {
                let mid = s.a + along * ((t0 + t1) * 0.5);
                let l = t1 - t0;
                let size = if along.x.abs() > 0.5 { Vec3::new(l, 0.01, LAWN - 0.2) } else { Vec3::new(LAWN - 0.2, 0.01, l) };
                self.deco(mid + Vec3::Y * 0.005, size, green, Pattern::Grass);
            }
            // trees and lights, kept off the aprons
            let clear = |t: f32| cuts.iter().all(|(c0, c1)| t < c0 - 2.0 || t > c1 + 2.0);
            let mut t = 4.0;
            let mut k = 0;
            while t < len - 1.0 {
                if clear(t) {
                    let p = s.a + along * t;
                    if k % 3 == 1 {
                        let arm = s.to_street;
                        self.lamp(p.x + arm.x * 0.2, p.z + arm.z * 0.2, CURB, arm.x, arm.z);
                    } else if self.rng.chance(0.8) {
                        let kind = *self.rng.pick(&[models::STREET_TREE, models::STREET_TREE, models::MAPLE, models::LINDEN]);
                        let sc = if kind == models::STREET_TREE { self.rng.range(0.9, 1.15) } else { self.rng.range(0.7, 0.85) };
                        self.plant(kind, p.x, p.z, sc);
                    }
                }
                t += 9.2;
                k += 1;
            }
        }
    }

    /// A stop sign on the right-hand corner of an approach: a red octagon on a post, its face toward traffic.
    fn stop_sign(&mut self, at: Vec3, facing: Vec3) {
        let yaw = facing.x.atan2(facing.z);
        let rot = Quat::from_rotation_y(yaw);
        self.column(at + Vec3::Y * 1.3, 2.6, 0.035, rgb(0x8a8f94), Pattern::Metal);
        let face = at + Vec3::Y * 2.5 + facing * 0.05;
        self.t.statics.push(DrawItem::new(Shape::Mesh(models::octagon()), face, rot, Vec3::new(0.76, 0.76, 0.025), rgb(0xf2f2ee)).rough(0.4));
        self.t
            .statics
            .push(DrawItem::new(Shape::Mesh(models::octagon()), face + facing * 0.014, rot, Vec3::new(0.7, 0.7, 0.02), rgb(0xb3141c)).rough(0.35).emit(0.05));
        // a white bar where the word goes, readable as a stop sign at a glance
        self.t.statics.push(DrawItem::new(Shape::Box, face + facing * 0.03, rot, Vec3::new(0.5, 0.12, 0.01), rgb(0xf4f4f0)).rough(0.4));
    }

    /// A street-name sign: two green blades on a post at a corner.
    fn name_sign(&mut self, at: Vec3) {
        self.column(at + Vec3::Y * 1.5, 3.0, 0.035, rgb(0x8a8f94), Pattern::Metal);
        let green = rgb(0x1d6b3a);
        self.deco(at + Vec3::Y * 3.05, Vec3::new(0.9, 0.18, 0.02), green, Pattern::Plain);
        self.deco(at + Vec3::Y * 2.85, Vec3::new(0.02, 0.18, 0.9), green, Pattern::Plain);
    }

    /// A signal on a mast arm over an approach: the head shows green to traffic coming along `facing`'s reverse.
    fn signal(&mut self, pole: Vec3, arm: Vec3, reach: f32, facing: Vec3, green: bool) {
        let dark = rgb(0x2b2e30);
        self.column(pole + Vec3::Y * 3.2, 6.4, 0.12, rgb(0x8a8f94), Pattern::Metal);
        let mid = pole + arm * (reach * 0.5) + Vec3::Y * 6.0;
        let size = if arm.x.abs() > 0.5 { Vec3::new(reach, 0.14, 0.14) } else { Vec3::new(0.14, 0.14, reach) };
        self.deco(mid, size, rgb(0x8a8f94), Pattern::Metal);
        let head = pole + arm * (reach - 1.5) + Vec3::Y * 5.35;
        let yaw = facing.x.atan2(facing.z);
        let rot = Quat::from_rotation_y(yaw);
        self.t.statics.push(DrawItem::new(Shape::Box, head, rot, Vec3::new(0.36, 1.05, 0.3), dark).pattern(Pattern::Metal));
        for (k, (color, lit)) in [(0xff3b2f, !green), (0xffb000, false), (0x2fe07a, green)].into_iter().enumerate() {
            let p = head + Vec3::Y * (0.32 - k as f32 * 0.32) + facing * 0.16;
            let c = rgb(color);
            let item = DrawItem::new(
                Shape::Cylinder,
                p,
                rot * Quat::from_rotation_x(FRAC_PI_2),
                Vec3::new(0.22, 0.04, 0.22),
                if lit { c } else { [c[0] * 0.15, c[1] * 0.15, c[2] * 0.15, 1.0] },
            );
            self.t.statics.push(if lit { item.glow(0.8).emit(3.0) } else { item.rough(0.2) });
        }
    }

    /// Markings, crosswalks, signs, signals, parked cars and cop spawns for the whole grid.
    pub(super) fn streets(&mut self) {
        let yellow = rgb(0xe8c547);
        let white = rgb(0xeeeeea);
        let paint = |b: &mut B, c: Vec3, size: Vec3, color: [f32; 4]| b.deco(Vec3::new(c.x, 0.012, c.z), size, color, Pattern::Plain);
        // centre lines: a double yellow down Main Street, dashes on the ring road round town; none on the quiet
        // residential streets (as on most real ones)
        let (mz, mw) = road_z(MAIN);
        let x_lo = -HALF_X - 160.0;
        let x_hi = HALF_X + 160.0;
        for dz in [-0.11f32, 0.11] {
            paint(self, Vec3::new(0.0, 0.0, mz + dz), Vec3::new(x_hi - x_lo, 0.02, 0.1), yellow);
        }
        // Main Street runs on out of town as the highway, between the fields
        for x in [x_lo * 0.5 - HALF_X * 0.5, x_hi * 0.5 + HALF_X * 0.5] {
            self.deco(Vec3::new(x, -0.045, mz), Vec3::new(160.0, 0.1, mw), rgb(0x3a3b40), Pattern::Asphalt);
            for e in [-1.0f32, 1.0] {
                self.deco(Vec3::new(x, -0.04, mz + e * (mw * 0.5 + 1.2)), Vec3::new(160.0, 0.1, 2.4), rgb(0x8d8478), Pattern::Dirt);
            }
        }
        for i in [0usize, NB] {
            let (cx, _) = road_x(i);
            let mut z = -HALF_Z + 4.0;
            while z < HALF_Z - 4.0 {
                paint(self, Vec3::new(cx, 0.0, z + 1.5), Vec3::new(0.12, 0.02, 3.0), yellow);
                z += 9.0;
            }
            let (cz, _) = road_z(i);
            let mut x = -HALF_X + 4.0;
            while x < HALF_X - 4.0 {
                paint(self, Vec3::new(x + 1.5, 0.0, cz), Vec3::new(3.0, 0.02, 0.12), yellow);
                x += 9.0;
            }
        }
        // angle parking along Main Street: 45° stalls, 9 ft wide, nose in
        let stall = 2.75 / std::f32::consts::FRAC_1_SQRT_2;
        for bx in 0..NB {
            let [x0, _, x1, _] = block_rect(bx, MAIN);
            for side in [-1.0f32, 1.0] {
                let curb = mz + side * mw * 0.5;
                let mut x = x0 + 6.0;
                while x < x1 - 6.0 {
                    // the stripe: from the curb out into the street at 45°
                    let yaw = -side * std::f32::consts::FRAC_PI_4;
                    let rot = Quat::from_rotation_y(yaw);
                    let reach = 3.5 * std::f32::consts::FRAC_1_SQRT_2;
                    self.t.statics.push(DrawItem::new(Shape::Box, Vec3::new(x + reach, 0.012, curb - side * reach), rot, Vec3::new(0.1, 0.02, 7.0), white));
                    if x + stall < x1 - 6.0 && self.rng.chance(0.35) {
                        let into = 2.9 * std::f32::consts::FRAC_1_SQRT_2;
                        let at = Vec3::new(x + stall * 0.5 + into, 0.0, curb - side * into);
                        self.prop(PropKind::Car, at, yaw);
                    }
                    x += stall;
                }
            }
        }
        // parallel parking on the other streets, clear of corners and driveways
        for i in 0..=NB {
            let (cx, wx) = road_x(i);
            let (cz, wz) = road_z(i);
            for s in 0..NB {
                let [bx0, _, bx1, _] = block_rect(s, 0);
                let [_, bz0, _, bz1] = block_rect(0, s);
                if i != MAIN {
                    let mut t = bx0 + 8.0;
                    while t + 5.0 < bx1 - 8.0 {
                        for sd in [-1.0f32, 1.0] {
                            let at = Vec3::new(t + 2.5, 0.0, cz + sd * (wz * 0.5 - 1.15));
                            if self.rng.chance(0.1) && self.clear_of_aprons(at, 4.0) {
                                self.prop(PropKind::Car, at, FRAC_PI_2);
                            }
                        }
                        t += 6.5;
                    }
                    self.t.cop_spawns.push(Vec3::new((bx0 + bx1) * 0.5, 0.0, cz));
                } else {
                    self.t.cop_spawns.push(Vec3::new((bx0 + bx1) * 0.5, 0.0, cz + 1.8));
                }
                let mut t = bz0 + 8.0;
                while t + 5.0 < bz1 - 8.0 {
                    for sd in [-1.0f32, 1.0] {
                        let at = Vec3::new(cx + sd * (wx * 0.5 - 1.15), 0.0, t + 2.5);
                        if self.rng.chance(0.1) && self.clear_of_aprons(at, 4.0) {
                            self.prop(PropKind::Car, at, 0.0);
                        }
                    }
                    t += 6.5;
                }
                self.t.cop_spawns.push(Vec3::new(cx, 0.0, (bz0 + bz1) * 0.5));
            }
        }
        // intersections: crosswalks and stop lines on every leg that has sidewalks both sides, a signal where the
        // middle street crosses Main Street, stop signs elsewhere (two-way on Main Street, all-way off it)
        for i in 1..NB {
            for j in 1..NB {
                let (cx, wx) = road_x(i);
                let (cz, wz) = road_z(j);
                let legs = [
                    (Vec3::new(0.0, 0.0, -1.0), wx, wz),
                    (Vec3::new(0.0, 0.0, 1.0), wx, wz),
                    (Vec3::new(-1.0, 0.0, 0.0), wz, wx),
                    (Vec3::new(1.0, 0.0, 0.0), wz, wx),
                ];
                let center = Vec3::new(cx, 0.0, cz);
                for (dir, across, along) in legs {
                    // the crosswalk sits just outside the intersection, across this leg's street
                    let off = along * 0.5 + 1.8;
                    let side = Vec3::new(-dir.z, 0.0, dir.x);
                    let n = (across / 1.2).floor() as i32;
                    for k in 0..n {
                        let o = -across * 0.5 + 0.6 + k as f32 * 1.2;
                        let p = center + dir * off + side * o;
                        let size = if dir.x.abs() > 0.5 { Vec3::new(3.0, 0.02, 0.6) } else { Vec3::new(0.6, 0.02, 3.0) };
                        paint(self, p, size, white);
                    }
                    // traffic coming in along -dir: its lane is on its right, which is -side
                    let lane = -side;
                    let stop = center + dir * (off + 2.0) + lane * (across * 0.25);
                    let size = if dir.x.abs() > 0.5 { Vec3::new(0.4, 0.02, across * 0.5 - 0.2) } else { Vec3::new(across * 0.5 - 0.2, 0.02, 0.4) };
                    paint(self, stop, size, white);
                    let on_main = j == MAIN && dir.z.abs() < 0.5;
                    let corner = center + dir * (off + 2.2) + lane * (across * 0.5 + 0.7) + Vec3::Y * CURB;
                    if i == NB / 2 && j == MAIN {
                        let green = dir.z.abs() < 0.5;
                        self.signal(corner, -lane, across * 0.5 + 0.7, dir, green);
                    } else if !on_main {
                        self.stop_sign(corner, dir);
                    }
                }
                self.name_sign(center + Vec3::new(wx * 0.5 + 1.2, CURB, wz * 0.5 + 1.2));
            }
        }
    }

    fn clear_of_aprons(&self, at: Vec3, r: f32) -> bool {
        self.aprons.iter().all(|(p, hw)| Vec3::new(p.x - at.x, 0.0, p.z - at.z).length() > r + hw)
    }
}
