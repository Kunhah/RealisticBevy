//! Houses and dungeons from a few numbers, and holes for doors and windows in blocks.
use crate::{KitSystems, block::{Block, Shape}, lamp::Lamp, mesh::{Builder, cut}, sheet::chance};
use bevy::{platform::collections::HashSet, prelude::*};
use stillwood::prelude::*;

// ---------------------------------------------------------------- holes

/// A door or window, measured from the middle of the wall.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct Opening { pub at: Vec2, pub size: Vec2, /** A pane that nobody gets through. */ pub glass: bool }
impl Default for Opening { fn default() -> Self { Self { at: Vec2::ZERO, size: Vec2::new(1.0, 1.0), glass: false } } }

/// Cuts holes through the `Block` of the same object, along its thinner side.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Block)]
pub struct Openings { pub list: Vec<Opening> }
impl Default for Openings { fn default() -> Self { Self { list: vec![Opening::default()] } } }

const GLASS: Color = Color::srgba(0.75, 0.88, 0.95, 0.22);

/// The wall seen from its broad side: its length, its thickness, and the turn from there to the block.
fn broad(size: Vec3) -> (f32, f32, Quat) { if size.x >= size.z { (size.x, size.z, Quat::IDENTITY) } else { (size.z, size.x, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)) } }
impl Openings {
    /// The holes in a block of this size, from its lower left corner.
    fn holes(&self, size: Vec3) -> Vec<Rect> { let (long, ..) = broad(size); self.list.iter().map(|o| Rect::from_center_size(o.at + Vec2::new(long, size.y) * 0.5, o.size.max(Vec2::splat(0.01)))).collect() }
    pub fn mesh(&self, size: Vec3) -> Mesh {
        let (long, thick, turn) = broad(size);
        let mut b = Builder::default();
        let low = Vec3::new(-long * 0.5, -size.y * 0.5, 0.0);
        b.wall(low, low + Vec3::X * long, size.y, thick, &self.holes(size), [Color::WHITE; 2]);
        for p in &mut b.pos { *p = (turn * Vec3::from(*p)).to_array(); }
        for n in &mut b.nor { *n = (turn * Vec3::from(*n)).to_array(); }
        b.mesh()
    }
    /// What is left of the block, as boxes: middle and size.
    pub fn boxes(&self, size: Vec3) -> Vec<(Vec3, Vec3)> {
        let (long, thick, turn) = broad(size);
        let holes: Vec<Rect> = self.holes(size).into_iter().zip(&self.list).filter(|h| !h.1.glass).map(|h| h.0).collect();
        cut(Rect::new(0.0, 0.0, long, size.y), &holes).into_iter().map(|r| {
            let at = turn * Vec3::new(r.center().x - long * 0.5, r.center().y - size.y * 0.5, 0.0);
            let s = Vec3::new(r.width(), r.height(), thick);
            (at, if size.x >= size.z { s } else { Vec3::new(s.z, s.y, s.x) })
        }).collect()
    }
}

