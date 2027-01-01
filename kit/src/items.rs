//! What can be found, carried, worn, bought and made. Every item is described once, in the `Book` of the game, which the
//! editor writes to `game.ron` in the assets. Levels hold only their places: `Loot` that lies about, `Chest`, `Shop`
//! and `Workbench`. The windows for all this are ordinary screens, built here.
use crate::{KitSystems, combat::Weapon, input::Controls, logic::{Health, Signal, Usable}, player::{Player, PlayerStart, Used}, save::Vars, screen::{self, Act, Align, Enter, Kind as Part2, Layout, Part, Screen, Screens}, sheet::chance, sound::{Sound, Sounds}, talk::Quest, timeline::say, wares::{self, Ware}};
use bevy::{platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
use stillwood::{EditorPresent, Engine, prelude::*};

// ---------------------------------------------------------------- the book

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort { #[default] Thing, Weapon, Armor, Shield, /** Eaten or drunk. */ Food, Key }
impl Sort {
    pub const ALL: [(Self, &str); 6] = [(Self::Thing, "Thing"), (Self::Weapon, "Weapon"), (Self::Armor, "Armor"), (Self::Shield, "Shield"), (Self::Food, "Food or potion"), (Self::Key, "Key")];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// Everything that means this item says its name. Money is called `coins` and needs no entry.
    pub name: String,
    pub about: String,
    pub sort: Sort,
    /// Shown in the bag. Without one it is made from the shape.
    pub picture: String,
    /// Instead of the shape: a model as in `Placed`.
    pub model: String,
    pub shape: Ware,
    pub color: [f32; 3],
    pub price: u32,
    /// So many go into one place of the bag.
    pub stack: u32,
    pub weapon: Weapon,
    /// Percent of each blow that armour takes away.
    pub guard: f32,
    /// Health it gives when eaten.
    pub heals: f32,
    /// Sent when it is used.
    pub signal: String,
    /// Heard when it is taken or used.
    pub sound: String,
}
impl Default for Item {
    fn default() -> Self { Self { name: String::new(), about: String::new(), sort: Sort::Thing, picture: String::new(), model: String::new(), shape: Ware::Box, color: [0.55, 0.4, 0.25], price: 10, stack: 99, weapon: default(), guard: 0.0, heals: 0.0, signal: String::new(), sound: String::new() } }
}
impl Item {
    pub fn color(&self) -> Color { Color::srgb_from_array(self.color) }
    fn of(name: &str, about: &str, sort: Sort, shape: Ware, color: [f32; 3], price: u32) -> Self { Self { name: name.into(), about: about.into(), sort, shape, color, price, stack: if matches!(sort, Sort::Weapon | Sort::Armor | Sort::Shield) { 1 } else { 99 }, ..default() } }
    /// Things to begin with.
    pub fn ready() -> Vec<Self> {
        use Sort::{Armor, Food, Key, Shield, Thing};
        let arm = |i: Self, w: Weapon| Self { weapon: w, ..i };
        vec![
            arm(Self::of("Sword", "Quick, and long enough.", Sort::Weapon, Ware::Sword, [0.35, 0.2, 0.12], 60), crate::combat::Weapon::sword()),
            arm(Self::of("Dagger", "Fast, but you have to come close.", Sort::Weapon, Ware::Dagger, [0.2, 0.15, 0.12], 25), crate::combat::Weapon::dagger()),
            arm(Self::of("Axe", "Heavy. One blow is often enough.", Sort::Weapon, Ware::Axe, [0.55, 0.56, 0.6], 80), crate::combat::Weapon::axe()),
            arm(Self::of("Hammer", "Throws people off their feet.", Sort::Weapon, Ware::Hammer, [0.35, 0.36, 0.4], 90), crate::combat::Weapon::hammer()),
            arm(Self::of("Spear", "Keeps others away.", Sort::Weapon, Ware::Spear, [0.6, 0.15, 0.12], 50), crate::combat::Weapon::spear()),
            arm(Self::of("Bow", "Needs arrows.", Sort::Weapon, Ware::Bow, [0.45, 0.28, 0.15], 70), crate::combat::Weapon::bow()),
            arm(Self::of("Magic staff", "Throws balls of fire.", Sort::Weapon, Ware::Staff, [1.0, 0.45, 0.15], 150), crate::combat::Weapon::staff()),
            arm(Self::of("Pistol", "Seven rounds.", Sort::Weapon, Ware::Pistol, [0.22, 0.22, 0.24], 120), crate::combat::Weapon::pistol()),
            arm(Self::of("Rifle", "Fires as long as you hold it.", Sort::Weapon, Ware::Rifle, [0.25, 0.27, 0.2], 260), crate::combat::Weapon::rifle()),
            arm(Self::of("Shotgun", "For the short way.", Sort::Weapon, Ware::Rifle, [0.3, 0.16, 0.1], 200), crate::combat::Weapon::shotgun()),
            arm(Self::of("Launcher", "Stand back.", Sort::Weapon, Ware::Launcher, [0.3, 0.36, 0.22], 500), crate::combat::Weapon::launcher()),
            Self::of("Arrows", "For the bow.", Thing, Ware::Arrow, [0.85, 0.85, 0.8], 1), Self::of("Bullets", "For pistols and rifles.", Thing, Ware::Bullets, [0.75, 0.45, 0.25], 2), Self::of("Rockets", "For the launcher.", Thing, Ware::Bullets, [0.6, 0.15, 0.1], 30),
            Self { guard: 40.0, ..Self::of("Shield", "Hold it up with the guard button.", Shield, Ware::Shield, [0.2, 0.3, 0.55], 45) },
            Self { guard: 25.0, ..Self::of("Leather armor", "Better than nothing.", Armor, Ware::Armor, [0.4, 0.25, 0.14], 60) },
            Self { guard: 50.0, ..Self::of("Iron armor", "Takes half of every blow.", Armor, Ware::Armor, [0.55, 0.57, 0.62], 200) },
            Self { heals: 40.0, ..Self::of("Health potion", "Tastes of cherries.", Food, Ware::Potion, [0.85, 0.1, 0.15], 20) },
            Self { heals: 12.0, ..Self::of("Apple", "Red and crisp.", Food, Ware::Food, [0.8, 0.15, 0.1], 3) },
            Self::of("Key", "It must fit somewhere.", Key, Ware::Key, [0.85, 0.65, 0.25], 0),
            Self::of("Wood", "", Thing, Ware::Wood, [0.42, 0.28, 0.16], 2), Self::of("Iron ore", "", Thing, Ware::Ore, [0.75, 0.42, 0.25], 6), Self::of("Herb", "Grows in the shade.", Thing, Ware::Herb, [0.3, 0.6, 0.25], 3), Self::of("Gem", "", Thing, Ware::Gem, [0.2, 0.6, 0.85], 100),
        ]
    }
    fn stats(&self) -> String {
        let mut all = Vec::new();
        let w = &self.weapon;
        if self.sort == Sort::Weapon {
            all.push(format!("Harm {}{}", w.harm, if w.pellets > 1 { format!(" x {}", w.pellets) } else { String::new() }));
            all.push(format!("{:.1} a second", 1.0 / w.every.max(0.05)));
            if !w.ammo.is_empty() { all.push(format!("Needs {}", w.ammo)); }
        }
        if self.guard > 0.0 { all.push(format!("Takes away {}%", self.guard)); }
        if self.heals > 0.0 { all.push(format!("Health +{}", self.heals)); }
        all.join("     ")
    }
}

/// So many of an item. `chance` is in percent and counts where things are left by luck, as by enemies.
#[derive(Reflect, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[reflect(Default)]
#[serde(default)]
pub struct Stack { pub item: String, pub count: u32, pub chance: f32 }
impl Default for Stack { fn default() -> Self { Self { item: String::new(), count: 1, chance: 100.0 } } }
impl Stack { pub fn new(item: &str, count: u32) -> Self { Self { item: item.into(), count, ..default() } } }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub gives: Stack,
    pub needs: Vec<Stack>,
    /// The kind of `Workbench`. Empty can be made anywhere.
    pub place: String,
}

/// How the windows look that the game makes by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style { pub back: [f32; 4], pub edge: [f32; 4], pub text: [f32; 4], pub accent: [f32; 4], pub font: String, pub radius: f32, /** A frame around windows. */ pub picture: String, pub slice: f32, pub click: String }
impl Default for Style { fn default() -> Self { Self { back: [0.06, 0.065, 0.08, 0.96], edge: [0.42, 0.36, 0.24, 1.0], text: [0.92, 0.9, 0.85, 1.0], accent: [0.95, 0.75, 0.35, 1.0], font: String::new(), radius: 8.0, picture: String::new(), slice: 0.0, click: String::new() } } }

/// All that belongs to the whole game and not to one level.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub items: Vec<Item>,
    pub recipes: Vec<Recipe>,
    pub quests: Vec<Quest>,
    pub style: Style,
    /// Levels are as the player left them when they come back. Otherwise they begin anew.
    pub as_left: bool,
    /// What the game is written in, `English` if empty. See `language`.
    pub language: String,
}
impl Book {
    pub fn item(&self, name: &str) -> Option<&Item> { self.items.iter().find(|i| i.name == name) }
    pub fn quest(&self, name: &str) -> Option<&Quest> { self.quests.iter().find(|q| q.name == name) }
    pub fn read(text: &str) -> Result<Self, String> { ron::from_str(text).map_err(|e| e.to_string()) }
    /// Take these from the starter set, with what they shoot.
    pub fn add_ready(&mut self, names: &[String]) {
        let ready = Item::ready();
        for n in names {
            let Some(i) = ready.iter().find(|i| i.name == *n).filter(|i| self.item(&i.name).is_none()) else { continue };
            self.items.push(i.clone());
            if !i.weapon.ammo.is_empty() { self.add_ready(&[i.weapon.ammo.clone()]); }
        }
    }
    pub fn write(&self) -> String { ron::ser::to_string_pretty(self, default()).expect("the book can be written") }
    /// Another name for an item, everywhere in the book.
    pub fn rename(&mut self, old: &str, new: &str) {
        let known: Vec<String> = self.items.iter().map(|i| i.name.clone()).collect();
        let fix = |n: &mut String| if n == old { *n = new.into(); };
        for i in &mut self.items { fix(&mut i.name); fix(&mut i.weapon.ammo); }
        for r in &mut self.recipes { fix(&mut r.gives.item); r.needs.iter_mut().for_each(|s| fix(&mut s.item)); }
        for q in &mut self.quests { q.reward.iter_mut().for_each(|s| fix(&mut s.item)); for s in &mut q.steps { s.text = in_text(&s.text, old, new, &known); s.rule = in_text(&s.rule, old, new, &known); } }
    }
}
/// `item:Old` becomes `item:New` in words and rules, but not where the longer name of another item stands.
pub fn in_text(text: &str, old: &str, new: &str, known: &[String]) -> String {
    let mark = format!("item:{old}");
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find(&mark) {
        let name = &rest[i + 5..];
        let other = known.iter().any(|k| k.len() > old.len() && k.starts_with(old) && name.starts_with(k.as_str()));
        out += &rest[..i + 5];
        out += if other { old } else { new };
        rest = &name[old.len()..];
    }
    out + rest
}
/// Every field of an object that names an item. The second function gets words and rules that may.
pub fn mentions(e: &mut EntityWorldMut, f: &mut dyn FnMut(&mut String), words: &mut dyn FnMut(&mut String)) {
    fn part<C: Component<Mutability = bevy::ecs::component::Mutable> + Clone + PartialEq>(e: &mut EntityWorldMut, mut f: impl FnMut(&mut C)) { let Some(mut c) = e.get::<C>().cloned() else { return }; f(&mut c); if e.get::<C>() != Some(&c) { *e.get_mut::<C>().unwrap() = c; } }
    part::<Loot>(e, |c| f(&mut c.item));
    part::<Chest>(e, |c| { f(&mut c.key); c.items.iter_mut().for_each(|s| f(&mut s.item)); });
    part::<Carries>(e, |c| c.items.iter_mut().for_each(|s| f(&mut s.item)));
    part::<Shop>(e, |c| c.items.iter_mut().for_each(|s| f(&mut s.item)));
    part::<crate::foe::Foe>(e, |c| { f(&mut c.weapon); f(&mut c.shield); });
    use crate::sheet::Edit;
    let item = |k: &Edit| *k == Edit::Item;
    let text = |k: &Edit| matches!(k, Edit::Text | Edit::Rule | Edit::Number { .. } | Edit::Picture);
    part::<crate::talk::Talk>(e, |c| { words(&mut c.portrait); c.sheet.each(crate::talk::SPECS, item, f); c.sheet.each(crate::talk::SPECS, text, words); });
    part::<crate::script::Script>(e, |c| { c.sheet.each(crate::script::SPECS, item, f); c.sheet.each(crate::script::SPECS, text, words); });
}
/// Items of the starter set that these objects name and the book does not know are written into it.
pub fn stock(world: &mut World, objects: &[Entity]) -> usize {
    let mut names = Vec::new();
    for e in objects { if let Ok(mut e) = world.get_entity_mut(*e) { mentions(&mut e, &mut |n| names.push(n.clone()), &mut |_| {}); } }
    let quests: Vec<String> = objects.iter().filter_map(|e| world.get::<crate::talk::Talk>(*e)).flat_map(|t| { let mut all = Vec::new(); t.sheet.clone().each(crate::talk::SPECS, |k| *k == crate::sheet::Edit::Quest, &mut |q| all.push(q.clone())); all }).collect();
    if quests.is_empty() && names.iter().all(|n| n.is_empty() || n == COINS || world.resource::<Book>().item(n).is_some()) { return 0; }
    let mut book = world.resource::<Book>().clone();
    let before = book.clone();
    // The quest that one of the starters speaks of.
    let herbs = crate::talk::Quest::herbs();
    if quests.contains(&herbs.name) && book.quest(&herbs.name).is_none() { names.extend(herbs.reward.iter().map(|s| s.item.clone())); names.push("Herb".into()); book.quests.push(herbs); }
    book.add_ready(&names);
    let new = book.items.len() - before.items.len();
    if book != before { world.insert_resource(book); }
    new
}
pub fn file(world: &World) -> Option<PathBuf> { Some(world.get_resource::<Engine>()?.assets.join("game.ron")) }
fn load(world: &mut World) {
    let Some(file) = file(world) else { return };
    match std::fs::read_to_string(&file) {
        Ok(text) => match Book::read(&text) { Ok(b) => { world.insert_resource(b); } Err(e) => error!("could not read {}: {e}", file.display()) },
        Err(_) => {}
    }
}

