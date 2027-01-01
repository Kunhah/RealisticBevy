//! The languages of the game: all its words in a table, with the translation beside them.
use crate::Editor;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, vec2};
use stillwood_kit::{items::Book, language::{self, KNOWN, Language, Languages}};

#[derive(Default)]
pub struct Tongues { picked: String, find: String, missing: bool, words: Vec<(String, String)>, read: bool, other: String, still: Option<f32> }
impl Tongues {
    /// The words are gathered again when the desk is opened.
    pub fn again(&mut self) { self.read = false; }
}

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, book: &mut Book) {
    let t = &mut editor.book.tongues;
    if !t.read { t.words = language::gather(world); t.read = true; }
    let fonts = crate::assets::fonts(world, ui);
    let mut all = world.resource_mut::<Languages>();
    if !all.list.iter().any(|l| l.name == t.picked) { t.picked = all.list.first().map(|l| l.name.clone()).unwrap_or_default(); }
    let mut write: Vec<String> = Vec::new();
    ui.horizontal(|ui| {
        let own = language::original(book).to_string();
        egui::ComboBox::from_label("Written in").selected_text(&own).show_ui(ui, |ui| for (name, ..) in KNOWN { if ui.selectable_label(own == name, name).clicked() { book.language = name.into(); } });
        ui.separator();
        for l in &all.list {
            let done = t.words.iter().filter(|w| known(l, &w.0)).count();
            if ui.selectable_label(t.picked == l.name, format!("{}  {done}/{}", l.name, t.words.len())).clicked() { t.picked = l.name.clone(); }
        }
        ui.menu_button("+ Language", |ui| {
            for (name, ..) in KNOWN { if name != own && !all.list.iter().any(|l| l.name == name) && ui.button(name).clicked() { t.picked = name.into(); write.push(name.into()); ui.close(); } }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut t.other).desired_width(110.0).hint_text("Another one"));
                let name = t.other.trim().to_string();
                let good = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':']) && !all.list.iter().any(|l| l.name == name);
                if ui.add_enabled(good, egui::Button::new("Add")).clicked() { t.picked = name.clone(); write.push(name); t.other.clear(); ui.close(); }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let now = all.now().map(String::from);
            let mut new = now.clone();
            egui::ComboBox::from_label("Play here in").selected_text(now.as_deref().unwrap_or(&own)).show_ui(ui, |ui| { ui.selectable_value(&mut new, None, &own); for l in &all.list { ui.selectable_value(&mut new, Some(l.name.clone()), &l.name); } });
            if new != now { all.choose(new.as_deref().unwrap_or("")); }
        });
    });
    for n in &write { all.list.push(Language { name: n.clone(), ..default() }); }
    all.list.sort_by(|a, b| a.name.cmp(&b.name));
    let Some(i) = all.list.iter().position(|l| l.name == t.picked) else {
        ui.add_space(12.0);
        ui.label("Every word of the game stands in a table here once there is a second language. Add one above.");
        ui.weak("Players get the language of their computer. A button can send the signal language:next, or language:Deutsch, to choose another. {language} in a text is the name of the present one.");
        return;
    };
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut t.find).desired_width(200.0).hint_text("Search"));
        ui.checkbox(&mut t.missing, "Only what is missing");
        if ui.button("Look for words again").on_hover_text("In all levels, screens, prefabs, items and quests").clicked() { t.read = false; }
        let old: Vec<String> = all.list[i].words.keys().filter(|k| !t.words.iter().any(|w| w.0 == **k)).cloned().collect();
        if !old.is_empty() && ui.button(format!("Remove {} old words", old.len())).on_hover_text("They are nowhere in the game any more").clicked() { let l = &mut all.list[i]; for k in &old { l.words.remove(k); } t.still = Some(0.0); }
        if crate::widgets::file(ui, "Font", "the usual", &mut all.list[i].font, &fonts) { t.still = Some(0.0); }
        ui.weak(format!("Saved by itself in assets/languages/{}.csv, which opens in any spreadsheet", t.picked));
    });
    let find = t.find.to_lowercase();
    let l = &all.list[i];
    let shown: Vec<usize> = (0..t.words.len()).filter(|n| { let w = &t.words[*n]; (find.is_empty() || w.0.to_lowercase().contains(&find) || l.words.get(&w.0).is_some_and(|x| x.to_lowercase().contains(&find))) && !(t.missing && known(l, &w.0)) }).collect();
    let mut changed: Option<(String, String)> = None;
    let wide = (ui.available_width() - 130.0) * 0.5;
    egui::ScrollArea::vertical().id_salt("words").auto_shrink(false).show_rows(ui, 24.0, shown.len(), |ui, rows| for n in rows {
        let (text, from) = &t.words[shown[n]];
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(wide, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_width(wide); ui.add(egui::Label::new(text.replace('\n', " ⏎ ")).truncate()).on_hover_text(text); });
            let ready = language::ready(&l.name, text);
            let mut new = l.words.get(text).cloned().unwrap_or_default();
            let hint = egui::RichText::new(ready.unwrap_or("missing")).color(if ready.is_some() { Color32::from_gray(150) } else { Color32::from_rgb(170, 110, 80) });
            if ui.add(egui::TextEdit::singleline(&mut new).id_salt(("word", text)).desired_width(wide - 10.0).hint_text(hint)).changed() { changed = Some((text.clone(), new)); }
            ui.weak(from);
        });
    });
    if let Some((text, new)) = changed { let l = &mut all.list[i]; if new.is_empty() { l.words.remove(&text); } else { l.words.insert(text, new); } t.still = Some(0.7); }
    if !write.is_empty() { t.still = Some(0.0); }
}
fn known(l: &Language, text: &str) -> bool { l.words.get(text).is_some_and(|w| !w.trim().is_empty()) || language::ready(&l.name, text).is_some() }

/// Write a table once it has been still for a moment, and at the end.
pub fn watch(world: &mut World, mut lettered: Local<bool>) {
    // The plain letters know no accents, so a game in several languages gets a font that does.
    let several = world.get_resource::<Languages>().is_some_and(|l| !l.list.is_empty());
    if several && !std::mem::replace(&mut *lettered, several) {
        let assets = world.resource::<stillwood::Engine>().assets.clone();
        if let Err(e) = crate::art::write_font(&assets) { error!("{e}"); }
        world.resource_mut::<Languages>().again();
    }
    *lettered = several;
    let ending = !world.resource::<Messages<AppExit>>().is_empty();
    let dt = world.resource::<Time<bevy::time::Real>>().delta_secs();
    let mut editor = world.resource_mut::<Editor>();
    let t = &mut editor.bypass_change_detection().book.tongues;
    let Some(left) = t.still else { return };
    if left > dt && !ending { t.still = Some(left - dt); return; }
    t.still = None;
    let name = t.picked.clone();
    let Some(l) = world.get_resource::<Languages>().and_then(|l| l.list.iter().find(|l| l.name == name).cloned()) else { return };
    let result = language::write(world, &l);
    world.resource_mut::<Languages>().again();
    if let Err(e) = result { error!("{e}"); world.resource_mut::<Editor>().say(e); }
}
