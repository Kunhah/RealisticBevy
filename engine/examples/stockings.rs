//! Sheer stockings on a pair of display legs, with running water: `cargo run --release -p stillwood --example stockings`.
//! Needs the files made by `tools/setup_legs.sh`.
//!
//! Drag the fabric with the left mouse button: gently and it springs back, hard and it tears. M mends it. Right button
//! turns the view, the wheel moves closer. C puts on a new pair (the last one is bare skin), R turns the water on and off, F looks closely, V at the feet, Escape opens the settings.
//!
//! The fabric is an elastic tube that slides over the leg but never leaves it. It is narrower than the leg, so it is
//! always under tension. How far each part is stretched goes to the shader, which makes it more or less see-through.
//! Where threads are pulled too far a hole opens and grows into an uneven circle. Strands stay attached across it, and
//! some of them snap. Smaller holes open around it, and now and then stitches run up or down the leg.
use bevy::{
    asset::{AssetPlugin, RenderAssetUsages},
    image::{ImageSampler, ImageSamplerDescriptor},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    mesh::{Indices, PrimitiveTopology, UvChannel},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{ComputeTaskPool, ParallelSlice, ParallelSliceMut, TaskPool},
};
use std::{f32::consts::{PI, TAU}, path::{Path, PathBuf}, sync::Arc};
use stillwood::{body::{Stocking, pores, stocking, torn, traced}, capture::{Action, Capture, Task}, field::DistanceField, prelude::*, water::{self, Basin, Spout, Water, WaterMaterial}};

/// Threads of the simulation around and along the leg.
const AROUND: usize = 48;
const ALONG: usize = 120;
/// Drawn points per simulated one, in each direction.
const FINER: usize = 2;
const STEPS: usize = 6;
/// Where the hem sits, as a share of the leg.
const HEM: f32 = 0.10;
/// Pull in metres that the fabric withstands before it slides, and the same for the elastic band at the hem.
const GRIP: f32 = 0.00012;
const BAND_GRIP: f32 = 0.0025;
/// Share of the way home that fabric creeps back in each step. Tension alone leaves it lying where friction stops it.
const RETURN: f32 = 0.004;
/// The same for fabric right under the hand.
const HOLD: f32 = 0.3;
/// Threads break at this many times the length they have when worn, and in the elastic band at this one.
const BREAK: f32 = 1.85;
const BAND_BREAK: f32 = 2.4;
/// From the ankle to the toes, where every movement of the fabric stretches it.
const FOOT_BREAK: f32 = 3.0;
/// The furthest, in cells, that whole fabric spreads the pull of the hand.
const SPREAD: f32 = 7.0;
/// Rows that can tear or run: not the toe, and the band only when pulled very hard.
const BAND: f32 = 10.0;
const TOE: f32 = 112.0;
/// Dots of the picture of holes for each cell. About a millimetre each.
const DOTS: UVec2 = UVec2::new(8, 6);
/// One cell of the simulation, in angle and length.
const CELL: Vec2 = Vec2::new(TAU / AROUND as f32, (1.0 - HEM) / ALONG as f32);
/// The floor of the tray, between the feet.
const FOOT: Vec3 = Vec3::new(0.0, 0.62, 0.0);
/// The legs stand a little above it, which leaves room for the fabric.
const STAND: f32 = 0.0015;
/// The map of wet places on each leg, around and along.
const DAMP: UVec2 = UVec2::new(64, 144);

fn assets() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets") }
fn open(name: &str) -> Vec<u8> { std::fs::read(assets().join("objects").join(name)).unwrap_or_else(|e| panic!("{name}: {e}. Run tools/setup_legs.sh")) }

fn main() {
    let mut app = App::new();
    let settings = Settings { shadow_distance: 12.0, haze: 0.0, exposure: 13.0, ..default() };
    app.add_plugins((DefaultPlugins.set(AssetPlugin { file_path: assets().to_string_lossy().into_owned(), ..default() }), EnginePlugin { settings, ..default() }))
        .init_resource::<Orbit>()
        .add_systems(Startup, setup)
        .add_systems(Update, ((change_fabric, orbit, drag, simulate).chain(), soak));
    // For automatic tests: one argument, a folder for pictures.
    if let Some(folder) = std::env::args().nth(1) {
        app.insert_resource(Capture { task: Task::Script(test_script(Path::new(&folder))), path: Arc::new(|_| Transform::IDENTITY), length: 1.0, scene_ready: true });
    }
    app.run();
}

fn test_script(folder: &Path) -> std::collections::VecDeque<Action> {
    use bevy::{input::ButtonState::{Pressed, Released}, math::DVec2};
    let shot = |name: &str| Action::Shot(folder.join(name));
    let key = |k| [Action::Key(k, Pressed), Action::Key(k, Released)];
    let mut s = std::collections::VecDeque::from([shot("black.png")]);
    s.extend(key(KeyCode::KeyF));
    s.extend([Action::Wait(0.5), shot("close.png"), Action::Aim(DVec2::new(-0.24, 0.0)), Action::Button(Pressed)]);
    s.extend((1..=5).map(|i| Action::Aim(DVec2::new(-0.24, 0.011 * i as f64))));
    s.extend([Action::Wait(1.0), shot("pulled.png")]);
    s.extend((1..=20).map(|i| Action::Aim(DVec2::new(-0.24 + 0.003 * i as f64, 0.055 + 0.013 * i as f64))));
    s.extend([Action::Wait(0.6), shot("tearing.png"), Action::Button(Released), Action::Wait(2.0), shot("torn.png")]);
    for _ in 0..3 { s.extend(key(KeyCode::KeyC)); }
    s.extend([Action::Wait(1.0), shot("skin_close.png")]);
    s.extend(key(KeyCode::KeyF));
    s.extend([Action::Wait(0.5), shot("skin.png")]);
    s.extend(key(KeyCode::KeyV));
    s.extend([Action::Wait(0.5), shot("feet.png")]);
    s.extend(key(KeyCode::KeyR));
    s.extend([Action::Wait(4.0), shot("still.png")]);
    s
}

// ---------------------------------------------------------------- the leg

/// A point of the surface with its slopes along both directions.
#[derive(Clone, Copy, Default)]
struct Spot { at: Vec3, by_angle: Vec3, by_length: Vec3 }
impl Spot {
    fn normal(&self) -> Vec3 { self.by_length.cross(self.by_angle).normalize_or(Vec3::Y) }
    /// The change of angle and length that comes closest to a movement in space.
    fn toward(&self, d: Vec3) -> Vec2 {
        let (a, b, c) = (self.by_angle.length_squared(), self.by_angle.dot(self.by_length), self.by_length.length_squared());
        let (p, q) = (self.by_angle.dot(d), self.by_length.dot(d));
        let det = (a * c - b * b).max(1e-9);
        Vec2::new(c * p - b * q, a * q - b * p) / det
    }
}

/// The surface of a leg as a table. Its coordinates are an angle (0 is the front) and a length from 0 to 1.
#[derive(Component)]
struct Leg {
    table: Vec<Spot>,
    /// Some points of the table by the cube of 2 cm they lie in.
    index: HashMap<IVec3, Vec<Vec2>>,
}
impl Leg {
    const ANGLES: usize = 256;
    const LENGTHS: usize = 511;

    /// The file holds one leg; `side` is 1 for that one and -1 for its mirror image.
    fn new(side: f32) -> Self {
        let bytes = open("leg_surface.bin");
        assert_eq!(bytes[..8], [(Self::ANGLES as u32).to_le_bytes(), (Self::LENGTHS as u32 + 1).to_le_bytes()].concat());
        let f: Vec<f32> = bytes[8..].chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        // Angles run the same way around on both legs, seen from above.
        let at = |i: usize, j: usize| {
            let i = if side > 0.0 { i } else { Self::ANGLES - i } % Self::ANGLES;
            let k = (j * Self::ANGLES + i) * 3;
            FOOT + Vec3::new(f[k] * side, f[k + 1] + STAND, f[k + 2])
        };
        let mut table = Vec::with_capacity(Self::ANGLES * (Self::LENGTHS + 1));
        for j in 0..=Self::LENGTHS {
            for i in 0..Self::ANGLES {
                let (lo, hi) = (j.saturating_sub(1), (j + 1).min(Self::LENGTHS));
                table.push(Spot {
                    at: at(i, j),
                    by_angle: (at(i + 1, j) - at(i + Self::ANGLES - 1, j)) * Self::ANGLES as f32 / (2.0 * TAU),
                    by_length: (at(i, hi) - at(i, lo)) * Self::LENGTHS as f32 / (hi - lo) as f32,
                });
            }
        }
        let mut index: HashMap<IVec3, Vec<Vec2>> = HashMap::default();
        for (n, s) in table.iter().enumerate().filter(|(n, _)| n % 4 == 0 && n / Self::ANGLES % 4 == 0) {
            index.entry((s.at / 0.02).floor().as_ivec3()).or_default().push(Self::place(n));
        }
        Self { table, index }
    }

