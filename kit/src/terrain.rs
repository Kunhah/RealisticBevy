//! Ground to shape with brushes: hills, valleys and four colours of paint. The editor has the brushes; the game reads
//! its height with `Field::height`. It is solid while the game runs.
use crate::{KitSystems, landscape::Landscape};
use avian3d::prelude::*;
use bevy::{asset::RenderAssetUsages, camera::primitives::Aabb, mesh::{Indices, PrimitiveTopology}, prelude::*};
use stillwood::prelude::*;

/// The object's place is the middle of the ground. Turning and scaling have no effect on what is solid.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Terrain {
    /// Metres along each side, up to 256.
    pub size: f32,
    /// Squares along each side, up to 512.
    pub cells: u32,
    /// What it was generated from last.
    pub plan: Landscape,
    /// Written by the brushes, see `Field`. Empty is flat.
    pub heights: String,
    /// The same for paint. Empty is grass everywhere.
    pub paint: String,
}
impl Default for Terrain { fn default() -> Self { Self { size: 128.0, cells: 128, plan: Landscape::default(), heights: String::new(), paint: String::new() } } }

/// What the paints are called. Where there is none of them, grass grows.
pub const PAINTS: [&str; 4] = ["Earth", "Rock", "Sand", "Snow"];
const GRASS: Vec3 = Vec3::new(0.085, 0.125, 0.04);
const COLORS: [Vec3; 4] = [Vec3::new(0.14, 0.09, 0.05), Vec3::new(0.2, 0.19, 0.175), Vec3::new(0.42, 0.33, 0.2), Vec3::new(0.78, 0.81, 0.86)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush { Raise, Lower, Smooth, Flatten, Paint(usize), Erase,
    /// A worn track: smoothed and painted with earth.
    Path,
}

/// The unpacked ground of a `Terrain` on the same entity.
#[derive(Component, Clone)]
pub struct Field {
    pub(crate) size: f32,
    /// Points along each side, one more than squares.
    points: usize,
    pub heights: Vec<f32>,
    pub paint: Vec<[u8; 4]>,
    /// The texts this was read from or written to.
    text: (String, String),
    mesh: Handle<Mesh>,
    look: bool,
}

/// Heights reach from here up by `SPAN`, in steps of 4 mm.
const LOW: f32 = -64.0;
const SPAN: f32 = 256.0;

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn to_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() { out.push(DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char); }
    }
    out
}
fn from_text(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u32>> = text.bytes().map(|b| DIGITS.iter().position(|d| *d == b).map(|p| p as u32)).collect();
    Some(digits?.chunks(4).flat_map(|c| {
        let n = c.iter().enumerate().fold(0, |n, (i, d)| n | d << (18 - 6 * i));
        [(n >> 16) as u8, (n >> 8) as u8, n as u8].into_iter().take(c.len() - 1)
    }).collect())
}

/// A square grid with another number of points along its side.
fn resample<const N: usize>(old: Vec<[f32; N]>, points: usize) -> Option<Vec<[f32; N]>> {
    let n = (old.len() as f64).sqrt().round() as usize;
    if n < 2 || n * n != old.len() { return None; }
    if n == points { return Some(old); }
    let at = |i: usize| { let f = i as f32 / (points - 1) as f32 * (n - 1) as f32; let c = (f as usize).min(n - 2); (c, f - c as f32) };
    Some((0..points * points).map(|i| {
        let ((x, u), (z, v)) = (at(i % points), at(i / points));
        std::array::from_fn(|k| { let g = |x: usize, z: usize| old[z * n + x][k]; (g(x, z) * (1.0 - u) + g(x + 1, z) * u) * (1.0 - v) + (g(x, z + 1) * (1.0 - u) + g(x + 1, z + 1) * u) * v })
    }).collect())
}

impl Terrain {
    /// Flat in the middle, with low hills around it that hide where the world ends.
    pub fn valley() -> Self {
        let mut t = Self { plan: Landscape { hills: 4.0, mountains: 2.0, border: 8.0, clearing: 22.0, ..default() }, ..default() };
        let mut f = Field::read(&t);
        f.generate(&t.plan);
        f.write(&mut t);
        t
    }
}

/// A ground that was unpacked beside the game.
#[derive(Component)]
pub(crate) struct Prepared(pub Field);

