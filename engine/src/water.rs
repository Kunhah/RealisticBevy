//! Water: a few thousand particles that keep their distance (position based fluids), drawn as one smooth surface.
//!
//! The simulation runs on other CPU threads, so a slow step slows the water and not the picture. The shader follows a ray
//! per pixel through the water, bends it, and traces what the surface mirrors.
use crate::{bake::Light, camera::EngineCamera, field::{DistanceField, FieldShape}};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey, ScreenSpaceTransmission},
    prelude::*,
    render::render_resource::{AsBindGroup, CompareFunction, Extent3d, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat},
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, ComputeTaskPool, ParallelSliceMut, Task, TaskPool, block_on, poll_once},
};
use std::{f32::consts::TAU, sync::Arc};

/// Distance between particles at rest, in metres.
pub const SPACING: f32 = 0.009;
/// Particles further apart than this do not feel each other.
const REACH: f32 = SPACING * 2.0;
const SUBSTEPS: usize = 2;
const ROUNDS: usize = 3;
/// How far the water gives way under pressure.
const SOFT: f32 = 0.15;
const VISCOUS: f32 = 0.3;
const PULL: f32 = 0.4;
/// Metres. Who moves less than this in a step stays where it is: pools come to rest, and drops hold on to skin.
const STILL: f32 = 0.0004;
const DT: f32 = 1.0 / 60.0;
/// The grid that is drawn, and how far a particle spreads in it.
const CELL: f32 = 0.006;
const SPREAD: f32 = SPACING * 1.85;
/// Empty blocks of this many cells are skipped by rays.
const BLOCK: usize = 4;

/// A jet of water.
#[derive(Clone, Copy, Debug)]
pub struct Spout {
    pub from: Vec3,
    pub speed: Vec3,
    pub radius: f32,
}

/// The tray that holds the water, and what flows into it. What reaches the back of the tray is pumped to the spouts.
#[derive(Clone)]
pub struct Basin {
    /// Inner corners. Water may fly higher than the walls, up to `top`.
    pub low: Vec3,
    pub high: Vec3,
    pub top: f32,
    pub depth: f32,
    pub spouts: Vec<Spout>,
    /// Water behind this z is pumped up again.
    pub drain: f32,
}

struct Pool { place: Vec<Vec3>, speed: Vec<Vec3> }

pub struct Sim {
    basin: Basin,
    field: Arc<DistanceField>,
    now: Pool,
    next: Vec<Vec3>,
    /// Density of water at rest and its gradient sum, measured on an even lattice.
    rest: f32,
    softness: f32,
    owed: f32,
    turn: usize,
    count: u32,
    pub running: bool,
    /// Points where water touches the shape.
    pub touched: Vec<Vec3>,
    cells: UVec3,
    dense: Vec<f32>,
}

fn pool() -> &'static TaskPool { ComputeTaskPool::get_or_init(TaskPool::default) }

/// Compute every element on all threads.
fn fill<T: Send + Sync + Default + Clone>(out: &mut Vec<T>, len: usize, f: impl Fn(usize) -> T + Send + Sync) {
    const N: usize = 256;
    out.clear();
    out.resize(len, T::default());
    out.par_chunk_map_mut(pool(), N, |k, part| for (i, v) in part.iter_mut().enumerate() { *v = f(k * N + i); });
}

fn weight(r2: f32) -> f32 {
    let q = 1.0 - r2 / (REACH * REACH);
    if q > 0.0 { q * q * q } else { 0.0 }
}
/// Slope of a kernel with a sharp tip, so that particles do not clump.
fn slope(d: Vec3) -> Vec3 {
    let r = d.length();
    if r >= REACH || r < 1e-7 { return Vec3::ZERO; }
    let q = 1.0 - r / REACH;
    d / r * (-3.0 * q * q / REACH)
}

