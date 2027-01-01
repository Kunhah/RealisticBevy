//! Things placed by rules, drawn as boxes and wires: "points on the ground, only where it is flat, not near the road,
//! turned at random, put a tree". Points run along the wires; what is put there is not saved, as it always comes out the same.
use crate::{block::{Block, Shape}, build::{Dungeon, Plan}, flat::Picture, lamp::Lamp, particles::SeenBy, paths::{Ground, Line}, physics::Body, script::specs, sheet::{Edit, Field, Sheet, Spec, chance}, terrain};
use bevy::{camera::visibility::RenderLayers, platform::collections::{HashMap, HashSet}, prelude::*};
use noise::{NoiseFn, Perlin};
use stillwood::{level, prelude::*};

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Pattern {
    /// Another number, another arrangement by the same rules.
    pub seed: u32,
    pub sheet: Sheet,
}
impl Default for Pattern { fn default() -> Self { Self { seed: 1, sheet: Sheet::default() } } }

const fn f(name: &'static str, edit: Edit, start: &'static str) -> Field { Field { name, edit, start } }
const fn n(name: &'static str, min: f32, max: f32, start: &'static str) -> Field { Field { name, edit: Edit::Number { min, max }, start } }
const fn path() -> Field { f("Path", Edit::Object, "") }
pub const GROUPS: [&str; 4] = ["Where", "Only", "Change", "Put"];
pub const SPECS: &[Spec] = specs![
    "Where" "On the ground" "All around the object" [] ["Points"] [n("Radius", 1.0, 120.0, "15"), n("Spacing", 0.2, 20.0, "2"), n("Disorder", 0.0, 1.0, "0.8")];
    "Where" "Grid" "Rows and columns, the object in the middle" [] ["Points"] [n("Columns", 1.0, 100.0, "5"), n("Rows", 1.0, 100.0, "5"), n("Distance across", 0.1, 20.0, "2"), n("Distance along", 0.1, 20.0, "2")];
    "Where" "Ring" "A circle around the object, all looking to its middle" [] ["Points"] [n("Radius", 0.1, 100.0, "5"), n("Count", 1.0, 200.0, "8")];
    "Where" "Along a path" "Looking the way it goes. Without a name, the path of this object" [] ["Points"] [path(), n("Spacing", 0.1, 50.0, "3"), n("Beside", -30.0, 30.0, "2.5"), f("Both sides", Edit::Flag, "yes")];
    "Where" "Inside a path" "Everywhere in an area with a closed path around it" [] ["Points"] [path(), n("Spacing", 0.2, 20.0, "2"), n("Disorder", 0.0, 1.0, "0.8")];
    "Where" "Rooms" "In every room of a Dungeon" [] ["Middles", "Corners", "Along walls"] [f("Dungeon", Edit::Object, "")];
    "Where" "Here" "One, at the object" [] ["Points"] [];
    "Only" "Slope" "Where the ground is this steep, in degrees" ["Points"] ["Yes", "No"] [n("From", 0.0, 90.0, "0"), n("To", 0.0, 90.0, "25")];
    "Only" "Height" "Between these heights" ["Points"] ["Yes", "No"] [n("From", -100.0, 200.0, "0"), n("To", -100.0, 200.0, "50")];
    "Only" "Patches" "In groups with room between them" ["Points"] ["Yes", "No"] [n("Metres", 1.0, 100.0, "12"), n("Percent", 0.0, 100.0, "50")];
    "Only" "By luck" "" ["Points"] ["Yes", "No"] [n("Percent", 0.0, 100.0, "50")];
    "Only" "Close to a path" "" ["Points"] ["Yes", "No"] [path(), n("Metres", 0.0, 50.0, "4")];
    "Only" "Close to an object" "" ["Points"] ["Yes", "No"] [f("Object", Edit::Object, ""), n("Metres", 0.0, 100.0, "6")];
    "Only" "On paint" "Where the ground was painted, and not grass" ["Points"] ["Yes", "No"] [];
    "Only" "Not too close" "Leaves out those with another one nearer than this" ["Points"] ["Yes", "No"] [n("Metres", 0.0, 50.0, "2")];
    "Only" "Each so many" "Every third, for example" ["Points"] ["Yes", "No"] [n("Count", 1.0, 50.0, "3")];
    "Change" "Shift" "Sideways, up and ahead" ["Points"] ["Points"] [n("X", -20.0, 20.0, "0"), n("Y", -20.0, 20.0, "0"), n("Z", -20.0, 20.0, "0")];
    "Change" "Shake" "By chance, up to so many metres" ["Points"] ["Points"] [n("Sideways", 0.0, 10.0, "0.5"), n("Up", 0.0, 10.0, "0")];
    "Change" "Turn" "Degrees, and more by chance" ["Points"] ["Points"] [n("Degrees", -180.0, 180.0, "0"), n("By chance", 0.0, 180.0, "180"), n("Lean by chance", 0.0, 90.0, "0")];
    "Change" "Size" "Between these two" ["Points"] ["Points"] [n("Smallest", 0.05, 10.0, "0.8"), n("Largest", 0.05, 10.0, "1.3")];
    "Change" "Lean with the ground" "1 stands at a right angle to the slope" ["Points"] ["Points"] [n("Share", 0.0, 1.0, "1")];
    "Change" "Put on the ground" "" ["Points"] ["Points"] [n("Above", -5.0, 20.0, "0")];
    "Change" "Repeat" "Each again and again, a bit farther every time: stairs, towers, stacks" ["Points"] ["Points"] [n("Times", 1.0, 100.0, "5"), n("X", -10.0, 10.0, "0"), n("Y", -10.0, 10.0, "0.3"), n("Z", -10.0, 10.0, "-0.4"), n("Turn", -180.0, 180.0, "0")];
    "Put" "Model" "One of them by chance" ["Points"] [] [f("Model", Edit::Model, ""), f("Or", Edit::Model, ""), f("Or also", Edit::Model, ""), f("Solid", Edit::Flag, "no")];
    "Put" "Block" "" ["Points"] [] [f("Shape", Edit::Choice(&["box", "ball", "cylinder", "cone", "ramp"]), "box"), n("Wide", 0.02, 20.0, "1"), n("High", 0.02, 20.0, "1"), n("Deep", 0.02, 20.0, "1"), f("Color", Edit::Color, "#9e9a90ff"), n("Other brightness", 0.0, 1.0, "0.1"), f("Solid", Edit::Flag, "yes")];
    "Put" "Prefab" "One of those saved from this editor" ["Points"] [] [f("Prefab", Edit::Prefab, "")];
    "Put" "Lamp" "" ["Points"] [] [f("Color", Edit::Color, "#ffd199ff"), n("Lumens", 100.0, 100000.0, "20000"), n("Range", 1.0, 50.0, "8"), n("Above", 0.0, 20.0, "2")];
    "Put" "Picture" "In flat levels" ["Points"] [] [f("Picture", Edit::Picture, ""), n("Size", 0.1, 20.0, "1"), n("Layer", -20.0, 20.0, "1"), f("Color", Edit::Color, "#ffffffff")];
];

