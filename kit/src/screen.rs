//! Screens: menus, displays, dialogues and everything else that lies over the picture. They are made in the editor and
//! kept as text files in the folder `screens` of the assets. A `ShowScreen` in a level shows one; so does `open`.
//!
//! A screen is a tree of parts. Buttons do something by themselves, such as going to a level, or send a `Signal`.
//! Texts name values in braces: `Coins: {coins}` shows what `Vars` knows by that name, `{health}` the player's health.
use crate::{flat::{Shared, walk::Hero}, input::{Bindings, Button as Key}, logic::{Health, Signal}, player::Player, save::{self, Vars}, sound::{Sound, Sounds}};
use bevy::{
    input::{gamepad::Gamepad, keyboard::KeyboardInput, mouse::MouseWheel, ButtonState}, platform::collections::HashMap, prelude::*, sprite::{BorderRect, TextureSlicer},
    ui::{ComputedNode, UiGlobalTransform, widget::NodeImageMode}, window::PrimaryWindow,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use stillwood::{Engine, menu::Menu, prelude::*};

// ---------------------------------------------------------------- what a screen is

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// The size it was made for. On other windows everything grows and shrinks along, and what is tied to an edge stays there.
    pub size: Vec2,
    /// Laid over the game.
    #[serde(with = "hex")]
    pub shade: Color,
    /// The game stands still meanwhile.
    pub pause: bool,
    /// Takes the mouse and the keys from the game. For menus, not for displays.
    pub takes_input: bool,
    /// Escape closes it.
    pub escape: bool,
    pub font: String,
    /// The sound of its buttons.
    pub click: String,
    pub enter: Enter,
    pub parts: Vec<Part>,
}
impl Default for Screen {
    fn default() -> Self { Self { size: Vec2::new(1280.0, 720.0), shade: Color::NONE, pause: false, takes_input: false, escape: false, font: String::new(), click: String::new(), enter: Enter::AtOnce, parts: Vec::new() } }
}

/// How it comes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Enter { #[default] AtOnce, Rise, Drop, Left, Grow }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind { #[default] Box, Text, Picture, Button, Bar, Slider, Switch, Field }
impl Kind {
    pub const ALL: [Self; 8] = [Self::Box, Self::Text, Self::Picture, Self::Button, Self::Bar, Self::Slider, Self::Switch, Self::Field];
    fn listens(self) -> bool { matches!(self, Self::Button | Self::Slider | Self::Switch | Self::Field) }
}

