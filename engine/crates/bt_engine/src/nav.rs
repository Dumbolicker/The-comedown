//! Navigation: a grid over the town (0.5 m cells by default) marking where a person fits, and A* search over it with
//! 8-way moves, no corner cutting, and line-of-sight smoothing so paths don't zig-zag cell by cell.
//!
//! A* is from Hart, Nilsson and Raphael (1968); the octile distance is the exact cost of 8-way moves on a free grid,
//! so the search stays optimal.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Clone)]
pub struct NavGrid {
    pub x0: f32,
    pub z0: f32,
    pub cell: f32,
    pub w: usize,
    pub h: usize,
    blocked: Vec<bool>,
    // search scratch, reused between searches (generation stamps avoid clearing)
    stamp: Vec<u32>,
    closed: Vec<u32>,
    g: Vec<f32>,
    parent: Vec<u32>,
    generation: u32,
    /// Cells expanded by the last search, for measuring.
    pub last_expanded: usize,
}

#[derive(Clone, Copy)]
struct Open {
    f: f32,
    idx: u32,
}

impl PartialEq for Open {
    fn eq(&self, o: &Self) -> bool {
        self.f == o.f
    }
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        // BinaryHeap is a max-heap: reverse so the lowest f comes out first
        o.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}

const SQRT2: f32 = std::f32::consts::SQRT_2;

impl NavGrid {
    /// A grid covering x0..x1, z0..z1 with square cells of `cell` metres, all free.
    pub fn new(x0: f32, z0: f32, x1: f32, z1: f32, cell: f32) -> Self {
        let w = ((x1 - x0) / cell).ceil() as usize;
        let h = ((z1 - z0) / cell).ceil() as usize;
        let n = w * h;
        Self {
            x0,
            z0,
            cell,
            w,
            h,
            blocked: vec![false; n],
            stamp: vec![0; n],
            closed: vec![0; n],
            g: vec![0.0; n],
            parent: vec![0; n],
            generation: 0,
            last_expanded: 0,
        }
    }

    pub fn cell_of(&self, x: f32, z: f32) -> Option<(usize, usize)> {
        let cx = ((x - self.x0) / self.cell).floor();
        let cz = ((z - self.z0) / self.cell).floor();
        (cx >= 0.0 && cz >= 0.0 && (cx as usize) < self.w && (cz as usize) < self.h).then(|| (cx as usize, cz as usize))
    }

    pub fn center(&self, cx: usize, cz: usize) -> (f32, f32) {
        (self.x0 + (cx as f32 + 0.5) * self.cell, self.z0 + (cz as f32 + 0.5) * self.cell)
    }

    pub fn is_free(&self, cx: usize, cz: usize) -> bool {
        cx < self.w && cz < self.h && !self.blocked[cz * self.w + cx]
    }

    pub fn free_at(&self, x: f32, z: f32) -> bool {
        self.cell_of(x, z).is_some_and(|(cx, cz)| self.is_free(cx, cz))
    }

    fn set_rect(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, value: bool) {
        let (ax, bx) = (x0.min(x1), x0.max(x1));
        let (az, bz) = (z0.min(z1), z0.max(z1));
        let c0 = (((ax - self.x0) / self.cell).floor().max(0.0)) as usize;
        let c1 = (((bx - self.x0) / self.cell).ceil().max(0.0) as usize).min(self.w);
        let r0 = (((az - self.z0) / self.cell).floor().max(0.0)) as usize;
        let r1 = (((bz - self.z0) / self.cell).ceil().max(0.0) as usize).min(self.h);
        for cz in r0..r1 {
            for cx in c0..c1 {
                self.blocked[cz * self.w + cx] = value;
            }
        }
    }

    /// Marks an obstacle's footprint, grown by `inflate` (the walker's radius) so paths keep clear of it.
    pub fn block_rect(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, inflate: f32) {
        self.set_rect(x0.min(x1) - inflate, z0.min(z1) - inflate, x0.max(x1) + inflate, z0.max(z1) + inflate, true);
    }

    /// Clears a rectangle, such as a doorway cut through a wall.
    pub fn clear_rect(&mut self, x0: f32, z0: f32, x1: f32, z1: f32) {
        self.set_rect(x0, z0, x1, z1, false);
    }

    pub fn blocked_count(&self) -> usize {
        self.blocked.iter().filter(|b| **b).count()
    }

