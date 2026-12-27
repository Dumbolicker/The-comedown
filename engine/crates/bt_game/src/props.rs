//! Props: everything loose in town, from cones to couches to parked cars. Each is one Rapier rigid body (so props
//! stack, topple and collide with rubble) drawn as a few primitives. Masses are typical real-world values.

use bt_engine::physics::{Quat, Vec3};
use bt_engine::render::{DrawItem, Pattern, Shape};

use crate::town::rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    Crate,
    TrashCan,
    Cone,
    Chair,
    Table,
    CoffeeTable,
    Couch,
    Armchair,
    Fridge,
    Tv,
    Grill,
    Gnome,
    Barrel,
    Propane,
    Tire,
    Plank,
    Car,
}

#[derive(Clone, Copy, Debug)]
pub enum Collider {
    Cuboid(Vec3),
    /// Half height, radius.
    Cylinder(f32, f32),
}

/// One visible part, relative to the body's centre.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub shape: Shape,
    pub offset: Vec3,
    pub size: Vec3,
    pub color: [f32; 4],
    pub pattern: Pattern,
    pub glow: f32,
    /// Light it gives off (a headlight, a screen), as a multiple of its colour.
    pub emit: f32,
    /// 0 mirror .. 1 matte, for plain surfaces.
    pub rough: f32,
    pub rot: Quat,
}

fn part(shape: Shape, offset: [f32; 3], size: [f32; 3], color: u32, pattern: Pattern) -> Part {
    Part { shape, offset: Vec3::from(offset), size: Vec3::from(size), color: rgb(color), pattern, glow: 0.0, emit: 0.0, rough: 0.65, rot: Quat::IDENTITY }
}

impl Part {
    /// The part on a body at `pos` turned by `rot`. Its texture is mapped on the part itself, so it moves with it.
    pub fn item(&self, pos: Vec3, rot: Quat) -> DrawItem {
        DrawItem::new(self.shape, pos + rot * self.offset, rot * self.rot, self.size, self.color)
            .glow(self.glow)
            .emit(self.emit)
            .pattern(self.pattern)
            .rough(self.rough)
            .local()
    }
}

pub struct Def {
    pub name: &'static str,
    pub collider: Collider,
    /// kg
    pub mass: f32,
    pub parts: Vec<Part>,
    pub liftable: bool,
    pub explosive: bool,
    pub flammable: bool,
    pub friction: f32,
    pub restitution: f32,
}

impl Def {
    /// Height from the body's centre down to the floor it stands on.
    pub fn half_height(&self) -> f32 {
        match self.collider {
            Collider::Cuboid(h) => h.y,
            Collider::Cylinder(hh, _) => hh,
        }
    }
}

