//! The desk for what belongs to the whole game: items, recipes, quests and the look of its windows. It writes the file by
//! itself, a moment after each change, and has steps back and forth of its own.
use crate::{Editor, assets, desk, widgets::{color, file}};
use bevy::{platform::collections::HashMap, prelude::*};
use bevy_egui::{EguiTextureHandle, EguiUserTextures, egui::{self, Color32, DragValue, FontId, Slider, Stroke, StrokeKind, pos2, vec2}};
use stillwood::{Engine, prelude::*};
use stillwood_kit::{combat::Weapon, foe, items::{self, Book, COINS, Item, Recipe, Sort, Stack}, prelude::*, talk::{Quest, Step}, wares::Ware};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab { #[default] Items, Recipes, Quests, Look, Languages }
const TABS: [(Tab, &str); 5] = [(Tab::Items, "Items"), (Tab::Recipes, "Recipes"), (Tab::Quests, "Quests"), (Tab::Look, "Look of the windows"), (Tab::Languages, "Languages")];

#[derive(Default)]
pub struct Desk {
    pub open: bool,
    pub tab: Tab,
    pub tongues: crate::tongues::Tongues,
    picked: usize,
    find: String,
    /// The name being written, of the item or quest at this place.
    name: Option<(Tab, usize, String)>,
    past: Vec<Book>,
    future: Vec<Book>,
    /// As it is in the file, or was at the last step.
    last: Option<Book>,
    still: f32,
    /// The cursor is over the desk, so keys belong to it.
    pub over: bool,
}
impl Desk {
    pub fn show(&mut self, tab: Tab) { if self.tab != tab { self.picked = 0; } (self.open, self.tab, self.name) = (true, tab, None); }
    pub fn show_item(&mut self, world: &World, item: &str) { self.show(Tab::Items); self.find.clear(); if let Some(i) = world.resource::<Book>().items.iter().position(|i| i.name == item) { self.picked = i; } }
}

/// Pictures of items, for the panels.
#[derive(Resource, Default)]
pub struct Icons(HashMap<AssetId<Image>, egui::TextureId>);
pub fn icon(world: &mut World, item: &str) -> Option<egui::TextureId> {
    let h = items::picture(world, item).or_else(|| {
        // One of the starter set that this game does not have yet.
        let i = Item::ready().into_iter().find(|i| i.name == item)?;
        let old = world.resource::<Book>().clone();
        world.resource_mut::<Book>().bypass_change_detection().items.push(i);
        let h = items::picture(world, item);
        *world.resource_mut::<Book>().bypass_change_detection() = old;
        h
    })?;
    if let Some(id) = world.resource::<Icons>().0.get(&h.id()) { return Some(*id); }
    let key = h.id();
    let id = world.resource_mut::<EguiUserTextures>().add_image(EguiTextureHandle::Strong(h));
    world.resource_mut::<Icons>().0.insert(key, id);
    Some(id)
}
const WHOLE: egui::Rect = egui::Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };
pub fn paint(world: &mut World, ui: &egui::Ui, item: &str, at: egui::Rect) {
    if let Some(id) = icon(world, item) { ui.painter().image(id, at, WHOLE, Color32::WHITE); }
}

/// Money, what the game has, and what it could have.
pub fn names(world: &World) -> Vec<String> {
    let mut all: Vec<String> = std::iter::once(COINS.to_string()).chain(world.resource::<Book>().items.iter().map(|i| i.name.clone())).collect();
    for i in Item::ready() { if !all.contains(&i.name) { all.push(i.name); } }
    all
}
pub fn sorted(world: &World, sort: Sort) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for i in world.resource::<Book>().items.iter().cloned().chain(Item::ready()) { if i.sort == sort && !all.contains(&i.name) { all.push(i.name); } }
    all
}
pub fn quests(world: &World) -> Vec<String> { world.resource::<Book>().quests.iter().map(|q| q.name.clone()).collect() }

