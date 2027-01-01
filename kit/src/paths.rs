//! Lines through the level, drawn point by point, and what follows them: roads, fences, walls, rails, cables, pipes,
//! rivers, and objects that ride along.
use crate::{KitSystems, flat::FlatView, logic::{Progress, Signal}, mesh::Builder, terrain::Field, timeline::{Again, put}};
use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};
use stillwood::prelude::*;

/// The points are measured from the object. Give it an `Along` to see something there.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Path {
    pub points: Vec<Vec3>,
    /// The end is joined to the start.
    pub closed: bool,
    /// Curves instead of corners.
    pub soft: bool,
    /// Lies on the ground, whatever height its points have.
    pub ground: bool,
}
impl Default for Path { fn default() -> Self { Self { points: vec![Vec3::new(-4.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.5), Vec3::new(4.0, 0.0, 0.0)], closed: false, soft: true, ground: true } } }

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Kind { #[default] Road, Fence, Wall, /** For trains. */ Rails, /** Hangs from point to point. */ Cable, Pipe, /** Give it the material "Water". */ River }
impl Kind { pub const ALL: [(Self, &str); 7] = [(Self::Road, "Road"), (Self::Fence, "Fence"), (Self::Wall, "Wall"), (Self::Rails, "Rails"), (Self::Cable, "Cable"), (Self::Pipe, "Pipe"), (Self::River, "River")]; }

/// Built along the `Path` of the same object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Path)]
pub struct Along {
    pub kind: Kind,
    pub width: f32,
    pub height: f32,
    /// Metres between two posts or sleepers.
    pub gap: f32,
    /// How far a cable hangs down, as a share of its length.
    pub sag: f32,
    pub color: Color,
    /// Of edges, posts and sleepers.
    pub second: Color,
}
impl Default for Along { fn default() -> Self { Self::new(Kind::Road) } }
impl Along {
    /// With the measures that suit the kind.
    pub fn new(kind: Kind) -> Self {
        let c = |r, g, b| Color::srgb(r, g, b);
        let (width, height, gap, color, second) = match kind {
            Kind::Road => (3.0, 0.04, 2.0, c(0.3, 0.29, 0.28), c(0.42, 0.37, 0.3)),
            Kind::Fence => (0.09, 1.1, 2.0, c(0.5, 0.36, 0.23), c(0.42, 0.29, 0.18)),
            Kind::Wall => (0.4, 1.4, 3.0, c(0.55, 0.53, 0.5), c(0.45, 0.43, 0.41)),
            Kind::Rails => (1.4, 0.12, 0.6, c(0.45, 0.44, 0.45), c(0.33, 0.25, 0.18)),
            Kind::Cable => (0.04, 0.0, 6.0, c(0.08, 0.08, 0.09), c(0.4, 0.3, 0.2)),
            Kind::Pipe => (0.3, 0.3, 3.0, c(0.5, 0.52, 0.55), c(0.38, 0.4, 0.43)),
            Kind::River => (5.0, 0.03, 2.0, Color::srgba(0.1, 0.24, 0.3, 0.8), c(0.3, 0.3, 0.3)),
        };
        Self { kind, width, height, gap, sag: 0.08, color, second }
    }
}

/// Moves along the `Path` of another object: trains, lifts with bends, clouds, guards on rails.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Ride {
    /// The name of the object with the path.
    pub path: String,
    /// Starts it, and stops or turns it again. Without a name it always moves.
    pub on: String,
    /// Metres per second.
    pub speed: f32,
    /// Where it begins, from 0 to 1.
    pub start: f32,
    pub again: Again,
    /// Looks where it goes, with its -Z.
    pub turn: bool,
    /// Metres above the path.
    pub above: f32,
}
impl Default for Ride { fn default() -> Self { Self { path: String::new(), on: String::new(), speed: 3.0, start: 0.0, again: Again::Loop, turn: true, above: 0.0 } } }

