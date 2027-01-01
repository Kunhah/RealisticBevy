//! Tiles that paint themselves: caves, rooms, islands and platforms to start from, another one for every seed.
use super::tiles::Grid;
use crate::{build::Plan, sheet::chance};
use bevy::{platform::collections::HashSet, prelude::*};
use noise::{NoiseFn, Perlin};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Caves, Rooms, Islands, Platforms, Hills }
impl Kind {
    pub const ALL: [(Self, &str, &str); 5] = [
        (Self::Caves, "Caves", "Winding hollows in solid rock, all joined"), (Self::Rooms, "Rooms", "Rooms with ways between them. For games seen from above"),
        (Self::Islands, "Islands", "Land with a rough shore"), (Self::Platforms, "Platforms", "Ledges that can be jumped from one to the next"), (Self::Hills, "Hills", "Ground that goes up and down, to run along"),
    ];
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe { pub kind: Kind, pub seed: u32, pub size: IVec2, /** From 0, little, to 1, much of it is solid. */ pub solid: f32, /** Tiles from one bump, hollow or room to the next. */ pub grain: f32 }
impl Default for Recipe { fn default() -> Self { Self { kind: Kind::Caves, seed: 1, size: IVec2::new(48, 28), solid: 0.5, grain: 6.0 } } }

/// The solid squares, counted from the lower left.
pub fn solid(r: &Recipe) -> HashSet<IVec2> {
    let size = r.size.clamp(IVec2::splat(4), IVec2::splat(400));
    let all = || (0..size.y).flat_map(move |y| (0..size.x).map(move |x| IVec2::new(x, y)));
    let edge = |p: IVec2| p.x == 0 || p.y == 0 || p.x == size.x - 1 || p.y == size.y - 1;
    let noise = Perlin::new(r.seed);
    let g = r.grain.max(1.0) as f64;
    let wave = |x: f64, y: f64| noise.get([x / g + 0.31, y / g + 0.17]) * 0.7 + noise.get([x / g * 2.3 + 9.1, y / g * 2.3 + 4.7]) * 0.3;
    match r.kind {
        Kind::Caves => {
            let mut full: HashSet<IVec2> = all().filter(|p| edge(*p) || wave(p.x as f64, p.y as f64) * 1.3 + 0.5 < r.solid.clamp(0.05, 0.95) as f64).collect();
            // Lone squares go, and holes in the rock are filled.
            for _ in 0..2 { let old = full.clone(); for p in all() { if edge(p) { continue; } let n = (-1..=1).flat_map(|x| (-1..=1).map(move |y| IVec2::new(x, y))).filter(|d| *d != IVec2::ZERO && old.contains(&(p + *d))).count(); if n >= 5 { full.insert(p); } else if n <= 2 { full.remove(&p); } } }
            // Every hollow is joined to the largest one. Tiny ones are closed.
            let mut hollows: Vec<Vec<IVec2>> = Vec::new();
            let mut seen: HashSet<IVec2> = default();
            for p in all() {
                if full.contains(&p) || seen.contains(&p) { continue; }
                let (mut one, mut list) = (Vec::new(), vec![p]);
                while let Some(q) = list.pop() { if q.cmplt(IVec2::ZERO).any() || q.cmpge(size).any() || full.contains(&q) || !seen.insert(q) { continue; } one.push(q); list.extend([IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y].map(|d| q + d)); }
                hollows.push(one);
            }
            hollows.sort_by_key(|h| std::cmp::Reverse(h.len()));
            let mut main = if hollows.is_empty() { return full; } else { hollows.remove(0) };
            for h in hollows {
                if h.len() < 9 { full.extend(h); continue; }
                let (a, b) = h.iter().step_by((h.len() / 40).max(1)).flat_map(|a| main.iter().step_by((main.len() / 200).max(1)).map(move |b| (*a, *b))).min_by_key(|(a, b)| (*a - *b).abs().element_sum()).unwrap();
                let mut p = a;
                while p != b { let d = b - p; if d.x.abs() > d.y.abs() { p.x += d.x.signum(); } else { p.y += d.y.signum(); } for o in [IVec2::ZERO, IVec2::Y] { if !edge(p + o) { full.remove(&(p + o)); } } }
                main.extend(h);
            }
            full
        }
        Kind::Rooms => {
            let large = (r.grain * 1.3).round().max(3.0) as u32;
            let count = (size.element_product() as f32 / (r.grain * r.grain * 3.0) * (1.3 - r.solid)).clamp(2.0, 200.0) as u32;
            let plan = Plan::rooms(r.seed, count, ((r.grain * 0.7).round().max(3.0) as u32, large), size, 2, 0.3);
            // Only the rock around them, not everything.
            all().filter(|p| !plan.open(*p) && (-1..=1).any(|x| (-1..=1).any(|y| plan.open(*p + IVec2::new(x, y))))).collect()
        }
        Kind::Islands => all().filter(|p| { let q = (p.as_vec2() + 0.5) / size.as_vec2() * 2.0 - 1.0; wave(p.x as f64, p.y as f64) as f32 * 0.8 + r.solid * 1.6 - q.length_squared() * 1.25 > 0.35 }).collect(),
        Kind::Platforms => {
            let mut full: HashSet<IVec2> = (0..size.x).map(|x| IVec2::new(x, 0)).collect();
            let (mut x, mut y, mut i, mut way) = (1, 2, 0, 1);
            while y < size.y - 2 {
                i += 1;
                let long = 2 + (chance(r.seed, i, 1) * r.grain * (0.4 + r.solid)) as i32;
                for k in 0..long { let p = IVec2::new(x + k * way, y); if p.x >= 0 && p.x < size.x { full.insert(p); } }
                // The next one is never farther than a jump.
                x += way * (long + 1 + (chance(r.seed, i, 2) * 2.5) as i32);
                y += (chance(r.seed, i, 3) * 2.2) as i32 + (i % 2) as i32;
                if x < 1 || x >= size.x - 1 { way = -way; x = x.clamp(1, size.x - 2); y += 2; }
            }
            full
        }
        Kind::Hills => all().filter(|p| { let h = 1.0 + (noise.get([p.x as f64 / g / 1.7 + 0.43, 0.5]) * 0.5 + 0.5) * (size.y - 2) as f64 * (0.3 + r.solid as f64 * 0.7); (p.y as f64) < h }).collect(),
    }
}

/// Painted with one tile, or with the 3 by 3 block for edges and corners.
pub fn paint(r: &Recipe, tile: u16, block: bool, columns: u16) -> Grid {
    let mut g = Grid::default();
    let mut list: Vec<IVec2> = solid(r).into_iter().collect();
    list.sort_by_key(|p| (p.y, p.x));
    let corner = r.size / 2;
    for p in list { let q = p - corner; if block { g.edge(q.x, q.y, true, tile, columns); } else { g.set(q.x, q.y, Some(tile)); } }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caves_are_joined_and_the_same_every_time() {
        for seed in 1..12 {
            let r = Recipe { seed, ..default() };
            let full = solid(&r);
            assert_eq!(full, solid(&r));
            let free: Vec<IVec2> = (0..r.size.y).flat_map(|y| (0..r.size.x).map(move |x| IVec2::new(x, y))).filter(|p| !full.contains(p)).collect();
            assert!(free.len() > 200, "{}", free.len());
            let (mut seen, mut list) = (HashSet::<IVec2>::default(), vec![free[0]]);
            while let Some(p) = list.pop() { if !full.contains(&p) && p.cmpge(IVec2::ZERO).all() && p.cmplt(r.size).all() && seen.insert(p) { list.extend([IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y].map(|d| p + d)); } }
            assert_eq!(seen.len(), free.len(), "seed {seed}: everything can be reached");
        }
        for (kind, name, _) in Kind::ALL { let r = Recipe { kind, ..default() }; let n = solid(&r).len(); assert!(n > 40 && n < 48 * 28, "{name}: {n}"); assert_eq!(paint(&r, 0, true, 8).0.len(), n); }
    }
}
