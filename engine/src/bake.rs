//! Baked indirect light for a scene that does not move. Rays are traced through a simplified copy of it (ground
//! plus soft tree crowns), collecting sky light and reflected sunlight. The results are an irradiance volume, a 3D
//! grid holding the light arriving from six directions at each point, and a finer grid of sunlight for the haze.
//! Both run in the background and are cached on disk.
//!
//! Walls stop light, and every room has a finer grid of its own. Bevy mixes all volumes that hold a point by their
//! weight. That of the whole scene weighs next to nothing, so inside a room only the room counts, and no light of the
//! sky comes through its walls.
use crate::{Engine, camera::Sun, walls::{Tri, Walls}};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    light::{IrradianceVolume, light_consts::lux},
    prelude::*,
    time::Real,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task, block_on, poll_once},
};
use half::f16;
use std::{f32::consts::{PI, TAU}, path::{Path, PathBuf}, sync::Arc};

const RAYS: usize = 128;
const BOUNCES: usize = 3;
const REACH: f32 = 70.0;
/// This sky model mostly ignores light scattered more than once. The gain makes a bake without any trees
/// match the brightness of the same view lit by Bevy's own atmosphere probe.
const SKY_GAIN: Vec3 = Vec3::new(1.55, 1.65, 1.80);
/// Change when the algorithm changes, so stale caches are ignored.
const VERSION: u64 = 5;

/// A soft mass of leaves: a tree or a bush.
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    pub base: Vec3,
    pub height: f32,
    pub radius: f32,
}

/// Insert this resource to have light baked for the scene, and again whenever the scene changes. It needs a `Sun`.
#[derive(Resource, Clone)]
pub struct BakeScene {
    /// Lowest corner and size of the region in metres. It must hold everything you see: outside it there is no
    /// diffuse sky light. The size is rounded to even numbers.
    pub corner: Vec3,
    pub size: Vec3,
    /// Height of the ground at x and z.
    pub ground: Arc<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    /// Average colours, linear.
    pub ground_color: Vec3,
    pub crown_color: Vec3,
    /// Share of light absorbed per metre of crown.
    pub crown_density: f32,
    pub crowns: Vec<Crown>,
    /// Surfaces that stop light and throw it back.
    pub walls: Arc<Vec<Tri>>,
    pub rooms: Vec<Room>,
    /// Lamps whose light is thrown back by walls.
    pub lamps: Vec<Bulb>,
}

/// A place inside of walls, which gets light of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room { pub at: Vec3, pub turn: Quat, /** Metres, up to the inner side of the walls. */ pub size: Vec3, /** Light that is there anyway, in lux. */ pub fill: Vec3 }
impl Room {
    pub fn holds(&self, p: Vec3, more: f32) -> bool { (self.turn.inverse() * (p - self.at)).abs().cmple(self.size * 0.5 + more).all() }
}
/// A lamp that is always on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulb { pub at: Vec3, /** Of each colour, in candela. */ pub power: Vec3, pub range: f32, /** The way it shines, and the cosine of the angle to the side. */ pub spot: Option<(Vec3, f32)> }
impl Default for BakeScene {
    /// Flat ground, 128 by 128 metres, with nothing on it.
    fn default() -> Self {
        Self {
            corner: Vec3::new(-64.0, -4.0, -64.0), size: Vec3::new(128.0, 32.0, 128.0), ground: Arc::new(|_, _| 0.0),
            ground_color: Vec3::new(0.105, 0.085, 0.045), crown_color: Vec3::new(0.065, 0.085, 0.030), crown_density: 0.45, crowns: Vec::new(), walls: default(), rooms: Vec::new(), lamps: Vec::new(),
        }
    }
}

type Cube = [Vec3; 6];

fn grid(size: Vec3) -> UVec3 { ((size * 0.5).round().max(Vec3::splat(2.0)).as_uvec3()) * 2 }
fn probes(cells: UVec3) -> UVec3 { UVec3::new(cells.x / 2, (cells.y * 2 / 3).max(2), cells.z / 2) }

/// Points at which light is gathered, in rows along the sides of a box.
#[derive(Clone, Copy, Debug)]
struct Grid { room: Room, probes: UVec3, /** The first of them among all. */ first: usize }
impl Grid {
    fn count(&self) -> usize { (self.probes.x * self.probes.y * self.probes.z) as usize }
    fn point(&self, c: UVec3) -> Vec3 { self.room.at + self.room.turn * (((c.as_vec3() + 0.5) / self.probes.as_vec3() - 0.5) * self.room.size) }
    fn nearest(&self, p: Vec3) -> usize {
        let q = ((self.room.turn.inverse() * (p - self.room.at) / self.room.size + 0.5) * self.probes.as_vec3()).clamp(Vec3::ZERO, self.probes.as_vec3() - 1.0).as_uvec3();
        self.first + (q.x + self.probes.x * (q.y + self.probes.y * q.z)) as usize
    }
}
/// The whole scene first, then its rooms.
fn grids(scene: &BakeScene) -> Vec<Grid> {
    let size = grid(scene.size);
    let mut out = vec![Grid { room: Room { at: scene.corner + size.as_vec3() * 0.5, turn: Quat::IDENTITY, size: size.as_vec3(), fill: Vec3::ZERO }, probes: probes(size), first: 0 }];
    for r in &scene.rooms {
        // Two to a metre, and fewer in large halls.
        let step = (r.size.element_product() / 12_000.0).cbrt().max(0.55);
        out.push(Grid { room: *r, probes: (r.size / step).round().clamp(Vec3::splat(2.0), Vec3::splat(64.0)).as_uvec3(), first: out.last().map_or(0, |g: &Grid| g.first + g.count()) });
    }
    out
}

