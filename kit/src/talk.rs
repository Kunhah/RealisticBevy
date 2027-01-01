//! Conversations and quests. A `Talk` is drawn as boxes and wires, like a script: what is said, what can be answered,
//! and what comes of it. Quests are in the `Book` of the game and go on by themselves when their rules are met.
use crate::{KitSystems, items::{self, Book, Kit, Shop, Stack}, logic::{Signal, Usable}, npc::Route, player::{Player, Used}, save::Vars, screen::{self, Act, Enter, Kind, Layout, Part, Screen, Screens, Values}, sheet::{Edit, Field, Node, Sheet, Spec, chance, find}, timeline::say};
use bevy::{platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};
use stillwood::prelude::*;

/// Someone, or something, that can be talked to.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Talk {
    /// Shown above the words. Empty is the name of the object.
    pub name: String,
    /// A picture beside the words. `item:Key` shows an item.
    pub portrait: String,
    /// The sound of the voice, played in short pieces while the words appear.
    pub voice: String,
    /// This signal begins the talk as well, from anywhere.
    pub on: String,
    pub sheet: Sheet,
}

const fn f(name: &'static str, edit: Edit, start: &'static str) -> Field { Field { name, edit, start } }
const fn n(name: &'static str, min: f32, max: f32, start: &'static str) -> Field { Field { name, edit: Edit::Number { min, max }, start } }
pub const GROUPS: [&str; 3] = ["Talk", "Flow", "Then"];
pub const SPECS: &[Spec] = crate::script::specs![
    "Talk" "Begin" "Here the talk begins. With several, the first one whose rule is true" [] ["Then"] [f("If", Edit::Rule, "")];
    "Talk" "Says" "Words, one page. {coins} shows a number. Who is empty for the one who is talked to, or `me` for the player" ["In"] ["Then"] [f("Text", Edit::Text, "Hello!"), f("Who", Edit::Text, ""), f("Portrait", Edit::Picture, ""), f("Feels", Edit::Choice(&["as before", "calm", "happy", "sad", "angry", "afraid", "surprised", "hurt", "asleep"]), "as before")];
    "Talk" "Answers" "The player chooses. An answer without words is not shown, nor one whose rule is not true" ["In"] ["1", "2", "3", "4"] [f("First", Edit::Text, "Yes"), f("Second", Edit::Text, "No"), f("Third", Edit::Text, ""), f("Fourth", Edit::Text, ""), f("First if", Edit::Rule, ""), f("Second if", Edit::Rule, ""), f("Third if", Edit::Rule, ""), f("Fourth if", Edit::Rule, "")];
    "Flow" "If" "Goes one way or the other" ["In"] ["Yes", "No"] [f("Rule", Edit::Rule, "coins >= 10")];
    "Flow" "First time" "One way the first time, and the other from then on" ["In"] ["First", "Later"] [];
    "Flow" "By chance" "" ["In"] ["Lucky", "Else"] [n("Percent", 0.0, 100.0, "50")];
    "Then" "Give" "Into the bag of the player" ["In"] ["Then"] [f("Item", Edit::Item, "coins"), n("Count", 1.0, 100.0, "1")];
    "Then" "Take" "Out of the bag, if there are so many" ["In"] ["Taken", "Not enough"] [f("Item", Edit::Item, "coins"), n("Count", 1.0, 100.0, "1")];
    "Then" "Quest" "Begins it, goes on to its next step, or ends it" ["In"] ["Then"] [f("Quest", Edit::Quest, ""), f("Do", Edit::Choice(&["begin", "next step", "done", "failed"]), "begin")];
    "Then" "Set number" "" ["In"] ["Then"] [f("Number", Edit::Count, "friendship"), f("Do", Edit::Choice(&["add", "set to"]), "add"), n("Value", -100.0, 100.0, "1")];
    "Then" "Send signal" "To everything that listens for it" ["In"] ["Then"] [f("Signal", Edit::Signal, "")];
    "Then" "Open shop" "That of the same object. The talk ends" ["In"] [] [];
    "Then" "Becomes" "Someone who can fight takes a side" ["In"] ["Then"] [f("What", Edit::Choice(&["enemy", "friend"]), "enemy")];
];

