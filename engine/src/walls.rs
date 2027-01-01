//! Solid surfaces for the light that is baked: triangles, sorted so that a ray finds the nearest one quickly.
use bevy::prelude::*;

/// A piece of a wall. Its corners are counted against the clock, seen from outside.
#[derive(Clone, Copy, Debug)]
pub struct Tri { pub at: [Vec3; 3], /** Linear. */ pub color: Vec3 }

#[derive(Clone, Copy, Debug)]
struct Node { low: Vec3, high: Vec3, /** The first triangle, or the second child. The first one follows its parent. */ first: u32, /** 0 has children. */ count: u32 }

#[derive(Clone, Debug, Default)]
pub struct Walls { tris: Vec<Tri>, nodes: Vec<Node> }

/// What a ray met first.
#[derive(Clone, Copy, Debug)]
pub struct Hit { pub far: f32, /** Toward where the ray came from. */ pub normal: Vec3, pub color: Vec3, /** Seen from inside the solid. */ pub behind: bool }

impl Walls {
    pub fn new(tris: Vec<Tri>) -> Self {
        let mut w = Self { tris, nodes: Vec::new() };
        w.tris.retain(|t| (t.at[1] - t.at[0]).cross(t.at[2] - t.at[0]).length_squared() > 1e-12);
        if !w.tris.is_empty() { let n = w.tris.len(); w.split(0, n); }
        w
    }
    pub fn is_empty(&self) -> bool { self.tris.is_empty() }
    fn split(&mut self, from: usize, to: usize) {
        let part = &mut self.tris[from..to];
        let (mut low, mut high, mut near, mut far) = (Vec3::MAX, Vec3::MIN, Vec3::MAX, Vec3::MIN);
        for t in part.iter() { for p in t.at { (low, high) = (low.min(p), high.max(p)); } let m = (t.at[0] + t.at[1] + t.at[2]) / 3.0; (near, far) = (near.min(m), far.max(m)); }
        let me = self.nodes.len();
        self.nodes.push(Node { low, high, first: from as u32, count: (to - from) as u32 });
        if to - from <= 4 { return; }
        let axis = (far - near).max_position();
        let middle = (to - from) / 2;
        part.select_nth_unstable_by(middle, |a, b| (a.at[0][axis] + a.at[1][axis] + a.at[2][axis]).total_cmp(&(b.at[0][axis] + b.at[1][axis] + b.at[2][axis])));
        self.nodes[me].count = 0;
        self.split(from, from + middle);
        self.nodes[me].first = self.nodes.len() as u32;
        self.split(from + middle, to);
    }
    fn walk(&self, from: Vec3, dir: Vec3, mut far: f32, any: bool) -> Option<(f32, usize)> {
        if self.nodes.is_empty() { return None; }
        let over = Vec3::new(1.0 / if dir.x == 0.0 { 1e-9 } else { dir.x }, 1.0 / if dir.y == 0.0 { 1e-9 } else { dir.y }, 1.0 / if dir.z == 0.0 { 1e-9 } else { dir.z });
        let mut found = None;
        let (mut stack, mut n) = ([0u32; 48], 1);
        while n > 0 {
            n -= 1;
            let i = stack[n] as usize;
            let node = self.nodes[i];
            let (a, b) = ((node.low - from) * over, (node.high - from) * over);
            let (enter, leave) = (a.min(b).max_element().max(0.0), a.max(b).min_element().min(far));
            if enter > leave + 1e-5 { continue; }
            if node.count == 0 { if n + 2 <= 48 { stack[n] = node.first; stack[n + 1] = i as u32 + 1; n += 2; } continue; }
            for k in node.first as usize..(node.first + node.count) as usize {
                let t = &self.tris[k];
                let (e1, e2) = (t.at[1] - t.at[0], t.at[2] - t.at[0]);
                let p = dir.cross(e2);
                let det = e1.dot(p);
                if det.abs() < 1e-9 { continue; }
                let s = from - t.at[0];
                let u = s.dot(p) / det;
                let q = s.cross(e1);
                let v = dir.dot(q) / det;
                // A little over the edge, so that no light gets through the seams.
                if u < -1e-4 || v < -1e-4 || u + v > 1.0002 { continue; }
                let d = e2.dot(q) / det;
                if d > 1e-4 && d < far { far = d; found = Some((d, k)); if any { return found; } }
            }
        }
        found
    }
    pub fn hit(&self, from: Vec3, dir: Vec3, far: f32) -> Option<Hit> {
        let (far, k) = self.walk(from, dir, far, false)?;
        let t = &self.tris[k];
        let n = (t.at[1] - t.at[0]).cross(t.at[2] - t.at[0]).normalize_or(Vec3::Y);
        let behind = n.dot(dir) > 0.0;
        Some(Hit { far, normal: if behind { -n } else { n }, color: t.color, behind })
    }
    pub fn blocked(&self, from: Vec3, dir: Vec3, far: f32) -> bool { self.walk(from, dir, far, true).is_some() }
    /// Everything that decides what is baked.
    pub fn numbers(&self) -> impl Iterator<Item = f32> + '_ { self.tris.iter().flat_map(|t| t.at.into_iter().chain([t.color]).flat_map(|v| v.to_array())) }
}