// ---------------------------------------------------------------- houses

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Roof { #[default] Gable, /** Slopes on all sides. */ Hip, Flat, None }

/// A house that can be entered. Its place is the middle of its floor, and its door is on the side of +Z.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct House {
    /// From side to side and from front to back.
    pub size: Vec2,
    pub floors: u32,
    /// Of one floor.
    pub height: f32,
    pub roof: Roof,
    pub roof_height: f32,
    /// A ceiling below the roof. Without one the uppermost floor is open up to it, and its light is less exact.
    pub ceiling: bool,
    /// How far the roof reaches over the walls.
    pub eaves: f32,
    pub door: Vec2,
    pub window: Vec2,
    /// Metres of wall for each window. 0 has none.
    pub every: f32,
    pub glass: bool,
    /// Steps from floor to floor.
    pub stairs: bool,
    /// Wooden beams at the corners and between the floors.
    pub beams: bool,
    pub wall: Color,
    pub trim: Color,
    pub tiles: Color,
    pub inside: Color,
}
impl Default for House {
    fn default() -> Self {
        Self { size: Vec2::new(8.0, 6.0), floors: 2, height: 2.8, roof: Roof::Gable, roof_height: 2.4, ceiling: true, eaves: 0.5, door: Vec2::new(1.1, 2.1), window: Vec2::new(1.0, 1.2), every: 2.6, glass: true, stairs: true, beams: true,
            wall: Color::srgb(0.82, 0.77, 0.67), trim: Color::srgb(0.32, 0.21, 0.13), tiles: Color::srgb(0.5, 0.24, 0.17), inside: Color::srgb(0.72, 0.68, 0.6) }
    }
}
pub(crate) const THICK: f32 = 0.24;
impl House {
    /// Whether the uppermost floor is closed at its top.
    pub fn covered(&self) -> bool { self.roof == Roof::Flat || self.ceiling }
    /// The solid parts, and the panes.
    pub fn build(&self) -> (Builder, Builder) {
        let (mut b, mut panes) = (Builder::default(), Builder::default());
        let size = self.size.max(Vec2::splat(1.5));
        let (floors, high) = (self.floors.clamp(1, 30), self.height.max(1.8));
        let half = size * 0.5 - THICK * 0.5;
        let top = floors as f32 * high;
        // Stairs go up along the back wall, and every other floor the other way.
        let (steps, wide) = ((high / 0.19).ceil() as u32, 0.95f32.min(size.y * 0.3));
        let run = (steps as f32 * 0.25).min(size.x - 1.4);
        let stairs = self.stairs && floors > 1 && size.x > 3.4 && size.y > 2.8;
        let well = |k: u32| { let x = if k % 2 == 0 { -half.x + 0.5 } else { half.x - 0.5 - run }; Rect::new(x, -size.y * 0.5 + THICK, x + run, -size.y * 0.5 + THICK + wide) };
        // A little over the ground, or grass would show through it.
        b.block(Vec3::new(-size.x * 0.5, -0.4, -size.y * 0.5), Vec3::new(size.x * 0.5, 0.04, size.y * 0.5), self.inside);
        for k in 0..floors {
            let y = k as f32 * high;
            if k > 0 {
                let whole = Rect::from_corners(-size * 0.5 + THICK, size * 0.5 - THICK);
                for r in cut(whole, &if stairs { vec![well(k - 1)] } else { vec![] }) { b.block(Vec3::new(r.min.x, y - 0.18, r.min.y), Vec3::new(r.max.x, y, r.max.y), self.inside); }
            }
            if stairs && k + 1 < floors {
                let w = well(k);
                let (n, tread) = (steps as f32, run / steps as f32);
                for i in 0..steps {
                    let x = if k % 2 == 0 { w.min.x + i as f32 * tread } else { w.max.x - (i + 1) as f32 * tread };
                    b.block(Vec3::new(x, y, w.min.y), Vec3::new(x + tread, y + (i + 1) as f32 / n * high - if i + 1 == steps { 0.002 } else { 0.0 }, w.max.y), self.trim);
                }
            }
            // Front, right, back, left, each seen from outside.
            let c = |x: f32, z: f32| Vec3::new(half.x * x, y, half.y * z);
            let e = |v: Vec3, d: Vec3| v + d * THICK * 0.5;
            for (side, (from, to)) in [(e(c(-1., 1.), Vec3::NEG_X), e(c(1., 1.), Vec3::X)), (e(c(1., 1.), Vec3::NEG_Z), e(c(1., -1.), Vec3::Z)), (e(c(1., -1.), Vec3::X), e(c(-1., -1.), Vec3::NEG_X)), (e(c(-1., -1.), Vec3::Z), e(c(-1., 1.), Vec3::NEG_Z))].into_iter().enumerate() {
                let long = from.distance(to);
                let mut holes = Vec::new();
                let door = side == 0 && k == 0 && self.door.min_element() > 0.1;
                if door { holes.push(Rect::new(long * 0.5 - self.door.x * 0.5, 0.0, long * 0.5 + self.door.x * 0.5, self.door.y.min(high - 0.3))); }
                let count = if self.every > 0.0 { (long / self.every.max(self.window.x + 0.3)).floor() as u32 } else { 0 };
                let sill = ((high - self.window.y) * 0.5 + 0.1).max(0.1);
                for i in 0..count {
                    let x = (i as f32 + 0.5) / count as f32 * long;
                    let r = Rect::from_center_size(Vec2::new(x, sill + self.window.y * 0.5), self.window);
                    // Neither in the door nor behind the stairs.
                    if r.max.y > high - 0.1 || door && (x - long * 0.5).abs() < (self.window.x + self.door.x) * 0.5 + 0.25 || stairs && side == 2 && k + 1 < floors { continue; }
                    holes.push(r);
                    let (along, out) = ((to - from) / long, ((to - from) / long).cross(Vec3::Y));
                    let p = |x: f32, y: f32, o: f32| from + along * x + Vec3::Y * y + out * o;
                    if self.glass { for s in [1.0, -1.0] { let q = [p(r.min.x, r.min.y, 0.0), p(r.max.x, r.min.y, 0.0), p(r.max.x, r.max.y, 0.0), p(r.min.x, r.max.y, 0.0)]; panes.face(&if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, GLASS); } }
                    // The frame, and a cross in it.
                    let t = Vec2::new(0.09, 0.09);
                    for (a, d) in [(Vec2::new(r.min.x, r.min.y), Vec2::new(r.max.x, r.min.y)), (Vec2::new(r.min.x, r.max.y), Vec2::new(r.max.x, r.max.y)), (Vec2::new(r.min.x, r.min.y), Vec2::new(r.min.x, r.max.y)), (Vec2::new(r.max.x, r.min.y), Vec2::new(r.max.x, r.max.y))] { b.stick(p(a.x, a.y, THICK * 0.5), p(d.x, d.y, THICK * 0.5), t, out, self.trim); }
                    b.stick(p(x, r.min.y, 0.0), p(x, r.max.y, 0.0), t * 0.5, out, self.trim);
                    b.stick(p(r.min.x, r.center().y, 0.0), p(r.max.x, r.center().y, 0.0), t * 0.5, out, self.trim);
                }
                if door { let (along, h) = ((to - from) / long, holes[0]); let out = along.cross(Vec3::Y); let p = |x: f32, y: f32| from + along * x + Vec3::Y * y + out * THICK * 0.5; let t = Vec2::new(0.14, 0.14); for (a, d) in [(p(h.min.x, 0.0), p(h.min.x, h.max.y)), (p(h.max.x, 0.0), p(h.max.x, h.max.y)), (p(h.min.x - 0.07, h.max.y), p(h.max.x + 0.07, h.max.y))] { b.stick(a, d, t, out, self.trim); } }
                b.wall(from, to, high, THICK, &holes, [self.wall, self.inside]);
                if self.beams && k > 0 { let out = ((to - from) / long).cross(Vec3::Y) * THICK * 0.5; b.stick(from + out, to + out, Vec2::new(0.16, 0.2), Vec3::Y, self.trim); }
            }
        }
        if self.beams { for (x, z) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] { let p = Vec3::new(x * size.x * 0.5, 0.0, z * size.y * 0.5); b.stick(p, p + Vec3::Y * top, Vec2::splat(0.2), Vec3::X, self.trim); } }
        if self.ceiling && self.roof != Roof::Flat { let h = size * 0.5 - THICK; b.block(Vec3::new(-h.x, top - 0.18, -h.y), Vec3::new(h.x, top, h.y), self.inside); }
        self.cover(&mut b, size, top);
        (b, panes)
    }
    fn cover(&self, b: &mut Builder, size: Vec2, top: f32) {
        let (e, h) = (self.eaves.max(0.0), self.roof_height.max(0.05));
        // The ridge runs along the longer side.
        let long = size.x >= size.y;
        let (l, w) = if long { (size.x * 0.5, size.y * 0.5) } else { (size.y * 0.5, size.x * 0.5) };
        let p = |a: f32, y: f32, c: f32| if long { Vec3::new(a, y, c) } else { Vec3::new(c, y, -a) };
        let drop = e * h / w;
        // A slab with a thickness, given by its upper face.
        let slab = |b: &mut Builder, c: &[Vec3]| {
            let down: Vec<Vec3> = c.iter().map(|v| *v - Vec3::Y * 0.14).collect();
            b.face(c, self.tiles);
            b.face(&down.iter().rev().copied().collect::<Vec<_>>(), self.trim);
            for i in 0..c.len() { let j = (i + 1) % c.len(); b.face(&[down[i], down[j], c[j], c[i]], self.trim); }
        };
        match self.roof {
            Roof::None => {}
            Roof::Flat => {
                let (x, z) = (size.x * 0.5 + e, size.y * 0.5 + e);
                b.block(Vec3::new(-x, top, -z), Vec3::new(x, top + 0.2, z), self.tiles);
                let (r, t) = (0.35, 0.18);
                for (l, h) in [((-x, -z), (x, -z + t)), ((-x, z - t), (x, z)), ((-x, -z + t), (-x + t, z - t)), ((x - t, -z + t), (x, z - t))] { b.block(Vec3::new(l.0, top + 0.2, l.1), Vec3::new(h.0, top + 0.2 + r, h.1), self.wall); }
            }
            Roof::Gable => {
                let (a, y) = (l + e, top + 0.14);
                slab(b, &[p(-a, y - drop, w + e), p(a, y - drop, w + e), p(a, y + h, 0.0), p(-a, y + h, 0.0)]);
                slab(b, &[p(a, y - drop, -w - e), p(-a, y - drop, -w - e), p(-a, y + h, 0.0), p(a, y + h, 0.0)]);
                for s in [1.0, -1.0] {
                    let (o, i) = (l * s, (l - THICK) * s);
                    let tri = |a: f32| [p(a, top, w * s), p(a, top, -w * s), p(a, top + h, 0.0)];
                    b.face(&tri(o), self.wall);
                    let t = tri(i); b.face(&[t[1], t[0], t[2]], self.inside);
                }
            }
            Roof::Hip => {
                let (a, c, y) = (l + e, w + e, top + 0.14);
                let r = (l - w).max(0.0);
                slab(b, &[p(-a, y - drop, c), p(a, y - drop, c), p(r, y + h, 0.0), p(-r, y + h, 0.0)]);
                slab(b, &[p(a, y - drop, -c), p(-a, y - drop, -c), p(-r, y + h, 0.0), p(r, y + h, 0.0)]);
                slab(b, &[p(a, y - drop, c), p(a, y - drop, -c), p(r, y + h, 0.0)]);
                slab(b, &[p(-a, y - drop, -c), p(-a, y - drop, c), p(-r, y + h, 0.0)]);
            }
        }
    }
}

