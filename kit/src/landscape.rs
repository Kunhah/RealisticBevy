//! Landscapes from a few numbers, to start sculpting from, and forests that plant themselves on them. The shape of the
//! land comes from the terrain of Seirei Kuni: Souls.
use crate::terrain::{Field, Terrain};
use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin, RidgedMulti};
use stillwood::prelude::*;

/// How `Field::generate` shapes the ground. Lengths are in metres.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct Landscape {
    /// Another number is another land.
    pub seed: u32,
    /// Twice as much makes every hill twice as wide.
    pub feature_size: f32,
    pub hills: f32,
    pub mountains: f32,
    /// From -1, mountains everywhere, to 1, none.
    pub mountain_start: f32,
    pub crags: f32,
    pub detail: f32,
    /// A wall of mountains around the edge, which hides where the world ends.
    pub border: f32,
    pub border_width: f32,
    /// Snow lies above this height.
    pub snow: f32,
    /// Level ground around the middle, for a village or the start.
    pub clearing: f32,
    /// The land sinks into the sea on the side of -X.
    pub coast: bool,
    pub sea_level: f32,
}
impl Default for Landscape {
    fn default() -> Self {
        Self { seed: 1337, feature_size: 60.0, hills: 6.0, mountains: 30.0, mountain_start: 0.1, crags: 3.0, detail: 0.25, border: 14.0, border_width: 36.0, snow: 24.0, clearing: 12.0, coast: false, sea_level: -2.0 }
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn fbm(seed: u32, octaves: usize, persistence: f64) -> Fbm<Perlin> { Fbm::<Perlin>::new(seed).set_octaves(octaves).set_frequency(1.0).set_lacunarity(2.0).set_persistence(persistence) }
fn ridged(seed: u32, octaves: usize) -> RidgedMulti<Perlin> { RidgedMulti::<Perlin>::new(seed).set_octaves(octaves).set_frequency(1.0).set_lacunarity(2.0).set_persistence(0.3) }

/// The noises of one land.
struct Land<'a> { plan: &'a Landscape, half: f32, warp: [Fbm<Perlin>; 2], continent: Fbm<Perlin>, hills: Fbm<Perlin>, detail: Fbm<Perlin>, ridges: RidgedMulti<Perlin>, crags: RidgedMulti<Perlin> }
/// Height, and shares of mountain, border and beach.
#[derive(Clone, Copy, Default)]
struct Spot { height: f32, mountain: f32, wall: f32, sea: f32 }

impl<'a> Land<'a> {
    fn new(plan: &'a Landscape, size: f32) -> Self {
        let s = |n: u32| plan.seed.wrapping_add(n);
        Self { plan, half: size * 0.5, warp: [fbm(s(1), 3, 0.5), fbm(s(2), 3, 0.5)], continent: fbm(s(3), 3, 0.5), hills: fbm(s(5), 4, 0.45), detail: fbm(s(6), 3, 0.45),
            // Few octaves: broad, rounded ranges that can be walked on.
            ridges: ridged(s(7), 3), crags: ridged(s(9), 2) }
    }
    fn at(&self, p: Vec2) -> Spot {
        let plan = self.plan;
        let k = 1.0 / plan.feature_size.max(1.0) as f64;
        let u = [p.x as f64 * k, p.y as f64 * k];
        // Bend everything, so that ranges do not follow the grid of the noise.
        let q = [u[0] + self.warp[0].get([u[0] * 0.12, u[1] * 0.12]) * 1.8, u[1] + self.warp[1].get([u[0] * 0.12 + 31.7, u[1] * 0.12 - 17.3]) * 1.8];
        let elevation = self.continent.get([q[0] * 0.35, q[1] * 0.35]) as f32 * 1.3;
        let mountain = smoothstep(plan.mountain_start, plan.mountain_start + 0.9, elevation);
        // Ridges peak in sharp creases; this rounds crests and valley floors.
        let ridge = smoothstep(0.0, 1.0, self.ridges.get([q[0] * 0.35, q[1] * 0.35]) as f32 * 0.5 + 0.5);
        let crag = smoothstep(0.0, 1.0, self.crags.get([q[0] * 0.9, q[1] * 0.9]) as f32 * 0.5 + 0.5);
        let mut height = plan.hills * (smoothstep(-0.9, 0.9, elevation) - 0.35) + plan.hills * 0.3 * self.hills.get([u[0] * 0.9, u[1] * 0.9]) as f32
            + plan.mountains * mountain * (0.3 + 0.7 * ridge) + plan.crags * mountain * crag + plan.detail * self.detail.get([u[0] * 6.0, u[1] * 6.0]) as f32;
        let mut edge = (self.half - p.x).min(self.half - p.y.abs());
        if !plan.coast { edge = edge.min(self.half + p.x); }
        let wall = 1.0 - smoothstep(plan.border_width * 0.2, plan.border_width.max(0.1), edge);
        height += plan.border * wall * (0.7 + 0.3 * ridge);
        let mut sea = 0.0;
        if plan.coast {
            let shelf = self.half * 0.25;
            let shore = self.half * -0.55 + self.half * 0.16 * self.warp[1].get([p.y as f64 * k * 0.6, 50.0]) as f32 * 2.0;
            let d = p.x - shore;
            let land = smoothstep(-shelf, shelf * 0.3, d);
            let floor = plan.sea_level - shelf * 0.35;
            // A low beach where they meet.
            let low = height.min((plan.sea_level + 0.6).max(height * 0.25));
            height = floor + (low + (height - low) * smoothstep(0.0, shelf * 0.6, d) - floor) * land;
            sea = 1.0 - land;
        }
        if plan.clearing > 0.0 {
            let level = if plan.coast { (plan.sea_level + 1.5).max(0.0) } else { 0.0 };
            height += (level - height) * (1.0 - smoothstep(plan.clearing, plan.clearing * 2.0 + 4.0, p.length()));
        }
        Spot { height, mountain, wall, sea }
    }
}

impl Field {
    /// Replace the ground with a landscape, painted by height and slope.
    pub fn generate(&mut self, plan: &Landscape) {
        let (n, step) = (self.points(), self.step());
        let land = Land::new(plan, self.size());
        let mut spots = vec![Spot::default(); n * n];
        let rows = n.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).min(8));
        std::thread::scope(|scope| for (t, block) in spots.chunks_mut(rows * n).enumerate() {
            let (land, field) = (&land, &*self);
            scope.spawn(move || for (i, s) in block.iter_mut().enumerate() { *s = land.at(field.place(t * rows * n + i)); });
        });
        for (h, s) in self.heights.iter_mut().zip(&spots) { *h = s.height; }
        self.limit();
        for i in 0..n * n {
            let (x, z, s) = (i % n, i / n, spots[i]);
            let h = |x: usize, z: usize| self.heights[z.min(n - 1) * n + x.min(n - 1)];
            let slope = Vec2::new(h(x + 1, z) - h(x.saturating_sub(1), z), h(x, z + 1) - h(x, z.saturating_sub(1))).length() / (2.0 * step);
            let rock = smoothstep(0.5, 0.9, s.mountain).max(smoothstep(0.55, 0.95, slope)).max(smoothstep(0.6, 1.0, s.wall) * (plan.border / 40.0).min(0.7));
            let snow = smoothstep(plan.snow, plan.snow + 4.0, s.height) * (1.0 - smoothstep(0.7, 1.1, slope));
            let sand = if plan.coast { smoothstep(0.0, 0.05, s.sea) * (1.0 - smoothstep(0.8, 2.0, s.height - plan.sea_level)) } else { 0.0 };
            self.paint[i] = [0.0, rock, sand, snow].map(|w| (w * 255.0) as u8);
        }
    }
}