impl Field {
    /// Unpacked with its mesh. This takes a while, so it is done on another thread.
    pub(crate) fn ready(t: &Terrain, look: bool, server: &AssetServer) -> Self { let mut f = Self::read(t); f.look = look; f.mesh = server.add(f.mesh()); f }
    pub fn read(t: &Terrain) -> Self {
        let points = t.cells.clamp(2, 512) as usize + 1;
        let heights = from_text(&t.heights).and_then(|b| resample(b.chunks_exact(2).map(|b| [u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0 * SPAN + LOW]).collect(), points));
        let paint = from_text(&t.paint).and_then(|b| resample(b.chunks_exact(4).map(|b| [b[0], b[1], b[2], b[3]].map(f32::from)).collect(), points));
        Self {
            size: t.size.clamp(2.0, 256.0), points, heights: heights.map_or_else(|| vec![0.0; points * points], |h| h.into_iter().map(|h| h[0]).collect()),
            paint: paint.map_or_else(|| vec![[0; 4]; points * points], |p| p.into_iter().map(|p| p.map(|v| v.round() as u8)).collect()),
            text: (t.heights.clone(), t.paint.clone()), mesh: Handle::default(), look: false,
        }
    }
    /// Pack what the brushes made.
    pub fn write(&mut self, t: &mut Terrain) {
        if self.heights.iter().any(|h| *h != 0.0) {
            let bytes: Vec<u8> = self.heights.iter().flat_map(|h| (((h - LOW) / SPAN).clamp(0.0, 1.0) * 65535.0).round().to_u16().to_le_bytes()).collect();
            t.heights = to_text(&bytes);
        } else { t.heights.clear(); }
        t.paint = if self.paint.iter().any(|p| *p != [0; 4]) { to_text(self.paint.as_flattened()) } else { String::new() };
        self.text = (t.heights.clone(), t.paint.clone());
    }
    pub fn size(&self) -> f32 { self.size }
    /// Points along each side.
    pub fn points(&self) -> usize { self.points }
    pub(crate) fn limit(&mut self) { for h in &mut self.heights { *h = h.clamp(LOW, LOW + SPAN); } }
    /// The share of ground that is covered by any paint.
    pub fn painted(&self, p: Vec2) -> f32 {
        let c = ((p + self.size * 0.5) / self.step()).round().clamp(Vec2::ZERO, Vec2::splat((self.points - 1) as f32)).as_uvec2();
        self.paint[c.y as usize * self.points + c.x as usize].iter().map(|v| *v as f32 / 255.0).sum::<f32>().min(1.0)
    }
    /// The nearest paint, 0 to 255 of each.
    pub(crate) fn paint_at(&self, p: Vec2) -> [f32; 4] {
        let c = ((p + self.size * 0.5) / self.step()).round().clamp(Vec2::ZERO, Vec2::splat((self.points - 1) as f32)).as_uvec2();
        self.paint[c.y as usize * self.points + c.x as usize].map(f32::from)
    }
    pub(crate) fn step(&self) -> f32 { self.size / (self.points - 1) as f32 }
    pub(crate) fn place(&self, i: usize) -> Vec2 { Vec2::new((i % self.points) as f32, (i / self.points) as f32) * self.step() - self.size * 0.5 }
    /// The height at x and z from the middle, above the object's place.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let f = ((Vec2::new(x, z) + self.size * 0.5) / self.step()).clamp(Vec2::ZERO, Vec2::splat((self.points - 1) as f32));
        let c = f.as_uvec2().min(UVec2::splat(self.points as u32 - 2));
        let (u, v) = (f - c.as_vec2()).into();
        let g = |x: usize, z: usize| self.heights[(c.y as usize + z) * self.points + c.x as usize + x];
        (g(0, 0) * (1.0 - u) + g(1, 0) * u) * (1.0 - v) + (g(0, 1) * (1.0 - u) + g(1, 1) * u) * v
    }
    /// Where a ray meets the ground, both from the object's place.
    pub fn hit(&self, from: Vec3, way: Vec3) -> Option<Vec3> {
        let half = self.size * 0.5;
        let above = |t: f32| { let p = from + way * t; (p.x.abs() <= half && p.z.abs() <= half).then(|| p.y - self.height(p.x, p.z)) };
        let (mut last, mut t) = (None, 0.0f32);
        while t < 600.0 {
            let now = above(t);
            if let (Some(a), Some(b)) = (last, now) && a > 0.0 && b <= 0.0 {
                let (mut near, mut far) = (t - (0.25 + (t - 0.25) * 0.01), t);
                for _ in 0..16 { let m = (near + far) * 0.5; if above(m).is_none_or(|h| h > 0.0) { near = m } else { far = m } }
                return Some(from + way * far);
            }
            last = now;
            t += 0.25 + t * 0.01;
        }
        None
    }
    /// One touch of a brush with the size `radius` in metres. `strength` is metres for heights, and a share for the others.
    pub fn stroke(&mut self, brush: Brush, at: Vec2, radius: f32, strength: f32) {
        let (n, step) = (self.points, self.step());
        let before = if matches!(brush, Brush::Smooth | Brush::Path) { self.heights.clone() } else { Vec::new() };
        let level = self.height(at.x, at.y);
        let range = |c: f32| { let c = (c + self.size * 0.5) / step; ((c - radius / step).floor().max(0.0) as usize, ((c + radius / step).ceil().max(0.0) as usize).min(n - 1)) };
        let ((x0, x1), (z0, z1)) = (range(at.x), range(at.y));
        for z in z0..=z1 { for x in x0..=x1 {
            let i = z * n + x;
            let d = self.place(i).distance(at) / radius.max(0.01);
            if d >= 1.0 { continue; }
            let soft = (1.0 - d * d).powi(2) * strength;
            let h = &mut self.heights[i];
            match brush {
                Brush::Raise => *h += soft,
                Brush::Lower => *h -= soft,
                Brush::Flatten => *h += (level - *h) * soft.min(1.0),
                Brush::Smooth | Brush::Path => {
                    let mut sum = (0.0, 0.0);
                    for (a, b) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                        let (a, b) = (x as i32 + a, z as i32 + b);
                        if a >= 0 && b >= 0 && a < n as i32 && b < n as i32 { sum = (sum.0 + before[b as usize * n + a as usize], sum.1 + 1.0); }
                    }
                    *h += (sum.0 / sum.1 - *h) * soft.min(1.0);
                }
                _ => {}
            }
            *h = h.clamp(LOW, LOW + SPAN);
            match brush {
                Brush::Paint(_) | Brush::Erase | Brush::Path => {
                    // The track is narrower than what it smooths.
                    if brush == Brush::Path && d > 0.6 { continue; }
                    for (k, p) in self.paint[i].iter_mut().enumerate() {
                        let goal = if brush == Brush::Paint(k) || (brush == Brush::Path && k == 0) { 255.0 } else { 0.0 };
                        let change = (goal - *p as f32) * soft.min(1.0);
                        // At least one step, or the last bit would stay forever.
                        *p = (*p as f32 + if change == 0.0 { 0.0 } else { change.signum() * change.abs().max(1.0) }).round().clamp(0.0, 255.0) as u8;
                    }
                }
                _ => {}
            }
        } }
    }
    pub(crate) fn mesh(&self) -> Mesh {
        let n = self.points;
        let step = self.step();
        let pos: Vec<[f32; 3]> = (0..n * n).map(|i| { let p = self.place(i); [p.x, self.heights[i], p.y] }).collect();
        let normal = (0..n * n).map(|i| {
            let (x, z) = (i % n, i / n);
            let (l, r, b, f) = (x.max(1) - 1, (x + 1).min(n - 1), z.max(1) - 1, (z + 1).min(n - 1));
            let (dx, dz) = (self.heights[z * n + r] - self.heights[z * n + l], self.heights[f * n + x] - self.heights[b * n + x]);
            Vec3::new(-dx / ((r - l) as f32 * step), 1.0, -dz / ((f - b) as f32 * step)).normalize().to_array()
        }).collect::<Vec<_>>();
        let color: Vec<[f32; 4]> = self.paint.iter().map(|p| {
            let w = p.map(|v| v as f32 / 255.0);
            // A material of your own gets the paint itself.
            if self.look { w } else { COLORS.iter().zip(w).fold(GRASS, |c, (k, w)| c.lerp(*k, w)).extend(1.0).to_array() }
        }).collect();
        let index = (0..(n - 1) * (n - 1)).flat_map(|i| { let a = (i / (n - 1) * n + i % (n - 1)) as u32; let n = n as u32; [a, a + n, a + 1, a + 1, a + n, a + n + 1] }).collect();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            // The texture repeats every metre.
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, pos.iter().map(|p| [p[0], p[2]]).collect::<Vec<_>>())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color).with_inserted_indices(Indices::U32(index))
    }
}
trait ToU16 { fn to_u16(self) -> u16; }
impl ToU16 for f32 { fn to_u16(self) -> u16 { self as u16 } }