// ---------------------------------------------------------------- quests

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step { /** What to do now. {killed:Wolf} shows a number. */ pub text: String, /** Goes on when this is true, such as `item:Herb >= 3`. Empty waits for a script or a talk. */ pub rule: String }
/// `Vars` hold how far each has got, as `quest:NAME`: the number of the step from 1, `done` or `failed`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quest { pub name: String, pub about: String, pub steps: Vec<Step>, pub reward: Vec<Stack>, /** Sent when it is done. */ pub signal: String }

impl Quest {
    /// The one that `STARTERS` speaks of.
    pub fn herbs() -> Self { Self { name: "Herbs for the healer".into(), about: "The healer needs herbs that grow under the trees.".into(), steps: vec![Step { text: "Find 3 herbs: {item:Herb} of 3".into(), rule: "item:Herb >= 3".into() }, Step { text: "Bring the herbs to the healer".into(), rule: String::new() }], reward: vec![Stack::new("coins", 30), Stack::new("Health potion", 2)], signal: String::new() } }
}

pub fn state(world: &World, quest: &str) -> String { world.resource::<Vars>().text(&format!("quest:{quest}")).to_string() }
/// Begin, go on, or end a quest: `begin`, `next step`, `done`, `failed`.
pub fn quest(world: &mut World, name: &str, what: &str) {
    let Some(q) = world.resource::<Book>().quest(name).cloned() else { warn!("there is no quest '{name}'"); return };
    let now = state(world, name);
    let over = now == "done" || now == "failed";
    let at: usize = now.parse().unwrap_or(0);
    let new = match what { "begin" if now.is_empty() => "1".to_string(), "next step" if !over => if at >= q.steps.len() { "done".into() } else { (at + 1).to_string() }, "done" if !over => "done".into(), "failed" if !over => "failed".into(), _ => return };
    world.resource_mut::<Vars>().set(&format!("quest:{name}"), &new);
    match new.as_str() {
        "1" => say(world, &format!("New quest: {name}"), 3.5), "failed" => say(world, &format!("Quest failed: {name}"), 3.5),
        "done" => {
            say(world, &format!("Quest done: {name}"), 3.5);
            for s in &q.reward { items::give(world, &s.item, s.count.max(1)); }
            if !q.signal.is_empty() { world.write_message(Signal::new(q.signal.clone())); }
        }
        _ => {}
    }
}
fn watch(world: &mut World) {
    let open: Vec<(String, usize)> = world.resource::<Book>().quests.iter().filter_map(|q| Some((q.name.clone(), world.resource::<Vars>().text(&format!("quest:{}", q.name)).parse().ok()?))).collect();
    if open.is_empty() { return; }
    let values = Values::new(world);
    for (name, at) in open {
        let done = world.resource::<Book>().quest(&name).and_then(|q| q.steps.get(at.max(1) - 1)).is_none_or(|s| !s.rule.trim().is_empty() && values.holds(&s.rule));
        if done { quest(world, &name, "next step"); }
    }
}
pub(crate) fn log_screen(world: &mut World) -> Screen {
    let k = Kit::new(world);
    let values = Values::new(world);
    let mut lines = Vec::new();
    let wide = Vec2::new(690.0, 0.0);
    for part in [false, true] {
        for q in &world.resource::<Book>().quests {
            let now = world.resource::<Vars>().text(&format!("quest:{}", q.name)).to_string();
            let over = now == "done" || now == "failed";
            if now.is_empty() || over != part { continue; }
            let at: usize = now.parse().unwrap_or(0);
            let mut all = vec![Part { color: if over { Kit::c(k.s.text).with_alpha(0.5) } else { Kit::c(k.s.accent) }, ..k.text(if over { format!("{}  ({now})", q.name) } else { q.name.clone() }, 22.0) }];
            if !over {
                if !q.about.is_empty() { all.push(Part { size: wide, ..k.faint(q.about.clone(), 16.0) }); }
                for (i, s) in q.steps.iter().enumerate().take(at) { all.push(Part { size: wide, ..if i + 1 < at { k.faint(format!("+  {}", values.fill(&s.text)), 17.0) } else { k.text(format!(">  {}", values.fill(&s.text)), 17.0) } }); }
            }
            lines.push(Part { pad: 10.0, back: Kit::c(k.s.text).with_alpha(0.05), radius: k.s.radius * 0.6, ..Kit::column(4.0, all) });
        }
    }
    if lines.is_empty() { lines.push(k.faint("No quests yet", 18.0)); }
    k.window("Quests", Vec2::new(760.0, 560.0), vec![], vec![k.list(Vec2::new(24.0, 78.0), Vec2::new(712.0, 460.0), lines)])
}
/// What to do now, at the edge of the picture.
#[derive(Component)]
struct Tracker;
fn track(world: &mut World, mut made: Local<bool>) {
    let open: Vec<(String, String)> = { let (b, v) = (world.resource::<Book>(), world.resource::<Vars>()); b.quests.iter().filter_map(|q| { let at: usize = v.text(&format!("quest:{}", q.name)).parse().ok()?; Some((q.name.clone(), q.steps.get(at.max(1) - 1)?.text.clone())) }).take(3).collect() };
    if open.is_empty() && !*made { return; }
    *made = true;
    let busy = world.resource::<Screens>().busy();
    let values = Values::new(world);
    let text = if busy { String::new() } else { open.iter().map(|(q, s)| format!("{q}\n   {}", values.fill(s))).collect::<Vec<_>>().join("\n") };
    let old = world.query_filtered::<Entity, With<Tracker>>().iter(world).next();
    let e = old.unwrap_or_else(|| world.spawn((Tracker, DespawnOnExit(Mode::Play), bevy::ui::Node { position_type: PositionType::Absolute, right: px(24), top: px(24), max_width: px(340), ..default() }, Text::default(), TextFont { font_size: FontSize::Px(16.0), ..default() }, TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK })).id());
    if let Some(mut t) = world.get_mut::<Text>(e) && t.0 != text { t.0 = text; }
}