/// Choose an item, with its picture beside it.
pub fn item(ui: &mut egui::Ui, world: &mut World, v: &mut String, none: &str, all: &[String], name: &str) -> bool {
    let old = v.clone();
    ui.push_id(name, |ui| ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(area, 3.0, Color32::from_gray(38));
        if !v.is_empty() { paint(world, ui, v, area); }
        desk::choose(ui, v, 150.0, none, all);
        ui.label(name);
    }));
    *v != old
}
/// A list of items and how many of each. `zero` says what none of them means.
pub fn stacks(ui: &mut egui::Ui, world: &mut World, list: &mut Vec<Stack>, chance: bool, zero: Option<&str>) -> bool {
    let (all, old) = (names(world), list.clone());
    let mut gone = None;
    for (i, s) in list.iter_mut().enumerate() {
        ui.push_id(i, |ui| ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
            paint(world, ui, &s.item, area);
            desk::choose(ui, &mut s.item, 118.0, "none", &all);
            let n = DragValue::new(&mut s.count).speed(0.1).range(if zero.is_some() { 0 } else { 1 }..=9999);
            let none = zero.map(String::from);
            ui.add(n.custom_formatter(move |v, _| if v == 0.0 && let Some(z) = &none { z.clone() } else { format!("{v:.0}") })).on_hover_text("How many");
            if chance { ui.add(DragValue::new(&mut s.chance).speed(0.5).range(1.0..=100.0).max_decimals(0).suffix("%")).on_hover_text("How often it is there"); }
            if ui.small_button("×").clicked() { gone = Some(i); }
        }));
    }
    if let Some(i) = gone { list.remove(i); }
    ui.menu_button("+ Item", |ui| egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for n in &all { if ui.button(n).clicked() { list.push(Stack::new(n, 1)); ui.close(); } }));
    *list != old
}

fn free(taken: impl Fn(&str) -> bool, name: &str) -> String { std::iter::once(name.to_string()).chain((2..).map(|i| format!("{name} {i}"))).find(|n| !taken(n)).unwrap() }

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    editor.book.over = ui.rect_contains_pointer(ui.max_rect());
    let mut close = false;
    ui.horizontal(|ui| {
        for (tab, name) in TABS { if ui.selectable_label(editor.book.tab == tab, name).clicked() { editor.book.show(tab); editor.book.tongues.again(); } }
        ui.separator();
        for (back, name) in [(true, "Undo"), (false, "Redo")] {
            let some = if back { !editor.book.past.is_empty() } else { !editor.book.future.is_empty() };
            if ui.add_enabled(some, egui::Button::new(name)).on_hover_text("For this desk alone").clicked() { step(world, &mut editor.book, back); }
        }
        ui.weak("This belongs to the whole game, in assets/game.ron. It is saved by itself");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("Close").clicked() { close = true; });
    });
    ui.separator();
    if close { editor.book.open = false; editor.book.over = false; return; }
    let mut book = world.resource::<Book>().clone();
    match editor.book.tab { Tab::Items => items_tab(world, editor, ui, &mut book), Tab::Recipes => recipes_tab(world, editor, ui, &mut book), Tab::Quests => quests_tab(world, editor, ui, &mut book), Tab::Look => look_tab(world, ui, &mut book), Tab::Languages => crate::tongues::draw(world, editor, ui, &mut book) }
    if *world.resource::<Book>() != book {
        // What was chosen in a list may be from the starter set.
        let mut used: Vec<String> = book.recipes.iter().flat_map(|r| r.needs.iter().chain([&r.gives]).map(|s| s.item.clone())).chain(book.quests.iter().flat_map(|q| q.reward.iter().map(|s| s.item.clone()))).collect();
        used.extend(book.items.iter().map(|i| i.weapon.ammo.clone()));
        let had = names(world);
        // Not those that were just taken away.
        used.retain(|u| world.resource::<Book>().item(u).is_none() && had.contains(u));
        book.add_ready(&used);
        world.insert_resource(book);
    }
}

