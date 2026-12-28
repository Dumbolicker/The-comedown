//! Meshes made in code: the vertex format the renderer draws, and builders for what models are made of (tubes
//! along paths, turned profiles, extruded outlines, boxes, leaf cards). A game builds each model once (a tree, a
//! car body, a lamp post), hands the list to `Renderer::set_meshes`, and draws copies with `Shape::Mesh(index)`.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    /// Texture coordinates: metres along the surface for UV-mapped materials, 0..1 across a leaf card.
    pub uv: [f32; 2],
    /// x: how far the wind bends this point (metres at full strength), y: how much it flutters,
    /// z: ambient occlusion (1 open .. 0 buried), w: unused.
    pub extra: [f32; 4],
}

impl MeshVertex {
    pub fn new(pos: Vec3, normal: Vec3) -> Self {
        Self { pos: pos.into(), normal: normal.into(), uv: [0.0; 2], extra: [0.0, 0.0, 1.0, 0.0] }
    }
}

/// How the wind moves part of a model, and how shaded it is by the rest of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sway {
    pub bend: f32,
    pub flutter: f32,
    pub ao: f32,
}

impl Default for Sway {
    fn default() -> Self {
        Self { bend: 0.0, flutter: 0.0, ao: 1.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

/// Any vector at right angles to `d`.
pub fn perpendicular(d: Vec3) -> Vec3 {
    let other = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    d.cross(other).normalize_or_zero()
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex(&mut self, pos: Vec3, normal: Vec3, uv: Vec2, sway: Sway) -> u32 {
        self.vertices.push(MeshVertex { pos: pos.into(), normal: normal.into(), uv: uv.into(), extra: [sway.bend, sway.flutter, sway.ao, 0.0] });
        (self.vertices.len() - 1) as u32
    }

    /// A quad from four vertex indices, counter-clockwise seen from the front.
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Adds another mesh's triangles.
    pub fn append(&mut self, other: &MeshData) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Adds another mesh moved by `m` (a rotation, translation and positive scale).
    pub fn append_transformed(&mut self, other: &MeshData, m: Mat4) {
        let base = self.vertices.len() as u32;
        let normal_m = m.inverse().transpose();
        for v in &other.vertices {
            let mut v = *v;
            v.pos = m.transform_point3(Vec3::from(v.pos)).into();
            v.normal = normal_m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
            self.vertices.push(v);
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// The smallest box around every vertex.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.vertices {
            lo = lo.min(Vec3::from(v.pos));
            hi = hi.max(Vec3::from(v.pos));
        }
        if self.vertices.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
    }

    /// A tube through `path` (centre points with radii), `sides` around, smooth-shaded. Texture u runs around and v
    /// along, in metres; around, it fits a whole number of `period`s so the seam doesn't show. `sway` gives each ring
    /// its wind and shading. A last radius of zero closes the tube in a point; `cap` closes the start with a disc.
    pub fn tube(&mut self, path: &[(Vec3, f32)], sides: u32, period: f32, cap: bool, sway: impl Fn(usize, Vec3) -> Sway) {
        if path.len() < 2 {
            return;
        }
        let sides = sides.max(3);
        let around = (TAU * path[0].1 / period).round().max(1.0) * period;
        // a frame carried along the path without twisting (each ring's "side" is the last one's, made square to the
        // new direction)
        let dir_at = |i: usize| {
            let a = path[i.saturating_sub(1)].0;
            let b = path[(i + 1).min(path.len() - 1)].0;
            (b - a).normalize_or(Vec3::Y)
        };
        let mut side = perpendicular(dir_at(0));
        let mut along = 0.0;
        let mut rings = Vec::with_capacity(path.len());
        for (i, &(p, r)) in path.iter().enumerate() {
            if i > 0 {
                along += p.distance(path[i - 1].0);
            }
            let d = dir_at(i);
            side = (side - d * side.dot(d)).normalize_or(perpendicular(d));
            let up = d.cross(side);
            // the surface leans in or out where the radius changes
            let slope = if i + 1 < path.len() {
                (path[i + 1].1 - r) / path[i + 1].0.distance(p).max(1e-4)
            } else {
                (r - path[i - 1].1) / p.distance(path[i - 1].0).max(1e-4)
            };
            let w = sway(i, p);
            let first = self.vertices.len() as u32;
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * TAU;
                let out = side * a.cos() + up * a.sin();
                let n = (out - d * slope).normalize_or(out);
                self.vertex(p + out * r, n, Vec2::new(k as f32 / sides as f32 * around, along), w);
            }
            rings.push(first);
        }
        for i in 0..rings.len() - 1 {
            for k in 0..sides {
                let (a, b) = (rings[i] + k, rings[i + 1] + k);
                self.quad(a, a + 1, b + 1, b);
            }
        }
        if cap {
            let (p, r) = path[0];
            let d = dir_at(0);
            let w = sway(0, p);
            let centre = self.vertex(p, -d, Vec2::ZERO, w);
            let first = self.vertices.len() as u32;
            let s0 = perpendicular(d);
            let up = d.cross(s0);
            for k in 0..sides {
                let a = k as f32 / sides as f32 * TAU;
                let out = s0 * a.cos() + up * a.sin();
                self.vertex(p + out * r, -d, Vec2::new(out.x, out.z) * r, w);
            }
            for k in 0..sides {
                self.indices.extend_from_slice(&[centre, first + (k + 1) % sides, first + k]);
            }
        }
    }

    /// Turns a profile around the Y axis: (radius, height) pairs from the bottom up. Smooth-shaded unless `hard`,
    /// which gives every band its own flat normal (crisp steps and rims). Texture u runs around in metres (at the
    /// widest radius), v up the profile.
    pub fn lathe(&mut self, profile: &[(f32, f32)], sides: u32, hard: bool, sway: Sway) {
        let sides = sides.max(3);
        let widest = profile.iter().map(|p| p.0).fold(0.0f32, f32::max);
        let n_at = |i: usize| {
            let a = profile[i.saturating_sub(1)];
            let b = profile[(i + 1).min(profile.len() - 1)];
            // the outward normal of the profile in (radius, height)
            Vec2::new(b.1 - a.1, -(b.0 - a.0)).normalize_or(Vec2::X)
        };
        let mut v_along = 0.0;
        let ring = |me: &mut MeshData, r: f32, y: f32, n: Vec2, v: f32| {
            let first = me.vertices.len() as u32;
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * TAU;
                let (c, s) = (a.cos(), a.sin());
                me.vertex(Vec3::new(c * r, y, s * r), Vec3::new(c * n.x, n.y, s * n.x).normalize_or(Vec3::Y), Vec2::new(a * widest, v), sway);
            }
            first
        };
        let stitch = |me: &mut MeshData, a: u32, b: u32| {
            for k in 0..sides {
                me.quad(a + k + 1, a + k, b + k, b + k + 1);
            }
        };
        if hard {
            for i in 0..profile.len().saturating_sub(1) {
                let (p, q) = (profile[i], profile[i + 1]);
                let n = Vec2::new(q.1 - p.1, -(q.0 - p.0)).normalize_or(Vec2::X);
                let len = Vec2::new(q.0 - p.0, q.1 - p.1).length();
                let a = ring(self, p.0, p.1, n, v_along);
                v_along += len;
                let b = ring(self, q.0, q.1, n, v_along);
                stitch(self, a, b);
            }
        } else {
            let mut last = None;
            for (i, &(r, y)) in profile.iter().enumerate() {
                if i > 0 {
                    v_along += Vec2::new(r - profile[i - 1].0, y - profile[i - 1].1).length();
                }
                let cur = ring(self, r, y, n_at(i), v_along);
                if let Some(prev) = last {
                    stitch(self, prev, cur);
                }
                last = Some(cur);
            }
        }
    }

    /// A box (centre, half size, rotation) with flat faces; texture coordinates in metres across each face.
    pub fn cuboid(&mut self, center: Vec3, half: Vec3, rot: Quat, sway: Sway) {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for (ai, &n) in axes.iter().enumerate() {
            for s in [-1.0f32, 1.0] {
                let normal = n * s;
                let (u, v) = (axes[(ai + 1) % 3], axes[(ai + 2) % 3]);
                let (hu, hv) = (half[(ai + 1) % 3], half[(ai + 2) % 3]);
                let c = normal * half[ai];
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let first = self.vertices.len() as u32;
                for (cu, cv) in corners {
                    let p = c + u * (cu * hu) + v * (cv * hv);
                    self.vertex(center + rot * p, rot * normal, Vec2::new(cu * hu, cv * hv), sway);
                }
                // the corner order winds counter-clockwise seen from outside for one sign of u x v
                if u.cross(v).dot(normal) > 0.0 {
                    self.quad(first, first + 1, first + 2, first + 3);
                } else {
                    self.quad(first, first + 3, first + 2, first + 1);
                }
            }
        }
    }

    /// Extrudes a closed outline (in X-Y, counter-clockwise) along Z from `z0` to `z1`, with flat caps. Sides are
    /// flat-shaded where the outline turns more than `crease` radians and smooth elsewhere.
    pub fn extrude(&mut self, outline: &[Vec2], z0: f32, z1: f32, crease: f32, sway: Sway) {
        let n = outline.len();
        if n < 3 {
            return;
        }
        let edge_n = |i: usize| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let d = (b - a).normalize_or(Vec2::X);
            Vec2::new(d.y, -d.x)
        };
        let mut u = 0.0;
        for i in 0..n {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let ne = edge_n(i);
            let prev = edge_n((i + n - 1) % n);
            let next = edge_n((i + 1) % n);
            let na = if ne.angle_to(prev).abs() < crease { (ne + prev).normalize() } else { ne };
            let nb = if ne.angle_to(next).abs() < crease { (ne + next).normalize() } else { ne };
            let len = a.distance(b);
            let first = self.vertices.len() as u32;
            self.vertex(Vec3::new(a.x, a.y, z0), Vec3::new(na.x, na.y, 0.0), Vec2::new(u, z0), sway);
            self.vertex(Vec3::new(b.x, b.y, z0), Vec3::new(nb.x, nb.y, 0.0), Vec2::new(u + len, z0), sway);
            self.vertex(Vec3::new(b.x, b.y, z1), Vec3::new(nb.x, nb.y, 0.0), Vec2::new(u + len, z1), sway);
            self.vertex(Vec3::new(a.x, a.y, z1), Vec3::new(na.x, na.y, 0.0), Vec2::new(u, z1), sway);
            self.quad(first, first + 1, first + 2, first + 3);
            u += len;
        }
        // caps: ear clipping copes with the concave outlines of car bodies and mouldings
        let tris = triangulate(outline);
        for (z, normal) in [(z0, -1.0f32), (z1, 1.0)] {
            let first = self.vertices.len() as u32;
            for p in outline {
                self.vertex(Vec3::new(p.x, p.y, z), Vec3::new(0.0, 0.0, normal), *p, sway);
            }
            for t in &tris {
                if normal > 0.0 {
                    self.indices.extend_from_slice(&[first + t[0], first + t[1], first + t[2]]);
                } else {
                    self.indices.extend_from_slice(&[first + t[0], first + t[2], first + t[1]]);
                }
            }
        }
    }