/// The scene as cells of one metre.
struct Cells {
    min: Vec3,
    size: Vec3,
    cells: UVec3,
    /// Probes stand 2 m apart, 1.5 m in height.
    toward: Vec3,
    scene: BakeScene,
    density: Vec<f32>,
    sun: Vec<f32>,
    ground: Vec<f32>,
    sun_light: Vec3,
    walls: Walls,
    grids: Vec<Grid>,
}

impl Cells {
    fn cell(&self, p: Vec3) -> Option<usize> {
        let q = p - self.min;
        if q.cmplt(Vec3::ZERO).any() || q.cmpge(self.size).any() { return None; }
        let q = q.as_uvec3();
        Some((q.x + self.cells.x * (q.y + self.cells.y * q.z)) as usize)
    }

    fn new(scene: &BakeScene, toward: Vec3) -> Self {
        let cells = grid(scene.size);
        let count = (cells.x * cells.y * cells.z) as usize;
        let mut f = Self {
            min: scene.corner, size: cells.as_vec3(), cells, toward, scene: scene.clone(),
            density: vec![0.0; count], sun: vec![1.0; count], ground: Vec::new(), sun_light: Vec3::ZERO, walls: Walls::new(scene.walls.to_vec()), grids: grids(scene),
        };
        for z in 0..cells.z {
            for x in 0..cells.x {
                f.ground.push((scene.ground)(f.min.x + x as f32 + 0.5, f.min.z + z as f32 + 0.5));
            }
        }
        for &Crown { base: p, height: tall, radius: wide } in &scene.crowns {
            let r = wide.ceil() as i32;
            for dz in -r..=r {
                for dx in -r..=r {
                    for y in 0..tall.ceil() as i32 {
                        let c = p + Vec3::new(dx as f32, y as f32 + 0.5, dz as f32);
                        let t = (y as f32 + 0.5) / tall;
                        let limit = wide * (1.0 - t).max(0.0).powf(0.8) * (t / 0.12).min(1.0);
                        let inside = (limit - Vec2::new(dx as f32, dz as f32).length() + 0.5).clamp(0.0, 1.0);
                        if let Some(i) = f.cell(c) { f.density[i] = f.density[i].max(inside * scene.crown_density); }
                    }
                }
            }
        }
        f.sun = (0..count).map(|i| {
            let i = i as u32;
            let q = UVec3::new(i % cells.x, i / cells.x % cells.y, i / (cells.x * cells.y)).as_vec3() + 0.5;
            let p = f.min + q;
            let depth: f32 = (1..60).map(|k| f.density_at(p + toward * k as f32)).sum();
            (-depth).exp()
        }).collect();
        f.sun_light = transmittance(1.0, toward) * lux::RAW_SUNLIGHT;
        f
    }
    fn density_at(&self, p: Vec3) -> f32 { self.cell(p).map_or(0.0, |i| self.density[i]) }
    fn sun_at(&self, p: Vec3) -> f32 { self.cell(p).map_or(1.0, |i| self.sun[i]) }
    fn ground_at(&self, p: Vec3) -> f32 {
        let q = (p - self.min).clamp(Vec3::ZERO, self.size - 1.0);
        self.ground[(q.x as u32 + self.cells.x * q.z as u32) as usize]
    }

    /// Nearest-probe lookup, blended over directions the same way Bevy's shader does it.
    fn sample(&self, cubes: &[Cube], p: Vec3, n: Vec3) -> Vec3 {
        if cubes.is_empty() { return Vec3::ZERO; }
        let c = &cubes[self.grids[1..].iter().find(|g| g.room.holds(p, 0.0)).unwrap_or(&self.grids[0]).nearest(p)];
        let w = n * n;
        c[(n.x < 0.0) as usize] * w.x + c[2 + (n.y < 0.0) as usize] * w.y + c[4 + (n.z < 0.0) as usize] * w.z
    }
    /// What the sun and the lamps give to a surface.
    fn direct(&self, p: Vec3, n: Vec3, crowns: f32) -> Vec3 {
        let up = n.dot(self.toward);
        let mut light = if up > 0.0 && crowns > 0.001 && !self.walls.blocked(p + n * 0.01, self.toward, 200.0) { self.sun_light * crowns * up } else { Vec3::ZERO };
        for b in &self.scene.lamps {
            let way = b.at - p;
            let d = way.length();
            if d > b.range || d < 0.02 { continue; }
            let way = way / d;
            let (face, inside) = (n.dot(way), b.spot.is_none_or(|(along, edge)| -way.dot(along) > edge));
            if face <= 0.0 || !inside || self.walls.blocked(p + n * 0.01, way, d - 0.06) { continue; }
            // It fades out toward its range, as Bevy has it.
            let fade = (1.0 - (d / b.range).powi(4)).max(0.0).powi(2);
            light += b.power * face * fade / d.max(0.2).powi(2);
        }
        light
    }