// ---------------------------------------------------------------- dungeons

/// Rooms and ways between them, another one for every seed. Its place is the middle of its floor.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Dungeon {
    pub seed: u32,
    pub rooms: u32,
    /// Squares along a side, of the smallest and the largest room.
    pub smallest: u32,
    pub largest: u32,
    /// Squares on each side of the whole.
    pub extent: UVec2,
    /// Squares.
    pub way: u32,
    /// Ways more than needed to reach every room.
    pub loops: f32,
    /// Metres of one square.
    pub cell: f32,
    pub height: f32,
    pub ceiling: bool,
    /// A lamp in every room, with so many lumens. 0 has none.
    pub lamps: f32,
    pub wall: Color,
    pub floor: Color,
}
impl Default for Dungeon {
    fn default() -> Self { Self { seed: 1, rooms: 9, smallest: 3, largest: 7, extent: UVec2::new(32, 32), way: 1, loops: 0.3, cell: 2.0, height: 3.2, ceiling: false, lamps: 25_000.0, wall: Color::srgb(0.42, 0.4, 0.38), floor: Color::srgb(0.3, 0.28, 0.26) } }
}
/// Squares that can be walked on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan { pub size: IVec2, pub free: HashSet<IVec2>, pub rooms: Vec<IRect> }
impl Plan {
    pub fn open(&self, c: IVec2) -> bool { self.free.contains(&c) }
    /// A point in squares, as metres from the object.
    pub fn place(&self, x: f32, y: f32, cell: f32) -> Vec3 { Vec3::new((x - self.size.x as f32 * 0.5) * cell, 0.0, (y - self.size.y as f32 * 0.5) * cell) }
    pub fn rooms(seed: u32, count: u32, (smallest, largest): (u32, u32), size: IVec2, way: u32, loops: f32) -> Self {
        let mut out = Self { size, ..default() };
        let mut i = 0;
        let mut r = |n: i32| { i += 1; (chance(seed, i, 77) * n.max(1) as f32) as i32 };
        let (small, large) = (smallest.clamp(2, 60) as i32, largest.max(smallest).clamp(2, 60) as i32);
        for _ in 0..count.min(400) * 12 {
            if out.rooms.len() as u32 >= count { break; }
            let s = IVec2::new(small + r(large - small + 1), small + r(large - small + 1));
            let room = size - s - 2;
            if room.min_element() < 1 { continue; }
            let at = IVec2::new(1 + r(room.x), 1 + r(room.y));
            let new = IRect::from_corners(at, at + s);
            if out.rooms.iter().any(|o| !new.inflate(2).intersect(*o).is_empty()) { continue; }
            out.rooms.push(new);
        }
        for r in &out.rooms { for y in r.min.y..r.max.y { for x in r.min.x..r.max.x { out.free.insert(IVec2::new(x, y)); } } }
        // The next room is always joined to the nearest that can be reached already.
        let middle = |r: &IRect| (r.min + r.max) / 2;
        let mut joined = vec![0usize];
        let mut links = Vec::new();
        while joined.len() < out.rooms.len() {
            let (a, b, _) = joined.iter().flat_map(|a| (0..out.rooms.len()).filter(|b| !joined.contains(b)).map(|b| (*a, b, (middle(&out.rooms[*a]) - middle(&out.rooms[b])).abs().element_sum())).collect::<Vec<_>>()).min_by_key(|l| l.2).unwrap();
            joined.push(b); links.push((a, b));
        }
        for a in 0..out.rooms.len() { for b in 0..a { let far = (middle(&out.rooms[a]) - middle(&out.rooms[b])).abs().element_sum(); if far < size.max_element() / 2 && !links.contains(&(a, b)) && !links.contains(&(b, a)) && chance(seed, a as u32 * 64 + b as u32, 5) < loops * 0.35 { links.push((a, b)); } } }
        for (n, (a, b)) in links.into_iter().enumerate() {
            let (mut p, to) = (middle(&out.rooms[a]), middle(&out.rooms[b]));
            let first = chance(seed, n as u32, 9) < 0.5;
            let mut dig = |p: IVec2| for x in 0..way.max(1) as i32 { for y in 0..way.max(1) as i32 { let q = (p + IVec2::new(x, y)).clamp(IVec2::ONE, size - 2); out.free.insert(q); } };
            for axis in if first { [0, 1] } else { [1, 0] } { while p[axis] != to[axis] { dig(p); p[axis] += (to[axis] - p[axis]).signum(); } }
            dig(p);
        }
        out
    }
}
impl Dungeon {
    /// All that can be walked on, as the middle and size of one box.
    pub fn space(&self) -> Option<(Vec3, Vec3)> {
        let plan = self.plan();
        let (low, high) = plan.free.iter().fold((IVec2::MAX, IVec2::MIN), |(l, h), c| (l.min(*c), h.max(*c + 1)));
        if low.x > high.x { return None; }
        let (cell, tall) = (self.cell.max(0.5), self.height.max(0.5));
        let (a, b) = (plan.place(low.x as f32, low.y as f32, cell) - Vec3::splat(0.08).with_y(0.08), plan.place(high.x as f32, high.y as f32, cell) + Vec3::new(0.08, tall + 0.08, 0.08));
        Some(((a + b) * 0.5, b - a))
    }
    pub fn plan(&self) -> Plan { Plan::rooms(self.seed, self.rooms, (self.smallest, self.largest), self.extent.clamp(UVec2::splat(6), UVec2::splat(200)).as_ivec2(), self.way, self.loops) }
    pub fn build(&self, plan: &Plan) -> Builder {
        let mut b = Builder::default();
        let (cell, high) = (self.cell.max(0.5), self.height.max(0.5));
        let roof = if self.ceiling { high + 0.2 } else { high };
        let p = |x: i32, y: i32, h: f32| plan.place(x as f32, y as f32, cell) + Vec3::Y * h;
        let mut cells: Vec<IVec2> = plan.free.iter().copied().collect();
        cells.sort_by_key(|c| (c.y, c.x));
        // Runs of squares share one face, so that there are few.
        let mut runs: Vec<(IVec2, i32)> = Vec::new();
        for c in &cells { match runs.last_mut() { Some((f, n)) if f.y == c.y && f.x + *n == c.x => *n += 1, _ => runs.push((*c, 1)) } }
        for (c, n) in runs {
            let (x, x2, y, y2) = (c.x, c.x + n, c.y, c.y + 1);
            // A little over the ground, as in houses.
            b.face(&[p(x, y2, 0.04), p(x2, y2, 0.04), p(x2, y, 0.04), p(x, y, 0.04)], self.floor);
            if self.ceiling {
                b.face(&[p(x, y, high), p(x2, y, high), p(x2, y2, high), p(x, y2, high)], self.wall);
                // Seen from above, and so that the sun stays outside.
                b.face(&[p(x, y2, roof), p(x2, y2, roof), p(x2, y, roof), p(x, y, roof)], self.wall);
            }
        }
        let thick = Vec3::splat(0.0).with_x((cell * 0.12).clamp(0.1, 0.5));
        // Walls between free squares and solid ones, joined along their way.
        for (way, side) in [(IVec2::X, IVec2::Y), (IVec2::X, IVec2::NEG_Y), (IVec2::Y, IVec2::X), (IVec2::Y, IVec2::NEG_X)] {
            for c in &cells {
                let edge = |c: IVec2| plan.open(c) && !plan.open(c + side);
                if !edge(*c) || edge(*c - way) { continue; }
                let mut n = 1;
                while edge(*c + way * n) { n += 1; }
                let shift = |v: IVec2| if side.x + side.y > 0 { v + side } else { v };
                let (from, to) = (shift(*c), shift(*c + way * n));
                let out = Vec3::new(side.x as f32, 0.0, side.y as f32) * thick.x;
                let long = Vec3::new(way.x as f32, 0.0, way.y as f32) * thick.x;
                // Longer at both ends, so that corners are closed.
                let (a, z) = (p(from.x, from.y, 0.0) - long, p(to.x, to.y, roof) + long + out);
                b.block(a.min(z).with_y(-0.2), a.max(z), self.wall);
            }
        }
        b
    }
}