// ---------------------------------------------------------------- what the player has

/// Money, everywhere.
pub const COINS: &str = "coins";

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bag {
    /// In the order they were found.
    pub list: Vec<(String, u32)>,
    pub weapon: String,
    pub armor: String,
    pub shield: String,
    /// Rounds in each gun.
    pub loaded: BTreeMap<String, u32>,
    /// What the player begins with was given.
    pub begun: bool,
}
impl Bag { pub fn count(&self, item: &str) -> u32 { self.list.iter().find(|i| i.0 == item).map_or(0, |i| i.1) } }

pub fn have(world: &World, item: &str) -> u32 { if item == COINS { world.resource::<Vars>().number(COINS).max(0.0) as u32 } else { world.resource::<Bag>().count(item) } }
/// Put into the bag, and show it.
pub fn give(world: &mut World, item: &str, count: u32) { if count > 0 && !item.is_empty() { put(world, item, count); world.resource_mut::<News>().0.push((item.into(), count as i32, 0.0)); } }
fn put(world: &mut World, item: &str, count: u32) {
    if item == COINS { let mut v = world.resource_mut::<Vars>(); let n = v.number(COINS) + count as f64; v.set(COINS, n); return; }
    let mut bag = world.resource_mut::<Bag>();
    match bag.list.iter_mut().find(|i| i.0 == item) { Some(i) => i.1 += count, None => bag.list.push((item.into(), count)) }
    let sort = world.resource::<Book>().item(item).map(|i| i.sort);
    // The first weapon goes into the hand by itself.
    let mut bag = world.resource_mut::<Bag>();
    match sort { Some(Sort::Weapon) if bag.weapon.is_empty() => bag.weapon = item.into(), Some(Sort::Armor) if bag.armor.is_empty() => bag.armor = item.into(), Some(Sort::Shield) if bag.shield.is_empty() => bag.shield = item.into(), _ => {} }
}
/// Take out of the bag. False, and nothing is taken, if there are not so many.
pub fn take(world: &mut World, item: &str, count: u32) -> bool {
    if have(world, item) < count { return false; }
    if item == COINS { let mut v = world.resource_mut::<Vars>(); let n = v.number(COINS) - count as f64; v.set(COINS, n); return true; }
    let mut bag = world.resource_mut::<Bag>();
    let bag = &mut *bag;
    if let Some(i) = bag.list.iter_mut().find(|i| i.0 == item) { i.1 -= count; }
    bag.list.retain(|i| i.1 > 0);
    if bag.count(item) == 0 { for slot in [&mut bag.weapon, &mut bag.armor, &mut bag.shield] { if slot == item { slot.clear(); } } }
    true
}
/// Eat, wear or hold it, or put it away again.
pub fn use_item(world: &mut World, name: &str) {
    if have(world, name) == 0 { return; }
    let Some(item) = world.resource::<Book>().item(name).cloned() else { return };
    let slot = |slot: &mut String| if slot == name { slot.clear() } else { *slot = name.into() };
    match item.sort {
        Sort::Weapon => slot(&mut world.resource_mut::<Bag>().weapon), Sort::Armor => slot(&mut world.resource_mut::<Bag>().armor), Sort::Shield => slot(&mut world.resource_mut::<Bag>().shield),
        Sort::Food => {
            let Some(mut h) = world.query_filtered::<&mut Health, With<Player>>().iter_mut(world).next() else { return };
            if h.points >= h.most && item.heals > 0.0 && item.signal.is_empty() { say(world, "You are well already", 2.0); return; }
            h.points = (h.points + item.heals).min(h.most);
            take(world, name, 1);
        }
        Sort::Thing | Sort::Key => if item.signal.is_empty() { return },
    }
    if !item.signal.is_empty() { let by = world.query_filtered::<Entity, With<Player>>().iter(world).next(); world.write_message(Signal { name: item.signal.clone(), from: None, by }); }
    hear(world, &item.sound, None);
}
pub(crate) fn hear(world: &mut World, file: &str, at: Option<Vec3>) {
    if file.is_empty() || !world.contains_resource::<Assets<AudioSource>>() { return; }
    let s = Sound { file: file.into(), range: if at.is_some() { 30.0 } else { 0.0 }, ..default() };
    let _ = world.run_system_cached_with(|In((s, at)): In<(Sound, Vec3)>, mut sounds: Sounds| { sounds.play(&s, at, None); }, (s, at.unwrap_or_default()));
}
/// The next or the one before of the weapons in the bag.
fn next_weapon(world: &mut World, step: i32) {
    let (bag, book) = (world.resource::<Bag>(), world.resource::<Book>());
    let all: Vec<String> = bag.list.iter().map(|i| i.0.clone()).filter(|n| book.item(n).is_some_and(|i| i.sort == Sort::Weapon)).collect();
    if all.is_empty() { return; }
    let new = match all.iter().position(|n| *n == bag.weapon) { Some(i) => all[(i as i32 + step).rem_euclid(all.len() as i32) as usize].clone(), None => all[0].clone() };
    world.resource_mut::<Bag>().weapon = new;
}