/// The list on the left: what is picked, by its place. The names come with what is drawn beside them.
fn list(ui: &mut egui::Ui, world: &mut World, picked: &mut usize, find: &str, rows: &[(String, String)]) {
    let find = find.to_lowercase();
    egui::ScrollArea::vertical().id_salt("book list").auto_shrink(false).show(ui, |ui| for (i, (icon, name)) in rows.iter().enumerate() {
        if !name.to_lowercase().contains(&find) { continue; }
        let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::click());
        if *picked == i || r.hovered() { ui.painter().rect_filled(area, 3.0, if *picked == i { ui.visuals().selection.bg_fill } else { Color32::from_gray(52) }); }
        let mut x = area.min.x + 6.0;
        if !icon.is_empty() { paint(world, ui, icon, egui::Rect::from_min_size(area.min + vec2(3.0, 2.0), vec2(26.0, 26.0))); x += 30.0; }
        ui.painter().with_clip_rect(area).text(pos2(x, area.center().y), egui::Align2::LEFT_CENTER, name, FontId::proportional(13.5), ui.visuals().text_color());
        if r.clicked() { *picked = i; }
    });
}
fn order<T: Clone>(ui: &mut egui::Ui, all: &mut Vec<T>, picked: &mut usize) -> (bool, bool) {
    let (mut copy, mut gone) = (false, false);
    ui.horizontal(|ui| {
        let i = *picked;
        copy = ui.add_enabled(i < all.len(), egui::Button::new("Copy")).clicked();
        gone = ui.add_enabled(i < all.len(), egui::Button::new("Remove")).clicked();
        if ui.add_enabled(i > 0 && i < all.len(), egui::Button::new("⏶")).clicked() { all.swap(i, i - 1); *picked -= 1; }
        if ui.add_enabled(i + 1 < all.len(), egui::Button::new("⏷")).clicked() { all.swap(i, i + 1); *picked += 1; }
    });
    (copy, gone)
}
/// A name is written as a whole, as others are told of the change.
fn name_field(ui: &mut egui::Ui, editing: &mut Option<(Tab, usize, String)>, tab: Tab, at: usize, name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let mut text = editing.as_ref().filter(|(t, i, _)| (*t, *i) == (tab, at)).map_or(name.to_string(), |e| e.2.clone());
    let mut out = None;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(170.0));
        ui.label("Name");
        let new = text.trim().to_string();
        let bad = new.is_empty() || new == COINS || new != name && taken(&new);
        if bad && r.has_focus() { ui.colored_label(Color32::from_rgb(255, 150, 110), if new.is_empty() { "" } else { "taken" }); }
        if r.has_focus() { *editing = Some((tab, at, text.clone())); }
        if r.lost_focus() { *editing = None; if !bad && new != name { out = Some(new); } }
    });
    out
}
fn slide(ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str) { ui.add(Slider::new(v, min..=max).clamping(egui::SliderClamping::Never).max_decimals(2).text(name)); }
fn rgb(ui: &mut egui::Ui, name: &str, c: &mut [f32; 3]) { let mut v = Color::srgb_from_array(*c); if color(ui, name, &mut v) { let s = v.to_srgba(); *c = [s.red, s.green, s.blue]; } }
fn line(ui: &mut egui::Ui, v: &mut String, hint: &str, name: &str) { ui.horizontal(|ui| { ui.add(egui::TextEdit::singleline(v).desired_width(170.0).hint_text(hint)); ui.label(name); }); }

/// The three parts of the desk: a list, and two or three columns that scroll together.
fn split(ui: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let area = ui.available_rect_before_wrap();
    let wide = 230.0;
    ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(area.min, pos2(area.min.x + wide, area.max.y))), left);
    ui.painter().vline(area.min.x + wide + 7.0, area.y_range(), Stroke::new(1.0, Color32::from_gray(60)));
    ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(pos2(area.min.x + wide + 16.0, area.min.y), area.max)), |ui| egui::ScrollArea::vertical().id_salt("book form").auto_shrink(false).show(ui, right));
}

const WEAPONS: [(&str, fn() -> Weapon); 11] = [("Sword", Weapon::sword), ("Dagger", Weapon::dagger), ("Axe", Weapon::axe), ("Hammer", Weapon::hammer), ("Spear", Weapon::spear), ("Bow", Weapon::bow), ("Magic staff", Weapon::staff), ("Pistol", Weapon::pistol), ("Rifle", Weapon::rifle), ("Shotgun", Weapon::shotgun), ("Launcher", Weapon::launcher)];