    /// Light arriving at `from` along `dir`, using the previous bounce for ambient light.
    /// Also whether the ray saw a wall from behind.
    fn trace(&self, from: Vec3, dir: Vec3, sky: Vec3, jitter: f32, last: &[Cube]) -> (Vec3, bool) {
        let (mut light, mut clear) = (Vec3::ZERO, 1.0f32);
        let wall = self.walls.hit(from, dir, REACH);
        if wall.is_some_and(|w| w.behind) { return (Vec3::ZERO, true); }
        let reach = wall.map_or(REACH, |w| w.far);
        let stop = |light: Vec3, clear: f32| (match wall {
            Some(w) => { let p = from + dir * w.far; light + clear * w.color * (self.direct(p, w.normal, self.sun_at(p + w.normal * 0.5)) / PI + self.sample(last, p + w.normal * 0.2, w.normal)) }
            // Below the ground there is no sky.
            None => if from.y < self.ground_at(from) { light } else { light + clear * sky },
        }, false);
        let mut under = from.y < self.ground_at(from);
        let mut t = 0.25 + 0.75 * jitter;
        let (low, high) = (self.min + 1.0, self.min + self.size - 1.0);
        while t < reach {
            let step = 1.0 + t * 0.03;
            let p = from + dir * t;
            if p.x < low.x || p.z < low.z || p.x > high.x || p.z > high.z || p.y > high.y + 1.0 { return stop(light, clear); }
            if under { under = p.y < self.ground_at(p); }
            if !under && p.y < self.ground_at(p) {
                let q = p.with_y(self.ground_at(p) + 0.05);
                return (light + clear * self.scene.ground_color * (self.direct(q, Vec3::Y, self.sun_at(p + Vec3::Y)) / PI + self.sample(last, p + Vec3::Y * 0.5, Vec3::Y)), false);
            }
            let d = self.density_at(p);
            if d > 0.0 {
                let hit = 1.0 - (-d * step).exp();
                // Needles face every way, so on average they catch half the sun's cosine.
                let sun = self.sun_light * self.sun_at(p) * 0.5;
                light += clear * hit * self.scene.crown_color * (sun / PI + self.sample(last, p, -dir));
                clear *= 1.0 - hit;
                if clear < 0.01 { return (light, false); }
            }
            t += step;
        }
        stop(light, clear)
    }
}

// ---------------------------------------------------------------- sky

const PLANET: f32 = 6_360_000.0;
const TOP: f32 = 60_000.0;
const RAYLEIGH: Vec3 = Vec3::new(5.802e-6, 13.558e-6, 33.100e-6);
const MIE: f32 = 0.444e-6;
const MIE_ABSORB: f32 = 3.996e-6;
const OZONE: Vec3 = Vec3::new(0.650e-6, 1.881e-6, 0.085e-6);

/// Same coefficients as `ScatteringMedium::earth`. Returns Rayleigh and Mie scattering, then extinction.
fn air(h: f32) -> (Vec3, f32, Vec3) {
    let (r, m) = ((-h / 8000.0).exp(), (-h / 1200.0).exp());
    let o = (1.0 - (h / TOP - 0.25).abs() / 0.15).max(0.0);
    (RAYLEIGH * r, MIE * m, RAYLEIGH * r + (MIE + MIE_ABSORB) * m + OZONE * o)
}

fn exit_distance(h: f32, up: f32) -> f32 {
    let r = PLANET + h;
    -r * up + (r * r * (up * up - 1.0) + (PLANET + TOP) * (PLANET + TOP)).max(0.0).sqrt()
}

fn altitude(h: f32, up: f32, t: f32) -> f32 {
    let r = PLANET + h;
    (r * r + t * t + 2.0 * r * t * up).sqrt() - PLANET
}

/// Share of light left after crossing the atmosphere from direction `dir`.
pub(crate) fn transmittance(h: f32, dir: Vec3) -> Vec3 {
    const N: usize = 24;
    let end = exit_distance(h, dir.y);
    let depth: Vec3 = (0..N).map(|i| {
        let (a, b) = ((i as f32 / N as f32).powi(2) * end, ((i + 1) as f32 / N as f32).powi(2) * end);
        air(altitude(h, dir.y, (a + b) * 0.5)).2 * (b - a)
    }).sum();
    (-depth).exp()
}

fn sky(dir: Vec3, sun: Vec3) -> Vec3 {
    const N: usize = 32;
    let up = dir.y.max(0.01);
    let c = dir.dot(sun);
    let rayleigh = 3.0 / (16.0 * PI) * (1.0 + c * c);
    let g = 0.8f32;
    let mie = 3.0 / (8.0 * PI) * (1.0 - g * g) * (1.0 + c * c) / ((2.0 + g * g) * (1.0 + g * g - 2.0 * g * c).powf(1.5));
    let end = exit_distance(1.0, up);
    let (mut light, mut depth) = (Vec3::ZERO, Vec3::ZERO);
    for i in 0..N {
        let (a, b) = ((i as f32 / N as f32).powi(2) * end, ((i + 1) as f32 / N as f32).powi(2) * end);
        let h = altitude(1.0, up, (a + b) * 0.5);
        let (r, m, extinction) = air(h);
        depth += extinction * (b - a) * 0.5;
        // Light scattered more than once is roughly even in all directions.
        let single = r * rayleigh + Vec3::splat(m * mie);
        let multiple = (r + Vec3::splat(m)) / (4.0 * PI) * 0.25;
        light += (-depth).exp() * (single + multiple) * transmittance(h.max(1.0), sun) * (b - a);
        depth += extinction * (b - a) * 0.5;
    }
    light * lux::RAW_SUNLIGHT * SKY_GAIN
}

// ---------------------------------------------------------------- bake