/// Where the parts inside of a part go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    /// Each has a place of its own.
    #[default]
    Free,
    Row,
    Column,
    Grid(u16),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align { Start, #[default] Center, End }

/// What a button does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Act {
    /// For everything in the level that listens for this name.
    Signal(String),
    /// Another screen on top.
    Open(String),
    /// Another screen instead of this one.
    Switch(String),
    Close,
    /// Go to a level and keep all numbers.
    Level(String),
    /// Go to a level with all numbers forgotten.
    NewGame(String),
    Save(String),
    Load(String),
    /// The menu with picture and sound settings.
    Settings,
    Set(String, String),
    Add(String, f32),
    /// Something the game knows how to do: `bag`, `quests`, `craft`, `use Apple`.
    Do(String),
    Quit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// Known only while the program runs.
    #[serde(skip)]
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    /// Which point of its surroundings the part is tied to with the same point of its own: 0 is left or top, 1 right or bottom.
    pub anchor: Vec2,
    /// From there, to the right and down.
    pub at: Vec2,
    /// 0 is as large as what is inside.
    pub size: Vec2,
    /// As wide or high as its surroundings, less `at` on both sides.
    pub fill: (bool, bool),
    pub layout: Layout,
    pub gap: f32,
    pub pad: f32,
    pub align: Align,
    /// Along a row or column.
    pub spread: Align,
    /// Can be moved with the wheel when there is more in it than fits.
    pub scroll: bool,
    /// Of text, of pictures, and of what is filled in bars.
    #[serde(with = "hex")]
    pub color: Color,
    #[serde(with = "hex")]
    pub back: Color,
    /// The background of a button while it is chosen. Transparent makes `back` lighter.
    #[serde(with = "hex")]
    pub lit: Color,
    pub border: f32,
    #[serde(with = "hex")]
    pub edge: Color,
    pub radius: f32,
    pub text: String,
    pub text_size: f32,
    pub shadow: bool,
    /// Instead of that of the screen.
    pub font: String,
    /// A file, as the picture itself or as the background.
    pub picture: String,
    /// Pixels at the sides of the picture that keep their size, for frames.
    pub slice: f32,
    /// Pixels stay sharp.
    pub sharp: bool,
    /// The number or text that bars show, and that sliders, switches and fields change. `setting:volume` is a setting.
    pub value: String,
    pub least: f32,
    /// A number, or the name of one.
    pub most: String,
    pub acts: Vec<Act>,
    /// Only shown while this is so: `key`, `!key`, `coins >= 10`.
    pub when: String,
    /// Moves all the time, and how fast and how much, where 1 is usual.
    pub moves: Moves,
    pub pace: f32,
    pub much: f32,
    pub parts: Vec<Part>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Moves { #[default] No, /** Grows and shrinks. */ Pulse, /** Up and down. */ Bob, /** From side to side. */ Sway, Spin, /** To and fro, like a sign. */ Rock, Shake, /** Comes and goes. */ Blink }
impl Moves {
    pub const ALL: [(Self, &str); 8] = [(Self::No, "Stands still"), (Self::Pulse, "Pulses"), (Self::Bob, "Up and down"), (Self::Sway, "Side to side"), (Self::Spin, "Spins"), (Self::Rock, "Rocks"), (Self::Shake, "Shakes"), (Self::Blink, "Blinks")];
    /// Shift in pixels, size, turn, and whether it is seen.
    pub fn at(self, t: f32, much: f32) -> (Vec2, f32, f32, bool) {
        let (s, w) = ((t * std::f32::consts::TAU * 0.5).sin(), |k: f32| (t * k).sin() * 0.6 + (t * k * 2.3 + 1.0).sin() * 0.4);
        match self {
            Self::No => (Vec2::ZERO, 1.0, 0.0, true), Self::Pulse => (Vec2::ZERO, 1.0 + s * 0.06 * much, 0.0, true), Self::Bob => (Vec2::Y * s * 8.0 * much, 1.0, 0.0, true), Self::Sway => (Vec2::X * s * 12.0 * much, 1.0, 0.0, true),
            Self::Spin => (Vec2::ZERO, 1.0, t * std::f32::consts::TAU * 0.25, true), Self::Rock => (Vec2::ZERO, 1.0, s * 0.1 * much, true), Self::Shake => (Vec2::new(w(31.0), w(37.0)) * 3.0 * much, 1.0, w(29.0) * 0.015 * much, true), Self::Blink => (Vec2::ZERO, 1.0, 0.0, s > -0.3),
        }
    }
}
impl Default for Part {
    fn default() -> Self {
        Self {
            id: 0, name: String::new(), kind: Kind::Box, anchor: Vec2::splat(0.5), at: Vec2::ZERO, size: Vec2::ZERO, fill: (false, false), layout: Layout::Free, gap: 0.0, pad: 0.0, align: Align::Center, spread: Align::Center, scroll: false,
            color: Color::WHITE, back: Color::NONE, lit: Color::NONE, border: 0.0, edge: Color::WHITE, radius: 0.0, text: String::new(), text_size: 22.0, shadow: false, font: String::new(),
            picture: String::new(), slice: 0.0, sharp: false, value: String::new(), least: 0.0, most: "100".into(), acts: Vec::new(), when: String::new(), moves: Moves::No, pace: 1.0, much: 1.0, parts: Vec::new(),
        }
    }
}

/// Colours as `#rrggbbaa`, which people can read.
mod hex {
    use bevy::prelude::*;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(c: &Color, s: S) -> Result<S::Ok, S::Error> { let [r, g, b, a] = c.to_srgba().to_u8_array(); s.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}{a:02x}")) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color, D::Error> { let text = String::deserialize(d)?; Srgba::hex(&text).map(Color::Srgba).map_err(|e| serde::de::Error::custom(format!("'{text}' is not a colour: {e}"))) }
}

impl Screen {
    pub fn read(text: &str) -> Result<Self, String> {
        let mut s: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        s.number();
        Ok(s)
    }
    /// What is as usual is left out.
    pub fn write(&self) -> String {
        let pretty = |v: &Part| ron::ser::to_string_pretty(v, default()).expect("parts can be written");
        let usual = pretty(&Part::default());
        let usual: Vec<&str> = usual.lines().map(str::trim).filter(|l| l.ends_with(',')).collect();
        ron::ser::to_string_pretty(self, default()).expect("screens can be written").lines().filter(|l| l.starts_with("    ") && !l.starts_with("     ") || !usual.contains(&l.trim())).map(|l| format!("{l}\n")).collect()
    }
    /// Give a number to every part that has none, or one that is taken.
    pub fn number(&mut self) {
        fn go(parts: &mut [Part], seen: &mut Vec<u32>, next: &mut u32) {
            for p in parts { if p.id == 0 || seen.contains(&p.id) { p.id = *next; *next += 1; } seen.push(p.id); go(&mut p.parts, seen, next); }
        }
        let mut next = self.all().iter().map(|p| p.0.id).max().unwrap_or(0) + 1;
        go(&mut self.parts, &mut Vec::new(), &mut next);
    }
    /// Every part with how deep it is, in the order they are drawn.
    pub fn all(&self) -> Vec<(&Part, usize)> {
        fn go<'a>(parts: &'a [Part], deep: usize, out: &mut Vec<(&'a Part, usize)>) { for p in parts { out.push((p, deep)); go(&p.parts, deep + 1, out); } }
        let mut out = Vec::new();
        go(&self.parts, 0, &mut out);
        out
    }
    pub fn part(&self, id: u32) -> Option<&Part> { self.all().into_iter().map(|p| p.0).find(|p| p.id == id) }
    pub fn part_mut(&mut self, id: u32) -> Option<&mut Part> {
        fn go(parts: &mut [Part], id: u32) -> Option<&mut Part> { for p in parts { if p.id == id { return Some(p); } if let Some(p) = go(&mut p.parts, id) { return Some(p); } } None }
        go(&mut self.parts, id)
    }
    /// The part around this one. None at the top.
    pub fn around(&self, id: u32) -> Option<&Part> { self.all().into_iter().map(|p| p.0).find(|p| p.parts.iter().any(|c| c.id == id)) }
    /// The list that this part is in, and where in it.
    pub fn list(&mut self, id: u32) -> Option<(&mut Vec<Part>, usize)> {
        fn go(parts: &mut Vec<Part>, id: u32) -> Option<(&mut Vec<Part>, usize)> {
            if let Some(i) = parts.iter().position(|p| p.id == id) { return Some((parts, i)); }
            parts.iter_mut().find_map(|p| go(&mut p.parts, id))
        }
        go(&mut self.parts, id)
    }
    pub fn take(&mut self, id: u32) -> Option<Part> { let (list, i) = self.list(id)?; Some(list.remove(i)) }
}

pub fn file(world: &World, name: &str) -> PathBuf { world.resource::<Engine>().assets.join("screens").join(format!("{name}.ron")) }
/// Screens that were changed in the editor but not saved yet. Play shows them as they are now.
#[derive(Resource, Default)]
pub struct Drafts(pub HashMap<String, Screen>);
pub fn load(world: &World, name: &str) -> Result<Screen, String> {
    if let Some(s) = world.get_resource::<Drafts>().and_then(|d| d.0.get(name)) { return Ok(s.clone()); }
    let file = file(world, name);
    std::fs::read_to_string(&file).map_err(|e| e.to_string()).and_then(|t| Screen::read(&t)).map_err(|e| format!("could not read the screen {}: {e}", file.display()))
}

// ---------------------------------------------------------------- values

/// What texts, bars and conditions can ask for.
pub struct Values(HashMap<String, String>);
impl Values {
    /// Everything there is now.
    pub fn new(world: &mut World) -> Self {
        let mut all: HashMap<String, String> = world.get_resource::<Vars>().map(|v| v.0.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        if let Some(h) = world.query_filtered::<&Health, Or<(With<Player>, With<Hero>)>>().iter(world).next() {
            all.insert("health".into(), format!("{}", h.points.max(0.0).ceil()));
            all.insert("most health".into(), format!("{}", h.most));
        }
        if let Some(name) = world.resource::<Level>().path.as_ref().and_then(|p| p.file_stem()?.to_str()) { all.insert("level".into(), name.into()); }
        if let Some(b) = world.get_resource::<Bindings>() { for (action, list) in &b.0 { if let Some(k) = list.first() { all.insert(format!("key:{action}"), k.label()); } } }
        crate::items::values(world, &mut all);
        crate::talk::values(world, &mut all);
        if let Some(l) = world.get_resource::<crate::language::Languages>() { let own = world.get_resource::<crate::items::Book>().map_or("English", crate::language::original); all.insert("language".into(), l.now().unwrap_or(own).into()); all.insert("languages".into(), l.list.len().to_string()); }
        let settings = world.resource::<Settings>();
        for e in stillwood::settings::ENTRIES { all.insert(format!("setting:{}", e.key), format!("{}", (e.get)(settings))); }
        Self(all)
    }
    pub fn text(&self, name: &str) -> &str { self.0.get(name.trim()).map_or("", String::as_str) }
    /// A number, or the name of one.
    pub fn number(&self, name: &str) -> f32 { let name = name.trim(); name.parse().or_else(|_| self.text(name).parse()).unwrap_or(0.0) }
    /// The text with every `{name}` replaced.
    pub fn fill(&self, text: &str) -> String {
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, after)) = rest.split_once('{') {
            out.push_str(before);
            let Some((name, after)) = after.split_once('}') else { out.push('{'); rest = after; continue };
            let v = self.text(name);
            // Numbers that have not been counted yet are 0.
            out.push_str(if v.is_empty() { "0" } else { v });
            rest = after;
        }
        out + rest
    }
    pub fn holds(&self, rule: &str) -> bool {
        let rule = rule.trim();
        if rule.is_empty() { return true; }
        for (sign, test) in [(">=", (|a, b| a >= b) as fn(f32, f32) -> bool), ("<=", |a, b| a <= b), ("!=", |a, b| a != b), (">", |a, b| a > b), ("<", |a, b| a < b), ("=", |a, b| a == b)] {
            let Some((a, b)) = rule.split_once(sign) else { continue };
            // Words are only the same or not.
            let (x, y) = (self.text(a), b.trim().trim_start_matches('=').trim());
            if y.parse::<f32>().is_err() && self.0.get(y).is_none() && matches!(sign, "=" | "!=") { return (x == y) == (sign == "="); }
            return test(self.number(a), self.number(y));
        }
        let there = |name: &str| { let v = self.text(name); !v.is_empty() && v != "0" && v != "false" };
        rule.strip_prefix('!').map_or_else(|| there(rule), |r| !there(r))
    }
}

// ---------------------------------------------------------------- building

/// The entity of a part, by its number.
#[derive(Component, Clone, Copy, Debug)]
pub struct PartOf { pub id: u32, pub screen: Entity }
/// The uppermost node of a screen.
#[derive(Component)]
pub struct ScreenRoot;
/// What changes while a screen is shown.
#[derive(Component, Clone)]
struct Live { kind: Kind, text: String, value: String, least: f32, most: String, when: String, label: Option<Entity>, fill: Option<Entity>, back: Color, lit: Color }

/// Where a screen goes: its upper left corner in the window, its size there, and how much larger than made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub at: Vec2, pub size: Vec2, pub scale: f32 }
impl Place {
    /// All of a window.
    pub fn whole(window: Vec2, screen: &Screen) -> Self { let s = screen.size.max(Vec2::ONE); Self { at: Vec2::ZERO, size: window, scale: (window / s).min_element().max(0.05) } }
}

fn flex(a: Align) -> (JustifyContent, AlignItems) { match a { Align::Start => (JustifyContent::FlexStart, AlignItems::FlexStart), Align::Center => (JustifyContent::Center, AlignItems::Center), Align::End => (JustifyContent::FlexEnd, AlignItems::FlexEnd) } }
fn tied(a: f32) -> Align { if a < 0.25 { Align::Start } else if a > 0.75 { Align::End } else { Align::Center } }

#[derive(Component)]
struct Moving { moves: Moves, pace: f32, much: f32, base: Vec2, age: f32 }
fn sway(mut all: Query<(&mut Moving, &mut UiTransform)>, time: Res<Time<bevy::time::Real>>) {
    for (mut m, mut t) in &mut all {
        m.age += time.delta_secs() * m.pace;
        let (shift, size, turn, seen) = m.moves.at(m.age, m.much);
        // Blinking has no size instead of being hidden, which `when` already decides.
        *t = UiTransform { translation: Val2::px(m.base.x + shift.x, m.base.y + shift.y), scale: Vec2::splat(if seen { size } else { 0.0 }), rotation: Rot2::radians(turn) };
    }
}

/// Build a screen from nodes. Its parts are found by `PartOf`.
pub fn build(world: &mut World, screen: &Screen, place: Place, order: i32, values: &Values) -> Entity {
    let root = world.spawn((ScreenRoot, Unsaved, GlobalZIndex(order), BackgroundColor(screen.shade), Node {
        position_type: PositionType::Absolute, left: px(place.at.x), top: px(place.at.y), width: px(place.size.x), height: px(place.size.y), overflow: Overflow::clip(), ..default()
    })).id();
    let make = Make { screen, root, scale: place.scale, values };
    for p in &screen.parts { make.part(world, root, p, Layout::Free); }
    root
}

struct Make<'a> { screen: &'a Screen, root: Entity, scale: f32, values: &'a Values }
impl Make<'_> {
    fn words(&self, world: &World, p: &Part, text: String) -> impl Bundle + use<> {
        let font = if p.font.is_empty() { &self.screen.font } else { &p.font };
        let source = if font.is_empty() { FontSource::default() } else { FontSource::Handle(world.resource::<AssetServer>().load(font.clone())) };
        let justify = match p.align { Align::Start => Justify::Left, Align::Center => Justify::Center, Align::End => Justify::Right };
        (Text(text), TextFont { font: source, font_size: FontSize::Px((p.text_size * self.scale).max(1.0)), ..default() }, TextColor(p.color), TextLayout::justify(justify),
            TextShadow { offset: Vec2::splat((p.text_size * 0.06 * self.scale).max(1.0)), color: if p.shadow { Color::srgba(0.0, 0.0, 0.0, 0.75) } else { Color::NONE } })
    }
    fn part(&self, world: &mut World, parent: Entity, p: &Part, within: Layout) {
        let s = self.scale;
        let free = within == Layout::Free;
        let main = match within { Layout::Row => p.fill.0, Layout::Column => p.fill.1, _ => false };
        let length = |size: f32, fill: bool, off: f32| if free && fill { (percent(100), px(off * s)) } else if size > 0.0 { (px(size * s), px(0)) } else { (Val::Auto, px(0)) };
        let ((width, x), (height, y)) = (length(p.size.x, p.fill.0, p.at.x), length(p.size.y, p.fill.1, p.at.y));
        let text_only = p.kind == Kind::Text;
        let (justify, _) = flex(p.spread);
        let (_, align) = flex(p.align);
        // The knob of a slider needs no room, and a bare line none for text.
        let labelled = matches!(p.kind, Kind::Button | Kind::Field);
        let mut node = Node {
            width: if free && p.fill.0 { Val::Auto } else { width }, height: if free && p.fill.1 { Val::Auto } else { height }, margin: UiRect { left: x, right: x, top: y, bottom: y },
            flex_grow: if main || free && p.fill.0 { 1.0 } else { 0.0 }, flex_shrink: 0.0,
            align_self: if free && p.fill.1 || within == Layout::Row && p.fill.1 || within == Layout::Column && p.fill.0 { AlignSelf::Stretch } else { AlignSelf::Auto },
            border: UiRect::all(px(p.border * s)), padding: UiRect::all(px(p.pad * s)), border_radius: BorderRadius::all(px(p.radius * s)),
            justify_content: if labelled && p.layout == Layout::Free { flex(p.align).0 } else { justify }, align_items: if labelled && p.layout == Layout::Free { AlignItems::Center } else { align },
            row_gap: px(p.gap * s), column_gap: px(p.gap * s), ..default()
        };
        match p.layout {
            Layout::Column => node.flex_direction = FlexDirection::Column,
            Layout::Grid(n) => { node.display = Display::Grid; node.grid_template_columns = RepeatedGridTrack::auto(n.max(1)); node.justify_items = match p.align { Align::Start => JustifyItems::Start, Align::Center => JustifyItems::Center, Align::End => JustifyItems::End }; }
            _ => {}
        }
        if p.scroll { node.overflow = Overflow::scroll_y(); node.flex_shrink = 1.0; }
        if !text_only && p.kind != Kind::Picture && p.kind != Kind::Box && p.size == Vec2::ZERO && !labelled { node.min_width = px(20.0 * s); node.min_height = px(20.0 * s); }
        // Free parts hang in a frame as large as their surroundings, which ties them to its sides.
        let holder = if free {
            world.spawn((ChildOf(parent), Node { position_type: PositionType::Absolute, left: px(0), top: px(0), right: px(0), bottom: px(0), justify_content: flex(tied(p.anchor.x)).0, align_items: flex(tied(p.anchor.y)).1, ..default() })).id()
        } else { parent };
        let off = Vec2::new(if p.fill.0 { 0.0 } else { p.at.x }, if p.fill.1 { 0.0 } else { p.at.y }) * s;
        let mut e = world.spawn((ChildOf(holder), PartOf { id: p.id, screen: self.root }, node, BackgroundColor(p.back), BorderColor::all(if p.border > 0.0 { p.edge } else { Color::NONE })));
        if free { e.insert(UiTransform::from_translation(Val2::px(off.x, off.y))); }
        if p.moves != Moves::No { e.insert((Moving { moves: p.moves, pace: p.pace, much: p.much * self.scale, base: if free { off } else { Vec2::ZERO }, age: 0.0 }, UiTransform::from_translation(Val2::px(off.x, off.y)))); }
        let e = e.id();
        if text_only { let words = self.words(world, p, self.values.fill(&p.text)); world.entity_mut(e).insert(words); }
        if !p.picture.is_empty() {
            // Pictures of items are made by the program.
            let made = p.picture.strip_prefix("item:").map(|n| if world.contains_resource::<crate::items::Looks>() { crate::items::picture(world, n).unwrap_or_default() } else { default() });
            let image: Handle<Image> = made.unwrap_or_else(|| world.resource::<AssetServer>().load(p.picture.clone()));
            if let Some(mut shared) = world.get_resource_mut::<Shared>() { shared.keep(&image, !p.sharp); }
            let sides = p.size.x > 0.0 || p.size.y > 0.0 || p.fill != (false, false) || p.kind != Kind::Picture;
            let image_mode = if p.slice > 0.0 { NodeImageMode::Sliced(TextureSlicer { border: BorderRect::all(p.slice), max_corner_scale: s.max(1.0) * 4.0, ..default() }) } else if sides { NodeImageMode::Stretch } else { NodeImageMode::Auto };
            world.entity_mut(e).insert(ImageNode { image, image_mode, color: if p.kind == Kind::Picture { p.color } else { Color::WHITE }, ..default() });
        }
        let (mut label, mut fill) = (None, None);
        if labelled {
            let text = if p.kind == Kind::Field && !self.values.text(&p.value).is_empty() { self.values.text(&p.value).to_string() } else { self.values.fill(&p.text) };
            let words = self.words(world, p, text);
            label = Some(world.spawn((ChildOf(e), words)).id());
        }
        if matches!(p.kind, Kind::Bar | Kind::Slider) {
            // Bars that are higher than wide fill upwards.
            let tall = p.size.y > p.size.x && p.size.x > 0.0;
            let inner = (p.radius - p.border - p.pad).max(0.0) * s;
            let bar = world.spawn((ChildOf(e), BackgroundColor(p.color), Node {
                position_type: PositionType::Absolute, left: px(p.pad * s), bottom: px(p.pad * s), border_radius: BorderRadius::all(px(inner)),
                height: if tall { percent(0) } else { Val::Auto }, top: if tall { Val::Auto } else { px(p.pad * s) }, width: if tall { Val::Auto } else { percent(0) }, right: if tall { px(p.pad * s) } else { Val::Auto }, ..default()
            })).id();
            if p.kind == Kind::Slider {
                let knob = (p.size.y.max(12.0) * 1.7).min(40.0) * s;
                world.spawn((ChildOf(bar), BackgroundColor(p.color), Node { position_type: PositionType::Absolute, width: px(knob), height: px(knob), right: px(-knob * 0.5), top: percent(50), margin: UiRect::top(px(-knob * 0.5)), border_radius: BorderRadius::MAX, ..default() }));
            }
            fill = Some(bar);
        }
        if p.kind == Kind::Switch {
            fill = Some(world.spawn((ChildOf(e), BackgroundColor(p.color), Node { position_type: PositionType::Absolute, left: percent(20), top: percent(20), width: percent(60), height: percent(60), border_radius: BorderRadius::all(px(p.radius * s * 0.6)), ..default() })).id());
        }
        if p.kind != Kind::Box && p.kind != Kind::Picture || !p.when.is_empty() {
            world.entity_mut(e).insert(Live { kind: p.kind, text: p.text.clone(), value: p.value.clone(), least: p.least, most: p.most.clone(), when: p.when.clone(), label, fill, back: p.back, lit: p.lit });
        }
        for c in &p.parts { self.part(world, e, c, p.layout); }
    }
}

/// Give everything on all screens the present values. `edit` shows parts whatever their condition says.
pub fn refresh(world: &mut World, values: &Values, edit: bool) {
    let all: Vec<(Entity, Live)> = world.query::<(Entity, &Live)>().iter(world).map(|(e, l)| (e, l.clone())).collect();
    for (e, l) in all {
        let words = match l.kind { Kind::Text => Some((e, values.fill(&l.text))), Kind::Button => l.label.map(|t| (t, values.fill(&l.text))), _ => None };
        if let Some((e, words)) = words && let Some(mut t) = world.get_mut::<Text>(e) && t.0 != words { t.0 = words; }
        let part = { let (a, b) = (l.least, values.number(&l.most)); if a == b { 0.0 } else { ((values.number(&l.value) - a) / (b - a)).clamp(0.0, 1.0) } };
        // Something to see while it is made.
        let part = if edit && l.kind == Kind::Bar && values.text(&l.value).is_empty() { 0.6 } else { part };
        if let Some(fill) = l.fill {
            if l.kind == Kind::Switch {
                let on = values.holds(&l.value) && !l.value.is_empty();
                if let Some(mut v) = world.get_mut::<Visibility>(fill) { v.set_if_neq(if on || edit { Visibility::Inherited } else { Visibility::Hidden }); }
            } else {
                // The padding of the bar stays free on both sides, also when full.
                let room = { let n = world.get::<Node>(e).unwrap(); let c = world.get::<ComputedNode>(e).unwrap(); let pad = match n.padding.left { Val::Px(p) => p, _ => 0.0 }; let size = c.size * c.inverse_scale_factor - (match n.border.left { Val::Px(p) => p, _ => 0.0 }) * 2.0; (1.0 - pad * 2.0 / size.max(Vec2::ONE)).max(Vec2::ZERO) };
                let mut n = world.get_mut::<Node>(fill).unwrap();
                let tall = n.top == Val::Auto;
                let want = percent(part * 100.0 * if tall { room.y } else { room.x });
                if tall { if n.height != want { n.height = want; } } else if n.width != want { n.width = want; }
            }
        }
        let shown = edit || values.holds(&l.when);
        let mut n = world.get_mut::<Node>(e).unwrap();
        let grid = !n.grid_template_columns.is_empty();
        let want = if !shown { Display::None } else if grid { Display::Grid } else { Display::Flex };
        if n.display != want { n.display = want; }
    }
}

// ---------------------------------------------------------------- showing

/// Shows a screen in this level: a display from the start, a menu on a signal or key.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct ShowScreen {
    /// The name of its file in the folder `screens`.
    pub screen: String,
    pub at_start: bool,
    /// This signal shows it, and when shown hides it again.
    pub on: String,
    /// A key that does the same, such as `Escape`, `KeyI` or `PadStart`.
    pub key: String,
}
impl Default for ShowScreen { fn default() -> Self { Self { screen: String::new(), at_start: true, on: String::new(), key: String::new() } } }