fn items_tab(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, book: &mut Book) {
    let rows: Vec<(String, String)> = book.items.iter().map(|i| (i.name.clone(), i.name.clone())).collect();
    let mut desk = std::mem::take(&mut editor.book);
    if desk.picked >= book.items.len() { desk.picked = book.items.len().saturating_sub(1); }
    let (d, w) = (&mut desk, &mut *world);
    let shared = std::cell::RefCell::new((d, w, book, editor));
    split(ui, |ui| {
        let (d, world, book, _) = &mut *shared.borrow_mut();
        ui.horizontal(|ui| {
            if ui.button("+ New").clicked() { let name = free(|n| book.item(n).is_some(), "New item"); book.items.push(Item { name, ..default() }); d.picked = book.items.len() - 1; d.find.clear(); }
            ui.menu_button("+ Ready made", |ui| egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                let more: Vec<String> = Item::ready().into_iter().map(|i| i.name).filter(|n| book.item(n).is_none()).collect();
                if more.is_empty() { ui.weak("All of them are here"); }
                if !more.is_empty() && ui.button("All of them").clicked() { book.add_ready(&more); ui.close(); }
                for n in more { if ui.button(&n).clicked() { book.add_ready(&[n]); d.picked = book.items.len() - 1; ui.close(); } }
            }));
        });
        ui.add(egui::TextEdit::singleline(&mut d.find).hint_text("Search").desired_width(214.0));
        let (copy, gone) = order(ui, &mut book.items, &mut d.picked);
        if copy { let mut i = book.items[d.picked].clone(); i.name = free(|n| book.item(n).is_some(), &i.name); book.items.push(i); d.picked = book.items.len() - 1; }
        if gone { book.items.remove(d.picked); }
        list(ui, world, &mut d.picked, &d.find, &rows);
    }, |ui| {
        let (d, world, book, editor) = &mut *shared.borrow_mut();
        if book.items.is_empty() { ui.add_space(20.0); ui.label("What can be carried, used, bought and fought with. Take some that are ready made, or begin with a new one."); return; }
        let at = d.picked.min(book.items.len() - 1);
        let old = book.items[at].name.clone();
        if let Some(new) = name_field(ui, &mut d.name, Tab::Items, at, &old, |n| book.items.iter().enumerate().any(|(i, x)| i != at && x.name == n)) {
            book.rename(&old, &new);
            let known: Vec<String> = book.items.iter().map(|i| i.name.clone()).collect();
            editor.later(move |world| rename(world, &old, &new, &known));
        }
        let (ammo, ready): (Vec<String>, _) = (names(world).into_iter().filter(|n| n != COINS).collect(), Item::ready());
        let i = &mut book.items[at];
        let (pictures, sounds, models) = (assets::pictures(world, ui), assets::sounds(world, ui), world.resource::<Library>().0.keys().cloned().chain(assets::models(world, ui)).collect::<Vec<_>>());
        ui.columns(3, |ui| {
            let u = &mut ui[0];
            u.add(egui::TextEdit::multiline(&mut i.about).desired_rows(2).desired_width(230.0).hint_text("What the player reads about it"));
            egui::ComboBox::from_label("What it is").selected_text(Sort::ALL.iter().find(|s| s.0 == i.sort).map_or("", |s| s.1)).show_ui(u, |ui| for (s, name) in Sort::ALL {
                if ui.selectable_label(i.sort == s, name).clicked() { i.sort = s; if matches!(s, Sort::Weapon | Sort::Armor | Sort::Shield) { i.stack = 1; } }
            });
            u.horizontal(|ui| { ui.add(DragValue::new(&mut i.price).speed(0.2)); ui.label("coins it costs"); });
            u.horizontal(|ui| { ui.add(DragValue::new(&mut i.stack).speed(0.1).range(1..=9999)); ui.label("in one place of the bag"); });
            file(u, "Sound", "none", &mut i.sound, &sounds);
            line(u, &mut i.signal, "none", "Signal when used");
            u.add_space(6.0);
            if u.button("Put it into the level").on_hover_text("Then click where it shall lie").clicked() { editor.start_placing(crate::stage::Thing::Item(i.name.clone())); }

            let u = &mut ui[1];
            let (area, _) = u.allocate_exact_size(vec2(96.0, 96.0), egui::Sense::hover());
            u.painter().rect_filled(area, 6.0, Color32::from_gray(34));
            paint(world, u, &i.name, area);
            egui::ComboBox::from_label("Shape").selected_text(format!("{:?}", i.shape)).height(400.0).show_ui(u, |ui| for s in Ware::ALL { ui.selectable_value(&mut i.shape, s, format!("{s:?}")); });
            rgb(u, "Color", &mut i.color);
            file(u, "Model", "the shape", &mut i.model, &models);
            file(u, "Picture", "made from the shape", &mut i.picture, &pictures);
            if !i.model.is_empty() && i.picture.is_empty() { u.weak("The bag still shows the shape, unless it has a picture"); }

            let u = &mut ui[2];
            match i.sort {
                Sort::Weapon => weapon(u, i, &ammo, &sounds, &ready),
                Sort::Armor => slide(u, &mut i.guard, 0.0, 90.0, "% of each blow taken away"),
                Sort::Shield => { slide(u, &mut i.guard, 0.0, 100.0, "% of a blow it stops"); u.weak("While the guard button is held. Raised just in time it stops everything and staggers the other one"); }
                Sort::Food => slide(u, &mut i.heals, 0.0, 200.0, "Health it gives"),
                Sort::Key => { u.weak("Opens chests that ask for it. It cannot be sold or dropped"); }
                Sort::Thing => { u.weak("For recipes, quests and trade, or as ammunition. With a signal it can be used"); }
            }
        });
    });
    let (_, _, _, editor) = shared.into_inner();
    editor.book = desk;
}