/// Plants a model many times on the `Terrain` around the object: a forest, bushes, stones. What it plants is not saved,
/// as it always grows the same way.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Forest {
    pub models: Vec<String>,
    pub seed: u32,
    /// Metres around the object.
    pub radius: f32,
    /// Metres between two of them.
    pub spacing: f32,
    /// From 0, everywhere, to 1, only in small groves.
    pub groves: f32,
    /// The smallest and largest size.
    pub scale: Vec2,
    /// Not on slopes with more degrees.
    pub steepest: f32,
    /// Only where grass grows, and not on paint.
    pub only_grass: bool,
}
impl Default for Forest { fn default() -> Self { Self { models: Vec::new(), seed: 1, radius: 40.0, spacing: 5.0, groves: 0.4, scale: Vec2::new(0.8, 1.3), steepest: 30.0, only_grass: true } } }

/// No more than this many in one forest.
const MOST: usize = 5000;

fn chance(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 0x0100_0000 as f32
}

impl Forest {
    /// Places on the ground, all from the middle of the terrain.
    pub fn places(&self, field: &Field, middle: Vec2) -> Vec<Transform> {
        let gap = self.spacing.max(0.3).max(self.radius / 60.0);
        let (n, patches) = ((self.radius / gap).ceil() as i32, fbm(self.seed.wrapping_add(77), 2, 0.5));
        let mut out = Vec::new();
        for z in -n..=n { for x in -n..=n {
            let r = |k: u32| chance(x, z, self.seed.wrapping_mul(31).wrapping_add(k));
            let from = Vec2::new(x as f32 + (r(0) - 0.5) * 0.8, z as f32 + (r(1) - 0.5) * 0.8) * gap;
            let p = middle + from;
            if from.length() > self.radius || p.abs().max_element() > field.size() * 0.5 || out.len() >= MOST { continue; }
            if patches.get([p.x as f64 / 18.0, p.y as f64 / 18.0]) as f32 * 0.9 + 0.5 < self.groves { continue; }
            let h = |a: f32, b: f32| field.height(p.x + a, p.y + b);
            let slope = Vec2::new(h(0.5, 0.0) - h(-0.5, 0.0), h(0.0, 0.5) - h(0.0, -0.5)).length();
            if slope > self.steepest.clamp(0.0, 89.0).to_radians().tan() || self.only_grass && field.painted(p) > 0.35 { continue; }
            out.push(Transform::from_xyz(p.x, h(0.0, 0.0) - 0.05, p.y).with_rotation(Quat::from_rotation_y(r(2) * std::f32::consts::TAU)).with_scale(Vec3::splat(self.scale.x + (self.scale.y - self.scale.x) * r(3))));
        } }
        out
    }
}

