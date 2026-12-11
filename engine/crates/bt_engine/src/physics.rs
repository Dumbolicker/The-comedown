//! Physics: a thin layer over Rapier that steps at a fixed 60 Hz and reports how hard things hit each other.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};

use rapier3d::prelude::*;

pub use rapier3d::glamx::{Mat4, Quat, Vec3};
pub use rapier3d::prelude::{ColliderHandle, ImpulseJointHandle, RigidBodyHandle, RigidBodyType as BodyType};

/// The fixed simulation step, in seconds.
pub const DT: f32 = 1.0 / 60.0;
/// Earth's standard gravity, m/s².
pub const GRAVITY: f32 = 9.81;

/// One contact from the last step: the two colliders and the impulse between them (N·s).
#[derive(Clone, Copy, Debug)]
pub struct Impact {
    pub collider1: ColliderHandle,
    pub collider2: ColliderHandle,
    pub impulse: f32,
}

/// The physics world. Call [`Physics::advance`] with real elapsed time; it runs whole fixed steps.
pub struct Physics {
    pub world: PhysicsWorld,
    events: ChannelEventCollector,
    collisions: Receiver<CollisionEvent>,
    forces: Receiver<ContactForceEvent>,
    accumulator: f32,
    /// Contacts reported during the most recent step (only colliders that ask for force events).
    pub impacts: Vec<Impact>,
    /// Every awake body's velocity going into the most recent step: what it hit things with.
    pre_vel: HashMap<RigidBodyHandle, Vec3>,
    /// Simulated time so far, in seconds.
    pub time: f32,
}

impl Default for Physics {
    fn default() -> Self {
        Self::new()
    }
}

impl Physics {
    pub fn new() -> Self {
        let (collision_tx, collisions) = channel();
        let (force_tx, forces) = channel();
        let (tear_tx, _tears) = channel();
        let mut world = PhysicsWorld::new();
        world.gravity = Vec3::new(0.0, -GRAVITY, 0.0);
        world.integration_parameters.dt = DT;
        Self {
            world,
            events: ChannelEventCollector::new(collision_tx, force_tx, tear_tx),
            collisions,
            forces,
            accumulator: 0.0,
            impacts: Vec::new(),
            pre_vel: HashMap::new(),
            time: 0.0,
        }
    }

    /// Runs one fixed step and collects the impacts it produced.
    pub fn step(&mut self) {
        self.step_dt(DT);
    }

    /// Runs one step of `dt` seconds (slow motion uses a shorter step, so motion stays smooth).
    pub fn step_dt(&mut self, dt: f32) {
        self.world.integration_parameters.dt = dt.clamp(1.0e-4, 1.0 / 30.0);
        self.pre_vel.clear();
        for h in self.world.islands.active_bodies() {
            let b = &self.world.bodies[h];
            if !b.is_fixed() {
                self.pre_vel.insert(h, b.linvel());
            }
        }
        self.world.step_with_events(&(), &self.events);
        self.time += dt;
        self.impacts.clear();
        while let Ok(ev) = self.forces.try_recv() {
            self.impacts.push(Impact { collider1: ev.collider1, collider2: ev.collider2, impulse: ev.total_force_magnitude * dt });
        }
        while self.collisions.try_recv().is_ok() {}
    }

    /// Adds real elapsed time and runs as many fixed steps as fit (at most 8, so a stall can't snowball).
    /// Returns how many steps ran; `step` handlers that care about every step should use [`Physics::step`].
    pub fn advance(&mut self, seconds: f32) -> usize {
        self.accumulator = (self.accumulator + seconds).min(8.0 * DT);
        let mut n = 0;
        while self.accumulator >= DT {
            self.step();
            self.accumulator -= DT;
            n += 1;
        }
        n
    }

    /// A flat, fixed ground whose top is at y = 0.
    pub fn add_ground(&mut self, half_extent: f32) -> ColliderHandle {
        let collider = ColliderBuilder::cuboid(half_extent, 0.5, half_extent).translation(Vec3::new(0.0, -0.5, 0.0)).friction(0.9);
        self.world.insert_collider(collider, None)
    }