// ---------------------------------------------------------------- showing them

#[derive(Component)]
struct PartOf(Entity);
#[derive(Resource, Default)]
struct Paint { solid: Option<Handle<StandardMaterial>>, glass: Option<Handle<StandardMaterial>> }

fn show(
    mut commands: Commands, houses: Query<(Entity, &House), Changed<House>>, dungeons: Query<(Entity, &Dungeon), Changed<Dungeon>>, parts: Query<(Entity, &PartOf)>, has: Query<(), Or<(With<House>, With<Dungeon>)>>,
    mut gone: (RemovedComponents<House>, RemovedComponents<Dungeon>), old: Query<&Mesh3d>, (mut paint, mut meshes, mut materials): (ResMut<Paint>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for e in gone.0.read().chain(gone.1.read()) { if !has.contains(e) && let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(); } }
    for (e, of) in &parts { if !has.contains(of.0) { commands.entity(e).try_despawn(); } }
    if houses.is_empty() && dungeons.is_empty() { return; }
    let solid = paint.solid.get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: 0.9, reflectance: 0.3, ..default() })).clone();
    let glass = paint.glass.get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: 0.05, reflectance: 0.6, alpha_mode: AlphaMode::Blend, ..default() })).clone();
    let dress = |e: Entity, b: Builder, commands: &mut Commands, meshes: &mut Assets<Mesh>| {
        for (p, of) in &parts { if of.0 == e { commands.entity(p).try_despawn(); } }
        if let Ok(m) = old.get(e) { meshes.remove(&m.0); }
        commands.entity(e).try_insert((Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(solid.clone()))).try_remove::<bevy::camera::primitives::Aabb>();
    };
    for (e, h) in &houses {
        let (b, panes) = h.build();
        dress(e, b, &mut commands, &mut meshes);
        // Glass does not stop light, and is not solid for the sun's shadow.
        if !panes.is_empty() { commands.spawn((PartOf(e), Unsaved, ChildOf(e), Transform::default(), Mesh3d(meshes.add(panes.mesh())), MeshMaterial3d(glass.clone()), bevy::light::NotShadowCaster)); }
    }
    for (e, d) in &dungeons {
        let plan = d.plan();
        dress(e, d.build(&plan), &mut commands, &mut meshes);
        if d.lamps > 0.0 { for r in &plan.rooms { let m = (r.min + r.max).as_vec2() * 0.5; commands.spawn((PartOf(e), Unsaved, ChildOf(e), Transform::from_translation(plan.place(m.x, m.y, d.cell) + Vec3::Y * (d.height - 0.5)), Lamp { lumens: d.lamps, range: r.size().max_element() as f32 * d.cell + 3.0, flicker: 0.15, color: Color::srgb(1.0, 0.72, 0.42), ..default() })); } }
    }
}