    /// Coordinates of an entry of the table.
    fn place(n: usize) -> Vec2 { Vec2::new((n % Self::ANGLES) as f32 / Self::ANGLES as f32 * TAU, (n / Self::ANGLES) as f32 / Self::LENGTHS as f32) }

    /// The place on the leg closest to a point within about 2 cm of it.
    fn locate(&self, p: Vec3) -> Option<Vec2> {
        let c = (p / 0.02).floor().as_ivec3();
        (0..27).filter_map(|k| self.index.get(&(c + IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1)))).flatten().copied()
            .min_by(|a, b| self.spot(*a).at.distance_squared(p).total_cmp(&self.spot(*b).at.distance_squared(p)))
    }

    fn spot(&self, p: Vec2) -> Spot {
        let x = (p.x / TAU).rem_euclid(1.0) * Self::ANGLES as f32;
        let y = p.y.clamp(0.0, 1.0) * Self::LENGTHS as f32;
        let (i, j) = (x as usize % Self::ANGLES, (y as usize).min(Self::LENGTHS - 1));
        let (fx, fy) = (x.fract(), y - j as f32);
        let at = |i: usize, j: usize| self.table[j * Self::ANGLES + i % Self::ANGLES];
        let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
        let mix = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| a.lerp(b, fx).lerp(c.lerp(d, fx), fy);
        Spot { at: mix(a.at, b.at, c.at, d.at), by_angle: mix(a.by_angle, b.by_angle, c.by_angle, d.by_angle), by_length: mix(a.by_length, b.by_length, c.by_length, d.by_length) }
    }

    /// Where a ray first meets the leg, and how far along the ray.
    fn hit(&self, ray: Ray3d) -> Option<(Vec2, f32)> {
        let along = |s: &Spot| (s.at - ray.origin).dot(*ray.direction);
        let (n, s) = self.table.iter().enumerate()
            .filter(|(_, s)| s.normal().dot(*ray.direction) < 0.0 && (s.at - ray.origin).cross(*ray.direction).length_squared() < 0.004f32.powi(2))
            .min_by(|a, b| along(a.1).total_cmp(&along(b.1)))?;
        // Between the points of the table, follow the surface to the ray.
        let t = (s.at - ray.origin).dot(s.normal()) / ray.direction.dot(s.normal()).min(-0.2);
        Some((Self::place(n) + s.toward((ray.get_point(t) - s.at).clamp_length_max(0.006)), t))
    }
}

// ---------------------------------------------------------------- the fabric

#[derive(Component)]
struct Fabric {
    /// Where each crossing of threads sits on the leg. Rows of `AROUND`, from the hem to the toe.
    nodes: Vec<Vec2>,
    /// Where it sat when the stocking was put on.
    home: Vec<Vec2>,
    /// Length at rest of the thread to the next node around, and to the next row.
    rest: Vec<Vec2>,
    held: bool,
    /// The part of the fabric under the hand, by where it was put on, and where on the leg the hand took it.
    grabbed_at: Vec2,
    hand: Vec2,
    /// How far the hand has moved since.
    pull: Vec2,
    /// How wide the pull spreads now, in cells.
    spread: f32,
    /// Length when worn of the threads in `rest`.
    worn: Vec<Vec2>,
    /// How much is left of the cell right of and below each node, 0 to 1.
    cells: Vec<f32>,
    /// Extra way around holes from the hand to each node, in cells.
    detour: Vec<f32>,
    /// Nodes with nothing but holes around them.
    loose: Vec<bool>,
    tears: Vec<Hole>,
    /// The hole that the hand is tearing open now.
    opening: Option<usize>,
    runs: Vec<Run>,
    /// Movement of the hand that may still break threads, in cells. A hand that rests tears nothing.
    effort: f32,
    chance: u32,
    holes: Handle<Image>,
    /// The picture is out of date.
    fresh: bool,
    /// Frames left until everything has come to rest.
    awake: u32,
    mesh: Handle<Mesh>,
}

/// A strand of fabric that stays attached across a hole. Its shape grows with the hole.
struct Strand {
    /// The directions of its two ends, and how far its middle hangs to the side, in radii.
    ends: [f32; 2],
    bend: f32,
    /// Half its width in the middle, in metres.
    thin: f32,
    /// The radius at which it snaps, and where along it.
    snaps: f32,
    at: f32,
}

/// A hole, in the coordinates of the fabric, counted in cells.
struct Hole {
    at: Vec2,
    /// Size of a cell there in metres.
    cell: Vec2,
    /// How far it has torn and how far it can, in metres.
    radius: f32,
    most: f32,
    wave: Vec3,
    strands: Vec<Strand>,
    /// The hole that small ones around it grow with, or itself.
    main: usize,
    /// How open each dot is, and the low corner and size of that part of the picture.
    dots: Vec<u8>,
    corner: IVec2,
    size: IVec2,
    old: bool,
}
impl Hole {
    /// From its middle, in metres on the leg.
    fn from_middle(&self, p: Vec2) -> Vec2 {
        let half = AROUND as f32 / 2.0;
        Vec2::new((p.x - self.at.x + half).rem_euclid(AROUND as f32) - half, p.y - self.at.y) * self.cell
    }
    fn reach(&self, angle: f32) -> f32 {
        let w = Vec3::new(2.0, 3.0, 5.0) * angle + self.wave;
        self.radius * (1.0 + 0.13 * w.x.sin() + 0.11 * w.y.sin() + 0.07 * w.z.sin())
    }
    /// How far a point is inside the open part, in metres. Below 0 there is fabric.
    fn depth(&self, p: Vec2) -> f32 {
        let d = self.from_middle(p);
        let mut open = self.reach(d.y.atan2(d.x)) - d.length();
        if open < -0.004 { return open; }
        for s in &self.strands {
            let [a, b] = s.ends.map(|e| Vec2::from_angle(e) * self.reach(e) * 1.05);
            let middle = (a + b) * 0.5 + (b - a).perp() * s.bend;
            let point = |t: f32| a.lerp(middle, t).lerp(middle.lerp(b, t), t);
            const PARTS: usize = 6;
            let (mut near, mut share) = (f32::MAX, 0.0);
            for k in 0..PARTS {
                let (t, e) = (k as f32 / PARTS as f32, (k + 1) as f32 / PARTS as f32);
                let (from, to) = (point(t), point(e));
                let u = ((d - from).dot(to - from) / (to - from).length_squared().max(1e-12)).clamp(0.0, 1.0);
                let far = d.distance(from.lerp(to, u));
                if far < near { (near, share) = (far, t + (e - t) * u); }
            }
            // Wide where it is attached, like a web.
            let mut half = s.thin * (self.radius / 0.010).min(1.0) + self.radius * 0.24 * (2.0 * share - 1.0).abs().powi(4);
            // Once snapped, both ends shrink back to points.
            let gap = ((self.radius / s.snaps - 1.0) * 1.6).clamp(0.0, 0.8);
            if gap > 0.0 { half = half.min(((share - s.at).abs() - gap * 0.5) * 0.02); }
            open = open.min(near - half);
        }
        open
    }
    fn draw(&mut self) {
        let dots = DOTS.as_vec2();
        let far = ((self.radius * 1.35 + 0.004) / self.cell * dots).ceil().as_ivec2();
        self.corner = (self.at * dots).as_ivec2() - far;
        self.size = far * 2 + 1;
        let (corner, size) = (self.corner, self.size);
        let this = &*self;
        let rows: Vec<i32> = (0..size.y).collect();
        let parts = rows.par_chunk_map(ComputeTaskPool::get_or_init(TaskPool::default), 16, |_, rows| rows.iter().flat_map(|y| (0..size.x).map(move |x| {
            // Fades over 6 mm, which the shader needs for uneven edges.
            ((0.5 + this.depth(((corner + IVec2::new(x, *y)).as_vec2() + 0.5) / dots) / 0.006).clamp(0.0, 1.0) * 255.0) as u8
        })).collect::<Vec<u8>>());
        self.dots = parts.concat();
        self.old = false;
    }
}