/// The light at the points of all grids, one after another.
fn bake_bounce(cells: &Cells) -> Vec<Cube> {
    let turned = |count: usize| -> Vec<(Vec3, Vec3)> { (0..count).map(|i| {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
        let a = i as f32 * TAU * 0.618_034;
        let r = (1.0 - y * y).sqrt();
        let d = Vec3::new(a.cos() * r, y, a.sin() * r);
        (d, sky(d, cells.toward))
    }).collect() };
    // Through a window comes much light from few directions, so rooms need more rays.
    let (few, many) = (turned(RAYS), turned(RAYS * 14));
    let axes = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let mut cubes: Vec<Cube> = Vec::new();
    // In a room light is thrown back more often before it is gone.
    for bounce in 0..if cells.grids.len() > 1 { BOUNCES + 2 } else { BOUNCES } {
        let (few, many, last) = (&few, &many, &cubes);
        let mut new: Vec<Cube> = Vec::with_capacity(cells.grids.iter().map(Grid::count).sum());
        for (n, grid) in cells.grids.iter().enumerate() {
            // Outdoors hardly anything changes any more.
            if n == 0 && bounce >= BOUNCES { new.extend_from_slice(&last[..grid.count()]); continue; }
            let (probes, rays) = (grid.probes, if n == 0 { few } else { many });
            let slices = ComputeTaskPool::get().scope(|scope| {
                for z in 0..probes.z {
                    scope.spawn(async move {
                        let mut out = Vec::with_capacity((probes.x * probes.y) as usize);
                        for y in 0..probes.y {
                            for x in 0..probes.x {
                                let mut p = grid.point(UVec3::new(x, y, z));
                                // Lift buried probes to the surface, or they would leak darkness upward.
                                if n == 0 { p.y = p.y.max((cells.scene.ground)(p.x, p.z) + 0.35); }
                                let (mut cube, mut total, mut behind) = ([Vec3::ZERO; 6], [0.0f32; 6], 0);
                                // What lies in a room or in a wall takes the light of its neighbours instead.
                                let hidden = n == 0 && cells.grids[1..].iter().any(|g| g.room.holds(p, 0.3));
                                if !hidden { for (i, &(d, sky)) in rays.iter().enumerate() {
                                    let jitter = ((x * 7 + y * 13 + z * 29) as f32 * 0.618 + i as f32 * 0.755).fract();
                                    let (light, inside) = cells.trace(p, d, sky, jitter, last);
                                    behind += inside as usize;
                                    for (k, axis) in axes.iter().enumerate() {
                                        let w = d.dot(*axis).max(0.0);
                                        cube[k] += light * w;
                                        total[k] += w;
                                    }
                                } }
                                for k in 0..6 { cube[k] = cube[k] / total[k].max(1e-6) + grid.room.fill / PI; }
                                out.push((cube, !hidden && behind * 5 < rays.len()));
                            }
                        }
                        out
                    });
                }
            });
            // `scope` returns results in spawn order.
            let all = fill(slices.into_iter().flatten().collect(), probes);
            new.extend(if n == 0 { all } else { soften(all, probes) });
        }
        cubes = new;
    }
    cubes
}

/// Evens out the spots that remain from a limited number of rays: each point takes a quarter from its neighbours along every way.
fn soften(mut all: Vec<Cube>, size: UVec3) -> Vec<Cube> {
    for (axis, step) in [(0, 1), (1, size.x), (2, size.x * size.y)] {
        let old = all.clone();
        for (i, c) in all.iter_mut().enumerate() {
            let at = (i as u32 / step) % size[axis];
            let (a, b) = (if at > 0 { i - step as usize } else { i }, if at + 1 < size[axis] { i + step as usize } else { i });
            for k in 0..6 { c[k] = old[i][k] * 0.5 + (old[a][k] + old[b][k]) * 0.25; }
        }
    }
    all
}

/// Points without light of their own get that of the nearest ones that have some.
fn fill(mut all: Vec<(Cube, bool)>, size: UVec3) -> Vec<Cube> {
    let (w, h, d) = (size.x as i32, size.y as i32, size.z as i32);
    if all.iter().any(|c| c.1) {
        loop {
            let mut found: Vec<(usize, Cube)> = Vec::new();
            for z in 0..d { for y in 0..h { for x in 0..w {
                let at = |x: i32, y: i32, z: i32| (x + w * (y + h * z)) as usize;
                if all[at(x, y, z)].1 { continue; }
                let (mut sum, mut n) = ([Vec3::ZERO; 6], 0.0);
                for (a, b, c) in [(x - 1, y, z), (x + 1, y, z), (x, y - 1, z), (x, y + 1, z), (x, y, z - 1), (x, y, z + 1)] {
                    if a < 0 || b < 0 || c < 0 || a >= w || b >= h || c >= d || !all[at(a, b, c)].1 { continue; }
                    for k in 0..6 { sum[k] += all[at(a, b, c)].0[k]; }
                    n += 1.0;
                }
                if n > 0.0 { found.push((at(x, y, z), sum.map(|v| v / n))); }
            } } }
            if found.is_empty() { break; }
            for (i, c) in found { all[i] = (c, true); }
        }
    }
    all.into_iter().map(|c| c.0).collect()
}

