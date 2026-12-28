//! The live town: Rapier bodies for the scenery, the props and the breakable structures; doors that open for
//! whoever walks up; fire that spreads through wood; propane explosions; rubble with a cap; particles.
//! Everything that happens lands in `events` for the run rules and the sound.

use std::collections::{HashMap, HashSet, VecDeque};

use bt_engine::destruct::{Material, Report, State, Wall};
use bt_engine::nav::NavGrid;
use bt_engine::physics::{ColliderHandle, DT, Physics, Quat, RigidBodyHandle, Vec3};
use bt_engine::render::{DrawItem, Pattern, PointLight, Shape};
use bt_engine::rng::Rng;
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::prelude::*;

use crate::props::{self, Collider as PropCollider, Def, PropKind};
use crate::town::{self, Door, GLASS_TINT, Load, StructKind, Town, rgb};

pub const G_WORLD: Group = Group::GROUP_1;
pub const G_PROP: Group = Group::GROUP_2;
pub const G_PEOPLE: Group = Group::GROUP_3;
pub const G_PLAYER: Group = Group::GROUP_4;
pub const G_RAGDOLL: Group = Group::GROUP_5;

pub fn groups(member: Group, filter: Group) -> InteractionGroups {
    InteractionGroups::new(member, filter, InteractionTestMode::And)
}

/// Rubble kept at once; the oldest pieces go first.
/// How strong a condemned structure's panels are next to sound ones.
pub const CONDEMNED_STRENGTH: f32 = 0.2;
/// Blast energy on walls at 1 m from a power-1 explosion (a small propane tank), joules; it falls off with the square
/// of the distance.
pub const BLAST_J: f32 = 9_000.0;
/// The share of a fireball puff's life it spends burning (yellow to deep red) before it fades into soot.
pub const FIREBALL_HOT: f32 = 0.75;
pub const DEBRIS_CAP: usize = 260;
/// Particles kept at once.
pub const PARTICLE_CAP: usize = 700;
/// Things farther than this from the camera aren't drawn (the fog has hidden them).
pub const DRAW_DISTANCE: f32 = 125.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Prop(usize),
    /// Structure and wall.
    Panel(usize, usize),
    Load(usize),
    Door(usize),
    Person(usize),
    Player,
}

pub struct Prop {
    pub kind: PropKind,
    pub def: usize,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    /// Seconds of burning left (0: not burning).
    pub fire: f32,
    pub burnt: bool,
    /// Propane: seconds to the boom once lit (0: not lit).
    pub fuse: f32,
    pub gone: bool,
    pub hit_cooldown: f32,
    /// Moved by something since the run began.
    pub disturbed: bool,
    pub held: bool,
    /// Where the player threw it from, while it's still flying.
    pub thrown_from: Option<Vec3>,
    pub flipped: bool,
    /// Nav-grid cells this prop blocks while it rests (cars only): people route round a parked or wrecked car.
    pub nav_cells: Vec<u32>,
}

pub struct WallRt {
    pub wall: Wall,
    /// What the wall was built from: its trim is drawn on each panel at the panel's pose.
    pub spec: town::WallSpec,
    pub color: [f32; 4],
    pub pattern: Pattern,
    /// Per panel: seconds of burning left (> 0), burnt out (< 0) or not burning (0).
    pub fire: Vec<f32>,
}

pub struct LoadRt {
    pub spec: Load,
    pub body: RigidBodyHandle,
    pub falling: bool,
    pub landed: bool,
    pub fell_from: f32,
}

pub struct Structure {
    pub kind: StructKind,
    pub name: String,
    pub condemned: bool,
    pub walls: Vec<WallRt>,
    pub load: Option<LoadRt>,
    pub interior: Option<usize>,
    pub center: Vec3,
    pub collapsed: bool,
}

pub struct DoorRt {
    pub spec: Door,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    /// 0 closed .. 1.45 rad open.
    pub angle: f32,
    pub hold: f32,
    pub broken: bool,
}

pub struct Debris {
    pub body: RigidBodyHandle,
    pub half: Vec3,
    pub color: [f32; 4],
    pub pattern: Pattern,
    pub born: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PKind {
    Dust,
    Smoke,
    Flame,
    /// The white-hot first instant of an explosion.
    Flash,
    /// A puff of an explosion's fireball: flies out, slows, rises, cools from yellow-white through orange to soot.
    Fireball,
    /// Black smoke that rises out of a fireball once it cools.
    Soot,
    Spark,
    Shard,
    Water,
    Confetti,
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub color: [f32; 4],
    pub kind: PKind,
}

/// Something that happened this tick, for scoring, heat and sound.
#[derive(Clone, Debug)]
pub enum Ev {
    Smash { pos: Vec3, glass: bool, structure: usize },
    Wreck { pos: Vec3, prop: usize, energy: f32 },
    Clatter { pos: Vec3, energy: f32, metal: bool },
    Collapse { pos: Vec3, structure: usize, kind: StructKind },
    Crash { pos: Vec3, energy: f32 },
    Boom { pos: Vec3 },
    Ignite { pos: Vec3 },
    DoorBreak { pos: Vec3 },
    CarFlip { pos: Vec3, prop: usize },
    Landed { prop: usize, from: Vec3, at: Vec3 },
}

/// A body (a person or the player) hit by something heavy enough to matter.
#[derive(Clone, Copy, Debug)]
pub struct BodyHit {
    pub who: Owner,
    pub prop: Option<usize>,
    /// Velocity of whatever hit them.
    pub vel: Vec3,
    pub impulse: f32,
    pub pos: Vec3,
    /// The body that did it (rubble, a ragdoll, a door), when it wasn't a prop.
    pub by_body: Option<RigidBodyHandle>,
}

/// Fire attached to something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Burn {
    Prop(usize),
    Panel(usize, usize, usize),
}