// ---------------------------------------------------------------- talking

/// Stands still and looks at the player, because they talk.
#[derive(Component)]
pub struct Engaged;
/// The talk that goes on now.
#[derive(Resource, Default)]
pub struct Talking { pub who: Option<Entity>, node: u32, name: String, portrait: String, text: String, /** Letters that can be seen. */ shown: f32, answers: Vec<(u32, String)>, sounded: f32 }
const NAME: &str = "talk window";
impl Talking { /** The box that is being said. */ pub fn node(&self) -> u32 { self.node } }

/// Begin to talk, from the start.
pub fn begin(world: &mut World, who: Entity) {
    let Some(t) = world.get::<Talk>(who).cloned() else { return };
    let values = Values::new(world);
    let mut starts: Vec<&Node> = t.sheet.nodes.iter().filter(|n| n.kind == "Begin").collect();
    starts.sort_by(|a, b| a.at.y.total_cmp(&b.at.y));
    let Some(start) = starts.into_iter().find(|n| values.holds(n.get(SPECS, "If"))) else { return };
    world.resource_mut::<Talking>().who = Some(who);
    world.entity_mut(who).insert(Engaged);
    if let Some(mut r) = world.get_mut::<Route>(who) { r.goal = None; }
    go(world, who, &t, start.id, 0);
}
pub fn end(world: &mut World) {
    if let Some(e) = world.resource_mut::<Talking>().who.take() && let Ok(mut e) = world.get_entity_mut(e) { e.remove::<(Engaged, crate::doll::Speaking)>(); }
    let mut felt = world.query::<&mut crate::face::Shows>();
    for mut s in felt.iter_mut(world) { if s.left > 1e6 { s.left = 0.6; } }
    screen::close(world, NAME);
}
/// Follow the wires until there is something to read or to choose.
fn go(world: &mut World, who: Entity, t: &Talk, mut from: u32, mut out: u32) {
    let me = world.query_filtered::<Entity, With<Player>>().iter(world).next();
    for _ in 0..200 {
        let Some(node) = t.sheet.after(from, out).next().and_then(|w| t.sheet.node(w.to)) else { return end(world) };
        let get = |f: &str| node.get(SPECS, f);
        let num = |world: &mut World, f: &str| { let v = Values::new(world); crate::sheet::maths(node.get(SPECS, f), &v, 0.5).unwrap_or(0.0) };
        from = node.id;
        out = 0;
        match node.kind.as_str() {
            "Says" => {
                let own = if t.name.is_empty() { world.get::<Name>(who).map(|n| crate::foe::kind(n).to_string()).unwrap_or_default() } else { t.name.clone() };
                let text = { let t = crate::script::fill(world, get("Text")); crate::language::say(world, t) };
                // Until the talk is over.
                if let Some(feeling) = crate::face::Feeling::named(get("Feels")) && let Some(e) = if get("Who") == "me" { me } else { Some(who) } { world.entity_mut(e).insert(crate::face::Shows { feeling, left: f32::MAX }); }
                // An answer directly after the words is shown along with them.
                let answers = t.sheet.after(node.id, 0).next().and_then(|w| t.sheet.node(w.to)).filter(|n| n.kind == "Answers").map(|n| (n.id, answers(world, n)));
                let (name, picture) = match get("Who") { "" => (own, if get("Portrait").is_empty() { t.portrait.clone() } else { get("Portrait").into() }), "me" => ("You".into(), get("Portrait").to_string()), other => (other.into(), get("Portrait").to_string()) };
                let mut s = world.resource_mut::<Talking>();
                (s.node, s.name, s.portrait, s.text, s.shown, s.sounded) = (answers.as_ref().map_or(node.id, |a| a.0), name, picture, text, 0.0, 0.0);
                s.answers = answers.map(|a| a.1).unwrap_or_default();
                return show(world);
            }
            "Answers" => {
                let list = answers(world, node);
                if list.is_empty() { return end(world); }
                let mut s = world.resource_mut::<Talking>();
                (s.node, s.text, s.shown, s.answers) = (node.id, String::new(), 0.0, list);
                return show(world);
            }
            "If" => out = !Values::new(world).holds(get("Rule")) as u32,
            "First time" => { let key = format!("met:{}:{}", world.get::<Name>(who).map(|n| n.to_string()).unwrap_or_default(), node.id); let mut v = world.resource_mut::<Vars>(); out = (v.number(&key) > 0.0) as u32; v.set(&key, 1); }
            "By chance" => { let much = num(world, "Percent"); let seed = (world.resource::<Time<bevy::time::Real>>().elapsed_secs() * 1000.0) as u32; out = (chance(seed, node.id, 3) * 100.0 >= much) as u32; }
            "Give" => { let c = num(world, "Count").max(1.0) as u32; items::give(world, get("Item"), c); }
            "Take" => { let c = num(world, "Count").max(1.0) as u32; out = !items::take(world, get("Item"), c) as u32; }
            "Quest" => quest(world, get("Quest"), get("Do")),
            "Set number" => { let much = num(world, "Value") as f64; let mut v = world.resource_mut::<Vars>(); let key = get("Number").trim(); let new = if get("Do") == "add" { v.number(key) + much } else { much }; v.set(key, new); }
            "Send signal" => { world.write_message(Signal { name: get("Signal").into(), from: Some(who), by: me }); }
            "Open shop" => { end(world); if world.get::<Shop>(who).is_some() { items::open_window(world, items::Window::Shop(who, false)); } return; }
            "Becomes" => if let Some(mut f) = world.get_mut::<crate::foe::Foe>(who) { f.friend = get("What") == "friend"; } else if get("What") == "enemy" || get("What") == "friend" { world.entity_mut(who).insert(crate::foe::Foe { friend: get("What") == "friend", ..default() }); },
            other => { warn!("nobody can say '{other}'"); return end(world); }
        }
    }
    warn!("a talk runs in a circle");
    end(world);
}
fn answers(world: &mut World, node: &Node) -> Vec<(u32, String)> {
    let values = Values::new(world);
    ["First", "Second", "Third", "Fourth"].into_iter().enumerate().filter(|(_, f)| !node.get(SPECS, f).trim().is_empty() && values.holds(node.get(SPECS, &format!("{f} if")))).map(|(i, f)| (i as u32, values.fill(node.get(SPECS, f)))).collect()
}