/// A path in the world, in short steps.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Line { pub points: Vec<Vec3>, pub far: Vec<f32>, pub closed: bool, /** Which step each point of the path is at. */ pub knots: Vec<usize> }
impl Line {
    pub fn length(&self) -> f32 { self.far.last().copied().unwrap_or(0.0) }
    /// The place so many metres along, and the way it goes there.
    pub fn at(&self, far: f32) -> (Vec3, Vec3) {
        let n = self.points.len();
        if n < 2 { return (self.points.first().copied().unwrap_or_default(), Vec3::X); }
        let far = if self.closed { far.rem_euclid(self.length().max(1e-4)) } else { far.clamp(0.0, self.length()) };
        let i = self.far.partition_point(|f| *f <= far).clamp(1, n - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let t = (far - self.far[i - 1]) / (self.far[i] - self.far[i - 1]).max(1e-5);
        // Turned softly from step to step.
        let way = |k: usize| (self.points[(k + 1).min(n - 1)] - self.points[k.max(1) - 1]).normalize_or(Vec3::X);
        (a.lerp(b, t), way(i - 1).lerp(way(i), t).normalize_or(Vec3::X))
    }
    /// How far a place is from the line, seen from above, and how far along that is.
    pub fn near(&self, p: Vec3, flat: bool) -> (f32, f32) {
        let on = |p: Vec3| if flat { p.xy() } else { p.xz() };
        let p = on(p);
        self.points.windows(2).zip(&self.far).map(|(s, far)| {
            let (a, b) = (on(s[0]), on(s[1]));
            let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
            (p.distance(a.lerp(b, t)), far + t * s[0].distance(s[1]))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::MAX, 0.0))
    }
    /// Whether a place is inside of the closed line, seen from above.
    pub fn holds(&self, p: Vec3, flat: bool) -> bool {
        let on = |p: Vec3| if flat { p.xy() } else { p.xz() };
        let (p, n) = (on(p), self.points.len());
        (0..n).filter(|i| { let (a, b) = (on(self.points[*i]), on(self.points[(i + 1) % n])); (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x }).count() % 2 == 1
    }
}

/// The height of the ground, where there is any. Pieces that are not saved, such as those in the browser of the editor, do
/// not count.
#[derive(SystemParam)]
pub struct Land<'w, 's> { fields: Query<'w, 's, (&'static Field, &'static GlobalTransform), InWorld>, scene: Option<Res<'w, BakeScene>>, flat: Query<'w, 's, (), With<FlatView>> }
impl Land<'_, '_> {
    pub fn is_flat(&self) -> bool { !self.flat.is_empty() }
    pub fn height(&self, x: f32, z: f32) -> Option<f32> { height(self.fields.iter().map(|(f, t)| (f, t.translation())), self.scene.as_deref(), x, z) }
}
fn height<'a>(fields: impl Iterator<Item = (&'a Field, Vec3)>, scene: Option<&BakeScene>, x: f32, z: f32) -> Option<f32> {
    for (f, at) in fields { let p = Vec2::new(x - at.x, z - at.z); if p.abs().max_element() <= f.size() * 0.5 { return Some(at.y + f.height(p.x, p.y)); } }
    scene.filter(|s| (Vec2::new(x, z) - s.corner.xz()).cmpge(Vec2::ZERO).all() && (Vec2::new(x, z) - s.corner.xz()).cmple(s.size.xz()).all()).map(|s| (s.ground)(x, z))
}
/// The same for code with the whole world at hand.
pub struct Ground { fields: Vec<(Field, Vec3)>, scene: Option<BakeScene>, pub flat: bool }
impl Ground {
    pub fn read(world: &mut World) -> Self {
        Self { fields: world.query_filtered::<(&Field, &GlobalTransform), InWorld>().iter(world).map(|(f, t)| (f.clone(), t.translation())).collect(), scene: world.get_resource::<BakeScene>().cloned(), flat: world.query_filtered::<(), With<FlatView>>().iter(world).next().is_some() }
    }
    pub fn height(&self, x: f32, z: f32) -> Option<f32> { height(self.fields.iter().map(|(f, p)| (f, *p)), self.scene.as_ref(), x, z) }
    pub fn painted(&self, x: f32, z: f32) -> f32 { self.fields.iter().find(|(f, at)| (x - at.x).abs().max((z - at.z).abs()) <= f.size() * 0.5).or(self.fields.first()).map_or(0.0, |(f, at)| f.painted(Vec2::new(x - at.x, z - at.z))) }
}

impl Path {
    /// Where it runs in the world.
    pub fn line(&self, place: &GlobalTransform, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Line {
        let p: Vec<Vec3> = self.points.iter().map(|p| place.transform_point(*p)).collect();
        let (n, mut out) = (p.len(), Line { closed: self.closed, ..default() });
        if n == 0 { return out; }
        let parts = if n < 2 { 0 } else if self.closed && n > 2 { n } else { n - 1 };
        let get = |i: i64| if self.closed { p[i.rem_euclid(n as i64) as usize] } else if i < 0 { p[0] * 2.0 - p[1] } else if i >= n as i64 { p[n - 1] * 2.0 - p[n - 2] } else { p[i as usize] };
        for i in 0..parts {
            let (a, b, c, d) = (get(i as i64 - 1), get(i as i64), get(i as i64 + 1), get(i as i64 + 2));
            let long = b.distance(c);
            let steps = ((long / 0.5).ceil() as usize).clamp(1, 200);
            // Ways into and out of each point, no longer than the piece itself, or tight bends would make loops.
            let limit = |v: Vec3| v.clamp_length_max(long * 1.2);
            let (m0, m1) = (limit((c - a) * 0.5), limit((d - b) * 0.5));
            out.knots.push(out.points.len());
            for s in 0..steps {
                let t = s as f32 / steps as f32;
                out.points.push(if self.soft { let (t2, t3) = (t * t, t * t * t); b * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + c * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - t2) } else { b.lerp(c, t) });
            }
        }
        if !self.closed || n < 3 { out.knots.push(out.points.len()); }
        out.points.push(if self.closed && n > 2 { p[0] } else { p[n - 1] });
        if self.ground { for p in &mut out.points { if let Some(h) = ground(p.x, p.z) { p.y = h; } } }
        let mut far = 0.0;
        out.far = (0..out.points.len()).map(|i| { if i > 0 { far += out.points[i].distance(out.points[i - 1]); } far }).collect();
        out
    }
}

/// The shape that runs along a line, in the world.
pub fn build(a: &Along, line: &Line, ground: &dyn Fn(f32, f32) -> Option<f32>, follow: bool, flat: bool) -> Builder {
    let mut b = Builder::default();
    if line.points.len() < 2 || line.length() < 0.01 { return b; }
    let up = if flat { Vec3::Z } else { Vec3::Y };
    let right = |way: Vec3| way.cross(up).normalize_or(Vec3::X);
    let n = line.points.len();
    let onto = |p: Vec3| if follow && !flat { p.with_y(ground(p.x, p.z).unwrap_or(p.y)) } else { p };
    let closed = line.closed;
    // Even places along the line, the last one at its end.
    let even = |gap: f32| { let count = (line.length() / gap.max(0.05)).round().clamp(1.0, 3000.0) as usize; (0..if closed { count } else { count + 1 }).map(move |i| i as f32 / count as f32 * line.length()).collect::<Vec<_>>() };
    let half = a.width.max(0.01) * 0.5;
    match a.kind {
        Kind::Road | Kind::River => {
            let river = a.kind == Kind::River;
            let shares: &[f32] = if river { &[-1.0, -0.5, 0.0, 0.5, 1.0] } else { &[-1.0, -0.97, -0.8, -0.4, 0.0, 0.4, 0.8, 0.97, 1.0] };
            let rows: Vec<Vec<Vec3>> = (0..n).map(|i| {
                let (p, way) = line.at(line.far[i]);
                shares.iter().map(|s| {
                    let q = p + right(way) * half * *s;
                    // Water is level from bank to bank. A road leans with the ground, and goes into it at its edges.
                    if river { q + up * a.height } else { onto(q) + up * if s.abs() == 1.0 && !flat { -0.25 } else { a.height } }
                }).collect()
            }).collect();
            b.sheet(&rows, |r, c| Vec2::new((shares[c] * 0.5 + 0.5) * a.width, line.far[r]), |_, c| if !river && shares[c].abs() > 0.9 { a.second } else { a.color }, false);
        }
        Kind::Fence => {
            let posts: Vec<Vec3> = even(a.gap).into_iter().map(|f| onto(line.at(f).0)).collect();
            for (i, p) in posts.iter().enumerate() {
                let way = line.at(i as f32 / posts.len().max(2) as f32 * line.length()).1;
                b.stick(*p - up * if flat { 0.0 } else { 0.3 }, *p + up * a.height, Vec2::splat(a.width * 1.25), way, a.second);
            }
            let next = |i: usize| posts.get(i + 1).or(if closed { posts.first() } else { None });
            for i in 0..posts.len() { if let Some(q) = next(i) { for h in [0.42, 0.82] { let l = up * a.height * h; b.stick(posts[i] + l, *q + l, Vec2::new(a.width * 0.5, a.height * 0.11), up, a.color); } } }
        }
        Kind::Wall => {
            let rows: Vec<[Vec3; 2]> = (0..n).map(|i| { let (p, way) = line.at(line.far[i]); let (p, r) = (onto(p), right(way) * half); [p - r, p + r] }).collect();
            let (low, high) = (-up * if flat { 0.0 } else { 0.4 }, up * a.height);
            for i in 0..n - 1 {
                let ([l, r], [l2, r2]) = (rows[i], rows[i + 1]);
                b.face(&[r + low, r2 + low, r2 + high, r + high], a.color);
                b.face(&[l2 + low, l + low, l + high, l2 + high], a.color);
                b.face(&[l + high, r + high, r2 + high, l2 + high], a.second);
            }
            if !closed { for (i, s) in [(0, 1.0), (n - 1, -1.0)] { let [l, r] = rows[i]; let (l, r) = if s > 0.0 { (l, r) } else { (r, l) }; b.face(&[l + low, r + low, r + high, l + high], a.color); } }
        }
        Kind::Rails => {
            for f in even(a.gap) { let (p, way) = line.at(f); let r = right(way); let p = p + up * a.height * 0.3; b.stick(p - r * half * 1.45, p + r * half * 1.45, Vec2::new(0.22, a.height * 0.7), up, a.second); }
            for s in [-1.0, 1.0] { for i in 0..n - 1 {
                let at = |k: usize| { let (p, way) = line.at(line.far[k]); p + right(way) * half * s + up * a.height };
                b.stick(at(i), at(i + 1), Vec2::new(0.07, 0.12), up, a.color);
            } }
        }
        Kind::Cable => {
            let knots: Vec<Vec3> = line.knots.iter().filter_map(|k| line.points.get(*k)).copied().chain(closed.then(|| line.points[0])).collect();
            for k in knots.windows(2) {
                let (from, to) = (k[0] + up * a.height, k[1] + up * a.height);
                let points: Vec<Vec3> = (0..=14).map(|i| { let t = i as f32 / 14.0; from.lerp(to, t) - Vec3::Y * 4.0 * t * (1.0 - t) * a.sag * from.distance(to) }).collect();
                b.tube(&points, |_| half, 6, false, a.color);
            }
            // Poles to hang from.
            if a.height > 0.2 { for k in &knots { b.stick(*k - up * 0.3, *k + up * (a.height + 0.25), Vec2::splat((a.height * 0.035).max(a.width)), Vec3::X, a.second); b.stick(*k + up * a.height - Vec3::X * 0.4, *k + up * a.height + Vec3::X * 0.4, Vec2::splat(0.1), up, a.second); } }
        }
        Kind::Pipe => {
            let points: Vec<Vec3> = line.points.iter().map(|p| *p + up * a.height).collect();
            b.tube(&points[..if closed { n - 1 } else { n }], |_| half, 14, closed, a.color);
            for f in even(a.gap) { let (p, way) = line.at(f); let p = p + up * a.height; b.tube(&[p - way * 0.05, p - way * 0.05, p + way * 0.05, p + way * 0.05], |i| if i == 0 || i == 3 { half } else { half * 1.25 }, 14, false, a.second); }
        }
    }
    b
}

fn trace(mut commands: Commands, land: Land, paths: Query<(Entity, &Path, &GlobalTransform, Option<&Line>)>, changed: Query<(), Or<(Changed<Path>, Changed<GlobalTransform>)>>, reshaped: Query<(), (Changed<Field>, Without<Unsaved>)>, mut fresh: Local<u32>) {
    let again = !reshaped.is_empty();
    // The ground itself may only come with the next frames.
    if again { *fresh = 2; } else { *fresh = fresh.saturating_sub(1); }
    for (e, p, place, old) in &paths {
        if old.is_some() && !changed.contains(e) && !(p.ground && *fresh > 0) { continue; }
        let flat = land.is_flat();
        let line = p.line(place, &|x, z| if flat { None } else { land.height(x, z) });
        if old != Some(&line) { commands.entity(e).try_insert(line); }
    }
}

fn show(
    mut commands: Commands, land: Land, all: Query<(Entity, &Along, &Path, &Line, &GlobalTransform, Option<&Mesh3d>), Or<(Changed<Along>, Changed<Line>)>>, mut removed: RemovedComponents<Along>,
    (mut meshes, mut materials, mut plain): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, Local<[Option<Handle<StandardMaterial>>; 2]>),
) {
    for e in removed.read() { if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>, bevy::camera::primitives::Aabb)>(); } }
    for (e, a, path, line, place, old) in &all {
        let mut b = build(a, line, &|x, z| land.height(x, z), path.ground, land.is_flat());
        // The mesh belongs to the object, which may stand anywhere.
        let back = place.affine().inverse();
        for p in &mut b.pos { *p = back.transform_point3((*p).into()).to_array(); }
        for n in &mut b.nor { *n = back.transform_vector3((*n).into()).normalize_or(Vec3::Y).to_array(); }
        let clear = a.color.alpha() < 1.0;
        let material = plain[clear as usize].get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: if clear { 0.1 } else { 0.9 }, reflectance: 0.3, double_sided: clear, cull_mode: if clear { None } else { Some(bevy::render::render_resource::Face::Back) }, alpha_mode: if clear { AlphaMode::Blend } else { AlphaMode::Opaque }, ..default() })).clone();
        if let Some(old) = old { meshes.remove(&old.0); }
        commands.entity(e).try_insert((Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(material))).try_remove::<bevy::camera::primitives::Aabb>();
    }
}

