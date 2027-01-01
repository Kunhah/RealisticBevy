//! The browser at the bottom: everything that can be put into the level, as pictures to click or drag.
use crate::{Command, Editor, LevelKind, flat, stage::{Stage, Thing}, starters};
use bevy::{prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use bevy_egui::egui::{self, Align2, Color32, FontId, Sense, Stroke, StrokeKind, pos2, vec2};
use std::{collections::HashMap, path::Path};
use stillwood::{Engine, graph::Looks, prelude::*};
use stillwood_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab { #[default] Objects, Flat, Models, Effects, Materials, Prefabs, Pictures, Sounds, Screens, Items }
const TABS: [(Tab, &str); 10] = [(Tab::Objects, "Objects"), (Tab::Flat, "2D"), (Tab::Models, "Models"), (Tab::Items, "Items"), (Tab::Effects, "Effects"), (Tab::Materials, "Materials"), (Tab::Prefabs, "Prefabs"), (Tab::Pictures, "Pictures"), (Tab::Sounds, "Sounds"), (Tab::Screens, "Screens")];

/// Asked for in a small window with one line of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Naming { Prefab, Material(&'static str), Screen(&'static str), Level(LevelKind), SaveAs, OwnBox }

#[derive(Default)]
pub struct Browser { pub tab: Tab, filter: String }
impl Browser { pub fn find(&mut self, text: String) { self.filter = text; } }

/// What the asset folder holds. Looked at every two seconds.
#[derive(Clone, Default)]
struct Files { models: Vec<String>, prefabs: Vec<String>, sounds: Vec<String>, pictures: Vec<String>, screens: Vec<String>, fonts: Vec<String> }

fn files(root: &Path, folder: &str, kinds: &[&str]) -> Vec<String> {
    let (mut out, mut list) = (Vec::new(), vec![folder.to_string()]);
    while let Some(at) = list.pop() {
        for f in std::fs::read_dir(root.join(&at)).into_iter().flatten().flatten() {
            let Ok(name) = f.file_name().into_string() else { continue };
            let path = format!("{at}/{name}");
            if f.file_type().is_ok_and(|t| t.is_dir()) { list.push(path); } else if kinds.iter().any(|k| name.to_lowercase().ends_with(k)) { out.push(path); }
        }
    }
    out.sort();
    out
}
fn scan(world: &World, ui: &egui::Ui) -> Files {
    let (now, id) = (ui.input(|i| i.time), egui::Id::new("asset files"));
    if let Some((at, files)) = ui.data(|d| d.get_temp::<(f64, Files)>(id)) && now - at < 2.0 { return files; }
    let root = &world.resource::<Engine>().assets;
    let new = Files {
        models: files(root, "objects", &[".glb", ".gltf"]), sounds: files(root, "sounds", &[".ogg", ".wav"]), pictures: files(root, "textures", &[".png", ".jpg", ".jpeg"]),
        fonts: files(root, "fonts", &[".ttf", ".otf"]), screens: files(root, "screens", &[".ron"]).into_iter().map(|p| p.trim_start_matches("screens/").trim_end_matches(".ron").to_string()).collect(),
        prefabs: files(root, "prefabs", &[".ron"]).into_iter().map(|p| p.trim_start_matches("prefabs/").trim_end_matches(".ron").to_string()).collect(),
    };
    ui.data_mut(|d| d.insert_temp(id, (now, new.clone())));
    new
}
pub fn pictures(world: &World, ui: &egui::Ui) -> Vec<String> { scan(world, ui).pictures }
pub fn models(world: &World, ui: &egui::Ui) -> Vec<String> { scan(world, ui).models }
pub fn prefabs(world: &World, ui: &egui::Ui) -> Vec<String> { scan(world, ui).prefabs }
/// Files, and after them what the program can make itself.
pub fn sounds(world: &World, ui: &egui::Ui) -> Vec<String> { let mut all = scan(world, ui).sounds; all.extend(stillwood_kit::noise::MADE.iter().map(|m| m.0.to_string())); all }

pub fn fonts(world: &World, ui: &egui::Ui) -> Vec<String> { scan(world, ui).fonts }
/// Those with a file, and those that are not saved yet.
pub fn screens(world: &World, ui: &egui::Ui, editor: &Editor) -> Vec<String> {
    let mut all = scan(world, ui).screens;
    all.extend(editor.screens.docs.keys().cloned());
    all.sort();
    all.dedup();
    all
}
pub fn screen_exists(world: &World, editor: &Editor, name: &str) -> bool { editor.screens.docs.contains_key(name) || editor.screens.open.as_deref() == Some(name) || stillwood_kit::screen::file(world, name).exists() }
pub fn levels(world: &World) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(crate::levels(world)).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".ron").map(String::from)).collect();
    names.sort();
    names
}