fn weapon(ui: &mut egui::Ui, i: &mut Item, ammo: &[String], sounds: &[String], ready: &[Item]) {
    let w = &mut i.weapon;
    ui.horizontal(|ui| {
        ui.menu_button("Start from…", |ui| for (name, make) in WEAPONS { if ui.button(name).clicked() { *w = Weapon { sound: w.sound.clone(), hit_sound: w.hit_sound.clone(), reload_sound: w.reload_sound.clone(), ..make() }; if let Some(r) = ready.iter().find(|r| r.name == name) { i.shape = r.shape; } ui.close(); } });
        ui.weak(format!("{:.0} harm a second", w.power()));
    });
    ui.horizontal(|ui| { ui.selectable_value(&mut w.shot, false, "Strikes"); ui.selectable_value(&mut w.shot, true, "Shoots"); ui.checkbox(&mut w.auto, "As long as held"); });
    slide(ui, &mut w.harm, 1.0, 150.0, "Harm");
    slide(ui, &mut w.every, 0.05, 3.0, "Seconds between attacks");
    slide(ui, &mut w.delay, 0.0, 1.0, "Seconds until it lands");
    slide(ui, &mut w.push, 0.0, 15.0, "Pushes back");
    if w.shot {
        slide(ui, &mut w.speed, 5.0, 250.0, "Metres per second");
        slide(ui, &mut w.drop, 0.0, 2.0, "Falls");
        slide(ui, &mut w.spread, 0.0, 15.0, "Strays, degrees");
        ui.add(Slider::new(&mut w.pellets, 1..=20).text("At once"));
        slide(ui, &mut w.blast, 0.0, 10.0, "Explodes, metres");
        rgb(ui, "Color of the shot", &mut w.color);
        ui.horizontal(|ui| { desk::choose(ui, &mut w.ammo, 130.0, "none, never runs out", ammo); ui.label("Ammunition"); });
        ui.add(Slider::new(&mut w.magazine, 0..=100).text("Shots until reloading"));
        if w.magazine > 0 { slide(ui, &mut w.reload, 0.1, 5.0, "Seconds to reload"); }
    } else {
        slide(ui, &mut w.reach, 0.5, 6.0, "Reaches, metres");
        slide(ui, &mut w.angle, 10.0, 360.0, "Sweeps, degrees");
    }
    file(ui, "Sound", "a plain one", &mut w.sound, sounds);
    file(ui, "Sound of a hit", "a plain one", &mut w.hit_sound, sounds);
    if w.magazine > 0 { file(ui, "Sound of reloading", "none", &mut w.reload_sound, sounds); }
    line(ui, &mut w.clip, "found by itself", "Animation of models");
}

fn recipes_tab(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, book: &mut Book) {
    let rows: Vec<(String, String)> = book.recipes.iter().map(|r| (r.gives.item.clone(), if r.gives.item.is_empty() { "Nothing yet".into() } else if r.gives.count > 1 { format!("{} x{}", r.gives.item, r.gives.count) } else { r.gives.item.clone() })).collect();
    let desk = &mut editor.book;
    if desk.picked >= book.recipes.len() { desk.picked = book.recipes.len().saturating_sub(1); }
    let shared = std::cell::RefCell::new((desk, &mut *world, book));
    split(ui, |ui| {
        let (d, world, book) = &mut *shared.borrow_mut();
        if ui.button("+ New").clicked() { book.recipes.push(Recipe::default()); d.picked = book.recipes.len() - 1; }
        let (copy, gone) = order(ui, &mut book.recipes, &mut d.picked);
        if copy { let r = book.recipes[d.picked].clone(); book.recipes.push(r); d.picked = book.recipes.len() - 1; }
        if gone { book.recipes.remove(d.picked); }
        list(ui, world, &mut d.picked, "", &rows);
    }, |ui| {
        let (d, world, book) = &mut *shared.borrow_mut();
        let mut places: Vec<String> = book.recipes.iter().map(|r| r.place.clone()).chain(world.query::<&Workbench>().iter(world).map(|b| b.place.clone())).filter(|p| !p.is_empty()).collect();
        places.sort(); places.dedup();
        let Some(r) = book.recipes.get_mut(d.picked) else { ui.add_space(20.0); ui.label("What the player can make out of other things, at a workbench or anywhere."); return };
        let all = names(world);
        ui.columns(2, |ui| {
            let u = &mut ui[0];
            u.strong("Makes");
            item(u, world, &mut r.gives.item, "nothing", &all, "Item");
            u.horizontal(|ui| { ui.add(DragValue::new(&mut r.gives.count).speed(0.1).range(1..=999)); ui.label("at once"); });
            u.horizontal(|ui| { desk::list(ui, &mut r.place, 190.0, "anywhere", &places); ui.label("Workbench"); }).response.on_hover_text("The place a Workbench has. Those without one are made anywhere, with the action \"Open or close making things\" of a button on a screen");
            let u = &mut ui[1];
            u.strong("Out of");
            stacks(u, world, &mut r.needs, false, None);
        });
    });
}