/// The twelve triangles of a box.
pub fn boxed(place: Transform, size: Vec3, color: Vec3) -> Vec<Tri> {
    let h = size * 0.5;
    let p = |x: f32, y: f32, z: f32| place.transform_point(Vec3::new(x * h.x, y * h.y, z * h.z));
    let c = [p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.), p(-1., -1., -1.), p(1., -1., -1.), p(1., 1., -1.), p(-1., 1., -1.)];
    [[0, 1, 2, 3], [5, 4, 7, 6], [1, 5, 6, 2], [4, 0, 3, 7], [3, 2, 6, 7], [4, 5, 1, 0]].into_iter().flat_map(|f| { let [a, b, d, e] = f.map(|i| c[i]); [Tri { at: [a, b, d], color }, Tri { at: [a, d, e], color }] }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rays_find_the_nearest_wall() {
        let mut all = Vec::new();
        for i in 0..200 { let f = i as f32; all.extend(boxed(Transform::from_xyz((f * 7.3) % 40.0 - 20.0, (f * 3.1) % 12.0, (f * 5.7) % 40.0 - 20.0).with_rotation(Quat::from_rotation_y(f)), Vec3::new(1.0, 2.0, 0.5), Vec3::splat(0.5))); }
        let w = Walls::new(all.clone());
        for i in 0..400 {
            let f = i as f32;
            let (from, dir) = (Vec3::new((f * 1.7) % 50.0 - 25.0, (f * 0.9) % 14.0, 25.0), Vec3::new((f * 0.37).sin(), (f * 0.51).sin() * 0.4, -1.0).normalize());
            // Looking at each one by itself must give the same.
            let plain = all.iter().filter_map(|t| Walls::new(vec![*t]).hit(from, dir, 100.0)).map(|h| h.far).min_by(f32::total_cmp);
            let quick = w.hit(from, dir, 100.0).map(|h| h.far);
            assert_eq!(plain.is_some(), quick.is_some(), "{i}");
            if let (Some(a), Some(b)) = (plain, quick) { assert!((a - b).abs() < 1e-3, "{i}: {a} {b}"); }
            assert_eq!(w.blocked(from, dir, 100.0), quick.is_some());
        }
        let inside = Walls::new(boxed(Transform::IDENTITY, Vec3::splat(2.0), Vec3::ONE)).hit(Vec3::ZERO, Vec3::X, 9.0).unwrap();
        assert!(inside.behind && (inside.far - 1.0).abs() < 1e-5 && inside.normal == Vec3::NEG_X);
    }
}