/// The shape with holes that a block was given. Any other means that the block has made itself anew.
#[derive(Component)]
struct Pierced(AssetId<Mesh>);

/// Holes in blocks, whenever these have been given their plain shape.
fn pierce(mut commands: Commands, all: Query<(Entity, Ref<Block>, Ref<Openings>, &Mesh3d, Option<&Pierced>)>, mut removed: RemovedComponents<Openings>, mut blocks: Query<&mut Block, Without<Openings>>,
    parts: Query<(Entity, &PartOf)>, (mut paint, mut meshes, mut materials): (ResMut<Paint>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>)) {
    for e in removed.read() { if let Ok(mut b) = blocks.get_mut(e) { b.set_changed(); } for (p, of) in &parts { if of.0 == e { commands.entity(p).try_despawn(); } } }
    for (e, b, o, mesh, done) in &all {
        if b.shape != Shape::Box || !b.is_changed() && !o.is_changed() && done.is_some_and(|d| d.0 == mesh.0.id()) { continue; }
        for (p, of) in &parts { if of.0 == e { commands.entity(p).try_despawn(); } }
        let new = meshes.add(o.mesh(b.size));
        commands.entity(e).try_insert((Pierced(new.id()), Mesh3d(new))).try_remove::<bevy::camera::primitives::Aabb>();
        let (_, _, turn) = broad(b.size);
        for w in o.list.iter().filter(|w| w.glass) {
            let glass = paint.glass.get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: 0.05, reflectance: 0.6, alpha_mode: AlphaMode::Blend, ..default() })).clone();
            let mut pane = Builder::default();
            pane.boxed(Transform::from_translation(turn * w.at.extend(0.0)).with_rotation(turn), w.size.extend(0.03), GLASS);
            commands.spawn((PartOf(e), Unsaved, ChildOf(e), Transform::default(), Mesh3d(meshes.add(pane.mesh())), MeshMaterial3d(glass), bevy::light::NotShadowCaster));
        }
    }
}