/// Stitches that come undone one below the other: a column, from one row to another, and how many rows are left to go.
struct Run { column: f32, from: f32, to: f32, left: f32 }
impl Run {
    /// How much a point is part of it.
    fn covers(&self, p: Vec2) -> f32 {
        let half = AROUND as f32 / 2.0;
        let x = (p.x - self.column + half).rem_euclid(AROUND as f32) - half - 0.06 * (p.y * 0.9).sin();
        let (low, high) = (self.from.min(self.to), self.from.max(self.to));
        if p.y < low || p.y > high { return 0.0; }
        // It narrows toward its end.
        let wide = 0.20 * ((p.y - self.to).abs() / 5.0).min(1.0);
        (1.0 - (x.abs() - wide) / 0.12).clamp(0.0, 1.0)
    }
}

/// The shorter way from one angle to another.
fn turn(a: f32) -> f32 { (a + PI).rem_euclid(TAU) - PI }
fn right_of(n: usize) -> usize { n / AROUND * AROUND + (n + 1) % AROUND }
fn left_of(n: usize) -> usize { n / AROUND * AROUND + (n + AROUND - 1) % AROUND }

impl Fabric {
    fn new(leg: &Leg, mesh: Handle<Mesh>) -> Self {
        let nodes: Vec<Vec2> = (0..=ALONG).flat_map(|j| (0..AROUND).map(move |i| {
            Vec2::new(i as f32 / AROUND as f32 * TAU, HEM + (1.0 - HEM) * j as f32 / ALONG as f32)
        })).collect();
        let at: Vec<Vec3> = nodes.iter().map(|n| leg.spot(*n).at).collect();
        let mut rest = Vec::with_capacity(nodes.len());
        for j in 0..=ALONG {
            let row = &at[j * AROUND..(j + 1) * AROUND];
            let around = (0..AROUND).map(|i| row[i].distance(row[(i + 1) % AROUND])).sum::<f32>();
            // Knitted narrower than the leg and only roughly in its shape, so thigh and calf stretch it most.
            let around = 0.6 * (0.6 * around + 0.4 * 0.30f32.min(around * 2.0)) / AROUND as f32;
            for i in 0..AROUND {
                rest.push(Vec2::new(around, if j < ALONG { at[j * AROUND + i].distance(at[(j + 1) * AROUND + i]) / 1.15 } else { 1.0 }));
            }
        }
        let worn = (0..nodes.len()).map(|n| Vec2::new(at[n].distance(at[right_of(n)]), at.get(n + AROUND).map_or(1.0, |b| at[n].distance(*b)))).collect();
        Self {
            home: nodes.clone(), rest, worn, held: false, grabbed_at: Vec2::ZERO, hand: Vec2::ZERO, pull: Vec2::ZERO, spread: SPREAD, awake: 240, mesh, effort: 0.0, chance: 1,
            cells: vec![1.0; AROUND * ALONG], detour: vec![0.0; nodes.len()], loose: vec![false; nodes.len()], tears: Vec::new(), opening: None, runs: Vec::new(), holes: Handle::default(), fresh: false, nodes,
        }
    }

    /// Take hold of the fabric at this place on the leg. Inside a hole there is nothing to hold.
    fn grab(&mut self, p: Vec2) {
        let off = |n: usize| { let d = p - self.nodes[n]; Vec2::new(turn(d.x), d.y) };
        let near = (0..self.nodes.len()).min_by(|a, b| (off(*a) / CELL).length_squared().total_cmp(&(off(*b) / CELL).length_squared())).unwrap();
        if self.loose[near] || (off(near) / CELL).length() > 4.0 { return; }
        (self.held, self.hand, self.grabbed_at, self.pull, self.spread, self.effort) = (true, p, self.home[near] + off(near).clamp(-CELL, CELL), Vec2::ZERO, SPREAD, 0.0);
        self.opening = None;
        self.find_detours();
    }

    /// Put on a new one.
    fn mend(&mut self) {
        self.nodes.clone_from(&self.home);
        self.cells.fill(1.0);
        self.detour.fill(0.0);
        self.loose.fill(false);
        self.tears.clear();
        self.opening = None;
        self.runs.clear();
        (self.held, self.awake, self.fresh) = (false, 240, true);
    }

    fn cell(&self, n: Option<usize>) -> Option<f32> { n.and_then(|n| self.cells.get(n)).copied() }

    /// Strength left in the thread around and along that starts at a node: the mean of the cells on both sides.
    /// A little always remains, which spreads the points inside a hole evenly between its edges.
    fn strength(&self, n: usize) -> Vec2 {
        let mean = |a: Option<f32>, b: Option<f32>| match (a, b) { (Some(a), Some(b)) => (a + b) * 0.5, (a, b) => a.or(b).unwrap_or(0.0) };
        let here = self.cell(Some(n));
        Vec2::new(mean(here, self.cell(n.checked_sub(AROUND))), mean(here, self.cell(Some(left_of(n))))).powf(2.0).max(Vec2::splat(0.05))
    }

    /// The pull of the hand has to go around holes: find how much longer that way is.
    fn find_detours(&mut self) {
        if self.tears.is_empty() { self.detour.fill(0.0); return; }
        const FINE: f32 = 1000.0;
        let place = self.grabbed_at - Vec2::Y * HEM;
        let start = ((place.y / CELL.y).round() as usize).min(ALONG) * AROUND + (place.x / CELL.x).round().rem_euclid(AROUND as f32) as usize % AROUND;
        let mut far = vec![u32::MAX; self.nodes.len()];
        let mut next = std::collections::BinaryHeap::from([(std::cmp::Reverse(0), start)]);
        far[start] = 0;
        while let Some((std::cmp::Reverse(d), n)) = next.pop() {
            if d > far[n] { continue; }
            let (l, r) = (left_of(n), right_of(n));
            let whole = |c: Option<usize>| self.cell(c).is_some_and(|c| c > 0.5);
            let up = |n: usize| n.checked_sub(AROUND);
            for (to, open, long) in [
                (Some(r), self.strength(n).x > 0.3, 1.0), (Some(l), self.strength(l).x > 0.3, 1.0),
                (Some(n + AROUND), whole(Some(n)) || whole(Some(l)), 1.0), (up(n), whole(up(n)) || whole(up(l)), 1.0),
                (Some(r + AROUND), whole(Some(n)), 1.414), (Some(l + AROUND), whole(Some(l)), 1.414), (up(r), whole(up(n)), 1.414), (up(l), whole(up(l)), 1.414),
            ] {
                let Some(to) = to.filter(|to| open && *to < far.len()) else { continue };
                let d = d + (long * FINE) as u32;
                if d < far[to] { far[to] = d; next.push((std::cmp::Reverse(d), to)); }
            }
        }
        for (n, detour) in self.detour.iter_mut().enumerate() {
            let x = (n % AROUND).abs_diff(start % AROUND);
            let (x, y) = (x.min(AROUND - x) as f32, (n / AROUND).abs_diff(start / AROUND) as f32);
            *detour = if far[n] == u32::MAX { 99.0 } else { (far[n] as f32 / FINE - x.max(y) - 0.414 * x.min(y)).max(0.0) };
        }
        // Fabric bends smoothly around a hole, not in corners.
        for _ in 0..6 {
            let last = self.detour.clone();
            for n in 0..last.len() {
                if last[n] == 99.0 { continue; }
                let beside = [Some(left_of(n)), Some(right_of(n)), n.checked_sub(AROUND), Some(n + AROUND)].into_iter().flatten().filter_map(|k| last.get(k)).filter(|d| **d < 99.0);
                let (sum, count) = beside.fold((last[n], 1.0), |s, d| (s.0 + d, s.1 + 1.0));
                self.detour[n] = sum / count;
            }
        }
    }