// ---------------------------------------------------------------- in the level

/// Lies about and can be taken. Without a block or model of its own it looks like its item.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Loot {
    pub item: String,
    pub count: u32,
    /// By walking over it, instead of by using it.
    pub touch: bool,
    /// Turns and floats while the game runs.
    pub float: bool,
    /// Sent when it is taken.
    pub signal: String,
}
impl Default for Loot { fn default() -> Self { Self { item: COINS.into(), count: 1, touch: true, float: true, signal: String::new() } } }

/// Holds items until it is opened.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Chest {
    pub items: Vec<Stack>,
    /// The item that opens it. Empty is not locked.
    pub key: String,
    /// The key is gone afterwards.
    pub spend_key: bool,
    /// Sent when it is opened, for a lid, a sound or a script.
    pub signal: String,
    pub opened: bool,
}
/// What someone has from the start: the player at a `PlayerStart`, or what an enemy leaves behind.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Carries { pub items: Vec<Stack> }

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Shop {
    pub title: String,
    /// A count of 0 never runs out.
    pub items: Vec<Stack>,
    /// Buys from the player, for this share of the price.
    pub buys: f32,
}
impl Default for Shop { fn default() -> Self { Self { title: "Shop".into(), items: Vec::new(), buys: 0.5 } } }