impl Sim {
    pub fn new(basin: Basin, field: Arc<DistanceField>) -> Self {
        let mut place = Vec::new();
        let n = ((basin.high - basin.low).with_y(basin.depth) / SPACING).as_uvec3();
        for y in 0..n.y { for z in 0..n.z { for x in 0..n.x {
            let p = basin.low + (UVec3::new(x, y, z).as_vec3() + 0.5) * SPACING;
            if field.sample(p).is_none_or(|(d, _)| d > SPACING * 0.5) { place.push(p); }
        } } }
        let (mut rest, mut sum) = (0.0, 0.0);
        for z in -2..=2 { for y in -2..=2 { for x in -2..=2 {
            let d = IVec3::new(x, y, z).as_vec3() * SPACING;
            rest += weight(d.length_squared());
            sum += slope(d).length_squared();
        } } }
        let cells = ((basin.high.with_y(basin.top) - basin.low + CELL * 2.0) / CELL).ceil().as_uvec3();
        let cells = (cells + BLOCK as u32 - 1) / BLOCK as u32 * BLOCK as u32;
        Self {
            now: speed_zero(place), next: Vec::new(), rest, softness: sum / (rest * rest) * SOFT, basin, field, owed: 0.0, turn: 0, count: 0,
            running: true, touched: Vec::new(), cells, dense: Vec::new(),
        }
    }

    pub fn len(&self) -> usize { self.now.place.len() }
    pub fn is_empty(&self) -> bool { self.now.place.is_empty() }

    /// One sixtieth of a second.
    pub fn frame(&mut self) {
        self.pump();
        for _ in 0..SUBSTEPS { self.step(DT / SUBSTEPS as f32); }
        let (field, place) = (&self.field, &self.now.place);
        self.touched = place.iter().copied().filter(|p| field.sample(*p).is_some_and(|(d, _)| d < SPACING * 0.9)).collect();
    }

    fn pump(&mut self) {
        if !self.running { return; }
        let count = self.basin.spouts.len();
        for k in 0..count {
            let s = self.basin.spouts[k];
            // As many as fill the jet at its speed.
            self.owed += s.speed.length() * DT * s.radius * s.radius * TAU * 0.5 / SPACING.powi(3) * 1.8;
        }
        let total = self.len();
        for _ in 0..total {
            if self.owed < 1.0 { break; }
            self.turn = (self.turn + 7919) % total;
            let p = self.now.place[self.turn];
            if p.z > self.basin.drain || p.y > self.basin.low.y + self.basin.depth * 1.5 { continue; }
            self.owed -= 1.0;
            self.count = self.count.wrapping_add(1);
            let s = self.basin.spouts[self.count as usize % count];
            // Spread evenly over the opening and over the distance of one frame.
            let share = |a: f32| (self.count as f32 * a).fract();
            let (a, r) = (share(0.618_034) * TAU, share(0.754_877).sqrt() * s.radius);
            let (u, v) = s.speed.normalize().any_orthonormal_pair();
            self.now.place[self.turn] = s.from + (u * a.cos() + v * a.sin()) * r + s.speed * DT * share(0.569_84);
            self.now.speed[self.turn] = s.speed;
        }
        self.owed = self.owed.min(30.0);
    }

    fn keep_inside(&self, mut p: Vec3, was: Vec3) -> Vec3 {
        let r = SPACING * 0.5;
        if let Some((d, n)) = self.field.sample(p) && d < r {
            p += n * (r - d);
            // Skin and fabric slow the water that runs down them.
            let slide = (p - was) - n * (p - was).dot(n);
            p -= slide * 0.06;
        }
        p.clamp(self.basin.low + r, self.basin.high.with_y(self.basin.top) - r)
    }