    fn random(&mut self) -> f32 {
        self.chance = self.chance.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.chance >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Start a hole in a cell, with small ones around it that will leave strips of fabric between them.
    fn pierce(&mut self, n: usize) {
        let row = (n / AROUND) as f32;
        let main = self.tears.len();
        let most = 0.016 + 0.016 * self.random();
        let small = 2 + (self.random() * 3.0) as usize;
        let mut turn = self.random() * TAU;
        for k in 0..=small {
            let mut at = Vec2::new((n % AROUND) as f32, row) + 0.5;
            let mut size = most;
            if k > 0 {
                size = 0.003 + 0.007 * self.random().powi(2);
                turn += TAU / small as f32 * (0.7 + 0.6 * self.random());
                at += Vec2::from_angle(turn) * (most * (1.10 + 0.25 * self.random()) + size) / self.worn[n];
                if at.y < BAND + 1.0 || at.y > TOE { continue; }
            }
            let wave = Vec3::new(self.random(), self.random(), self.random()) * TAU;
            let count = if k == 0 { 3 + (self.random() * 3.0) as usize } else { (self.random() * 1.6) as usize };
            let mut from = self.random() * TAU;
            let strands = (0..count).map(|_| {
                from += TAU / count as f32 * (0.35 + 0.5 * self.random());
                Strand {
                    ends: [from, from + PI + 2.6 * (self.random() - 0.5)], bend: 0.9 * (self.random() - 0.5), thin: 0.0004 + 0.0012 * self.random().powi(2),
                    snaps: size * (0.45 + 1.1 * self.random()), at: 0.2 + 0.6 * self.random(),
                }
            }).collect();
            let at = Vec2::new(at.x.rem_euclid(AROUND as f32), at.y);
            let cell = self.worn[at.y as usize * AROUND + at.x as usize % AROUND];
            self.tears.push(Hole { at, cell, radius: 0.0, most: size, wave, strands, main, dots: Vec::new(), corner: IVec2::ZERO, size: IVec2::ZERO, old: true });
        }
        if self.random() < 0.5 && row > BAND {
            let (down, far) = (self.random() < 0.6, 8.0 + 26.0 * self.random().powi(2));
            let column = (n % AROUND) as f32 + 0.5 + (self.random() - 0.5) * most / self.worn[n].x;
            self.runs.push(Run { column, from: row + 0.5, to: row + 0.5, left: if down { far } else { -far } });
        }
    }

    /// Tear what is stretched too far, once a frame. Returns whether anything changed.
    fn tear(&mut self, spots: &[Spot]) -> bool {
        let mut changed = false;
        while self.held && self.effort >= 1.0 {
            // Once a hole has started, it takes little to widen it.
            if let Some(main) = self.opening {
                let share = (self.tears[main].radius + 0.0022) / self.tears[main].most;
                for h in self.tears.iter_mut().filter(|h| h.main == main) { (h.radius, h.old) = (h.most * share.min(1.0), true); }
                if share >= 1.0 { self.opening = None; }
                self.effort -= 1.0;
                changed = true;
                continue;
            }
            // How much every cell is overstretched. The tips of the fingers snag, and no thread is as strong as the next.
            let mut worst = (1.0, 0, None);
            for n in (0..(TOE as usize) * AROUND).filter(|n| self.cells[*n] > 0.5) {
                let long = |a: usize, b: usize| spots[a].at.distance(spots[b].at);
                let (r, d) = (right_of(n), n + AROUND);
                let stretch = (long(n, r) / self.worn[n].x).max(long(d, right_of(d)) / self.worn[d].x).max(long(n, d) / self.worn[n].y).max(long(r, r + AROUND) / self.worn[r].y);
                let mut away = self.home[n] - self.grabbed_at;
                away.x = turn(away.x);
                let snag = 1.0 - 0.22 * (-0.5 * ((away / CELL).length() / 4.0).powi(2)).exp();
                let uneven = 0.97 + 0.08 * ((n as u32).wrapping_mul(2654435761) >> 16) as f32 / 65536.0;
                let strong = if n < AROUND * BAND as usize { BAND_BREAK } else if self.home[n].y > 0.70 { FOOT_BREAK } else { BREAK };
                let strain = stretch / (strong * snag * uneven);
                if strain <= worst.0 { continue; }
                // Beside a hole it grows, until it is as large as it gets.
                let p = Vec2::new((n % AROUND) as f32, (n / AROUND) as f32) + 0.5;
                let beside = self.tears.iter().position(|h| h.from_middle(p).length() < h.radius * 1.2 + 0.011);
                if beside.is_some_and(|h| { let main = &self.tears[self.tears[h].main]; main.radius >= main.most }) { continue; }
                worst = (strain, n, beside);
            }
            let (strain, n, beside) = worst;
            if strain <= 1.0 { self.effort = 1.0; break; }
            self.opening = Some(beside.map_or(self.tears.len(), |h| self.tears[h].main));
            if beside.is_none() { self.pierce(n); }
        }
        for run in self.runs.iter_mut().filter(|r| r.left != 0.0) {
            let step = run.left.clamp(-0.4, 0.4);
            (run.to, run.left) = (run.to + step, run.left - step);
            if run.to < BAND || run.to > TOE { run.left = 0.0; }
            changed = true;
        }
        // A wider patch comes along while a hole opens, or it would fold over.
        if self.opening.is_some() { self.spread = (self.spread + 0.5).min(16.0); }
        if !changed { return false; }
        for h in self.tears.iter_mut().filter(|h| h.old) { h.draw(); }
        // What is left of each cell.
        self.cells.fill(1.0);
        let dots = DOTS.as_ivec2();
        for h in &self.tears {
            for y in 0..h.size.y { for x in 0..h.size.x {
                let at = (h.corner + IVec2::new(x, y)).div_euclid(dots);
                if at.y < 0 || at.y >= ALONG as i32 { continue; }
                self.cells[at.y as usize * AROUND + at.x.rem_euclid(AROUND as i32) as usize] -= (h.dots[(y * h.size.x + x) as usize] >= 128) as u32 as f32 / (dots.x * dots.y) as f32;
            } }
        }
        for run in &self.runs {
            for row in run.from.min(run.to) as usize..run.from.max(run.to) as usize {
                self.cells[row * AROUND + run.column.rem_euclid(AROUND as f32) as usize % AROUND] *= 0.8;
            }
        }
        for c in &mut self.cells { *c = c.clamp(0.0, 1.0); }
        for n in 0..self.loose.len() {
            self.loose[n] = [Some(n), Some(left_of(n)), n.checked_sub(AROUND), left_of(n).checked_sub(AROUND)].into_iter().flatten().all(|c| self.cells.get(c).is_some_and(|c| *c < 0.45));
        }
        (self.awake, self.fresh) = (self.awake.max(120), true);
        self.find_detours();
        true
    }

    /// The new picture of holes and runs, if anything has changed.
    fn picture(&mut self) -> Option<Image> { std::mem::take(&mut self.fresh).then(|| self.draw_holes()) }

    fn draw_holes(&self) -> Image {
        let size = UVec2::new(AROUND as u32, ALONG as u32) * DOTS;
        let (w, h) = (size.x as i32, size.y as i32);
        let mut data = vec![0u8; (size.x * size.y * 2) as usize];
        for hole in &self.tears {
            for y in 0..hole.size.y { for x in 0..hole.size.x {
                let at = hole.corner + IVec2::new(x, y);
                if at.y < 0 || at.y >= h { continue; }
                let dot = &mut data[((at.y * w + at.x.rem_euclid(w)) * 2) as usize];
                *dot = (*dot).max(hole.dots[(y * hole.size.x + x) as usize]);
            } }
        }
        for run in &self.runs {
            let (low, high) = ((run.from.min(run.to) * DOTS.y as f32) as i32, (run.from.max(run.to) * DOTS.y as f32) as i32);
            let middle = (run.column * DOTS.x as f32) as i32;
            for y in low..=high.min(h - 1) { for x in middle - 6..=middle + 6 {
                let dot = &mut data[((y * w + x.rem_euclid(w)) * 2 + 1) as usize];
                *dot = (*dot).max((run.covers((IVec2::new(x, y).as_vec2() + 0.5) / DOTS.as_vec2()) * 255.0) as u8);
            } }
        }
        let mut image = Image::new(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rg8Unorm, RenderAssetUsages::RENDER_WORLD);
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
        image
    }

    /// Move the hand toward this place, no further than the fabric can follow.
    fn pull_toward(&mut self, p: Vec2, share: f32) {
        let mut wish = p - self.hand;
        wish.x = turn(wish.x).clamp(-2.2, 2.2);
        wish.y = wish.y.clamp(-0.18, 0.20f32.min(0.45 * (1.0 - self.grabbed_at.y)));
        let last = self.pull;
        self.pull = self.pull.lerp(wish, share);
        self.effort = (self.effort + 1.5 * ((self.pull - last) / CELL).length()).min(3.0);
    }

    /// Every thread pulls its two ends together. Returns the largest movement in metres.
    fn step(&mut self, leg: &Leg, spots: &mut Vec<Spot>, force: &mut Vec<Vec3>) -> f32 {
        spots.resize(self.nodes.len(), Spot::default());
        let nodes = &self.nodes;
        let whole = self.tears.is_empty();
        spots.par_chunk_map_mut(ComputeTaskPool::get_or_init(TaskPool::default), 512, |k, part| {
            for (i, s) in part.iter_mut().enumerate() { *s = leg.spot(nodes[k * 512 + i]); }
        });
        force.clear();
        force.resize(self.nodes.len(), Vec3::ZERO);
        let mut thread = |a: usize, b: usize, rest: f32, pull: f32| {
            let d = spots[b].at - spots[a].at;
            let long = d.length().max(1e-6);
            // Threads pull well but hardly push.
            let f = d / long * (long - rest) * if long > rest { pull } else { pull * 0.4 };
            force[a] += f;
            force[b] -= f;
        };
        for j in 0..=ALONG {
            for i in 0..AROUND {
                let n = j * AROUND + i;
                let right = j * AROUND + (i + 1) % AROUND;
                let strong = if whole { Vec2::ONE } else { self.strength(n) };
                thread(n, right, self.rest[n].x, 0.2 * strong.x);
                if j < ALONG {
                    thread(n, n + AROUND, self.rest[n].y, 0.2 * strong.y);
                    // Loops of yarn also resist being pulled askew.
                    let (slant, pull) = (self.rest[n].length(), 0.04 * self.cells[n] * self.cells[n]);
                    thread(n, right + AROUND, slant, pull);
                    thread(right, n + AROUND, slant, pull);
                }
            }
        }
        let mut most = 0.0f32;
        // The toe is sewn shut and stays.
        for n in 0..ALONG * AROUND {
            let grip = if n < AROUND * 6 { BAND_GRIP } else { GRIP };
            // Points inside a hole carry no fabric. They stay evenly between their neighbours, so its edges never overlap.
            if self.loose[n] {
                let here = self.nodes[n];
                let away = [left_of(n), right_of(n), n.saturating_sub(AROUND), n + AROUND].map(|k| { let d = self.nodes[k] - here; Vec2::new(turn(d.x), d.y) });
                self.nodes[n] += (away[0] + away[1] + away[2] + away[3]) * 0.2;
                continue;
            }
            // Only what acts along the surface moves the fabric.
            let normal = spots[n].normal();
            let f = force[n] - normal * force[n].dot(normal);
            let size = f.length();
            let held = if self.held { self.follows(n) } else { 0.0 };
            // Near the toe the fabric has less and less room to move.
            let room = ((1.0 - self.home[n].y) / (1.0 - self.grabbed_at.y)).min(1.0);
            let goal = self.home[n] + self.pull * held * room;
            let back = (goal - self.nodes[n]) * (RETURN + HOLD * held);
            self.nodes[n] += back;
            if size <= grip { continue; }
            let f = f * (1.0 - grip / size);
            most = most.max(size - grip);
            self.nodes[n] += spots[n].toward(f);
            self.nodes[n].y = self.nodes[n].y.clamp(0.01, 1.0);
        }
        most
    }

    /// How much a node follows the hand, from 0 to 1. The further the pull, the more the fabric beside it is stretched, until
    /// threads break. Then a wider area comes along, or it would fold over. Whatever is behind a hole stays behind.
    fn follows(&self, n: usize) -> f32 {
        let mut d = self.home[n] - self.grabbed_at;
        d.x = turn(d.x);
        let wide = (0.87 * (self.pull / CELL).length()).clamp(SPREAD, self.spread);
        (-0.5 * (d / CELL).length_squared() / (wide * wide) - self.detour[n] / 5.0).exp()
    }

    #[cfg(test)]
    /// Size of the cell right of and below a node, where 1 is as put on and below 0 is inside out. Takes the smallest corner.
    fn area(&self, n: usize) -> f32 {
        let right = n / AROUND * AROUND + (n + 1) % AROUND;
        let edge = |a: usize, b: usize| {
            let d = self.nodes[b] - self.nodes[a];
            Vec2::new((d.x + PI).rem_euclid(TAU) - PI, d.y) / CELL
        };
        let (top, bottom) = (edge(n, right), edge(n + AROUND, right + AROUND));
        let (left, other) = (edge(n, n + AROUND), edge(right, right + AROUND));
        top.perp_dot(left).min(top.perp_dot(other)).min(bottom.perp_dot(left)).min(bottom.perp_dot(other))
    }

    fn write_mesh(&self, leg: &Leg, mesh: &mut Mesh) {
        let place: Vec<Vec3> = self.nodes.iter().map(|n| leg.spot(*n).at).collect();
        // Stretch at each node: the mean of the threads on both sides, as far as they still hold.
        let strong: Vec<Vec2> = (0..self.nodes.len()).map(|n| self.strength(n)).collect();
        let stretch: Vec<Vec2> = (0..self.nodes.len()).map(|n| {
            let (j, i) = (n / AROUND, n % AROUND);
            let left = j * AROUND + (i + AROUND - 1) % AROUND;
            // Two threads by strength: ends, start of the entry in `rest`.
            let mean = |threads: [(f32, usize, usize, f32); 2]| {
                let (long, rest) = threads.iter().fold((0.0, 0.0), |s, (w, a, b, r)| (s.0 + w * place[*a].distance(place[*b]), s.1 + w * r));
                if rest > 1e-5 { long / rest } else { 1.0 }
            };
            let above = n.saturating_sub(AROUND);
            Vec2::new(
                mean([(strong[left].x, left, n, self.rest[left].x), (strong[n].x, n, j * AROUND + (i + 1) % AROUND, self.rest[n].x)]),
                mean([(if j > 0 { strong[above].y } else { 0.0 }, above, n, self.rest[above].y), (if j < ALONG { strong[n].y } else { 0.0 }, n, (n + AROUND).min(self.nodes.len() - 1), self.rest[n].y)]),
            )
        }).collect();
        let (wide, tall) = (AROUND * FINER, ALONG * FINER);
        let count = (wide + 1) * (tall + 1);
        let mut points = Vec::with_capacity(count);
        let (mut pos, mut nor, mut tan, mut uv, mut uv_b, mut col) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
        for y in 0..=tall {
            let (j, fy) = ((y / FINER).min(ALONG - 1), y as f32 / FINER as f32);
            let fy = fy - j as f32;
            for x in 0..=wide {
                let (i, fx) = (x / FINER, (x % FINER) as f32 / FINER as f32);
                let n = |i: usize, j: usize| j * AROUND + i % AROUND;
                let four = [n(i, j), n(i + 1, j), n(i, j + 1), n(i + 1, j + 1)];
                let mix = |v: [Vec2; 4]| v[0].lerp(v[1], fx).lerp(v[2].lerp(v[3], fx), fy);
                // Angles start again after a full turn: bring all four next to each other.
                let first = self.nodes[four[0]];
                let p = mix(four.map(|k| {
                    let q = self.nodes[k];
                    Vec2::new(first.x + (q.x - first.x + PI).rem_euclid(TAU) - PI, q.y)
                }));
                let t = mix(four.map(|k| stretch[k]));
                points.push(p);
                uv.push([x as f32 / wide as f32, y as f32 / tall as f32]);
                col.push([1.0, t.x, t.y, 1.0]);
            }
        }
        uv_b.extend(points.iter().map(|p| [p.x / TAU, p.y]));
        let parts = points.par_chunk_map(ComputeTaskPool::get_or_init(TaskPool::default), 2048, |_, part| part.iter().map(|p| {
            let s = leg.spot(*p);
            (s.at, s.normal(), s.by_angle.normalize_or(Vec3::X))
        }).collect::<Vec<_>>());
        for (at, normal, around) in parts.into_iter().flatten() {
            pos.push((at + normal * 0.001).to_array());
            nor.push(normal.to_array());
            tan.push(around.extend(1.0).to_array());
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tan);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv_b);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    }
}

