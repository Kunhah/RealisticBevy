//! Levels painted from the tiles of a sheet.
use super::{LAYER, Paint, Quads, Shared, frame_uv};
use crate::KitSystems;
use avian3d::prelude::*;
use bevy::{light::{NotShadowCaster, NotShadowReceiver}, platform::collections::HashMap, prelude::*};
use std::{collections::BTreeMap, hash::{Hash, Hasher}};
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum Solidity {
    /// Only to look at.
    #[default]
    No,
    /// Walls and floors.
    Walls,
    /// One can jump up through them and stand on top.
    Ledges,
}

/// One layer of tiles. The object's place is the lower left corner of tile 0, 0.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Tiles {
    /// The sheet, a file in the asset folder.
    pub file: String,
    /// How many tiles the sheet has side by side and below each other.
    pub columns: u32,
    pub rows: u32,
    /// How large a tile is in the level.
    pub size: f32,
    /// Those with a higher number are in front.
    pub layer: i32,
    pub solid: Solidity,
    pub color: Color,
    pub smooth: bool,
    pub lit: bool,
    /// What the editor painted, see `Grid`.
    pub cells: String,
}
impl Default for Tiles {
    fn default() -> Self { Self { file: String::new(), columns: 8, rows: 8, size: 1.0, layer: 0, solid: Solidity::Walls, color: Color::WHITE, smooth: false, lit: false, cells: String::new() } }
}

/// Tiles by their row, counted upwards, and column. Read from and written to `Tiles::cells`.
///
/// Every run of tiles side by side is written as its row, its column and the numbers in the sheet: `0 -3 17 18*5 19;`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid(pub BTreeMap<(i32, i32), u16>);
impl Grid {
    pub fn read(text: &str) -> Self {
        let mut out = BTreeMap::new();
        for run in text.split(';') {
            let mut words = run.split_whitespace();
            let (Some(y), Some(mut x)) = (words.next().and_then(|w| w.parse::<i32>().ok()), words.next().and_then(|w| w.parse::<i32>().ok())) else { continue };
            for w in words {
                let (tile, count) = w.split_once('*').map_or((w, 1), |(t, n)| (t, n.parse().unwrap_or(1u32).min(100_000)));
                let Ok(tile) = tile.parse() else { continue };
                for _ in 0..count { out.insert((y, x), tile); x += 1; }
            }
        }
        Self(out)
    }
    pub fn write(&self) -> String {
        let (mut out, mut last, mut same) = (String::new(), None::<(i32, i32, u16)>, 0u32);
        let close = |out: &mut String, same: u32| if same > 1 { out.push_str(&format!("*{same}")); };
        for (&(y, x), &tile) in &self.0 {
            match last {
                Some((ly, lx, lt)) if ly == y && lx + 1 == x && lt == tile => same += 1,
                Some((ly, lx, _)) if ly == y && lx + 1 == x => { close(&mut out, same); out.push_str(&format!(" {tile}")); same = 1; }
                l => { close(&mut out, same); if l.is_some() { out.push(';'); } out.push_str(&format!("{y} {x} {tile}")); same = 1; }
            }
            last = Some((y, x, tile));
        }
        close(&mut out, same);
        out
    }
    pub fn get(&self, x: i32, y: i32) -> Option<u16> { self.0.get(&(y, x)).copied() }
    pub fn set(&mut self, x: i32, y: i32, tile: Option<u16>) { match tile { Some(t) => { self.0.insert((y, x), t); } None => { self.0.remove(&(y, x)); } } }