pub struct Open { pub name: String, pub screen: Screen, pub root: Entity, by: Option<Entity>, place: Place, age: f32 }

/// The screens that are shown now, the last one on top.
#[derive(Resource, Default)]
pub struct Screens {
    pub open: Vec<Open>,
    /// The part the keys work on.
    pub focus: Option<u32>,
    /// Pressed, but not let go yet.
    held: Option<u32>,
    /// The game's clock was stopped by a screen.
    stopped: bool,
    begun: Vec<Entity>,
    menu_was_open: bool,
}
impl Screens {
    /// A menu is shown, and the game should not listen to the player.
    pub fn busy(&self) -> bool { self.open.iter().any(|o| o.screen.takes_input) }
    pub fn is_open(&self, name: &str) -> bool { self.open.iter().any(|o| o.name == name) }
}

fn window(world: &mut World) -> Vec2 { world.query_filtered::<&Window, With<PrimaryWindow>>().iter(world).next().map_or(Vec2::new(1280.0, 720.0), |w| w.size()) }

/// Show a screen on top of all others, by the name of its file.
pub fn open(world: &mut World, name: &str) -> Result<(), String> { open_for(world, name, None) }
fn open_for(world: &mut World, name: &str, by: Option<Entity>) -> Result<(), String> {
    if world.resource::<Screens>().is_open(name) { return Ok(()); }
    let screen = load(world, name)?;
    let place = Place::whole(window(world), &screen);
    let values = Values::new(world);
    let order = 50 + world.resource::<Screens>().open.len() as i32;
    let root = build(world, &screen, place, order, &values);
    refresh(world, &values, false);
    let mut screens = world.resource_mut::<Screens>();
    if screen.takes_input { (screens.focus, screens.held) = (None, None); }
    screens.open.push(Open { name: name.into(), screen, root, by, place, age: 0.0 });
    Ok(())
}
/// Show a screen that is not in a file, or put it in the place of the one with this name as it was before.
pub fn put(world: &mut World, name: &str, screen: Screen) {
    let place = Place::whole(window(world), &screen);
    let values = Values::new(world);
    let first = screen.all().into_iter().find(|p| p.0.kind.listens()).map(|p| p.0.id);
    let old = world.resource::<Screens>().open.iter().position(|o| o.name == name);
    let order = 50 + old.unwrap_or(world.resource::<Screens>().open.len()) as i32;
    let root = build(world, &screen, place, order, &values);
    refresh(world, &values, false);
    let Some(i) = old else {
        let mut screens = world.resource_mut::<Screens>();
        if screen.takes_input { (screens.focus, screens.held) = (first, None); }
        screens.open.push(Open { name: name.into(), screen, root, by: None, place, age: 0.0 });
        return;
    };
    let before = world.resource::<Screens>().open[i].root;
    // Lists stay where they were scrolled to.
    let lists: Vec<(u32, Vec2)> = world.query::<(&PartOf, &ScrollPosition)>().iter(world).filter(|p| p.0.screen == before && p.1.0 != Vec2::ZERO).map(|p| (p.0.id, p.1.0)).collect();
    for (e, id) in world.query::<(Entity, &PartOf)>().iter(world).filter(|p| p.1.screen == root).map(|p| (p.0, p.1.id)).collect::<Vec<_>>() { if let Some(l) = lists.iter().find(|l| l.0 == id) { world.entity_mut(e).insert(ScrollPosition(l.1)); } }
    if world.get_entity(before).is_ok() { world.despawn(before); }
    let mut screens = world.resource_mut::<Screens>();
    if !screens.focus.is_some_and(|f| screen.part(f).is_some_and(|p| p.kind.listens())) { screens.focus = first; }
    let o = &mut screens.open[i];
    (o.screen, o.root, o.place) = (screen, root, place);
}
pub fn close(world: &mut World, name: &str) {
    let mut screens = world.resource_mut::<Screens>();
    let Some(i) = screens.open.iter().position(|o| o.name == name) else { return };
    let gone = screens.open.remove(i);
    (screens.focus, screens.held) = (None, None);
    if world.get_entity(gone.root).is_ok() { world.despawn(gone.root); }
}
pub fn close_all(world: &mut World) {
    let names: Vec<String> = world.resource::<Screens>().open.iter().map(|o| o.name.clone()).collect();
    for n in names { close(world, &n); }
}