/// Triangles of a grid with `wide` by `tall` cells, facing out of the leg.
fn cells(wide: usize, tall: usize) -> Indices {
    let row = wide as u32 + 1;
    Indices::U32((0..tall as u32).flat_map(|y| (0..wide as u32).flat_map(move |x| {
        let a = y * row + x;
        [a, a + row, a + 1, a + 1, a + row, a + row + 1]
    })).collect())
}

fn empty_mesh() -> Mesh { Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()) }

/// Bare skin, and the lid that closes it at the top.
fn skin_meshes(leg: &Leg, side: f32) -> (Mesh, Mesh) {
    let bytes = open("leg_skin.bin");
    let word = |i: usize| <[u8; 4]>::try_from(&bytes[i * 4..i * 4 + 4]).unwrap();
    let [points, corners, lid] = std::array::from_fn(|i| u32::from_le_bytes(word(i)) as usize);
    let f = |i: usize| f32::from_le_bytes(word(3 + i));
    let v3 = |i: usize| Vec3::new(f(i) * side, f(i + 1), f(i + 2));
    let place = |i: usize| (FOOT + Vec3::Y * STAND + v3(i)).to_array();
    // A mirror image needs its corners in the opposite order.
    let turn = |i: usize| if side > 0.0 { i } else { i / 3 * 3 + 2 - i % 3 };
    let data = 0..points;
    let mut pos: Vec<_> = data.clone().map(|i| place(i * 8)).collect();
    let mut on_leg: Vec<_> = pos.iter().map(|p| leg.locate((*p).into()).map_or([0.0, 0.0], |c| [c.x / TAU, c.y])).collect();
    let mut nor: Vec<_> = data.clone().map(|i| v3(i * 8 + 3).to_array()).collect();
    let mut uv: Vec<_> = data.map(|i| [f(i * 8 + 6), f(i * 8 + 7)]).collect();
    // Triangles across the line where angles start again get points of their own, a full turn on. Else a seam would show.
    let mut index: Vec<u32> = (0..corners).map(|i| u32::from_le_bytes(word(3 + points * 8 + turn(i)))).collect();
    let mut beyond: HashMap<u32, u32> = HashMap::default();
    for t in index.chunks_exact_mut(3) {
        let most = t.iter().map(|k| on_leg[*k as usize][0]).fold(0.0, f32::max);
        for k in t.iter_mut().filter(|k| most - on_leg[**k as usize][0] > 0.5).collect::<Vec<_>>() {
            *k = *beyond.entry(*k).or_insert_with(|| {
                let n = *k as usize;
                (pos.push(pos[n]), nor.push(nor[n]), uv.push(uv[n]), on_leg.push([on_leg[n][0] + 1.0, on_leg[n][1]]));
                pos.len() as u32 - 1
            });
        }
    }
    let skin = empty_mesh()
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, on_leg)
        .with_inserted_indices(Indices::U32(index))
        .with_generated_tangents().expect("tangents");
    let base = points * 8 + corners;
    let top = empty_mesh()
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, (0..lid).map(|i| place(base + turn(i) * 3)).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; lid]);
    (skin, top)
}