fn show(world: &mut World) {
    let k = Kit::new(world);
    let t = world.resource::<Talking>();
    let whole = t.shown as usize >= t.text.chars().count();
    let left = if t.portrait.is_empty() { 28.0 } else { 172.0 };
    let mut parts = vec![Part { anchor: Vec2::ZERO, at: Vec2::new(left, 16.0), color: Kit::c(k.s.accent), ..k.text(t.name.clone(), 22.0) }, Part { anchor: Vec2::ZERO, at: Vec2::new(left, 50.0), size: Vec2::new(900.0 - left - 28.0, 0.0), ..k.text("{talk text}", 21.0) }];
    if !t.portrait.is_empty() { parts.push(Part { kind: Kind::Picture, picture: t.portrait.clone(), anchor: Vec2::new(0.0, 0.5), at: Vec2::new(20.0, 0.0), size: Vec2::splat(132.0), ..default() }); }
    let frame = Part { size: Vec2::new(900.0, 176.0), back: Kit::c(k.s.back), border: if k.s.picture.is_empty() { 1.5 } else { 0.0 }, edge: Kit::c(k.s.edge), radius: k.s.radius, picture: k.s.picture.clone(), slice: k.s.slice, ..default() };
    let mut all = Vec::new();
    if whole && !t.answers.is_empty() {
        all.push(Part { anchor: Vec2::new(0.5, 1.0), at: Vec2::new(0.0, -218.0), layout: Layout::Column, gap: 8.0, parts: t.answers.iter().enumerate().map(|(i, (n, text))| Part { size: Vec2::new(560.0, 40.0), back: Kit::c(k.s.back), border: 1.0, edge: Kit::c(k.s.edge), ..k.button(format!("{}.  {text}", i + 1), Act::Do(format!("talk {n}")), true) }).collect(), ..default() });
        all.push(Part { anchor: Vec2::new(0.5, 1.0), at: Vec2::new(0.0, -28.0), parts, ..frame });
    } else {
        // The whole window goes on when it is pressed.
        parts.push(Part { anchor: Vec2::ONE, at: Vec2::new(-20.0, -12.0), when: "talk ready".into(), moves: screen::Moves::Bob, much: 0.4, ..k.faint(">", 22.0) });
        all.push(Part { kind: Kind::Button, lit: Kit::c(k.s.back), acts: vec![Act::Do("talk next".into())], anchor: Vec2::new(0.5, 1.0), at: Vec2::new(0.0, -28.0), parts, ..frame });
    }
    let mut s = Screen { takes_input: true, escape: true, enter: Enter::Rise, font: k.s.font.clone(), click: String::new(), parts: all, ..default() };
    s.number();
    screen::put(world, NAME, s);
}
/// The player answers, or goes on.
pub(crate) fn order(world: &mut World, what: &str) {
    let Some(who) = world.resource::<Talking>().who else { return };
    let Some(t) = world.get::<Talk>(who).cloned() else { return end(world) };
    let mut s = world.resource_mut::<Talking>();
    if what == "next" {
        let all = s.text.chars().count() as f32;
        if s.shown < all { s.shown = all; if !s.answers.is_empty() { show(world); } return; }
        let node = s.node;
        go(world, who, &t, node, 0);
    } else if let Ok(n) = what.parse::<u32>() && s.answers.iter().any(|a| a.0 == n) { let node = s.node; go(world, who, &t, node, n); }
}
pub(crate) fn values(world: &World, all: &mut HashMap<String, String>) {
    let Some(t) = world.get_resource::<Talking>().filter(|t| t.who.is_some()) else { return };
    let text: String = t.text.chars().take(t.shown as usize).collect();
    // Nothing at all would show as 0.
    all.insert("talk text".into(), if text.is_empty() { " ".into() } else { text });
    if t.shown as usize >= t.text.chars().count() { all.insert("talk ready".into(), "1".into()); }
}