fn quests_tab(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, book: &mut Book) {
    let rows: Vec<(String, String)> = book.quests.iter().map(|q| (String::new(), q.name.clone())).collect();
    let mut desk = std::mem::take(&mut editor.book);
    if desk.picked >= book.quests.len() { desk.picked = book.quests.len().saturating_sub(1); }
    let shared = std::cell::RefCell::new((&mut desk, &mut *world, book, editor));
    split(ui, |ui| {
        let (d, world, book, _) = &mut *shared.borrow_mut();
        ui.horizontal(|ui| {
            if ui.button("+ New").clicked() { let name = free(|n| book.quest(n).is_some(), "New quest"); book.quests.push(Quest { name, steps: vec![Step { text: "Find it".into(), rule: String::new() }], ..default() }); d.picked = book.quests.len() - 1; }
            let ready = Quest::herbs();
            if book.quest(&ready.name).is_none() && ui.button("+ Example").on_hover_text("Goes with \"Healer with a quest\" among the objects").clicked() { book.add_ready(&["Herb".into(), "Health potion".into()]); book.quests.push(ready); d.picked = book.quests.len() - 1; }
        });
        let (copy, gone) = order(ui, &mut book.quests, &mut d.picked);
        if copy { let mut q = book.quests[d.picked].clone(); q.name = free(|n| book.quest(n).is_some(), &q.name); book.quests.push(q); d.picked = book.quests.len() - 1; }
        if gone { book.quests.remove(d.picked); }
        list(ui, world, &mut d.picked, "", &rows);
    }, |ui| {
        let (d, world, book, editor) = &mut *shared.borrow_mut();
        if book.quests.is_empty() { ui.add_space(20.0); ui.label("Something to do, in steps, with a reward. A talk or a script begins it."); return; }
        let at = d.picked.min(book.quests.len() - 1);
        let old = book.quests[at].name.clone();
        if let Some(new) = name_field(ui, &mut d.name, Tab::Quests, at, &old, |n| book.quests.iter().enumerate().any(|(i, x)| i != at && x.name == n)) {
            book.quests[at].name = new.clone();
            editor.later(move |world| rename_quest(world, &old, &new));
        }
        let all: Vec<String> = names(world);
        let mut kinds: Vec<String> = world.query_filtered::<&Name, With<foe::Foe>>().iter(world).map(|n| foe::kind(n).to_string()).collect();
        kinds.sort(); kinds.dedup();
        let q = &mut book.quests[at];
        ui.columns(2, |ui| {
            let u = &mut ui[0];
            u.add(egui::TextEdit::multiline(&mut q.about).desired_rows(2).desired_width(300.0).hint_text("What the player reads about it"));
            u.strong("Reward");
            stacks(u, world, &mut q.reward, false, None);
            line(u, &mut q.signal, "none", "Signal when done");
            u.add_space(4.0);
            u.weak("It begins with the box \"Quest\" in a talk or in a script.");
            let u = &mut ui[1];
            u.strong("Steps");
            let (mut gone, mut up) = (None, None);
            for (i, s) in q.steps.iter_mut().enumerate() {
                u.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}.", i + 1));
                        ui.add(egui::TextEdit::singleline(&mut s.text).desired_width(280.0).hint_text("What to do now"));
                        if i > 0 && ui.small_button("⏶").clicked() { up = Some(i); }
                        if ui.small_button("×").clicked() { gone = Some(i); }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.add(egui::TextEdit::singleline(&mut s.rule).desired_width(180.0).hint_text("a talk or script says so"));
                        ui.menu_button("Goes on when…", |ui| {
                            ui.menu_button("The player has", |ui| egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for n in &all { if ui.button(n).clicked() { s.rule = if n == COINS { "coins >= 10".into() } else { format!("item:{n} >= 1") }; if s.text.is_empty() { s.text = format!("Find {n}"); } ui.close(); } }));
                            ui.menu_button("Enemies fell", |ui| {
                                if ui.button("Of any kind").clicked() { s.rule = "killed >= 1".into(); ui.close(); }
                                for k in &kinds { if ui.button(k).clicked() { s.rule = format!("killed:{k} >= 1"); if s.text.is_empty() { s.text = format!("Defeat: {k}"); } ui.close(); } }
                            }).response.on_hover_text("Counted since the game began, by the name of the object without the number behind it");
                            if ui.button("A talk or a script says so").clicked() { s.rule.clear(); ui.close(); }
                        });
                    });
                });
            }
            if let Some(i) = up { q.steps.swap(i, i - 1); }
            if let Some(i) = gone { q.steps.remove(i); }
            if u.button("+ Step").clicked() { q.steps.push(Step::default()); }
            u.weak("{item:Herb} or {killed:Wolf} in the words shows a number");
        });
    });
    let (_, _, _, editor) = shared.into_inner();
    editor.book = desk;
}

