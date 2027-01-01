//! Which animation a model plays and when it changes to another, drawn as boxes and arrows. Walking and running flow
//! into each other with the speed, and an upper half can do something else than the legs.
use crate::{animation::Animate, logic::Signal, screen::Values, script::specs, sheet::{Edit, Field, Node, Sheet, Spec}, sound::Sound, walker::Gait};
use bevy::{animation::{AnimationTargetId, RepeatAnimation}, platform::collections::{HashMap, HashSet}, prelude::*, world_serialization::WorldAssetRoot};
use stillwood::prelude::*;

/// Needs a model with a skeleton and clips on the same object. Takes the place of `Animate` and `WalkClips`.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Animator { pub sheet: Sheet }

const fn f(name: &'static str, edit: Edit, start: &'static str) -> Field { Field { name, edit, start } }
const fn n(name: &'static str, min: f32, max: f32, start: &'static str) -> Field { Field { name, edit: Edit::Number { min, max }, start } }
pub const GROUPS: [&str; 3] = ["Motion", "Change", "Moment"];
pub const SPECS: &[Spec] = specs![
    "Motion" "Start" "What the model does first" [] ["First"] [];
    "Motion" "Upper half" "From here on, only the bones at and above this one: waving, aiming, carrying. Nothing means that they go along with the legs" [] ["First"] [f("Bone", Edit::Bone, "")];
    "Motion" "Clip" "One animation of the model" ["In"] ["Then"] [f("Clip", Edit::Clip, ""), n("Speed", 0.0, 4.0, "1"), f("Again and again", Edit::Flag, "yes"), n("Blend in", 0.0, 2.0, "0.2")];
    "Motion" "Walking" "Stands, walks and runs as fast as the model moves, without sliding feet" ["In"] ["Then"] [f("Standing", Edit::Clip, "Idle"), f("Walking", Edit::Clip, "Walk"), f("Running", Edit::Clip, "Run"), n("Walk is made for", 0.1, 5.0, "1.5"), n("Run is made for", 0.5, 12.0, "4.5"), n("Blend in", 0.0, 2.0, "0.2")];
    "Motion" "Nothing" "The upper half goes along with the legs again" ["In"] ["Then"] [n("Blend in", 0.0, 2.0, "0.2")];
    "Motion" "From anything" "Whatever it does now" [] ["Then"] [];
    "Change" "On signal" "" ["From"] ["To"] [f("Signal", Edit::Signal, "")];
    "Change" "Moves faster" "Than so many metres per second" ["From"] ["To"] [n("Speed", 0.0, 12.0, "0.3")];
    "Change" "Moves slower" "Than so many metres per second" ["From"] ["To"] [n("Speed", 0.0, 12.0, "0.3")];
    "Change" "In the air" "" ["From"] ["To"] [];
    "Change" "On the ground" "" ["From"] ["To"] [];
    "Change" "Crouches" "" ["From"] ["To"] [];
    "Change" "Stands up" "" ["From"] ["To"] [];
    "Change" "At its end" "When the clip has been played" ["From"] ["To"] [];
    "Change" "After" "So many seconds" ["From"] ["To"] [n("Seconds", 0.0, 60.0, "2")];
    "Change" "When so" "Such as coins >= 10" ["From"] ["To"] [f("Rule", Edit::Rule, "")];
    "Moment" "At a moment" "Something happens at this second of the clip: a step, a hit" [] [] [f("Clip", Edit::Clip, ""), n("Second", 0.0, 10.0, "0.3"), f("Signal", Edit::Signal, ""), f("Sound", Edit::Sound, ""), n("Loudness", 0.0, 2.0, "0.6")];
];

#[derive(Clone, Debug, Default)]
struct Layer { state: u32, age: f32, blend: f32, weights: HashMap<String, f32> }