/// One place that the rules have found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point { pub at: Vec3, pub turn: Quat, pub size: f32, /** Its own luck. */ pub id: u32 }
#[derive(Clone, Debug, PartialEq)]
pub enum Thing { Model(String, bool), Block(Block, bool), Prefab(String), Lamp(Lamp), Picture(Picture) }

/// What the rules look at.
pub struct Around<'a> {
    pub place: Transform,
    pub flat: bool,
    pub height: &'a dyn Fn(f32, f32) -> Option<f32>,
    pub painted: &'a dyn Fn(f32, f32) -> f32,
    /// By the name of their object. The own path has no name.
    pub paths: HashMap<String, Line>,
    pub objects: HashMap<String, Vec3>,
    pub dungeons: HashMap<String, (Plan, Transform, f32)>,
}
/// More would be too many for one object.
const MOST: usize = 6000;

impl Around<'_> {
    fn plane(&self, x: f32, y: f32) -> Vec3 { if self.flat { Vec3::new(x, y, 0.0) } else { Vec3::new(x, 0.0, -y) } }
    fn drop(&self, p: Vec3) -> Vec3 { if self.flat { p } else { p.with_y((self.height)(p.x, p.z).unwrap_or(p.y)) } }
    fn normal(&self, p: Vec3) -> Vec3 {
        if self.flat { return Vec3::Y; }
        let h = |x: f32, z: f32| (self.height)(p.x + x, p.z + z).unwrap_or(p.y);
        Vec3::new(h(-0.5, 0.0) - h(0.5, 0.0), 1.0, h(0.0, -0.5) - h(0.0, 0.5)).normalize()
    }
    /// A turn within the ground.
    fn spin(&self, degrees: f32) -> Quat { if self.flat { Quat::from_rotation_z(degrees.to_radians()) } else { Quat::from_rotation_y(degrees.to_radians()) } }
    fn far(&self, a: Vec3, b: Vec3) -> f32 { if self.flat { a.xy().distance(b.xy()) } else { a.xz().distance(b.xz()) } }
}