fn encode(cubes: &[Cube], probes: UVec3) -> Vec<u8> {
    let (w, h) = (probes.x as usize, probes.y as usize);
    let mut texels = vec![[f16::ZERO; 4]; cubes.len() * 6];
    for (i, cube) in cubes.iter().enumerate() {
        let (x, y, z) = (i % w, i / w % h, i / (w * h));
        for (k, c) in cube.iter().enumerate() {
            // Layout read by Bevy's irradiance_volume.wesl: axes along depth, positive side first.
            let (ty, tz) = (y + (k % 2) * h, z + (k / 2) * probes.z as usize);
            texels[x + w * (ty + 2 * h * tz)] = [f16::from_f32(c.x), f16::from_f32(c.y), f16::from_f32(c.z), f16::ONE];
        }
    }
    texels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

// ---------------------------------------------------------------- sunlight for the haze

/// Share of sunlight reaching each half-metre cell, and share of the sky's light, which is only missing in rooms.
fn bake_sunlit(cells: &Cells) -> Vec<u8> {
    let (fine, toward) = (cells.cells * 2, cells.toward);
    // Gaps between branches only make shafts where they line up along the sun, so the pattern of
    // gaps is laid out across the sunlight and changes slowly along it.
    let across = toward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let over = across.cross(toward);
    let clump = move |p: Vec3| {
        let (u, v, w) = (p.dot(across), p.dot(over), p.dot(toward) * 0.06);
        let a = (u * 1.7 + 1.3 * (v * 0.6 + w).sin()).sin() * (v * 1.1 + 1.1 * (u * 0.5 - w).cos()).sin();
        let b = (u * 3.9 + w + 0.8 * (v * 1.9).sin()).sin() * (v * 2.7 - w).cos();
        if a + 0.45 * b > 0.28 { 0.06 } else { 1.9 }
    };
    let slices = ComputeTaskPool::get().scope(|scope| {
        for z in 0..fine.z {
            scope.spawn(async move {
                let mut out = Vec::with_capacity((fine.x * fine.y * 2) as usize);
                for y in 0..fine.y {
                    for x in 0..fine.x {
                        let p = cells.min + (UVec3::new(x, y, z).as_vec3() + 0.5) * 0.5;
                        let mut depth = 0.0;
                        let mut t = 0.25;
                        while t < 60.0 && depth < 5.0 {
                            let q = p + toward * t;
                            if q.y > cells.min.y + cells.size.y { break; }
                            let d = cells.density_at(q);
                            if d > 0.0 { depth += d * clump(q) * 0.5; }
                            t += 0.5;
                        }
                        if depth < 5.0 && cells.walls.blocked(p, toward, 200.0) { depth = 9.0; }
                        out.push(((-depth).exp() * 255.0) as u8);
                        out.push(if cells.grids[1..].iter().any(|g| g.room.holds(p, 0.0)) { 0 } else { 255 });
                    }
                }
                out
            });
        }
    });
    slices.into_iter().flatten().collect()
}

// ---------------------------------------------------------------- cache and scheduling

fn fingerprint(scene: &BakeScene, toward: Vec3) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ VERSION;
    let mut add = |v: f32| h = (h ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01b3);
    for v in [scene.corner, scene.size, scene.ground_color, scene.crown_color, toward] { v.to_array().into_iter().for_each(&mut add); }
    add(scene.crown_density);
    for v in [scene.walls.len() as f32, scene.rooms.len() as f32, scene.lamps.len() as f32] { add(v); }
    for t in scene.walls.iter() { for v in t.at.into_iter().chain([t.color]) { v.to_array().into_iter().for_each(&mut add); } }
    for r in &scene.rooms { r.at.to_array().into_iter().chain(r.fill.to_array()).chain(r.turn.to_array()).chain(r.size.to_array()).for_each(&mut add); }
    for b in &scene.lamps { b.at.to_array().into_iter().chain(b.power.to_array()).chain([b.range]).chain(b.spot.map_or([0.0; 4], |(d, c)| [d.x, d.y, d.z, c])).for_each(&mut add); }
    for c in &scene.crowns { c.base.to_array().into_iter().chain([c.height, c.radius]).for_each(&mut add); }
    // The ground is a function, so look at it every four metres.
    let steps = |s: f32| (s / 4.0) as u32;
    for z in 0..=steps(scene.size.z) {
        for x in 0..=steps(scene.size.x) { add((scene.ground)(scene.corner.x + x as f32 * 4.0, scene.corner.z + z as f32 * 4.0)); }
    }
    h
}

/// Read a cached bake, or compute and store it.
fn cached(folder: Option<&Path>, name: String, bytes: usize, bake: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    let path = folder.map(|f| f.join(&name));
    if let Some(data) = path.as_ref().and_then(|p| std::fs::read(p).ok()).filter(|d| d.len() == bytes) { return data; }
    let start = std::time::Instant::now();
    let data = bake();
    info!("baked {name} in {:.1} s", start.elapsed().as_secs_f32());
    if let (Some(folder), Some(path)) = (folder, path)
        && let Err(e) = std::fs::create_dir_all(folder).and_then(|_| std::fs::write(&path, &data)) { warn!("could not store {}: {e}", path.display()); }
    data
}