/// Which templates are effects.
#[derive(Resource)]
struct Effects(Vec<bool>);
fn effects(world: &mut World) -> Vec<bool> {
    let list = world.resource::<Templates>().0.clone();
    if world.get_resource::<Effects>().is_none_or(|e| e.0.len() != list.len()) {
        let mut out = Vec::new();
        for (_, fill) in &list {
            let mut e = world.spawn_empty();
            fill(&mut e);
            out.push(e.contains::<Emitter>() || e.contains::<Effect>() || e.contains::<Bolt>() || e.contains::<Trail>() || e.contains::<Mark>());
            e.despawn();
        }
        world.insert_resource(Effects(out));
    }
    world.resource::<Effects>().0.clone()
}

// ---------------------------------------------------------------- pictures from files

/// Small copies of picture files. The whole files would fill the graphics card.
#[derive(Resource, Default)]
pub struct Thumbs { ready: HashMap<String, Option<egui::TextureHandle>>, work: Vec<(String, Task<Option<egui::ColorImage>>)> }

fn thumb(world: &mut World, ctx: &egui::Context, file: &str) -> Option<egui::TextureId> {
    let path = world.resource::<Engine>().assets.join(file);
    let mut thumbs = world.resource_mut::<Thumbs>();
    let thumbs = &mut *thumbs;
    thumbs.work.retain_mut(|(name, task)| match block_on(poll_once(task)) {
        Some(image) => { thumbs.ready.insert(name.clone(), image.map(|i| ctx.load_texture(name.clone(), i, egui::TextureOptions::LINEAR))); false }
        None => true,
    });
    if let Some(done) = thumbs.ready.get(file) { return done.as_ref().map(|t| t.id()); }
    // Large files take much memory while they are read, so two at a time.
    if thumbs.work.len() < 2 && !file.is_empty() && !thumbs.work.iter().any(|w| w.0 == file) {
        thumbs.work.push((file.into(), AsyncComputeTaskPool::get().spawn(async move {
            let image = image::open(path).ok()?.thumbnail(128, 128).into_rgba8();
            Some(egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &image))
        })));
    }
    None
}

/// A sign for what has no shape.
pub fn sign(e: impl Fn(&str) -> bool) -> &'static str {
    for (name, sign) in [("PlayerStart", "🏃"), ("Foe", "⚔"), ("Talk", "💬"), ("Shop", "🏪"), ("Chest", "🎁"), ("Loot", "💎"), ("Workbench", "🔨"), ("Script", "📜"), ("Viewpoint", "🎥"), ("Timeline", "🎬"), ("Pattern", "🎲"), ("Effect", "💥"), ("Bolt", "⚡"), ("Mood", "🎨"), ("Weather", "☁"), ("Music", "🎵"), ("Updraft", "💨"), ("Vehicle", "🚗"), ("Region", "🗺"), ("Face", "😃"), ("Room", "🏠"), ("Rope", "🔗"), ("Path", "〰"), ("Sun", "☀"), ("Lamp", "💡"), ("Sound", "🔊"), ("Emitter", "✨"), ("Say", "💬"), ("Relay", "🔁"), ("Goto", "🚪"), ("Zone", "⛶"), ("Forest", "🌲"), ("Npc", "👤"), ("FlatView", "🎥"), ("ShowScreen", "🖥"), ("Count", "🔢")] { if e(name) { return sign; } }
    "▪"
}
fn template_sign(name: &str) -> &'static str {
    match name { "Player start" => "🏃", "Script" => "📜", "Viewpoint" => "🎥", "Cutscene" | "Timeline" => "🎬", "Pattern" => "🎲", "Explosion" | "Effect" | "Portal" => "💥", "Lightning" | "Beam" => "⚡", "Mood" => "🎨", "Room light" => "🏠", "Weather" => "☁", "Rainstorm" => "⛈", "Snowfall" => "❄", "Music" => "🎵", "Stream sound" => "🔊", "Updraft" => "💨", "Part of the world" => "🗺", "Car" => "🚗", "Boat" => "⛵", "Horse" => "🐎", "Rope" => "🔗", "Mark" => "●", "Lamp" | "Spot lamp" => "💡", "Sound" => "🔊", "Message" => "💬", "Relay" => "🔁", "Zone" => "⛶", "Person" => "👤", "Ground" => "⛰", "Forest" => "🌲", "Flat view" => "🎥", "Tiles" => "▦", "Screen" => "🖥", "Counter" => "🔢", _ => "▪" }
}