#[derive(Component)]
struct GrownBy(Entity);

fn grow(
    mut commands: Commands, forests: Query<(Entity, &Forest, &Transform)>, changed: Query<(), Or<(Changed<Forest>, Changed<Transform>)>>, grown: Query<(Entity, &GrownBy)>,
    grounds: Query<(&Field, &Transform), InWorld>, reshaped: Query<(), (Or<(Changed<Field>, Changed<Terrain>)>, Without<Unsaved>)>, (time, mut wait): (Res<Time<bevy::time::Real>>, Local<bevy::platform::collections::HashMap<Entity, f32>>),
) {
    for (e, by) in &grown { if !forests.contains(by.0) { commands.entity(e).despawn(); } }
    if grounds.is_empty() { return; }
    for (e, forest, place) in &forests {
        // Once a value being dragged, or a brush, has come to rest.
        if changed.contains(e) || !reshaped.is_empty() { let first = !wait.contains_key(&e) && !grown.iter().any(|g| g.1.0 == e); wait.insert(e, if first { 0.0 } else { 0.25 }); }
        let Some(left) = wait.get_mut(&e) else { continue };
        *left -= time.delta_secs();
        if *left > 0.0 { continue; }
        wait.remove(&e);
        // The ground it stands on, or else any.
        let Some((field, ground)) = grounds.iter().find(|(f, at)| (place.translation - at.translation).xz().abs().max_element() <= f.size() * 0.5).or(grounds.iter().next()) else { continue };
        for (old, by) in &grown { if by.0 == e { commands.entity(old).despawn(); } }
        if forest.models.iter().all(|m| m.is_empty()) { continue; }
        for (i, mut t) in forest.places(field, (place.translation - ground.translation).xz()).into_iter().enumerate() {
            t.translation += ground.translation;
            let model = forest.models[(chance(i as i32, 7, forest.seed) * forest.models.len() as f32) as usize % forest.models.len()].clone();
            // Seen by the kit like any other object, so that `Solids` apply.
            if !model.is_empty() { commands.spawn((GrownBy(e), Unsaved, Placed { model }, t)); }
        }
    }
    wait.retain(|e, _| forests.contains(*e));
}

pub(crate) struct LandscapePlugin;
impl Plugin for LandscapePlugin {
    fn build(&self, app: &mut App) { app.register_type::<Landscape>().game_component::<Forest>().add_systems(Update, grow.before(crate::KitSystems::Prepare)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landscapes_are_the_same_every_time_and_can_be_stood_on() {
        let make = |plan: &Landscape| { let mut f = Field::read(&Terrain::default()); f.generate(plan); f };
        let plan = Landscape::default();
        let (a, b, c) = (make(&plan), make(&plan), make(&Landscape { seed: 5, ..plan.clone() }));
        assert!(a.heights == b.heights && a.heights != c.heights);
        for (x, z) in [(0.0, 0.0), (6.0, -7.0)] { assert!(a.height(x, z).abs() < 0.01, "the clearing is level"); }
        assert!(a.height(63.0, 0.0) > a.height(0.0, 0.0) + 7.0, "the edge is high: {}", a.height(63.0, 0.0));
        let sea = make(&Landscape { coast: true, ..plan });
        assert!(sea.height(-63.0, 0.0) < -4.0 && sea.height(63.0, 0.0) > 4.0);
        assert!(sea.paint.iter().any(|p| p[2] > 200), "there is a beach");
    }

    #[test]
    fn forests_keep_to_their_rules() {
        let mut f = Field::read(&Terrain::default());
        f.generate(&Landscape::default());
        let wood = Forest { radius: 50.0, spacing: 3.0, steepest: 20.0, ..default() };
        let trees = wood.places(&f, Vec2::ZERO);
        assert!(trees.len() > 40, "{}", trees.len());
        assert_eq!(trees, wood.places(&f, Vec2::ZERO));
        for t in &trees {
            let p = t.translation.xz();
            assert!(p.length() <= 50.0 && f.painted(p) <= 0.35 && (t.translation.y - f.height(p.x, p.y)).abs() < 0.06);
        }
        assert!(Forest { groves: 0.0, ..wood }.places(&f, Vec2::ZERO).len() > trees.len());
    }
}