fn show(
    mut commands: Commands, mut all: Query<(Entity, Ref<Terrain>, Option<&mut Field>, Has<Look>, Option<&Prepared>)>,
    (mut meshes, mut materials, mut plain): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, Local<Option<Handle<StandardMaterial>>>),
) {
    for (e, terrain, field, look, prepared) in &mut all {
        match field {
            None => {
                let field = match prepared { Some(p) => p.0.clone(), None => { let mut f = Field::read(&terrain); f.look = look; f.mesh = meshes.add(f.mesh()); f } };
                let material = plain.get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.3, ..default() })).clone();
                commands.entity(e).try_insert((Mesh3d(field.mesh.clone()), MeshMaterial3d(material), field)).try_remove::<Prepared>();
            }
            Some(mut field) => {
                let new = terrain.is_changed() && (field.text.0 != terrain.heights || field.text.1 != terrain.paint || field.size != terrain.size.clamp(2.0, 256.0) || field.points != terrain.cells.clamp(2, 512) as usize + 1);
                if new { *field = Field { mesh: field.mesh.clone(), ..Field::read(&terrain) }; }
                if field.look != look { field.look = look; } else if !field.is_changed() { continue; }
                if let Some(mut m) = meshes.get_mut(&field.mesh) { *m = field.mesh(); }
                field.bypass_change_detection();
                // Measured again from the new mesh.
                commands.entity(e).try_remove::<Aabb>();
            }
        }
    }
}