fn run(world: &mut World, (mut used, mut heard): (Local<bevy::ecs::message::MessageCursor<Used>>, Local<bevy::ecs::message::MessageCursor<Signal>>)) {
    let used: Vec<Entity> = used.read(world.resource::<Messages<Used>>()).map(|u| u.what).collect();
    let heard: Vec<String> = heard.read(world.resource::<Messages<Signal>>()).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect();
    let Some(who) = world.resource::<Talking>().who else {
        if let Some(e) = used.into_iter().find(|e| world.get::<Talk>(*e).is_some()) { return begin(world, e); }
        if heard.is_empty() { return; }
        let called = world.query::<(Entity, &Talk)>().iter(world).find(|(_, t)| heard.contains(&t.on)).map(|t| t.0);
        if let Some(e) = called { begin(world, e); }
        return;
    };
    // The answers are numbered, and these keys choose them.
    if world.contains_resource::<ButtonInput<KeyCode>>() {
        const KEYS: [[KeyCode; 2]; 6] = [[KeyCode::Digit1, KeyCode::Numpad1], [KeyCode::Digit2, KeyCode::Numpad2], [KeyCode::Digit3, KeyCode::Numpad3], [KeyCode::Digit4, KeyCode::Numpad4], [KeyCode::Digit5, KeyCode::Numpad5], [KeyCode::Digit6, KeyCode::Numpad6]];
        let t = world.resource::<Talking>();
        let keys = world.resource::<ButtonInput<KeyCode>>();
        if t.shown as usize >= t.text.chars().count() && let Some(n) = KEYS.iter().position(|k| keys.any_just_pressed(*k)).and_then(|i| t.answers.get(i)).map(|a| a.0) { return order(world, &n.to_string()); }
    }
    // Closed with Escape, or gone.
    if !world.resource::<Screens>().is_open(NAME) || world.get::<Talk>(who).is_none() { return end(world); }
    let dt = world.resource::<Time<bevy::time::Real>>().delta_secs();
    let mut s = world.resource_mut::<Talking>();
    let all = s.text.chars().count() as f32;
    let (was, ready) = (s.shown < all, !s.answers.is_empty());
    s.shown = (s.shown + dt * 45.0).min(all);
    s.sounded -= dt;
    let speaks = s.shown < all;
    let sound = speaks && s.sounded <= 0.0;
    if sound { s.sounded = 0.09; }
    if was && !speaks && ready { show(world); }
    if sound && let Some(v) = world.get::<Talk>(who).map(|t| t.voice.clone()) { let at = world.get::<GlobalTransform>(who).map(|t| t.translation()); items::hear(world, &v, at); }
    if speaks != world.get::<crate::doll::Speaking>(who).is_some() { let mut e = world.entity_mut(who); if speaks { e.insert(crate::doll::Speaking); } else { e.remove::<crate::doll::Speaking>(); } }
    // Face each other.
    let here = world.get::<Transform>(who).map(|t| t.translation);
    let there = world.query_filtered::<&Transform, With<Player>>().iter(world).next().map(|t| t.translation);
    if let (Some(a), Some(b)) = (here, there) && world.get::<crate::walker::Walker>(who).is_some() && let Ok(d) = Dir3::new((b - a).with_y(0.0)) && let Some(mut t) = world.get_mut::<Transform>(who) { t.rotation = t.rotation.slerp(Quat::from_rotation_y(d.x.atan2(d.z)), 1.0 - (-7.0 * dt).exp()); }
}
fn prepare(mut commands: Commands, new: Query<(Entity, &Talk, Option<&Name>, Has<crate::items::Loot>), Without<Usable>>) {
    for (e, t, name, loot) in &new {
        if loot || !t.sheet.nodes.iter().any(|n| n.kind == "Begin") { continue; }
        let name = if t.name.is_empty() { name.map(|n| crate::foe::kind(n).to_string()).unwrap_or_default() } else { t.name.clone() };
        commands.entity(e).try_insert(Usable { prompt: format!("Talk to {name}"), ..default() });
    }
}
/// Enemies are not in the mood.
fn silence(mut all: Query<(&crate::foe::Foe, &crate::foe::Mind, &mut Usable), With<Talk>>) { for (f, m, mut u) in &mut all { let ready = f.friend || matches!(m.mood, crate::foe::Mood::Calm | crate::foe::Mood::Returns); if u.ready != ready { u.ready = ready; } } }