/// Where recipes can be made that name this place, and those that name none.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Workbench { pub place: String }
impl Default for Workbench { fn default() -> Self { Self { place: "Forge".into() } } }

fn prepare(mut commands: Commands, new: Query<(Entity, Option<&Loot>, Option<&Chest>, Option<&Shop>, Option<&Workbench>), (Or<(With<Loot>, With<Chest>, With<Shop>, With<Workbench>)>, Without<Usable>, Without<crate::talk::Talk>)>) {
    for (e, loot, chest, shop, bench) in &new {
        let prompt = if let Some(l) = loot { if l.touch { continue; } if l.count > 1 { format!("Take {} {}", l.count, l.item) } else { format!("Take {}", l.item) } } else if chest.is_some_and(|c| c.opened) { continue } else if chest.is_some() { "Open".into() } else if let Some(s) = shop { format!("Buy at {}", s.title) } else if let Some(b) = bench { format!("Work at the {}", b.place) } else { continue };
        commands.entity(e).try_insert(Usable { prompt, ..default() });
    }
}

fn begin_with(world: &mut World) {
    if world.resource::<Bag>().begun || world.query_filtered::<(), With<Player>>().iter(world).next().is_none() { return; }
    world.resource_mut::<Bag>().begun = true;
    let items: Vec<Stack> = world.query_filtered::<&Carries, With<PlayerStart>>().iter(world).next().map(|c| c.items.clone()).unwrap_or_default();
    for s in items { put(world, &s.item, s.count.max(1)); }
}

/// Take what is used or walked over, and open what is opened.
fn pick_up(world: &mut World, mut used: Local<bevy::ecs::message::MessageCursor<Used>>) {
    let used: Vec<Entity> = used.read(world.resource::<Messages<Used>>()).map(|u| u.what).collect();
    let Some((me, here, tall)) = world.query::<(Entity, &Transform, &crate::walker::Walker, &Player)>().iter(world).next().map(|(e, t, w, _)| (e, t.translation, w.height)) else { return };
    let mut loot: Vec<(Entity, Loot, Vec3)> = Vec::new();
    for (e, l, at) in world.query::<(Entity, &Loot, &GlobalTransform)>().iter(world) {
        let d = at.translation() - here;
        if used.contains(&e) || l.touch && d.with_y(0.0).length() < 0.9 && d.y > -0.7 && d.y < tall + 0.3 { loot.push((e, l.clone(), at.translation())); }
    }
    for (e, l, at) in loot {
        give(world, &l.item, l.count.max(1));
        if !l.signal.is_empty() { world.write_message(Signal { name: l.signal.clone(), from: Some(e), by: Some(me) }); }
        let sound = world.resource::<Book>().item(&l.item).map(|i| i.sound.clone()).unwrap_or_default();
        hear(world, &sound, Some(at));
        world.despawn(e);
    }
    for e in used {
        if let Some(c) = world.get::<Chest>(e).cloned() && !c.opened {
            if !c.key.is_empty() && have(world, &c.key) == 0 { say(world, &format!("Locked. It needs: {}", c.key), 3.0); continue; }
            if !c.key.is_empty() && c.spend_key { take(world, &c.key, 1); }
            world.get_mut::<Chest>(e).unwrap().opened = true;
            if let Some(mut u) = world.get_mut::<Usable>(e) { u.ready = false; }
            if c.items.is_empty() { say(world, "Empty", 2.0); }
            for s in &c.items { let luck = chance(e.index_u32(), s.item.len() as u32, 7) * 100.0; if luck < s.chance.max(0.1) { give(world, &s.item, s.count.max(1)); } }
            if !c.signal.is_empty() { world.write_message(Signal { name: c.signal, from: Some(e), by: Some(me) }); }
        }
        if world.get::<crate::talk::Talk>(e).is_some() { continue; }
        if world.get::<Shop>(e).is_some() { open_window(world, Window::Shop(e, false)); }
        else if let Some(b) = world.get::<Workbench>(e) { let place = b.place.clone(); open_window(world, Window::Craft(place)); }
    }
}

/// Leave items on the ground around a place.
pub fn spill(world: &mut World, items: &[Stack], at: Vec3, seed: u32) {
    let mut n = 0;
    for (i, s) in items.iter().enumerate() {
        if chance(seed, i as u32, 3) * 100.0 >= s.chance.max(0.0) || s.item.is_empty() { continue; }
        let a = n as f32 * 2.4 + chance(seed, 1, 1) * 6.0;
        n += 1;
        world.spawn((Placed::default(), Name::new(s.item.clone()), Loot { item: s.item.clone(), count: s.count.max(1), ..default() }, Transform::from_translation(at + Vec3::new(a.cos(), 0.0, a.sin()) * if n == 1 { 0.0 } else { 0.7 } + Vec3::Y * 0.25)));
    }
}

// ---------------------------------------------------------------- how they look

/// Meshes and pictures of items, made when they are first needed.
#[derive(Resource, Default)]
pub struct Looks { meshes: HashMap<(Ware, [u32; 3]), Handle<Mesh>>, pictures: HashMap<(Ware, [u32; 3]), Handle<Image>>, material: Option<Handle<StandardMaterial>> }
fn key(shape: Ware, c: [f32; 3]) -> (Ware, [u32; 3]) { (shape, c.map(f32::to_bits)) }
/// What everything made here is painted with: each corner has its own colour.
pub(crate) fn paint(looks: &mut Looks, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> { looks.material.get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.55, ..default() })).clone() }
pub(crate) fn shape(looks: &mut Looks, meshes: &mut Assets<Mesh>, shape: Ware, color: [f32; 3]) -> Handle<Mesh> { looks.meshes.entry(key(shape, color)).or_insert_with(|| meshes.add(shape.build(Color::srgb_from_array(color)).mesh())).clone() }
/// The picture of an item, for screens. Also by the name `item:Sword` wherever a screen shows a picture.
pub fn picture(world: &mut World, name: &str) -> Option<Handle<Image>> {
    let (file, shape, color) = if name == COINS { (String::new(), Ware::Coin, [0.95, 0.78, 0.3]) } else { let i = world.resource::<Book>().item(name)?; (i.picture.clone(), i.shape, i.color) };
    if !file.is_empty() { return Some(world.resource::<AssetServer>().load(file)); }
    if let Some(p) = world.resource::<Looks>().pictures.get(&key(shape, color)) { return Some(p.clone()); }
    let turn = if shape.aims() { Quat::from_euler(EulerRot::XYZ, 0.25, 1.15, 0.0) } else if matches!(shape, Ware::Sword | Ware::Dagger | Ware::Axe | Ware::Hammer | Ware::Spear | Ware::Staff | Ware::Arrow | Ware::Key) { Quat::from_rotation_z(-0.75) * Quat::from_euler(EulerRot::XYZ, 0.0, if matches!(shape, Ware::Key | Ware::Arrow) { 0.3 } else { -1.2 }, 0.0) } else { Quat::from_euler(EulerRot::XYZ, 0.45, -0.6, 0.0) };
    let image = wares::photograph(&shape.build(Color::srgb_from_array(color)).mesh(), turn, 96)?;
    let h = world.resource_mut::<Assets<Image>>().add(image);
    world.resource_mut::<Looks>().pictures.insert(key(shape, color), h.clone());
    Some(h)
}

