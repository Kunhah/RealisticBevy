//! What happens in a level, drawn as boxes and wires: "when the player comes near, if there are 10 coins, wait a second
//! and open the gate". A `Script` belongs to an object, which its boxes mean when they name no other.
use crate::{KitSystems, flat::walk::Hero, input::Controls, logic::{Attach, Health, Signal}, npc::{Npc, Route}, player::Player, save::Vars, screen::Values, boxes::Flat, sheet::{Edit, Field, Node, Sheet, Spec, Wire, chance, find, maths}, sound::{Sound, Sounds}, timeline::{Director, Ease, Tint, Veiled, by_name, say}, walker::{Gait, Walker}};
use avian3d::prelude::{ColliderDisabled, LinearVelocity, RigidBodyDisabled};
use bevy::{platform::collections::{HashMap, HashSet}, prelude::*};
use serde::{Deserialize, Serialize};
use stillwood::{EditorPresent, level, prelude::*};

#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Script { pub sheet: Sheet }

const fn f(name: &'static str, edit: Edit, start: &'static str) -> Field { Field { name, edit, start } }
const fn n(name: &'static str, min: f32, max: f32, start: &'static str) -> Field { Field { name, edit: Edit::Number { min, max }, start } }
const fn on(start: &'static str) -> Field { f("Object", Edit::Object, start) }
macro_rules! specs { ($($group:literal $name:literal $help:literal [$($i:literal),*] [$($o:literal),*] [$($field:expr),*];)*) => { &[$(Spec { name: $name, group: $group, help: $help, inputs: &[$($i),*], outputs: &[$($o),*], fields: &[$($field),*] }),*] } }
pub(crate) use specs;

pub const GROUPS: [&str; 7] = ["When", "Flow", "Objects", "People", "Show", "Game", "Own"];
pub const SPECS: &[Spec] = specs![
    "When" "Game begins" "Once, as soon as the level runs" [] ["Then"] [];
    "When" "Signal" "Something sent this signal: a button, a zone, another script" [] ["Then"] [f("Signal", Edit::Signal, "")];
    "When" "Every" "Again and again" [] ["Then"] [n("Seconds", 0.05, 60.0, "2")];
    "When" "Becomes so" "Once each time this becomes true, such as coins >= 10" [] ["Yes", "No longer"] [f("Rule", Edit::Rule, "coins >= 10")];
    "When" "Comes near" "Someone gets this close to the object" [] ["Near", "Away"] [f("Who", Edit::Object, "player"), f("To", Edit::Object, ""), n("Metres", 0.2, 50.0, "3")];
    "When" "Button" "The player presses it. The names are those of the controls" [] ["Then"] [f("Button", Edit::Button, "use")];
    "When" "Loses health" "Each time the object is hurt" [] ["Hurt", "Dead"] [on("")];
    "When" "Is gone" "The object was destroyed or removed" [] ["Then"] [on("")];
    "Flow" "If" "Goes one way or the other" ["In"] ["Yes", "No"] [f("Rule", Edit::Rule, "coins >= 10")];
    "Flow" "Wait" "" ["In"] ["Then"] [n("Seconds", 0.0, 60.0, "1")];
    "Flow" "Repeat" "So many times, with a pause between" ["In"] ["Each time", "After"] [n("Times", 1.0, 50.0, "3"), n("Pause", 0.0, 10.0, "0.5")];
    "Flow" "In turn" "The first time the first way, then the second and so on" ["In"] ["1", "2", "3", "4"] [n("Ways", 2.0, 4.0, "2")];
    "Flow" "By chance" "Which way it goes is a matter of luck" ["In"] ["Lucky", "Else"] [n("Percent", 0.0, 100.0, "50")];
    "Flow" "Once" "Lets only the first through" ["In", "Again"] ["Then"] [];
    "Flow" "All of" "Goes on when each of its inputs has been reached" ["A", "B", "C"] ["Then"] [n("Inputs", 2.0, 3.0, "2")];
    "Flow" "Not too often" "Lets nothing through for a while after each time" ["In"] ["Then"] [n("Seconds", 0.05, 60.0, "1")];
    "Objects" "Show or hide" "Hidden things are not solid" ["In"] ["Then"] [on(""), f("Do", Edit::Choice(&["show", "hide", "change"]), "change")];
    "Objects" "Move" "By so many metres, from where it is" ["In"] ["Then", "There"] [on(""), n("X", -50.0, 50.0, "0"), n("Y", -50.0, 50.0, "2"), n("Z", -50.0, 50.0, "0"), n("Seconds", 0.0, 30.0, "1")];
    "Objects" "Turn" "By so many degrees" ["In"] ["Then", "There"] [on(""), n("X", -360.0, 360.0, "0"), n("Y", -360.0, 360.0, "90"), n("Z", -360.0, 360.0, "0"), n("Seconds", 0.0, 30.0, "1")];
    "Objects" "Grow" "To so many times its size" ["In"] ["Then", "There"] [on(""), n("Times", 0.01, 10.0, "1.5"), n("Seconds", 0.0, 30.0, "0.5")];
    "Objects" "Put at" "At once to the place of another object" ["In"] ["Then"] [on("player"), f("Place of", Edit::Object, "")];
    "Objects" "Fly to" "To the place of another object" ["In"] ["Then", "There"] [on(""), f("Place of", Edit::Object, "player"), n("Seconds", 0.0, 30.0, "1")];
    "Objects" "Push" "Loose things and people get this speed" ["In"] ["Then"] [on(""), n("X", -30.0, 30.0, "0"), n("Y", -30.0, 30.0, "6"), n("Z", -30.0, 30.0, "0")];
    "Objects" "Color" "Of a block, picture or lamp" ["In"] ["Then"] [on(""), f("Color", Edit::Color, "#ff5533ff")];
    "Objects" "Create" "A new one at the place of the object" ["In"] ["Then"] [f("Prefab", Edit::Prefab, ""), f("Place of", Edit::Object, "")];
    "Objects" "Remove" "For good" ["In"] ["Then"] [on("")];
    "Objects" "Break" "Into pieces. The object needs to be Breakable" ["In"] ["Then"] [on("")];
    "Objects" "Hold on to" "Moves along with the other from now on. Without another it lets go" ["In"] ["Then"] [on(""), f("To", Edit::Object, "player")];
    "People" "Walk to" "A person finds the way by themselves" ["In"] ["Then", "There"] [on(""), f("Place of", Edit::Object, "player"), f("Run", Edit::Flag, "no")];
    "People" "Follow the player" "Or stop following" ["In"] ["Then"] [on(""), f("Follow", Edit::Flag, "yes")];
    "People" "Hurt or heal" "Below 0 hurts, above 0 heals" ["In"] ["Then"] [on("player"), n("Points", -100.0, 100.0, "-10")];
    "People" "Play animation" "Of a model, by the name of the clip" ["In"] ["Then"] [on(""), f("Clip", Edit::Clip, ""), f("Again and again", Edit::Flag, "no")];
    "People" "Give" "Into the bag of the player" ["In"] ["Then"] [f("Item", Edit::Item, "coins"), n("Count", 1.0, 100.0, "1")];
    "People" "Take" "Out of the bag, if there are so many" ["In"] ["Taken", "Not enough"] [f("Item", Edit::Item, "coins"), n("Count", 1.0, 100.0, "1")];
    "People" "Talk" "Begins the Talk of someone" ["In"] ["Then"] [on("")];
    "People" "Alarm" "An enemy knows where the player is, or forgets it" ["In"] ["Then"] [on(""), f("Do", Edit::Choice(&["alarm", "calm"]), "alarm")];
    "People" "Feel" "Shows on the face. 0 seconds is from now on" ["In"] ["Then"] [on(""), f("Feels", Edit::Choice(&["calm", "happy", "sad", "angry", "afraid", "surprised", "hurt", "asleep"]), "happy"), n("Seconds", 0.0, 60.0, "0")];
    "Show" "Words" "At the bottom of the screen. {coins} shows a number" ["In"] ["Then"] [f("Text", Edit::Text, "Hello"), n("Seconds", 0.5, 20.0, "4")];
    "Show" "Screen" "Opens or closes one that was made here" ["In"] ["Then"] [f("Screen", Edit::Screen, ""), f("Do", Edit::Choice(&["open", "close"]), "open")];
    "Show" "Sound" "" ["In"] ["Then"] [f("Sound", Edit::Sound, ""), n("Loudness", 0.0, 2.0, "1")];
    "Show" "Camera" "See the game from a Viewpoint, or as always again" ["In"] ["Then"] [f("From", Edit::Object, "")];
    "Show" "Effect" "Plays the Effect of an object, at the place of another" ["In"] ["Then"] [on(""), f("Place of", Edit::Object, "")];
    "Show" "Shake" "The whole picture" ["In"] ["Then"] [n("Metres", 0.0, 1.0, "0.1"), n("Seconds", 0.05, 5.0, "0.5")];
    "Show" "Slow motion" "1 is as always" ["In"] ["Then"] [n("Speed", 0.05, 3.0, "0.3"), n("Seconds", 0.1, 20.0, "2")];
    "Game" "Send signal" "To everything that listens for it" ["In"] ["Then"] [f("Signal", Edit::Signal, "")];
    "Game" "Set number" "Sums and other numbers are allowed: coins * 2 + 1" ["In"] ["Then"] [f("Number", Edit::Count, "coins"), f("Do", Edit::Choice(&["add", "set to"]), "add"), n("Value", -100.0, 100.0, "1")];
    "Game" "Remember text" "Under this name" ["In"] ["Then"] [f("Name", Edit::Count, "quest"), f("Text", Edit::Text, "started")];
    "Game" "Quest" "Begins it, goes on to its next step, or ends it" ["In"] ["Then"] [f("Quest", Edit::Quest, ""), f("Do", Edit::Choice(&["begin", "next step", "done", "failed"]), "begin")];
    "Game" "Go to level" "" ["In"] [] [f("Level", Edit::Level, "")];
    "Game" "Save the game" "" ["In"] ["Then"] [f("Name", Edit::Text, "auto")];
    "Game" "Load the game" "" ["In"] [] [f("Name", Edit::Text, "auto")];
    "Own" "Own box" "Made of several boxes. Double-click shows them. A, B and C go where {A}, {B} and {C} stand inside" ["In"] ["1", "2", "3", "4"] [f("Box", Edit::Own, ""), n("Ways", 1.0, 4.0, "1"), f("A", Edit::Text, ""), f("B", Edit::Text, ""), f("C", Edit::Text, "")];
    "Own" "Begins here" "Only inside of an own box: where the wire into it goes on" [] ["Then"] [];
    "Own" "Ends here" "Only inside of an own box: goes on from it, by this way" ["In"] [] [n("Way", 1.0, 4.0, "1")];
];

/// What a script remembers while the game runs. Part of saved games.
#[derive(Component, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Memory {
    begun: bool,
    waiting: Vec<Waiting>,
    /// Numbers that boxes keep: how often, since when, and whether it was so.
    counts: std::collections::BTreeMap<u32, f32>,
    #[serde(skip)]
    motions: Vec<Motion>,
    /// Wires that were used, and how many seconds ago, for the editor.
    #[serde(skip)]
    pub lit: Vec<(Wire, f32)>,
    /// Where it goes on after a stop.
    #[serde(skip)]
    held: Vec<(Wire, Option<Entity>)>,
    /// With what own boxes are made of.
    #[serde(skip)]
    flat: Option<std::sync::Arc<Flat>>,
}
impl Memory {
    /// Boxes on the desk that wait, or move something, and for how many more seconds.
    pub fn waits(&self) -> Vec<(u32, f32)> {
        let top = |n: u32| self.flat.as_ref().map_or(n, |f| f.top(n));
        self.waiting.iter().map(|w| (top(w.node), w.left.max(0.0))).chain(self.motions.iter().map(|m| (top(m.node), (m.seconds - m.at).max(0.0)))).collect()
    }
}