/// Follows the rules. The same ones always give the same.
pub fn work(sheet: &Sheet, seed: u32, a: &Around) -> Vec<(Point, Thing)> {
    let mut done: HashMap<(u32, u32), Vec<Point>> = default();
    let mut out = Vec::new();
    for node in sheet.nodes.iter().filter(|n| crate::sheet::find(SPECS, &n.kind).is_some_and(|s| s.outputs.is_empty())) {
        let points = input(sheet, node.id, seed, a, &mut done, &mut HashSet::default());
        for p in points.into_iter().take(MOST.saturating_sub(out.len())) {
            let luck = |k: u32| chance(seed ^ p.id, node.id, k);
            let g = |field: &str| node.get(SPECS, field).to_string();
            let thing = match node.kind.as_str() {
                "Model" => { let list: Vec<String> = ["Model", "Or", "Or also"].map(g).into_iter().filter(|m| !m.is_empty()).collect(); if list.is_empty() { continue; } Thing::Model(list[(luck(1) * list.len() as f32) as usize % list.len()].clone(), node.flag(SPECS, "Solid")) }
                "Block" => {
                    let l = (luck(1) * 2.0 - 1.0) * node.num(SPECS, "Other brightness");
                    let c = node.color(SPECS, "Color").to_srgba();
                    // In steps, so that many can be drawn together.
                    let l = 1.0 + (l * 6.0).round() / 6.0;
                    let shape = match g("Shape").as_str() { "ball" => Shape::Ball, "cylinder" => Shape::Cylinder, "cone" => Shape::Cone, "ramp" => Shape::Ramp, _ => Shape::Box };
                    Thing::Block(Block { shape, size: Vec3::new(node.num(SPECS, "Wide"), node.num(SPECS, "High"), node.num(SPECS, "Deep")), color: Color::srgba(c.red * l, c.green * l, c.blue * l, c.alpha), ..default() }, node.flag(SPECS, "Solid"))
                }
                "Prefab" => { let p = g("Prefab"); if p.is_empty() { continue; } Thing::Prefab(p) }
                "Lamp" => Thing::Lamp(Lamp { color: node.color(SPECS, "Color"), lumens: node.num(SPECS, "Lumens"), range: node.num(SPECS, "Range"), ..default() }),
                "Picture" => Thing::Picture(Picture { file: g("Picture"), size: Vec2::splat(node.num(SPECS, "Size")), layer: node.num(SPECS, "Layer") as i32, color: node.color(SPECS, "Color"), ..default() }),
                _ => continue,
            };
            let mut p = p;
            match &thing { Thing::Lamp(_) => p.at += Vec3::Y * node.num(SPECS, "Above"), Thing::Block(b, _) if !a.flat => p.at += p.turn * Vec3::Y * b.size.y * 0.5 * p.size, _ => {} }
            out.push((p, thing));
        }
    }
    out
}
fn input(sheet: &Sheet, id: u32, seed: u32, a: &Around, done: &mut HashMap<(u32, u32), Vec<Point>>, open: &mut HashSet<u32>) -> Vec<Point> {
    let wires: Vec<_> = sheet.before(id, 0).collect();
    let mut all = Vec::new();
    for w in wires { points(sheet, w.from, seed, a, done, open); if let Some(p) = done.get(&(w.from, w.out)) { all.extend(p.iter().copied().take(MOST * 4)); } }
    all
}
fn points(sheet: &Sheet, id: u32, seed: u32, a: &Around, done: &mut HashMap<(u32, u32), Vec<Point>>, open: &mut HashSet<u32>) {
    // Known already, or wires in a circle.
    if done.contains_key(&(id, 0)) || !open.insert(id) { return; }
    let Some(node) = sheet.node(id) else { return };
    let num = |f: &str| node.num(SPECS, f);
    let luck = |p: &Point, k: u32| chance(seed ^ p.id, id, k);
    let spot = |x: f32, y: f32, i: u32| Point { at: a.drop(a.place.translation + a.place.rotation * a.plane(x, y)), turn: a.place.rotation, size: 1.0, id: chance_id(id, i) };
    let mut outs: Vec<Vec<Point>> = vec![Vec::new()];
    let line = || a.paths.get(node.get(SPECS, "Path"));
    match node.kind.as_str() {
        "On the ground" | "Inside a path" => {
            let inside = node.kind == "Inside a path";
            let (middle, radius) = if !inside { (a.place.translation, num("Radius")) } else {
                let Some(l) = line().filter(|l| l.points.len() > 2) else { done.insert((id, 0), vec![]); return };
                let (low, high) = l.points.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
                ((low + high) * 0.5, (high - low).max_element() * 0.5 + 1.0)
            };
            let gap = num("Spacing").max(0.05).max(radius / 60.0);
            let (n, wild) = ((radius / gap).ceil() as i32, num("Disorder"));
            for y in -n..=n { for x in -n..=n {
                let i = ((y + 1000) as u32) << 12 | (x + 1000) as u32;
                let r = |k| chance(seed, i.wrapping_mul(31).wrapping_add(id), k);
                let from = Vec2::new(x as f32 + (r(0) - 0.5) * wild, y as f32 + (r(1) - 0.5) * wild) * gap;
                let at = middle + a.plane(from.x, from.y);
                if inside { if !line().unwrap().holds(at, a.flat) { continue; } } else if from.length() > radius { continue; }
                outs[0].push(Point { at: a.drop(at), turn: Quat::IDENTITY, size: 1.0, id: chance_id(id, i) });
            } }
        }
        "Grid" => { let (w, h) = (num("Columns").max(1.0) as u32, num("Rows").max(1.0) as u32); for y in 0..h { for x in 0..w { outs[0].push(spot((x as f32 - (w - 1) as f32 * 0.5) * num("Distance across"), (y as f32 - (h - 1) as f32 * 0.5) * num("Distance along"), y * w + x)); } } }
        "Ring" => { let c = num("Count").max(1.0) as u32; for i in 0..c { let t = i as f32 / c as f32 * std::f32::consts::TAU; let mut p = spot(t.sin() * num("Radius"), -t.cos() * num("Radius"), i); p.turn *= a.spin(t.to_degrees()); outs[0].push(p); } }
        "Along a path" => if let Some(l) = line() {
            let count = (l.length() / num("Spacing").max(0.05)).floor().min(5000.0) as u32;
            let sides: &[f32] = if node.flag(SPECS, "Both sides") && num("Beside") != 0.0 { &[1.0, -1.0] } else { &[1.0] };
            for i in 0..=count { for (k, s) in sides.iter().enumerate() {
                if i == count && l.closed && count > 0 { continue; }
                let (at, way) = l.at(i as f32 / count.max(1) as f32 * l.length());
                let (right, turn) = if a.flat { (Vec3::new(way.y, -way.x, 0.0).normalize_or(Vec3::X), Quat::from_rotation_z(way.y.atan2(way.x))) } else { let r = way.cross(Vec3::Y).normalize_or(Vec3::X); (r, Transform::default().looking_to(way.with_y(0.0).normalize_or(Vec3::NEG_Z), Vec3::Y).rotation) };
                let q = at + right * num("Beside") * *s;
                outs[0].push(Point { at: if num("Beside") == 0.0 { q } else { a.drop(q) }, turn, size: 1.0, id: chance_id(id, i * 2 + k as u32) });
            } }
        },
        "Rooms" => if let Some((plan, place, cell)) = a.dungeons.get(node.get(SPECS, "Dungeon")) {
            outs = vec![vec![]; 3];
            let mut i = 0;
            for r in &plan.rooms {
                let mut add = |out: &mut Vec<Point>, x: f32, y: f32, degrees: f32| { i += 1; out.push(Point { at: place.transform_point(plan.place(x, y, *cell)), turn: place.rotation * Quat::from_rotation_y(degrees.to_radians()), size: 1.0, id: chance_id(id, i) }); };
                let (l, h) = (r.min.as_vec2(), r.max.as_vec2());
                add(&mut outs[0], (l.x + h.x) * 0.5, (l.y + h.y) * 0.5, 0.0);
                for (x, y, d) in [(l.x + 0.35, l.y + 0.35, 180.0), (h.x - 0.35, l.y + 0.35, 180.0), (l.x + 0.35, h.y - 0.35, 0.0), (h.x - 0.35, h.y - 0.35, 0.0)] { add(&mut outs[1], x, y, d); }
                // Not in front of the ways in.
                for x in r.min.x..r.max.x { for (y, d, next) in [(l.y + 0.25, 180.0, r.min.y - 1), (h.y - 0.25, 0.0, r.max.y)] { if !plan.open(IVec2::new(x, next)) { add(&mut outs[2], x as f32 + 0.5, y, d); } } }
                for y in r.min.y..r.max.y { for (x, d, next) in [(l.x + 0.25, -90.0, r.min.x - 1), (h.x - 0.25, 90.0, r.max.x)] { if !plan.open(IVec2::new(next, y)) { add(&mut outs[2], x, y as f32 + 0.5, d); } } }
            }
        },
        "Here" => outs[0].push(Point { at: a.place.translation, turn: a.place.rotation, size: 1.0, id: chance_id(id, 0) }),
        kind => {
            let all = input(sheet, id, seed, a, done, open);
            let mut split = |keep: &mut dyn FnMut(usize, &Point) -> bool| { let mut no = Vec::new(); let mut yes = Vec::new(); for (i, p) in all.iter().enumerate() { if keep(i, p) { yes.push(*p) } else { no.push(*p) } } outs = vec![yes, no]; };
            match kind {
                "Slope" => { let r = num("From")..=num("To"); split(&mut |_, p| r.contains(&a.normal(p.at).y.clamp(-1.0, 1.0).acos().to_degrees())); }
                "Height" => { let r = num("From")..=num("To"); split(&mut |_, p| r.contains(&p.at.y)); }
                "Patches" => { let (noise, k, share) = (Perlin::new(seed.wrapping_add(id)), 1.0 / num("Metres").max(0.1) as f64, num("Percent") / 100.0); split(&mut |_, p| { let y = if a.flat { p.at.y } else { p.at.z }; let v = noise.get([p.at.x as f64 * k + 0.37, y as f64 * k + 0.71]) as f32; v * 0.75 + 0.5 < share }); }
                "By luck" => { let share = num("Percent") / 100.0; split(&mut |_, p| luck(p, 1) < share); }
                "Close to a path" => { let (l, m) = (line(), num("Metres")); split(&mut |_, p| l.is_some_and(|l| l.near(p.at, a.flat).0 <= m)); }
                "Close to an object" => { let (o, m) = (a.objects.get(node.get(SPECS, "Object")).copied(), num("Metres")); split(&mut |_, p| o.is_some_and(|o| a.far(o, p.at) <= m)); }
                "On paint" => split(&mut |_, p| (a.painted)(p.at.x, p.at.z) > 0.35),
                "Not too close" => {
                    let far = num("Metres").max(0.0);
                    let mut kept: HashMap<IVec2, Vec<Vec3>> = default();
                    split(&mut |_, p| {
                        let key = (if a.flat { p.at.xy() } else { p.at.xz() } / far.max(0.05)).floor().as_ivec2();
                        let near = (-1..=1).any(|x| (-1..=1).any(|y| kept.get(&(key + IVec2::new(x, y))).is_some_and(|l| l.iter().any(|q| q.distance(p.at) < far))));
                        if !near { kept.entry(key).or_default().push(p.at); }
                        !near
                    });
                }
                "Each so many" => { let c = num("Count").max(1.0) as usize; split(&mut |i, _| i % c == 0); }
                "Repeat" => {
                    let (step, turn) = (Vec3::new(num("X"), num("Y"), num("Z")), a.spin(num("Turn")));
                    for p in &all { let mut p = *p; for i in 0..num("Times").max(1.0) as u32 { if outs[0].len() >= MOST * 2 { break; } outs[0].push(Point { id: chance_id(p.id, i), ..p }); p.at += p.turn * step * p.size; p.turn *= turn; } }
                }
                _ => outs[0].extend(all.iter().map(|p| {
                    let (mut p, r) = (*p, |k| luck(p, k) * 2.0 - 1.0);
                    match kind {
                        "Shift" => p.at += p.turn * Vec3::new(num("X"), num("Y"), num("Z")),
                        "Shake" => p.at += a.plane(r(1), r(2)) * num("Sideways") + Vec3::Y * if a.flat { 0.0 } else { r(3) * num("Up") },
                        "Turn" => { p.turn *= a.spin(num("Degrees") + r(1) * num("By chance")); if !a.flat { p.turn = Quat::from_rotation_z((r(2) * num("Lean by chance")).to_radians()) * Quat::from_rotation_x((r(3) * num("Lean by chance")).to_radians()) * p.turn; } }
                        "Size" => { let (l, h) = (num("Smallest"), num("Largest")); p.size *= l + (h - l) * luck(&p, 1); }
                        "Lean with the ground" => p.turn = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, a.normal(p.at)), num("Share").clamp(0.0, 1.0)) * p.turn,
                        "Put on the ground" => p.at = a.drop(p.at) + Vec3::Y * num("Above"),
                        _ => {}
                    }
                    p
                })),
            }
        }
    }
    for (i, o) in outs.into_iter().enumerate() { done.insert((id, i as u32), o); }
}
fn chance_id(a: u32, b: u32) -> u32 { (a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85eb_ca6b)).rotate_left(13).wrapping_mul(0xc2b2_ae35) }