/// Do what a button says. `from` is the screen it is on.
pub fn act(world: &mut World, act: &Act, from: &str) -> Result<(), String> {
    let by = world.resource::<Screens>().open.iter().find(|o| o.name == from).and_then(|o| o.by);
    match act {
        Act::Signal(name) => { world.write_message(Signal { name: name.clone(), from: by, by: None }); }
        Act::Open(name) => open_for(world, name, by)?,
        Act::Switch(name) => { close(world, from); open_for(world, name, by)?; }
        Act::Close => close(world, from),
        Act::Level(name) | Act::NewGame(name) => {
            if !world.contains_resource::<save::Folders>() { return Err("this game has no levels of its own; let the button send a signal".into()); }
            let old = world.resource::<Vars>().clone();
            if matches!(act, Act::NewGame(_)) { world.resource_mut::<Vars>().0.clear(); if let Some(mut b) = world.get_resource_mut::<crate::items::Bag>() { *b = default(); } }
            if let Err(e) = save::go_to(world, name) { *world.resource_mut::<Vars>() = old; return Err(e); }
            if matches!(act, Act::NewGame(_)) && let Some(mut l) = world.get_resource_mut::<crate::region::Left>() { l.all.clear(); }
            close_all(world);
        }
        Act::Save(slot) => { save::save_game(world, slot)?; }
        Act::Load(slot) => { save::load_game(world, slot)?; close_all(world); world.resource_mut::<Screens>().begun.clear(); }
        Act::Settings => match world.get_resource_mut::<Menu>() { Some(mut m) => { m.locked = false; m.open = true; } None => return Err("this game has no settings menu".into()) },
        Act::Set(name, value) => set(world, name, value),
        Act::Add(name, much) => { let new = Values::new(world).number(name) + much; set(world, name, &format!("{new}")); }
        Act::Do(what) => { if !world.contains_resource::<crate::items::Bag>() { return Err("this game has no bag".into()); } match what.strip_prefix("talk ") { Some(w) => crate::talk::order(world, w), None => crate::items::order(world, what) } }
        Act::Quit => { world.write_message(AppExit::Success); }
    }
    Ok(())
}
fn set(world: &mut World, name: &str, value: &str) {
    let Some(key) = name.strip_prefix("setting:") else { world.resource_mut::<Vars>().set(name, value); return };
    let Some(entry) = stillwood::settings::ENTRIES.iter().find(|e| e.key == key) else { warn!("there is no setting '{key}'"); return };
    let Ok(v) = value.parse::<f32>() else { return };
    if (entry.get)(world.resource::<Settings>()) != v { (entry.set)(&mut world.resource_mut::<Settings>(), v); }
}

