//! Civic buildings and open space.
//!
//! - **The town square**, with the town hall at its south end. The hall is a two-storey brick building with a
//!   four-column portico, a pediment and a clock cupola, after the Classical Revival city halls of about 1890–1930.
//!   The square has a fountain, cross paths, a bandstand, benches and shade trees.
//! - **The park:** a pond, a picnic shelter, a playground and the old water tower (condemned).
//! - **The fire station**, with three apparatus bays (12½ × 14 ft doors) and a hose-drying tower, and **the post
//!   office**, a New Deal brick post office on a raised base. Both face downtown across the street.
//! - **The construction site:** a steel frame going up on a 6 m column grid, a tower crane and a chain-link fence.
//! - **Out past the edge of town:** the railroad and the grain elevator, the tallest thing on the skyline, as in
//!   most Midwest farm towns.

use super::*;

const STONE: u32 = 0xd8d0bc;
const IRON: u32 = 0x23272a;

impl B {
    /// A park bench: slats on cast-iron ends, facing local -z.
    pub(super) fn bench(&mut self, at: Vec3, yaw: f32) {
        let f = Frame::new(at, yaw);
        let wood = rgb(0x8a6a4a);
        let iron = rgb(IRON);
        self.solid(f.p(0.0, 0.45, 0.0), Vec3::new(1.8, 0.07, 0.48), yaw, wood, Pattern::Planks, true);
        self.t
            .statics
            .push(f.item(Shape::Box, Vec3::new(0.0, 0.78, 0.26), Quat::from_rotation_x(-0.2), Vec3::new(1.8, 0.36, 0.05), wood).pattern(Pattern::Planks));
        for x in [-0.78f32, 0.78] {
            self.t.statics.push(f.item(Shape::Box, Vec3::new(x, 0.22, 0.0), Quat::IDENTITY, Vec3::new(0.06, 0.44, 0.5), iron).pattern(Pattern::Metal));
            self.t
                .statics
                .push(f.item(Shape::Box, Vec3::new(x, 0.66, 0.25), Quat::from_rotation_x(-0.2), Vec3::new(0.06, 0.5, 0.06), iron).pattern(Pattern::Metal));
        }
    }

    fn picnic_table(&mut self, at: Vec3, yaw: f32) {
        let f = Frame::new(at, yaw);
        let wood = rgb(0x9a7a55);
        self.solid(f.p(0.0, 0.74, 0.0), Vec3::new(1.9, 0.06, 0.8), yaw, wood, Pattern::Planks, true);
        for z in [-0.62f32, 0.62] {
            self.solid(f.p(0.0, 0.44, z), Vec3::new(1.9, 0.05, 0.28), yaw, wood, Pattern::Planks, false);
        }
        for x in [-0.7f32, 0.7] {
            for s in [-1.0f32, 1.0] {
                self.t.statics.push(
                    f.item(Shape::Box, Vec3::new(x, 0.38, s * 0.3), Quat::from_rotation_x(s * 0.45), Vec3::new(0.08, 0.84, 0.08), wood)
                        .pattern(Pattern::Planks),
                );
            }
        }
    }