/// Put there by the pattern of this object.
#[derive(Component)]
pub struct PutBy(pub Entity);

/// Put everything there now. Returns how many.
pub fn plant(world: &mut World, e: Entity) -> usize {
    let old: Vec<Entity> = world.query::<(Entity, &PutBy)>().iter(world).filter(|p| p.1.0 == e).map(|p| p.0).collect();
    old.into_iter().for_each(|o| { world.despawn(o); });
    let Some(pattern) = world.get::<Pattern>(e).cloned() else { return 0 };
    // Only shown in the browser: everything stays below it, unseen by the game, as if on a flat floor.
    let seen = world.get::<SeenBy>(e).copied().map(|s| (s, world.get::<RenderLayers>(e).cloned().unwrap_or_default()));
    let ground = Ground::read(world);
    // Something new is not at its place in the world until the end of the frame.
    let own = world.get::<Transform>(e).filter(|_| world.get::<ChildOf>(e).is_none()).copied();
    let place = own.or(world.get::<GlobalTransform>(e).map(|t| t.compute_transform())).unwrap_or_default();
    let mut paths: HashMap<String, Line> = world.query::<(&Name, &Line)>().iter(world).map(|(n, l)| (n.to_string(), l.clone())).collect();
    if let Some(l) = world.get::<Line>(e) { paths.insert(String::new(), l.clone()); }
    let dungeons = world.query::<(&Name, &Dungeon, &GlobalTransform)>().iter(world).map(|(n, d, t)| (n.to_string(), (d.plan(), t.compute_transform(), d.cell))).collect();
    let objects = world.query_filtered::<(&Name, &GlobalTransform), With<Placed>>().iter(world).map(|(n, t)| (n.to_string(), t.translation())).collect();
    let around = Around { place: Transform { scale: Vec3::ONE, ..place }, flat: ground.flat, height: &|x, z| if seen.is_some() { Some(place.translation.y) } else { ground.height(x, z) }, painted: &|x, z| ground.painted(x, z), paths, objects, dungeons };
    let things = work(&pattern.sheet, pattern.seed, &around);
    let mut texts: HashMap<String, Option<String>> = default();
    let mut prefabs = 0;
    let count = things.len();
    for (p, thing) in things {
        let at = Transform { translation: p.at, rotation: p.turn, scale: Vec3::splat(p.size) };
        let mark = (PutBy(e), Unsaved);
        let mut made = vec![];
        match thing {
            Thing::Model(model, solid) => { let mut o = world.spawn((mark, Placed { model }, at)); if solid { o.insert(Body::default()); } made.push(o.id()); }
            Thing::Block(mut b, solid) => { b.size *= p.size; let mut o = world.spawn((mark, Placed::default(), b, at.with_scale(Vec3::ONE))); if solid { o.insert(Body::default()); } made.push(o.id()); }
            Thing::Lamp(l) => made.push(world.spawn((mark, Placed::default(), l, at)).id()),
            Thing::Picture(pic) => made.push(world.spawn((mark, Placed::default(), pic, at)).id()),
            Thing::Prefab(name) => {
                prefabs += 1;
                if prefabs > 400 { continue; }
                let folder = world.resource::<stillwood::Engine>().assets.join("prefabs");
                let text = texts.entry(name.clone()).or_insert_with(|| std::fs::read_to_string(folder.join(format!("{name}.ron"))).map_err(|x| warn!("could not read the prefab '{name}': {x}")).ok()).clone();
                if let Some(Ok(new)) = text.map(|t| level::add_text(world, &t, p.at, p.turn)) { for o in new { world.entity_mut(o).insert((PutBy(e), Unsaved)).remove::<level::ObjectId>(); made.push(o); } }
            }
        }
        if let Some(seen) = &seen {
            let back = place.compute_affine().inverse();
            for o in made { if let Some(at) = world.get::<Transform>(o).map(|t| Transform::from_matrix(Mat4::from(back * t.compute_affine()))) { world.entity_mut(o).insert((ChildOf(e), seen.clone(), at)); } }
        }
    }
    count
}
/// Turn what the pattern put there into objects of the level, which can be changed one by one. The pattern itself goes.
pub fn settle(world: &mut World, e: Entity) -> usize {
    let all: Vec<Entity> = world.query::<(Entity, &PutBy)>().iter(world).filter(|p| p.1.0 == e).map(|p| p.0).collect();
    let title = world.get::<Name>(e).map_or("Piece".to_string(), |n| n.to_string());
    for (i, o) in all.iter().enumerate() {
        let mut o = world.entity_mut(*o);
        o.remove::<(PutBy, Unsaved)>();
        let name = o.get::<Name>().map_or(format!("{title} {}", i + 1), |n| format!("{n} {}", i + 1));
        o.insert(Name::new(name));
    }
    world.entity_mut(e).remove::<Pattern>();
    all.len()
}