// ---------------------------------------------------------------- the scene

fn fabrics() -> [Stocking; 3] {
    [
        Stocking::default(),
        Stocking { thread: Color::srgb(0.50, 0.33, 0.22), cover: 0.5, ..default() },
        Stocking { thread: Color::srgb(0.88, 0.87, 0.85), cover: 0.8, ..default() },
    ]
}

/// Which fabric both legs wear. The last number is none.
#[derive(Resource, Default)]
struct Worn(usize);

/// What the materials need, kept for making new ones.
#[derive(Resource)]
struct Look { field: Handle<Image>, shape: stillwood::field::FieldShape, under: Handle<Image> }
impl Look {
    fn fabric(&self, fabric: Stocking, damp: Handle<Image>, holes: Handle<Image>) -> BodyMaterial {
        let skin = StandardMaterial { base_color_texture: Some(self.under.clone()), base_color_channel: UvChannel::Uv1, perceptual_roughness: 0.5, ..default() };
        traced(torn(stocking(skin, fabric), holes), self.field.clone(), self.shape, damp)
    }
}

/// How wet each place of a leg is.
#[derive(Component)]
struct Damp { map: Vec<f32>, image: Handle<Image> }

fn damp_picture(map: &[f32]) -> Image {
    let size = Extent3d { width: DAMP.x, height: DAMP.y, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, map.iter().map(|v| (v.min(1.0) * 255.0) as u8).collect(), TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
    image
}

fn setup(
    mut commands: Commands,
    (mut meshes, mut images, mut textures): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, Textures),
    (mut bodies, mut standard, mut waters): (ResMut<Assets<BodyMaterial>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<WaterMaterial>>),
) {
    commands.spawn((EngineCamera::default(), Transform::default()));
    commands.spawn(Sun { direction: Vec3::new(0.75, 0.75, 0.65) });
    commands.insert_resource(BakeScene::default());

    let plain = |c: Color| StandardMaterial { base_color: c, perceptual_roughness: 0.9, ..default() };
    let mut block = |size: Vec3, at: Vec3, m: StandardMaterial| { commands.spawn((Mesh3d(meshes.add(Cuboid::from_size(size))), Transform::from_translation(at), MeshMaterial3d(standard.add(m)))); };
    block(Vec3::new(120.0, 0.2, 120.0), Vec3::Y * -0.1, plain(Color::srgb(0.36, 0.34, 0.31)));
    block(Vec3::new(3.0, 2.6, 0.1), Vec3::new(0.0, 1.3, -1.2), plain(Color::srgb(0.55, 0.57, 0.58)));

    // The tray and what it stands on.
    let (low, high) = (Vec3::new(-0.25, 0.0, -0.09), Vec3::new(0.25, 0.05, 0.25));
    let (size, middle, wall) = (high - low, (low + high) * 0.5, 0.012);
    let glazed = StandardMaterial { base_color: Color::srgb(0.24, 0.33, 0.36), perceptual_roughness: 0.25, ..default() };
    block(Vec3::new(size.x + 0.12, FOOT.y - 0.02, size.z + 0.12), Vec3::new(0.0, FOOT.y / 2.0 - 0.01, middle.z), plain(Color::srgb(0.62, 0.60, 0.57)));
    block(Vec3::new(size.x + wall * 2.0, 0.02, size.z + wall * 2.0), FOOT + middle.with_y(-0.01), glazed.clone());
    for s in [-1.0, 1.0] {
        block(Vec3::new(wall, size.y, size.z + wall * 2.0), FOOT + middle + Vec3::X * s * (size.x + wall) * 0.5, glazed.clone());
        block(Vec3::new(size.x, size.y, wall), FOOT + middle + Vec3::Z * s * (size.z + wall) * 0.5, glazed.clone());
    }

    let field = Arc::new(DistanceField::read(&open("leg_field.bin"), FOOT + Vec3::Y * STAND));
    let field_image = images.add(field.image());
    let look = Look { field: field_image.clone(), shape: field.shape(), under: textures.load("textures/leg_under.jpg", Kind::Color) };

    let spouts: Vec<Spout> = [-1.0, 1.0].map(|s| Spout { from: FOOT + Vec3::new(s * 0.238, 0.46, 0.03), speed: Vec3::new(-s * 0.7, 0.1, 0.0), radius: 0.009 }).to_vec();
    let steel = StandardMaterial { base_color: Color::srgb(0.72, 0.73, 0.75), metallic: 1.0, perceptual_roughness: 0.25, ..default() };
    for s in &spouts {
        let pipe = |from: Vec3, to: Vec3| Transform::from_translation((from + to) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, (to - from).normalize()));
        let out = Vec3::X * s.from.x.signum();
        let back = s.from + out * 0.055;
        for (a, b) in [(s.from + out * 0.004, back), (back, back.with_y(FOOT.y - 0.02))] {
            commands.spawn((Mesh3d(meshes.add(Cylinder::new(0.010, a.distance(b)))), pipe(a, b), MeshMaterial3d(standard.add(steel.clone()))));
        }
        commands.spawn((Mesh3d(meshes.add(Sphere::new(0.010))), Transform::from_translation(back), MeshMaterial3d(standard.add(steel.clone()))));
    }
    let basin = Basin { low: FOOT + low, high: FOOT + high, top: FOOT.y + 0.54, depth: 0.030, spouts, drain: -0.03 };
    water::spawn(&mut commands, (basin, field, field_image), (&mut images, &mut meshes, &mut waters));

    let maps = Maps {
        color: textures.load("textures/leg_diff.jpg", Kind::Color), normal: Some(textures.load("textures/leg_nor.jpg", Kind::Data)),
        rough: Some(textures.load("textures/leg_rough.jpg", Kind::Data)), occlusion: false,
    };
    let fine = textures.load("textures/leg_pores.jpg", Kind::Data);
    let lid_material = standard.add(plain(Color::srgb(0.62, 0.60, 0.57)));
    for side in [1.0, -1.0] {
        let leg = Leg::new(side);
        let map = vec![0.0; (DAMP.x * DAMP.y) as usize];
        let image = images.add(damp_picture(&map));
        let (skin, lid) = skin_meshes(&leg, side);
        commands.spawn((Mesh3d(meshes.add(skin)), MeshMaterial3d(bodies.add(pores(traced(body(Tissue::Skin, &maps, Color::WHITE), look.field.clone(), look.shape, image.clone()), fine.clone(), Vec2::new(21.0, 17.0)))), Skin(image.clone())));
        commands.spawn((Mesh3d(meshes.add(lid)), MeshMaterial3d(lid_material.clone())));
        let mut mesh = empty_mesh().with_inserted_indices(cells(AROUND * FINER, ALONG * FINER));
        let mut fabric = Fabric::new(&leg, Handle::default());
        fabric.holes = images.add(fabric.draw_holes());
        fabric.write_mesh(&leg, &mut mesh);
        fabric.mesh = meshes.add(mesh);
        // The skin already casts the shadow.
        commands.spawn((Mesh3d(fabric.mesh.clone()), MeshMaterial3d(bodies.add(look.fabric(fabrics()[0], image.clone(), fabric.holes.clone()))), bevy::light::NotShadowCaster, leg, fabric, Damp { map, image }));
    }
    commands.insert_resource(look);
    commands.init_resource::<Worn>();
}