/// The solid ground below a terrain.
#[derive(Component)]
struct SolidOf(Entity);

fn solid(mut commands: Commands, all: Query<(Entity, &Field, &Transform)>, solids: Query<(Entity, &SolidOf)>) {
    for (e, of) in &solids { if !all.contains(of.0) { commands.entity(e).despawn(); } }
    for (e, f, place) in &all {
        if solids.iter().any(|s| s.1.0 == e) { continue; }
        // One row more on every side, going down steeply: feet would catch on an edge that ends where another ground begins.
        let n = f.points;
        let heights = (0..n + 2).map(|x| (0..n + 2).map(|z| {
            let (i, k) = (x.clamp(1, n) - 1, z.clamp(1, n) - 1);
            f.heights[k * n + i] - if x == 0 || z == 0 || x > n || z > n { 3.0 * f.step() } else { 0.0 }
        }).collect()).collect();
        let size = f.size + 2.0 * f.step();
        commands.spawn((SolidOf(e), DespawnOnExit(Mode::Play), Name::new("Ground"), RigidBody::Static, crate::physics::height_grid(heights, Vec3::new(size, 1.0, size)), Friction::new(0.8), Transform::from_translation(place.translation + crate::physics::OFF_THE_LINES)));
    }
}

/// `scene`: the ground is solid.
pub(crate) struct TerrainPlugin { pub scene: bool }
impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Terrain>().add_systems(Update, show.before(KitSystems::Prepare));
        if self.scene { app.add_systems(Update, solid.in_set(KitSystems::Prepare)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_survives_the_trip() {
        for n in 0..9usize { let b: Vec<u8> = (0..n as u8).map(|i| i.wrapping_mul(91)).collect(); assert_eq!(from_text(&to_text(&b)).unwrap(), b); }
        let mut t = Terrain { size: 32.0, cells: 32, ..default() };
        let mut f = Field::read(&t);
        f.stroke(Brush::Raise, Vec2::new(4.0, -3.0), 6.0, 5.0);
        f.stroke(Brush::Paint(1), Vec2::ZERO, 5.0, 1.0);
        f.write(&mut t);
        let g = Field::read(&t);
        assert!((g.height(4.0, -3.0) - 5.0).abs() < 0.01 && g.height(-12.0, 10.0).abs() < 0.01 && g.paint == f.paint);
        // Another grid keeps the shape.
        let fine = Field::read(&Terrain { cells: 64, ..t.clone() });
        assert!((fine.height(4.0, -3.0) - 5.0).abs() < 0.01);
        let hit = g.hit(Vec3::new(4.0, 20.0, -3.0), Vec3::NEG_Y).unwrap();
        assert!((hit.y - 5.0).abs() < 0.02, "{hit}");
        assert!(g.hit(Vec3::new(0.0, 20.0, 0.0), Vec3::Y).is_none());
    }
}