    fn step(&mut self, dt: f32) {
        let n = self.len();
        let (place, speed, field) = (&self.now.place, &self.now.speed, &self.field);
        fill(&mut self.next, n, |i| {
            let mut v = speed[i] + Vec3::NEG_Y * 9.81 * dt;
            // Water clings to what it touches.
            if let Some((d, away)) = field.sample(place[i]) && d < SPACING * 1.6 { v -= away * 14.0 * dt; }
            place[i] + v.clamp_length_max(3.0) * dt
        });

        // Sort by cell: neighbours then lie close together in memory.
        let low = self.basin.low - REACH;
        let grid = ((self.basin.high.with_y(self.basin.top) - low) / REACH).as_ivec3() + 3;
        let cell = |p: Vec3| ((p - low) / REACH).as_ivec3().clamp(IVec3::ONE, grid - 2);
        let index = |c: IVec3| (c.x + grid.x * (c.y + grid.y * c.z)) as usize;
        let mut start = vec![0u32; index(grid) + 2];
        let home: Vec<usize> = self.next.iter().map(|p| index(cell(*p))).collect();
        for h in &home { start[h + 1] += 1; }
        for i in 1..start.len() { start[i] += start[i - 1]; }
        let (mut slot, mut order) = (start.clone(), vec![0u32; n]);
        for (i, h) in home.iter().enumerate() { order[slot[*h] as usize] = i as u32; slot[*h] += 1; }
        let sorted = |v: &Vec<Vec3>| order.iter().map(|i| v[*i as usize]).collect::<Vec<_>>();
        (self.now.place, self.now.speed, self.next) = (sorted(&self.now.place), sorted(&self.now.speed), sorted(&self.next));

        let next = &self.next;
        let mut near: Vec<(u8, [u32; 40])> = Vec::new();
        near.resize(n, (0, [0; 40]));
        near.par_chunk_map_mut(pool(), 256, |k, part| for (i, out) in part.iter_mut().enumerate() {
            let i = k * 256 + i;
            let c = cell(next[i]);
            for z in -1..=1 { for y in -1..=1 {
                let row = index(c + IVec3::new(-1, y, z));
                for j in start[row]..start[row + 3] {
                    if j as usize != i && next[j as usize].distance_squared(next[i]) < REACH * REACH && out.0 < 40 { out.1[out.0 as usize] = j; out.0 += 1; }
                }
            } }
        });
        let around = |i: usize| near[i].1[..near[i].0 as usize].iter().map(|j| *j as usize);

        let (mut push, mut moved) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            let next = &self.next;
            // How strongly each particle must push its neighbours for the right density.
            fill(&mut push, n, |i| {
                let (mut dense, mut own, mut sum) = (weight(0.0), Vec3::ZERO, 0.0);
                for j in around(i) {
                    let d = next[i] - next[j];
                    dense += weight(d.length_squared());
                    let g = slope(d) / self.rest;
                    own += g;
                    sum += g.length_squared();
                }
                // Only crowding is corrected: spray may fly apart.
                -(dense / self.rest - 1.0).max(0.0) / (sum + own.length_squared() + self.softness)
            });
            fill(&mut moved, n, |i| {
                let mut d = Vec3::ZERO;
                for j in around(i) {
                    let e = next[i] - next[j];
                    // A slight push at close range spreads particles evenly.
                    let close = weight(e.length_squared()) / weight(SPACING * SPACING * 0.3);
                    d += slope(e) / self.rest * (push[i] + push[j] - 2e-6 * close.powi(4));
                }
                self.keep_inside(next[i] + d.clamp_length_max(SPACING * 0.4), self.now.place[i])
            });
            std::mem::swap(&mut self.next, &mut moved);
        }