fn grow(
    mut commands: Commands, all: Query<(Entity, &Pattern)>, changed: Query<(), Or<(Changed<Pattern>, Changed<GlobalTransform>)>>, put: Query<(Entity, &PutBy)>,
    (lines, fields, dungeons): (Query<(), (Changed<Line>, Without<Unsaved>)>, Query<(), (Changed<terrain::Field>, Without<Unsaved>)>, Query<(), (Changed<Dungeon>, Without<Unsaved>)>), (time, mut wait): (Res<Time<bevy::time::Real>>, Local<HashMap<Entity, f32>>),
) {
    for (o, by) in &put { if !all.contains(by.0) { commands.entity(o).try_despawn(); } }
    let around = !lines.is_empty() || !fields.is_empty() || !dungeons.is_empty();
    for (e, _) in &all {
        // Once a value that is being dragged has come to rest.
        if changed.contains(e) || around { let first = !wait.contains_key(&e) && !put.iter().any(|p| p.1.0 == e); wait.insert(e, if first { 0.03 } else { 0.18 }); }
        let Some(left) = wait.get_mut(&e) else { continue };
        *left -= time.delta_secs();
        if *left > 0.0 { continue; }
        wait.remove(&e);
        commands.queue(move |world: &mut World| { plant(world, e); });
    }
    wait.retain(|e, _| all.contains(*e));
}