/// For finding mistakes: the game stands still when a script reaches a box. Only the editor sets this.
#[derive(Resource, Default)]
pub struct Debug {
    /// Objects and their boxes to stop at.
    pub stops: HashSet<(Entity, u32)>,
    /// Where the game stands now. The box has not done anything yet.
    pub at: Option<(Entity, u32)>,
    step: bool,
    go: bool,
    /// Signals that came meanwhile.
    heard: Vec<(String, Option<Entity>)>,
}
impl Debug {
    pub fn toggle(&mut self, e: Entity, node: u32) { if !self.stops.remove(&(e, node)) { self.stops.insert((e, node)); } }
    /// To the next stop, or only to the next box.
    pub fn go_on(&mut self, step: bool) { if self.at.is_some() { (self.go, self.step) = (true, step); } }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Waiting { node: u32, out: u32, left: f32, /** More rounds of `Repeat`. */ rounds: u32, #[serde(skip)] by: Option<Entity> }
#[derive(Clone, Debug)]
struct Motion { node: u32, e: Entity, from: Transform, to: Goal, at: f32, seconds: f32, by: Option<Entity> }
#[derive(Clone, Debug)]
enum Goal { Pose(Transform), /** Ends where the other is by then. */ Other(Entity), /** On foot. */ Walk(Entity, bool) }

/// Replaces `{coins}` and the like.
pub fn fill(world: &mut World, text: &str) -> String { if text.contains('{') { Values::new(world).fill(text) } else { text.into() } }

struct Run<'a> { me: Entity, flat: &'a Flat, sheet: &'a Sheet, memory: Memory, names: HashMap<String, Entity>, values: Option<Values>, seed: u32, steps: u32 }

impl Run<'_> {
    fn values(&mut self, world: &mut World) -> &Values { self.values.get_or_insert_with(|| Values::new(world)) }
    fn num(&mut self, world: &mut World, node: &Node, field: &str) -> f32 {
        let text = node.get(SPECS, field);
        if let Ok(v) = text.trim().parse() { return v; }
        self.seed = self.seed.wrapping_add(1);
        let random = chance(self.seed, node.id, 5);
        maths(text, self.values(world), random).unwrap_or(0.0)
    }
    fn who(&self, world: &mut World, name: &str, by: Option<Entity>) -> Option<Entity> {
        match name {
            "" => Some(self.me),
            "player" => world.query_filtered::<Entity, Or<(With<Player>, With<Hero>)>>().iter(world).next(),
            "who caused it" => by,
            other => self.names.get(other).copied(),
        }.filter(|e| world.get_entity(*e).is_ok())
    }
    /// Follow the wires from an output.
    fn go(&mut self, world: &mut World, node: u32, out: u32, by: Option<Entity>) {
        let mut list: Vec<(Wire, Option<Entity>)> = self.sheet.after(node, out).map(|w| (w, by)).collect();
        // One that starts by itself has no wire to stop at.
        let own = self.flat.top(node);
        if !self.halted(world) && own == node && self.sheet.node(node).and_then(|n| find(SPECS, &n.kind)).is_some_and(|s| s.inputs.is_empty()) && world.get_resource::<Debug>().is_some_and(|d| d.stops.contains(&(self.me, node))) { self.halt(world, node); }
        list.reverse();
        self.follow(world, list, None);
    }
    fn halted(&self, world: &World) -> bool { world.get_resource::<Debug>().is_some_and(|d| d.at.is_some()) }
    fn halt(&mut self, world: &mut World, node: u32) {
        let mut d = world.resource_mut::<Debug>();
        (d.at, d.step) = (Some((self.me, node)), false);
        world.resource_mut::<Time<Virtual>>().pause();
    }
    /// The last wire first. `free` is the box to go on from after a stop.
    fn follow(&mut self, world: &mut World, mut list: Vec<(Wire, Option<Entity>)>, mut free: Option<u32>) {
        while let Some((wire, by)) = list.pop() {
            if self.halted(world) { self.memory.held.push((wire, by)); continue; }
            let top = self.flat.top(wire.to);
            if self.flat.arrives(wire) && free.take() != Some(top) && world.get_resource::<Debug>().is_some_and(|d| d.step || d.stops.contains(&(self.me, top))) { self.halt(world, top); self.memory.held.push((wire, by)); continue; }
            self.steps += 1;
            // Wires that run in a circle without waiting would never end.
            if self.steps > 2000 { if self.steps == 2001 { warn!("a script runs in a circle; put a Wait into it"); } return; }
            if self.flat.arrives(wire) || self.flat.desk_wire(wire) != wire { let w = self.flat.desk_wire(wire); match self.memory.lit.iter_mut().find(|l| l.0 == w) { Some(l) => l.1 = 0.0, None => self.memory.lit.push((w, 0.0)) } }
            let sheet = self.sheet;
            let Some(node) = sheet.node(wire.to) else { continue };
            for out in self.step(world, node, wire.into, by) { let mut next: Vec<_> = sheet.after(node.id, out).map(|w| (w, by)).collect(); next.reverse(); list.extend(next); }
        }
    }
    /// Do what a box says. Returns the outputs to go on from.
    fn step(&mut self, world: &mut World, node: &Node, into: u32, by: Option<Entity>) -> Vec<u32> {
        let get = |field: &str| node.get(SPECS, field);
        let count = |m: &mut Memory| *m.counts.entry(node.id).or_insert(0.0);
        let object = |s: &Self, w: &mut World, field: &str| s.who(w, get(field), by);
        match node.kind.as_str() {
            "If" => { let yes = self.values(world).holds(get("Rule")); return vec![!yes as u32]; }
            "Wait" => { let left = self.num(world, node, "Seconds"); if left > 0.0 { self.memory.waiting.push(Waiting { node: node.id, out: 0, left, rounds: 0, by }); return vec![]; } }
            "Repeat" => {
                let (times, left) = (self.num(world, node, "Times").clamp(1.0, 1000.0) as u32, self.num(world, node, "Pause").max(0.0));
                self.memory.waiting.push(Waiting { node: node.id, out: if times > 1 { 0 } else { 1 }, left, rounds: times.saturating_sub(1), by });
            }
            "In turn" => { let ways = self.num(world, node, "Ways").clamp(2.0, 4.0) as u32; let c = count(&mut self.memory) as u32; self.memory.counts.insert(node.id, ((c + 1) % ways) as f32); return vec![c % ways]; }
            "By chance" => { self.seed = self.seed.wrapping_add(1); let luck = chance(self.seed, node.id, 9) * 100.0 < self.num(world, node, "Percent"); return vec![!luck as u32]; }
            "Once" => { if into == 1 { self.memory.counts.remove(&node.id); return vec![]; } if self.memory.counts.insert(node.id, 1.0).is_some() { return vec![]; } }
            "All of" => {
                let all = (1u32 << self.num(world, node, "Inputs").clamp(2.0, 3.0) as u32) - 1;
                let have = count(&mut self.memory) as u32 | 1 << into;
                let done = have & all == all;
                self.memory.counts.insert(node.id, if done { 0.0 } else { have as f32 });
                if !done { return vec![]; }
            }
            // The count is what is still to wait.
            "Not too often" => { if count(&mut self.memory) > 0.0 { return vec![]; } let s = self.num(world, node, "Seconds"); self.memory.counts.insert(node.id, s); }
            "Show or hide" => if let Some(e) = object(self, world, "Object") {
                let hidden = world.get::<Visibility>(e) == Some(&Visibility::Hidden);
                let show = match get("Do") { "show" => true, "hide" => false, _ => hidden };
                let mut e = world.entity_mut(e);
                e.insert((if show { Visibility::Inherited } else { Visibility::Hidden }, Veiled));
                if show { e.remove::<(RigidBodyDisabled, ColliderDisabled)>(); } else { e.insert((RigidBodyDisabled, ColliderDisabled)); }
            },
            "Move" | "Turn" | "Grow" | "Fly to" | "Walk to" => {
                let Some(e) = object(self, world, "Object") else { return vec![0] };
                let Some(from) = world.get::<Transform>(e).copied() else { return vec![0] };
                // Two orders at once add up, seen from where the first one ends.
                let base = self.memory.motions.iter().rev().find_map(|m| match m.to { Goal::Pose(p) if m.e == e => Some(p), _ => None }).unwrap_or(from);
                let v = if matches!(node.kind.as_str(), "Move" | "Turn") { Vec3::new(self.num(world, node, "X"), self.num(world, node, "Y"), self.num(world, node, "Z")) } else { Vec3::ZERO };
                let to = match node.kind.as_str() {
                    "Move" => Goal::Pose(Transform { translation: base.translation + v, ..base }),
                    "Turn" => { let r = v * (std::f32::consts::PI / 180.0); Goal::Pose(Transform { rotation: base.rotation * Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z), ..base }) }
                    "Grow" => { let s = self.num(world, node, "Times").max(0.001); Goal::Pose(Transform { scale: Vec3::splat(s), ..base }) }
                    kind => { let Some(other) = object(self, world, "Place of") else { return vec![0] }; if kind == "Walk to" { Goal::Walk(other, get("Run") == "yes") } else { Goal::Other(other) } }
                };
                let seconds = if matches!(to, Goal::Walk(..)) { 60.0 } else { self.num(world, node, "Seconds").max(0.0) };
                self.memory.motions.retain(|m| m.e != e);
                self.memory.motions.push(Motion { node: node.id, e, from, to, at: 0.0, seconds, by });
            }
            "Put at" => if let (Some(e), Some(to)) = (object(self, world, "Object"), object(self, world, "Place of")) && let Some(place) = world.get::<GlobalTransform>(to).map(|t| t.compute_transform()) { put_person(world, e, place); },
            "Push" => if let Some(e) = object(self, world, "Object") {
                let v = Vec3::new(self.num(world, node, "X"), self.num(world, node, "Y"), self.num(world, node, "Z"));
                if let Some(mut g) = world.get_mut::<Gait>(e) { g.push(v); }
                else if let Some(mut s) = world.get_mut::<crate::flat::walk::Stride>(e) { s.velocity = v.xy(); }
                else if let Some(mut s) = world.get_mut::<LinearVelocity>(e) { s.0 += v; }
            },
            "Color" => if let Some(e) = object(self, world, "Object") { world.entity_mut(e).insert(Tint(node.color(SPECS, "Color"))); },
            "Create" => if let Some(at) = object(self, world, "Place of").and_then(|e| world.get::<GlobalTransform>(e)).map(|t| t.compute_transform()) {
                let file = world.resource::<stillwood::Engine>().assets.join("prefabs").join(format!("{}.ron", get("Prefab")));
                match std::fs::read_to_string(&file).map_err(|e| e.to_string()).and_then(|t| level::add_text(world, &t, at.translation, at.rotation)) {
                    Ok(new) => { crate::logic::rename_copies(world, &new); self.names = by_name(world); }
                    Err(e) => warn!("could not create '{}': {e}", get("Prefab")),
                }
            },
            "Remove" => if let Some(e) = object(self, world, "Object") && world.get::<Player>(e).is_none() { world.despawn(e); },
            "Hold on to" => if let Some(e) = object(self, world, "Object") {
                let to = object(self, world, "To").filter(|t| *t != e);
                let mut o = world.entity_mut(e);
                o.remove::<(Attach, crate::logic::Offset)>();
                if let Some(to) = to { crate::logic::hold(world, e, to); }
            },
            "Follow the player" => if let Some(e) = object(self, world, "Object") && let Some(mut n) = world.get_mut::<Npc>(e) { n.follow = get("Follow") == "yes"; },
            "Hurt or heal" => if let Some(e) = object(self, world, "Object") { let by = self.num(world, node, "Points"); if let Some(mut h) = world.get_mut::<Health>(e) { h.points = (h.points + by).min(h.most); } },
            "Play animation" => if let Some(e) = object(self, world, "Object") { crate::states::act(world, e, get("Clip"), get("Again and again") == "yes"); },
            "Give" => { let c = self.num(world, node, "Count").max(1.0) as u32; crate::items::give(world, get("Item"), c); self.values = None; }
            "Take" => { let c = self.num(world, node, "Count").max(1.0) as u32; let got = crate::items::take(world, get("Item"), c); self.values = None; return vec![!got as u32]; }
            "Talk" => if let Some(e) = object(self, world, "Object") { crate::talk::begin(world, e); },
            "Alarm" => if let Some(e) = object(self, world, "Object") { let to = self.who(world, "player", None); crate::foe::alert(world, e, to.filter(|_| get("Do") == "alarm")); },
            "Feel" => if let Some(e) = object(self, world, "Object") {
                let s = self.num(world, node, "Seconds");
                let feeling = crate::face::Feeling::named(get("Feels")).unwrap_or_default();
                if s > 0.0 { world.entity_mut(e).insert(crate::face::Shows { feeling, left: s }); } else { let mut e = world.entity_mut(e); let old = e.get::<crate::face::Face>().cloned().unwrap_or_default(); e.insert(crate::face::Face { feeling, ..old }).remove::<crate::face::Shows>(); }
            },
            "Quest" => { crate::talk::quest(world, get("Quest"), get("Do")); self.values = None; }
            "Words" => { let s = self.num(world, node, "Seconds"); say(world, get("Text"), s); }
            "Screen" => if get("Do") == "close" { crate::screen::close(world, get("Screen")); } else if let Err(e) = crate::screen::open(world, get("Screen")) { warn!("{e}"); },
            "Sound" => {
                let (file, volume, place) = (get("Sound").to_string(), self.num(world, node, "Loudness"), world.get::<GlobalTransform>(self.me).map_or(Vec3::ZERO, |t| t.translation()));
                if !file.is_empty() { let _ = world.run_system_cached_with(|In((s, at)): In<(Sound, Vec3)>, mut sounds: Sounds| { sounds.play(&s, at, None); }, (Sound { file, volume, range: 0.0, ..default() }, place)); }
            }
            "Camera" => { let from = get("From"); let e = if from.is_empty() { None } else { self.who(world, from, by) }; world.resource_mut::<Director>().held = e; }
            "Effect" => if let (Some(e), Some(at)) = (object(self, world, "Object"), object(self, world, "Place of")) && let (Some(f), Some(place)) = (world.get::<crate::effects::Effect>(e).cloned(), world.get::<GlobalTransform>(at).map(|t| t.compute_transform())) { crate::effects::play(world, &f, place, Some(at)); },
            "Break" => if let Some(e) = object(self, world, "Object") { crate::breaking::smash(world, e, None); },
            "Shake" => { let (m, s) = (self.num(world, node, "Metres"), self.num(world, node, "Seconds")); world.resource_mut::<Director>().shake(m, s); }
            "Slow motion" => { let v = (self.num(world, node, "Speed"), self.num(world, node, "Seconds")); world.resource_mut::<Director>().slow = Some(v); }
            "Send signal" => { world.write_message(Signal { name: get("Signal").into(), from: Some(self.me), by }); }
            "Set number" => {
                let (name, v) = (get("Number").trim().to_string(), self.num(world, node, "Value") as f64);
                let mut vars = world.resource_mut::<Vars>();
                let new = if get("Do") == "add" { vars.number(&name) + v } else { v };
                vars.set(&name, new);
                self.values = None;
            }
            "Remember text" => { let text = fill(world, get("Text")); world.resource_mut::<Vars>().set(get("Name").trim(), text); self.values = None; }
            // The rest happens once this script is put away.
            "Go to level" => { let name = get("Level").to_string(); world.commands().queue(move |w: &mut World| if let Err(e) = crate::save::go_to(w, &name) { error!("{e}"); }); return vec![]; }
            "Save the game" | "Load the game" => {
                let (name, save) = (get("Name").to_string(), node.kind == "Save the game");
                world.commands().queue(move |w: &mut World| if w.contains_resource::<EditorPresent>() { say(w, "Saving works outside of the editor", 3.0); } else if let Err(e) = if save { crate::save::save_game(w, &name).map(|_| ()) } else { crate::save::load_game(w, &name) } { error!("{e}"); });
                if !save { return vec![]; }
            }
            _ => {}
        }
        vec![0]
    }
}