        let place = &self.now.place;
        self.next.par_chunk_map_mut(pool(), 1024, |k, part| for (i, p) in part.iter_mut().enumerate() {
            let was = place[k * 1024 + i];
            if p.distance_squared(was) < STILL * STILL { *p = was; }
        });
        let next = &self.next;
        let mut raw = Vec::new();
        fill(&mut raw, n, |i| (next[i] - place[i]) / dt);
        // Neighbours share some of their speed: water is a little viscous, and this also holds it together.
        let mut speed = Vec::new();
        fill(&mut speed, n, |i| {
            let (mut sum, mut all, mut pull) = (Vec3::ZERO, 0.0, Vec3::ZERO);
            for j in around(i) {
                let d = next[j] - next[i];
                let w = weight(d.length_squared());
                sum += (raw[j] - raw[i]) * w;
                pull += d * w;
                all += w;
            }
            raw[i] + (sum * VISCOUS + pull * PULL) / all.max(1.0)
        });
        self.now.speed = speed;
        std::mem::swap(&mut self.now.place, &mut self.next);
    }

    /// Two numbers per cell of the grid: how much water is there, and how many empty blocks surround it.
    fn draw(&mut self) -> Vec<u8> {
        let size = self.cells;
        let (w, h) = (size.x as usize, size.y as usize);
        let origin = self.basin.low - CELL;
        // On an even lattice the values add up to 1.
        let full = (SPREAD / SPACING).powi(3) * TAU * 2.0 * 16.0 / 315.0;
        let place = &self.now.place;
        self.dense.clear();
        self.dense.resize((size.x * size.y * size.z) as usize, 0.0);
        self.dense.par_chunk_map_mut(pool(), w * h * 6, |k, part| {
            let slices = part.len() / (w * h);
            let (z0, z1) = (k as f32 * 6.0, (k * 6 + slices) as f32);
            for p in place {
                let g = (*p - origin) / CELL - 0.5;
                let r = SPREAD / CELL;
                if g.z + r < z0 || g.z - r >= z1 { continue; }
                let (a, b) = ((g - r).ceil().max(Vec3::new(0.0, 0.0, z0)).as_uvec3(), (g + r).floor().min(Vec3::new(size.x as f32 - 1.0, size.y as f32 - 1.0, z1 - 1.0)));
                if b.min_element() < 0.0 { continue; }
                let b = b.as_uvec3();
                for z in a.z..=b.z { for y in a.y..=b.y {
                    let d = (y as f32 - g.y).powi(2) + (z as f32 - g.z).powi(2);
                    let row = (z as usize - z0 as usize) * w * h + y as usize * w;
                    for x in a.x..=b.x {
                        let q = 1.0 - ((x as f32 - g.x).powi(2) + d) / (r * r);
                        if q > 0.0 { part[row + x as usize] += q * q * q / full; }
                    }
                } }
            }
        });
        let blocks = size / BLOCK as u32;
        let count = blocks.element_product() as usize;
        let block = |x: usize, y: usize, z: usize| x + blocks.x as usize * (y + blocks.y as usize * z);
        let dense = &self.dense;
        let mut empty = Vec::new();
        fill(&mut empty, count, |i| {
            let (x, y, z) = (i % blocks.x as usize * BLOCK, i / blocks.x as usize % blocks.y as usize * BLOCK, i / (blocks.x * blocks.y) as usize * BLOCK);
            let wet = (z..z + BLOCK).any(|z| (y..y + BLOCK).any(|y| { let row = x + w * (y + h * z); dense[row..row + BLOCK].iter().any(|v| *v > 0.02) }));
            if wet { 0u8 } else { 4 }
        });
        for ring in 1..4u8 {
            let before = empty.clone();
            for z in 0..blocks.z as usize { for y in 0..blocks.y as usize { for x in 0..blocks.x as usize {
                if before[block(x, y, z)] < ring { continue; }
                let near = |a: usize, n: u32| a.saturating_sub(1)..=(a + 1).min(n as usize - 1);
                let hit = near(z, blocks.z).any(|c| near(y, blocks.y).any(|b| near(x, blocks.x).any(|a| before[block(a, b, c)] == ring - 1)));
                if hit { empty[block(x, y, z)] = ring; }
            } } }
        }
        let mut bytes = vec![0u8; self.dense.len() * 2];
        bytes.par_chunk_map_mut(pool(), w * h * 2, |z, part| for (y, row) in part.chunks_exact_mut(w * 2).enumerate() {
            let from = &dense[w * (y + h * z)..];
            for (x, out) in row.chunks_exact_mut(2).enumerate() {
                out[0] = (from[x].min(1.0) * 255.0) as u8;
                out[1] = empty[block(x / BLOCK, y / BLOCK, z / BLOCK)] * 63;
            }
        });
        bytes
    }
}