    /// A leaf card: a quad `w` x `h` centred at `center` in the plane of `right` and `up` (stem to tip). Its normals
    /// lean `toward` the given direction (out of the crown), which shades a canopy as one soft volume rather than
    /// hundreds of flat cards. Texture v runs from the stem (1) to the tip (0) as in the card images.
    #[allow(clippy::too_many_arguments)]
    pub fn card(&mut self, center: Vec3, right: Vec3, up: Vec3, w: f32, h: f32, normals: [Vec3; 4], sway: [Sway; 4], mirror: bool) {
        let (r, u) = (right * (w * 0.5), up * (h * 0.5));
        let corners = [center - r - u, center + r - u, center + r + u, center - r + u];
        let uvs = if mirror {
            [Vec2::new(1.0, 1.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0)]
        } else {
            [Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)]
        };
        let first = self.vertices.len() as u32;
        for k in 0..4 {
            self.vertex(corners[k], normals[k], uvs[k], sway[k]);
        }
        self.quad(first, first + 1, first + 2, first + 3);
    }
}

/// Triangles covering a simple polygon (counter-clockwise), by ear clipping. Indices into the outline.
pub fn triangulate(outline: &[Vec2]) -> Vec<[u32; 3]> {
    let mut idx: Vec<usize> = (0..outline.len()).collect();
    let mut out = Vec::new();
    let cross = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
    let inside = |p: Vec2, a: Vec2, b: Vec2, c: Vec2| cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0;
    let mut guard = 0;
    while idx.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = idx.len();
        let mut clipped = false;
        for i in 0..n {
            let (ia, ib, ic) = (idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]);
            let (a, b, c) = (outline[ia], outline[ib], outline[ic]);
            if cross(a, b, c) <= 1e-9 {
                continue;
            }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(outline[j], a, b, c)) {
                continue;
            }
            out.push([ia as u32, ib as u32, ic as u32]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed_and_outward(m: &MeshData, centre: Vec3) {
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        // every triangle faces away from the centre (counter-clockwise from outside)
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].pos));
            let n = (b - a).cross(c - a);
            if n.length() < 1e-7 {
                continue;
            }
            let mid = (a + b + c) / 3.0;
            assert!(n.dot(mid - centre) > -1e-5, "a triangle faces inward at {mid}");
        }
    }

    #[test]
    fn boxes_lathes_and_tubes_face_outward() {
        let mut b = MeshData::new();
        b.cuboid(Vec3::ZERO, Vec3::new(1.0, 0.5, 0.25), Quat::IDENTITY, Sway::default());
        assert_eq!(b.triangles(), 12);
        closed_and_outward(&b, Vec3::ZERO);
        let mut l = MeshData::new();
        l.lathe(&[(0.0, -1.0), (0.5, -1.0), (0.5, 1.0), (0.0, 1.0)], 12, true, Sway::default());
        closed_and_outward(&l, Vec3::ZERO);
        let mut t = MeshData::new();
        t.tube(&[(Vec3::ZERO, 0.3), (Vec3::Y, 0.25), (Vec3::Y * 2.0, 0.0)], 8, 1.0, true, |_, _| Sway::default());
        // a tube's sides face away from its axis, and the cap faces back down it
        for tri in t.indices.chunks(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| Vec3::from(t.vertices[i as usize].pos));
            let n = (b - a).cross(c - a);
            let mid = (a + b + c) / 3.0;
            assert!(n.dot(Vec3::new(mid.x, 0.0, mid.z)) > -1e-5 || n.y < 0.0, "inward at {mid}");
        }
        let mut e = MeshData::new();
        e.extrude(&[Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)], -1.0, 1.0, 0.3, Sway::default());
        closed_and_outward(&e, Vec3::ZERO);
    }

    #[test]
    fn extrusions_cap_concave_outlines() {
        // an L shape
        let l = [Vec2::new(0.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(2.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 2.0), Vec2::new(0.0, 2.0)];
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let area: f32 = tris.iter().map(|t| (l[t[1] as usize] - l[t[0] as usize]).perp_dot(l[t[2] as usize] - l[t[0] as usize]) * 0.5).sum();
        assert!((area - 3.0).abs() < 1e-4, "area {area}");
        let mut m = MeshData::new();
        m.extrude(&l, -0.5, 0.5, 0.3, Sway::default());
        assert_eq!(m.triangles(), 6 * 2 + 4 * 2);
    }
}