fn look_tab(world: &mut World, ui: &mut egui::Ui, book: &mut Book) {
    let (fonts, pictures, sounds) = (assets::fonts(world, ui), assets::pictures(world, ui), assets::sounds(world, ui));
    let s = &mut book.style;
    ui.columns(2, |ui| {
        let u = &mut ui[0];
        u.weak("The bag, shops, talks and quests look like this. Screens you make yourself have looks of their own.");
        u.menu_button("Start from…", |ui| for (name, back, edge, text, accent, radius) in [
            ("Dark and gold", [0.06, 0.065, 0.08, 0.96], [0.42, 0.36, 0.24, 1.0], [0.92, 0.9, 0.85, 1.0], [0.95, 0.75, 0.35, 1.0], 8.0),
            ("Paper", [0.87, 0.81, 0.68, 0.98], [0.42, 0.29, 0.17, 1.0], [0.2, 0.14, 0.09, 1.0], [0.62, 0.22, 0.12, 1.0], 3.0),
            ("Glass", [0.05, 0.12, 0.18, 0.72], [0.3, 0.75, 0.9, 0.8], [0.88, 0.97, 1.0, 1.0], [0.35, 0.9, 1.0, 1.0], 2.0),
            ("Forest", [0.08, 0.13, 0.09, 0.96], [0.36, 0.48, 0.28, 1.0], [0.9, 0.93, 0.84, 1.0], [0.75, 0.88, 0.42, 1.0], 12.0),
            ("Plain", [0.12, 0.12, 0.13, 1.0], [0.3, 0.3, 0.32, 1.0], [0.95, 0.95, 0.95, 1.0], [0.45, 0.65, 1.0, 1.0], 4.0),
        ] { if ui.button(name).clicked() { (s.back, s.edge, s.text, s.accent, s.radius) = (back, edge, text, accent, radius); ui.close(); } });
        for (c, name) in [(&mut s.back, "Behind everything"), (&mut s.edge, "Edges and buttons"), (&mut s.text, "Words"), (&mut s.accent, "Titles and what is chosen")] {
            let mut v = Color::srgba(c[0], c[1], c[2], c[3]);
            if color(u, name, &mut v) { let x = v.to_srgba(); *c = [x.red, x.green, x.blue, x.alpha]; }
        }
        slide(u, &mut s.radius, 0.0, 30.0, "Round corners");
        file(u, "Font", "the plain one", &mut s.font, &fonts);
        file(u, "Frame", "none", &mut s.picture, &pictures);
        if !s.picture.is_empty() { slide(u, &mut s.slice, 0.0, 128.0, "Pixels of its sides that keep their size"); }
        file(u, "Sound of buttons", "none", &mut s.click, &sounds);
        u.separator();
        u.checkbox(&mut book.as_left, "Levels stay as they were left").on_hover_text("When the player comes back to a level, what was taken is gone and who was beaten stays so. Otherwise it begins anew");
        // How it will look, about.
        let u = &mut ui[1];
        let (area, _) = u.allocate_exact_size(vec2(340.0, 210.0), egui::Sense::hover());
        let c = |v: [f32; 4]| { let [r, g, b, a] = v.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8); Color32::from_rgba_unmultiplied(r, g, b, a) };
        let p = u.painter();
        p.rect_filled(area, 0.0, Color32::from_rgb(92, 112, 86));
        let r = area.shrink(16.0);
        p.rect_filled(r, s.radius, c(s.back));
        p.rect_stroke(r, s.radius, Stroke::new(1.5, c(s.edge)), StrokeKind::Inside);
        p.text(r.min + vec2(16.0, 12.0), egui::Align2::LEFT_TOP, "Bag", FontId::proportional(22.0), c(s.accent));
        p.hline(r.x_range().shrink(16.0), r.min.y + 44.0, Stroke::new(1.0, c(s.edge)));
        p.text(r.min + vec2(16.0, 58.0), egui::Align2::LEFT_TOP, "Health potion   x3", FontId::proportional(15.0), c(s.text));
        for (i, (name, on)) in [("Use", true), ("Drop", false)].into_iter().enumerate() {
            let b = egui::Rect::from_min_size(r.min + vec2(16.0 + i as f32 * 96.0, 96.0), vec2(86.0, 32.0));
            p.rect_filled(b, s.radius * 0.7, c(if on { [s.accent[0], s.accent[1], s.accent[2], 0.55] } else { [s.edge[0], s.edge[1], s.edge[2], 0.35] }));
            p.text(b.center(), egui::Align2::CENTER_CENTER, name, FontId::proportional(15.0), c(s.text));
        }
    });
    // So that the desk keeps its height.
    ui.allocate_space(ui.available_size());
}