/// The model as it was found, and what it does now.
#[derive(Component)]
pub struct Rig {
    player: Entity,
    /// Numbers in the graph for the whole body and for the upper half, and seconds.
    clips: HashMap<String, (AnimationNodeIndex, AnimationNodeIndex, f32)>,
    bone: String,
    base: Layer,
    upper: Layer,
    /// Asked for by a script: played once, or until the next.
    once: Option<(String, bool, f32)>,
    cycle: f32,
}
impl Rig {
    /// The boxes that are in use, for the editor.
    pub fn now(&self) -> [u32; 2] { [self.base.state, self.upper.state] }
}

/// Files that were asked for their clips. A model alone does not keep these in memory.
#[derive(Resource, Default)]
struct Asked(std::sync::Mutex<HashMap<bevy::asset::AssetPath<'static>, Handle<Gltf>>>);

/// Names of the clips in the model of an object, once it is loaded.
pub fn clips_of(world: &World, e: Entity) -> Vec<String> {
    let (Some(files), mut list) = (world.get_resource::<Assets<Gltf>>(), vec![e]) else { return Vec::new() };
    while let Some(e) = list.pop() {
        if let Some(path) = world.get::<WorldAssetRoot>(e).and_then(|r| r.0.path().map(|p| p.clone_owned().without_label().clone_owned()))
            && let Some(gltf) = world.get_resource::<Asked>().and_then(|a| files.get(a.0.lock().unwrap().entry(path.clone()).or_insert_with(|| world.resource::<AssetServer>().load(path)))) {
            let mut names: Vec<String> = gltf.named_animations.keys().map(|k| k.to_string()).collect();
            names.sort();
            return names;
        }
        list.extend(world.get::<Children>(e).into_iter().flatten());
    }
    Vec::new()
}
/// Names of everything below an object that has a place: its bones.
pub fn bones_of(world: &World, e: Entity) -> Vec<String> {
    let (mut out, mut list) = (Vec::new(), vec![e]);
    while let Some(e) = list.pop() {
        if world.get::<AnimationTargetId>(e).is_some() && let Some(n) = world.get::<Name>(e) { out.push(n.to_string()); }
        list.extend(world.get::<Children>(e).into_iter().flatten());
    }
    out
}

/// Play a clip now, whatever kind of animation the object has.
pub(crate) fn act(world: &mut World, e: Entity, clip: &str, looped: bool) {
    if let Some(mut r) = world.get_mut::<Rig>(e) { r.once = (!clip.is_empty()).then(|| (clip.to_string(), looped, 0.0)); return; }
    let old = world.get::<Animate>(e).cloned().unwrap_or_default();
    world.entity_mut(e).insert(Animate { clip: clip.into(), looped, on: String::new(), ..old });
}

fn find(
    mut commands: Commands, objects: Query<(Entity, &Animator, Option<&Rig>)>, children: Query<&Children>, roots: Query<&WorldAssetRoot>, names: Query<&Name>, bones: Query<&AnimationTargetId>,
    (players, server, files, lengths, mut graphs): (Query<(), With<AnimationPlayer>>, Res<AssetServer>, Res<Assets<Gltf>>, Res<Assets<AnimationClip>>, ResMut<Assets<AnimationGraph>>), mut held: Local<HashMap<Entity, Handle<Gltf>>>,
) {
    held.retain(|e, _| objects.contains(*e));
    for (e, animator, rig) in &objects {
        let bone = animator.sheet.nodes.iter().find(|n| n.kind == "Upper half").map_or("", |n| n.get(SPECS, "Bone"));
        if rig.is_some_and(|r| players.contains(r.player) && r.bone == bone) { continue; }
        let Some(player) = children.iter_descendants(e).find(|c| players.contains(*c)) else { continue };
        let Some(path) = children.iter_descendants(e).find_map(|c| roots.get(c).ok()?.0.path().map(|p| p.without_label().to_owned())) else { continue };
        let file = held.entry(e).or_insert_with(|| server.load(path)).clone();
        let Some(gltf) = files.get(&file) else { continue };
        let mut graph = AnimationGraph::new();
        let root = graph.root;
        // Everything that does not belong to the upper half stays away from its clips.
        let top = children.iter_descendants(e).find(|c| !bone.is_empty() && names.get(*c).is_ok_and(|n| n.as_str() == bone));
        let above: HashSet<Entity> = top.into_iter().chain(top.into_iter().flat_map(|t| children.iter_descendants(t))).collect();
        for c in children.iter_descendants(e) { if let Ok(id) = bones.get(c) && !above.contains(&c) { graph.add_target_to_mask_group(*id, 1); } }
        let mut clips = HashMap::default();
        for (i, clip) in gltf.animations.iter().enumerate() {
            let pair = (graph.add_clip(clip.clone(), 1.0, root), graph.add_clip_with_mask(clip.clone(), 1 << 1, 1.0, root), lengths.get(clip).map_or(1.0, |c| c.duration()));
            clips.insert(i.to_string(), pair);
            for (name, _) in gltf.named_animations.iter().filter(|(_, h)| *h == clip) { clips.insert(name.to_string(), pair); }
        }
        // Another system may steer it already.
        commands.entity(player).insert((AnimationPlayer::default(), AnimationGraphHandle(graphs.add(graph)))).remove::<AnimationTransitions>();
        commands.entity(e).insert(Rig { player, clips, bone: bone.into(), base: default(), upper: default(), once: None, cycle: 0.0 });
    }
}

/// What a figure does, as the arrows see it.
struct Now<'a> { speed: f32, air: bool, crouched: bool, heard: &'a [String], values: &'a Values, over: bool, age: f32 }
fn met(node: &Node, now: &Now) -> bool {
    match node.kind.as_str() {
        "On signal" => now.heard.iter().any(|h| h == node.get(SPECS, "Signal")),
        "Moves faster" => now.speed > node.num(SPECS, "Speed"), "Moves slower" => now.speed < node.num(SPECS, "Speed"),
        "In the air" => now.air, "On the ground" => !now.air, "Crouches" => now.crouched, "Stands up" => !now.crouched,
        "At its end" => now.over, "After" => now.age >= node.num(SPECS, "Seconds"), "When so" => now.values.holds(node.get(SPECS, "Rule")),
        _ => false,
    }
}
fn is_state(kind: &str) -> bool { matches!(kind, "Clip" | "Walking" | "Nothing") }
/// Where the arrows lead from here, if all changes on the way are met.
fn next(sheet: &Sheet, from: u32, now: &Now) -> Option<u32> {
    let mut list: Vec<(u32, u32)> = sheet.after(from, 0).map(|w| (w.to, 0)).collect();
    list.reverse();
    while let Some((id, deep)) = list.pop() {
        let Some(node) = sheet.node(id) else { continue };
        if is_state(&node.kind) { return Some(id); }
        if deep < 8 && met(node, now) { let mut more: Vec<_> = sheet.after(id, 0).map(|w| (w.to, deep + 1)).collect(); more.reverse(); list.extend(more); }
    }
    None
}
/// All boxes that can be reached from here.
fn reach(sheet: &Sheet, from: u32) -> HashSet<u32> { let (mut out, mut list) = (HashSet::default(), vec![from]); while let Some(n) = list.pop() { if out.insert(n) { list.extend(sheet.wires.iter().filter(|w| w.from == n).map(|w| w.to)); } } out }

fn change(sheet: &Sheet, start: &str, layer: &mut Layer, now: &Now) {
    let Some(first) = sheet.nodes.iter().find(|n| n.kind == start) else { *layer = default(); return };
    let kept = sheet.node(layer.state).is_some_and(|n| is_state(&n.kind));
    let to = if !kept { next(sheet, first.id, now) } else {
        next(sheet, layer.state, now).or_else(|| {
            let own = reach(sheet, first.id);
            // "From anything" belongs to the half that its arrows lead into.
            sheet.nodes.iter().filter(|n| n.kind == "From anything").find_map(|n| next(sheet, n.id, now)).filter(|s| *s != layer.state && (own.contains(s) || start == "Start" && !sheet.nodes.iter().filter(|n| n.kind == "Upper half").any(|u| reach(sheet, u.id).contains(s))))
        })
    };
    if let Some(to) = to && (to != layer.state || kept) {
        layer.blend = if kept { sheet.node(to).map_or(0.2, |n| n.num(SPECS, "Blend in")) } else { 0.0 };
        (layer.state, layer.age) = (to, 0.0);
    }
}

fn animate(world: &mut World, mut reader: Local<bevy::ecs::message::MessageCursor<Signal>>) {
    let heard: Vec<String> = reader.read(world.resource::<Messages<Signal>>()).map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let all: Vec<Entity> = world.query_filtered::<Entity, (With<Animator>, With<Rig>)>().iter(world).collect();
    if all.is_empty() { return; }
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let dt = if edit { world.resource::<Time<bevy::time::Real>>().delta_secs() } else { world.resource::<Time>().delta_secs() };
    let values = Values::new(world);
    for e in all {
        let (Some(animator), Some(mut rig)) = (world.get::<Animator>(e).cloned(), world.entity_mut(e).take::<Rig>()) else { continue };
        let sheet = &animator.sheet;
        let gait = world.get::<Gait>(e);
        let (speed, air, crouched) = gait.map_or((0.0, false, false), |g| (g.velocity.with_y(0.0).length(), !g.grounded, g.crouched));
        let length = |rig: &Rig, id: u32| sheet.node(id).filter(|n| n.kind == "Clip").and_then(|n| Some(rig.clips.get(n.get(SPECS, "Clip"))?.2 / n.num(SPECS, "Speed").max(0.01))).unwrap_or(0.0);
        let mut sent = Vec::new();
        // (clip, share, speed, again)
        let mut plans: [Vec<(String, f32, f32, bool)>; 2] = default();
        for half in 0..2 {
            let state = [&rig.base, &rig.upper][half].state;
            let end = length(&rig, state);
            let layer = if half == 0 { &mut rig.base } else { &mut rig.upper };
            layer.age += dt;
            // The next clip begins while the last one still ends.
            let now = Now { speed, air, crouched, heard: &heard, values: &values, over: end > 0.0 && layer.age >= (end - 0.12).max(end * 0.5), age: layer.age };
            change(sheet, ["Start", "Upper half"][half], layer, &now);
            let Some(node) = sheet.node(layer.state) else { continue };
            match node.kind.as_str() {
                "Clip" => plans[half].push((node.get(SPECS, "Clip").into(), 1.0, node.num(SPECS, "Speed"), node.flag(SPECS, "Again and again"))),
                "Walking" => {
                    let (walk, run) = (node.num(SPECS, "Walk is made for").max(0.1), node.num(SPECS, "Run is made for").max(0.2));
                    let name = |f: &str| node.get(SPECS, f).to_string();
                    let has = |f: &str| rig.clips.contains_key(node.get(SPECS, f));
                    let s = speed / walk;
                    let going = (s / 0.6).clamp(0.0, 1.0);
                    let fast = if has("Running") && run > walk { ((speed - walk) / (run - walk)).clamp(0.0, 1.0) } else { 0.0 };
                    let fast = if has("Walking") { fast } else { 1.0 };
                    // Both keep step: one round of either takes the same time.
                    let long = |f: &str| rig.clips.get(node.get(SPECS, f)).map_or(1.0, |c| c.2.max(0.05));
                    let (stride_walk, stride_run) = (walk * long("Walking"), run * long("Running"));
                    let round = speed.max(0.05) / (stride_walk + (stride_run - stride_walk) * fast).max(0.05);
                    plans[half].push((name("Standing"), 1.0 - going, 1.0, true));
                    plans[half].push((name("Walking"), going * (1.0 - fast), round * long("Walking"), true));
                    plans[half].push((name("Running"), going * fast, round * long("Running"), true));
                }
                _ => {}
            }
        }
        if let Some((clip, looped, age)) = &mut rig.once {
            *age += dt;
            let over = !rig.clips.contains_key(clip.as_str()) || !*looped && *age > rig.clips[clip.as_str()].2 - 0.15;
            if over { rig.once = None; } else { let half = !rig.bone.is_empty() as usize; plans[half] = vec![(clip.clone(), 1.0, 1.0, *looped)]; if half == 0 { rig.base.blend = 0.15; } else { rig.upper.blend = 0.15; } }
        }
        let moments: Vec<&Node> = sheet.nodes.iter().filter(|n| n.kind == "At a moment").collect();
        if let Some(mut player) = world.get_mut::<AnimationPlayer>(rig.player) {
            rig.cycle += dt;
            for half in 0..2 {
                let layer = if half == 0 { &mut rig.base } else { &mut rig.upper };
                let step = if layer.blend > 0.0 { dt / layer.blend } else { 1.0 };
                let mut wanted: HashMap<&str, (f32, f32, bool)> = default();
                for (clip, share, speed, again) in &plans[half] { let w = wanted.entry(clip.as_str()).or_insert((0.0, *speed, *again)); w.0 += share; }
                let names: HashSet<String> = layer.weights.keys().cloned().chain(wanted.keys().map(|k| k.to_string())).collect();
                for name in names {
                    let Some(&(base, upper, _)) = rig.clips.get(name.as_str()) else { continue };
                    let node = if half == 0 { base } else { upper };
                    let want = wanted.get(name.as_str()).copied();
                    let w = layer.weights.entry(name.clone()).or_insert(0.0);
                    let goal = want.map_or(0.0, |w| w.0);
                    let old = *w;
                    *w = if (goal - *w).abs() <= step { goal } else { *w + step * (goal - *w).signum() };
                    if *w <= 0.0 && goal <= 0.0 { player.stop(node); layer.weights.remove(&name); continue; }
                    // The upper half counts so much more than the legs that these are not seen there.
                    let share = if half == 0 { w.max(1e-4) } else { let s = w.min(0.999); s / (1.0 - s) };
                    let fresh = player.animation(node).is_none() || old <= 0.0 && want.is_some_and(|w| !w.2) || want.is_some_and(|w| !w.2) && layer.age == 0.0;
                    let active = if fresh { player.start(node) } else { player.play(node) };
                    active.set_weight(share);
                    if let Some((_, speed, again)) = want { active.set_speed(speed).set_repeat(if again { RepeatAnimation::Forever } else { RepeatAnimation::Never }); }
                    if goal < 0.4 || edit { continue; }
                    // The clip has moved on since the last frame.
                    let (last, at) = (active.last_seek_time().unwrap_or(0.0), active.seek_time());
                    for m in moments.iter().filter(|m| m.get(SPECS, "Clip") == name) {
                        let t = m.num(SPECS, "Second");
                        if last < at && t > last && t <= at || last > at && (t > last || t <= at) { sent.push((m.get(SPECS, "Signal").to_string(), m.get(SPECS, "Sound").to_string(), m.num(SPECS, "Loudness"))); }
                    }
                }
            }
        }
        for (signal, file, volume) in sent {
            if !signal.is_empty() { world.write_message(Signal { name: signal, from: Some(e), by: Some(e) }); }
            if !file.is_empty() {
                let at = world.get::<GlobalTransform>(e).map_or(Vec3::ZERO, |t| t.translation());
                let _ = world.run_system_cached_with(|In((s, at)): In<(Sound, Vec3)>, mut sounds: crate::sound::Sounds| { sounds.play(&s, at, None); }, (Sound { file, volume, ..default() }, at));
            }
        }
        world.entity_mut(e).insert(rig);
    }
    world.flush();
}

/// A changed model or a stopped game begins anew.
fn again(mut commands: Commands, changed: Query<Entity, (Changed<Placed>, With<Rig>)>) { for e in &changed { commands.entity(e).try_remove::<Rig>(); } }
fn reset(mut rigs: Query<&mut Rig>) { for mut r in &mut rigs { (r.base.state, r.upper.state, r.once) = (0, 0, None); } }

/// What is wrong with it, for the editor.
pub fn problem(sheet: &Sheet) -> Option<String> {
    if sheet.nodes.is_empty() { return None; }
    if !sheet.nodes.iter().any(|n| n.kind == "Start") { return Some("Add a Start, and draw a wire from it to a clip".into()); }
    None
}
pub fn walker() -> Sheet {
    let mut s = Sheet::default();
    let a = s.with(SPECS, "Start", (0.0, 0.0), &[]);
    let b = s.with(SPECS, "Walking", (250.0, 0.0), &[]);
    s.join(a, 0, b, 0);
    s
}
pub const STARTERS: [(&str, fn() -> Sheet); 3] = [
    ("Stand, walk and run", walker),
    ("Walk and jump", || {
        let mut s = walker();
        let (air, jump) = (s.with(SPECS, "In the air", (540.0, 0.0), &[]), s.with(SPECS, "Clip", (790.0, 0.0), &[("Clip", "Jump"), ("Again and again", "no"), ("Blend in", "0.1")]));
        let land = s.with(SPECS, "On the ground", (540.0, 120.0), &[]);
        s.join(2, 0, air, 0); s.join(air, 0, jump, 0); s.join(jump, 0, land, 0); s.join(land, 0, 2, 0);
        s
    }),
    ("Wave while walking", || {
        let mut s = walker();
        let (up, rest) = (s.with(SPECS, "Upper half", (0.0, 260.0), &[]), s.with(SPECS, "Nothing", (250.0, 260.0), &[]));
        let (go, wave) = (s.with(SPECS, "On signal", (500.0, 260.0), &[("Signal", "wave")]), s.with(SPECS, "Clip", (750.0, 260.0), &[("Clip", "Wave"), ("Again and again", "no")]));
        let end = s.with(SPECS, "At its end", (500.0, 400.0), &[]);
        s.join(up, 0, rest, 0); s.join(rest, 0, go, 0); s.join(go, 0, wave, 0); s.join(wave, 0, end, 0); s.join(end, 0, rest, 0);
        s
    }),
];

pub(crate) struct StatesPlugin;
impl Plugin for StatesPlugin {
    fn build(&self, app: &mut App) {
        // Also while editing, to see it.
        app.init_resource::<Asked>().game_component::<Animator>().add_systems(Update, (again, find, animate).chain().after(crate::KitSystems::React)).add_systems(OnExit(Mode::Play), reset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrows_need_all_changes_on_their_way() {
        let mut app = App::new();
        app.init_resource::<Settings>().init_resource::<Level>();
        let values = Values::new(app.world_mut());
        let s = STARTERS[1].1();
        let now = |air, over| Now { speed: 0.0, air, crouched: false, heard: &[], values: &values, over, age: 1.0 };
        let mut l = Layer::default();
        change(&s, "Start", &mut l, &now(false, false));
        assert_eq!(l.state, 2, "it begins with what follows the start");
        change(&s, "Start", &mut l, &now(false, false));
        assert_eq!(l.state, 2);
        change(&s, "Start", &mut l, &now(true, false));
        assert_eq!(s.node(l.state).unwrap().kind, "Clip");
        change(&s, "Start", &mut l, &now(false, false));
        assert_eq!(l.state, 2);
    }
}