/// The sunlight for the haze, and the light of each grid.
type Baked = (Vec<u8>, Vec<Vec<u8>>);
fn bake(scene: BakeScene, toward: Vec3, folder: Option<PathBuf>) -> Baked {
    let (cells, id, grids) = (grid(scene.size), fingerprint(&scene, toward), grids(&scene));
    let volume = |v: UVec3| (v.x * v.y * v.z) as usize;
    // Only built when something is missing from the cache.
    let ready = std::cell::OnceCell::new();
    let ready = || ready.get_or_init(|| Cells::new(&scene, toward));
    let sunlit = cached(folder.as_deref(), format!("sunlit_{id:016x}.bin"), volume(cells * 2) * 2, || bake_sunlit(ready()));
    let all = cached(folder.as_deref(), format!("bounce_{id:016x}.bin"), grids.iter().map(Grid::count).sum::<usize>() * 6 * 8, || {
        let cubes = bake_bounce(ready());
        grids.iter().flat_map(|g| encode(&cubes[g.first..g.first + g.count()], g.probes)).collect()
    });
    let mut rest = &all[..];
    (sunlit, grids.iter().map(|g| { let (a, b) = rest.split_at(g.count() * 6 * 8); rest = b; a.to_vec() }).collect())
}

/// The light at a point of a grid, read back from its picture: the mean over all sides, and each side.
fn read(voxels: &[u8], probes: UVec3, c: UVec3) -> Cube {
    let (w, h) = (probes.x, probes.y);
    std::array::from_fn(|k| {
        let k = k as u32;
        let i = (c.x + w * (c.y + (k % 2) * h + 2 * h * (c.z + (k / 2) * probes.z))) as usize * 8;
        let v = |o: usize| f16::from_le_bytes([voxels[i + o], voxels[i + o + 1]]).to_f32();
        Vec3::new(v(0), v(2), v(4))
    })
}
/// How bright a grid is, for the eye. Points in walls and near lamps do not decide.
fn brightness(voxels: &[u8], probes: UVec3, only: impl Fn(UVec3) -> bool) -> f32 {
    let mut all: Vec<f32> = Vec::new();
    for z in 0..probes.z { for y in 0..probes.y { for x in 0..probes.x { let c = UVec3::new(x, y, z); if only(c) { all.push(read(voxels, probes, c).iter().sum::<Vec3>().dot(Vec3::new(0.2126, 0.7152, 0.0722)) / 6.0); } } } }
    if all.is_empty() { return 0.0; }
    all.sort_by(f32::total_cmp);
    all[all.len() / 2]
}

/// What the shaders need to know about the light.
#[derive(Resource, Clone, Debug)]
pub struct Light {
    /// False while light is being baked.
    pub ready: bool,
    /// There is baked light, if perhaps of an earlier scene.
    pub(crate) usable: bool,
    /// Share of sunlight left after the atmosphere.
    pub(crate) sun: Vec3,
    pub(crate) corner: Vec3,
    pub(crate) size: Vec3,
    /// How bright the light of the sky is outdoors, and in every room.
    outdoors: f32,
    pub(crate) rooms: Vec<(Room, f32)>,
}
impl Default for Light {
    fn default() -> Self { Self { ready: false, usable: false, sun: Vec3::ONE, corner: Vec3::ZERO, size: Vec3::ONE, outdoors: 1.0, rooms: Vec::new() } }
}
impl Light {
    /// Steps by which the eye opens at this place, as it does in a dark room. 0 outdoors.
    pub fn eye(&self, p: Vec3) -> f32 {
        let Some((_, bright)) = self.rooms.iter().find(|(r, _)| r.holds(p, 0.0)) else { return 0.0 };
        // Not all the way: a dark room should still look dark.
        ((bright.max(1e-4) / self.outdoors.max(1e-3)).log2() * 0.72).clamp(-7.0, 0.0)
    }
}

#[derive(Resource)]
pub(crate) struct Baking {
    task: Task<Baked>,
    grids: Vec<Grid>,
    corner: Vec3,
    size: Vec3,
    toward: Vec3,
}

#[derive(Component)]
pub(crate) struct BakedVolume;
/// The light of one room.
#[derive(Component)]
pub(crate) struct RoomLight(Room);

pub(crate) fn start(
    mut commands: Commands,
    (scene, sun, engine): (Res<BakeScene>, Single<Ref<Sun>>, Res<Engine>),
    (busy, time): (Option<Res<Baking>>, Res<Time<Real>>),
    mut light: ResMut<Light>,
    (mut wait, mut last): (Local<Option<f32>>, Local<Option<Vec3>>),
) {
    // Bake at once the first time. Later, wait until a value being dragged has come to rest, and for the bake before.
    let first = last.is_none();
    if scene.is_changed() || (sun.is_changed() && *last != Some(sun.toward())) {
        *wait = Some(if first { 0.0 } else { 0.4 });
        *last = Some(sun.toward());
        light.ready = false;
    }
    let Some(left) = &mut *wait else { return };
    *left -= time.delta_secs();
    if *left > 0.0 || busy.is_some() { return; }
    *wait = None;
    light.ready = false;
    let (scene, toward, folder) = (scene.clone(), sun.toward(), engine.cache.clone());
    let (corner, size, grids) = (scene.corner, scene.size, grids(&scene));
    commands.insert_resource(Baking { grids, task: AsyncComputeTaskPool::get().spawn(async move { bake(scene, toward, folder) }), corner, size, toward });
}

/// A flat level after one with sun: what was baked for that one is of no use here.
pub(crate) fn drop_for_flat(mut commands: Commands, flat: Query<(), Added<crate::camera::Flat>>, old: Query<Entity, With<BakedVolume>>, mut light: ResMut<Light>) {
    if flat.is_empty() { return; }
    old.iter().for_each(|e| commands.entity(e).despawn());
    commands.remove_resource::<BakeScene>();
    commands.remove_resource::<Baking>();
    *light = Light::default();
}