/// Shows the model of an item below the object that is the item.
#[derive(Component)]
struct ModelOf;
fn show_loot(
    mut commands: Commands, book: Res<Book>, all: Query<(Entity, Ref<Loot>, Has<crate::block::Block>, Option<&Placed>, Option<&Children>)>, models: Query<&ModelOf>,
    (mut looks, mut meshes, mut materials): (ResMut<Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>), mut removed: RemovedComponents<Loot>,
) {
    for e in removed.read() { if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(); } }
    for (e, loot, block, placed, children) in &all {
        if !loot.is_changed() && !book.is_changed() { continue; }
        for c in children.into_iter().flatten() { if models.contains(*c) { commands.entity(*c).try_despawn(); } }
        if block || placed.is_some_and(|p| !p.model.is_empty()) { continue; }
        let (model, ware, color) = if loot.item == COINS { (String::new(), Ware::Coin, [0.95, 0.78, 0.3]) } else { book.item(&loot.item).cloned().or_else(|| Item::ready().into_iter().find(|i| i.name == loot.item)).map_or((String::new(), Ware::Box, [0.5; 3]), |i| (i.model.clone(), i.shape, i.color)) };
        if model.is_empty() { commands.entity(e).try_insert((Mesh3d(shape(&mut looks, &mut meshes, ware, color)), MeshMaterial3d(paint(&mut looks, &mut materials)))); }
        else { commands.entity(e).try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(); commands.spawn((ChildOf(e), ModelOf, Placed { model }, Unsaved, Transform::default())); }
    }
}
/// Where it lay, and how long it has turned.
#[derive(Component)]
struct Floats(Transform, f32);
fn float(mut commands: Commands, new: Query<(Entity, &Loot, &Transform), (Without<Floats>, Without<avian3d::prelude::RigidBody>)>, mut all: Query<(&mut Transform, &mut Floats)>, time: Res<Time>) {
    for (e, l, t) in &new { if l.float { commands.entity(e).try_insert(Floats(*t, e.index_u32() as f32 * 0.7)); } }
    for (mut t, mut f) in &mut all { f.1 += time.delta_secs(); *t = Transform { translation: f.0.translation + Vec3::Y * (0.12 + 0.06 * (f.1 * 2.0).sin()), rotation: Quat::from_rotation_y(f.1 * 1.4) * f.0.rotation, ..f.0 }; }
}
fn sink(mut commands: Commands, mut all: Query<(Entity, &mut Transform, &Floats)>) { for (e, mut t, f) in &mut all { *t = f.0; commands.entity(e).try_remove::<Floats>(); } }

// ---------------------------------------------------------------- windows

/// The window of these that is open now.
#[derive(Clone, Debug, PartialEq)]
pub enum Window { Bag, Shop(Entity, /** Sells to it. */ bool), Craft(String), Quests }
#[derive(Resource, Default)]
struct Shown { window: Option<Window>, picked: String }
/// They share one place among the screens.
const NAME: &str = "game window";

pub fn open_window(world: &mut World, w: Window) {
    let old = world.resource_mut::<Shown>().window.replace(w.clone());
    if old != Some(w) { world.resource_mut::<Shown>().picked.clear(); }
    show_window(world);
}
/// Build the window as things stand now.
fn show_window(world: &mut World) {
    let Some(w) = world.resource::<Shown>().window.clone() else { return };
    let screen = match &w { Window::Bag => bag_screen(world), Window::Shop(e, sell) => { let Some(s) = shop_screen(world, *e, *sell) else { return }; s } Window::Craft(place) => craft_screen(world, place), Window::Quests => crate::talk::log_screen(world) };
    screen::put(world, NAME, screen);
}
fn toggle(world: &mut World, w: Window) {
    let open = world.resource::<Screens>().is_open(NAME);
    if open && world.resource::<Shown>().window.as_ref() == Some(&w) { screen::close(world, NAME); } else if open || !world.resource::<Screens>().busy() { open_window(world, w); }
}

/// What buttons of these windows ask for, and `Act::Do` in screens of your own: `bag`, `quests`, `craft`, `use Apple`.
pub fn order(world: &mut World, text: &str) {
    let (verb, rest) = text.split_once(' ').unwrap_or((text, ""));
    let from = world.resource::<Shown>().window.clone();
    match verb {
        // A button for these may be in a menu, which they then cover.
        "bag" | "quests" | "craft" => {
            let w = match verb { "bag" => Window::Bag, "quests" => Window::Quests, _ => Window::Craft(rest.into()) };
            if world.resource::<Screens>().is_open(NAME) && from.as_ref() == Some(&w) { screen::close(world, NAME); return; }
            open_window(world, w);
        }
        "sell" if rest.is_empty() => if let Some(Window::Shop(e, _)) = from { open_window(world, Window::Shop(e, true)); },
        "buy" if rest.is_empty() => if let Some(Window::Shop(e, _)) = from { open_window(world, Window::Shop(e, false)); },
        "pick" => world.resource_mut::<Shown>().picked = rest.into(),
        "use" => use_item(world, rest),
        "drop" => if world.resource::<Book>().item(rest).is_some_and(|i| i.sort != Sort::Key) && take(world, rest, 1) {
            let place = world.query_filtered::<&Transform, With<Player>>().iter(world).next().map(|t| t.translation + t.rotation * Vec3::Z * 1.1);
            // It must be taken by hand, or it would be back in the bag at once.
            if let Some(at) = place { world.spawn((Placed::default(), Name::new(rest.to_string()), Loot { item: rest.into(), count: 1, touch: false, ..default() }, Transform::from_translation(at + Vec3::Y * 0.25))); }
        },
        "buy" => if let Some(Window::Shop(e, _)) = from {
            let price = world.resource::<Book>().item(rest).map_or(0, |i| i.price);
            if have(world, COINS) < price { say(world, "Not enough coins", 2.0); return; }
            let Some(mut shop) = world.get_mut::<Shop>(e) else { return };
            let Some(i) = shop.items.iter().position(|s| s.item == rest) else { return };
            match shop.items[i].count { 0 => {} 1 => { shop.items.remove(i); } n => shop.items[i].count = n - 1 }
            take(world, COINS, price);
            give(world, rest, 1);
        },
        "sell" => if let Some(Window::Shop(e, _)) = from {
            let share = world.get::<Shop>(e).map_or(0.0, |s| s.buys);
            let price = (world.resource::<Book>().item(rest).map_or(0, |i| i.price) as f32 * share).floor() as u32;
            if price > 0 && take(world, rest, 1) { give(world, COINS, price); }
        },
        "make" => if let Some(r) = rest.parse::<usize>().ok().and_then(|i| world.resource::<Book>().recipes.get(i).cloned()) { craft(world, &r); },
        _ => warn!("nobody knows how to do '{text}'"),
    }
    if world.resource::<Screens>().is_open(NAME) { show_window(world); }
}
pub fn can_craft(world: &World, r: &Recipe) -> bool { r.needs.iter().all(|s| have(world, &s.item) >= s.count) }
pub fn craft(world: &mut World, r: &Recipe) -> bool {
    if !can_craft(world, r) { return false; }
    for s in &r.needs { take(world, &s.item, s.count); }
    give(world, &r.gives.item, r.gives.count.max(1));
    true
}