fn ride(world: &mut World, mut reader: Local<bevy::ecs::message::MessageCursor<Signal>>) {
    let heard: Vec<String> = reader.read(world.resource::<Messages<Signal>>()).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect();
    let all: Vec<Entity> = world.query_filtered::<Entity, (With<Ride>, With<Progress>, Without<crate::particles::SeenBy>)>().iter(world).collect();
    if all.is_empty() { return; }
    let lines: HashMap<String, Entity> = world.query_filtered::<(Entity, &Name), With<Line>>().iter(world).map(|(e, n)| (n.to_string(), e)).collect();
    let dt = world.resource::<Time>().delta_secs();
    let flat = world.query_filtered::<(), With<FlatView>>().iter(world).next().is_some();
    for e in all {
        let (Some(r), Some(mut p)) = (world.get::<Ride>(e).cloned(), world.get::<Progress>(e).cloned()) else { continue };
        let Some(line) = lines.get(&r.path).and_then(|l| world.get::<Line>(*l)) else { continue };
        let long = line.length().max(0.01);
        // `at` is the share of the way, `goal` 1 there and 0 back.
        if p.home.is_none() || p.count == 0 { p.count = 1; p.home = world.get::<Transform>(e).copied(); p.at = r.start.clamp(0.0, 1.0); p.goal = 1.0; p.running = r.on.is_empty(); }
        for _ in heard.iter().filter(|h| **h == r.on) { match r.again { Again::Once => { if p.at >= 1.0 { p.at = 0.0; } p.running = true; } Again::Loop => p.running = !p.running, Again::Turns => { if p.running || p.at > r.start { p.goal = 1.0 - p.goal; } p.running = true; } } }
        if p.running {
            p.at += r.speed * dt / long * if p.goal > 0.5 { 1.0 } else { -1.0 };
            let over = p.at > 1.0 || p.at < 0.0;
            match r.again {
                Again::Loop => p.at = p.at.rem_euclid(1.0),
                Again::Turns if over => { p.at = p.at.clamp(0.0, 1.0); if r.on.is_empty() { p.goal = 1.0 - p.goal; } else { p.running = false; } }
                _ if over => { p.at = p.at.clamp(0.0, 1.0); p.running = false; }
                _ => {}
            }
        }
        let (at, way) = line.at(p.at * long);
        let old = world.get::<Transform>(e).copied().unwrap_or_default();
        let mut new = Transform { translation: at + if flat { Vec3::ZERO } else { Vec3::Y * r.above }, ..old };
        if flat { new.translation.z = old.translation.z; if r.turn { new.rotation = Quat::from_rotation_z(way.y.atan2(way.x)); } } else if r.turn { new.look_to(way, Vec3::Y); }
        put(world, e, new);
        world.entity_mut(e).insert(p);
    }
}
/// Riders are back where they stood.
fn reset(mut all: Query<(&Progress, &mut Transform), With<Ride>>) { for (p, mut t) in &mut all { if let Some(home) = p.home { *t = home; } } }