fn reset(mut t: ResMut<Talking>, mut commands: Commands, all: Query<Entity, With<Engaged>>) { *t = default(); for e in &all { commands.entity(e).try_remove::<(Engaged, crate::doll::Speaking)>(); } }

pub fn problem(sheet: &Sheet) -> Option<String> {
    if !sheet.nodes.is_empty() && !sheet.nodes.iter().any(|n| n.kind == "Begin") { return Some("Nothing is said without a box \"Begin\"".into()); }
    if let Some(n) = sheet.nodes.iter().find(|n| find(SPECS, &n.kind).is_none()) { return Some(format!("This program does not know '{}'", n.kind)); }
    None
}
pub const STARTERS: [(&str, fn() -> Sheet); 4] = [
    ("Nothing", Sheet::default),
    ("A few words", || { let mut s = Sheet::default(); let a = s.with(SPECS, "Begin", (0.0, 0.0), &[]); let b = s.with(SPECS, "Says", (250.0, 0.0), &[("Text", "Good day! It is quiet here, as always.")]); let c = s.with(SPECS, "Says", (500.0, 0.0), &[("Text", "Come again.")]); s.join(a, 0, b, 0); s.join(b, 0, c, 0); s }),
    ("Someone with a shop", || {
        let mut s = Sheet::default();
        let a = s.with(SPECS, "Begin", (0.0, 0.0), &[]);
        let b = s.with(SPECS, "Says", (250.0, 0.0), &[("Text", "Welcome! Do you want to see what I have?")]);
        let c = s.with(SPECS, "Answers", (500.0, 0.0), &[("First", "Show me"), ("Second", "Not today")]);
        let d = s.with(SPECS, "Open shop", (750.0, -60.0), &[]);
        let e = s.with(SPECS, "Says", (750.0, 80.0), &[("Text", "Then another time.")]);
        for (x, out, y) in [(a, 0, b), (b, 0, c), (c, 0, d), (c, 1, e)] { s.join(x, out, y, 0); }
        s
    }),
    ("Someone with a quest", || {
        let mut s = Sheet::default();
        let q = "Herbs for the healer";
        let done = format!("quest:{q} = done");
        let end = s.with(SPECS, "Begin", (0.0, -260.0), &[("If", &done)]);
        let thanks = s.with(SPECS, "Says", (250.0, -260.0), &[("Text", "Thank you again. My patients sleep well.")]);
        let mid = s.with(SPECS, "Begin", (0.0, -80.0), &[("If", &format!("quest:{q} >= 1"))]);
        let take = s.with(SPECS, "Take", (250.0, -80.0), &[("Item", "Herb"), ("Count", "3")]);
        let good = s.with(SPECS, "Says", (500.0, -160.0), &[("Text", "Three herbs, and fresh ones. Here is what I promised.")]);
        let finish = s.with(SPECS, "Quest", (750.0, -160.0), &[("Quest", q), ("Do", "done")]);
        let more = s.with(SPECS, "Says", (500.0, 20.0), &[("Text", "You have {item:Herb} of 3 herbs. They grow under the trees.")]);
        let begin = s.with(SPECS, "Begin", (0.0, 200.0), &[]);
        let ask = s.with(SPECS, "Says", (250.0, 200.0), &[("Text", "I need three herbs, but the dead walk in the forest. Would you go?")]);
        let choose = s.with(SPECS, "Answers", (500.0, 200.0), &[("First", "I will"), ("Second", "No, I am afraid")]);
        let start = s.with(SPECS, "Quest", (750.0, 160.0), &[("Quest", q)]);
        let no = s.with(SPECS, "Says", (750.0, 330.0), &[("Text", "So am I.")]);
        for (x, out, y) in [(end, 0, thanks), (mid, 0, take), (take, 0, good), (good, 0, finish), (take, 1, more), (begin, 0, ask), (ask, 0, choose), (choose, 0, start), (choose, 1, no)] { s.join(x, out, y, 0); }
        s
    }),
];

pub(crate) struct TalkPlugin;
impl Plugin for TalkPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Talk>().init_resource::<Talking>()
            .add_systems(Update, (prepare.in_set(KitSystems::Prepare), (silence, run, watch, track).chain().in_set(KitSystems::React)))
            .add_systems(OnExit(Mode::Play), reset);
    }
}