    /// A dynamic box. `density` is in kg/m³ (pine is about 500, water 1000).
    pub fn add_box(&mut self, center: Vec3, half: Vec3, density: f32) -> (RigidBodyHandle, ColliderHandle) {
        let body = RigidBodyBuilder::dynamic().translation(center).ccd_enabled(true);
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .density(density)
            .friction(0.7)
            .restitution(0.1)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(1.0);
        self.world.insert(body, collider)
    }

    /// A dynamic ball.
    pub fn add_ball(&mut self, center: Vec3, radius: f32, density: f32) -> (RigidBodyHandle, ColliderHandle) {
        let body = RigidBodyBuilder::dynamic().translation(center).ccd_enabled(true);
        let collider = ColliderBuilder::ball(radius)
            .density(density)
            .friction(0.6)
            .restitution(0.3)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(1.0);
        self.world.insert(body, collider)
    }

    /// A fixed (immovable until told otherwise) box, such as a wall panel.
    pub fn add_fixed_box(&mut self, center: Vec3, half: Vec3, density: f32) -> (RigidBodyHandle, ColliderHandle) {
        let body = RigidBodyBuilder::fixed().translation(center);
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .density(density)
            .friction(0.8)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(1.0);
        self.world.insert(body, collider)
    }

    /// A dynamic box turned by `rot`.
    pub fn add_box_rot(&mut self, center: Vec3, half: Vec3, rot: Quat, density: f32) -> (RigidBodyHandle, ColliderHandle) {
        let body = RigidBodyBuilder::dynamic().pose(Pose::from_parts(center, rot)).ccd_enabled(true);
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .density(density)
            .friction(0.7)
            .restitution(0.1)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(1.0);
        self.world.insert(body, collider)
    }

    /// A fixed box turned by `rot` (a wall panel running in any direction).
    pub fn add_fixed_box_rot(&mut self, center: Vec3, half: Vec3, rot: Quat, density: f32) -> (RigidBodyHandle, ColliderHandle) {
        let body = RigidBodyBuilder::fixed().pose(Pose::from_parts(center, rot));
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .density(density)
            .friction(0.8)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(1.0);
        self.world.insert(body, collider)
    }

