//! Breakable walls. A wall is a grid of panels that stand still (fixed bodies) until something hits them hard enough.
//! Each hit delivers kinetic energy E = J² / 2m (J: the contact impulse, m: the mass of what hit it). A panel breaks
//! into chunks once the energy adds up to its strength. Any standing panel left with nothing under it starts to fall.
//! Explosions deliver energy that falls off with the square of distance; fire delivers it over time.

use rapier3d::prelude::*;

use crate::physics::{ColliderHandle, Physics, Quat, RigidBodyHandle, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub name: &'static str,
    /// kg/m³
    pub density: f32,
    /// Energy that breaks a 1 m² panel, in joules. Bigger panels scale with their area.
    pub strength: f32,
    /// Size of the pieces it breaks into, in metres.
    pub chunk: f32,
    /// Whether fire can spread into it.
    pub burns: bool,
}

/// Wood framing and siding.
pub const WOOD: Material = Material { name: "wood", density: 500.0, strength: 900.0, chunk: 0.5, burns: true };
/// Window glass.
pub const GLASS: Material = Material { name: "glass", density: 2500.0, strength: 60.0, chunk: 0.25, burns: false };
/// Brick and mortar.
pub const BRICK: Material = Material { name: "brick", density: 1900.0, strength: 4000.0, chunk: 0.35, burns: false };
/// Sheet steel (trailers, the water tower's legs and tank).
pub const STEEL: Material = Material { name: "steel", density: 7800.0, strength: 6000.0, chunk: 0.6, burns: false };
/// Poured concrete (the gas canopy's pillars).
pub const CONCRETE: Material = Material { name: "concrete", density: 2400.0, strength: 5000.0, chunk: 0.4, burns: false };

/// The share of a blast that reaches a panel with something solid between it and the explosion.
pub const SHIELD: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Standing,
    Falling,
    Broken,
}

#[derive(Clone, Debug)]
pub struct Panel {
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub center: Vec3,
    pub rotation: Quat,
    pub half: Vec3,
    pub col: usize,
    pub row: usize,
    pub material: Material,
    pub damage: f32,
    pub strength: f32,
    pub state: State,
}

/// A chunk left over from a broken panel.
#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    pub body: RigidBodyHandle,
    pub half: Vec3,
    pub material: Material,
}

/// What happened to a wall during one update.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub broken: Vec<usize>,
    pub started_falling: Vec<usize>,
    pub chunks: Vec<Chunk>,
}

impl Report {
    pub fn merge(&mut self, o: Report) {
        self.broken.extend(o.broken);
        self.started_falling.extend(o.started_falling);
        self.chunks.extend(o.chunks);
    }
}

pub struct Wall {
    pub panels: Vec<Panel>,
    pub cols: usize,
    pub rows: usize,
    /// Unit vector the wall runs along.
    pub along: Vec3,
}

impl Wall {
    /// A wall `cols` × `rows` panels of `panel` size (width, height) and `thickness`, standing on y = 0, running
    /// along X from `origin` (its bottom-left-front corner, at its centerline in Z).
    pub fn new(physics: &mut Physics, origin: Vec3, cols: usize, rows: usize, panel: (f32, f32), thickness: f32, material: Material) -> Self {
        Self::build(physics, origin, 0.0, cols, rows, panel, thickness, |_, _| Some(material))
    }