/// People are put down on their feet, everything else as it is.
fn put_person(world: &mut World, e: Entity, place: Transform) {
    let mut o = world.entity_mut(e);
    let Some(mut t) = o.get::<Transform>().copied() else { return };
    if o.contains::<Player>() {
        let (mut p, mut g) = (o.get::<Player>().unwrap().clone(), o.get::<Gait>().cloned().unwrap_or_default());
        p.put(&mut t, &mut g, place);
        o.insert((p, g, t));
        return;
    }
    t.translation = place.translation;
    if !o.contains::<Walker>() && !o.contains::<Hero>() { t.rotation = place.rotation; }
    o.insert(t);
    if let Some(mut g) = o.get_mut::<Gait>() { g.reset(); }
    if let Some(mut v) = o.get_mut::<LinearVelocity>() { v.0 = Vec3::ZERO; }
}

fn run(world: &mut World, mut reader: Local<bevy::ecs::message::MessageCursor<Signal>>, mut seed: Local<u32>) {
    let mut heard: Vec<(String, Option<Entity>)> = reader.read(world.resource::<Messages<Signal>>()).filter(|s| !s.name.is_empty()).map(|s| (s.name.clone(), s.by)).collect();
    let all: Vec<Entity> = world.query_filtered::<Entity, (With<Script>, Without<crate::particles::SeenBy>, Without<crate::boxes::Definition>)>().iter(world).collect();
    if all.is_empty() { return; }
    let mut free = None;
    if let Some(mut d) = world.get_resource_mut::<Debug>() {
        // One that is gone holds up nothing.
        if d.at.is_some_and(|a| !all.contains(&a.0)) { d.go = true; }
        if d.at.is_some() {
            d.heard.append(&mut heard);
            if !d.go { return; }
            (free, d.go, heard) = (d.at.take(), false, std::mem::take(&mut d.heard));
            world.resource_mut::<Time<Virtual>>().unpause();
        }
    }
    let (dt, real) = (world.resource::<Time>().delta_secs(), world.resource::<Time<bevy::time::Real>>().delta_secs());
    let wanted: HashSet<String> = all.iter().filter_map(|e| world.get::<Script>(*e)).flat_map(|s| s.sheet.nodes.iter().filter(|n| n.kind == "Button").map(|n| n.get(SPECS, "Button").to_string())).collect();
    let pressed: Vec<String> = if wanted.is_empty() { vec![] } else { world.run_system_cached_with(|In(list): In<HashSet<String>>, controls: Controls| list.into_iter().filter(|b| controls.just_pressed(b)).collect::<Vec<_>>(), wanted).unwrap_or_default() };
    let mut names = by_name(world);
    let mut values = None;
    for me in all {
        let Some(mut script) = world.get_mut::<Script>(me) else { continue };
        let sheet = std::mem::take(&mut script.bypass_change_detection().sheet);
        let mut memory = world.entity_mut(me).take::<Memory>().unwrap_or_default();
        let flat = memory.flat.get_or_insert_with(|| std::sync::Arc::new(Flat::new(&sheet, world.get_resource().unwrap_or(&default())))).clone();
        *seed = seed.wrapping_add(me.index_u32() | 1);
        let mut run = Run { me, flat: &flat, sheet: &flat.sheet, memory, names, values, seed: *seed, steps: 0 };
        for l in &mut run.memory.lit { l.1 += real; }
        run.memory.lit.retain(|l| l.1 < 1.5);
        let first = !std::mem::replace(&mut run.memory.begun, true);
        let mut held = std::mem::take(&mut run.memory.held);
        held.reverse();
        if !held.is_empty() { run.follow(world, held, free.filter(|f| f.0 == me).map(|f| f.1)); }
        for node in &flat.sheet.nodes {
            let id = node.id;
            match node.kind.as_str() {
                "Game begins" => if first { run.go(world, id, 0, None); },
                "Signal" => { let name = node.get(SPECS, "Signal"); for (_, by) in heard.iter().filter(|h| h.0 == name) { run.go(world, id, 0, *by); } }
                "Button" => if pressed.iter().any(|b| b == node.get(SPECS, "Button")) { let by = run.who(world, "player", None); run.go(world, id, 0, by); },
                "Every" => { let every = run.num(world, node, "Seconds").max(0.02); let c = run.memory.counts.entry(id).or_insert(0.0); *c += dt; if *c >= every { *c %= every; run.go(world, id, 0, None); } }
                "Not too often" => if let Some(c) = run.memory.counts.get_mut(&id) { *c -= dt; },
                "Becomes so" => {
                    let is = run.values(world).holds(node.get(SPECS, "Rule"));
                    let was = run.memory.counts.insert(id, is as u32 as f32).unwrap_or(0.0) > 0.5;
                    if is != was { run.go(world, id, !is as u32, None); }
                }
                "Comes near" => {
                    let (who, to, far) = (run.who(world, node.get(SPECS, "Who"), None), run.who(world, node.get(SPECS, "To"), None), run.num(world, node, "Metres"));
                    let at = |w: &World, e: Option<Entity>| Some(w.get::<GlobalTransform>(e?)?.translation());
                    let is = matches!((at(world, who), at(world, to)), (Some(a), Some(b)) if a.distance(b) < far);
                    let was = run.memory.counts.insert(id, is as u32 as f32).unwrap_or(0.0) > 0.5;
                    if is != was { run.go(world, id, !is as u32, who); }
                }
                "Loses health" => {
                    let e = run.who(world, node.get(SPECS, "Object"), None);
                    let now = e.and_then(|e| world.get::<Health>(e)).map_or(-1.0, |h| h.points);
                    let was = run.memory.counts.insert(id, now).unwrap_or(now);
                    if now < was && was > 0.0 { if now > 0.0 { run.go(world, id, 0, e); } else { run.go(world, id, 1, e); } }
                }
                "Is gone" => {
                    let there = run.who(world, node.get(SPECS, "Object"), None).is_some();
                    let was = run.memory.counts.insert(id, there as u32 as f32).unwrap_or(0.0) > 0.5;
                    if was && !there { run.go(world, id, 0, None); }
                }
                _ => {}
            }
        }
        // What has waited long enough.
        let mut waiting = std::mem::take(&mut run.memory.waiting);
        for w in &mut waiting { w.left -= dt; }
        let (due, still): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|w| w.left <= 0.0);
        run.memory.waiting.extend(still);
        for w in due {
            if w.rounds > 0 && let Some(node) = flat.sheet.node(w.node) { let left = run.num(world, node, "Pause").max(0.0); run.memory.waiting.push(Waiting { out: if w.rounds > 1 { 0 } else { 1 }, left, rounds: w.rounds - 1, ..w }); }
            run.go(world, w.node, w.out, w.by);
        }
        // What is on its way.
        for mut m in std::mem::take(&mut run.memory.motions) {
            if world.get_entity(m.e).is_err() { continue; }
            m.at += dt;
            let t = if m.seconds > 0.0 { (m.at / m.seconds).min(1.0) } else { 1.0 };
            let there = match m.to {
                Goal::Walk(other, fast) => {
                    let (Some(a), Some(b)) = (world.get::<GlobalTransform>(m.e).map(|t| t.translation()), world.get::<GlobalTransform>(other).map(|t| t.translation())) else { continue };
                    let near = a.with_y(0.0).distance(b.with_y(0.0)) < 1.3;
                    let mut route = world.entity_mut(m.e).take::<Route>().unwrap_or_default();
                    (route.goal, route.run) = (if near { None } else { Some(b) }, fast);
                    world.entity_mut(m.e).insert(route);
                    near || t >= 1.0
                }
                Goal::Pose(_) | Goal::Other(_) => {
                    let to = match &m.to { Goal::Pose(p) => *p, Goal::Other(o) => world.get::<GlobalTransform>(*o).map_or(m.from, |t| Transform { translation: t.translation(), ..m.from }), _ => unreachable!() };
                    let s = Ease::Smooth.at(t);
                    crate::timeline::put(world, m.e, Transform { translation: m.from.translation.lerp(to.translation, s), rotation: m.from.rotation.slerp(to.rotation, s), scale: m.from.scale.lerp(to.scale, s) });
                    t >= 1.0
                }
            };
            if there { run.go(world, m.node, 1, m.by); } else if !run.memory.motions.iter().any(|o| o.e == m.e) { run.memory.motions.push(m); }
        }
        *seed = run.seed;
        let (memory, n, v) = (run.memory, run.names, run.values);
        (names, values) = (n, v);
        if let Ok(mut e) = world.get_entity_mut(me) { e.insert(memory); if let Some(mut s) = e.get_mut::<Script>() { s.bypass_change_detection().sheet = sheet; } }
    }
    world.flush();
}