pub(crate) struct BuildPlugin;
impl Plugin for BuildPlugin {
    fn build(&self, app: &mut App) { app.init_resource::<Paint>().register_type::<Opening>().game_component::<Openings>().game_component::<House>().game_component::<Dungeon>().add_systems(Update, (show, pierce.after(crate::block::show)).before(KitSystems::Prepare)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_room_can_be_reached() {
        for seed in 0..30 {
            let plan = Dungeon { seed, ..default() }.plan();
            assert!(plan.rooms.len() >= 5, "{}", plan.rooms.len());
            let (mut seen, mut list) = (HashSet::<IVec2>::default(), vec![plan.rooms[0].min]);
            while let Some(c) = list.pop() { if plan.open(c) && seen.insert(c) { list.extend([IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y].map(|d| c + d)); } }
            assert_eq!(seen.len(), plan.free.len(), "seed {seed}");
            assert!(plan.free.iter().all(|c| c.cmpge(IVec2::ONE).all() && c.cmplt(plan.size - 1).all()));
        }
    }
    #[test]
    fn houses_and_holes_have_their_shape() {
        for roof in [Roof::Gable, Roof::Hip, Roof::Flat, Roof::None] { for size in [Vec2::new(8.0, 6.0), Vec2::new(4.0, 9.0)] {
            let (b, panes) = House { roof, size, ..default() }.build();
            assert!(!b.is_empty() && !panes.is_empty() && b.pos.iter().flatten().chain(b.nor.iter().flatten()).all(|v| v.is_finite()));
        } }
        let o = Openings { list: vec![Opening { at: Vec2::new(0.0, -0.45), size: Vec2::new(1.0, 2.1), glass: false }, Opening { at: Vec2::new(1.5, 0.0), glass: true, ..default() }] };
        for size in [Vec3::new(5.0, 3.0, 0.2), Vec3::new(0.2, 3.0, 5.0)] {
            let left: f32 = o.boxes(size).iter().map(|b| b.1.element_product()).sum();
            assert!((left - (15.0 - 2.1) * 0.2).abs() < 1e-3, "panes stay solid: {left}");
        }
    }
}