    /// Fill everything of the same kind that hangs together, at most so far from the start.
    pub fn fill(&mut self, x: i32, y: i32, tile: Option<u16>, reach: i32) {
        let old = self.get(x, y);
        if old == tile { return; }
        let mut list = vec![(x, y)];
        while let Some((a, b)) = list.pop() {
            if (a - x).abs() > reach || (b - y).abs() > reach || self.get(a, b) != old { continue; }
            self.set(a, b, tile);
            list.extend([(a + 1, b), (a - 1, b), (a, b + 1), (a, b - 1)]);
        }
    }
    /// Paint with a block of 3 by 3 tiles for corners, edges and the middle. `first` is its upper left tile. Neighbours
    /// that belong to the same block change along.
    pub fn edge(&mut self, x: i32, y: i32, paint: bool, first: u16, columns: u16) {
        let block = |t: u16| { let (r, c) = ((t / columns) as i32 - (first / columns) as i32, (t % columns) as i32 - (first % columns) as i32); (0..3).contains(&r) && (0..3).contains(&c) };
        if paint { self.set(x, y, Some(first + columns + 1)); } else { self.set(x, y, None); }
        for (a, b) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))) {
            if !self.get(a, b).is_some_and(block) { continue; }
            let same = |dx: i32, dy: i32| self.get(a + dx, b + dy).is_some_and(block);
            let side = |low: bool, high: bool| match (low, high) { (false, true) => 0, (true, false) => 2, _ => 1 };
            let (c, r) = (side(same(-1, 0), same(1, 0)), side(same(0, 1), same(0, -1)));
            self.set(a, b, Some(first + r * columns + c));
        }
    }
    /// Rectangles that cover all tiles, as few as is easy: x, y, width, height.
    pub fn boxes(&self) -> Vec<[i32; 4]> {
        // Runs first, then runs of the same width on top of each other.
        let mut out: Vec<[i32; 4]> = Vec::new();
        let mut open: HashMap<(i32, i32), usize> = HashMap::default();
        for [x, y, w, _] in self.runs() {
            match open.get(&(x, w)).copied().filter(|i| out[*i][1] + out[*i][3] == y) {
                Some(i) => out[i][3] += 1,
                None => { open.insert((x, w), out.len()); out.push([x, y, w, 1]); }
            }
        }
        out
    }
    pub fn runs(&self) -> Vec<[i32; 4]> {
        let mut out: Vec<[i32; 4]> = Vec::new();
        for &(y, x) in self.0.keys() {
            match out.last_mut() { Some(r) if r[1] == y && r[0] + r[2] == x => r[2] += 1, _ => out.push([x, y, 1, 1]) }
        }
        out
    }
    /// Lowest and highest tile.
    pub fn extent(&self) -> Option<(IVec2, IVec2)> {
        self.0.keys().fold(None, |e, &(y, x)| { let p = IVec2::new(x, y); Some(e.map_or((p, p), |(a, b): (IVec2, IVec2)| (a.min(p), b.max(p)))) })
    }
}

/// Tiles are drawn in squares of this many, so that only those that change are made anew.
const CHUNK: i32 = 32;
#[derive(Component, Default)]
struct Chunks(HashMap<IVec2, (u64, Entity)>);