/// Bare skin, with its map of wet places.
#[derive(Component)]
struct Skin(Handle<Image>);

/// Water wets what it touches. Then it runs down and dries.
fn soak(
    time: Res<Time>,
    (mut last, mut owed): (Local<u32>, Local<f32>),
    waters: Query<&Water>,
    mut legs: Query<(&Leg, &mut Damp, &MeshMaterial3d<BodyMaterial>)>,
    skins: Query<(&Skin, &MeshMaterial3d<BodyMaterial>)>,
    (mut images, mut bodies): (ResMut<Assets<Image>>, ResMut<Assets<BodyMaterial>>),
) {
    let Ok(water) = waters.single() else { return };
    let fresh = *last != water.steps;
    *last = water.steps;
    *owed += time.delta_secs();
    // Twenty times a second is plenty for this.
    let dry = *owed > 0.05;
    if dry { *owed = 0.0; }
    if !fresh && !dry { return; }
    let (w, h) = (DAMP.x as usize, DAMP.y as usize);
    for (leg, mut damp, material) in &mut legs {
        if fresh {
            let side = leg.table[0].at.x > FOOT.x;
            for p in water.touched.iter().step_by(3).filter(|p| (p.x > FOOT.x) == side) {
                let Some(c) = leg.locate(*p) else { continue };
                let (x, y) = ((c.x / TAU).rem_euclid(1.0) * w as f32, c.y * h as f32);
                for dy in -1..=1i32 { for dx in -1..=1i32 {
                    let (i, j) = ((x as i32 + dx).rem_euclid(w as i32) as usize, (y as i32 + dy).clamp(0, h as i32 - 1) as usize);
                    let share = if dx == 0 && dy == 0 { 0.30 } else { 0.10 };
                    let v = &mut damp.map[j * w + i];
                    *v += (1.0 - *v) * share;
                } }
            }
        }
        if !dry { continue; }
        for i in 0..w {
            // Runs in narrow streaks: some columns take more than others.
            let easy = 0.10 + 0.14 * ((i * 37 % 64) as f32 / 64.0);
            for j in (1..h).rev() {
                let above = damp.map[(j - 1) * w + i];
                let run = (above - 0.35).max(0.0) * easy;
                damp.map[(j - 1) * w + i] -= run;
                damp.map[j * w + i] = ((damp.map[j * w + i] + run) * 0.9985 - 0.0001).clamp(0.0, 1.0);
            }
        }
        let _ = images.insert(&damp.image, damp_picture(&damp.map));
        // Materials must take up the new picture.
        for m in skins.iter().filter(|s| s.0.0 == damp.image).map(|s| s.1).chain([material]) { if let Some(mut m) = bodies.get_mut(&m.0) { let _: &mut BodyMaterial = &mut m; } }
    }
}

fn change_fabric(
    keys: Res<ButtonInput<KeyCode>>,
    (mut worn, look): (ResMut<Worn>, Res<Look>),
    mut legs: Query<(&Damp, &mut Fabric, &mut MeshMaterial3d<BodyMaterial>, &mut Visibility)>,
    mut water: Single<&mut Water>,
    (mut bodies, mut mirrored, shown): (ResMut<Assets<BodyMaterial>>, ResMut<Assets<WaterMaterial>>, Query<&MeshMaterial3d<WaterMaterial>>),
) {
    if keys.just_pressed(KeyCode::KeyR) { water.running = !water.running; }
    if keys.any_just_pressed([KeyCode::KeyM, KeyCode::KeyC]) { for (_, mut fabric, ..) in &mut legs { fabric.mend(); } }
    if !keys.just_pressed(KeyCode::KeyC) { return; }
    worn.0 = (worn.0 + 1) % (fabrics().len() + 1);
    let fabric = fabrics().get(worn.0).copied();
    for (damp, worn, mut material, mut visible) in &mut legs {
        *visible = if fabric.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        if let Some(f) = fabric { material.0 = bodies.add(look.fabric(f, damp.image.clone(), worn.holes.clone())); }
    }
    // The water mirrors the legs in their new colour.
    let skin = Vec3::new(0.42, 0.24, 0.17);
    let color = fabric.map_or(skin, |f| skin.lerp(f.thread.to_linear().to_vec3(), 0.4));
    for m in &shown { if let Some(mut m) = mirrored.get_mut(&m.0) { let w = m.shape.color.w; m.shape.color = color.extend(w); } }
}

#[derive(Resource)]
struct Orbit { turn: f32, tilt: f32, distance: f32, height: f32 }
impl Orbit {
    const WHOLE: Self = Self { turn: 0.55, tilt: 0.16, distance: 1.05, height: 0.28 };
    const CLOSE: Self = Self { turn: 0.5, tilt: 0.05, distance: 0.45, height: 0.44 };
    const FEET: Self = Self { turn: 0.6, tilt: 0.55, distance: 0.55, height: 0.05 };
}
impl Default for Orbit { fn default() -> Self { Self::WHOLE } }

fn orbit(
    mut o: ResMut<Orbit>,
    (keys, buttons): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (motion, wheel): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    mut camera: Single<&mut Transform, With<EngineCamera>>,
) {
    if keys.just_pressed(KeyCode::KeyF) { *o = if o.distance > 0.8 { Orbit::CLOSE } else { Orbit::WHOLE }; }
    if keys.just_pressed(KeyCode::KeyV) { *o = Orbit::FEET; }
    if buttons.pressed(MouseButton::Right) {
        o.turn -= motion.delta.x * 0.006;
        o.tilt = (o.tilt + motion.delta.y * 0.006).clamp(-0.4, 1.3);
    }
    o.distance = (o.distance * (1.0 - wheel.delta.y.clamp(-3.0, 3.0) * 0.08)).clamp(0.2, 3.0);
    let target = FOOT + Vec3::new(0.0, o.height, 0.05);
    **camera = Transform::from_translation(target + Quat::from_euler(EulerRot::YXZ, o.turn, -o.tilt, 0.0) * Vec3::Z * o.distance).looking_at(target, Vec3::Y);
}

fn drag(
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &Transform), With<EngineCamera>>,
    worn: Res<Worn>,
    mut legs: Query<(&Leg, &mut Fabric)>,
) {
    if !buttons.pressed(MouseButton::Left) || worn.0 >= fabrics().len() {
        for (_, mut fabric) in &mut legs { if fabric.held { fabric.held = false; fabric.awake = 240; } }
        return;
    }
    let (camera, transform) = *camera;
    let Some(ray) = window.cursor_position().and_then(|c| camera.viewport_to_world(&GlobalTransform::from(*transform), c).ok()) else { return };
    let first = buttons.just_pressed(MouseButton::Left);
    // The nearest leg under the cursor, or the one already held.
    let nearest = legs.iter_mut().filter(|(_, f)| first || f.held).filter_map(|(leg, f)| leg.hit(ray).map(|(p, t)| (t, p, f))).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, hit, mut fabric)) = nearest else { return };
    if first && hit.y > HEM { fabric.grab(hit); }
    if !fabric.held { return; }
    fabric.pull_toward(hit, 0.25);
    fabric.awake = 60;
}