/// Shapes the terrain below a path: level across, with soft edges, and covered with earth. Rivers get a bed.
pub fn press(field: &mut Field, at: Vec3, line: &Line, along: &Along) {
    let (half, soft, bed) = (along.width * 0.5, (along.width * 0.5).clamp(1.0, 4.0), if along.kind == Kind::River { (along.width * 0.16).clamp(0.4, 2.0) } else { 0.0 });
    // The way itself is smoothed first, so that it has no bumps.
    let heights: Vec<f32> = line.points.iter().map(|p| p.y).collect();
    let n = heights.len();
    let smooth: Vec<f32> = (0..n).map(|i| { let (a, b) = (i.saturating_sub(8), (i + 9).min(n)); heights[a..b].iter().sum::<f32>() / (b - a) as f32 }).collect();
    let points: Vec<(Vec2, f32)> = line.points.iter().zip(&smooth).map(|(p, h)| (Vec2::new(p.x - at.x, p.z - at.z), h - at.y)).collect();
    if points.len() < 2 { return; }
    let paint = if along.kind == Kind::River { 2 } else { 0 };
    let (low, high) = points.iter().fold((Vec2::MAX, Vec2::MIN), |(l, h), p| (l.min(p.0), h.max(p.0)));
    let edge = half + soft;
    for i in 0..field.heights.len() {
        let p = field.place(i);
        if p.cmplt(low - edge).any() || p.cmpgt(high + edge).any() { continue; }
        let (d, want) = points.windows(2).map(|s| { let ((a, x), (b, y)) = (s[0], s[1]); let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0); (p.distance(a.lerp(b, t)), x + (y - x) * t) }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        if d > edge { continue; }
        let share = 1.0 - ((d - half) / soft).clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        let deep = bed * (1.0 - (d / half.max(0.1)).min(1.0).powi(2)) + if bed > 0.0 { 0.15 } else { 0.0 };
        field.heights[i] += (want - deep - field.heights[i]) * share;
        if d < half * 1.1 { for (k, v) in field.paint[i].iter_mut().enumerate() { *v = if k == paint { 230 } else { 0 }; } }
    }
    field.limit();
}