pub struct World {
    pub physics: Physics,
    pub town: Town,
    pub nav: NavGrid,
    pub props: Vec<Prop>,
    pub defs: Vec<Def>,
    pub structures: Vec<Structure>,
    pub doors: Vec<DoorRt>,
    pub debris: VecDeque<Debris>,
    pub particles: Vec<Particle>,
    pub burns: Vec<Burn>,
    pub events: Vec<Ev>,
    pub body_hits: Vec<BodyHit>,
    /// Explosions this tick: centre, radius, power.
    pub blasts: Vec<(Vec3, f32, f32)>,
    pub owners: HashMap<ColliderHandle, Owner>,
    /// Roofs that belong to condemned structures (drawn from their falling bodies instead).
    condemned_interiors: HashSet<usize>,
    pub rng: Rng,
    pub time: f32,
    nav_tick: u32,
    spread_t: f32,
    /// Rigid bodies whose hits never damage condemned walls (the player's own body and flop).
    pub wall_immune: HashSet<RigidBodyHandle>,
    /// The player plows through walls (JUGGERNAUT).
    pub stats: WorldStats,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WorldStats {
    pub panels_broken: u32,
    pub windows: u32,
    pub booms: u32,
    pub ignitions: u32,
    pub collapses: u32,
}

fn metal(kind: PropKind) -> bool {
    matches!(kind, PropKind::TrashCan | PropKind::Fridge | PropKind::Grill | PropKind::Barrel | PropKind::Propane | PropKind::Car)
}

fn darker(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

/// A see-through puff with a soft edge, for smoke and fire. One blended ball (drawn both faces, unculled) goes
/// from clear to its full opacity right at its outline, so a cloud of them reads as glass marbles; this draws a
/// dense core and three wider, fainter shells instead. Each layer's alpha is `1 - (1 - a)^w` with the weights summing
/// to 1, so the middle is exactly as opaque as one ball of alpha `a` while the rim fades to about a seventh of it.
/// `seed` (any number that differs per puff) turns and squashes each one a little, so no two are perfect spheres.
/// `glow` above 0.5 also gives off light (the hot part of a fireball), so it blooms.
fn soft_puff(items: &mut Vec<DrawItem>, pos: Vec3, size: f32, squash: f32, color: [f32; 4], glow: f32, seed: f32) {
    let emit = ((glow - 0.5) * 5.0).max(0.0);
    if color[3] <= 0.004 || size <= 0.0 {
        return;
    }
    let rot = Quat::from_rotation_y(seed * 37.0) * Quat::from_rotation_x((seed * 11.0).sin() * 0.3);
    let base = Vec3::new(1.0 + 0.12 * (seed * 13.0).sin(), squash, 1.0 - 0.1 * (seed * 7.0).cos()) * (size * 0.92);
    let clear = 1.0 - color[3].min(0.999);
    for (k, w) in [(0.5, 0.36), (0.72, 0.28), (0.94, 0.21), (1.15, 0.15)] {
        let a = 1.0 - clear.powf(w);
        items.push(DrawItem::new(Shape::Ball, pos, rot, base * k, [color[0], color[1], color[2], a]).glow(glow).emit(emit).rough(1.0));
    }
}

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

impl World {
    pub fn new(seed: u64) -> Self {
        let town = town::build(seed);
        let mut physics = Physics::new();
        physics.add_ground(town::HALF + 80.0);
        // invisible edges of the world, tall enough to stop a flyer
        let edge = town::HALF + 12.0;
        for (c, h) in [
            (Vec3::new(0.0, 40.0, edge + 1.0), Vec3::new(edge + 2.0, 40.0, 1.0)),
            (Vec3::new(0.0, 40.0, -edge - 1.0), Vec3::new(edge + 2.0, 40.0, 1.0)),
            (Vec3::new(edge + 1.0, 40.0, 0.0), Vec3::new(1.0, 40.0, edge + 2.0)),
            (Vec3::new(-edge - 1.0, 40.0, 0.0), Vec3::new(1.0, 40.0, edge + 2.0)),
        ] {
            physics.add_static_box(c, h, Quat::IDENTITY);
        }
        for s in &town.solids {
            physics.add_static_box(s.center, s.half, Quat::from_rotation_y(s.yaw));
        }
        for c in &town.columns {
            physics.add_static_cylinder(c.center, c.half_h, c.r);
        }
        for h in &town.hulls {
            if let Some(b) = ColliderBuilder::convex_hull(h) {
                physics.world.insert_collider(b.friction(0.8), None);
            }
        }
        let mut owners = HashMap::new();

        // props
        let mut defs: Vec<Def> = Vec::new();
        let mut def_index: HashMap<(PropKind, u32), usize> = HashMap::new();
        let mut props_rt = Vec::with_capacity(town.props.len());
        for (i, spec) in town.props.iter().enumerate() {
            let variant = (i as u32).wrapping_mul(2654435761) >> 30;
            let di = *def_index.entry((spec.kind, variant)).or_insert_with(|| {
                defs.push(props::def(spec.kind, variant));
                defs.len() - 1
            });
            let d = &defs[di];
            let shape = match d.collider {
                PropCollider::Cuboid(h) => ColliderBuilder::cuboid(h.x, h.y, h.z),
                PropCollider::Cylinder(hh, r) => ColliderBuilder::cylinder(hh, r),
            };
            let col = shape
                .mass(d.mass)
                .friction(d.friction)
                .restitution(d.restitution)
                .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
                .contact_force_event_threshold(d.mass * 30.0)
                .collision_groups(groups(G_PROP, Group::ALL));
            let pos = Vec3::new(spec.pos.x, spec.pos.y.max(0.0) + d.half_height() + 0.005, spec.pos.z);
            let body = RigidBodyBuilder::dynamic()
                .pose(Pose::from_parts(pos, Quat::from_rotation_y(spec.yaw)))
                .ccd_enabled(d.mass < 40.0)
                .linear_damping(0.04)
                .angular_damping(0.25);
            let (b, c) = physics.world.insert(body, col);
            owners.insert(c, Owner::Prop(props_rt.len()));
            props_rt.push(Prop {
                kind: spec.kind,
                def: di,
                body: b,
                collider: c,
                fire: 0.0,
                burnt: false,
                fuse: 0.0,
                gone: false,
                hit_cooldown: 0.0,
                disturbed: false,
                held: false,
                thrown_from: None,
                flipped: false,
                nav_cells: Vec::new(),
            });
        }

        // breakable structures
        let mut structures = Vec::new();
        let mut condemned_interiors = HashSet::new();
        for (si, spec) in town.structures.iter().enumerate() {
            let mut walls = Vec::new();
            for (wi, ws) in spec.walls.iter().enumerate() {
                let mut wall = Wall::build(&mut physics, ws.start, ws.yaw, ws.cols, ws.rows, ws.panel, ws.thickness, |c, r| ws.mat(c, r));
                if spec.condemned {
                    // condemned means rotten: water-damaged studs and loose mortar give way at under a third of the
                    // fifth of the sound strength: 180 J per m² of wood, about a hard kick (a thrown 10-30 kg prop carries up to
                    // 450 J; sound wood takes 900 J per m²)
                    for p in wall.panels.iter_mut() {
                        if p.material.name != "glass" {
                            p.strength *= CONDEMNED_STRENGTH;
                        }
                    }
                }
                for p in &wall.panels {
                    owners.insert(p.collider, Owner::Panel(si, wi));
                }
                let n = wall.panels.len();
                walls.push(WallRt { wall, spec: ws.clone(), color: ws.color, pattern: ws.pattern, fire: vec![0.0; n] });
            }
            let load = spec.load.map(|l| {
                let collider = match l.shape {
                    Shape::Cylinder => ColliderBuilder::cylinder(l.size.y * 0.5, l.size.x * 0.5),
                    Shape::Wedge => {
                        let s = l.size * 0.5;
                        let pts = [
                            Vec3::new(-s.x, -s.y, -s.z),
                            Vec3::new(s.x, -s.y, -s.z),
                            Vec3::new(0.0, s.y, -s.z),
                            Vec3::new(-s.x, -s.y, s.z),
                            Vec3::new(s.x, -s.y, s.z),
                            Vec3::new(0.0, s.y, s.z),
                        ];
                        ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| ColliderBuilder::cuboid(s.x, s.y, s.z))
                    }
                    _ => ColliderBuilder::cuboid(l.size.x * 0.5, l.size.y * 0.5, l.size.z * 0.5),
                };
                let body = RigidBodyBuilder::fixed().pose(Pose::from_parts(l.center, l.rotation)).ccd_enabled(true);
                let (b, c) = physics.world.insert(
                    body,
                    collider.mass(l.mass).friction(0.7).active_events(ActiveEvents::CONTACT_FORCE_EVENTS).contact_force_event_threshold(l.mass * 20.0),
                );
                owners.insert(c, Owner::Load(si));
                LoadRt { spec: l, body: b, falling: false, landed: false, fell_from: l.center.y }
            });
            if let Some(i) = spec.interior {
                condemned_interiors.insert(i);
            }
            structures.push(Structure {
                kind: spec.kind,
                name: spec.name.clone(),
                condemned: spec.condemned,
                walls,
                load,
                interior: spec.interior,
                center: spec.center,
                collapsed: false,
            });
        }

        // doors
        let mut doors = Vec::new();
        for (di, d) in town.doors.iter().enumerate() {
            let body = RigidBodyBuilder::kinematic_position_based().pose(Pose::from_parts(d.hinge, Quat::from_rotation_y(d.yaw)));
            let col = ColliderBuilder::cuboid(d.width * 0.5, d.height * 0.5, 0.03)
                .translation(Vec3::new(d.width * 0.5, d.height * 0.5, 0.0))
                .friction(0.5)
                .mass(if d.glass { 25.0 } else { 18.0 })
                .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
                .contact_force_event_threshold(200.0);
            let (b, c) = physics.world.insert(body, col);
            owners.insert(c, Owner::Door(di));
            doors.push(DoorRt { spec: *d, body: b, collider: c, angle: 0.0, hold: 0.0, broken: false });
        }

        // the walking grid: buildings and big scenery block it, doorways are cut back open
        let e = town::HALF + 6.0;
        let mut nav = NavGrid::new(-e, -e, e, e, 0.5);
        for r in &town.nav_blocks {
            nav.block_rect(r[0], r[1], r[2], r[3], 0.3);
        }
        for st in &structures {
            for w in &st.walls {
                for p in &w.wall.panels {
                    let a = (p.rotation * Vec3::new(p.half.x, 0.0, 0.0)).abs() + (p.rotation * Vec3::new(0.0, 0.0, p.half.z)).abs();
                    nav.block_rect(p.center.x - a.x, p.center.z - a.z, p.center.x + a.x, p.center.z + a.z, 0.3);
                }
            }
        }
        // keep routes 0.2 m off each jamb; 0.75 m across the wall opens every row the inflated wall blocked
        for d in &town.nav_doors {
            nav.clear_doorway((d.mid.x, d.mid.z), (d.along.x, d.along.z), (d.half_w - 0.2).max(0.3), 0.75);
        }

        let mut w = World {
            physics,
            town,
            nav,
            props: props_rt,
            defs,
            structures,
            doors,
            debris: VecDeque::new(),
            particles: Vec::new(),
            burns: Vec::new(),
            events: Vec::new(),
            body_hits: Vec::new(),
            blasts: Vec::new(),
            owners,
            condemned_interiors,
            rng: Rng::new(seed ^ 0x5eed),
            time: 0.0,
            nav_tick: 0,
            spread_t: 0.0,
            wall_immune: HashSet::new(),
            stats: WorldStats::default(),
        };
        // let everything settle onto the ground, then forget what that stirred up
        for _ in 0..45 {
            w.physics.step();
        }
        for p in &w.props {
            w.physics.world.bodies[p.body].sleep();
        }
        w.events.clear();
        w
    }

    pub fn def_of(&self, prop: usize) -> &Def {
        &self.defs[self.props[prop].def]
    }

    /// Registers a collider so hits on it are reported (people and the player).
    pub fn own(&mut self, c: ColliderHandle, o: Owner) {
        self.owners.insert(c, o);
    }

    pub fn disown(&mut self, c: ColliderHandle) {
        self.owners.remove(&c);
    }

    /// Height of the ground or floor under (x, z), searching down from `from_y`.
    pub fn ground_y(&self, x: f32, z: f32, from_y: f32) -> f32 {
        let ray = Ray::new(Vec3::new(x, from_y, z), Vec3::NEG_Y);
        match self.physics.world.cast_ray(&ray, from_y + 5.0, true, QueryFilter::only_fixed()) {
            Some((_, toi)) => from_y - toi,
            None => 0.0,
        }
    }

    /// Whether nothing solid and fixed stands between `a` and `b`.
    pub fn clear_line(&self, a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        let len = d.length();
        if len < 0.01 {
            return true;
        }
        let ray = Ray::new(a, d / len);
        self.physics.world.cast_ray(&ray, len, true, QueryFilter::only_fixed()).is_none()
    }

    /// Whether a ball of radius `r` at `p` overlaps anything fixed (a wall, a floor, a roof).
    pub fn solid_at(&self, p: Vec3, r: f32) -> bool {
        self.physics.world.intersect_shape(Pose::from_parts(p, Quat::IDENTITY), &Ball::new(r), QueryFilter::only_fixed()).next().is_some()
    }

    /// How hard a blast at `at` (reach `radius`, strength `power`) throws someone whose chest is at `chest`, or `None`
    /// out of reach. A wall in between halves both the reach and the push: the wave still bends round it, weaker.
    pub fn blast_push(&self, at: Vec3, radius: f32, power: f32, chest: Vec3) -> Option<Vec3> {
        let d = chest.distance(at);
        if d >= radius {
            return None;
        }
        let covered = !self.clear_line(at + Vec3::Y * 0.3, chest);
        let (reach, k) = if covered { (radius * 0.5, 0.5) } else { (radius, 1.0) };
        if d >= reach {
            return None;
        }
        let dir = ((chest - at).normalize_or_zero() + Vec3::Y * 0.6).normalize_or_zero();
        Some(dir * (24.0 * power / (1.0 + d * d * 0.25)).clamp(4.0, 18.0) * k)
    }

    /// The first fixed or dynamic thing along a ray (for the camera and aiming), ignoring people and the player.
    pub fn ray(&self, from: Vec3, dir: Vec3, max: f32, exclude: Option<RigidBodyHandle>) -> Option<(f32, Option<Owner>)> {
        let ray = Ray::new(from, dir);
        let mut filter = QueryFilter::default().groups(groups(G_PLAYER, G_WORLD | G_PROP));
        if let Some(b) = exclude {
            filter = filter.exclude_rigid_body(b);
        }
        self.physics.world.cast_ray(&ray, max, true, filter).map(|(c, t)| (t, self.owners.get(&c).copied()))
    }

    /// Sweeps a ball of radius `r` from `from` along the unit vector `dir`, up to `max`: how far its centre gets before
    /// it touches a wall or a prop (people and the player don't count). For the camera.
    pub fn sphere_cast(&self, from: Vec3, dir: Vec3, max: f32, r: f32, exclude: Option<RigidBodyHandle>) -> Option<f32> {
        let mut filter = QueryFilter::default().groups(groups(G_PLAYER, G_WORLD | G_PROP));
        if let Some(b) = exclude {
            filter = filter.exclude_rigid_body(b);
        }
        let opts =
            ShapeCastOptions { max_time_of_impact: max, target_distance: 0.0, stop_at_penetration: false, compute_impact_geometry_on_penetration: false };
        self.physics.world.cast_shape(&Pose::from_parts(from, Quat::IDENTITY), dir, &Ball::new(r), opts, filter).map(|(_, hit)| hit.time_of_impact)
    }

    /// Starts a game tick: clears last tick's events, hits and blasts, before the player or anyone can add this
    /// tick's.
    pub fn begin_tick(&mut self) {
        self.events.clear();
        self.body_hits.clear();
        self.blasts.clear();
    }

    /// One fixed tick. `world_scale` slows or speeds the world (slow motion, time-lapse).
    /// `movers` are positions of everyone who can open doors.
    pub fn step(&mut self, world_scale: f32, movers: &[Vec3]) {
        let dt = DT * world_scale;
        self.time += dt;
        if world_scale > 1.5 {
            let n = world_scale.ceil() as usize;
            for _ in 0..n {
                self.physics.step_dt(dt / n as f32);
                self.after_physics(dt / n as f32);
            }
        } else {
            self.physics.step_dt(dt);
            self.after_physics(dt);
        }
        self.update_doors(dt, movers);
        self.update_nav_obstacles();
        self.update_loads();
        self.update_fire(dt);
        self.update_particles(dt);
        self.cap_debris();
    }

    /// Cars that have come to rest are stamped into the nav grid, so people route round them (the grid is built
    /// from the fixed town, and a person's controller can't push a 1.2 t car); one that's moving again is lifted.
    /// Resting is "barely moving", not the physics engine's sleep: people pressing on a car keep it awake.
    /// Four times a second is plenty.
    fn update_nav_obstacles(&mut self) {
        self.nav_tick = self.nav_tick.wrapping_add(1);
        if !self.nav_tick.is_multiple_of(15) {
            return;
        }
        for i in 0..self.props.len() {
            let p = &self.props[i];
            let d = &self.defs[p.def];
            if d.mass < 300.0 {
                continue;
            }
            let stamped = !p.nav_cells.is_empty();
            // stamp under 0.2 m/s, lift over 0.6 m/s (so a car rocking on its springs doesn't flicker)
            let resting = !p.gone
                && !p.held
                && self.physics.world.bodies.get(p.body).is_some_and(|b| {
                    let (v, w) = (b.linvel().length(), b.angvel().length());
                    if stamped { v < 0.6 && w < 0.8 } else { v < 0.2 && w < 0.3 }
                });
            if resting == stamped {
                continue;
            }
            if resting {
                // the footprint on the ground of the turned box: its own x axis laid flat, and the box's corners
                // measured along that and across it (so a car on its side or roof stamps what it really covers)
                let (pos, rot) = self.physics.pose(p.body);
                let h = match d.collider {
                    crate::props::Collider::Cuboid(h) => h,
                    crate::props::Collider::Cylinder(hh, r) => Vec3::new(r, hh, r),
                };
                let ax = rot * Vec3::X;
                let ax = Vec3::new(ax.x, 0.0, ax.z).normalize_or(Vec3::X);
                let az = Vec3::new(-ax.z, 0.0, ax.x);
                let (mut hu, mut hv) = (0.0f32, 0.0f32);
                for k in 0..8 {
                    let corner =
                        rot * (h * Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 }));
                    hu = hu.max(corner.dot(ax).abs());
                    hv = hv.max(corner.dot(az).abs());
                }
                let yaw = (-ax.z).atan2(ax.x);
                self.props[i].nav_cells = self.nav.stamp_obstacle((pos.x, pos.z), (hu, hv), yaw, 0.3);
            } else {
                let cells = std::mem::take(&mut self.props[i].nav_cells);
                self.nav.lift_obstacle(&cells);
            }
        }
    }

    fn after_physics(&mut self, dt: f32) {
        let impacts = std::mem::take(&mut self.physics.impacts);
        let mut broke: Vec<(usize, usize)> = Vec::new();
        for imp in &impacts {
            for (mine, other) in [(imp.collider1, imp.collider2), (imp.collider2, imp.collider1)] {
                let Some(owner) = self.owners.get(&mine).copied() else { continue };
                let other_body = self.physics.body_of(other);
                let other_owner = self.owners.get(&other).copied();
                match owner {
                    Owner::Panel(si, wi) => {
                        let Some(ob) = other_body else { continue };
                        if self.wall_immune.contains(&ob) {
                            continue;
                        }
                        let b = &self.physics.world.bodies[ob];
                        if !b.is_dynamic() {
                            continue;
                        }
                        let dir = self.physics.pre_velocity(ob).normalize_or_zero();
                        let energy = self.physics.hit_energy(ob, self.physics.body_of(mine), imp.impulse);
                        let w = &mut self.structures[si].walls[wi].wall;
                        if let Some(pi) = w.panel_of(mine) {
                            let need = (w.panels[pi].strength - w.panels[pi].damage).max(0.0);
                            let r = w.damage(&mut self.physics, pi, energy, dir);
                            if !r.broken.is_empty() {
                                broke.push((si, wi));
                                // it goes through the hole it made, slowed by what breaking it cost
                                self.physics.punch_through(ob, need.min(energy));
                            }
                            self.absorb(si, wi, r);
                        }
                    }
                    Owner::Prop(pi) => {
                        let p = &self.props[pi];
                        if p.gone {
                            continue;
                        }
                        let m = self.physics.mass(p.body).max(0.1);
                        let energy = self.physics.hit_energy(p.body, other_body, imp.impulse);
                        // how sharply it was stopped (a tank's valve snaps past 7.5 m/s); a real bounce changes speed
                        // by at most twice the closing speed, so the solver separating overlaps doesn't count
                        let dv = (imp.impulse / m).min(2.0 * self.physics.closing_speed(p.body, other_body));
                        let pos = self.physics.pose(p.body).0;
                        let kind = p.kind;
                        let explosive = self.defs[p.def].explosive;
                        let p = &mut self.props[pi];
                        p.disturbed = true;
                        if explosive && dv > 7.5 && p.fuse <= 0.0 {
                            p.fuse = 0.12;
                        }
                        if p.hit_cooldown <= 0.0 && energy > 25.0 {
                            p.hit_cooldown = 0.3;
                            self.events.push(Ev::Clatter { pos, energy, metal: metal(kind) });
                            if energy > 60.0 {
                                self.events.push(Ev::Wreck { pos, prop: pi, energy });
                            }
                            if let Some(from) = p.thrown_from.take() {
                                self.events.push(Ev::Landed { prop: pi, from, at: pos });
                            }
                        }
                        // a prop that hit a person or the player
                        if let Some(o @ (Owner::Person(_) | Owner::Player)) = other_owner {
                            let vel = self.physics.velocity(self.props[pi].body);
                            self.body_hits.push(BodyHit { who: o, prop: Some(pi), vel, impulse: imp.impulse, pos, by_body: None });
                        }
                    }
                    Owner::Door(di) => {
                        let d = &mut self.doors[di];
                        if d.spec.condemned
                            && !d.broken
                            && imp.impulse > 180.0
                            && let Some(ob) = other_body
                            && self.physics.world.bodies[ob].is_dynamic()
                            && !self.wall_immune.contains(&ob)
                        {
                            d.broken = true;
                            let b = &mut self.physics.world.bodies[d.body];
                            b.set_body_type(RigidBodyType::Dynamic, true);
                            let pos = b.translation();
                            self.events.push(Ev::DoorBreak { pos });
                        }
                    }
                    Owner::Load(si) => {
                        let mut crash = None;
                        if let Some(l) = &mut self.structures[si].load
                            && l.falling
                            && !l.landed
                            && imp.impulse > l.spec.mass * 2.0
                        {
                            l.landed = true;
                            let pos = self.physics.pose(l.body).0;
                            let energy = l.spec.mass * 9.81 * (l.fell_from - pos.y).max(0.5);
                            crash = Some((pos, energy, l.spec.size.x.max(l.spec.size.z) * 0.5));
                        }
                        if let Some((pos, energy, spread)) = crash {
                            self.events.push(Ev::Crash { pos, energy });
                            self.dust(pos, 26, spread);
                        }
                        // whatever the falling load lands on gets hit
                        if let Some(o @ (Owner::Person(_) | Owner::Player)) = other_owner
                            && let Some(l) = &self.structures[si].load
                            && l.falling
                        {
                            let pos = self.physics.pose(l.body).0;
                            let vel = self.physics.velocity(l.body);
                            self.body_hits.push(BodyHit { who: o, prop: None, vel, impulse: imp.impulse, pos, by_body: Some(l.body) });
                        }
                    }
                    Owner::Person(_) | Owner::Player => {
                        // hit by rubble, a ragdoll or a door: anything dynamic and fast
                        if let Some(ob) = other_body {
                            if matches!(other_owner, Some(Owner::Prop(_)) | Some(Owner::Load(_))) {
                                continue; // reported from the prop's side
                            }
                            let b = &self.physics.world.bodies[ob];
                            if b.is_dynamic() && b.linvel().length() > 4.0 {
                                let pos = b.translation();
                                let vel = b.linvel();
                                self.body_hits.push(BodyHit { who: owner, prop: None, vel, impulse: imp.impulse, pos, by_body: Some(ob) });
                            }
                        }
                    }
                }
            }
        }
        broke.sort_unstable();
        broke.dedup();
        for (si, wi) in broke {
            let r = self.structures[si].walls[wi].wall.settle(&mut self.physics, true);
            self.absorb(si, wi, r);
        }
        for p in &mut self.props {
            p.hit_cooldown -= dt;
        }
        // propane fuses and burning
        for i in 0..self.props.len() {
            let p = &mut self.props[i];
            if p.gone || p.fuse <= 0.0 {
                continue;
            }
            p.fuse -= dt;
            if p.fuse <= 0.0 {
                p.gone = true;
                let body = p.body;
                let pos = self.physics.pose(body).0;
                self.owners.remove(&self.props[i].collider);
                self.physics.remove_body(body);
                self.explode(pos, 1.0);
            }
        }
        // cars on their roofs
        for i in 0..self.props.len() {
            if self.props[i].kind != PropKind::Car || self.props[i].flipped || self.props[i].gone {
                continue;
            }
            let (pos, rot) = self.physics.pose(self.props[i].body);
            if (rot * Vec3::Y).y < 0.0 {
                self.props[i].flipped = true;
                self.events.push(Ev::CarFlip { pos, prop: i });
            }
        }
    }

    /// Turns a wall report into events, rubble and dust.
    pub(crate) fn absorb(&mut self, si: usize, wi: usize, r: Report) {
        let (color, pattern) = (self.structures[si].walls[wi].color, self.structures[si].walls[wi].pattern);
        for &pi in &r.broken {
            let p = &self.structures[si].walls[wi].wall.panels[pi];
            let glass = p.material.name == "glass";
            let center = p.center;
            self.stats.panels_broken += 1;
            if glass {
                self.stats.windows += 1;
                for _ in 0..10 {
                    let v = Vec3::new(self.rng.range(-2.5, 2.5), self.rng.range(0.5, 3.5), self.rng.range(-2.5, 2.5));
                    self.particle(Particle { pos: center, vel: v, life: 1.6, max: 1.6, size: 0.08, color: [0.75, 0.88, 0.95, 0.7], kind: PKind::Shard });
                }
            } else {
                self.dust(center, 5, 0.5);
            }
            if self.structures[si].walls[wi].fire.get(pi).copied().unwrap_or(0.0) > 0.0 {
                self.structures[si].walls[wi].fire[pi] = -1.0;
            }
            self.events.push(Ev::Smash { pos: center, glass, structure: si });
        }
        let burnt = |w: &WallRt, m: &Material| m.burns && w.fire.iter().any(|f| *f < 0.0);
        for ch in r.chunks {
            let glass = ch.material.name == "glass";
            let c = if glass {
                GLASS_TINT
            } else if burnt(&self.structures[si].walls[wi], &ch.material) && self.rng.chance(0.5) {
                rgb(0x2a2420)
            } else {
                color
            };
            if let Some(&col) = self.physics.world.bodies[ch.body].colliders().first()
                && let Some(cc) = self.physics.world.colliders.get_mut(col)
            {
                let m = ch.half.x * ch.half.y * ch.half.z * 8.0 * ch.material.density;
                cc.set_contact_force_event_threshold(m * 40.0);
            }
            self.debris.push_back(Debris { body: ch.body, half: ch.half, color: c, pattern: if glass { Pattern::Plain } else { pattern }, born: self.time });
        }
    }

    fn update_loads(&mut self) {
        for si in 0..self.structures.len() {
            let st = &self.structures[si];
            let Some(l) = &st.load else { continue };
            if l.falling {
                continue;
            }
            let give_way = match st.kind {
                StructKind::House | StructKind::Trailer => {
                    let (mut top, mut top_standing, mut all, mut standing) = (0, 0, 0, 0);
                    for w in &st.walls {
                        for p in &w.wall.panels {
                            all += 1;
                            if p.state == State::Standing {
                                standing += 1;
                            }
                            if p.row + 1 == w.wall.rows {
                                top += 1;
                                if p.state == State::Standing {
                                    top_standing += 1;
                                }
                            }
                        }
                    }
                    (top > 0 && (top_standing as f32) < 0.55 * top as f32) || (all > 0 && (standing as f32) < 0.6 * all as f32)
                }
                StructKind::WaterTower => st.walls.iter().any(|w| w.wall.panels.iter().any(|p| p.state != State::Standing)),
                StructKind::Canopy => st.walls.iter().filter(|w| w.wall.panels.iter().any(|p| p.state != State::Standing)).count() >= 2,
                StructKind::Fence => false,
            };
            if !give_way {
                continue;
            }
            let kind = st.kind;
            let center = st.center;
            let st = &mut self.structures[si];
            st.collapsed = true;
            let l = st.load.as_mut().unwrap();
            l.falling = true;
            let body = l.body;
            let b = &mut self.physics.world.bodies[body];
            b.set_body_type(RigidBodyType::Dynamic, true);
            let spin = Vec3::new(self.rng.range(-0.3, 0.3), 0.0, self.rng.range(-0.3, 0.3));
            b.set_angvel(spin, true);
            let pos = b.translation();
            // a tower takes its remaining legs with it
            if kind == StructKind::WaterTower {
                let push = Vec3::new(self.rng.range(-1.0, 1.0), 0.0, self.rng.range(-1.0, 1.0)).normalize_or_zero() * 1.5;
                for wi in 0..self.structures[si].walls.len() {
                    let r = self.structures[si].walls[wi].wall.topple(&mut self.physics, push);
                    self.absorb(si, wi, r);
                }
                self.physics.world.bodies[body].set_linvel(push * 0.5, true);
            }
            self.stats.collapses += 1;
            self.events.push(Ev::Collapse { pos: Vec3::new(center.x, pos.y, center.z), structure: si, kind });
        }
    }

    /// Doors swing open when anyone is within reach and close a moment after they've gone.
    fn update_doors(&mut self, dt: f32, movers: &[Vec3]) {
        for d in &mut self.doors {
            if d.broken {
                continue;
            }
            let q = Quat::from_rotation_y(d.spec.yaw);
            let mid = d.spec.hinge + q * Vec3::new(d.spec.width * 0.5, 0.0, 0.0);
            let near = movers.iter().any(|m| {
                let dx = m.x - mid.x;
                let dz = m.z - mid.z;
                dx * dx + dz * dz < 1.9 * 1.9 && (m.y - mid.y).abs() < 2.2
            });
            if near {
                d.hold = 1.1;
            } else {
                d.hold -= dt;
            }
            let target = if d.hold > 0.0 { 1.45 } else { 0.0 };
            let step = 2.8 * dt;
            let before = d.angle;
            d.angle += (target - d.angle).clamp(-step, step);
            if (d.angle - before).abs() < 1.0e-5 {
                continue;
            }
            let rot = Quat::from_rotation_y(d.spec.yaw + d.spec.swing * d.angle);
            self.physics.world.bodies[d.body].set_next_kinematic_position(Pose::from_parts(d.spec.hinge, rot));
            // an open door doesn't block walkers (it would trap them in its swing)
            let g = if d.angle > 0.2 { groups(G_WORLD, Group::ALL & !(G_PLAYER | G_PEOPLE)) } else { groups(G_WORLD, Group::ALL) };
            if let Some(c) = self.physics.world.colliders.get_mut(d.collider) {
                c.set_collision_groups(g);
            }
        }
    }

    pub fn burning(&self, b: Burn) -> bool {
        match b {
            Burn::Prop(i) => self.props[i].fire > 0.0,
            Burn::Panel(s, w, p) => self.structures[s].walls[w].fire[p] > 0.0,
        }
    }

    pub fn burn_pos(&self, b: Burn) -> Option<Vec3> {
        match b {
            Burn::Prop(i) => (!self.props[i].gone).then(|| self.physics.pose(self.props[i].body).0),
            Burn::Panel(s, w, p) => {
                let panel = &self.structures[s].walls[w].wall.panels[p];
                match panel.state {
                    State::Standing => Some(panel.center),
                    State::Falling => Some(self.physics.pose(panel.body).0),
                    State::Broken => None,
                }
            }
        }
    }

    /// Sets something alight if it can burn. Returns whether it caught.
    pub fn ignite(&mut self, b: Burn) -> bool {
        let caught = match b {
            Burn::Prop(i) => {
                let p = &mut self.props[i];
                let d = &self.defs[p.def];
                if p.gone || p.burnt || p.fire > 0.0 {
                    false
                } else if d.explosive {
                    if p.fuse <= 0.0 {
                        p.fuse = 2.5;
                    }
                    p.fire = 3.0;
                    true
                } else if d.flammable {
                    p.fire = 14.0 + (i % 7) as f32;
                    true
                } else {
                    false
                }
            }
            Burn::Panel(s, w, p) => {
                let wr = &mut self.structures[s].walls[w];
                let panel = &wr.wall.panels[p];
                if panel.material.burns && panel.state != State::Broken && wr.fire[p] == 0.0 {
                    wr.fire[p] = 9.0 + ((s * 7 + w * 3 + p) % 6) as f32;
                    true
                } else {
                    false
                }
            }
        };
        if caught {
            self.burns.push(b);
            self.stats.ignitions += 1;
            if let Some(pos) = self.burn_pos(b) {
                self.events.push(Ev::Ignite { pos });
            }
        }
        caught
    }

    /// Ignites whatever burns within `radius` of `pos`.
    pub fn ignite_near(&mut self, pos: Vec3, radius: f32, chance: f32) {
        let r2 = radius * radius;
        for i in 0..self.props.len() {
            if self.props[i].gone || self.props[i].fire > 0.0 {
                continue;
            }
            let p = self.physics.pose(self.props[i].body).0;
            if p.distance_squared(pos) < r2 && self.rng.chance(chance) {
                self.ignite(Burn::Prop(i));
            }
        }
        for s in 0..self.structures.len() {
            if self.structures[s].center.distance_squared(pos) > (radius + 12.0) * (radius + 12.0) {
                continue;
            }
            for w in 0..self.structures[s].walls.len() {
                for p in 0..self.structures[s].walls[w].wall.panels.len() {
                    let panel = &self.structures[s].walls[w].wall.panels[p];
                    if panel.state == State::Broken || !panel.material.burns {
                        continue;
                    }
                    if panel.center.distance_squared(pos) < r2 && self.rng.chance(chance) {
                        self.ignite(Burn::Panel(s, w, p));
                    }
                }
            }
        }
    }

    fn update_fire(&mut self, dt: f32) {
        // burn down
        let mut out = Vec::new();
        for (k, &b) in self.burns.iter().enumerate() {
            match b {
                Burn::Prop(i) => {
                    let p = &mut self.props[i];
                    p.fire -= dt;
                    if p.fire <= 0.0 || p.gone {
                        p.fire = 0.0;
                        p.burnt = true;
                        out.push(k);
                    }
                }
                Burn::Panel(s, w, p) => {
                    let f = &mut self.structures[s].walls[w].fire[p];
                    *f -= dt;
                    if *f <= 0.0 {
                        *f = -1.0;
                        out.push(k);
                    }
                }
            }
        }
        for &k in out.iter().rev() {
            let b = self.burns.swap_remove(k);
            if let Burn::Panel(s, w, p) = b {
                // a burnt-out panel gives way
                let strength = self.structures[s].walls[w].wall.panels[p].strength;
                let r = self.structures[s].walls[w].wall.damage(&mut self.physics, p, strength * 2.0, Vec3::new(0.0, -0.2, 0.0));
                self.absorb(s, w, r);
                let r = self.structures[s].walls[w].wall.settle(&mut self.physics, true);
                self.absorb(s, w, r);
            }
        }
        // flames, smoke and spreading
        self.spread_t -= dt;
        let spread_now = self.spread_t <= 0.0;
        if spread_now {
            self.spread_t = 0.45;
        }
        let burns = self.burns.clone();
        for b in burns {
            let Some(pos) = self.burn_pos(b) else { continue };
            if self.rng.chance(0.35) {
                let v = Vec3::new(self.rng.range(-0.3, 0.3), self.rng.range(1.2, 2.2), self.rng.range(-0.3, 0.3));
                self.particle(Particle {
                    pos: pos + Vec3::new(0.0, 0.3, 0.0),
                    vel: v,
                    life: 0.7,
                    max: 0.7,
                    size: 0.35,
                    color: [1.0, 0.55, 0.1, 1.0],
                    kind: PKind::Flame,
                });
            }
            if self.rng.chance(0.12) {
                let v = Vec3::new(self.rng.range(-0.2, 0.2), self.rng.range(1.0, 1.8), self.rng.range(-0.2, 0.2));
                self.particle(Particle {
                    pos: pos + Vec3::new(0.0, 0.8, 0.0),
                    vel: v,
                    life: 3.2,
                    max: 3.2,
                    size: 0.6,
                    color: [0.18, 0.17, 0.16, 0.55],
                    kind: PKind::Smoke,
                });
            }
            if spread_now {
                self.ignite_near(pos, 1.5, 0.2);
            }
        }
    }

    /// A propane-sized blast at `pos` (power 1). Throws bodies, breaks walls, starts fires.
    pub fn explode(&mut self, pos: Vec3, power: f32) {
        let radius = 8.0 * power.sqrt();
        self.stats.booms += 1;
        self.events.push(Ev::Boom { pos });
        self.blasts.push((pos, radius, power));
        // bodies: the closer and lighter, the harder they fly
        let ball = Ball::new(radius);
        let hits: Vec<RigidBodyHandle> = self
            .physics
            .world
            .intersect_shape(Pose::from_parts(pos, Quat::IDENTITY), &ball, QueryFilter::only_dynamic())
            .filter_map(|(_, c)| c.parent())
            .collect();
        let mut seen = HashSet::new();
        for h in hits {
            if !seen.insert(h) {
                continue;
            }
            let b = &mut self.physics.world.bodies[h];
            let d = b.translation() - pos;
            let dist = d.length();
            let dir = (d / dist.max(0.01) + Vec3::new(0.0, 0.45, 0.0)).normalize_or_zero();
            let dv = (60.0 * power / ((1.0 + dist * dist * 0.3) * b.mass().max(1.0).powf(0.33))).min(28.0);
            let v = b.linvel() + dir * dv;
            b.set_linvel(v, true);
            let spin = Vec3::new(self.rng.range(-4.0, 4.0), self.rng.range(-4.0, 4.0), self.rng.range(-4.0, 4.0)) * (dv / 28.0);
            b.set_angvel(spin, true);
        }
        // walls within reach
        for si in 0..self.structures.len() {
            if self.structures[si].center.distance(pos) > radius + 14.0 {
                continue;
            }
            // every wall's share is worked out before any of it lands, so the near wall shelters the far one
            let shares: Vec<Vec<f32>> = self.structures[si].walls.iter().map(|w| w.wall.blast_energies(&self.physics, pos, BLAST_J * power)).collect();
            for (wi, share) in shares.iter().enumerate() {
                let r = self.structures[si].walls[wi].wall.apply_blast(&mut self.physics, pos, share);
                self.absorb(si, wi, r);
            }
        }
        // condemned doors blow off
        for d in &mut self.doors {
            if d.spec.condemned && !d.broken && d.spec.hinge.distance(pos) < radius * 0.6 {
                d.broken = true;
                let b = &mut self.physics.world.bodies[d.body];
                b.set_body_type(RigidBodyType::Dynamic, true);
                let away = (b.translation() - pos).normalize_or_zero();
                b.set_linvel(away * 8.0 + Vec3::Y * 3.0, true);
            }
        }
        self.ignite_near(pos, 3.5 * power.sqrt(), 0.8);
        // The fireball. Measured fireballs grow to about 5.8·m^(1/3) m across and burn out in about 0.45·m^(1/3) s
        // (m: fuel mass in kg; Lihou 1982), so a 9 kg barbecue cylinder makes one about 12 m across that lasts about
        // a second. A white-hot flash, then puffs that fly out from the middle, slow, rise and cool to soot.
        let reach = 6.0 * power.sqrt();
        let burn = 1.15 * power.sqrt().max(0.5);
        self.particle(Particle { pos, vel: Vec3::ZERO, life: 0.14, max: 0.14, size: reach * 0.75, color: [1.0, 0.95, 0.8, 1.0], kind: PKind::Flash });
        for _ in 0..18 {
            let dir = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.2, 1.0), self.rng.range(-1.0, 1.0)).normalize_or_zero();
            let life = burn * self.rng.range(0.8, 1.15);
            let size = self.rng.range(2.2, 3.2) * power.sqrt();
            let vel = dir * reach * self.rng.range(2.0, 3.1);
            let at = pos + dir * self.rng.range(0.2, 1.0) + Vec3::Y * 0.4;
            self.particle(Particle { pos: at, vel, life, max: life, size, color: [1.0; 4], kind: PKind::Fireball });
        }
        for _ in 0..14 {
            let dir = Vec3::new(self.rng.range(-1.0, 1.0), 0.0, self.rng.range(-1.0, 1.0)).normalize_or_zero();
            let life = self.rng.range(5.0, 8.0);
            let at = pos + dir * self.rng.range(0.5, reach * 0.6) + Vec3::Y * self.rng.range(0.8, 2.5);
            let vel = dir * 1.5 + Vec3::Y * self.rng.range(1.5, 3.2);
            let size = self.rng.range(2.5, 4.0);
            self.particle(Particle { pos: at, vel, life, max: life, size, color: [0.07, 0.065, 0.06, 0.75], kind: PKind::Soot });
        }
        // the shock wave lifts a ring of dust off the ground
        let ground = Vec3::new(pos.x, (pos.y - 0.4).max(0.1), pos.z);
        for k in 0..28 {
            let a = k as f32 / 28.0 * std::f32::consts::TAU + self.rng.range(-0.1, 0.1);
            let dir = Vec3::new(a.sin(), 0.0, a.cos());
            let vel = dir * self.rng.range(10.0, 16.0) + Vec3::Y * 0.6;
            self.particle(Particle { pos: ground + dir * 0.8, vel, life: 1.8, max: 1.8, size: 1.3, color: [0.46, 0.42, 0.36, 0.5], kind: PKind::Dust });
        }
        for _ in 0..24 {
            let v = Vec3::new(self.rng.range(-12.0, 12.0), self.rng.range(2.0, 12.0), self.rng.range(-12.0, 12.0));
            self.particle(Particle { pos, vel: v, life: 1.2, max: 1.2, size: 0.06, color: [1.0, 0.8, 0.3, 1.0], kind: PKind::Spark });
        }
    }

    pub fn dust(&mut self, pos: Vec3, n: usize, spread: f32) {
        for _ in 0..n {
            let off = Vec3::new(self.rng.range(-spread, spread), 0.1, self.rng.range(-spread, spread));
            let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.3, 1.4), self.rng.range(-1.0, 1.0));
            self.particle(Particle { pos: pos + off, vel: v, life: 2.4, max: 2.4, size: 0.7, color: [0.62, 0.58, 0.52, 0.45], kind: PKind::Dust });
        }
    }

    pub fn confetti(&mut self, pos: Vec3, n: usize) {
        let colors = [[1.0, 0.85, 0.1, 1.0], [0.2, 0.9, 0.5, 1.0], [0.95, 0.3, 0.6, 1.0], [0.3, 0.6, 1.0, 1.0]];
        for k in 0..n {
            let v = Vec3::new(self.rng.range(-2.0, 2.0), self.rng.range(2.0, 5.0), self.rng.range(-2.0, 2.0));
            self.particle(Particle { pos, vel: v, life: 1.6, max: 1.6, size: 0.07, color: colors[k % 4], kind: PKind::Confetti });
        }
    }

    pub fn particle(&mut self, p: Particle) {
        if self.particles.len() >= PARTICLE_CAP {
            // replace the oldest-looking one
            let i = (self.rng.next_u32() as usize) % self.particles.len();
            self.particles[i] = p;
        } else {
            self.particles.push(p);
        }
    }

    fn update_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.life -= dt;
            let (g, drag) = match p.kind {
                PKind::Dust => (-0.3, 1.2),
                PKind::Smoke => (-0.6, 0.6),
                PKind::Flame => (-1.5, 1.5),
                PKind::Flash => (0.0, 0.0),
                // hot gas rises and the air brakes it hard
                PKind::Fireball => (-3.0, 4.0),
                PKind::Soot => (-0.4, 0.5),
                PKind::Spark => (9.81, 0.3),
                PKind::Shard => (9.81, 0.2),
                PKind::Water => (9.81, 0.1),
                PKind::Confetti => (2.5, 2.5),
            };
            p.vel.y -= g * dt;
            p.vel *= 1.0 - (drag * dt).min(0.9);
            p.pos += p.vel * dt;
            if p.pos.y < 0.02 && matches!(p.kind, PKind::Spark | PKind::Shard | PKind::Water | PKind::Confetti) {
                p.pos.y = 0.02;
                p.vel.y = -p.vel.y * 0.3;
                p.vel.x *= 0.6;
                p.vel.z *= 0.6;
            }
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    fn cap_debris(&mut self) {
        while self.debris.len() > DEBRIS_CAP {
            if let Some(d) = self.debris.pop_front() {
                self.physics.remove_body(d.body);
            }
        }
        // old, still rubble fades out
        if let Some(d) = self.debris.front()
            && self.time - d.born > 45.0
            && self.physics.world.bodies[d.body].is_sleeping()
        {
            let d = self.debris.pop_front().unwrap();
            self.physics.remove_body(d.body);
        }
    }

    /// The draw list for everything that moves. `hide_roof` is the interior the camera is in (its roof is cut away).
    pub fn draw(&self, items: &mut Vec<DrawItem>, lights: &mut Vec<PointLight>, cam: Vec3, hide_roof: Option<usize>, time: f32) {
        let far2 = DRAW_DISTANCE * DRAW_DISTANCE;
        for (item, interior) in &self.town.roofs {
            if Some(*interior) == hide_roof || self.condemned_interiors.contains(interior) {
                continue;
            }
            items.push(*item);
        }
        // props
        for p in &self.props {
            if p.gone {
                continue;
            }
            let (pos, rot) = self.physics.pose(p.body);
            if pos.distance_squared(cam) > far2 {
                continue;
            }
            let d = &self.defs[p.def];
            let flicker = if p.fire > 0.0 { 0.5 + 0.5 * (time * 17.0 + pos.x).sin() } else { 0.0 };
            for part in &d.parts {
                let mut color = part.color;
                if p.burnt {
                    color = darker(color, 0.22);
                } else if p.fire > 0.0 {
                    color = mix(color, [0.9, 0.35, 0.08, 1.0], 0.35 + 0.2 * flicker);
                }
                let mut it = part.item(pos, rot);
                it.color = color;
                if p.fire > 0.0 {
                    it.glow = it.glow.max(0.3 * flicker);
                    it.emit = it.emit.max(0.5 * flicker);
                }
                if p.burnt {
                    it.rough = 0.95;
                    it.emit = 0.0;
                }
                items.push(it);
            }
        }
        // structures
        for (si, st) in self.structures.iter().enumerate() {
            if st.center.distance_squared(cam) > (DRAW_DISTANCE + 20.0) * (DRAW_DISTANCE + 20.0) {
                continue;
            }
            for w in &st.walls {
                for (pi, p) in w.wall.panels.iter().enumerate() {
                    let (pos, rot) = match p.state {
                        State::Standing => (p.center, p.rotation),
                        State::Falling => self.physics.pose(p.body),
                        State::Broken => continue,
                    };
                    let glass = p.material.name == "glass";
                    let mut color = if glass { GLASS_TINT } else { w.color };
                    let fire = w.fire[pi];
                    if fire > 0.0 {
                        let f = 0.5 + 0.5 * (time * 13.0 + pi as f32).sin();
                        color = mix(darker(color, 0.5), [0.95, 0.4, 0.1, 1.0], 0.3 + 0.25 * f);
                    } else if fire < 0.0 {
                        color = darker(color, 0.25);
                    }
                    items.push(
                        DrawItem::new(Shape::Box, pos, rot, p.half * 2.0, color)
                            .pattern(if glass { Pattern::Plain } else { w.pattern })
                            .glow(if fire > 0.0 { 0.25 } else { 0.0 })
                            .emit(if fire > 0.0 { 0.6 } else { 0.0 })
                            .rough(if glass { 0.04 } else { 0.65 }),
                    );
                    let first = items.len();
                    town::dress_panel(&w.spec, p.col, p.row, pos, rot, items);
                    if fire != 0.0 {
                        for it in &mut items[first..] {
                            it.color = darker(it.color, if fire > 0.0 { 0.5 } else { 0.25 });
                        }
                    }
                }
            }
            if let Some(l) = &st.load {
                if !l.falling && hide_roof.is_some() && hide_roof == st.interior {
                    continue;
                }
                let (pos, rot) = self.physics.pose(l.body);
                let _ = si;
                items.push(DrawItem::new(l.spec.shape, pos, rot, l.spec.size, l.spec.color).pattern(l.spec.pattern));
                // its trim (shingles, fascia, gutters, a catwalk) rides along in the load's frame
                if let Some(d) = l.spec.decor.and_then(|i| self.town.decor.get(i)) {
                    for it in d {
                        let mut x = *it;
                        x.position = pos + rot * it.position;
                        x.rotation = rot * it.rotation;
                        items.push(x);
                    }
                }
                if st.kind == StructKind::WaterTower {
                    // a band and a little cap so it reads as a tank
                    items.push(
                        DrawItem::new(
                            Shape::Cylinder,
                            pos + rot * Vec3::new(0.0, l.spec.size.y * 0.15, 0.0),
                            rot,
                            Vec3::new(l.spec.size.x * 1.02, 0.25, l.spec.size.z * 1.02),
                            rgb(0x7d8f9a),
                        )
                        .pattern(Pattern::Metal),
                    );
                    items.push(
                        DrawItem::new(
                            Shape::Cone,
                            pos + rot * Vec3::new(0.0, l.spec.size.y * 0.5 + 0.6, 0.0),
                            rot,
                            Vec3::new(l.spec.size.x, 1.2, l.spec.size.z),
                            rgb(0x6f8290),
                        )
                        .pattern(Pattern::Metal),
                    );
                }
            }
        }
        // doors
        for d in &self.doors {
            let (hinge, rot) = self.physics.pose(d.body);
            if hinge.distance_squared(cam) > far2 {
                continue;
            }
            let c = hinge + rot * Vec3::new(d.spec.width * 0.5, d.spec.height * 0.5, 0.0);
            // a swinging door's grain swings with it
            let leaf = DrawItem::new(Shape::Box, c, rot, Vec3::new(d.spec.width - 0.04, d.spec.height - 0.02, 0.05), d.spec.color).local();
            items.push(if d.spec.glass { leaf.rough(0.04) } else { leaf.pattern(Pattern::Planks) });
            if !d.spec.glass {
                let knob = hinge + rot * Vec3::new(d.spec.width - 0.12, 1.0, 0.0);
                items.push(DrawItem::new(Shape::Ball, knob, rot, Vec3::new(0.07, 0.07, 0.13), rgb(0xc9a94a)).rough(0.3).metal(1.0));
            } else {
                // a push bar
                let bar = hinge + rot * Vec3::new(d.spec.width * 0.5, 1.05, 0.0);
                items.push(DrawItem::new(Shape::Box, bar, rot, Vec3::new(d.spec.width * 0.8, 0.05, 0.08), rgb(0xb8bec4)).pattern(Pattern::Metal));
            }
        }
        // rubble
        for d in &self.debris {
            let (pos, rot) = self.physics.pose(d.body);
            if pos.distance_squared(cam) > far2 {
                continue;
            }
            items.push(DrawItem::new(Shape::Box, pos, rot, d.half * 2.0, d.color).pattern(d.pattern).local());
        }
        // particles
        for p in &self.particles {
            let t = 1.0 - p.life / p.max;
            match p.kind {
                PKind::Dust => {
                    // a low, soft cloud: flattened, thinning fast, and only half shaded so it doesn't read as a row
                    // of lit balls
                    let s = p.size * (0.6 + 1.8 * t);
                    let mut c = p.color;
                    c[3] *= (1.0 - t) * (1.0 - t);
                    soft_puff(items, p.pos, s, 0.55, c, 0.3, p.max * 17.0 + p.size);
                }
                PKind::Smoke => {
                    let s = p.size * (0.6 + 1.4 * t);
                    let mut c = p.color;
                    c[3] *= 1.0 - t;
                    soft_puff(items, p.pos, s, 0.9, c, 0.3, p.max * 17.0 + p.size);
                }
                PKind::Flame => {
                    let s = p.size * (1.0 - 0.7 * t);
                    let c = mix([1.0, 0.85, 0.3, 1.0], [0.9, 0.2, 0.05, 1.0], t);
                    items.push(DrawItem::new(Shape::Ball, p.pos, Quat::IDENTITY, Vec3::new(s, s * 1.4, s), c).glow(1.0).emit(2.5));
                }
                PKind::Flash => {
                    let s = p.size * (0.6 + 0.4 * t);
                    let a = (1.0 - t) * (1.0 - t);
                    items.push(DrawItem::new(Shape::Ball, p.pos, Quat::IDENTITY, Vec3::splat(s), [1.0, 0.95, 0.8, a]).glow(1.0).emit(4.0));
                }
                PKind::Fireball => {
                    // grows fast, then cools: yellow-white, orange, deep red, soot; see-through as it thins out
                    // (self-lit colours are mixed toward 1.6x and clipped at 1, so these are the shown colours / 1.6)
                    let s = p.size * (0.45 + 0.75 * t.sqrt());
                    let c = if t < 0.15 {
                        mix([0.625, 0.53, 0.25, 1.0], [0.625, 0.36, 0.08, 1.0], t / 0.15)
                    } else if t < 0.6 {
                        mix([0.625, 0.36, 0.08, 1.0], [0.55, 0.17, 0.035, 1.0], (t - 0.15) / 0.45)
                    } else {
                        mix([0.55, 0.17, 0.035, 1.0], [0.12, 0.06, 0.035, 1.0], (t - 0.6) / 0.4)
                    };
                    let a = if t < FIREBALL_HOT { 0.92 } else { 0.92 * (1.0 - (t - FIREBALL_HOT) / (1.0 - FIREBALL_HOT)) };
                    let glow = (1.0 - 0.8 * t).max(0.2);
                    soft_puff(items, p.pos, s, 0.9, [c[0], c[1], c[2], a], glow, p.max * 17.0 + p.size);
                }
                PKind::Soot => {
                    // comes in as the fireball cools (from about 0.55 s), then thins as it rises and spreads
                    let s = p.size * (0.5 + 1.2 * t);
                    let fade_in = ((p.max - p.life - 0.55) / 0.55).clamp(0.0, 1.0);
                    let a = p.color[3] * fade_in * ((1.0 - t) / 0.85).min(1.0);
                    soft_puff(items, p.pos, s, 0.85, [p.color[0], p.color[1], p.color[2], a], 0.3, p.max * 17.0 + p.size);
                }
                PKind::Spark => {
                    items.push(DrawItem::cuboid(p.pos, Vec3::splat(p.size), p.color).glow(1.0).emit(3.0));
                }
                PKind::Shard => {
                    let rot = Quat::from_euler(glam::EulerRot::XYZ, p.life * 9.0, p.life * 5.0, 0.0);
                    items.push(DrawItem::new(Shape::Box, p.pos, rot, Vec3::new(p.size * 2.0, p.size * 1.4, 0.01), p.color));
                }
                PKind::Water => {
                    items.push(DrawItem::new(Shape::Ball, p.pos, Quat::IDENTITY, Vec3::splat(p.size), p.color));
                }
                PKind::Confetti => {
                    let rot = Quat::from_euler(glam::EulerRot::XYZ, p.life * 11.0, p.life * 7.0, 0.0);
                    items.push(DrawItem::new(Shape::Box, p.pos, rot, Vec3::new(p.size * 1.6, p.size, 0.01), p.color).glow(0.5));
                }
            }
        }
        // fire light
        let mut fire_lights: Vec<(f32, Vec3)> = self.burns.iter().filter_map(|&b| self.burn_pos(b)).map(|p| (p.distance_squared(cam), p)).collect();
        fire_lights.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p) in fire_lights.into_iter().take(3) {
            let f = 0.8 + 0.2 * (time * 23.0 + p.x).sin();
            lights.push(PointLight { position: p + Vec3::new(0.0, 0.8, 0.0), radius: 7.0, color: [2.2 * f, 1.0 * f, 0.3 * f] });
        }
        // a fireball lights the street around it while it burns (one light per blast is plenty)
        for p in &self.particles {
            let t = 1.0 - p.life / p.max;
            if p.kind == PKind::Flash || (p.kind == PKind::Fireball && t < 0.6) {
                let k = if p.kind == PKind::Flash { 1.4 } else { 1.0 - t / 0.6 };
                lights.push(PointLight { position: p.pos + Vec3::Y * 0.5, radius: 24.0, color: [9.0 * k, 4.6 * k, 1.4 * k] });
                break;
            }
        }
        for p in &self.particles {
            if p.kind == PKind::Flame && p.size > 1.0 && p.life > p.max * 0.5 {
                lights.push(PointLight { position: p.pos, radius: 14.0, color: [6.0, 3.0, 0.9] });
                break;
            }
        }
    }

    pub fn interior_at(&self, p: Vec3) -> Option<usize> {
        self.town.interiors.iter().position(|i| i.contains(p))
    }

    /// Fraction of the condemned structures that are down, for the results screen.
    pub fn ruin(&self) -> f32 {
        let c: Vec<_> = self.structures.iter().filter(|s| s.condemned).collect();
        if c.is_empty() {
            return 0.0;
        }
        c.iter().filter(|s| s.collapsed).count() as f32 / c.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fireball against the fireball correlation for a 9 kg propane cylinder (Lihou 1982): about 12 m across at its
    /// widest, burning out in about 1 s, then soot that rises.
    #[test]
    fn a_tank_fireball_is_the_size_and_length_of_a_real_one() {
        let mut w = World::new(5);
        w.particles.clear();
        let at = Vec3::new(0.0, 60.0, 0.0);
        w.explode(at, 1.0);
        let (mut widest, mut widest_t, mut out_t, mut top) = (0.0f32, 0.0f32, None, 0.0f32);
        let mut t = 0.0;
        let mut rows = Vec::new();
        while t < 3.0 {
            w.update_particles(DT);
            t += DT;
            // the burning part: puffs still hotter than deep red
            let hot: Vec<&Particle> = w.particles.iter().filter(|p| p.kind == PKind::Fireball && 1.0 - p.life / p.max < FIREBALL_HOT).collect();
            let across = hot
                .iter()
                .map(|p| {
                    let k = 1.0 - p.life / p.max;
                    let r = p.size * (0.45 + 0.75 * k.sqrt()) * 0.5;
                    Vec2::new(p.pos.x - at.x, p.pos.z - at.z).length() + r
                })
                .fold(0.0f32, f32::max)
                * 2.0;
            if across > widest {
                widest = across;
                widest_t = t;
            }
            if hot.is_empty() && out_t.is_none() {
                out_t = Some(t);
            }
            let soot_top = w.particles.iter().filter(|p| p.kind == PKind::Soot).map(|p| p.pos.y - at.y).fold(0.0f32, f32::max);
            top = top.max(soot_top);
            if [0.1f32, 0.3, 0.5, 0.8, 1.0, 2.0].iter().any(|m| (t - m).abs() < DT * 0.5) {
                rows.push(format!("{t:.1} s: {across:.1} m across, {} burning puffs, soot top {soot_top:.1} m", hot.len()));
            }
        }
        println!("{}", rows.join("\n"));
        println!("widest {widest:.1} m at {widest_t:.2} s; burnt out at {:.2} s; soot rose to {top:.1} m in 3 s", out_t.unwrap_or(9.0));
        assert!((10.0..14.5).contains(&widest), "widest {widest} m, expected about 12");
        let out = out_t.expect("the fireball should burn out");
        assert!((0.7..1.3).contains(&out), "burnt out at {out} s, expected about 1");
        assert!(top > 6.0, "the soot should rise");
    }

    #[test]
    fn a_tank_outside_blows_in_the_near_wall_and_spares_the_far_one() {
        let mut w = World::new(3);
        let si = w.structures.iter().position(|s| s.condemned && s.kind == StructKind::House).unwrap();
        let center = w.structures[si].center;
        let mid = |wall: &Wall| wall.panels.iter().map(|p| p.center).sum::<Vec3>() / wall.panels.len().max(1) as f32;
        let near_mid = mid(&w.structures[si].walls[0].wall);
        let (_, rot) = w.physics.pose(w.structures[si].walls[0].wall.panels[0].body);
        let mut out = rot * Vec3::Z;
        if out.dot(near_mid - center) < 0.0 {
            out = -out;
        }
        let at = Vec3::new(near_mid.x, 0.6, near_mid.z) + out * 1.5;
        let before: Vec<usize> = w.structures[si].walls.iter().map(|x| x.wall.standing()).collect();
        let dist: Vec<f32> = w.structures[si].walls.iter().map(|x| mid(&x.wall).distance(at)).collect();
        w.explode(at, 1.0);
        // what the blast itself did, before anything falls
        let blast: Vec<usize> = w.structures[si].walls.iter().map(|x| x.wall.standing()).collect();
        for _ in 0..180 {
            w.begin_tick();
            w.step(1.0, &[]);
        }
        let after: Vec<usize> = w.structures[si].walls.iter().map(|x| x.wall.standing()).collect();
        let far = (0..dist.len()).max_by(|&a, &b| dist[a].total_cmp(&dist[b])).unwrap();
        for k in 0..before.len() {
            println!("wall {k} ({:.1} m from the tank): {} standing, {} after the blast, {} after 3 s", dist[k], before[k], blast[k], after[k]);
        }
        let total = |v: &Vec<usize>| v.iter().sum::<usize>();
        println!(
            "one tank 1.5 m outside {}: {} -> {} (blast) -> {} panels (3 s later), collapsed {}",
            w.structures[si].name,
            total(&before),
            total(&blast),
            total(&after),
            w.structures[si].collapsed
        );
        let lost = |v: &Vec<usize>, k: usize| 1.0 - v[k] as f32 / before[k].max(1) as f32;
        assert!(lost(&blast, 0) >= 0.5, "the near wall should be blown in ({:.0}% lost)", lost(&blast, 0) * 100.0);
        assert!(lost(&blast, far) <= 0.2, "the blast shouldn't reach through to the far wall ({:.0}% lost)", lost(&blast, far) * 100.0);
    }

    #[test]
    fn town_world_builds_settles_and_breaks() {
        let t0 = std::time::Instant::now();
        let mut w = World::new(7);
        let build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let bodies = w.physics.world.bodies.len();
        let colliders = w.physics.world.colliders.len();
        // nothing should be moving after settling
        let moving = w.props.iter().filter(|p| w.physics.velocity(p.body).length() > 0.3).count();
        let t1 = std::time::Instant::now();
        for _ in 0..60 {
            w.begin_tick();
            w.step(1.0, &[]);
        }
        let step_ms = t1.elapsed().as_secs_f32() * 1000.0 / 60.0;
        println!(
            "world: built in {build_ms:.0} ms; {bodies} bodies, {colliders} colliders, {} props; {moving} moving after settling; idle step {step_ms:.2} ms",
            w.props.len()
        );
        assert!(moving <= 2, "{moving} props still moving");
        assert!(step_ms < 12.0);
        // a propane blast next to a condemned structure breaks panels and lights things
        let si = w.structures.iter().position(|s| s.condemned && s.kind == StructKind::House).unwrap();
        let c = w.structures[si].center + Vec3::new(0.0, 1.0, 0.0);
        let standing_before: usize = w.structures[si].walls.iter().map(|x| x.wall.standing()).sum();
        w.explode(c, 2.0);
        for _ in 0..120 {
            w.begin_tick();
            w.step(1.0, &[]);
        }
        let standing_after: usize = w.structures[si].walls.iter().map(|x| x.wall.standing()).sum();
        println!(
            "blast inside {}: panels {standing_before} -> {standing_after}, debris {}, burning {}, collapsed {}",
            w.structures[si].name,
            w.debris.len(),
            w.burns.len(),
            w.structures[si].collapsed
        );
        assert!(standing_after < standing_before);
        assert!(w.debris.len() <= DEBRIS_CAP);
    }

    #[test]
    fn doors_open_for_walkers_and_close_behind_them() {
        let mut w = World::new(3);
        let d = &w.doors[0];
        let mid = d.spec.hinge + Quat::from_rotation_y(d.spec.yaw) * Vec3::new(0.5, 0.0, 0.0);
        for _ in 0..40 {
            w.begin_tick();
            w.step(1.0, &[mid + Vec3::new(0.0, 0.0, 1.0)]);
        }
        let open = w.doors[0].angle;
        for _ in 0..180 {
            w.begin_tick();
            w.step(1.0, &[]);
        }
        let closed = w.doors[0].angle;
        println!("door: {open:.2} rad open with someone near, {closed:.2} rad 3 s after they left");
        assert!(open > 1.2 && closed < 0.05);
    }
}