/// Parts for the windows, in the style of the book.
pub(crate) struct Kit { pub s: Style }
impl Kit {
    pub fn new(world: &World) -> Self { Self { s: world.resource::<Book>().style.clone() } }
    pub fn c(v: [f32; 4]) -> Color { Color::srgba(v[0], v[1], v[2], v[3]) }
    pub fn text(&self, text: impl Into<String>, size: f32) -> Part { Part { kind: Part2::Text, text: text.into(), text_size: size, color: Self::c(self.s.text), align: Align::Start, ..default() } }
    pub fn faint(&self, text: impl Into<String>, size: f32) -> Part { Part { color: Self::c(self.s.text).with_alpha(self.s.text[3] * 0.65), ..self.text(text, size) } }
    pub fn button(&self, text: impl Into<String>, act: Act, on: bool) -> Part {
        let c = Self::c(self.s.text);
        // What cannot be done now can still be read.
        Part { kind: if on { Part2::Button } else { Part2::Box }, text: if on { text.into() } else { String::new() }, text_size: 18.0, color: c, back: Self::c(self.s.edge).with_alpha(if on { 0.35 } else { 0.1 }), lit: self.lit(), size: Vec2::new(150.0, 36.0), radius: self.s.radius * 0.6, acts: vec![act], ..default() }
    }
    /// The accent, but so that the text on it can be read.
    fn lit(&self) -> Color {
        let (a, t) = (Self::c(self.s.accent).to_srgba(), Self::c(self.s.text).to_srgba());
        let dark = t.red * 0.3 + t.green * 0.59 + t.blue * 0.11 < 0.5;
        a.mix(&if dark { Srgba::WHITE } else { Srgba::BLACK }, if dark { 0.45 } else { 0.55 }).with_alpha(0.95).into()
    }
    pub fn off(&self, text: impl Into<String>) -> Part { Part { parts: vec![Part { anchor: Vec2::splat(0.5), ..self.faint(text, 18.0) }], ..self.button("", Act::Close, false) } }
    pub fn picture(&self, item: &str, size: f32) -> Part { Part { kind: Part2::Picture, picture: format!("item:{item}"), size: Vec2::splat(size), ..default() } }
    pub fn column(gap: f32, parts: Vec<Part>) -> Part { Part { layout: Layout::Column, gap, align: Align::Start, spread: Align::Start, parts, ..default() } }
    pub fn row(gap: f32, parts: Vec<Part>) -> Part { Part { layout: Layout::Row, gap, spread: Align::Start, parts, ..default() } }
    pub fn window(&self, title: &str, size: Vec2, right: Vec<Part>, body: Vec<Part>) -> Screen {
        let mut parts = vec![
            Part { anchor: Vec2::ZERO, at: Vec2::new(24.0, 18.0), color: Self::c(self.s.accent), ..self.text(title, 30.0) },
            Part { anchor: Vec2::new(1.0, 0.0), at: Vec2::new(-20.0, 16.0), ..Self::row(10.0, right.into_iter().chain([Part { size: Vec2::new(36.0, 36.0), ..self.button("X", Act::Close, true) }]).collect()) },
            Part { anchor: Vec2::ZERO, at: Vec2::new(24.0, 62.0), size: Vec2::new(size.x - 48.0, 1.0), back: Self::c(self.s.edge), ..default() },
        ];
        parts.extend(body);
        let mut s = Screen { shade: Color::srgba(0.0, 0.0, 0.0, 0.45), pause: true, takes_input: true, escape: true, enter: Enter::Rise, font: self.s.font.clone(), click: self.s.click.clone(), parts: vec![Part { size, back: Self::c(self.s.back), border: if self.s.picture.is_empty() { 1.5 } else { 0.0 }, edge: Self::c(self.s.edge), radius: self.s.radius, picture: self.s.picture.clone(), slice: self.s.slice, parts, ..default() }], ..default() };
        s.number();
        s
    }
    pub fn coins(&self, world: &World) -> Part { Self::row(6.0, vec![self.picture(COINS, 26.0), self.text(have(world, COINS).to_string(), 20.0)]) }
    /// A list that can be longer than its room.
    pub fn list(&self, at: Vec2, size: Vec2, parts: Vec<Part>) -> Part { Part { anchor: Vec2::ZERO, at, size, scroll: true, ..Self::column(6.0, parts) } }
    fn line(&self, wide: f32, item: &str, title: String, about: String, end: Part) -> Part {
        // Long words go on below and not under the button.
        let room = Vec2::new(wide - 68.0 - 176.0, 0.0);
        Part { size: Vec2::new(wide, 64.0), back: Self::c(self.s.text).with_alpha(0.05), radius: self.s.radius * 0.6, parts: vec![
            Part { anchor: Vec2::new(0.0, 0.5), at: Vec2::new(8.0, 0.0), ..self.picture(item, 48.0) },
            Part { anchor: Vec2::new(0.0, 0.5), at: Vec2::new(68.0, 0.0), ..Self::column(1.0, if about.is_empty() { vec![self.text(title, 19.0)] } else { vec![self.text(title, 19.0), Part { size: room, ..self.faint(about, 14.0) }] }) },
            Part { anchor: Vec2::new(1.0, 0.5), at: Vec2::new(-10.0, 0.0), ..end },
        ], ..default() }
    }
}