fn reset(mut commands: Commands, debug: Option<ResMut<Debug>>, all: Query<Entity, With<Memory>>, mut shown: Query<(Entity, Option<&mut Visibility>), With<Veiled>>) {
    if let Some(mut d) = debug { *d = Debug { stops: std::mem::take(&mut d.stops), ..default() }; }
    for e in &all { commands.entity(e).try_remove::<Memory>(); }
    for (e, v) in &mut shown { if let Some(mut v) = v { *v = Visibility::Inherited; } commands.entity(e).try_remove::<(Veiled, RigidBodyDisabled, ColliderDisabled)>(); }
}

/// What a script does wrong, for the editor.
pub fn problem(sheet: &Sheet) -> Option<String> {
    let starts = sheet.nodes.iter().any(|n| find(SPECS, &n.kind).is_some_and(|s| s.inputs.is_empty()));
    if !sheet.nodes.is_empty() && !starts { return Some("Nothing starts this. Add a box from \"When\"".into()); }
    if let Some(n) = sheet.nodes.iter().find(|n| n.kind == crate::boxes::OWN && n.get(SPECS, "Box").is_empty()) { return Some(format!("'{}' does not say which", n.kind)); }
    if let Some(n) = sheet.nodes.iter().find(|n| find(SPECS, &n.kind).is_none()) { return Some(format!("This program does not know '{}'", n.kind)); }
    None
}