    /// A wall starting at `start` (bottom of its first panel's outer edge, on the centerline), turned `yaw` radians
    /// about Y from running along +X. `material(col, row)` picks each panel's material, or None for an opening (a door
    /// or a window hole).
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        physics: &mut Physics,
        start: Vec3,
        yaw: f32,
        cols: usize,
        rows: usize,
        panel: (f32, f32),
        thickness: f32,
        material: impl Fn(usize, usize) -> Option<Material>,
    ) -> Self {
        let rotation = Quat::from_rotation_y(yaw);
        let along = rotation * Vec3::X;
        let mut panels = Vec::with_capacity(cols * rows);
        let half = Vec3::new(panel.0 * 0.5, panel.1 * 0.5, thickness * 0.5);
        for row in 0..rows {
            for col in 0..cols {
                let Some(m) = material(col, row) else { continue };
                let center = start + along * ((col as f32 + 0.5) * panel.0) + Vec3::Y * ((row as f32 + 0.5) * panel.1);
                let (body, collider) = physics.add_fixed_box_rot(center, half * 0.999, rotation, m.density);
                panels.push(Panel {
                    body,
                    collider,
                    center,
                    rotation,
                    half,
                    col,
                    row,
                    material: m,
                    damage: 0.0,
                    strength: m.strength * panel.0 * panel.1,
                    state: State::Standing,
                });
            }
        }
        Self { panels, cols, rows, along }
    }

    pub fn standing(&self) -> usize {
        self.panels.iter().filter(|p| p.state == State::Standing).count()
    }

    /// Fraction of panels no longer standing.
    pub fn ruin(&self) -> f32 {
        if self.panels.is_empty() {
            return 0.0;
        }
        1.0 - self.standing() as f32 / self.panels.len() as f32
    }

    pub fn panel_of(&self, collider: ColliderHandle) -> Option<usize> {
        self.panels.iter().position(|p| p.collider == collider && p.state == State::Standing)
    }

    /// Reads the last step's impacts, breaks panels that took enough energy and drops the ones left unsupported.
    pub fn update(&mut self, physics: &mut Physics) -> Report {
        self.update_filtered(physics, |_| false)
    }

    /// Like [`Wall::update`], but hits from bodies for which `ignore` returns true do no damage (the game uses this so
    /// a player's own body bounces off condemned walls; only thrown props and explosions break them).
    pub fn update_filtered(&mut self, physics: &mut Physics, ignore: impl Fn(RigidBodyHandle) -> bool) -> Report {
        let mut report = Report::default();
        let impacts = physics.impacts.clone();
        for imp in &impacts {
            for (mine, other) in [(imp.collider1, imp.collider2), (imp.collider2, imp.collider1)] {
                let Some(i) = self.panel_of(mine) else { continue };
                let Some(body) = physics.body_of(other) else { continue };
                if ignore(body) {
                    continue;
                }
                let b = &physics.world.bodies[body];
                if !b.is_dynamic() {
                    continue;
                }
                let dir = physics.pre_velocity(body).normalize_or_zero();
                let energy = physics.hit_energy(body, physics.body_of(mine), imp.impulse);
                let need = (self.panels[i].strength - self.panels[i].damage).max(0.0);
                let r = self.damage(physics, i, energy, dir);
                if !r.broken.is_empty() {
                    physics.punch_through(body, need.min(energy));
                }
                report.merge(r);
            }
        }
        report.merge(self.settle(physics, !report.broken.is_empty()));
        report
    }

    /// Adds `energy` joules to panel `i`; breaks it if that reaches its strength.
    pub fn damage(&mut self, physics: &mut Physics, i: usize, energy: f32, dir: Vec3) -> Report {
        let mut r = Report::default();
        if self.panels[i].state != State::Standing {
            return r;
        }
        self.panels[i].damage += energy;
        if self.panels[i].damage >= self.panels[i].strength {
            r.chunks = self.shatter(physics, i, dir);
            r.broken.push(i);
        }
        r
    }

    /// An explosion at `center` delivering `energy` joules at 1 m, falling off with the square of distance. Panels it
    /// breaks fly away from the blast; then unsupported panels fall.
    pub fn blast(&mut self, physics: &mut Physics, center: Vec3, energy: f32) -> Report {
        let energies = self.blast_energies(physics, center, energy);
        self.apply_blast(physics, center, &energies)
    }

    /// The energy an explosion delivers to each standing panel: falling off with the square of the distance, and
    /// cut to `SHIELD` of that behind anything solid and fixed in the way (the near wall takes the blast and the far
    /// one is sheltered). Compute this for every wall of a building before applying any of it, so a wall that
    /// breaks first doesn't unshield the ones behind it.
    pub fn blast_energies(&self, physics: &Physics, center: Vec3, energy: f32) -> Vec<f32> {
        self.panels
            .iter()
            .map(|p| {
                if p.state != State::Standing {
                    return 0.0;
                }
                let d = p.center - center;
                let dist = d.length();
                let mut e = energy / (dist * dist).max(1.0);
                if e >= 1.0 && dist > 0.3 {
                    let ray = Ray::new(center, d / dist);
                    if let Some((c, toi)) = physics.world.cast_ray(&ray, dist, true, QueryFilter::only_fixed())
                        && c != p.collider
                        && toi < dist - 0.3
                    {
                        e *= SHIELD;
                    }
                }
                e
            })
            .collect()
    }

    /// Applies energies from `blast_energies`.
    pub fn apply_blast(&mut self, physics: &mut Physics, center: Vec3, energies: &[f32]) -> Report {
        let mut r = Report::default();
        for i in 0..self.panels.len() {
            let e = energies.get(i).copied().unwrap_or(0.0);
            if self.panels[i].state != State::Standing || e < 1.0 {
                continue;
            }
            let d = self.panels[i].center - center;
            r.merge(self.damage(physics, i, e, d.normalize_or_zero() * 3.0));
        }
        let any = !r.broken.is_empty();
        r.merge(self.settle(physics, any));
        r
    }

    /// Drops every standing panel above row 0 that has no standing panel under it (directly or diagonally).
    pub fn settle(&mut self, physics: &mut Physics, something_broke: bool) -> Report {
        let mut report = Report::default();
        if !something_broke {
            return report;
        }
        loop {
            let mut changed = false;
            for i in 0..self.panels.len() {
                if self.panels[i].state != State::Standing || self.panels[i].row == 0 {
                    continue;
                }
                let (row, col) = (self.panels[i].row, self.panels[i].col);
                let supported = self.panels.iter().any(|q| q.state == State::Standing && q.row + 1 == row && (q.col as isize - col as isize).abs() <= 1);
                if !supported {
                    let p = &mut self.panels[i];
                    p.state = State::Falling;
                    physics.world.bodies[p.body].set_body_type(RigidBodyType::Dynamic, true);
                    report.started_falling.push(i);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        report
    }

    /// Lets every standing panel fall (the structure under the wall gave way).
    pub fn topple(&mut self, physics: &mut Physics, push: Vec3) -> Report {
        let mut report = Report::default();
        for (i, p) in self.panels.iter_mut().enumerate() {
            if p.state == State::Standing {
                p.state = State::Falling;
                let b = &mut physics.world.bodies[p.body];
                b.set_body_type(RigidBodyType::Dynamic, true);
                b.set_linvel(push, true);
                report.started_falling.push(i);
            }
        }
        report
    }

    /// Replaces panel `i` with chunks thrown along `dir`.
    fn shatter(&mut self, physics: &mut Physics, i: usize, dir: Vec3) -> Vec<Chunk> {
        let p = &mut self.panels[i];
        p.state = State::Broken;
        physics.remove_body(p.body);
        let nx = ((p.half.x * 2.0 / p.material.chunk).round() as usize).clamp(1, 4);
        let ny = ((p.half.y * 2.0 / p.material.chunk).round() as usize).clamp(1, 4);
        let half = Vec3::new(p.half.x / nx as f32, p.half.y / ny as f32, p.half.z) * 0.95;
        let mut chunks = Vec::with_capacity(nx * ny);
        for ix in 0..nx {
            for iy in 0..ny {
                let local =
                    Vec3::new(-p.half.x + (ix as f32 + 0.5) * 2.0 * p.half.x / nx as f32, -p.half.y + (iy as f32 + 0.5) * 2.0 * p.half.y / ny as f32, 0.0);
                let offset = p.rotation * local;
                let (body, _) = physics.add_box_rot(p.center + offset, half, p.rotation, p.material.density);
                // pieces fly along the hit and spread out from the panel's middle
                let spread = offset.normalize_or_zero() * 1.5;
                physics.set_velocity(body, dir * 3.0 + spread);
                chunks.push(Chunk { body, half, material: p.material });
            }
        }
        chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throw_crate_at_wall(speed: f32) -> (Wall, Report, f32) {
        let mut p = Physics::new();
        p.add_ground(50.0);
        let mut wall = Wall::new(&mut p, Vec3::new(-1.5, 0.0, 3.0), 3, 2, (1.0, 1.0), 0.1, WOOD);
        let (crate_, _) = p.add_box(Vec3::new(0.0, 0.5, 1.0), Vec3::splat(0.25), 30.0 / 0.125);
        p.set_velocity(crate_, Vec3::new(0.0, 1.0, speed));
        let mut all = Report::default();
        for _ in 0..90 {
            p.step();
            all.merge(wall.update(&mut p));
        }
        let energy = 0.5 * p.mass(crate_) * speed * speed;
        (wall, all, energy)
    }

    #[test]
    fn a_fast_crate_breaks_wood_and_a_slow_one_does_not() {
        let (wall, fast, e_fast) = throw_crate_at_wall(12.0);
        println!(
            "30 kg crate at 12 m/s ({e_fast:.0} J): {} panel(s) broken, {} chunks, {} fell, {} of 6 standing",
            fast.broken.len(),
            fast.chunks.len(),
            fast.started_falling.len(),
            wall.standing()
        );
        assert!(!fast.broken.is_empty(), "a 2160 J hit should break a 900 J wood panel");
        assert!(!fast.chunks.is_empty());

        let (wall, slow, e_slow) = throw_crate_at_wall(4.0);
        println!("30 kg crate at 4 m/s ({e_slow:.0} J): {} panel(s) broken, {} of 6 standing", slow.broken.len(), wall.standing());
        assert!(slow.broken.is_empty(), "a 240 J hit should not break a 900 J panel");
    }

    #[test]
    fn a_panel_with_nothing_under_it_falls() {
        let (wall, report, _) = throw_crate_at_wall(12.0);
        let broke_bottom_middle = report.broken.iter().any(|&i| wall.panels[i].row == 0 && wall.panels[i].col == 1);
        assert!(broke_bottom_middle, "expected the bottom middle panel to break");

        let mut p = Physics::new();
        p.add_ground(50.0);
        let mut wall = Wall::new(&mut p, Vec3::ZERO, 1, 3, (1.0, 1.0), 0.1, WOOD);
        let (ball, _) = p.add_ball(Vec3::new(0.5, 0.5, -1.0), 0.2, 4000.0);
        p.set_velocity(ball, Vec3::new(0.0, 0.0, 20.0));
        let mut fell = 0;
        for _ in 0..60 {
            p.step();
            fell += wall.update(&mut p).started_falling.len();
        }
        println!("column of 3, bottom knocked out: {fell} panel(s) above started falling");
        assert_eq!(fell, 2, "both panels above the broken one should fall");
    }

    #[test]
    fn turned_walls_openings_filters_and_blasts() {
        let mut p = Physics::new();
        p.add_ground(50.0);
        // a wall along +Z (yaw -90°) with a door hole at column 1, rows 0-1
        let mut wall =
            Wall::build(&mut p, Vec3::new(2.0, 0.0, 0.0), -std::f32::consts::FRAC_PI_2, 3, 3, (1.0, 1.0), 0.12, |c, r| (!(c == 1 && r < 2)).then_some(WOOD));
        assert_eq!(wall.panels.len(), 7);
        assert!((wall.along - Vec3::Z).length() < 1e-5, "runs along {:?}", wall.along);
        assert!((wall.panels[0].center - Vec3::new(2.0, 0.5, 0.5)).length() < 1e-4);
        // an ignored body (the player's) does nothing even at full speed
        let (ball, _) = p.add_ball(Vec3::new(0.5, 0.5, 0.5), 0.3, 3000.0);
        p.set_velocity(ball, Vec3::new(20.0, 0.0, 0.0));
        let mut broken = 0;
        for _ in 0..40 {
            p.step();
            broken += wall.update_filtered(&mut p, |b| b == ball).broken.len();
        }
        assert_eq!(broken, 0, "an ignored body broke {broken} panels");
        // a propane-sized blast 1.5 m away takes out the near panels and the lintel over the door falls
        let r = wall.blast(&mut p, Vec3::new(0.5, 0.6, 0.5), 9000.0);
        println!("blast: {} broken, {} falling, {} standing of {}", r.broken.len(), r.started_falling.len(), wall.standing(), wall.panels.len());
        assert!(r.broken.len() >= 2);
        assert!(wall.ruin() > 0.3);
    }
}