    /// The free cell nearest to (x, z), searching outward ring by ring up to `max_rings`.
    pub fn nearest_free(&self, x: f32, z: f32, max_rings: usize) -> Option<(usize, usize)> {
        let cx = (((x - self.x0) / self.cell).floor() as isize).clamp(0, self.w as isize - 1);
        let cz = (((z - self.z0) / self.cell).floor() as isize).clamp(0, self.h as isize - 1);
        for r in 0..=max_rings as isize {
            let mut best: Option<((usize, usize), f32)> = None;
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue;
                    }
                    let (nx, nz) = (cx + dx, cz + dz);
                    if nx < 0 || nz < 0 || nx >= self.w as isize || nz >= self.h as isize {
                        continue;
                    }
                    if self.is_free(nx as usize, nz as usize) {
                        let (px, pz) = self.center(nx as usize, nz as usize);
                        let d = (px - x).powi(2) + (pz - z).powi(2);
                        if best.is_none_or(|(_, bd)| d < bd) {
                            best = Some(((nx as usize, nz as usize), d));
                        }
                    }
                }
            }
            if let Some((c, _)) = best {
                return Some(c);
            }
        }
        None
    }

    /// True when every cell the segment from a to b passes through is free.
    pub fn line_free(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let steps = (len / (self.cell * 0.35)).ceil().max(1.0) as usize;
        (0..=steps).all(|i| {
            let t = i as f32 / steps as f32;
            self.free_at(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        })
    }

    /// The shortest path from `from` to `to` as world (x, z) waypoints, ending at `to` (or the free cell nearest it).
    /// `max_expand` caps the work; None when there's no route within it.
    pub fn find_path(&mut self, from: (f32, f32), to: (f32, f32), max_expand: usize) -> Option<Vec<(f32, f32)>> {
        let start = self.nearest_free(from.0, from.1, 4)?;
        let goal = self.nearest_free(to.0, to.1, 6)?;
        let w = self.w;
        let idx = |c: (usize, usize)| (c.1 * w + c.0) as u32;
        let (si, gi) = (idx(start), idx(goal));
        self.generation = self.generation.wrapping_add(1).max(1);
        let mark = self.generation;
        let heuristic = |i: u32| {
            let (x, z) = ((i as usize % w) as f32, (i as usize / w) as f32);
            let (dx, dz) = ((x - goal.0 as f32).abs(), (z - goal.1 as f32).abs());
            (dx.max(dz) + (SQRT2 - 1.0) * dx.min(dz)) * 1.0001
        };
        let mut open = BinaryHeap::new();
        self.stamp[si as usize] = mark;
        self.g[si as usize] = 0.0;
        self.parent[si as usize] = si;
        open.push(Open { f: heuristic(si), idx: si });
        let mut expanded = 0;
        let mut found = si == gi;
        while let Some(Open { idx: cur, .. }) = open.pop() {
            if self.closed[cur as usize] == mark {
                continue;
            }
            self.closed[cur as usize] = mark;
            if cur == gi {
                found = true;
                break;
            }
            expanded += 1;
            if expanded > max_expand {
                break;
            }
            let (cx, cz) = ((cur as usize % w) as isize, (cur as usize / w) as isize);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (nx, nz) = (cx + dx, cz + dz);
                if nx < 0 || nz < 0 || nx >= w as isize || nz >= self.h as isize || !self.is_free(nx as usize, nz as usize) {
                    continue;
                }
                // no squeezing diagonally between two blocked cells
                if dx != 0 && dz != 0 && (!self.is_free((cx + dx) as usize, cz as usize) || !self.is_free(cx as usize, (cz + dz) as usize)) {
                    continue;
                }
                let ni = (nz as usize * w + nx as usize) as u32;
                if self.closed[ni as usize] == mark {
                    continue;
                }
                let step = if dx != 0 && dz != 0 { SQRT2 } else { 1.0 };
                let ng = self.g[cur as usize] + step;
                if self.stamp[ni as usize] != mark || ng < self.g[ni as usize] {
                    self.stamp[ni as usize] = mark;
                    self.g[ni as usize] = ng;
                    self.parent[ni as usize] = cur;
                    open.push(Open { f: ng + heuristic(ni), idx: ni });
                }
            }
        }
        self.last_expanded = expanded;
        if !found {
            return None;
        }
        let mut cells = vec![gi];
        let mut c = gi;
        while c != si {
            c = self.parent[c as usize];
            cells.push(c);
        }
        cells.reverse();
        let mut pts: Vec<(f32, f32)> = cells.iter().map(|&i| self.center(i as usize % w, i as usize / w)).collect();
        if let Some(last) = pts.last_mut() {
            if self.free_at(to.0, to.1) {
                *last = to;
            }
        }
        if let Some(first) = pts.first_mut() {
            *first = from;
        }
        // string pulling: keep only the waypoints needed to stay in free cells
        let mut out = vec![pts[0]];
        let mut anchor = 0;
        let mut i = 1;
        while i < pts.len() {
            if i + 1 < pts.len() && self.line_free(pts[anchor], pts[i + 1]) {
                i += 1;
                continue;
            }
            out.push(pts[i]);
            anchor = i;
            i += 1;
        }
        Some(out)
    }
}