/// Open and close what levels, signals and keys ask for, and keep everything up to date.
fn run(world: &mut World, mut heard: Local<bevy::ecs::message::MessageCursor<Signal>>) {
    let mut todo: Vec<(bool, String, Option<Entity>)> = Vec::new();
    let signals: Vec<String> = { let m = world.resource::<Messages<Signal>>(); heard.read(m).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect() };
    let shows: Vec<(Entity, ShowScreen)> = world.query_filtered::<(Entity, &ShowScreen), With<Placed>>().iter(world).map(|(e, s)| (e, s.clone())).collect();
    let menu = world.get_resource::<Menu>().is_some_and(|m| m.open);
    let menu_was_open = std::mem::replace(&mut world.resource_mut::<Screens>().menu_was_open, menu);
    let pressed = |world: &mut World, name: &str| match name.parse::<Key>() {
        Ok(Key::Key(k)) => world.resource::<ButtonInput<KeyCode>>().just_pressed(k),
        Ok(Key::Mouse(m)) => world.resource::<ButtonInput<MouseButton>>().just_pressed(m),
        Ok(Key::Pad(p)) => world.query::<&Gamepad>().iter(world).any(|g| g.just_pressed(p)),
        Err(_) => false,
    };
    // Someone who types a name does not mean the key.
    let typing = { let s = world.resource::<Screens>(); s.focus.is_some_and(|f| s.open.iter().any(|o| o.screen.part(f).is_some_and(|p| p.kind == Kind::Field))) };
    let escape = !menu && !menu_was_open && pressed(world, "Escape");
    let top = world.resource::<Screens>().open.last().filter(|o| escape && o.screen.escape).map(|o| o.name.clone());
    if let Some(top) = &top { todo.push((false, top.clone(), None)); }
    for (e, s) in shows.iter().filter(|s| !s.1.screen.is_empty()) {
        let begin = !world.resource::<Screens>().begun.contains(e);
        if begin { world.resource_mut::<Screens>().begun.push(*e); }
        let asked = signals.iter().filter(|n| **n == s.on).count() % 2 == 1;
        let key = !menu && !menu_was_open && !s.key.is_empty() && !(typing && s.key != "Escape") && pressed(world, &s.key) && top.as_ref() != Some(&s.screen);
        let is = world.resource::<Screens>().is_open(&s.screen);
        // Not over another menu, unless that is what closes it.
        let blocked = key && !is && world.resource::<Screens>().busy();
        if begin && s.at_start && !is { todo.push((true, s.screen.clone(), Some(*e))); } else if (asked || key) && !blocked && top.is_none() { todo.push((!is, s.screen.clone(), Some(*e))); }
    }
    // The level they belong to is gone.
    let gone: Vec<String> = world.resource::<Screens>().open.iter().filter(|o| o.by.is_some_and(|e| world.get_entity(e).is_err())).map(|o| o.name.clone()).collect();
    for name in gone { close(world, &name); }
    world.resource_scope(|world, mut s: Mut<Screens>| s.begun.retain(|e| world.get_entity(*e).is_ok()));
    for (show, name, by) in todo { if show { if let Err(e) = open_for(world, &name, by) { error!("{e}"); } } else { close(world, &name); } }
    let holds = shows.iter().any(|s| s.1.key == "Escape") || world.resource::<Screens>().open.iter().any(|o| o.screen.escape);
    if let Some(mut m) = world.get_resource_mut::<Menu>() && m.held != holds { m.held = holds; }

    if world.resource::<Screens>().open.is_empty() && !world.resource::<Screens>().stopped { return; }
    // The window has another size.
    let size = window(world);
    let again: Vec<(usize, Screen, Entity)> = world.resource::<Screens>().open.iter().enumerate().filter(|(_, o)| o.place.size != size).map(|(i, o)| (i, o.screen.clone(), o.root)).collect();
    let values = Values::new(world);
    for (i, screen, old) in again {
        if world.get_entity(old).is_ok() { world.despawn(old); }
        let place = Place::whole(size, &screen);
        let root = build(world, &screen, place, 50 + i as i32, &values);
        let o = &mut world.resource_mut::<Screens>().open[i];
        (o.root, o.place) = (root, place);
    }
    refresh(world, &values, false);
    let stop = world.resource::<Screens>().open.iter().any(|o| o.screen.pause);
    if stop != world.resource::<Screens>().stopped {
        let mut clock = world.resource_mut::<Time<Virtual>>();
        if stop { clock.pause(); } else { clock.unpause(); }
        world.resource_mut::<Screens>().stopped = stop;
    }
    let dt = world.resource::<Time<bevy::time::Real>>().delta_secs().min(0.05);
    let moving: Vec<(Entity, Enter, f32)> = world.resource_mut::<Screens>().open.iter_mut().filter(|o| o.age < 0.25).map(|o| { o.age += dt; (o.root, o.screen.enter, (o.age / 0.22).min(1.0)) }).collect();
    for (root, enter, t) in moving {
        let left = (1.0 - t).powi(3);
        let mut at = UiTransform::default();
        match enter { Enter::AtOnce => {} Enter::Rise => at.translation = Val2::new(px(0), percent(left * 30.0)), Enter::Drop => at.translation = Val2::new(px(0), percent(-left * 30.0)), Enter::Left => at.translation = Val2::new(percent(-left * 40.0), px(0)), Enter::Grow => at.scale = Vec2::splat(1.0 - left * 0.25) }
        world.entity_mut(root).insert(at);
    }
}