fn bag_screen(world: &mut World) -> Screen {
    let k = Kit::new(world);
    let bag = world.resource::<Bag>().clone();
    let book = world.resource::<Book>();
    let mut picked = world.resource::<Shown>().picked.clone();
    if bag.count(&picked) == 0 { picked = bag.list.first().map(|i| i.0.clone()).unwrap_or_default(); }
    let slots = bag.list.iter().map(|(name, count)| {
        let worn = [&bag.weapon, &bag.armor, &bag.shield].contains(&name);
        let mut parts = vec![k.picture(name, 58.0)];
        if *count > 1 { parts.push(Part { anchor: Vec2::ONE, at: Vec2::new(-5.0, -2.0), shadow: true, ..k.text(count.to_string(), 16.0) }); }
        if worn { parts.push(Part { anchor: Vec2::ZERO, at: Vec2::new(5.0, 5.0), size: Vec2::splat(9.0), radius: 5.0, back: Kit::c(k.s.accent), ..default() }); }
        Part { size: Vec2::splat(76.0), border: if *name == picked { 2.0 } else { 1.0 }, edge: if *name == picked { Kit::c(k.s.accent) } else { Kit::c(k.s.edge).with_alpha(0.6) }, parts, ..k.button("", Act::Do(format!("pick {name}")), true) }
    }).collect();
    let grid = Part { layout: Layout::Grid(6), gap: 8.0, align: Align::Start, spread: Align::Start, anchor: Vec2::ZERO, at: Vec2::new(24.0, 78.0), size: Vec2::new(506.0, 430.0), scroll: true, parts: slots, ..default() };
    let mut body = vec![grid];
    if bag.list.is_empty() { body.push(Part { anchor: Vec2::ZERO, at: Vec2::new(24.0, 90.0), ..k.faint("Nothing yet", 20.0) }); }
    if let Some(i) = book.item(&picked) {
        let worn = [&bag.weapon, &bag.armor, &bag.shield].contains(&&picked);
        let verb = match i.sort { Sort::Weapon => if worn { "Put away" } else { "Take in hand" }, Sort::Armor | Sort::Shield => if worn { "Take off" } else { "Wear" }, Sort::Food => "Use", _ => "Use" };
        let usable = !matches!(i.sort, Sort::Thing | Sort::Key) || !i.signal.is_empty();
        let mut buttons = Vec::new();
        if usable { buttons.push(Part { size: Vec2::new(134.0, 36.0), ..k.button(verb, Act::Do(format!("use {picked}")), true) }); }
        if i.sort != Sort::Key { buttons.push(Part { size: Vec2::new(120.0, 36.0), ..k.button("Drop", Act::Do(format!("drop {picked}")), true) }); }
        body.push(Part { anchor: Vec2::new(1.0, 0.0), at: Vec2::new(-24.0, 78.0), size: Vec2::new(290.0, 430.0), pad: 14.0, back: Kit::c(k.s.text).with_alpha(0.05), radius: k.s.radius, ..Kit::column(10.0, vec![
            Part { spread: Align::Center, size: Vec2::new(262.0, 130.0), ..Kit::row(0.0, vec![k.picture(&picked, 120.0)]) }, k.text(i.name.clone(), 24.0), Part { size: Vec2::new(262.0, 0.0), ..k.faint(i.about.clone(), 16.0) }, Part { color: Kit::c(k.s.accent), size: Vec2::new(262.0, 0.0), ..k.text(i.stats(), 16.0) }, Kit::row(8.0, buttons),
        ]) });
    }
    k.window("Bag", Vec2::new(860.0, 530.0), vec![k.coins(world)], body)
}
fn shop_screen(world: &mut World, e: Entity, sell: bool) -> Option<Screen> {
    let k = Kit::new(world);
    let shop = world.get::<Shop>(e)?.clone();
    let book = world.resource::<Book>();
    let money = have(world, COINS);
    let mut lines = Vec::new();
    if sell {
        for (name, count) in &world.resource::<Bag>().list {
            let Some(i) = book.item(name) else { continue };
            let price = (i.price as f32 * shop.buys).floor() as u32;
            if price == 0 || i.sort == Sort::Key { continue; }
            lines.push(k.line(690.0, name, format!("{name}  x{count}"), i.stats(), k.button(format!("Sell for {price}"), Act::Do(format!("sell {name}")), true)));
        }
    } else { for s in &shop.items {
        let Some(i) = book.item(&s.item) else { continue };
        let title = if s.count > 0 { format!("{}  ({} left)", i.name, s.count) } else { i.name.clone() };
        let about = [i.about.clone(), i.stats()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("   ");
        lines.push(k.line(690.0, &i.name, title, about, if money >= i.price { k.button(format!("Buy for {}", i.price), Act::Do(format!("buy {}", i.name)), true) } else { k.off(format!("Costs {}", i.price)) }));
    } }
    if lines.is_empty() { lines.push(k.faint(if sell { "You have nothing that is wanted here" } else { "Sold out" }, 18.0)); }
    let mut right = vec![k.coins(world)];
    if shop.buys > 0.0 { right.insert(0, Part { size: Vec2::new(128.0, 36.0), ..if sell { k.button("Buy", Act::Do("buy".into()), true) } else { k.button("Sell", Act::Do("sell".into()), true) } }); }
    Some(k.window(&shop.title, Vec2::new(740.0, 560.0), right, vec![k.list(Vec2::new(24.0, 78.0), Vec2::new(692.0, 460.0), lines)]))
}
fn craft_screen(world: &mut World, place: &str) -> Screen {
    let k = Kit::new(world);
    let book = world.resource::<Book>();
    let mut lines: Vec<Part> = book.recipes.iter().enumerate().filter(|(_, r)| r.place.is_empty() || r.place == place).map(|(i, r)| {
        let needs = r.needs.iter().map(|s| format!("{} {}/{}", s.item, have(world, &s.item), s.count)).collect::<Vec<_>>().join(",   ");
        let title = if r.gives.count > 1 { format!("{}  x{}", r.gives.item, r.gives.count) } else { r.gives.item.clone() };
        k.line(690.0, &r.gives.item, title, needs, if can_craft(world, r) { k.button("Make", Act::Do(format!("make {i}")), true) } else { k.off("Missing") })
    }).collect();
    if lines.is_empty() { lines.push(k.faint("Nothing can be made here", 18.0)); }
    k.window(if place.is_empty() { "Make" } else { place }, Vec2::new(740.0, 560.0), vec![], vec![k.list(Vec2::new(24.0, 78.0), Vec2::new(692.0, 460.0), lines)])
}

fn keys(world: &mut World) {
    if world.resource::<Book>().items.is_empty() && world.resource::<Book>().quests.is_empty() { return; }
    let Ok([bag, quests, next, back]) = world.run_system_cached(|controls: Controls| ["bag", "quests", "next weapon", "last weapon"].map(|a| controls.just_pressed(a))) else { return };
    // An open window hides the keys from the game, so its own key is asked for separately.
    let open = world.resource::<Screens>().is_open(NAME);
    let again = open && !world.get_resource::<stillwood::menu::Menu>().is_some_and(|m| m.open) && match &world.resource::<Shown>().window { Some(Window::Bag) => raw(world, "bag"), Some(Window::Quests) => raw(world, "quests"), _ => false };
    if again { screen::close(world, NAME); return; }
    if bag { toggle(world, Window::Bag); }
    if quests && !world.resource::<Book>().quests.is_empty() { toggle(world, Window::Quests); }
    if next || back { next_weapon(world, if next { 1 } else { -1 }); }
}
pub(crate) fn raw(world: &World, action: &str) -> bool {
    use crate::input::{Bindings, Button};
    world.resource::<Bindings>().0.get(action).is_some_and(|l| l.iter().any(|b| match b { Button::Key(k) => world.resource::<ButtonInput<KeyCode>>().just_pressed(*k), Button::Mouse(m) => world.resource::<ButtonInput<MouseButton>>().just_pressed(*m), _ => false }))
}

// ---------------------------------------------------------------- news

/// What was just found: item, how many, seconds shown.
#[derive(Resource, Default)]
pub struct News(pub Vec<(String, i32, f32)>);
#[derive(Component)]
struct NewsList(usize);
fn news(world: &mut World) {
    let dt = world.resource::<Time<bevy::time::Real>>().delta_secs();
    let mut n = world.resource_mut::<News>();
    // The same again counts up.
    let mut i = 0;
    while i < n.0.len() { if let Some(j) = (0..i).find(|j| n.0[*j].0 == n.0[i].0) { let more = n.0.remove(i).1; n.0[j].1 += more; n.0[j].2 = 0.0; } else { i += 1; } }
    n.0.iter_mut().for_each(|l| l.2 += dt);
    n.0.retain(|l| l.2 < 3.5);
    let lines = n.0.clone();
    let stamp = lines.iter().fold(lines.len(), |h, l| h.wrapping_mul(31).wrapping_add(l.0.len() * 7 + l.1 as usize));
    let old: Vec<(Entity, usize)> = world.query::<(Entity, &NewsList)>().iter(world).map(|(e, l)| (e, l.0)).collect();
    if old.iter().any(|o| o.1 == stamp) && !lines.is_empty() || lines.is_empty() && old.is_empty() { return; }
    for (e, _) in old { world.despawn(e); }
    if lines.is_empty() { return; }
    let root = world.spawn((NewsList(stamp), DespawnOnExit(Mode::Play), Node { position_type: PositionType::Absolute, right: px(24), top: percent(38), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(6), ..default() })).id();
    for (item, count, _) in lines {
        let image = picture(world, &item);
        let row = world.spawn((ChildOf(root), Node { align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(10), px(4)), border_radius: BorderRadius::all(px(6)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)))).id();
        if let Some(image) = image { world.spawn((ChildOf(row), ImageNode { image, ..default() }, Node { width: px(28), height: px(28), ..default() })); }
        world.spawn((ChildOf(row), Text(if count == 1 { item } else { format!("{item}  x{count}") }), TextFont { font_size: FontSize::Px(18.0), ..default() }));
    }
}