fn speed_zero(place: Vec<Vec3>) -> Pool { Pool { speed: vec![Vec3::ZERO; place.len()], place } }

// ---------------------------------------------------------------- drawing

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct WaterShape {
    /// Lowest point of the grid, then the size of a cell.
    low: Vec4,
    /// Number of cells, then the height of the tray's floor.
    size: Vec4,
    /// Sunlight, as in `LeafLight`.
    sun: Vec4,
    /// Average colour of the shape in the field, for mirror images. Then how deep a block is in cells.
    pub color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct WaterMaterial {
    #[texture(0, dimension = "3d")]
    #[sampler(1)]
    water: Handle<Image>,
    #[texture(2, dimension = "3d")]
    #[sampler(3)]
    field: Handle<Image>,
    #[uniform(4)]
    pub shape: WaterShape,
    #[uniform(5)]
    solid: FieldShape,
}

impl Material for WaterMaterial {
    fn fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/water.wesl".into() }
    fn reads_view_transmission_texture(&self) -> bool { true }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        // The far side of the box, so that the camera may be inside. The shader itself stops at what is in front.
        descriptor.primitive.cull_mode = Some(Face::Front);
        if let Some(depth) = &mut descriptor.depth_stencil { depth.depth_write_enabled = Some(false); depth.depth_compare = Some(CompareFunction::Always); }
        Ok(())
    }
}

/// Water in the scene. `spawn` makes one.
#[derive(Component)]
pub struct Water {
    task: Option<Task<(Box<Sim>, Vec<u8>)>>,
    sim: Option<Box<Sim>>,
    image: Handle<Image>,
    /// Whether the spouts run.
    pub running: bool,
    /// Where water touches the shape now.
    pub touched: Vec<Vec3>,
    /// Counts finished steps.
    pub steps: u32,
}

pub fn spawn(
    commands: &mut Commands,
    (basin, field, field_image): (Basin, Arc<DistanceField>, Handle<Image>),
    (images, meshes, materials): (&mut Assets<Image>, &mut Assets<Mesh>, &mut Assets<WaterMaterial>),
) -> Entity {
    let sim = Box::new(Sim::new(basin.clone(), field.clone()));
    let size = sim.cells;
    let image = images.add(picture(size, vec![0; (size.x * size.y * size.z * 2) as usize]));
    let (low, all) = (basin.low - CELL, size.as_vec3() * CELL);
    let shape = WaterShape { low: low.extend(CELL), size: size.as_vec3().extend(basin.low.y), color: Vec4::new(0.35, 0.22, 0.15, BLOCK as f32), ..default() };
    let material = materials.add(WaterMaterial { water: image.clone(), field: field_image, shape, solid: field.shape() });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::from_size(all))), Transform::from_translation(low + all * 0.5), MeshMaterial3d(material), NotShadowCaster, NotShadowReceiver,
        Water { task: None, sim: Some(sim), image, running: true, touched: Vec::new(), steps: 0 },
    )).id()
}