/// What is wrong with it, for the editor.
pub fn problem(sheet: &Sheet) -> Option<String> {
    let of = |g: &str| sheet.nodes.iter().any(|n| crate::sheet::find(SPECS, &n.kind).is_some_and(|s| s.group == g));
    if sheet.nodes.is_empty() { None } else if !of("Where") { Some("Add a box from \"Where\" to get points".into()) } else if !of("Put") { Some("Add a box from \"Put\" to see something".into()) } else { None }
}
type Fields<'a> = &'a [(&'a str, &'a str)];
fn row(s: &mut Sheet, y: f32, boxes: &[(&str, Fields)]) -> Vec<u32> {
    let ids: Vec<u32> = boxes.iter().enumerate().map(|(i, (k, f))| s.with(SPECS, k, (i as f32 * 250.0, y), f)).collect();
    for w in ids.windows(2) { s.join(w[0], 0, w[1], 0); }
    ids
}
pub const STARTERS: [(&str, fn() -> Sheet); 6] = [
    ("Scattered stones", || { let mut s = Sheet::default(); row(&mut s, 0.0, &[("On the ground", &[]), ("Patches", &[]), ("Turn", &[("Lean by chance", "20")]), ("Size", &[("Smallest", "0.4"), ("Largest", "1.4")]), ("Block", &[("Shape", "ball"), ("Wide", "0.8"), ("High", "0.5"), ("Deep", "0.7")])]); s }),
    ("Beside a path", || { let mut s = Sheet::default(); row(&mut s, 0.0, &[("Along a path", &[]), ("Block", &[("Shape", "cylinder"), ("Wide", "0.12"), ("High", "2.4"), ("Deep", "0.12"), ("Color", "#33373cff")])]); let l = s.with(SPECS, "Lamp", (250.0, 260.0), &[("Above", "2.5")]); s.join(1, 0, l, 0); s }),
    ("Stone circle", || { let mut s = Sheet::default(); row(&mut s, 0.0, &[("Ring", &[("Count", "9")]), ("Turn", &[("By chance", "8"), ("Lean by chance", "6")]), ("Size", &[]), ("Block", &[("Wide", "0.9"), ("High", "2.6"), ("Deep", "0.5")])]); s }),
    ("Stairs", || { let mut s = Sheet::default(); row(&mut s, 0.0, &[("Here", &[]), ("Repeat", &[("Times", "12"), ("Y", "0.2"), ("Z", "-0.3")]), ("Block", &[("Wide", "1.6"), ("High", "0.2"), ("Deep", "0.34"), ("Other brightness", "0.05")])]); s }),
    ("Spiral stairs", || { let mut s = Sheet::default(); row(&mut s, 0.0, &[("Here", &[]), ("Repeat", &[("Times", "24"), ("Y", "0.2"), ("Z", "0"), ("Turn", "18")]), ("Shift", &[("X", "1.1")]), ("Block", &[("Wide", "1.8"), ("High", "0.12"), ("Deep", "0.6"), ("Other brightness", "0.05")])]); s }),
    ("City blocks", || { let mut s = Sheet::default(); let a = row(&mut s, 0.0, &[("Grid", &[("Distance across", "8"), ("Distance along", "8")]), ("By luck", &[("Percent", "35")]), ("Block", &[("Wide", "5"), ("High", "14"), ("Deep", "5"), ("Color", "#8b9099ff")])]); let b = s.with(SPECS, "Block", (500.0, 320.0), &[("Wide", "6"), ("High", "6"), ("Deep", "6"), ("Color", "#a89a86ff")]); s.join(a[1], 1, b, 0); s }),
];

