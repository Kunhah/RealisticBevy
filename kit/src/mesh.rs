//! Builds the shapes of paths, houses and dungeons from boxes, plates and tubes, with a colour at every corner.
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}, prelude::*};

#[derive(Clone, Debug, Default)]
pub struct Builder { pub pos: Vec<[f32; 3]>, pub nor: Vec<[f32; 3]>, pub uv: Vec<[f32; 2]>, pub color: Vec<[f32; 4]>, pub index: Vec<u32> }

impl Builder {
    pub fn is_empty(&self) -> bool { self.index.is_empty() }
    /// A flat face with its corners counted against the clock, seen from outside. The texture repeats every metre.
    pub fn face(&mut self, corners: &[Vec3], color: Color) {
        let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or(Vec3::Y);
        let x = if n.y.abs() > 0.9 { Vec3::X } else { Vec3::Y.cross(n).normalize_or(Vec3::X) };
        let (first, y, c) = (self.pos.len() as u32, n.cross(x), color.to_linear().to_f32_array());
        for p in corners { self.pos.push(p.to_array()); self.nor.push(n.to_array()); self.uv.push([p.dot(x), -p.dot(y)]); self.color.push(c); }
        for i in 1..corners.len() as u32 - 1 { self.index.extend([first, first + i, first + i + 1]); }
    }
    pub fn boxed(&mut self, place: Transform, size: Vec3, color: Color) {
        let h = size * 0.5;
        let p = |x: f32, y: f32, z: f32| place.transform_point(Vec3::new(x * h.x, y * h.y, z * h.z));
        let c = [p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.), p(-1., -1., -1.), p(1., -1., -1.), p(1., 1., -1.), p(-1., 1., -1.)];
        for f in [[0, 1, 2, 3], [5, 4, 7, 6], [1, 5, 6, 2], [4, 0, 3, 7], [3, 2, 6, 7], [4, 5, 1, 0]] { self.face(&f.map(|i| c[i]), color); }
    }
    /// From one corner to the opposite one.
    pub fn block(&mut self, low: Vec3, high: Vec3, color: Color) { if (high - low).min_element() > 1e-4 { self.boxed(Transform::from_translation((low + high) * 0.5), high - low, color); } }
    /// A stick between two points.
    pub fn stick(&mut self, a: Vec3, b: Vec3, thick: Vec2, up: Vec3, color: Color) {
        let way = b - a;
        if way.length() < 1e-4 { return; }
        let turn = Transform::default().looking_to(way, if way.normalize().dot(up).abs() > 0.99 { Vec3::X } else { up }).rotation;
        self.boxed(Transform::from_translation((a + b) * 0.5).with_rotation(turn), Vec3::new(thick.x, thick.y, way.length()), color);
    }
    /// A round tube along points.
    pub fn tube(&mut self, points: &[Vec3], radius: impl Fn(usize) -> f32, sides: u32, closed: bool, color: Color) {
        if points.len() < 2 { return; }
        let (first, n, c) = (self.pos.len() as u32, points.len(), color.to_linear().to_f32_array());
        let way = |i: usize| { let (a, b) = if closed { (points[(i + n - 1) % n], points[(i + 1) % n]) } else { (points[i.max(1) - 1], points[(i + 1).min(n - 1)]) }; (b - a).normalize_or(Vec3::Z) };
        let mut side = way(0).any_orthonormal_vector();
        let mut far = 0.0;
        for i in 0..n {
            let w = way(i);
            // Carried along, so that the tube does not twist.
            side = (side - w * side.dot(w)).normalize_or(w.any_orthonormal_vector());
            let (other, r) = (w.cross(side), radius(i));
            if i > 0 { far += points[i].distance(points[i - 1]); }
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                let out = side * a.cos() + other * a.sin();
                self.pos.push((points[i] + out * r).to_array()); self.nor.push(out.to_array()); self.uv.push([k as f32 / sides as f32, far]); self.color.push(c);
            }
        }
        for i in 0..(if closed { n } else { n - 1 }) as u32 { for k in 0..sides {
            let (a, b) = (first + i * (sides + 1) + k, first + (i + 1) % n as u32 * (sides + 1) + k);
            self.index.extend([a, a + 1, b, b, a + 1, b + 1]);
        } }
    }
    /// A sheet of points in rows: a road, a river, a net. Seen from above, rows go ahead and columns to the right.
    pub fn sheet(&mut self, rows: &[Vec<Vec3>], uv: impl Fn(usize, usize) -> Vec2, color: impl Fn(usize, usize) -> Color, closed: bool) {
        let (Some(columns), first) = (rows.first().map(Vec::len), self.pos.len() as u32) else { return };
        let n = rows.len();
        for (r, row) in rows.iter().enumerate() { for (c, p) in row.iter().enumerate() {
            let (a, b) = if closed { (&rows[(r + n - 1) % n], &rows[(r + 1) % n]) } else { (&rows[r.max(1) - 1], &rows[(r + 1).min(n - 1)]) };
            let normal = (row[(c + 1).min(columns - 1)] - row[c.max(1) - 1]).cross(b[c] - a[c]).normalize_or(Vec3::Y);
            self.pos.push(p.to_array()); self.nor.push(normal.to_array()); self.uv.push(uv(r, c).to_array()); self.color.push(color(r, c).to_linear().to_f32_array());
        } }
        for r in 0..if closed { n } else { n - 1 } { for c in 0..columns - 1 {
            let (a, b) = (first + (r * columns + c) as u32, first + ((r + 1) % n * columns + c) as u32);
            self.index.extend([a, a + 1, b, b, a + 1, b + 1]);
        } }
    }
    /// A plate that stands from `a` to `b`, `high` metres up and `thick`, with holes. Holes are measured from `a` along
    /// the wall and up. Whatever sticks out of the wall is cut off.
    pub fn wall(&mut self, a: Vec3, b: Vec3, high: f32, thick: f32, holes: &[Rect], colors: [Color; 2]) {
        let long = a.distance(b);
        if long < 1e-4 || high < 1e-4 { return; }
        let (along, whole) = ((b - a) / long, Rect::new(0.0, 0.0, long, high));
        let out = along.cross(Vec3::Y) * thick * 0.5;
        let p = |x: f32, y: f32, side: f32| a + along * x + Vec3::Y * y + out * side;
        let holes: Vec<Rect> = holes.iter().map(|h| h.intersect(whole)).filter(|h| h.width() > 1e-3 && h.height() > 1e-3).collect();
        for r in cut(whole, &holes) {
            self.face(&[p(r.min.x, r.min.y, 1.0), p(r.max.x, r.min.y, 1.0), p(r.max.x, r.max.y, 1.0), p(r.min.x, r.max.y, 1.0)], colors[0]);
            self.face(&[p(r.max.x, r.min.y, -1.0), p(r.min.x, r.min.y, -1.0), p(r.min.x, r.max.y, -1.0), p(r.max.x, r.max.y, -1.0)], colors[1]);
        }
        let mut rim = |r: Rect, turned: bool, floor: bool| {
            let (l, h) = (r.min, r.max);
            let mut face = |x0: f32, y0: f32, x1: f32, y1: f32| { let (s, t) = if turned { (-1.0, 1.0) } else { (1.0, -1.0) }; self.face(&[p(x0, y0, s), p(x1, y1, s), p(x1, y1, t), p(x0, y0, t)], colors[0]); };
            // Counted so that they are seen from outside of the wall's matter.
            if floor { face(h.x, l.y, l.x, l.y); }
            face(l.x, h.y, h.x, h.y); face(l.x, l.y, l.x, h.y); face(h.x, h.y, h.x, l.y);
        };
        rim(whole, false, true);
        for h in &holes { rim(*h, true, h.min.y > 1e-3); }
    }
    pub fn mesh(self) -> Mesh {
        // Bevy warns about meshes with nothing in them.
        let mut b = self;
        if b.pos.is_empty() { b.pos = vec![[0.0; 3]; 3]; b.nor = vec![[0.0, 1.0, 0.0]; 3]; b.uv = vec![[0.0; 2]; 3]; b.color = vec![[0.0; 4]; 3]; b.index = vec![0, 1, 2]; }
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, b.color).with_inserted_indices(Indices::U32(b.index))
    }
}