pub(crate) fn finish(
    mut commands: Commands,
    (mut task, mut light): (ResMut<Baking>, ResMut<Light>),
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<BakedVolume>>,
) {
    let Some((sunlit, bounce)) = block_on(poll_once(&mut task.task)) else { return };
    commands.remove_resource::<Baking>();
    old.iter().for_each(|e| commands.entity(e).despawn());
    let cells = grid(task.size);
    let (fine, size) = (cells * 2, cells.as_vec3());
    let extent = |v: UVec3| Extent3d { width: v.x, height: v.y, depth_or_array_layers: v.z };
    let mut rooms = Vec::new();
    let mut outdoors = 1.0;
    for (n, (g, bounce)) in task.grids.iter().zip(bounce).enumerate() {
        let place = Transform { translation: g.room.at, rotation: g.room.turn, scale: g.room.size };
        // The lowest free layer outdoors counts, about: up there it is always bright.
        if n == 0 { outdoors = brightness(&bounce, g.probes, |c| c.y == g.probes.y / 2); } else { rooms.push((g.room, brightness(&bounce, g.probes, |_| true))); }
        let around = (n > 0).then(|| read(&bounce, g.probes, g.probes / 2));
        if n == 0 { commands.insert_resource(OpenSky(read(&bounce, g.probes, UVec3::new(g.probes.x / 2, g.probes.y - 1, g.probes.z / 2)))); }
        let mut voxels = Image::new(extent(g.probes * UVec3::new(1, 2, 3)), TextureDimension::D3, bounce, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
        voxels.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        // The scene as a whole weighs so little that rooms cover it, and all the same where there is nothing else.
        let falloff = if n == 0 { Vec3::splat(1000.0) } else { Vec3::splat(0.002) };
        let mut e = commands.spawn((BakedVolume, LightProbe { falloff, ..default() }, IrradianceVolume { voxels: images.add(voxels), intensity: 1.0, ..default() }, place));
        if let Some(cube) = around {
            e.insert(RoomLight(g.room));
            // Smooth things mirror the room and not the sky.
            let picture = images.add(mirror(&cube));
            commands.spawn((BakedVolume, RoomLight(g.room), LightProbe::default(), bevy::light::EnvironmentMapLight { diffuse_map: picture.clone(), specular_map: picture, intensity: 1.0, ..default() }, place));
        }
    }
    let sunlit = Image::new(extent(fine), TextureDimension::D3, sunlit, TextureFormat::Rg8Unorm, RenderAssetUsages::RENDER_WORLD);
    commands.insert_resource(crate::haze::Sunlit(images.add(sunlit)));
    *light = Light { ready: true, usable: true, sun: transmittance(1.0, task.toward), corner: task.corner, size, outdoors, rooms };
}

/// The world goes on where no light was baked: with this resource it gets the light of the open sky there.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Beyond;
/// Light high above the middle of the scene.
#[derive(Resource)]
pub(crate) struct OpenSky(Cube);
#[derive(Component)]
pub(crate) struct Wide;
/// It costs a little everywhere, so it is only there when it is needed.
pub(crate) fn light_beyond(mut commands: Commands, wanted: Option<Res<Beyond>>, sky: Option<Res<OpenSky>>, light: Res<Light>, there: Query<Entity, With<Wide>>, mut images: ResMut<Assets<Image>>) {
    let (Some(_), Some(sky)) = (wanted, sky) else { for e in &there { commands.entity(e).despawn(); } return };
    if !there.is_empty() && !sky.is_changed() { return; }
    for e in &there { commands.entity(e).despawn(); }
    let probes = UVec3::splat(2);
    let voxels = encode(&[sky.0; 8], probes);
    let mut image = Image::new(Extent3d { width: 2, height: 4, depth_or_array_layers: 6 }, TextureDimension::D3, voxels, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    // It weighs next to nothing, so that whatever was baked covers it.
    commands.spawn((BakedVolume, Wide, LightProbe { falloff: Vec3::splat(1e8), ..default() }, IrradianceVolume { voxels: images.add(image), intensity: 1.0, ..default() }, Transform::from_translation(light.corner + light.size * 0.5).with_scale(Vec3::new(6000.0, 3000.0, 6000.0))));
}

/// Six sides of one colour each.
fn mirror(cube: &Cube) -> Image {
    const SIDE: usize = 4;
    let mut data = Vec::new();
    // Bevy turns the direction's z around, so the last two change places.
    for k in [0, 1, 2, 3, 5, 4] { for _ in 0..SIDE * SIDE { for v in cube[k].extend(1.0).to_array() { data.extend(f16::from_f32(v).to_le_bytes()); } } }
    let mut i = Image::new(Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: 6 }, TextureDimension::D2, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    i.texture_view_descriptor = Some(bevy::render::render_resource::TextureViewDescriptor { dimension: Some(bevy::render::render_resource::TextureViewDimension::Cube), ..default() });
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    i
}

/// Bevy takes no more than eight light volumes for a picture, and the nearest first. The rooms near the camera are chosen here, so that two places are always left, for the whole scene and what is beyond it.
pub(crate) fn choose_rooms(cameras: Query<&GlobalTransform, With<crate::camera::EngineCamera>>, mut rooms: Query<(&RoomLight, &mut Visibility, Has<IrradianceVolume>)>) {
    let Some(eye) = cameras.iter().next().map(|c| c.translation()) else { return };
    let far = |r: &Room| { let q = (r.turn.inverse() * (eye - r.at)).abs() - r.size * 0.5; q.max(Vec3::ZERO).length() };
    let mut all: Vec<f32> = rooms.iter().filter(|r| r.2).map(|r| far(&r.0.0)).collect();
    all.sort_by(f32::total_cmp);
    let limit = all.get(5).copied().unwrap_or(f32::MAX).min(90.0);
    for (r, mut v, _) in &mut rooms { v.set_if_neq(if far(&r.0) <= limit { Visibility::Inherited } else { Visibility::Hidden }); }
}

pub(crate) fn apply_strength(settings: Res<crate::settings::Settings>, mut volumes: Query<&mut IrradianceVolume, With<BakedVolume>>) {
    for mut v in &mut volumes { if v.intensity != settings.bounce { v.intensity = settings.bounce; } }
}

/// The eye gets used to the dark of a room, and to the light outside, in about a second.
pub(crate) fn open_eyes(
    settings: Res<crate::settings::Settings>, light: Res<Light>, time: Res<Time<Real>>, mut now: Local<f32>,
    mut cameras: Query<(&GlobalTransform, &mut bevy::camera::Exposure), (With<crate::camera::EngineCamera>, Without<crate::camera::Flat>)>,
    mut air: Query<(&bevy::light::Atmosphere, &mut GlobalTransform), Without<crate::camera::EngineCamera>>,
) {
    for (place, mut e) in &mut cameras {
        let want = light.eye(place.translation()) * settings.adapt;
        *now += (want - *now) * (1.0 - (-2.6 * time.delta_secs()).exp());
        if (*now - want).abs() < 0.01 { *now = want; }
        let ev = settings.exposure + *now;
        if e.ev100 != ev { e.ev100 = ev; }
        // The air between the walls is lit by the sky as if they were not there, and an eye used to the dark would see
        // that as a blue veil. On a larger planet the same way is a shorter one.
        for (a, mut planet) in &mut air {
            let large = (-*now).exp2();
            if (planet.to_scale_rotation_translation().0.x - large).abs() > 1e-3 * large { *planet = Transform::from_xyz(0.0, -a.inner_radius * large, 0.0).with_scale(Vec3::splat(large)).into(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walls::boxed;
    /// A room of six walls, four metres wide, with a hole for a window in one of them.
    fn room(window: bool, lamp: bool) -> BakeScene {
        let c = Vec3::splat(0.6);
        let slab = |at: Vec3, size: Vec3| boxed(Transform::from_translation(at), size, c);
        let mut walls = [slab(Vec3::new(0.0, -0.1, 0.0), Vec3::new(4.4, 0.2, 4.4)), slab(Vec3::new(0.0, 3.1, 0.0), Vec3::new(4.4, 0.2, 4.4)), slab(Vec3::new(-2.1, 1.5, 0.0), Vec3::new(0.2, 3.2, 4.4)), slab(Vec3::new(2.1, 1.5, 0.0), Vec3::new(0.2, 3.2, 4.4)), slab(Vec3::new(0.0, 1.5, -2.1), Vec3::new(4.4, 3.2, 0.2))].concat();
        if window { walls.extend([slab(Vec3::new(0.0, 0.5, 2.1), Vec3::new(4.4, 1.0, 0.2)), slab(Vec3::new(0.0, 2.75, 2.1), Vec3::new(4.4, 0.7, 0.2))].concat()); } else { walls.extend(slab(Vec3::new(0.0, 1.5, 2.1), Vec3::new(4.4, 3.2, 0.2))); }
        let lamps = if lamp { vec![Bulb { at: Vec3::new(0.0, 2.6, 0.0), power: Vec3::splat(100.0), range: 12.0, spot: None }] } else { vec![] };
        BakeScene { corner: Vec3::new(-12.0, -2.0, -12.0), size: Vec3::new(24.0, 12.0, 24.0), walls: Arc::new(walls), rooms: vec![Room { at: Vec3::new(0.0, 1.5, 0.0), turn: Quat::IDENTITY, size: Vec3::new(4.1, 3.1, 4.1), fill: Vec3::ZERO }], lamps, ..default() }
    }
    fn mean(scene: BakeScene) -> (f32, f32) {
        ComputeTaskPool::get_or_init(Default::default);
        let g = grids(&scene);
        let (_, all) = bake(scene, Vec3::new(0.3, 0.8, 0.5).normalize(), None);
        (brightness(&all[0], g[0].probes, |c| c.y == 2), brightness(&all[1], g[1].probes, |_| true))
    }
    #[test]
    fn walls_keep_the_light_out_and_lamps_bring_it_in() {
        let (out, closed) = mean(room(false, false));
        assert!(out > 500.0, "{out}");
        assert!(closed < out * 1e-4, "a closed room is dark: {closed} of {out}");
        let (_, open) = mean(room(true, false));
        assert!(open > out * 0.02 && open < out * 0.8, "a window lets some in: {open} of {out}");
        let (out2, lit) = mean(room(false, true));
        assert!(lit > 3.0 && lit < 100.0, "a lamp is thrown back by the walls: {lit}");
        assert!((out2 / out - 1.0).abs() < 0.05, "and does not get out");
    }
    #[test]
    fn the_eye_opens_indoors() {
        let r = Room { at: Vec3::ZERO, turn: Quat::from_rotation_y(0.7), size: Vec3::splat(4.0), fill: Vec3::ZERO };
        let l = Light { outdoors: 1000.0, rooms: vec![(r, 60.0)], ..default() };
        assert!(l.eye(Vec3::ZERO) < -2.0 && l.eye(Vec3::X * 5.0) == 0.0);
    }
}