/// The picture of a thing in this place, or a sign until there is one.
pub fn paint(world: &mut World, ui: &egui::Ui, thing: &Thing, at: egui::Rect) {
    ui.painter().rect_filled(at, 4.0, Color32::from_rgb(33, 34, 37));
    let whole = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let id = match thing {
        Thing::Picture(file) => thumb(world, ui.ctx(), file),
        Thing::Item(n) => return crate::book::paint(world, ui, n, at.shrink(6.0)),
        Thing::Sound(_) | Thing::Screen(_) => None,
        Thing::Template(i) if world.resource::<Templates>().0.get(*i).is_some_and(|t| flat::is_ready(t.0)) => {
            let Some((file, part, color)) = flat::icon(world, *i) else { return big_sign(ui, at, template_sign(world.resource::<Templates>().0[*i].0)) };
            let s = color.to_srgba();
            let tint = Color32::from_rgb((s.red * 255.0) as u8, (s.green * 255.0) as u8, (s.blue * 255.0) as u8);
            let room = at.shrink(at.height() * 0.14);
            if file.is_empty() { ui.painter().rect_filled(room, if part.width() < 0.0 { room.height() * 0.5 } else { 6.0 }, tint); return; }
            let Some((id, size)) = flat::sheet(world, &file) else { return };
            let shape = vec2(size.x * part.width(), size.y * part.height());
            let shape = shape * (room.width() / shape.x).min(room.height() / shape.y);
            ui.painter().image(id, egui::Rect::from_center_size(at.center(), shape), part, Color32::WHITE);
            return;
        }
        _ => { let mut stage = world.resource_mut::<Stage>(); if ui.is_rect_visible(at) { stage.ask(thing); } stage.pictures.get(thing).and_then(|p| p.as_ref()).map(|p| p.0) }
    };
    if let Some(id) = id { ui.painter().image(id, at, whole, Color32::WHITE); return; }
    let sign = match thing { Thing::Sound(_) => "🔊", Thing::Screen(_) => "🖥", Thing::Template(i) => world.resource::<Templates>().0.get(*i).map_or("▪", |t| template_sign(t.0)), _ => "…" };
    big_sign(ui, at, sign);
}
fn big_sign(ui: &egui::Ui, at: egui::Rect, sign: &str) { ui.painter().text(at.center(), Align2::CENTER_CENTER, sign, FontId::proportional(at.height() * 0.42), Color32::from_gray(150)); }

pub fn label(world: &World, thing: &Thing) -> String {
    match thing {
        Thing::Template(i) => world.resource::<Templates>().0.get(*i).map_or("", |t| t.0).into(),
        Thing::Material(n) | Thing::Prefab(n) | Thing::Screen(n) | Thing::Item(n) => n.clone(),
        Thing::Model(n) | Thing::Sound(n) | Thing::Picture(n) => { let n = n.rsplit('/').next().unwrap_or(n); n.rsplit_once('.').map_or(n, |(a, _)| a).into() }
    }
}