/// Examples to begin with.
pub const STARTERS: [(&str, fn() -> Sheet); 6] = [
    ("Nothing", Sheet::default),
    ("Door that needs coins", || { let mut s = Sheet::default(); let a = s.with(SPECS, "Comes near", (0.0, 0.0), &[("Metres", "2.5")]); let b = s.with(SPECS, "If", (250.0, 0.0), &[]); let c = s.with(SPECS, "Move", (500.0, -40.0), &[("Y", "2.5")]); let d = s.with(SPECS, "Words", (500.0, 200.0), &[("Text", "You need 10 coins, and have {coins}")]); s.join(a, 0, b, 0); s.join(b, 0, c, 0); s.join(b, 1, d, 0); s }),
    ("Talk", || { let mut s = Sheet::default(); let a = s.with(SPECS, "Comes near", (0.0, 0.0), &[]); let b = s.with(SPECS, "In turn", (250.0, 0.0), &[("Ways", "3")]); s.join(a, 0, b, 0); for (i, t) in ["Hello there!", "Nice weather today.", "You again?"].iter().enumerate() { let c = s.with(SPECS, "Words", (500.0, i as f32 * 120.0 - 60.0), &[("Text", t)]); s.join(b, i as u32, c, 0); } s }),
    ("Guard", || { let mut s = Sheet::default(); let a = s.with(SPECS, "Comes near", (0.0, 0.0), &[("Metres", "8")]); let b = s.with(SPECS, "Words", (250.0, -40.0), &[("Text", "Stop!")]); let c = s.with(SPECS, "Follow the player", (500.0, -40.0), &[]); let d = s.with(SPECS, "Follow the player", (250.0, 120.0), &[("Follow", "no")]); let e = s.with(SPECS, "Comes near", (0.0, 260.0), &[("Metres", "1.8")]); let g = s.with(SPECS, "Hurt or heal", (250.0, 260.0), &[]); s.join(a, 0, b, 0); s.join(b, 0, c, 0); s.join(a, 1, d, 0); s.join(e, 0, g, 0); s }),
    ("Quest", || {
        let mut s = Sheet::default();
        let a = s.with(SPECS, "Comes near", (0.0, 0.0), &[("Metres", "2.5")]);
        let b = s.with(SPECS, "If", (250.0, 0.0), &[("Rule", "coins >= 5")]);
        let c = s.with(SPECS, "Once", (500.0, -80.0), &[]);
        let d = s.with(SPECS, "Words", (750.0, -80.0), &[("Text", "You found them all. Thank you!")]);
        let e = s.with(SPECS, "Send signal", (1000.0, -80.0), &[("Signal", "quest done")]);
        let f = s.with(SPECS, "Words", (500.0, 160.0), &[("Text", "Please bring me 5 coins. You have {coins}.")]);
        for (x, out, y) in [(a, 0, b), (b, 0, c), (c, 0, d), (d, 0, e), (b, 1, f)] { s.join(x, out, y, 0); }
        s
    }),
    ("Waves of something", || { let mut s = Sheet::default(); let a = s.with(SPECS, "Every", (0.0, 0.0), &[("Seconds", "10")]); let b = s.with(SPECS, "Repeat", (250.0, 0.0), &[("Times", "5")]); let c = s.with(SPECS, "Create", (500.0, 0.0), &[]); s.join(a, 0, b, 0); s.join(b, 0, c, 0); s }),
];

pub(crate) struct ScriptPlugin;
impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) { app.game_component::<Script>().init_resource::<Debug>().add_systems(PreStartup, crate::boxes::load).add_systems(Update, run.in_set(KitSystems::React)).add_systems(OnExit(Mode::Play), reset); }
}