/// In the editor, the line itself.
fn marks(mut gizmos: Gizmos, lines: Query<(&Line, Has<Along>), Without<crate::particles::SeenBy>>, rides: Query<(&Ride, &GlobalTransform)>, names: Query<(&Name, &Line)>) {
    for (l, seen) in &lines { gizmos.linestrip(l.points.iter().map(|p| *p + Vec3::Y * 0.05), Color::srgb(1.0, 0.6, 0.25).with_alpha(if seen { 0.35 } else { 1.0 })); }
    for (r, t) in &rides { if let Some((_, l)) = names.iter().find(|n| n.0.as_str() == r.path) { gizmos.line(t.translation(), l.at(r.start * l.length()).0, Color::srgba(1.0, 0.85, 0.3, 0.6)); } }
}

/// Where lines and what is built along them are made.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PathSystems;

pub(crate) struct PathPlugin { /** With signals and things that ride. */ pub game: bool }
impl Plugin for PathPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Path>().game_component::<Along>().add_systems(Update, (trace, show).chain().in_set(PathSystems).before(KitSystems::Prepare));
        if self.game { app.game_component::<Ride>().add_systems(Update, ride.in_set(KitSystems::React)).add_systems(OnExit(Mode::Play), reset.before(crate::logic::reset)); }
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;
    #[test]
    fn lines_go_through_their_points() {
        let p = Path { points: vec![Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 5.0)], ground: false, ..default() };
        let l = p.line(&GlobalTransform::from_xyz(1.0, 2.0, 3.0), &|_, _| None);
        for q in [Vec3::new(1.0, 2.0, 3.0), Vec3::new(6.0, 2.0, 3.0), Vec3::new(6.0, 2.0, 8.0)] { assert!(l.near(q, false).0 < 1e-3); }
        assert!(l.length() > 9.9 && l.length() < 12.0, "{}", l.length());
        assert!(l.at(0.0).0.distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-3 && l.at(999.0).0.distance(Vec3::new(6.0, 2.0, 8.0)) < 1e-3);
        let ring = Path { points: vec![Vec3::ZERO, Vec3::X * 4.0, Vec3::new(4.0, 0.0, 4.0), Vec3::Z * 4.0], closed: true, soft: false, ground: false }.line(&GlobalTransform::IDENTITY, &|_, _| None);
        assert!((ring.length() - 16.0).abs() < 1e-2 && ring.holds(Vec3::new(2.0, 9.0, 2.0), false) && !ring.holds(Vec3::new(5.0, 0.0, 2.0), false));
        for (kind, _) in Kind::ALL { for l in [&l, &ring] { let b = build(&Along::new(kind), l, &|_, _| None, false, false); assert!(!b.is_empty() && b.pos.iter().flatten().all(|v| v.is_finite()), "{kind:?}"); } }
        let road = build(&Along::new(Kind::Road), &ring, &|_, _| None, false, false);
        assert!(road.nor.iter().map(|n| n[1]).sum::<f32>() > 0.0, "roads are seen from above");
    }
    #[test]
    fn roads_level_the_ground() {
        let mut f = Field::read(&Terrain { size: 64.0, cells: 64, ..default() });
        for i in 0..f.heights.len() { let p = f.place(i); f.heights[i] = p.y * 0.3 + (p.x * 0.7).sin() * 0.5; }
        let field = f.clone();
        let line = Path { points: vec![Vec3::new(-20.0, 0.0, 0.0), Vec3::new(20.0, 0.0, 0.0)], ..default() }.line(&GlobalTransform::IDENTITY, &|x, z| Some(field.height(x, z)));
        press(&mut f, Vec3::ZERO, &line, &Along { width: 4.0, ..Along::new(Kind::Road) });
        assert!((f.height(5.0, -1.5) - f.height(5.0, 1.5)).abs() < 0.05, "level across: {} {}", f.height(5.0, -1.5), f.height(5.0, 1.5));
        assert!((f.height(0.0, 12.0) - field.height(0.0, 12.0)).abs() < 1e-4, "far away nothing changes");
        assert!(f.painted(Vec2::ZERO) > 0.8);
    }
}