/// A part that can be chosen, where it is in the window.
struct Target { id: u32, kind: Kind, entity: Entity, middle: Vec2, size: Vec2, /** The list it is in, which may hide it. */ list: Option<usize> }

/// Mouse, keys and gamepad on the uppermost screen that listens.
fn operate(world: &mut World, (mut typed, mut wheel, mut last, mut stick): (Local<bevy::ecs::message::MessageCursor<KeyboardInput>>, Local<bevy::ecs::message::MessageCursor<MouseWheel>>, Local<Option<Vec2>>, Local<bool>)) {
    let typed: Vec<KeyboardInput> = typed.read(world.resource::<Messages<KeyboardInput>>()).filter(|k| k.state == ButtonState::Pressed).cloned().collect();
    let wheel: f32 = wheel.read(world.resource::<Messages<MouseWheel>>()).map(|w| w.y.signum()).sum();
    if world.get_resource::<Menu>().is_some_and(|m| m.open) { return; }
    let (name, screen, root) = { let s = world.resource::<Screens>(); let Some(o) = s.open.iter().rev().find(|o| o.screen.takes_input).or(s.open.last()) else { return }; (o.name.clone(), o.screen.clone(), o.root) };
    let mut targets: Vec<Target> = Vec::new();
    let mut scrolls: Vec<(Entity, f32, Vec2, Vec2)> = Vec::new();
    let mut query = world.query::<(Entity, &PartOf, &ComputedNode, &UiGlobalTransform, &InheritedVisibility)>();
    for (e, of, node, at, seen) in query.iter(world) {
        if of.screen != root || !seen.get() || node.size.min_element() <= 0.0 { continue; }
        let Some(p) = screen.part(of.id) else { continue };
        if p.kind.listens() { targets.push(Target { id: p.id, kind: p.kind, entity: e, middle: at.translation, size: node.size, list: None }); }
        if p.scroll { scrolls.push((e, (node.content_size.y - node.size.y).max(0.0) * node.inverse_scale_factor, at.translation, node.size)); }
    }
    for t in &mut targets { let mut up = t.entity; while let Some(p) = world.get::<ChildOf>(up) { up = p.parent(); if let Some(i) = scrolls.iter().position(|s| s.0 == up) { t.list = Some(i); break; } } }
    // Later parts lie on top.
    let order: Vec<u32> = screen.all().iter().map(|p| p.0.id).collect();
    targets.sort_by_key(|t| order.iter().position(|i| *i == t.id));
    let (cursor, visible) = world.query_filtered::<(&Window, &bevy::window::CursorOptions), With<PrimaryWindow>>().iter(world).next().map_or((None, false), |(w, c)| (w.physical_cursor_position(), c.visible));
    let cursor = cursor.filter(|_| visible);
    let over = |t: &Target, p: Vec2| (p - t.middle).abs().cmplt(t.size * 0.5).all() && t.list.is_none_or(|l| (p - scrolls[l].2).abs().cmplt(scrolls[l].3 * 0.5).all());
    let hovered = cursor.and_then(|p| targets.iter().rev().find(|t| over(t, p))).map(|t| t.id);
    if wheel != 0.0 && let Some(p) = cursor && let Some((e, most, ..)) = scrolls.iter().rev().find(|(_, _, m, s)| (p - *m).abs().cmplt(*s * 0.5).all()) && let Some(mut at) = world.get_mut::<ScrollPosition>(*e) { at.0.y = (at.0.y - wheel * 40.0).clamp(0.0, *most); }

    let mut focus = world.resource::<Screens>().focus.filter(|f| targets.iter().any(|t| t.id == *f) || targets.is_empty() && screen.part(*f).is_some_and(|p| p.kind.listens()));
    if *last != cursor { *last = cursor; if hovered.is_some() && world.resource::<Screens>().held.is_none() { focus = hovered; } }
    let pads: Vec<(Vec2, bool, Vec2)> = world.query::<&Gamepad>().iter(world).map(|g| (g.dpad() * g.get_just_pressed().any(|b| matches!(b, GamepadButton::DPadDown | GamepadButton::DPadUp | GamepadButton::DPadLeft | GamepadButton::DPadRight)) as i32 as f32, g.just_pressed(GamepadButton::South), g.left_stick())).collect();
    let typing = focus.is_some_and(|f| targets.iter().any(|t| t.id == f && t.kind == Kind::Field));
    let (mut way, mut press, mut tab, mut held_way) = (Vec2::ZERO, false, 0i32, 0.0);
    {
        let keys = world.resource::<ButtonInput<KeyCode>>();
        for (k, v) in [(KeyCode::ArrowUp, Vec2::NEG_Y), (KeyCode::ArrowDown, Vec2::Y), (KeyCode::ArrowLeft, Vec2::NEG_X), (KeyCode::ArrowRight, Vec2::X)] { if keys.just_pressed(k) { way = v; } if keys.pressed(k) { held_way += v.x; } }
        press |= keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) || !typing && keys.just_pressed(KeyCode::Space);
        if keys.just_pressed(KeyCode::Tab) { tab = if keys.pressed(KeyCode::ShiftLeft) { -1 } else { 1 }; }
    }
    for (pad, south, lean) in pads {
        if pad != Vec2::ZERO { way = Vec2::new(pad.x, -pad.y); }
        press |= south;
        let far = lean.length() > 0.6;
        if far && !*stick { way = if lean.x.abs() > lean.y.abs() { Vec2::X * lean.x.signum() } else { Vec2::NEG_Y * lean.y.signum() }; }
        if lean.length() > 0.3 || *stick { *stick = far || *stick && lean.length() > 0.3; }
    }
    // Displays do not listen to keys, which belong to the game there.
    if !screen.takes_input { (way, press, tab) = (Vec2::ZERO, false, 0); }
    let now = focus.and_then(|f| targets.iter().find(|t| t.id == f));
    let mut change: Option<(u32, String)> = None;
    let slide = |p: &Part, values: &Values, part: f32| {
        let (a, b) = (p.least, values.number(&p.most));
        let raw = a + (b - a) * part.clamp(0.0, 1.0);
        // Whole numbers where there is room for them.
        let step = if (b - a).abs() >= 20.0 { 1.0 } else { 0.05 };
        let v = (raw / step).round() * step;
        format!("{}", (v * 100.0).round() / 100.0)
    };
    if way.x != 0.0 && let Some(t) = now.filter(|t| t.kind == Kind::Slider) {
        let p = screen.part(t.id).unwrap();
        let values = Values::new(world);
        let (a, b) = (p.least, values.number(&p.most));
        change = Some((t.id, slide(p, &values, (values.number(&p.value) - a) / (b - a).max(0.0001) + way.x.signum() * 0.05)));
        way = Vec2::ZERO;
    }
    if typing && way.x != 0.0 { way = Vec2::ZERO; }
    let _ = held_way;
    if (way != Vec2::ZERO || tab != 0 || press) && now.is_none() { focus = targets.first().map(|t| t.id); press = false; }
    else if tab != 0 && let Some(i) = targets.iter().position(|t| Some(t.id) == focus) { focus = Some(targets[(i as i32 + tab).rem_euclid(targets.len() as i32) as usize].id); }
    else if way != Vec2::ZERO && let Some(n) = now {
        // The nearest one that way; what lies off to the side counts as farther.
        let next = targets.iter().filter(|t| t.id != n.id).filter_map(|t| { let d = t.middle - n.middle; let (along, aside) = (d.dot(way), d.dot(way.perp()).abs()); (along > 4.0).then_some((t.id, along + aside * 2.5)) }).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = next { focus = Some(id); }
    }
    // What is chosen with keys is brought into view.
    if (way != Vec2::ZERO || tab != 0) && let Some(t) = focus.and_then(|f| targets.iter().find(|t| t.id == f)) && let Some((e, most, at, size)) = t.list.map(|l| scrolls[l]) {
        let (off, room) = (t.middle.y - at.y, ((size.y - t.size.y) * 0.5).max(0.0));
        let scale = world.get::<ComputedNode>(e).map_or(1.0, |n| n.inverse_scale_factor);
        if off.abs() > room && let Some(mut s) = world.get_mut::<ScrollPosition>(e) { s.0.y = (s.0.y + (off.abs() - room) * off.signum() * scale).clamp(0.0, most); }
    }
    let (down, up, held) = { let b = world.resource::<ButtonInput<MouseButton>>(); (b.just_pressed(MouseButton::Left), b.just_released(MouseButton::Left), b.pressed(MouseButton::Left)) };
    let mut pressed = press.then_some(focus).flatten();
    if down { world.resource_mut::<Screens>().held = hovered; if hovered.is_some() || typing { focus = hovered; } }
    let holding = world.resource::<Screens>().held;
    if held && let (Some(h), Some(p)) = (holding, cursor) && let Some(t) = targets.iter().find(|t| t.id == h && t.kind == Kind::Slider) {
        let part = (p.x - t.middle.x) / t.size.x.max(1.0) + 0.5;
        let values = Values::new(world);
        change = Some((h, slide(screen.part(h).unwrap(), &values, part)));
    }
    if up { if holding.is_some() && holding == hovered { pressed = holding; } world.resource_mut::<Screens>().held = None; }
    world.resource_mut::<Screens>().focus = focus;

    if typing && let Some(p) = focus.and_then(|f| screen.part(f)) {
        let mut text = Values::new(world).text(&p.value).to_string();
        let old = text.clone();
        for k in &typed {
            if k.key_code == KeyCode::Backspace { text.pop(); } else if let Some(t) = &k.text { text.extend(t.chars().filter(|c| !c.is_control())); }
        }
        text = text.chars().take(200).collect();
        if text != old { set(world, &p.value, &text); }
        // A caret at the end.
        if let Some(l) = targets.iter().find(|t| t.id == p.id).and_then(|t| world.get::<Live>(t.entity)?.label) && let Some(mut t) = world.get_mut::<Text>(l) { t.0 = format!("{text}|"); }
    }
    for t in targets.iter().filter(|t| t.kind == Kind::Field && Some(t.id) != focus) {
        let words = screen.part(t.id).map(|p| { let v = Values::new(world).text(&p.value).to_string(); if v.is_empty() { p.text.clone() } else { v } }).unwrap_or_default();
        if let Some(l) = world.get::<Live>(t.entity).and_then(|l| l.label) && let Some(mut t) = world.get_mut::<Text>(l) && t.0 != words { t.0 = words; }
    }
    if let Some((id, v)) = change && let Some(p) = screen.part(id) && !p.value.is_empty() { set(world, &p.value, &v); }

    // Whatever is chosen is lighter, and darker while pressed.
    for t in &targets {
        let Some((back, lit)) = world.get::<Live>(t.entity).map(|l| (l.back, l.lit)) else { continue };
        let on = Some(t.id) == focus && (screen.takes_input || hovered == focus);
        let push = holding == Some(t.id) && held;
        let light = if lit.alpha() > 0.0 { lit } else { let c = back.to_srgba(); Srgba::new(c.red + (1.0 - c.red) * 0.22, c.green + (1.0 - c.green) * 0.22, c.blue + (1.0 - c.blue) * 0.22, (c.alpha + 0.12).min(1.0)).into() };
        let want = if on { if push { light.mix(&Color::BLACK, 0.25) } else { light } } else { back };
        if let Some(mut b) = world.get_mut::<BackgroundColor>(t.entity) && b.0 != want { b.0 = want; }
        if let Some(mut i) = world.get_mut::<ImageNode>(t.entity) { let c = if on { Color::linear_rgb(1.25, 1.25, 1.25) } else { Color::WHITE }; let c = if push { Color::srgb(0.8, 0.8, 0.8) } else { c }; if i.color != c { i.color = c; } }
    }
    let Some(p) = pressed.and_then(|id| screen.part(id)).cloned() else { return };
    if p.kind == Kind::Switch && !p.value.is_empty() { let on = Values::new(world).holds(&p.value); set(world, &p.value, if on { "0" } else { "1" }); }
    if !screen.click.is_empty() && matches!(p.kind, Kind::Button | Kind::Switch) {
        let sound = Sound { file: screen.click.clone(), range: 0.0, ..default() };
        let _ = world.run_system_cached_with(|In(s): In<Sound>, mut sounds: Sounds| { sounds.play(&s, Vec3::ZERO, None); }, sound);
    }
    for a in &p.acts { if let Err(e) = act(world, a, &name) { error!("{e}"); for mut w in world.query::<&mut crate::logic::Words>().iter_mut(world) { *w = crate::logic::Words { text: e.clone(), left: 4.0 }; } } }
}