    /// Unbreakable scenery: a collider with no body (cheapest for the solver).
    pub fn add_static_box(&mut self, center: Vec3, half: Vec3, rot: Quat) -> ColliderHandle {
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z).position(Pose::from_parts(center, rot)).friction(0.8);
        self.world.insert_collider(collider, None)
    }

    /// A static cylinder along Y (poles, tanks, trunks).
    pub fn add_static_cylinder(&mut self, center: Vec3, half_height: f32, radius: f32) -> ColliderHandle {
        let collider = ColliderBuilder::cylinder(half_height, radius).translation(center).friction(0.8);
        self.world.insert_collider(collider, None)
    }

    pub fn pose(&self, body: RigidBodyHandle) -> (Vec3, Quat) {
        let b = &self.world.bodies[body];
        (b.translation(), *b.rotation())
    }

    pub fn velocity(&self, body: RigidBodyHandle) -> Vec3 {
        self.world.bodies[body].linvel()
    }

    pub fn mass(&self, body: RigidBodyHandle) -> f32 {
        self.world.bodies[body].mass()
    }

    /// Sets a body's velocity; a body that has been removed (blown up, cleared away) is left alone.
    pub fn set_velocity(&mut self, body: RigidBodyHandle, v: Vec3) {
        if let Some(b) = self.world.bodies.get_mut(body) {
            b.set_linvel(v, true);
        }
    }

    /// How hard a contact from the last step was, in joules: the impulse's work on `body` (J²/2m), capped at the
    /// kinetic energy the two bodies could actually spend on each other going into the step (½·μ·v², μ being the
    /// reduced mass and v the closing speed; all of `body`'s own energy when `other` is fixed or absent). The cap is
    /// what keeps the solver pushing apart things that start out overlapping (rubble spawned at a wall corner, a panel
    /// that starts to fall from between its neighbours) from counting as a hard hit: big impulse, no real speed.
    pub fn hit_energy(&self, body: RigidBodyHandle, other: Option<RigidBodyHandle>, impulse: f32) -> f32 {
        let Some(b) = self.world.bodies.get(body) else {
            return 0.0;
        };
        let m = b.mass().max(0.1);
        let mu = match other.and_then(|o| self.world.bodies.get(o)) {
            Some(ob) if ob.is_dynamic() => {
                let mo = ob.mass().max(0.1);
                m * mo / (m + mo)
            }
            _ => m,
        };
        let v = self.closing_speed(body, other);
        (impulse * impulse / (2.0 * m)).min(0.5 * mu * v * v)
    }

    /// How fast `body` and `other` were closing on each other going into the last step, in m/s (`body`'s own speed
    /// when `other` is fixed or absent). An upper bound: it ignores the contact's direction.
    pub fn closing_speed(&self, body: RigidBodyHandle, other: Option<RigidBodyHandle>) -> f32 {
        (self.pre_velocity(body) - other.map(|o| self.pre_velocity(o)).unwrap_or(Vec3::ZERO)).length()
    }

    /// A body's velocity going into the last step (zero for one that was asleep or fixed).
    pub fn pre_velocity(&self, body: RigidBodyHandle) -> Vec3 {
        self.pre_vel.get(&body).copied().unwrap_or(Vec3::ZERO)
    }

    /// After `body` broke through something that took `spent` joules to break, it carries on the way it was going
    /// with what energy it has left, instead of bouncing off a thing that's no longer there.
    pub fn punch_through(&mut self, body: RigidBodyHandle, spent: f32) {
        let v = self.pre_velocity(body);
        let Some(b) = self.world.bodies.get_mut(body) else { return };
        if !b.is_dynamic() {
            return;
        }
        let ke = 0.5 * b.mass() * v.length_squared();
        if ke <= spent {
            return;
        }
        b.set_linvel(v * (1.0 - spent / ke).sqrt(), true);
    }

    /// The body a collider is attached to, if any.
    pub fn body_of(&self, collider: ColliderHandle) -> Option<RigidBodyHandle> {
        self.world.colliders.get(collider).and_then(|c| c.parent())
    }

    pub fn remove_body(&mut self, body: RigidBodyHandle) {
        self.world.remove_body_with_colliders(body, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball dropped from 20 m: the fall time should match h = g t² / 2 (t = 2.019 s), so the measured g ≈ 9.81.
    #[test]
    fn free_fall_matches_gravity() {
        let mut p = Physics::new();
        p.add_ground(50.0);
        let (ball, _) = p.add_ball(Vec3::new(0.0, 20.0 + 0.25, 0.0), 0.25, 500.0);
        let mut steps = 0;
        while p.pose(ball).0.y > 0.25 + 0.01 && steps < 1000 {
            p.step();
            steps += 1;
        }
        let t = steps as f32 * DT;
        let g = 2.0 * 20.0 / (t * t);
        let err = (g - GRAVITY).abs() / GRAVITY;
        println!("free fall: 20 m in {t:.3} s, measured g = {g:.2} m/s², {:.1}% off", err * 100.0);
        assert!(err < 0.02, "measured g {g} is more than 2% off");
    }

    /// A 30 kg box thrown at a fixed wall reports an impulse close to m·Δv.
    #[test]
    fn impacts_report_impulse() {
        let mut p = Physics::new();
        p.add_ground(50.0);
        p.add_fixed_box(Vec3::new(0.0, 1.0, 3.0), Vec3::new(1.0, 1.0, 0.1), 500.0);
        let (crate_, _) = p.add_box(Vec3::new(0.0, 1.0, 0.0), Vec3::splat(0.25), 30.0 / 0.125);
        p.set_velocity(crate_, Vec3::new(0.0, 0.0, 10.0));
        let mut total = 0.0;
        for _ in 0..60 {
            p.step();
            total += p.impacts.iter().map(|i| i.impulse).sum::<f32>();
            if p.velocity(crate_).z <= 0.5 {
                break;
            }
        }
        let m = p.mass(crate_);
        println!("box of {m:.1} kg at 10 m/s: wall impulse {total:.0} N·s (m·v = {:.0})", m * 10.0);
        assert!((m - 30.0).abs() < 0.5);
        assert!(total > 0.6 * m * 10.0, "impulse {total} too small");
    }
}