const TILE: f32 = 84.0;

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        for (tab, name) in TABS { ui.selectable_value(&mut editor.browser.tab, tab, name); }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut editor.browser.filter).hint_text("Search").desired_width(130.0));
        if ui.button("Bring in…").on_hover_text("Copies models, pictures, sounds and fonts into the project. You can also drop files on the window").clicked() { editor.picker.open(); }
        match editor.browser.tab {
            Tab::Materials => { ui.menu_button("+ New material", |ui| for kind in starters::STARTERS { if ui.button(kind).clicked() { editor.ask_name(Naming::Material(kind), kind); ui.close(); } }); }
            Tab::Screens => crate::screens::new_menu(editor, ui),
            Tab::Items => if ui.button("Open the desk").clicked() { editor.book.show(crate::book::Tab::Items); editor.book.open = true; },
            Tab::Prefabs => {
                let some = editor.chosen.is_some();
                if ui.add_enabled(some, egui::Button::new("+ From the chosen objects")).on_hover_text("Shift+click chooses several").clicked() { editor.ask_name(Naming::Prefab, ""); }
            }
            _ => {}
        }
        let help = match editor.browser.tab {
            Tab::Models => "Your own .glb files go in assets/objects", Tab::Pictures if editor.flat.on => "Your own .png and .jpg files go in assets/textures. Click one, then click in the level", Tab::Pictures => "Your own .png and .jpg files go in assets/textures. Drag one onto an object", Tab::Screens => "Double-click to change one. In the level it is shown from the start",
            Tab::Flat if !editor.flat.on => "A level with a flat view is a 2D level. Level > New makes one with everything in it", Tab::Sounds => "Your own .ogg and .wav files go in assets/sounds",
            Tab::Items => "Click, then click where it shall lie. Double-click to change it", Tab::Materials => "Double-click to change one. Click or drag to put it on an object", _ => "Click, then click in the level. Or drag it there",
        };
        ui.weak(help);
    });
    ui.separator();
    let files = scan(world, ui);
    let fx = effects(world);
    let mut things: Vec<Thing> = match editor.browser.tab {
        Tab::Flat => (0..fx.len()).filter(|i| flat::is_ready(world.resource::<Templates>().0[*i].0)).map(Thing::Template).collect(),
        Tab::Screens => screens(world, ui, editor).into_iter().map(Thing::Screen).collect(),
        Tab::Objects | Tab::Effects => (0..fx.len()).filter(|i| fx[*i] == (editor.browser.tab == Tab::Effects) && !flat::is_ready(world.resource::<Templates>().0[*i].0)).map(Thing::Template).collect(),
        Tab::Items => crate::book::names(world).into_iter().map(Thing::Item).collect(),
        Tab::Models => world.resource::<Library>().0.keys().chain(&files.models).cloned().map(Thing::Model).collect(),
        Tab::Materials => world.resource::<Looks>().0.keys().cloned().map(Thing::Material).collect(),
        Tab::Prefabs => files.prefabs.into_iter().map(Thing::Prefab).collect(),
        Tab::Pictures => files.pictures.into_iter().map(Thing::Picture).collect(),
        Tab::Sounds => files.sounds.into_iter().map(Thing::Sound).collect(),
    };
    let find = editor.browser.filter.to_lowercase();
    things.retain(|t| label(world, t).to_lowercase().contains(&find));
    if things.is_empty() { ui.weak(if find.is_empty() { "Nothing here yet" } else { "Nothing found" }); ui.allocate_space(ui.available_size()); return; }
    let across = ((ui.available_width() / (TILE + 8.0)) as usize).max(1);
    egui::ScrollArea::vertical().id_salt(("browser", editor.browser.tab as u8)).auto_shrink(false).show_rows(ui, TILE + 18.0, things.len().div_ceil(across), |ui, rows| {
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for thing in things.iter().skip(row * across).take(across) { tile(world, editor, ui, thing); }
            });
        }
    });
}

fn tile(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, thing: &Thing) {
    let (area, r) = ui.allocate_exact_size(vec2(TILE, TILE + 14.0), Sense::click_and_drag());
    let picture = egui::Rect::from_min_size(area.min, vec2(TILE, TILE - 2.0));
    paint(world, ui, thing, picture);
    let on = editor.placing.as_ref() == Some(thing);
    if on || r.hovered() { ui.painter().rect_stroke(picture, 4.0, Stroke::new(2.0, if on { Color32::from_rgb(255, 180, 70) } else { Color32::from_gray(130) }), StrokeKind::Inside); }
    let name = label(world, thing);
    let mut text = egui::text::LayoutJob::simple_singleline(name.clone(), FontId::proportional(11.5), ui.visuals().text_color());
    text.wrap = egui::text::TextWrapping { max_width: TILE, ..egui::text::TextWrapping::truncate_at_width(TILE) };
    let text = ui.painter().layout_job(text);
    ui.painter().galley(pos2(area.center().x - text.size().x * 0.5, picture.max.y + 1.0), text, Color32::WHITE);
    let r = r.on_hover_text(name.as_str());
    if r.drag_started() { editor.start_placing(thing.clone()); editor.dragging = true; }
    if r.double_clicked() && let Thing::Screen(name) = thing { editor.placing = None; editor.commands.push(Command::ShowScreen(name.clone())); }
    else if r.double_clicked() && let Thing::Item(name) = thing { editor.placing = None; world.resource_mut::<stillwood_kit::items::Book>().add_ready(&[name.clone()]); editor.book.show_item(world, name); }
    else if r.double_clicked() && let Thing::Material(name) = thing { editor.placing = None; editor.canvas.show(name); }
    else if r.clicked() { if on { editor.placing = None; } else { editor.start_placing(thing.clone()); } }
    if matches!(thing, Thing::Material(_) | Thing::Prefab(_) | Thing::Screen(_)) {
        r.context_menu(|ui| {
            if let Thing::Material(name) = thing {
                if ui.button("Change").clicked() { editor.canvas.show(name); ui.close(); }
                if ui.button("Copy").clicked() { editor.commands.push(Command::CopyMaterial(name.clone())); ui.close(); }
            }
            if ui.button("Move to assets/trash").clicked() { editor.commands.push(Command::Trash(thing.clone())); ui.close(); }
        });
    }
}