pub(crate) struct PatternPlugin;
impl Plugin for PatternPlugin { fn build(&self, app: &mut App) { app.game_component::<Pattern>().add_systems(Update, grow.after(crate::paths::PathSystems).before(crate::KitSystems::Prepare)); } }

#[cfg(test)]
mod tests {
    use super::*;
    fn around<'a>() -> Around<'a> { Around { place: Transform::IDENTITY, flat: false, height: &|x, _| Some(if x > 0.0 { x } else { 0.0 }), painted: &|_, _| 0.0, paths: default(), objects: default(), dungeons: default() } }
    #[test]
    fn rules_are_kept() {
        let mut s = Sheet::default();
        let ids = row(&mut s, 0.0, &[("On the ground", &[("Radius", "20")]), ("Slope", &[("To", "10")]), ("Block", &[])]);
        let flat = work(&s, 1, &around());
        assert!(flat.len() > 100 && flat.iter().all(|p| p.0.at.x < 0.51), "only where it is level");
        assert_eq!(flat, work(&s, 1, &around()), "the same every time");
        assert_ne!(flat, work(&s, 2, &around()));
        let other = s.with(SPECS, "Lamp", (0.0, 0.0), &[]);
        s.join(ids[1], 1, other, 0);
        assert!(work(&s, 1, &around()).iter().any(|p| matches!(p.1, Thing::Lamp(_)) && p.0.at.x > 1.0), "the other way out has the rest");
        // Wires in a circle end by themselves.
        s.join(ids[1], 0, ids[1], 0);
        work(&s, 1, &around());
        for (name, make) in STARTERS { if name != "Beside a path" { assert!(!work(&make(), 1, &around()).is_empty(), "{name}"); } }
    }
    #[test]
    fn nothing_stands_too_close() {
        let mut s = Sheet::default();
        row(&mut s, 0.0, &[("On the ground", &[("Spacing", "0.5"), ("Radius", "8")]), ("Not too close", &[("Metres", "1.5")]), ("Lamp", &[])]);
        let p = work(&s, 3, &around());
        for i in 0..p.len() { for j in 0..i { assert!(p[i].0.at.distance(p[j].0.at) >= 1.49); } }
        assert!(p.len() > 20);
    }
}