    /// The town square and the town hall. Main Street is on its north side.
    pub(super) fn plaza(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let stone = rgb(STONE);
        let pavers = rgb(0xc9c0b0);
        // the town hall: 24 × 14 m, two storeys on a stone base, its portico facing the square
        let (hw, hd, hh) = (12.0f32, 14.0f32, 9.5f32);
        let f = Frame::new(Vec3::new(cx, 0.0, l[3] - 3.0 - hd), 0.0);
        let brick = rgb(*self.rng.pick(&[0x9c5a45, 0xb07a5a, 0xa45f4a]));
        self.solid(f.p(0.0, hh * 0.5, hd * 0.5), Vec3::new(2.0 * hw, hh, hd), 0.0, brick, Pattern::Brick, true);
        let it = |b: &mut B, p: Vec3, size: Vec3, c: [f32; 4], pat: Pattern| b.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, c).pattern(pat));
        it(self, Vec3::new(0.0, 0.6, hd * 0.5), Vec3::new(2.0 * hw + 0.2, 1.2, hd + 0.2), stone, Pattern::Concrete);
        it(self, Vec3::new(0.0, 5.0, hd * 0.5), Vec3::new(2.0 * hw + 0.12, 0.25, hd + 0.12), stone, Pattern::Concrete);
        it(self, Vec3::new(0.0, hh - 0.3, hd * 0.5), Vec3::new(2.0 * hw + 0.7, 0.6, hd + 0.7), stone, Pattern::Concrete);
        // a balustrade round the roof
        for (p, size) in [
            (Vec3::new(0.0, hh + 0.45, -0.1), Vec3::new(2.0 * hw, 0.9, 0.3)),
            (Vec3::new(0.0, hh + 0.45, hd + 0.1), Vec3::new(2.0 * hw, 0.9, 0.3)),
            (Vec3::new(-hw - 0.1, hh + 0.45, hd * 0.5), Vec3::new(0.3, 0.9, hd)),
            (Vec3::new(hw + 0.1, hh + 0.45, hd * 0.5), Vec3::new(0.3, 0.9, hd)),
        ] {
            it(self, p, size, stone, Pattern::Concrete);
        }
        it(self, Vec3::new(0.0, hh + 0.02, hd * 0.5), Vec3::new(2.0 * hw - 0.4, 0.04, hd - 0.4), rgb(0x4a4b4d), Pattern::Asphalt);
        // tall windows on both floors: four across the front either side of the portico, three down each side
        let glass = [0.12, 0.15, 0.18, 1.0];
        let window = |b: &mut B, p: Vec3, out: Vec3, along: Vec3, h: f32| {
            let size = |a: f32, y: f32, n: f32| along.abs() * a + Vec3::Y * y + out.abs() * n;
            b.t.statics.push(f.item(Shape::Box, p + out * 0.02, Quat::IDENTITY, size(1.3, h, 0.04), glass).rough(0.05));
            b.t.statics
                .push(f.item(Shape::Box, p + out * 0.06 - Vec3::Y * (h * 0.5 + 0.06), Quat::IDENTITY, size(1.6, 0.12, 0.16), stone).pattern(Pattern::Concrete));
            b.t.statics
                .push(f.item(Shape::Box, p + out * 0.05 + Vec3::Y * (h * 0.5 + 0.16), Quat::IDENTITY, size(1.7, 0.32, 0.12), stone).pattern(Pattern::Concrete));
            b.t.statics.push(
                f.item(Shape::Box, p + out * 0.08 + Vec3::Y * (h * 0.5 + 0.18), Quat::IDENTITY, size(0.24, 0.42, 0.08), stone).pattern(Pattern::Concrete),
            );
            b.t.statics.push(f.item(Shape::Box, p + out * 0.04, Quat::IDENTITY, size(0.06, h, 0.05), stone).pattern(Pattern::Trim));
        };
        for (y, h) in [(2.95f32, 2.6f32), (7.0, 2.3)] {
            for x in [-10.0f32, -7.2, 7.2, 10.0] {
                window(self, Vec3::new(x, y, -0.0), -Vec3::Z, Vec3::X, h);
            }
            for z in [3.5f32, 7.0, 10.5] {
                window(self, Vec3::new(-hw, y, z), -Vec3::X, Vec3::Z, h);
                window(self, Vec3::new(hw, y, z), Vec3::X, Vec3::Z, h);
            }
        }
        // the portico: a podium with steps, four columns, an entablature and a pediment
        let (pw, pd, py) = (10.5f32, 4.0f32, 1.2f32);
        self.solid(f.p(0.0, py * 0.5, -pd * 0.5), Vec3::new(pw, py, pd), 0.0, stone, Pattern::Concrete, true);
        for k in 0..5 {
            let y = (k as f32 + 0.5) * py / 5.0;
            let z = -pd - 0.35 * (5 - k) as f32 + 0.175;
            self.solid(f.p(0.0, y * 0.5 + 0.0, z), Vec3::new(pw - 1.0, y, 0.35), 0.0, stone, Pattern::Concrete, false);
        }
        let col_h = 6.6;
        for x in [-3.9f32, -1.3, 1.3, 3.9] {
            let p = f.p(x, py + col_h * 0.5, -pd + 0.8);
            self.column(p, col_h, 0.37, rgb(0xeeeae0), Pattern::Plaster);
            for (y, s) in [(py + 0.12, 0.95f32), (py + col_h - 0.15, 1.0)] {
                it(self, Vec3::new(x, y, -pd + 0.8), Vec3::new(s, 0.26, s), stone, Pattern::Concrete);
            }
        }
        let top = py + col_h;
        it(self, Vec3::new(0.0, top + 0.5, -pd * 0.5), Vec3::new(pw + 0.3, 1.0, pd + 0.2), stone, Pattern::Concrete);
        it(self, Vec3::new(0.0, top + 1.05, -pd * 0.5), Vec3::new(pw + 0.6, 0.22, pd + 0.5), stone, Pattern::Concrete);
        self.t.statics.push(
            f.item(Shape::Wedge, Vec3::new(0.0, top + 1.16 + 1.0, -pd * 0.5), Quat::IDENTITY, Vec3::new(pw + 0.5, 2.0, pd + 0.4), stone)
                .pattern(Pattern::Concrete),
        );
        self.t.hulls.push(B::hull_of(&Load {
            shape: Shape::Wedge,
            center: f.p(0.0, top + 2.16, -pd * 0.5),
            size: Vec3::new(pw + 0.5, 2.0, pd + 0.4),
            rotation: Quat::IDENTITY,
            color: stone,
            pattern: Pattern::Concrete,
            mass: 1.0,
            decor: None,
        }));
        // the doors behind the columns, under a transom
        it(self, Vec3::new(0.0, py + 1.6, -0.04), Vec3::new(2.2, 3.2, 0.08), rgb(0x3a2a20), Pattern::Planks);
        self.t.statics.push(f.item(Shape::Box, Vec3::new(0.0, py + 3.75, -0.03), Quat::IDENTITY, Vec3::new(2.2, 0.9, 0.04), glass).rough(0.05));
        it(self, Vec3::new(0.0, py + 4.35, -0.07), Vec3::new(2.8, 0.3, 0.1), stone, Pattern::Concrete);
        // the clock cupola
        let cup = Vec3::new(0.0, hh, hd * 0.5);
        it(self, cup + Vec3::new(0.0, 1.5, 0.0), Vec3::new(4.4, 3.0, 4.4), rgb(0xeeeae0), Pattern::Plaster);
        it(self, cup + Vec3::new(0.0, 3.1, 0.0), Vec3::new(4.8, 0.25, 4.8), stone, Pattern::Concrete);
        for (n, along) in [(-Vec3::Z, Vec3::X), (Vec3::Z, Vec3::X), (-Vec3::X, Vec3::Z), (Vec3::X, Vec3::Z)] {
            let face = cup + Vec3::new(0.0, 1.6, 0.0) + n * 2.22;
            let disc = Quat::from_rotation_arc(Vec3::Y, n);
            self.t.statics.push(f.item(Shape::Cylinder, face, disc, Vec3::new(2.3, 0.08, 2.3), rgb(0xf6f2e4)).glow(0.25).emit(0.5));
            self.t.statics.push(f.item(Shape::Cylinder, face - n * 0.02, disc, Vec3::new(2.5, 0.03, 2.5), rgb(0x2a2a2a)).pattern(Pattern::Metal));
            // the hands at ten past ten
            for (len, ang) in [(0.75f32, 0.5f32), (0.55, -1.0)] {
                let dir = Quat::from_axis_angle(n, ang) * Vec3::Y;
                self.t.statics.push(f.item(
                    Shape::Box,
                    face + n * 0.07 + dir * (len * 0.5),
                    Quat::from_rotation_arc(Vec3::Y, dir),
                    along * 0.06 + Vec3::Y * len + n.abs() * 0.02,
                    rgb(0x15171a),
                ));
            }
        }
        self.t
            .statics
            .push(f.item(Shape::Cylinder, cup + Vec3::new(0.0, 4.6, 0.0), Quat::IDENTITY, Vec3::new(3.0, 2.8, 3.0), rgb(0xeeeae0)).pattern(Pattern::Plaster));
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU;
            let p = cup + Vec3::new(a.cos() * 1.52, 4.7, a.sin() * 1.52);
            self.t.statics.push(f.item(Shape::Box, p, Quat::from_rotation_y(-a), Vec3::new(0.05, 1.7, 0.5), rgb(0x1f2326)));
        }
        self.t
            .statics
            .push(f.item(Shape::Ball, cup + Vec3::new(0.0, 6.0, 0.0), Quat::IDENTITY, Vec3::new(3.3, 2.6, 3.3), rgb(0x5f7f6f)).pattern(Pattern::Metal));
        self.t
            .statics
            .push(f.item(Shape::Cylinder, cup + Vec3::new(0.0, 7.8, 0.0), Quat::IDENTITY, Vec3::new(0.08, 1.6, 0.08), rgb(0xc9a14a)).metal(0.9).rough(0.3));
        self.t.statics.push(f.item(Shape::Ball, cup + Vec3::new(0.0, 7.4, 0.0), Quat::IDENTITY, Vec3::splat(0.3), rgb(0xc9a14a)).metal(0.9).rough(0.3));
        // flagpoles either side of the steps
        for x in [-7.5f32, 7.5] {
            let p = f.p(x, 0.0, -6.0);
            self.column(p + Vec3::Y * 4.5, 9.0, 0.06, rgb(0xd8d8d4), Pattern::Metal);
            self.deco(p + Vec3::Y * 0.2, Vec3::new(1.2, 0.4, 1.2), stone, Pattern::Concrete);
            self.t.statics.push(
                DrawItem::new(
                    Shape::Box,
                    p + Vec3::new(0.0, 8.3, 0.0) + Vec3::X * 0.75,
                    Quat::IDENTITY,
                    Vec3::new(1.5, 0.95, 0.02),
                    rgb(if x < 0.0 { 0x2d4f8a } else { 0xb03a2e }),
                )
                .pattern(Pattern::Fabric),
            );
        }
        // the square: a forecourt before the steps, cross paths, a ring round the fountain, four lawns
        let zf = f.c.z - pd - 1.75;
        let fz = (l[1] + zf - 4.0) * 0.5;
        self.deco(Vec3::new(cx, 0.02, zf - 2.0), Vec3::new(l[2] - l[0], 0.03, 4.0), pavers, Pattern::Pavers);
        self.deco(Vec3::new(cx, 0.021, (l[1] + zf) * 0.5), Vec3::new(4.0, 0.03, zf - l[1]), pavers, Pattern::Pavers);
        self.deco(Vec3::new(cx, 0.022, fz), Vec3::new(l[2] - l[0], 0.03, 3.0), pavers, Pattern::Pavers);
        self.t
            .statics
            .push(DrawItem::new(Shape::Cylinder, Vec3::new(cx, 0.024, fz), Quat::IDENTITY, Vec3::new(14.0, 0.03, 14.0), pavers).pattern(Pattern::Pavers));
        // the paths round the hall to the back
        for x in [-hw - 2.0, hw + 2.0] {
            self.deco(Vec3::new(cx + x, 0.02, f.c.z + hd * 0.5), Vec3::new(2.5, 0.03, hd + 2.0), pavers, Pattern::Pavers);
        }
        // the fountain: a stone basin, a pedestal and a bowl, water spilling over
        let fc = Vec3::new(cx, 0.0, fz);
        self.column(fc + Vec3::Y * 0.3, 0.6, 3.5, stone, Pattern::Concrete);
        self.t.statics.push(DrawItem::new(Shape::Cylinder, fc + Vec3::Y * 0.56, Quat::IDENTITY, Vec3::new(6.6, 0.06, 6.6), [0.2, 0.4, 0.52, 0.72]).rough(0.03));
        self.t.statics.push(DrawItem::new(Shape::Cylinder, fc + Vec3::Y * 1.2, Quat::IDENTITY, Vec3::new(0.7, 1.4, 0.7), stone).pattern(Pattern::Concrete));
        self.t.statics.push(DrawItem::new(Shape::Cylinder, fc + Vec3::Y * 1.95, Quat::IDENTITY, Vec3::new(2.6, 0.22, 2.6), stone).pattern(Pattern::Concrete));
        self.t.statics.push(DrawItem::new(Shape::Cylinder, fc + Vec3::Y * 2.07, Quat::IDENTITY, Vec3::new(2.3, 0.04, 2.3), [0.3, 0.5, 0.62, 0.7]).rough(0.03));
        self.t.statics.push(DrawItem::new(Shape::Cylinder, fc + Vec3::Y * 1.3, Quat::IDENTITY, Vec3::new(2.7, 1.3, 2.7), [0.75, 0.88, 1.0, 0.22]).rough(0.02));
        self.t.statics.push(DrawItem::new(Shape::Cone, fc + Vec3::Y * 2.6, Quat::IDENTITY, Vec3::new(0.6, 1.1, 0.6), [0.8, 0.92, 1.0, 0.45]).rough(0.02));
        for k in 0..4 {
            let a = k as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
            self.bench(fc + Vec3::new(a.cos() * 8.2, 0.0, a.sin() * 8.2), FRAC_PI_2 - a);
        }
        // the bandstand: an octagonal deck, eight posts, a rail and a cone roof
        let bs = Vec3::new(cx + 15.0, 0.0, zf - 9.5);
        self.column(bs + Vec3::Y * 0.45, 0.9, 3.5, rgb(0xeeeae0), Pattern::Plaster);
        self.t
            .statics
            .push(DrawItem::new(Shape::Cylinder, bs + Vec3::Y * 0.91, Quat::IDENTITY, Vec3::new(7.1, 0.04, 7.1), rgb(0x8a6a4a)).pattern(Pattern::Planks));
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU;
            let p = bs + Vec3::new(a.cos() * 3.2, 0.0, a.sin() * 3.2);
            self.column(p + Vec3::Y * 2.3, 2.8, 0.08, rgb(0xf4f1e8), Pattern::Trim);
            if k != 4 {
                let b = (k as f32 + 0.5) / 8.0 * TAU;
                let q = bs + Vec3::new(b.cos() * 3.0, 1.75, b.sin() * 3.0);
                self.t.statics.push(
                    DrawItem::new(Shape::Box, q, Quat::from_rotation_y(-b + FRAC_PI_2), Vec3::new(2.4, 0.06, 0.06), rgb(0xf4f1e8)).pattern(Pattern::Trim),
                );
                self.t.statics.push(
                    DrawItem::new(Shape::Box, q - Vec3::Y * 0.7, Quat::from_rotation_y(-b + FRAC_PI_2), Vec3::new(2.4, 0.06, 0.06), rgb(0xf4f1e8))
                        .pattern(Pattern::Trim),
                );
            }
        }
        self.t
            .statics
            .push(DrawItem::new(Shape::Cylinder, bs + Vec3::Y * 3.75, Quat::IDENTITY, Vec3::new(7.6, 0.3, 7.6), rgb(0xf4f1e8)).pattern(Pattern::Trim));
        self.t.statics.push(DrawItem::new(Shape::Cone, bs + Vec3::Y * 4.9, Quat::IDENTITY, Vec3::new(8.0, 2.0, 8.0), rgb(0x8a3a32)).pattern(Pattern::Shingles));
        self.t.statics.push(DrawItem::new(Shape::Ball, bs + Vec3::Y * 6.0, Quat::IDENTITY, Vec3::splat(0.3), rgb(0xc9a14a)).metal(0.9).rough(0.3));
        self.t.spots.push(bs + Vec3::Y * 1.0);
        // a statue of a pigeon on a plinth, the town's founder by most accounts
        let st = Vec3::new(cx - 15.0, 0.0, zf - 9.5);
        self.solid(st + Vec3::Y * 0.8, Vec3::new(1.4, 1.6, 1.4), 0.0, stone, Pattern::Concrete, true);
        self.deco(st + Vec3::Y * 1.65, Vec3::new(1.6, 0.1, 1.6), stone, Pattern::Concrete);
        let bronze = rgb(0x5d6b5a);
        self.t
            .statics
            .push(DrawItem::new(Shape::Ball, st + Vec3::new(0.0, 2.15, 0.0), Quat::IDENTITY, Vec3::new(0.6, 0.55, 0.95), bronze).metal(0.8).rough(0.4));
        self.t.statics.push(DrawItem::new(Shape::Ball, st + Vec3::new(0.0, 2.6, -0.4), Quat::IDENTITY, Vec3::splat(0.36), bronze).metal(0.8).rough(0.4));
        self.t.statics.push(
            DrawItem::new(Shape::Box, st + Vec3::new(0.0, 2.2, 0.55), Quat::from_rotation_x(0.4), Vec3::new(0.4, 0.06, 0.5), bronze).metal(0.8).rough(0.4),
        );
        // shade trees: a row along Main Street and two in each lawn, and lanterns along the paths
        for k in 0..6 {
            let x = cx - 19.5 + k as f32 * 7.8;
            if (x - cx).abs() > 3.0 {
                self.tree(x, l[1] + 2.0, 1.05);
            }
        }
        for (dx, dz) in [(-18.0f32, -5.0f32), (-8.5, -5.0), (18.0, -5.0), (8.5, -5.0), (-21.5, 5.5), (-7.5, 6.0), (21.5, 5.5), (7.5, 6.0)] {
            let s = self.rng.range(0.95, 1.2);
            self.tree(cx + dx, fz + dz, s);
        }
        for (dx, dz) in [(-2.8f32, l[1] + 1.5), (2.8, l[1] + 1.5), (-2.8, zf - 4.5), (2.8, zf - 4.5)] {
            self.lantern(Vec3::new(cx + dx, 0.0, dz));
        }
        for dx in [-20.0f32, -13.0, 13.0, 20.0] {
            self.lantern(Vec3::new(cx + dx, 0.0, fz - 2.2));
        }
        for x in [-10.5f32, 10.5] {
            self.bench(Vec3::new(cx + x, 0.0, zf - 4.6), 0.0);
        }
        for k in 0..4 {
            self.prop(PropKind::Cone, Vec3::new(cx - 5.0 + k as f32 * 1.2, 0.0, zf - 3.0), 0.0);
        }
        self.prop(PropKind::TrashCan, Vec3::new(cx + 3.2, 0.0, fz - 6.0), 0.0);
        self.prop(PropKind::TrashCan, Vec3::new(cx - 3.2, 0.0, zf - 4.0), 0.0);
        self.t.spots.push(Vec3::new(cx - 4.0, 0.1, fz + 4.0));
        self.t.spots.push(Vec3::new(cx + 9.5, 0.1, fz + 1.0));
        self.t.spots.push(f.p(0.0, py + 0.1, -2.0));
        self.t.spots.push(f.p(0.0, hh + 0.2, 2.0));
        // start between Main Street and the fountain, facing the hall
        self.t.spawn = Vec3::new(cx, 0.2, l[1] + 3.0);
        self.t.spawn_yaw = 0.0;
    }

    /// The park: paths round a lawn, a pond, a picnic shelter, a playground and the water tower.
    pub(super) fn park(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        let path = rgb(0xc2b49a);
        // a loop path 6 m in from the walks, with a way in from each side
        let (ix, iz) = ((l[2] - l[0]) * 0.5 - 6.0, (l[3] - l[1]) * 0.5 - 6.0);
        for s in [-1.0f32, 1.0] {
            self.deco(Vec3::new(cx, 0.02, cz + s * iz), Vec3::new(2.0 * ix + 2.0, 0.03, 2.0), path, Pattern::Dirt);
            self.deco(Vec3::new(cx + s * ix, 0.021, cz), Vec3::new(2.0, 0.03, 2.0 * iz + 2.0), path, Pattern::Dirt);
            self.deco(Vec3::new(cx, 0.019, cz + s * (iz + 3.0)), Vec3::new(2.0, 0.03, 6.0), path, Pattern::Dirt);
            self.deco(Vec3::new(cx + s * (ix + 3.0), 0.019, cz), Vec3::new(6.0, 0.03, 2.0), path, Pattern::Dirt);
        }
        // the pond (north-west), in three overlapping pools with a sandy edge, rocks and reeds
        let pc = Vec3::new(cx - 9.0, 0.0, cz - 8.5);
        for (o, w, d) in [(Vec3::ZERO, 10.0f32, 6.5f32), (Vec3::new(3.2, 0.0, 2.0), 6.0, 5.0), (Vec3::new(-3.0, 0.0, -1.4), 5.5, 4.0)] {
            self.t.statics.push(
                DrawItem::new(Shape::Cylinder, pc + o + Vec3::Y * 0.02, Quat::IDENTITY, Vec3::new(w + 1.2, 0.03, d + 1.2), rgb(0xa89a7a))
                    .pattern(Pattern::Dirt),
            );
            self.t
                .statics
                .push(DrawItem::new(Shape::Cylinder, pc + o + Vec3::Y * 0.035, Quat::IDENTITY, Vec3::new(w, 0.03, d), [0.16, 0.32, 0.38, 0.82]).rough(0.03));
        }
        for k in 0..9 {
            let a = k as f32 / 9.0 * TAU + self.rng.range(-0.2, 0.2);
            let p = pc + Vec3::new(a.cos() * 5.6, 0.0, a.sin() * 3.9);
            if k % 3 == 0 {
                let s = self.rng.range(0.4, 0.75);
                self.t.statics.push(
                    DrawItem::new(Shape::Ball, p + Vec3::Y * s * 0.25, Quat::from_rotation_y(a), Vec3::new(s * 1.3, s * 0.7, s), rgb(0x8d8a84))
                        .pattern(Pattern::Concrete)
                        .rough(0.9),
                );
            } else {
                let s = self.rng.range(0.45, 0.7);
                self.plant(models::BUSH, p.x, p.z, s);
            }
        }
        self.bench(pc + Vec3::new(0.0, 0.0, 5.6), 0.0);
        // the picnic shelter (north-east): an open gable roof on posts over three tables
        let sc = Vec3::new(cx + 9.5, 0.0, cz - 9.0);
        let sf = Frame::new(sc, 0.0);
        self.deco(sc + Vec3::Y * 0.03, Vec3::new(10.5, 0.05, 7.5), rgb(0xb3aea5), Pattern::Concrete);
        let wood = rgb(0x7a5a3a);
        for x in [-4.4f32, 0.0, 4.4] {
            for z in [-2.9f32, 2.9] {
                self.column(sf.p(x, 1.35, z), 2.7, 0.1, wood, Pattern::Planks);
            }
        }
        for z in [-2.9f32, 2.9] {
            self.t.statics.push(sf.item(Shape::Box, Vec3::new(0.0, 2.6, z), Quat::IDENTITY, Vec3::new(9.2, 0.25, 0.2), wood).pattern(Pattern::Planks));
        }
        let roof = Gable {
            base_y: 2.72,
            w: 9.0,
            d: 6.2,
            rise: 1.7,
            eave: 0.45,
            rake: 0.4,
            shingles: rgb(0x4a3b36),
            gable: wood,
            gable_pattern: Pattern::Planks,
            trim: rgb(0xe8e2d0),
            gutters: false,
            chimney: None,
            dormers: 0,
            mass: 800.0,
        };
        let parts = self.gable(&sf, &roof);
        self.place_roof(parts, None, false);
        for x in [-3.0f32, 0.0, 3.0] {
            self.picnic_table(sf.p(x, 0.0, 0.0), FRAC_PI_2);
        }
        self.solid(sf.p(5.4, 0.45, 3.6), Vec3::new(0.5, 0.9, 0.5), 0.0, rgb(0x2a2a2a), Pattern::Metal, true);
        self.prop(PropKind::Grill, sf.p(-5.6, 0.0, 3.4), 0.0);
        self.prop(PropKind::TrashCan, sf.p(5.6, 0.0, -3.6), 0.0);
        self.t.spots.push(sf.p(0.0, 0.1, 1.8));
        // the playground (south-west) on wood chips: swings, a slide tower, a see-saw
        let pg = Vec3::new(cx - 9.5, 0.0, cz + 9.0);
        self.deco(pg + Vec3::Y * 0.025, Vec3::new(12.0, 0.04, 9.5), rgb(0x8a6a4a), Pattern::Dirt);
        let red = rgb(0xc8312b);
        let blue = rgb(0x2f6aa8);
        let yellow = rgb(0xf0c020);
        let steel = rgb(0x8a8f94);
        // swings: an A-frame at each end, a top bar, two seats on chains
        let sw = pg + Vec3::new(-2.5, 0.0, -1.8);
        for x in [-2.0f32, 2.0] {
            for s in [-1.0f32, 1.0] {
                self.t.statics.push(
                    DrawItem::new(Shape::Cylinder, sw + Vec3::new(x, 1.2, s * 0.55), Quat::from_rotation_x(-s * 0.42), Vec3::new(0.09, 2.6, 0.09), blue)
                        .pattern(Pattern::Metal),
                );
            }
            self.t.columns.push(Column { center: sw + Vec3::new(x, 1.2, 0.0), half_h: 1.2, r: 0.12 });
        }
        self.t.statics.push(
            DrawItem::new(Shape::Cylinder, sw + Vec3::new(0.0, 2.42, 0.0), Quat::from_rotation_z(FRAC_PI_2), Vec3::new(0.1, 4.2, 0.1), blue)
                .pattern(Pattern::Metal),
        );
        for x in [-0.9f32, 0.9] {
            for e in [-0.22f32, 0.22] {
                self.t.statics.push(
                    DrawItem::new(Shape::Box, sw + Vec3::new(x + e, 1.5, 0.0), Quat::IDENTITY, Vec3::new(0.02, 1.8, 0.02), steel).pattern(Pattern::Metal),
                );
            }
            self.t.statics.push(DrawItem::new(Shape::Box, sw + Vec3::new(x, 0.58, 0.0), Quat::IDENTITY, Vec3::new(0.5, 0.04, 0.2), rgb(0x2a2a2a)));
        }
        // the slide tower: a deck on four posts, a ladder up, a chute down, a little roof
        let tw = pg + Vec3::new(3.0, 0.0, 1.5);
        for (dx, dz) in [(-0.6f32, -0.6f32), (0.6, -0.6), (-0.6, 0.6), (0.6, 0.6)] {
            self.column(tw + Vec3::new(dx, 1.25, dz), 2.5, 0.06, yellow, Pattern::Metal);
        }
        self.solid(tw + Vec3::Y * 1.5, Vec3::new(1.3, 0.08, 1.3), 0.0, rgb(0x8a6a4a), Pattern::Planks, false);
        self.t.statics.push(
            DrawItem::new(Shape::Cone, tw + Vec3::Y * 2.85, Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), Vec3::new(1.9, 0.7, 1.9), red).rough(0.4),
        );
        for e in [-0.25f32, 0.25] {
            self.t.statics.push(
                DrawItem::new(Shape::Box, tw + Vec3::new(e, 0.8, -1.0), Quat::from_rotation_x(0.25), Vec3::new(0.05, 1.7, 0.05), steel).pattern(Pattern::Metal),
            );
        }
        for k in 0..5 {
            self.t.statics.push(
                DrawItem::new(
                    Shape::Box,
                    tw + Vec3::new(0.0, 0.25 + k as f32 * 0.3, -1.18 + k as f32 * 0.075),
                    Quat::IDENTITY,
                    Vec3::new(0.5, 0.04, 0.05),
                    steel,
                )
                .pattern(Pattern::Metal),
            );
        }
        let chute = Quat::from_rotation_x((1.2f32 / 2.6).atan());
        self.t.statics.push(DrawItem::new(Shape::Box, tw + Vec3::new(0.0, 0.92, 2.0), chute, Vec3::new(0.55, 0.05, 2.9), red).rough(0.25));
        for e in [-0.28f32, 0.28] {
            self.t.statics.push(DrawItem::new(Shape::Box, tw + Vec3::new(e, 1.04, 2.0), chute, Vec3::new(0.04, 0.22, 2.9), red).rough(0.25));
        }
        // the see-saw
        let ss = pg + Vec3::new(-3.0, 0.0, 2.6);
        self.t.statics.push(DrawItem::new(Shape::Box, ss + Vec3::Y * 0.25, Quat::IDENTITY, Vec3::new(0.3, 0.5, 0.3), yellow).pattern(Pattern::Metal));
        self.t.statics.push(DrawItem::new(Shape::Box, ss + Vec3::Y * 0.42, Quat::from_rotation_z(0.18), Vec3::new(3.6, 0.07, 0.3), blue).rough(0.4));
        self.bench(pg + Vec3::new(5.6, 0.0, -3.8), FRAC_PI_2);
        self.t.spots.push(tw + Vec3::Y * 1.6);
        // trees round the lawn, a spruce grove in the corner, lanterns along the loop
        for (dx, dz, s) in [
            (-20.0f32, -20.0f32, 1.1f32),
            (-1.0, -18.0, 1.2),
            (20.0, -19.0, 1.0),
            (-19.0, 1.0, 1.25),
            (19.0, 2.0, 1.15),
            (1.0, 19.0, 1.3),
            (-20.0, 20.0, 0.95),
            (2.0, 1.5, 1.4),
        ] {
            self.tree(cx + dx, cz + dz, s);
        }
        for (dx, dz, s) in [(20.0f32, 20.0f32, 0.95f32), (17.0, 21.0, 0.8), (20.5, 16.5, 0.75), (-21.0, 9.0, 0.85)] {
            self.plant(models::SPRUCE, cx + dx, cz + dz, s);
        }
        for (dx, dz) in [(-ix, -iz), (ix, -iz), (-ix, iz), (ix, iz)] {
            self.lantern(Vec3::new(cx + dx + dx.signum() * 1.4, 0.0, cz + dz + dz.signum() * 1.4));
        }
        for (dx, dz, yaw) in [(0.0f32, -iz - 1.6, PI), (-ix - 1.6, 0.0, -FRAC_PI_2), (ix + 1.6, 6.0, FRAC_PI_2)] {
            self.bench(Vec3::new(cx + dx, 0.0, cz + dz), yaw);
        }
        self.prop(PropKind::Gnome, Vec3::new(cx - 3.0, 0.0, cz + 3.0), 0.5);
        // the water tower (south-east, condemned): a steel tank on four legs that give way to explosions
        self.water_tower(cx + 10.0, cz + 10.0);
        self.t.spots.push(Vec3::new(cx + 2.0, 0.1, cz + 7.0));
    }

    fn water_tower(&mut self, tx: f32, tz: f32) {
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
                dress: None,
            });
        }
        let tank_y = leg_h * 4.0 + 2.3;
        // the catwalk and its rail ride with the tank
        let mut decor = Vec::new();
        let rail = rgb(0x6f8290);
        decor.push(DrawItem::new(Shape::Cylinder, Vec3::new(0.0, -2.0, 0.0), Quat::IDENTITY, Vec3::new(7.6, 0.08, 7.6), rail).pattern(Pattern::Metal));
        for k in 0..16 {
            let a = k as f32 / 16.0 * TAU;
            let r = 3.75;
            decor.push(
                DrawItem::new(Shape::Box, Vec3::new(a.cos() * r, -1.5, a.sin() * r), Quat::IDENTITY, Vec3::new(0.05, 1.0, 0.05), rail).pattern(Pattern::Metal),
            );
            let b = (k as f32 + 0.5) / 16.0 * TAU;
            decor.push(
                DrawItem::new(Shape::Box, Vec3::new(b.cos() * r, -1.02, b.sin() * r), Quat::from_rotation_y(-b), Vec3::new(0.05, 0.05, 1.5), rail)
                    .pattern(Pattern::Metal),
            );
        }
        self.t.decor.push(decor);
        let load = Load {
            shape: Shape::Cylinder,
            center: Vec3::new(tx, tank_y, tz),
            size: Vec3::new(6.4, 4.6, 6.4),
            rotation: Quat::IDENTITY,
            color: rgb(0x9fb3bf),
            pattern: Pattern::Metal,
            mass: 4000.0,
            decor: Some(self.t.decor.len() - 1),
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
    }

    /// The fire station and the post office, facing the street on the block's south side.
    pub(super) fn civic(&mut self, l: [f32; 4]) {
        let brick = rgb(0x8e4f3d);
        let stone = rgb(STONE);
        let red = rgb(0xb3241c);
        // the fire station: 18 × 20 m, two storeys, three bays, set back behind its apron
        let fs = Frame::new(Vec3::new(l[0] + 12.0, 0.0, l[3] - 10.0), PI);
        let (w, d, h) = (18.0f32, 20.0f32, 8.6f32);
        self.solid(fs.p(0.0, h * 0.5, d * 0.5), Vec3::new(w, h, d), fs.yaw, brick, Pattern::Brick, true);
        let it = |b: &mut B, f: &Frame, p: Vec3, size: Vec3, c: [f32; 4], pat: Pattern| {
            b.t.statics.push(f.item(Shape::Box, p, Quat::IDENTITY, size, c).pattern(pat))
        };
        for x in [-5.6f32, 0.0, 5.6] {
            self.garage_door(&fs, x, 0.0, 3.8, 4.3, rgb(0xe8e6e1), red);
            // a row of lights across each door
            self.t.statics.push(fs.item(Shape::Box, Vec3::new(x, 3.1, -0.06), Quat::IDENTITY, Vec3::new(3.4, 0.4, 0.02), [0.14, 0.17, 0.2, 1.0]).rough(0.05));
        }
        it(self, &fs, Vec3::new(0.0, 4.75, -0.06), Vec3::new(w, 0.5, 0.12), stone, Pattern::Concrete);
        self.t.statics.push(fs.item(Shape::Box, Vec3::new(0.0, 4.75, -0.14), Quat::IDENTITY, Vec3::new(6.0, 0.36, 0.04), rgb(0xf4f1e8)).glow(0.25).emit(0.5));
        for x in [-7.0f32, -3.5, 0.0, 3.5, 7.0] {
            let wy = 6.6;
            self.t.statics.push(fs.item(Shape::Box, Vec3::new(x, wy, -0.02), Quat::IDENTITY, Vec3::new(1.1, 1.5, 0.04), [0.12, 0.15, 0.18, 1.0]).rough(0.05));
            it(self, &fs, Vec3::new(x, wy - 0.82, -0.07), Vec3::new(1.35, 0.12, 0.14), stone, Pattern::Concrete);
            it(self, &fs, Vec3::new(x, wy + 0.86, -0.05), Vec3::new(1.4, 0.2, 0.1), stone, Pattern::Concrete);
        }
        it(self, &fs, Vec3::new(0.0, h + 0.3, -0.1), Vec3::new(w + 0.3, 0.6, 0.35), stone, Pattern::Concrete);
        it(self, &fs, Vec3::new(0.0, h + 0.02, d * 0.5), Vec3::new(w - 0.3, 0.04, d - 0.3), rgb(0x3a3b3d), Pattern::Asphalt);
        // the hose tower at the back corner, with louvres near the top
        let ht = fs.p(-w * 0.5 + 2.2, 0.0, d - 2.2);
        self.solid(ht + Vec3::Y * 7.0, Vec3::new(4.4, 14.0, 4.4), 0.0, brick, Pattern::Brick, true);
        self.deco(ht + Vec3::Y * 14.2, Vec3::new(4.8, 0.4, 4.8), stone, Pattern::Concrete);
        for (n, along) in [(Vec3::Z, Vec3::X), (-Vec3::Z, Vec3::X), (Vec3::X, Vec3::Z), (-Vec3::X, Vec3::Z)] {
            self.deco(ht + Vec3::Y * 12.6 + n * 2.21, along * 1.6 + Vec3::Y * 1.4 + n.abs() * 0.04, rgb(0x2a2c2e), Pattern::Metal);
        }
        // the apron out to the street, a flagpole, a bench for the crew
        let apron_d = 10.0 + 3.0;
        self.deco_yaw(Shape::Box, fs.p(0.0, 0.02, -5.0), Vec3::new(w, 0.03, 10.0), fs.yaw, rgb(0xbdb8ae), Pattern::Concrete);
        self.deco_yaw(Shape::Box, fs.p(0.0, CURB + 0.012, -10.0 - 3.0 + LAWN * 0.5), Vec3::new(w, 0.02, LAWN + 0.02), fs.yaw, rgb(0xbdb8ae), Pattern::Concrete);
        self.aprons.push((fs.p(0.0, 0.0, -apron_d + LAWN * 0.5), w * 0.5 + 0.4));
        let fp = fs.p(w * 0.5 + 1.5, 0.0, -4.0);
        self.column(fp + Vec3::Y * 4.5, 9.0, 0.06, rgb(0xd8d8d4), Pattern::Metal);
        self.prop(PropKind::Cone, fs.p(-8.0, 0.0, -2.0), 0.0);
        self.prop(PropKind::Cone, fs.p(-7.2, 0.0, -2.4), 0.0);
        self.t.spots.push(fs.p(w * 0.5 + 1.2, 0.1, 3.0));
        // the post office: 20 × 15 m on a raised base, a centre door up a flight of steps, tall windows, a cupola
        let po = Frame::new(Vec3::new(l[2] - 13.0, 0.0, l[3] - 9.0), PI);
        let (pw, pd, ph) = (20.0f32, 15.0f32, 7.2f32);
        let pbrick = rgb(0xa45f4a);
        self.solid(po.p(0.0, ph * 0.5, pd * 0.5), Vec3::new(pw, ph, pd), po.yaw, pbrick, Pattern::Brick, true);
        it(self, &po, Vec3::new(0.0, 0.5, pd * 0.5), Vec3::new(pw + 0.2, 1.0, pd + 0.2), stone, Pattern::Concrete);
        it(self, &po, Vec3::new(0.0, ph - 0.25, pd * 0.5), Vec3::new(pw + 0.5, 0.5, pd + 0.5), stone, Pattern::Concrete);
        it(self, &po, Vec3::new(0.0, ph + 0.45, -0.05), Vec3::new(pw, 0.9, 0.3), pbrick, Pattern::Brick);
        it(self, &po, Vec3::new(0.0, ph + 0.95, -0.05), Vec3::new(pw + 0.2, 0.12, 0.4), stone, Pattern::Concrete);
        it(self, &po, Vec3::new(0.0, ph + 0.02, pd * 0.5), Vec3::new(pw - 0.4, 0.04, pd - 0.4), rgb(0x3a3b3d), Pattern::Asphalt);
        for x in [-7.5f32, -4.5, 4.5, 7.5] {
            let wy = 3.6;
            self.t.statics.push(po.item(Shape::Box, Vec3::new(x, wy, -0.02), Quat::IDENTITY, Vec3::new(1.4, 3.0, 0.04), [0.12, 0.15, 0.18, 1.0]).rough(0.05));
            for k in 1..4 {
                it(self, &po, Vec3::new(x, wy - 1.5 + k as f32 * 0.75, -0.05), Vec3::new(1.4, 0.04, 0.03), rgb(0xf2efe6), Pattern::Trim);
            }
            it(self, &po, Vec3::new(x, wy - 1.58, -0.08), Vec3::new(1.7, 0.14, 0.16), stone, Pattern::Concrete);
            it(self, &po, Vec3::new(x, wy + 1.7, -0.06), Vec3::new(1.8, 0.4, 0.12), stone, Pattern::Concrete);
            it(self, &po, Vec3::new(x, wy + 1.72, -0.1), Vec3::new(0.28, 0.5, 0.08), stone, Pattern::Concrete);
        }
        // the entrance: a stone surround, double doors under a fanlight, steps and iron lamps
        it(self, &po, Vec3::new(0.0, 3.2, -0.08), Vec3::new(3.0, 4.6, 0.16), stone, Pattern::Concrete);
        it(self, &po, Vec3::new(0.0, 2.25, -0.12), Vec3::new(1.9, 2.5, 0.06), rgb(0x2f3a2c), Pattern::Planks);
        self.t.statics.push(po.item(Shape::Box, Vec3::new(0.0, 4.1, -0.1), Quat::IDENTITY, Vec3::new(1.9, 0.9, 0.05), [0.12, 0.15, 0.18, 1.0]).rough(0.05));
        self.solid(po.p(0.0, 0.5, -0.5), Vec3::new(4.2, 1.0, 1.0), po.yaw, stone, Pattern::Concrete, false);
        for k in 0..3 {
            let y = (k as f32 + 1.0) * 0.25;
            self.solid(po.p(0.0, y * 0.5, -1.2 - (2 - k) as f32 * 0.4), Vec3::new(4.2, y, 0.4), po.yaw, stone, Pattern::Concrete, false);
        }
        for x in [-2.4f32, 2.4] {
            self.t.statics.push(po.item(Shape::Box, Vec3::new(x, 1.0, -1.0), Quat::IDENTITY, Vec3::new(0.3, 2.0, 0.3), rgb(IRON)).pattern(Pattern::Metal));
            self.t.statics.push(po.item(Shape::Box, Vec3::new(x, 2.15, -1.0), Quat::IDENTITY, Vec3::new(0.4, 0.5, 0.4), rgb(0xfff1c8)).glow(0.6).emit(1.4));
        }
        let cup = Vec3::new(0.0, ph + 0.9, pd * 0.5);
        it(self, &po, cup + Vec3::Y * 1.0, Vec3::new(2.6, 2.0, 2.6), rgb(0xf2efe6), Pattern::Plaster);
        self.t.statics.push(
            po.item(Shape::Cone, cup + Vec3::Y * 2.7, Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), Vec3::new(3.4, 1.5, 3.4), rgb(0x5f7f6f))
                .pattern(Pattern::Metal),
        );
        let walk = po.p(0.0, 0.02, -5.5);
        self.deco_yaw(Shape::Box, walk, Vec3::new(3.0, 0.03, 7.0), po.yaw, rgb(0xbdb8ae), Pattern::Concrete);
        let pole = po.p(-6.0, 0.0, -4.5);
        self.column(pole + Vec3::Y * 5.0, 10.0, 0.06, rgb(0xd8d8d4), Pattern::Metal);
        self.t.statics.push(
            DrawItem::new(Shape::Box, pole + Vec3::new(0.8, 9.3, 0.0), Quat::IDENTITY, Vec3::new(1.6, 1.0, 0.02), rgb(0x2d4f8a)).pattern(Pattern::Fabric),
        );
        // collection boxes at the curb
        for x in [2.5f32, 3.4] {
            let p = po.p(x, 0.0, -8.6);
            self.solid(p + Vec3::Y * 0.62, Vec3::new(0.55, 1.0, 0.55), po.yaw, rgb(0x234a8a), Pattern::Metal, true);
            self.t.statics.push(
                DrawItem::new(
                    Shape::Cylinder,
                    p + Vec3::Y * 1.12,
                    Quat::from_rotation_y(po.yaw) * Quat::from_rotation_z(FRAC_PI_2),
                    Vec3::new(0.55, 0.55, 0.55),
                    rgb(0x234a8a),
                )
                .pattern(Pattern::Metal),
            );
        }
        // trees and foundation shrubs
        for x in [-9.0f32, -6.5, 6.5, 9.0] {
            let s = self.rng.range(0.6, 0.85);
            let p = po.p(x, 0.0, -0.9);
            self.plant(models::BUSH, p.x, p.z, s);
        }
        let back = po.p(0.0, 0.0, pd + 4.0);
        self.tree(back.x - 6.0, back.z, 1.1);
        self.tree(back.x + 6.0, back.z + 2.0, 1.0);
        let behind = fs.p(4.0, 0.0, d + 4.0);
        self.tree(behind.x, behind.z, 1.15);
        self.plant(models::SPRUCE, l[0] + 3.0, l[1] + 3.5, 0.9);
        self.t.spots.push(po.p(pw * 0.5 + 1.5, 0.1, pd * 0.5));
        // staff parking between the two
        let lot = Frame::new(Vec3::new((l[0] + l[2]) * 0.5 + 2.0, 0.0, l[1]), 0.0);
        self.parking(&lot, 0.0, 10.5, 12.0, 19.0);
    }

    /// A building site: a steel frame going up on a 6 m grid, a tower crane, a chain-link fence, the site office.
    pub(super) fn construction(&mut self, l: [f32; 4]) {
        let cx = (l[0] + l[2]) * 0.5;
        let cz = (l[1] + l[3]) * 0.5;
        let steel = rgb(0x6f4a3a);
        let galv = rgb(0xa9b0b5);
        // the frame: 4 × 3 bays of 6 m, two levels of beams, a concrete deck on the first
        let (fx, fz) = (cx - 6.0, cz - 4.0);
        let (bx, bz) = (4usize, 3usize);
        let (x0, z0) = (fx - bx as f32 * 3.0, fz - bz as f32 * 3.0);
        for i in 0..=bx {
            for j in 0..=bz {
                let p = Vec3::new(x0 + i as f32 * 6.0, 0.0, z0 + j as f32 * 6.0);
                self.solid(p + Vec3::Y * 4.5, Vec3::new(0.3, 9.0, 0.3), 0.0, steel, Pattern::Metal, true);
                self.deco(p + Vec3::Y * 0.2, Vec3::new(0.9, 0.4, 0.9), rgb(0xa9a49a), Pattern::Concrete);
            }
        }
        for y in [4.2f32, 8.4] {
            for j in 0..=bz {
                self.deco(Vec3::new(fx, y, z0 + j as f32 * 6.0), Vec3::new(bx as f32 * 6.0 + 0.3, 0.4, 0.22), steel, Pattern::Metal);
            }
            for i in 0..=bx {
                self.deco(Vec3::new(x0 + i as f32 * 6.0, y, fz), Vec3::new(0.22, 0.4, bz as f32 * 6.0 + 0.3), steel, Pattern::Metal);
            }
        }
        self.solid(Vec3::new(fx - 3.0, 4.5, fz), Vec3::new(bx as f32 * 6.0 - 6.0, 0.2, bz as f32 * 6.0), 0.0, rgb(0xb9b4aa), Pattern::Concrete, false);
        // cross-bracing in two bays and a stack of beams waiting to go up
        for (a, b) in [(Vec3::new(x0, 0.0, z0), Vec3::new(x0 + 6.0, 4.2, z0)), (Vec3::new(x0 + 6.0, 0.0, z0), Vec3::new(x0, 4.2, z0))] {
            let mid = (a + b) * 0.5;
            let d = b - a;
            self.t.statics.push(
                DrawItem::new(Shape::Box, mid, Quat::from_rotation_arc(Vec3::Y, d.normalize()), Vec3::new(0.1, d.length(), 0.1), steel).pattern(Pattern::Metal),
            );
        }
        for k in 0..4 {
            self.deco(Vec3::new(cx + 10.0, 0.15 + k as f32 * 0.3, cz + 12.0), Vec3::new(8.0, 0.28, 0.3), steel, Pattern::Metal);
        }
        // the tower crane: a lattice mast, the jib and counter-jib, the cab, a hook on its cable
        let m = Vec3::new(l[2] - 6.0, 0.0, l[1] + 6.0);
        let mast_h = 30.0;
        self.solid(m + Vec3::Y * 0.5, Vec3::new(4.0, 1.0, 4.0), 0.0, rgb(0xa9a49a), Pattern::Concrete, true);
        self.t.solids.push(Solid { center: m + Vec3::Y * (mast_h * 0.5), half: Vec3::new(1.0, mast_h * 0.5, 1.0), yaw: 0.0 });
        let yellow = rgb(0xe8b51a);
        for (dx, dz) in [(-0.9f32, -0.9f32), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
            self.deco(m + Vec3::new(dx, mast_h * 0.5, dz), Vec3::new(0.16, mast_h, 0.16), yellow, Pattern::Metal);
        }
        let mut y = 1.0;
        while y < mast_h - 1.0 {
            for (n, along) in [(Vec3::Z, Vec3::X), (-Vec3::Z, Vec3::X), (Vec3::X, Vec3::Z), (-Vec3::X, Vec3::Z)] {
                let d = along * 1.8 + Vec3::Y * 2.5;
                let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
                self.t.statics.push(
                    DrawItem::new(Shape::Box, m + n * 0.9 + Vec3::Y * (y + 1.25), rot, Vec3::new(0.08, d.length(), 0.08), yellow).pattern(Pattern::Metal),
                );
            }
            y += 2.5;
        }
        let top = m + Vec3::Y * mast_h;
        let jib = Vec3::new(-1.0, 0.0, 0.6).normalize();
        let jrot = Quat::from_rotation_arc(Vec3::X, jib);
        self.t.statics.push(DrawItem::new(Shape::Box, top + jib * 18.0 + Vec3::Y * 0.6, jrot, Vec3::new(38.0, 1.2, 1.2), yellow).pattern(Pattern::Metal));
        self.t.statics.push(DrawItem::new(Shape::Box, top - jib * 6.0 + Vec3::Y * 0.6, jrot, Vec3::new(12.0, 1.0, 1.4), yellow).pattern(Pattern::Metal));
        self.t
            .statics
            .push(DrawItem::new(Shape::Box, top - jib * 10.5 + Vec3::Y * 0.2, jrot, Vec3::new(2.5, 2.0, 2.0), rgb(0x8d8a84)).pattern(Pattern::Concrete));
        self.t
            .statics
            .push(DrawItem::new(Shape::Box, top + Vec3::new(0.0, 3.2, 0.0), Quat::IDENTITY, Vec3::new(0.6, 5.0, 0.6), yellow).pattern(Pattern::Metal));
        self.t.statics.push(DrawItem::new(Shape::Box, top + jib * 1.6 + Vec3::Y * -0.9, jrot, Vec3::new(2.0, 2.0, 1.8), rgb(0xd8d8d4)).pattern(Pattern::Metal));
        self.t.statics.push(DrawItem::new(Shape::Box, top + jib * 2.62 + Vec3::Y * -0.8, jrot, Vec3::new(0.05, 1.3, 1.5), [0.2, 0.25, 0.3, 1.0]).rough(0.05));
        for k in [7.0f32, 36.5] {
            self.t
                .statics
                .push(DrawItem::new(Shape::Box, top + jib * k + Vec3::Y * 1.7, Quat::IDENTITY, Vec3::new(0.12, 1.0, 0.12), rgb(0xff3b2f)).glow(0.8).emit(2.5));
        }
        let hook = top + jib * 22.0;
        let cable = 14.0;
        self.t.statics.push(DrawItem::new(Shape::Box, hook - Vec3::Y * (cable * 0.5), Quat::IDENTITY, Vec3::new(0.04, cable, 0.04), rgb(0x2a2a2a)));
        self.t
            .statics
            .push(DrawItem::new(Shape::Box, hook - Vec3::Y * (cable + 0.3), Quat::IDENTITY, Vec3::new(0.5, 0.6, 0.35), yellow).pattern(Pattern::Metal));
        self.t.statics.push(
            DrawItem::new(Shape::Box, hook - Vec3::Y * (cable + 1.4), Quat::from_rotation_y(0.4), Vec3::new(6.0, 0.35, 0.6), steel).pattern(Pattern::Metal),
        );
        // the fence: galvanised posts and see-through mesh, with the gate open on the street side
        let mesh = [0.62, 0.66, 0.7, 0.28];
        let inset = 1.0;
        let (ax, az, bx2, bz2) = (l[0] + inset, l[1] + inset, l[2] - inset, l[3] - inset);
        let runs = [
            (Vec3::new(ax, 0.0, az), Vec3::new(bx2, 0.0, az)),
            (Vec3::new(bx2, 0.0, az), Vec3::new(bx2, 0.0, bz2)),
            (Vec3::new(ax, 0.0, bz2), Vec3::new(cx - 4.0, 0.0, bz2)),
            (Vec3::new(cx + 4.0, 0.0, bz2), Vec3::new(bx2, 0.0, bz2)),
            (Vec3::new(ax, 0.0, az), Vec3::new(ax, 0.0, bz2)),
        ];
        for (a, b) in runs {
            let len = a.distance(b);
            let d = (b - a) / len;
            let yaw = -d.z.atan2(d.x);
            let mid = (a + b) * 0.5;
            self.solid(mid + Vec3::Y * 0.95, Vec3::new(len, 1.9, 0.04), yaw, mesh, Pattern::Metal, true);
            self.t
                .statics
                .push(DrawItem::new(Shape::Box, mid + Vec3::Y * 1.9, Quat::from_rotation_y(yaw), Vec3::new(len, 0.05, 0.05), galv).pattern(Pattern::Metal));
            let n = (len / 3.0).ceil() as usize;
            for k in 0..=n {
                let p = a + d * (len * k as f32 / n as f32);
                self.t
                    .statics
                    .push(DrawItem::new(Shape::Cylinder, p + Vec3::Y * 1.0, Quat::IDENTITY, Vec3::new(0.07, 2.0, 0.07), galv).pattern(Pattern::Metal));
            }
        }
        // the site office on blocks, a roll-off dumpster, the porta-john, the generator
        let so = Vec3::new(l[0] + 7.0, 0.0, l[3] - 6.0);
        self.solid(so + Vec3::Y * 1.65, Vec3::new(9.0, 2.6, 3.0), 0.0, rgb(0xe8e6e1), Pattern::Siding, true);
        self.t.statics.push(DrawItem::cuboid(so + Vec3::new(1.5, 1.9, -1.52), Vec3::new(1.4, 0.9, 0.04), [0.2, 0.25, 0.3, 1.0]).rough(0.05));
        self.t.statics.push(DrawItem::cuboid(so + Vec3::new(-2.5, 1.4, -1.52), Vec3::new(0.9, 2.0, 0.05), rgb(0x8a8f94)).pattern(Pattern::Metal));
        for k in 0..3 {
            self.solid(
                so + Vec3::new(-2.5, 0.08 + k as f32 * 0.12, -2.1 + k as f32 * 0.0),
                Vec3::new(1.2, 0.12, 0.9 - k as f32 * 0.25),
                0.0,
                rgb(0x8a6a4a),
                Pattern::Planks,
                false,
            );
        }
        self.solid(Vec3::new(l[2] - 6.5, 0.8, l[3] - 5.0), Vec3::new(6.0, 1.6, 2.4), 0.0, rgb(0xc65a1e), Pattern::Metal, true);
        self.solid(Vec3::new(l[0] + 2.5, 1.15, cz + 6.0), Vec3::new(1.2, 2.3, 1.2), 0.0, rgb(0x2f6aa8), Pattern::Plain, true);
        self.solid(Vec3::new(cx + 4.0, 0.6, cz + 8.0), Vec3::new(2.2, 1.2, 1.0), 0.0, rgb(0xd8c020), Pattern::Metal, true);
        // materials to throw around
        for k in 0..6 {
            self.prop(PropKind::Plank, Vec3::new(cx - 6.0, 0.05 + k as f32 * 0.12, cz + 10.0), 0.0);
        }
        for k in 0..4 {
            self.prop(PropKind::Crate, Vec3::new(cx + k as f32 * 0.85, 0.0, cz + 12.5), 0.0);
        }
        self.prop(PropKind::Crate, Vec3::new(cx + 0.4, 0.62, cz + 12.5), 0.4);
        for k in 0..5 {
            self.prop(PropKind::Cone, Vec3::new(cx - 3.0 + k as f32 * 1.5, 0.0, l[3] - 2.0), 0.0);
        }
        self.prop(PropKind::Barrel, Vec3::new(cx + 5.0, 0.0, cz + 10.0), 0.0);
        self.prop(PropKind::Propane, Vec3::new(cx + 5.8, 0.0, cz + 10.6), 0.0);
        self.t.spots.push(Vec3::new(fx - 3.0, 4.7, fz));
        self.t.spots.push(Vec3::new(cx + 2.0, 0.1, cz + 6.0));
        self.t.spots.push(Vec3::new(fx + 9.0, 0.1, fz + 9.5));
    }

    /// Past the edge of town: the railroad along the north side and the grain elevator beside it.
    pub(super) fn outskirts(&mut self) {
        let z = -HALF_Z - 26.0;
        let len = 2.0 * HALF_X + 300.0;
        self.deco(Vec3::new(0.0, 0.0, z), Vec3::new(len, 0.5, 5.0), rgb(0x8a857c), Pattern::Dirt);
        let wood = rgb(0x5a4636);
        let n = (2.0 * HALF_X + 120.0) / 0.62;
        for k in 0..n as usize {
            let x = -HALF_X - 60.0 + k as f32 * 0.62;
            self.deco(Vec3::new(x, 0.3, z), Vec3::new(0.2, 0.14, 2.6), wood, Pattern::Planks);
        }
        for e in [-0.72f32, 0.72] {
            self.t
                .statics
                .push(DrawItem::new(Shape::Box, Vec3::new(0.0, 0.44, z + e), Quat::IDENTITY, Vec3::new(len, 0.15, 0.08), rgb(0x6b625a)).metal(0.7).rough(0.4));
        }
        // a crossing where Main Street's road north would meet the tracks: crossbucks on posts
        let (rx, _) = road_x(2);
        for e in [-1.0f32, 1.0] {
            let p = Vec3::new(rx + e * 6.0, 0.0, z + e * 4.0);
            self.t
                .statics
                .push(DrawItem::new(Shape::Cylinder, p + Vec3::Y * 2.0, Quat::IDENTITY, Vec3::new(0.12, 4.0, 0.12), rgb(0xe8e8e4)).pattern(Pattern::Metal));
            for s in [-1.0f32, 1.0] {
                self.t.statics.push(DrawItem::new(
                    Shape::Box,
                    p + Vec3::Y * 3.6,
                    Quat::from_rotation_z(s * std::f32::consts::FRAC_PI_4),
                    Vec3::new(1.2, 0.22, 0.03),
                    rgb(0xf4f4f0),
                ));
            }
            self.t.statics.push(DrawItem::new(Shape::Box, p + Vec3::Y * 2.7, Quat::IDENTITY, Vec3::new(0.9, 0.3, 0.2), rgb(0x2a2a2a)).pattern(Pattern::Metal));
        }
        self.deco(Vec3::new(rx, 0.0, (z - HALF_Z) * 0.5), Vec3::new(8.0, 0.1, -HALF_Z - z + 8.0), rgb(0x3a3b40), Pattern::Asphalt);
        // the grain elevator: concrete silos in two rows, a headhouse on top, a loading spout over the siding
        let ge = Vec3::new(HALF_X * 0.45, 0.0, z - 16.0);
        let conc = rgb(0xd1ccc0);
        let silo_h = 32.0;
        for i in 0..4 {
            for j in 0..2 {
                let p = ge + Vec3::new(i as f32 * 7.2 - 10.8, silo_h * 0.5, j as f32 * 7.2 - 3.6);
                self.t.statics.push(DrawItem::new(Shape::Cylinder, p, Quat::IDENTITY, Vec3::new(7.4, silo_h, 7.4), conc).pattern(Pattern::Concrete).rough(0.8));
            }
        }
        self.deco(ge + Vec3::new(0.0, silo_h + 0.2, 0.0), Vec3::new(29.0, 0.4, 14.6), conc, Pattern::Concrete);
        self.deco(ge + Vec3::new(-3.6, silo_h + 5.0, 0.0), Vec3::new(8.0, 10.0, 8.0), conc, Pattern::Concrete);
        self.deco(ge + Vec3::new(-3.6, silo_h + 10.3, 0.0), Vec3::new(8.6, 0.6, 8.6), rgb(0x9a958c), Pattern::Concrete);
        for k in 0..3 {
            self.t.statics.push(
                DrawItem::cuboid(ge + Vec3::new(-3.6, silo_h + 2.5 + k as f32 * 3.0, 4.02), Vec3::new(1.2, 1.0, 0.04), [0.15, 0.18, 0.2, 1.0]).rough(0.1),
            );
        }
        self.t.statics.push(
            DrawItem::new(Shape::Box, ge + Vec3::new(-14.5, 6.0, 0.0), Quat::IDENTITY, Vec3::new(6.0, 12.0, 8.0), rgb(0xb8bcc0)).pattern(Pattern::Corrugated),
        );
        self.t.statics.push(
            DrawItem::new(Shape::Cylinder, ge + Vec3::new(-14.5, silo_h * 0.5, 7.0), Quat::IDENTITY, Vec3::new(0.5, silo_h, 0.5), rgb(0x8a8f94))
                .pattern(Pattern::Metal),
        );
        self.t.statics.push(DrawItem::cuboid(ge + Vec3::new(-3.6, silo_h + 10.8, 0.0), Vec3::new(0.3, 0.5, 0.3), rgb(0xff3b2f)).glow(0.8).emit(2.5));
        // a farmstead in the fields to the south-west: a red barn with a gambrel roof and a silo
        let fm = Vec3::new(-HALF_X - 70.0, 0.0, HALF_Z + 60.0);
        let red = rgb(0x9b2f25);
        self.deco(fm + Vec3::Y * 3.0, Vec3::new(12.0, 6.0, 20.0), red, Pattern::Siding);
        let bf = Frame::new(fm, FRAC_PI_2);
        let barn = Gable {
            base_y: 6.0,
            w: 20.0,
            d: 12.0,
            rise: 4.5,
            eave: 0.5,
            rake: 0.3,
            shingles: rgb(0x55524c),
            gable: red,
            gable_pattern: Pattern::Siding,
            trim: rgb(0xf2efe6),
            gutters: false,
            chimney: None,
            dormers: 0,
            mass: 1.0,
        };
        let parts = self.gable(&bf, &barn);
        self.place_roof(parts, None, false);
        self.t.statics.push(
            DrawItem::new(Shape::Box, fm + Vec3::new(0.0, 2.6, -10.02), Quat::IDENTITY, Vec3::new(4.0, 4.6, 0.05), rgb(0xf2efe6)).pattern(Pattern::Planks),
        );
        self.t.statics.push(
            DrawItem::new(Shape::Cylinder, fm + Vec3::new(9.0, 8.0, 4.0), Quat::IDENTITY, Vec3::new(4.0, 16.0, 4.0), rgb(0xb8bcc0))
                .pattern(Pattern::Corrugated),
        );
        self.t
            .statics
            .push(DrawItem::new(Shape::Ball, fm + Vec3::new(9.0, 16.0, 4.0), Quat::IDENTITY, Vec3::new(4.0, 2.4, 4.0), rgb(0x9aa1a6)).pattern(Pattern::Metal));
        for (dx, dz) in [(-14.0f32, -6.0f32), (-15.0, 6.0), (14.0, -12.0)] {
            self.plant(models::OAK, fm.x + dx, fm.z + dz, 1.3);
        }
    }
}