fn simulate(
    mut legs: Query<(&Leg, &mut Fabric, &MeshMaterial3d<BodyMaterial>)>,
    (mut meshes, mut images, mut bodies): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<BodyMaterial>>),
    (mut spots, mut force): (Local<Vec<Spot>>, Local<Vec<Vec3>>),
) {
    for (leg, mut fabric, material) in &mut legs {
        if fabric.awake == 0 { continue; }
        let fabric = &mut *fabric;
        fabric.awake -= 1;
        let mut most = 0.0;
        for _ in 0..STEPS { most = fabric.step(leg, &mut spots, &mut force); }
        fabric.tear(&spots);
        if let Some(picture) = fabric.picture() {
            let _ = images.insert(&fabric.holes, picture);
            // The material must take up the new picture.
            if let Some(mut m) = bodies.get_mut(&material.0) { let _: &mut BodyMaterial = &mut m; }
        }
        if most < 2e-6 && !fabric.held { fabric.awake = 0; }
        if let Some(mut mesh) = meshes.get_mut(&fabric.mesh) { fabric.write_mesh(leg, &mut mesh); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(f: &mut Fabric, leg: &Leg, steps: usize) {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for k in 0..steps { f.step(leg, &mut a, &mut b); if k % STEPS == STEPS - 1 { f.tear(&a); } }
    }

    #[test]
    fn normals_point_outward() {
        let field = DistanceField::read(&open("leg_field.bin"), FOOT + Vec3::Y * STAND);
        for side in [1.0, -1.0] {
            let leg = Leg::new(side);
            let wrong = leg.table[Leg::ANGLES * 8..Leg::ANGLES * 500].iter().filter(|s| field.sample(s.at + s.normal() * 0.004).is_some_and(|(d, _)| d < 0.002)).count();
            println!("{wrong} of {} normals point into the leg", leg.table.len());
            assert!(wrong < leg.table.len() / 200);
        }
    }

    #[test]
    fn every_place_is_found_again() {
        let leg = Leg::new(-1.0);
        for p in [Vec2::new(0.3, 0.2), Vec2::new(4.0, 0.5), Vec2::new(1.0, 0.9)] {
            let at = leg.spot(p).at;
            assert!(leg.spot(leg.locate(at).unwrap()).at.distance(at) < 0.012);
        }
    }

    fn folds(f: &Fabric) -> usize { (0..ALONG * AROUND).filter(|n| f.area(*n) <= 0.0).count() }

    #[test]
    fn a_frame_is_quick() {
        let leg = Leg::new(1.0);
        let mut f = Fabric::new(&leg, Handle::default());
        let mut mesh = empty_mesh();
        settle(&mut f, &leg, 20);
        let start = std::time::Instant::now();
        settle(&mut f, &leg, 200);
        let step = start.elapsed().as_secs_f32() * 1000.0 / 200.0;
        let start = std::time::Instant::now();
        for _ in 0..20 { f.write_mesh(&leg, &mut mesh); }
        println!("{step:.3} ms a step, {:.2} ms for the mesh", start.elapsed().as_secs_f32() * 1000.0 / 20.0);
    }

    /// Pull at many places, let go, and check that the fabric stays whole and returns.
    fn pull_and_release(by: Vec2) {
        let leg = Leg::new(1.0);
        let mut f = Fabric::new(&leg, Handle::default());
        // Its own tension shifts it by up to 3 mm at first.
        settle(&mut f, &leg, 240 * STEPS);
        let worn = f.nodes.clone();
        let far = |f: &Fabric| f.nodes.iter().zip(&worn).map(|(a, b)| leg.spot(*a).at.distance(leg.spot(*b).at)).fold(0.0, f32::max);
        for at in [Vec2::new(0.5, 0.5), Vec2::new(3.1, 0.25), Vec2::new(6.2, 0.15), Vec2::new(2.0, 0.8), Vec2::new(0.0, 0.93)] {
            f.grab(at);
            // Half a second of movement, then hold.
            for _ in 0..30 { f.pull_toward(at + by, 0.25); settle(&mut f, &leg, STEPS); }
            settle(&mut f, &leg, 30 * STEPS);
            let (pulled, folded) = (far(&f), folds(&f));
            f.held = false;
            // As long as the program gives it.
            settle(&mut f, &leg, 240 * STEPS);
            println!("{by} at {at}: pulled {:.1} mm, {folded} folds; {:.2} mm left", pulled * 1000.0, far(&f) * 1000.0);
            assert!(f.nodes.iter().all(|n| n.is_finite()));
            assert_eq!((folded, folds(&f)), (0, 0));
            assert!(f.cells.iter().all(|c| *c == 1.0));
            assert!(pulled > 0.005 && far(&f) < 0.001);
        }
    }

    #[test]
    fn springs_back_from_below() { pull_and_release(Vec2::new(0.0, 0.04)); }
    #[test]
    fn springs_back_from_above() { pull_and_release(Vec2::new(0.0, -0.04)); }
    #[test]
    fn springs_back_from_the_side() { pull_and_release(Vec2::new(0.55, 0.0)); }
    #[test]
    fn springs_back_from_a_slant() { pull_and_release(Vec2::new(-0.5, 0.03)); }

    #[test]
    fn a_hard_pull_tears() {
        let leg = Leg::new(1.0);
        let mut f = Fabric::new(&leg, Handle::default());
        settle(&mut f, &leg, 60 * STEPS);
        let gone = |f: &Fabric| f.cells.iter().filter(|c| **c < 0.5).count();
        let folds = |f: &Fabric| (0..ALONG * AROUND).filter(|n| f.cells[*n] > 0.97 && f.area(*n) <= 0.0).count();
        // Where on the leg a point of the fabric is.
        let place = |f: &Fabric, p: Vec2| {
            let (i, j) = (p.x.rem_euclid(AROUND as f32), p.y.clamp(0.0, ALONG as f32 - 0.01));
            let n = j as usize * AROUND + i as usize % AROUND;
            let at = |n: usize| leg.spot(f.nodes[n]).at;
            at(n).lerp(at(right_of(n)), i.fract()).lerp(at(n + AROUND).lerp(at(right_of(n + AROUND)), i.fract()), j.fract())
        };
        // Width and height of the largest hole on the leg in millimetres.
        let size = |f: &Fabric| {
            let h = f.tears.iter().max_by(|a, b| a.radius.total_cmp(&b.radius)).unwrap();
            let edge = |a: f32| place(f, h.at + Vec2::from_angle(a) * h.reach(a) / h.cell);
            Vec2::new(edge(0.0).distance(edge(PI)), edge(PI / 2.0).distance(edge(-PI / 2.0))) * 1000.0
        };
        for (at, by) in [(Vec2::new(0.5, 0.4), Vec2::new(0.0, 0.15)), (Vec2::new(0.3, 0.6), Vec2::new(0.0, -0.14)), (Vec2::new(1.0, 0.5), Vec2::new(1.8, 0.0)), (Vec2::new(2.0, 0.35), Vec2::new(-1.2, 0.08))] {
            f.mend();
            f.grab(at);
            let (mut first, mut slowest) = (1.0, 0.0f32);
            for k in 1..=40 {
                f.pull_toward(at + by * k as f32 / 40.0, 0.5);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for _ in 0..STEPS { f.step(&leg, &mut a, &mut b); }
                let start = std::time::Instant::now();
                f.tear(&a); f.picture();
                slowest = slowest.max(start.elapsed().as_secs_f32() * 1000.0);
                if gone(&f) > 0 && first == 1.0 { first = k as f32 / 40.0; }
            }
            settle(&mut f, &leg, 10 * STEPS);
            let (holes, folded, held) = (gone(&f), folds(&f), size(&f));
            settle(&mut f, &leg, 40 * STEPS);
            assert_eq!(holes, gone(&f), "a hand that rests goes on tearing");
            f.held = false;
            settle(&mut f, &leg, 240 * STEPS);
            println!("{by} at {at}: tears after {:.0} % of the way, {} holes, {} strands, {} runs; the largest is {held:.0} mm held, {:.0} mm after; {folded} folds held, {} after; {slowest:.1} ms at most",
                first * 100.0, f.tears.len(), f.tears.iter().map(|h| h.strands.len()).sum::<usize>(), f.runs.len(), size(&f), folds(&f));
            assert!(holes > 3 && f.nodes.iter().all(|n| n.is_finite()));
            // A strand may lie twisted.
            assert!(folds(&f) <= 2);
            let round = size(&f);
            assert!((0.5..2.0).contains(&(round.x / round.y)), "not round");
        }
        f.mend();
        assert_eq!(gone(&f), 0);
    }
}