fn draw(
    mut commands: Commands, mut changed: Query<(Entity, &Tiles, Option<&mut Chunks>, Option<&bevy::camera::visibility::RenderLayers>), Changed<Tiles>>, mut removed: RemovedComponents<Tiles>, old: Query<&Chunks, Without<Tiles>>,
    (mut shared, server, mut meshes, mut materials): (ResMut<Shared>, Res<AssetServer>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for e in removed.read() { if let Ok(c) = old.get(e) { for (_, part) in c.0.values() { commands.entity(*part).try_despawn(); } commands.entity(e).try_remove::<Chunks>(); } }
    for (e, t, chunks, layers) in &mut changed {
        let grid = Grid::read(&t.cells);
        let mut parts: HashMap<IVec2, Vec<(IVec2, u16)>> = HashMap::default();
        for (&(y, x), &tile) in &grid.0 { parts.entry(IVec2::new(x.div_euclid(CHUNK), y.div_euclid(CHUNK))).or_default().push((IVec2::new(x, y), tile)); }
        let mut first = Chunks::default();
        let mut owned = chunks;
        let chunks = match &mut owned { Some(c) => &mut **c, None => &mut first };
        chunks.0.retain(|k, (_, part)| { let keep = parts.contains_key(k); if !keep { commands.entity(*part).try_despawn(); } keep });
        for (k, cells) in parts {
            let mut hash = std::hash::DefaultHasher::new();
            (&cells, t.columns, t.rows, t.size.to_bits(), t.layer, &t.file, t.smooth, t.lit, t.color.to_linear().to_f32_array().map(f32::to_bits)).hash(&mut hash);
            let hash = hash.finish();
            if chunks.0.get(&k).is_some_and(|c| c.0 == hash) { continue; }
            let corner = (k * CHUNK).as_vec2() * t.size;
            let mut quads = Quads::default();
            for (at, tile) in cells {
                let low = at.as_vec2() * t.size - corner;
                quads.add(Rect::from_corners(low, low + t.size), frame_uv(t.columns, t.rows, tile as u32));
            }
            let material = shared.material(Paint { file: &t.file, color: t.color, smooth: t.smooth, lit: t.lit, glow: 0.0, sheet: true }, &server, &mut materials);
            let part = commands.spawn((super::Drawing, Unsaved, ChildOf(e), Transform::from_translation(corner.extend(t.layer as f32 * LAYER)), Mesh3d(meshes.add(quads.mesh())), MeshMaterial3d(material), NotShadowCaster, NotShadowReceiver, layers.cloned().unwrap_or_default())).id();
            if let Some((_, old)) = chunks.0.insert(k, (hash, part)) { commands.entity(old).try_despawn(); }
        }
        if owned.is_none() { commands.entity(e).try_insert(first); }
    }
}

/// Can be jumped through from below, and stood on. Also for blocks and pictures with a `Body`.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Ledge;

#[derive(Component)]
struct Walls;
#[derive(Component)]
struct Walled;

fn build(mut commands: Commands, new: Query<(Entity, &Tiles), Or<(Without<Walled>, Changed<Tiles>)>>, old: Query<(Entity, &ChildOf), With<Walls>>) {
    for (e, t) in &new {
        for (wall, parent) in &old { if parent.0 == e { commands.entity(wall).try_despawn(); } }
        commands.entity(e).try_insert(Walled);
        let grid = Grid::read(&t.cells);
        let place = |[x, y, w, h]: [i32; 4]| ((Vec2::new(x as f32, y as f32) + Vec2::new(w as f32, h as f32) * 0.5) * t.size, Vec2::new(w as f32, h as f32) * t.size);
        match t.solid {
            Solidity::No => {}
            Solidity::Walls => for part in grid.boxes().chunks(64) {
                let shapes: Vec<_> = part.iter().map(|b| { let (at, size) = place(*b); (at.extend(0.0), Quat::IDENTITY, Collider::cuboid(size.x, size.y, 1.0)) }).collect();
                commands.spawn((Walls, Unsaved, ChildOf(e), Transform::default(), Visibility::default(), RigidBody::Static, Friction::new(0.5), Collider::compound(shapes)));
            },
            Solidity::Ledges => for run in grid.runs() {
                let (at, size) = place(run);
                let thin = t.size * 0.12;
                commands.spawn((Walls, Ledge, Unsaved, ChildOf(e), Transform::from_translation((at + Vec2::Y * (size.y - thin) * 0.5).extend(0.0)), Visibility::default(), RigidBody::Static, Friction::new(0.5), Collider::cuboid(size.x, thin, 1.0)));
            },
        }
    }
}
fn unbuild(mut commands: Commands, walls: Query<Entity, With<Walls>>, walled: Query<Entity, With<Walled>>) {
    for e in &walls { commands.entity(e).try_despawn(); }
    for e in &walled { commands.entity(e).try_remove::<Walled>(); }
}

pub(crate) struct TilesPlugin;
impl Plugin for TilesPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Tiles>().game_component::<Ledge>().add_systems(Update, (draw.after(KitSystems::React), build.in_set(KitSystems::Prepare).run_if(resource_exists::<Gravity>)))
            .add_systems(OnExit(Mode::Play), unbuild);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_survive_the_text() {
        let mut g = Grid::default();
        for x in -3..9 { g.set(x, 0, Some(17)); g.set(x, -2, Some((x + 3) as u16)); }
        g.set(20, 0, Some(1));
        g.set(4, 0, None);
        let text = g.write();
        assert!(text.contains("17*7"), "{text}");
        assert_eq!(Grid::read(&text), g);
        assert_eq!(Grid::read("").write(), "");
        assert_eq!(Grid::read("nonsense; 1; 2 3 x 7").0, BTreeMap::from([((2, 3), 7)]), "what makes sense is used");
    }

    #[test]
    fn edges_find_their_tiles() {
        // A sheet 8 wide, with the block at its upper left: 0 1 2, 8 9 10, 16 17 18.
        let mut g = Grid::default();
        for x in 0..4 { for y in 0..3 { g.edge(x, y, true, 0, 8); } }
        let row = |g: &Grid, y| (0..4).map(|x| g.get(x, y).unwrap()).collect::<Vec<_>>();
        assert_eq!((row(&g, 2), row(&g, 1), row(&g, 0)), (vec![0, 1, 1, 2], vec![8, 9, 9, 10], vec![16, 17, 17, 18]));
        for y in 0..3 { g.edge(3, y, false, 0, 8); }
        assert_eq!(g.get(2, 1), Some(10), "the middle has become an edge");
    }

    #[test]
    fn few_boxes_cover_everything() {
        let mut g = Grid::default();
        for x in 0..50 { for y in 0..4 { g.set(x, y, Some(0)); } }
        assert_eq!(g.boxes(), [[0, 0, 50, 4]]);
        g.set(10, 3, None);
        let covered: i32 = g.boxes().iter().map(|b| b[2] * b[3]).sum();
        assert_eq!(covered as usize, g.0.len());
        assert_eq!(g.extent(), Some((IVec2::ZERO, IVec2::new(49, 3))));
    }

    #[test]
    fn filling_stays_inside() {
        let mut g = Grid::default();
        for i in 0..6 { for (x, y) in [(i, 0), (i, 5), (0, i), (5, i)] { g.set(x, y, Some(1)); } }
        g.fill(2, 2, Some(7), 50);
        assert_eq!(g.0.values().filter(|t| **t == 7).count(), 16);
        g.fill(100, 100, Some(3), 4);
        assert_eq!(g.0.values().filter(|t| **t == 3).count(), 81, "open space is filled only so far");
    }
}