/// What is left of a rectangle without its holes, as few rectangles.
pub fn cut(whole: Rect, holes: &[Rect]) -> Vec<Rect> {
    let mut list = vec![whole];
    for h in holes {
        list = list.into_iter().flat_map(|r| {
            let i = r.intersect(*h);
            if i.width() <= 1e-4 || i.height() <= 1e-4 { return vec![r]; }
            [Rect::new(r.min.x, r.min.y, i.min.x, r.max.y), Rect::new(i.max.x, r.min.y, r.max.x, r.max.y), Rect::new(i.min.x, r.min.y, i.max.x, i.min.y), Rect::new(i.min.x, i.max.y, i.max.x, r.max.y)]
                .into_iter().filter(|r| r.width() > 1e-4 && r.height() > 1e-4).collect()
        }).collect();
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Six times the volume that a closed shape holds, if all its faces look outward.
    fn volume(b: &Builder) -> f32 { b.index.chunks(3).map(|t| { let [x, y, z] = [t[0], t[1], t[2]].map(|i| Vec3::from(b.pos[i as usize])); x.dot(y.cross(z)) }).sum::<f32>() / 6.0 }
    #[test]
    fn walls_are_closed_and_have_their_holes() {
        let mut b = Builder::default();
        b.wall(Vec3::new(1.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), 3.0, 0.2, &[], [Color::WHITE; 2]);
        assert!((volume(&b) - 2.4).abs() < 1e-3, "{}", volume(&b));
        let mut b = Builder::default();
        b.wall(Vec3::ZERO, Vec3::new(0.0, 0.0, -4.0), 3.0, 0.2, &[Rect::new(1.0, 1.0, 2.0, 2.0), Rect::new(2.5, 0.0, 3.5, 2.0), Rect::new(-3.0, -1.0, 0.2, 0.5)], [Color::WHITE; 2]);
        // The last hole reaches over the corner, so the rim there covers nothing: only the matter counts.
        assert!((volume(&b) - (12.0 - 1.0 - 2.0 - 0.1) * 0.2).abs() < 0.08, "{}", volume(&b));
        let mut b = Builder::default();
        b.boxed(Transform::from_xyz(3.0, 1.0, 0.0).with_rotation(Quat::from_rotation_y(0.4)), Vec3::new(1.0, 2.0, 3.0), Color::WHITE);
        assert!((volume(&b) - 6.0).abs() < 1e-3, "{}", volume(&b));
    }
    #[test]
    fn tubes_look_outward() {
        let mut b = Builder::default();
        let points: Vec<Vec3> = (0..24).map(|i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; Vec3::new(a.cos(), 0.0, a.sin()) * 2.0 }).collect();
        b.tube(&points, |_| 0.2, 12, true, Color::WHITE);
        let v = volume(&b);
        assert!((v - 0.04 * std::f32::consts::PI * 2.0 * std::f32::consts::PI * 2.0).abs() < 0.2, "{v}");
    }
}