pub fn def(kind: PropKind, variant: u32) -> Def {
    use Pattern::*;
    use Shape::Box as B;
    let wood = 0xa57c4f;
    let d = |name, collider, mass: f32, parts| Def {
        name,
        collider,
        mass,
        parts,
        liftable: mass <= 40.0,
        explosive: false,
        flammable: false,
        friction: 0.7,
        restitution: 0.1,
    };
    match kind {
        PropKind::Crate => Def {
            flammable: true,
            ..d(
                "crate",
                Collider::Cuboid(Vec3::splat(0.3)),
                25.0,
                vec![part(B, [0.0; 3], [0.6, 0.6, 0.6], 0xb88a55, Planks), part(B, [0.0, 0.0, 0.0], [0.64, 0.1, 0.64], 0x8a6238, Planks)],
            )
        },
        PropKind::TrashCan => d(
            "trash can",
            Collider::Cylinder(0.45, 0.28),
            12.0,
            vec![
                part(Shape::Cylinder, [0.0; 3], [0.56, 0.9, 0.56], 0x6f7479, Metal),
                part(Shape::Cylinder, [0.0, 0.47, 0.0], [0.62, 0.06, 0.62], 0x55595e, Metal),
            ],
        ),
        PropKind::Cone => Def {
            restitution: 0.3,
            ..d(
                "traffic cone",
                Collider::Cylinder(0.35, 0.17),
                3.0,
                vec![
                    part(Shape::Cone, [0.0, 0.03, 0.0], [0.34, 0.66, 0.34], 0xff6a13, Plain),
                    part(Shape::Cylinder, [0.0, 0.05, 0.0], [0.24, 0.1, 0.24], 0xf4f4f0, Plain),
                    part(B, [0.0, -0.33, 0.0], [0.42, 0.04, 0.42], 0x1d1d1d, Plain),
                ],
            )
        },
        PropKind::Chair => Def {
            flammable: true,
            ..d(
                "chair",
                Collider::Cuboid(Vec3::new(0.24, 0.45, 0.24)),
                7.0,
                vec![
                    part(B, [0.0, -0.02, 0.0], [0.46, 0.06, 0.46], wood, Planks),
                    part(B, [0.0, 0.25, 0.21], [0.46, 0.5, 0.05], wood, Planks),
                    part(B, [-0.19, -0.25, -0.19], [0.05, 0.42, 0.05], 0x6b4f35, Plain),
                    part(B, [0.19, -0.25, -0.19], [0.05, 0.42, 0.05], 0x6b4f35, Plain),
                    part(B, [-0.19, -0.25, 0.19], [0.05, 0.42, 0.05], 0x6b4f35, Plain),
                    part(B, [0.19, -0.25, 0.19], [0.05, 0.42, 0.05], 0x6b4f35, Plain),
                ],
            )
        },
        PropKind::Table => Def {
            flammable: true,
            ..d(
                "table",
                Collider::Cuboid(Vec3::new(0.6, 0.38, 0.45)),
                20.0,
                vec![
                    part(B, [0.0, 0.35, 0.0], [1.2, 0.06, 0.9], wood, Planks),
                    part(B, [-0.52, -0.04, -0.38], [0.07, 0.72, 0.07], 0x6b4f35, Plain),
                    part(B, [0.52, -0.04, -0.38], [0.07, 0.72, 0.07], 0x6b4f35, Plain),
                    part(B, [-0.52, -0.04, 0.38], [0.07, 0.72, 0.07], 0x6b4f35, Plain),
                    part(B, [0.52, -0.04, 0.38], [0.07, 0.72, 0.07], 0x6b4f35, Plain),
                ],
            )
        },
        PropKind::CoffeeTable => Def {
            flammable: true,
            ..d(
                "coffee table",
                Collider::Cuboid(Vec3::new(0.5, 0.21, 0.3)),
                12.0,
                vec![part(B, [0.0, 0.17, 0.0], [1.0, 0.07, 0.6], 0x7a5a3c, Planks), part(B, [0.0, -0.05, 0.0], [0.9, 0.32, 0.5], 0x5e4430, Planks)],
            )
        },
        PropKind::Couch => {
            let fabric = [0x6b7f99, 0x8a5a4a, 0x5d7254, 0x9a8a72][variant as usize % 4];
            Def {
                flammable: true,
                ..d(
                    "couch",
                    Collider::Cuboid(Vec3::new(1.0, 0.42, 0.45)),
                    60.0,
                    vec![
                        part(B, [0.0, -0.17, 0.0], [2.0, 0.42, 0.9], fabric, Plain),
                        part(B, [0.0, 0.2, 0.33], [2.0, 0.45, 0.24], fabric, Plain),
                        part(B, [-0.92, 0.02, 0.0], [0.22, 0.38, 0.9], fabric, Plain),
                        part(B, [0.92, 0.02, 0.0], [0.22, 0.38, 0.9], fabric, Plain),
                        part(B, [-0.42, 0.08, -0.06], [0.78, 0.14, 0.7], fabric + 0x101010, Plain),
                        part(B, [0.42, 0.08, -0.06], [0.78, 0.14, 0.7], fabric + 0x101010, Plain),
                    ],
                )
            }
        }
        PropKind::Armchair => {
            let fabric = [0x9a6b52, 0x5f6f8a, 0x7a8a5a][variant as usize % 3];
            Def {
                flammable: true,
                ..d(
                    "armchair",
                    Collider::Cuboid(Vec3::new(0.45, 0.42, 0.42)),
                    30.0,
                    vec![
                        part(B, [0.0, -0.17, 0.0], [0.9, 0.42, 0.84], fabric, Plain),
                        part(B, [0.0, 0.2, 0.31], [0.9, 0.45, 0.22], fabric, Plain),
                        part(B, [-0.38, 0.02, 0.0], [0.16, 0.36, 0.84], fabric, Plain),
                        part(B, [0.38, 0.02, 0.0], [0.16, 0.36, 0.84], fabric, Plain),
                    ],
                )
            }
        }
        PropKind::Fridge => d(
            "fridge",
            Collider::Cuboid(Vec3::new(0.38, 0.9, 0.36)),
            70.0,
            vec![
                part(B, [0.0; 3], [0.76, 1.8, 0.72], 0xeceeee, Metal),
                part(B, [0.28, 0.25, -0.37], [0.04, 0.5, 0.04], 0x9a9ea2, Metal),
                part(B, [0.0, 0.35, -0.365], [0.74, 0.01, 0.01], 0xbfc3c6, Plain),
            ],
        ),
        PropKind::Tv => {
            let mut screen = part(B, [0.0, 0.18, -0.02], [0.92, 0.52, 0.04], 0x1a2a3a, Plain);
            screen.glow = 0.25;
            screen.emit = 0.6;
            screen.rough = 0.08;
            d(
                "TV",
                Collider::Cuboid(Vec3::new(0.5, 0.45, 0.2)),
                15.0,
                vec![part(B, [0.0, -0.25, 0.0], [1.0, 0.4, 0.4], 0x4a3b2e, Planks), part(B, [0.0, 0.18, 0.02], [1.0, 0.6, 0.08], 0x1c1c1e, Plain), screen],
            )
        }
        PropKind::Grill => d(
            "grill",
            Collider::Cylinder(0.45, 0.3),
            18.0,
            vec![
                part(Shape::Ball, [0.0, 0.18, 0.0], [0.6, 0.5, 0.6], 0x1f1f22, Metal),
                part(Shape::Cylinder, [0.0, -0.18, 0.0], [0.08, 0.55, 0.08], 0x3a3a3e, Metal),
                part(B, [0.0, -0.43, 0.0], [0.5, 0.04, 0.5], 0x3a3a3e, Metal),
            ],
        ),
        PropKind::Gnome => d(
            "garden gnome",
            Collider::Cuboid(Vec3::new(0.12, 0.25, 0.12)),
            4.0,
            vec![
                part(Shape::Cylinder, [0.0, -0.1, 0.0], [0.22, 0.3, 0.22], 0x3d6fb0, Plain),
                part(Shape::Ball, [0.0, 0.08, 0.0], [0.16, 0.16, 0.16], 0xf0c8a0, Plain),
                part(Shape::Cone, [0.0, 0.2, 0.0], [0.17, 0.22, 0.17], 0xd23b2f, Plain),
                part(Shape::Cone, [0.0, 0.02, -0.06], [0.12, 0.12, 0.06], 0xf4f4f0, Plain),
            ],
        ),
        PropKind::Barrel => Def {
            flammable: true,
            ..d(
                "oil drum",
                Collider::Cylinder(0.44, 0.29),
                30.0,
                vec![
                    part(Shape::Cylinder, [0.0; 3], [0.58, 0.88, 0.58], [0x2f5d8a, 0x8a2f2f, 0x2f6b45][variant as usize % 3], Metal),
                    part(Shape::Cylinder, [0.0, 0.2, 0.0], [0.6, 0.04, 0.6], 0x222222, Metal),
                    part(Shape::Cylinder, [0.0, -0.2, 0.0], [0.6, 0.04, 0.6], 0x222222, Metal),
                ],
            )
        },
        PropKind::Propane => Def {
            explosive: true,
            ..d(
                "propane tank",
                Collider::Cylinder(0.4, 0.17),
                17.0,
                vec![
                    part(Shape::Capsule { half_height: 0.24, radius: 0.16 }, [0.0, -0.02, 0.0], [1.0, 1.0, 1.0], 0xf2f2ee, Plain),
                    part(Shape::Cylinder, [0.0, 0.36, 0.0], [0.14, 0.1, 0.14], 0x9a9ea2, Metal),
                    part(B, [0.0, 0.0, -0.165], [0.16, 0.12, 0.01], 0xd23b2f, Plain),
                ],
            )
        },
        PropKind::Tire => Def {
            restitution: 0.45,
            ..d(
                "tire",
                Collider::Cylinder(0.12, 0.34),
                9.0,
                vec![
                    part(Shape::Cylinder, [0.0; 3], [0.68, 0.24, 0.68], 0x1b1b1d, Plain),
                    part(Shape::Cylinder, [0.0; 3], [0.36, 0.25, 0.36], 0x6a6d70, Metal),
                ],
            )
        },
        PropKind::Plank => Def {
            flammable: true,
            ..d("plank", Collider::Cuboid(Vec3::new(1.2, 0.04, 0.12)), 6.0, vec![part(B, [0.0; 3], [2.4, 0.08, 0.24], 0xc9a46b, Planks)])
        },
        PropKind::Car => {
            let paints = [0xb3302b, 0x2b5fb3, 0xe8e6e1, 0x2d2f33, 0x7a8a5a, 0xd9a43b, 0x8a8f97];
            let paint = paints[variant as usize % paints.len()];
            let mut parts = vec![
                part(B, [0.0, -0.1, 0.0], [4.4, 0.7, 1.8], paint, Plain),
                part(B, [-0.2, 0.45, 0.0], [2.4, 0.6, 1.66], paint, Plain),
                part(B, [-0.2, 0.47, 0.0], [2.2, 0.5, 1.7], 0x2a3440, Plain),
                part(B, [2.2, -0.05, 0.0], [0.04, 0.16, 1.4], 0xfff3cf, Plain),
            ];
            // clear-coated paint and glass are glossy; the headlights glow
            for p in &mut parts[..2] {
                p.rough = 0.22;
            }
            parts[2].rough = 0.05;
            parts[3].glow = 0.5;
            parts[3].emit = 1.6;
            for (x, z) in [(-1.4, -0.85), (1.4, -0.85), (-1.4, 0.85), (1.4, 0.85)] {
                let mut w = part(Shape::Cylinder, [x, -0.42, z], [0.66, 0.24, 0.66], 0x161616, Plain);
                w.rough = 0.9;
                w.rot = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
                parts.push(w);
            }
            Def { friction: 0.9, ..d("car", Collider::Cuboid(Vec3::new(2.2, 0.55, 0.92)), 1200.0, parts) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masses_and_flags_make_sense() {
        for k in [
            PropKind::Crate,
            PropKind::TrashCan,
            PropKind::Cone,
            PropKind::Chair,
            PropKind::Table,
            PropKind::Couch,
            PropKind::Fridge,
            PropKind::Propane,
            PropKind::Car,
            PropKind::Plank,
        ] {
            let d = def(k, 0);
            assert!(!d.parts.is_empty(), "{} has no parts", d.name);
            assert!(d.mass > 0.0);
            assert_eq!(d.liftable, d.mass <= 40.0);
        }
        assert!(def(PropKind::Propane, 0).explosive);
        assert!(!def(PropKind::Car, 0).liftable);
        assert!(def(PropKind::Couch, 0).flammable);
    }
}