/// Length of a path of (x, z) points.
pub fn path_length(p: &[(f32, f32)]) -> f32 {
    p.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 x 8 m house with one 1.2 m door on its south wall, in a 60 x 60 m lot.
    fn house_grid() -> NavGrid {
        let mut g = NavGrid::new(-30.0, -30.0, 30.0, 30.0, 0.5);
        let t = 0.15;
        g.block_rect(-5.0, 4.0 - t, 5.0, 4.0 + t, 0.3); // north wall
        g.block_rect(-5.0 - t, -4.0, -5.0 + t, 4.0, 0.3); // west
        g.block_rect(5.0 - t, -4.0, 5.0 + t, 4.0, 0.3); // east
        g.block_rect(-5.0, -4.0 - t, -0.6, -4.0 + t, 0.3); // south, left of the door
        g.block_rect(0.6, -4.0 - t, 5.0, -4.0 + t, 0.3); // south, right of the door
        // inflating the walls closes a 1.2 m gap on a 0.5 m grid, so doorways are cleared explicitly, as the game does
        g.clear_rect(-0.5, -4.5, 0.5, -3.5);
        g
    }

    #[test]
    fn routes_around_the_house_and_in_through_the_door() {
        let mut g = house_grid();
        // straight through the house is blocked: the path goes around, longer than the 20 m straight line
        let t0 = std::time::Instant::now();
        let p = g.find_path((0.0, 12.0), (0.0, -12.0), 20_000).expect("a route around");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let len = path_length(&p);
        println!("around the house: {len:.1} m in {} waypoints, {} cells expanded, {ms:.2} ms", p.len(), g.last_expanded);
        assert!(len > 21.0 && len < 32.0, "length {len}");
        for w in p.windows(2) {
            assert!(g.line_free(w[0], w[1]), "segment {w:?} crosses a wall");
        }
        // from outside to the middle of the house: the path must pass through the door gap
        let p = g.find_path((0.0, -12.0), (0.0, 1.0), 20_000).expect("a route in");
        let through_door = p.windows(2).any(|w| {
            (w[0].1 < -4.0) != (w[1].1 < -4.0) && {
                let t = (-4.0 - w[0].1) / (w[1].1 - w[0].1);
                (w[0].0 + (w[1].0 - w[0].0) * t).abs() < 0.6
            }
        });
        assert!(through_door, "path {p:?} doesn't use the door");
        // a sealed room has no route
        g.block_rect(-0.5, -4.5, 0.5, -3.5, 0.0);
        assert!(g.find_path((0.0, -12.0), (0.0, 1.0), 20_000).is_none());
    }

    #[test]
    fn town_sized_grid_builds_fast() {
        let t0 = std::time::Instant::now();
        let mut g = NavGrid::new(-78.5, -78.5, 78.5, 78.5, 0.5);
        for i in 0..400 {
            let x = -70.0 + (i % 20) as f32 * 7.0;
            let z = -70.0 + (i / 20) as f32 * 7.0;
            g.block_rect(x, z, x + 3.0, z + 0.3, 0.35);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("town grid {}x{} cells, 400 walls: {ms:.2} ms", g.w, g.h);
        assert_eq!(g.w, 314);
        let t1 = std::time::Instant::now();
        let p = g.find_path((-75.0, -75.0), (75.0, 75.0), 200_000).expect("corner to corner");
        println!("corner to corner: {:.0} m, {:.2} ms", path_length(&p), t1.elapsed().as_secs_f64() * 1000.0);
        assert!(path_length(&p) < 230.0);
    }
}