/// For texts and conditions: `item:Apple`, `weapon`, `armor`, `shield`.
pub(crate) fn values(world: &World, all: &mut HashMap<String, String>) {
    let Some(bag) = world.get_resource::<Bag>() else { return };
    for (n, c) in &bag.list { all.insert(format!("item:{n}"), c.to_string()); }
    for (n, v) in [("weapon", &bag.weapon), ("armor", &bag.armor), ("shield", &bag.shield)] { if !v.is_empty() { all.insert(n.into(), v.clone()); } }
    if let Some(w) = world.get_resource::<Book>().and_then(|b| b.item(&bag.weapon)).map(|i| &i.weapon).filter(|w| !w.ammo.is_empty()) {
        all.insert("ammo".into(), bag.count(&w.ammo).to_string());
        all.insert("loaded".into(), bag.loaded.get(&bag.weapon).copied().unwrap_or(w.magazine).to_string());
    }
}

fn forget(mut bag: ResMut<Bag>, mut news: ResMut<News>, editor: Option<Res<EditorPresent>>, mut shown: ResMut<Shown>) { if editor.is_some() { *bag = default(); } news.0.clear(); shown.window = None; }

pub(crate) struct ItemsPlugin;
impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Book>().init_resource::<Bag>().init_resource::<News>().init_resource::<Looks>().init_resource::<Shown>()
            .game_component::<Loot>().game_component::<Chest>().game_component::<Carries>().game_component::<Shop>().game_component::<Workbench>()
            .add_systems(PreStartup, load)
            .add_systems(Update, (show_loot.before(KitSystems::Prepare), (prepare, begin_with).chain().in_set(KitSystems::Prepare).after(crate::player::arrive), float.in_set(KitSystems::Move), (pick_up, keys, news).chain().in_set(KitSystems::React)))
            .add_systems(OnExit(Mode::Play), (forget, sink));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_names_reach_every_text() {
        let known = ["Key".to_string(), "Key of iron".into()];
        assert_eq!(in_text("Has {item:Key} and {item:Key of iron}", "Key", "Ring", &known), "Has {item:Ring} and {item:Key of iron}");
        let mut b = Book::default();
        b.add_ready(&["Bow".into(), "no such thing".into()]);
        assert!(b.item("Bow").is_some() && b.item(&Item::ready().into_iter().find(|i| i.name == "Bow").unwrap().weapon.ammo).is_some(), "arrows come with the bow");
        let count = b.items.len();
        b.add_ready(&["Bow".into()]);
        assert_eq!(b.items.len(), count);
        b.recipes.push(Recipe { gives: Stack::new("Bow", 1), ..default() });
        b.rename("Bow", "Long bow");
        assert!(b.item("Bow").is_none() && b.recipes.last().unwrap().gives.item == "Long bow");
    }
    #[test]
    fn what_objects_name_is_in_the_book() {
        let mut w = World::new();
        w.insert_resource(Book { items: vec![], quests: vec![], recipes: vec![], ..default() });
        let e = w.spawn((Loot { item: "Sword".into(), ..default() }, Carries { items: vec![Stack::new("Key", 1), Stack::new(COINS, 5)] })).id();
        assert!(stock(&mut w, &[e]) >= 2);
        assert_eq!(stock(&mut w, &[e]), 0, "only once");
        assert!(w.resource::<Book>().item("Sword").is_some() && w.resource::<Book>().item("Key").is_some());
    }
}