/// The objects of this level follow the new name. Other levels are files, and are told about.
fn rename(world: &mut World, old: &str, new: &str, known: &[String]) -> String {
    let all: Vec<Entity> = world.query_filtered::<Entity, (With<Placed>, Without<Unsaved>)>().iter(world).collect();
    for e in all {
        let mut e = world.entity_mut(e);
        items::mentions(&mut e, &mut |n| if n == old { *n = new.into(); }, &mut |t| *t = items::in_text(t, old, new, known));
    }
    crate::history::commit(world);
    others(world, old, new)
}
fn rename_quest(world: &mut World, old: &str, new: &str) -> String {
    use stillwood_kit::{script, sheet::Edit, talk};
    let mark = (format!("quest:{old}"), format!("quest:{new}"));
    let fix = |sheet: &mut stillwood_kit::sheet::Sheet, specs| {
        sheet.each(specs, |k| *k == Edit::Quest, &mut |q| if q == old { *q = new.into(); });
        sheet.each(specs, |k| matches!(k, Edit::Rule | Edit::Text), &mut |t| if t.contains(&mark.0) { *t = t.replace(&mark.0, &mark.1); });
    };
    for mut t in world.query::<&mut Talk>().iter_mut(world) { let mut s = t.sheet.clone(); fix(&mut s, talk::SPECS); if s != t.sheet { t.sheet = s; } }
    for mut t in world.query::<&mut Script>().iter_mut(world) { let mut s = t.sheet.clone(); fix(&mut s, script::SPECS); if s != t.sheet { t.sheet = s; } }
    crate::history::commit(world);
    others(world, old, new)
}
fn others(world: &World, old: &str, new: &str) -> String {
    let now = world.resource::<stillwood::level::Level>().path.clone();
    let quoted = format!("\"{old}\"");
    let list: Vec<String> = assets::levels(world).into_iter().filter(|l| { let p = crate::levels(world).join(format!("{l}.ron")); now.as_ref() != Some(&p) && std::fs::read_to_string(p).is_ok_and(|t| t.contains(&quoted)) }).collect();
    if list.is_empty() { format!("'{old}' is now called '{new}', also in this level") } else { format!("'{old}' is now called '{new}'. These levels still have the old name: {}", list.join(", ")) }
}

pub fn step(world: &mut World, desk: &mut Desk, back: bool) {
    let now = world.resource::<Book>().clone();
    // A change that is not a step yet is one now.
    if desk.last.as_ref().is_some_and(|l| *l != now) { desk.past.extend(desk.last.replace(now.clone())); desk.future.clear(); }
    let Some(to) = (if back { desk.past.pop() } else { desk.future.pop() }) else { return };
    if back { desk.future.push(now) } else { desk.past.push(now) }
    write(world, &to);
    desk.last = Some(to.clone());
    desk.name = None;
    world.insert_resource(to);
}
fn write(world: &mut World, book: &Book) {
    let Some(file) = items::file(world) else { return };
    // Never over one that this program cannot read.
    if std::fs::read_to_string(&file).is_ok_and(|t| Book::read(&t).is_err()) { let _ = std::fs::rename(&file, file.with_file_name("game (could not be read).ron")); }
    let half = file.with_extension("ron.new");
    if let Err(e) = std::fs::create_dir_all(&world.resource::<Engine>().assets).and_then(|_| std::fs::write(&half, book.write())).and_then(|_| std::fs::rename(&half, &file)) { error!("could not write {}: {e}", file.display()); world.resource_mut::<Editor>().say(format!("could not write {}: {e}", file.display())); }
}
/// Write what changed once it has been still for a moment, and at the end.
pub fn watch(world: &mut World) {
    let ending = !world.resource::<Messages<AppExit>>().is_empty();
    let dt = world.resource::<Time<bevy::time::Real>>().delta_secs();
    let changed = world.resource_ref::<Book>().is_changed();
    let mut editor = world.resource_mut::<Editor>();
    let desk = &mut editor.bypass_change_detection().book;
    if desk.last.is_none() {
        // What the file holds, as something may have been added since it was read.
        let old = items::file(world).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| Book::read(&t).ok()).unwrap_or_default();
        let new = *world.resource::<Book>() != old;
        let desk = &mut world.resource_mut::<Editor>().book;
        (desk.last, desk.still) = (Some(old), if new { 0.6 } else { 0.0 });
        return;
    }
    if desk.last.is_some() && !changed && desk.still <= 0.0 && !ending { return; }
    if changed { desk.still = 0.6; } else { desk.still -= dt; }
    if desk.last.is_some() && desk.still > 0.0 && !ending { return; }
    let now = world.resource::<Book>().clone();
    let desk = &mut world.resource_mut::<Editor>().book;
    let Some(old) = desk.last.replace(now.clone()) else { return };
    desk.still = 0.0;
    if old == now { return; }
    desk.past.push(old);
    if desk.past.len() > 100 { desk.past.remove(0); }
    desk.future.clear();
    write(world, &now);
}
pub fn button(editor: &mut Editor, ui: &mut egui::Ui) {
    if ui.selectable_label(editor.book.open, "Game").on_hover_text("Items, recipes, quests and the look of the windows: what belongs to the whole game").clicked() {
        editor.book.open = !editor.book.open;
        if editor.book.open { editor.screens.open = None; }
    }
}