fn picture(size: UVec3, bytes: Vec<u8>) -> Image {
    let size = Extent3d { width: size.x, height: size.y, depth_or_array_layers: size.z };
    let mut image = Image::new(size, TextureDimension::D3, bytes, TextureFormat::Rg8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

/// Collect a finished step and start the next, at most 60 a second.
pub(crate) fn flow(
    mut commands: Commands,
    cameras: Query<Entity, (With<EngineCamera>, Without<ScreenSpaceTransmission>)>,
    (time, light): (Res<Time>, Res<Light>),
    mut waters: Query<(&mut Water, &MeshMaterial3d<WaterMaterial>)>,
    (mut images, mut materials): (ResMut<Assets<Image>>, ResMut<Assets<WaterMaterial>>),
    mut owed: Local<f32>,
) {
    if waters.is_empty() { return; }
    // Without this, Bevy draws water like stone: the picture behind it is not there to be bent.
    for e in &cameras { commands.entity(e).insert(ScreenSpaceTransmission::default()); }
    *owed = (*owed + time.delta_secs()).min(DT * 2.0);
    for (mut water, material) in &mut waters {
        let water = &mut *water;
        if let Some(task) = &mut water.task && let Some((mut sim, bytes)) = block_on(poll_once(task)) {
            water.touched = std::mem::take(&mut sim.touched);
            let _ = images.insert(&water.image, picture(sim.cells, bytes));
            // The material must take up the new picture.
            if let Some(mut m) = materials.get_mut(&material.0) { m.shape.sun = light.sun.extend(0.0); }
            (water.sim, water.task) = (Some(sim), None);
            water.steps += 1;
        }
        if *owed < DT { continue; }
        if let Some(mut sim) = water.sim.take() {
            *owed -= DT;
            sim.running = water.running;
            water.task = Some(AsyncComputeTaskPool::get().spawn(async move {
                sim.frame();
                let bytes = sim.draw();
                (sim, bytes)
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legs() -> Arc<DistanceField> {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/objects/leg_field.bin")).expect("run tools/setup_legs.sh");
        Arc::new(DistanceField::read(&bytes, Vec3::ZERO))
    }
    fn tray(spouts: Vec<Spout>) -> Basin { Basin { low: Vec3::new(-0.25, 0.0, -0.09), high: Vec3::new(0.25, 0.05, 0.25), top: 0.6, depth: 0.030, spouts, drain: -0.05 } }

    #[test]
    fn still_water_stays_still() {
        let mut sim = Sim::new(tray(vec![]), legs());
        for _ in 0..180 { sim.frame(); }
        let speed = sim.now.speed.iter().map(|v| v.length()).sum::<f32>() / sim.len() as f32;
        let mut height: Vec<f32> = sim.now.place.iter().map(|p| p.y).collect();
        height.sort_by(f32::total_cmp);
        let top = height[height.len() * 98 / 100];
        println!("{} particles, mean speed {speed:.4} m/s, surface at {:.1} mm", sim.len(), top * 1000.0);
        assert!(speed < 0.03, "{speed}");
        assert!((0.017..0.030).contains(&top), "{top}");
    }

    #[test]
    fn running_water_stays_outside_the_legs() {
        let spout = Spout { from: Vec3::new(0.24, 0.47, 0.03), speed: Vec3::new(-0.7, 0.1, 0.0), radius: 0.009 };
        let mut sim = Sim::new(tray(vec![spout]), legs());
        let (count, start) = (sim.len(), std::time::Instant::now());
        for _ in 0..150 { sim.frame(); }
        let step = start.elapsed().as_secs_f32() / 150.0 * 1000.0;
        let start = std::time::Instant::now();
        for _ in 0..10 { sim.draw(); }
        println!("{step:.1} ms a frame, {:.1} ms to draw, {} touch", start.elapsed().as_secs_f32() * 100.0, sim.touched.len());
        assert_eq!(sim.len(), count);
        assert!(sim.now.place.iter().all(|p| p.is_finite()));
        let deep = sim.now.place.iter().filter(|p| sim.field.sample(**p).is_some_and(|(d, _)| d < 0.0)).count();
        assert_eq!(deep, 0);
        assert!(sim.touched.iter().any(|p| p.y > 0.1), "the jet misses the leg");
    }
}