/// The game is over, or edited again.
fn leave(world: &mut World) {
    close_all(world);
    let mut s = world.resource_mut::<Screens>();
    s.begun.clear();
    if std::mem::take(&mut s.stopped) { world.resource_mut::<Time<Virtual>>().unpause(); }
    if let Some(mut m) = world.get_resource_mut::<Menu>() { m.held = false; }
}

pub(crate) struct ScreenPlugin;
impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Screens>().init_resource::<Vars>().add_message::<Signal>().game_component::<ShowScreen>()
            .add_systems(Update, ((run, operate).chain().after(crate::KitSystems::React), sway).run_if(in_state(Mode::Play)))
            .add_systems(OnExit(Mode::Play), leave);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_survive_the_file() {
        let mut s = Screen { shade: Color::srgba_u8(10, 20, 30, 128), pause: true, size: Vec2::new(800.0, 600.0), ..default() };
        s.parts = vec![
            Part { name: "Menu".into(), layout: Layout::Column, gap: 8.0, parts: vec![
                Part { kind: Kind::Button, text: "Play, \"now\"\nor later".into(), acts: vec![Act::NewGame("start".into()), Act::Close], ..default() },
                Part { kind: Kind::Slider, value: "setting:volume".into(), most: "1".into(), ..default() },
            ], ..default() },
            Part { kind: Kind::Text, text: "Coins: {coins}".into(), color: Color::srgb_u8(255, 200, 40), layout: Layout::Grid(3), ..default() },
        ];
        s.number();
        let text = s.write();
        assert_eq!(Screen::read(&text).unwrap().write(), text);
        let again = Screen::read(&text).unwrap();
        assert_eq!((again.size, again.pause, again.all().len()), (s.size, true, 4));
        assert_eq!(again.parts[0].parts[0], Part { id: again.parts[0].parts[0].id, color: again.parts[0].parts[0].color, back: again.parts[0].parts[0].back, lit: again.parts[0].parts[0].lit, edge: again.parts[0].parts[0].edge, ..s.parts[0].parts[0].clone() });
        assert!(text.lines().count() < 45, "what is as usual is left out:\n{text}");
        assert_eq!(Screen::read(&Screen::default().write()).unwrap().write(), Screen::default().write());
        assert!(Screen::read("(parts: [(kind: Nonsense)])").is_err());
    }

    #[test]
    fn parts_are_found_and_moved() {
        let leaf = |n: &str| Part { name: n.into(), ..default() };
        let mut s = Screen { parts: vec![Part { name: "a".into(), parts: vec![leaf("b"), leaf("c")], ..default() }, leaf("d")], ..default() };
        s.number();
        let id = |s: &Screen, n: &str| s.all().iter().find(|p| p.0.name == n).unwrap().0.id;
        assert_eq!(s.around(id(&s, "c")).unwrap().name, "a");
        assert!(s.around(id(&s, "d")).is_none());
        let c = s.take(id(&s, "c")).unwrap();
        s.parts.push(c);
        s.number();
        assert_eq!(s.all().iter().map(|p| (p.0.name.as_str(), p.1)).collect::<Vec<_>>(), [("a", 0), ("b", 1), ("d", 0), ("c", 0)]);
        let mut ids: Vec<u32> = s.all().iter().map(|p| p.0.id).collect();
        ids.sort(); ids.dedup();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn values_and_rules() {
        let v = Values(HashMap::from([("coins".to_string(), "12".to_string()), ("name".into(), "Ada".into()), ("key".into(), "1".into()), ("none".into(), "0".into())]));
        assert_eq!(v.fill("{name}: {coins} of {all}, {open"), "Ada: 12 of 0, {open");
        for (rule, is) in [("coins >= 12", true), ("coins>12", false), ("coins < 20", true), ("key", true), ("!key", false), ("none", false), ("missing", false), ("name = Ada", true), ("name != Ada", false), ("", true), ("coins == 12", true)] { assert_eq!(v.holds(rule), is, "{rule}"); }
    }
}
