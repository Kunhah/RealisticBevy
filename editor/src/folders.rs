//! The list of objects: folders, and groups that are chosen and moved as one.
use crate::{Command, Editor};
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, RichText, Sense};
use std::collections::{BTreeMap, HashMap, HashSet};
use stillwood::{level::Folder, native::Native, prelude::*};
use stillwood_kit::prelude::*;

#[derive(Default)]
pub struct List {
    open: HashSet<String>,
    /// Not shown while editing.
    aside: HashSet<String>,
    /// What was chosen when the list was drawn last.
    last: Option<Entity>,
    /// A folder with its new name.
    rename: Option<(String, String)>,
    /// The next choice is this object alone, though it belongs to a group.
    pub single: bool,
}
/// Being pulled to another folder.
struct Pulled(Vec<Entity>);

#[derive(Clone, Debug, PartialEq)]
enum Row { Folder { path: String, deep: usize, count: usize, together: bool }, Object { e: Entity, name: String, deep: usize } }

/// "rock 2" before "rock 10".
fn natural(name: &str) -> (String, u32) {
    let text = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (text.to_lowercase(), name[text.len()..].parse().unwrap_or(0))
}
/// The folder itself, or one inside of it.
fn within(path: &str, folder: &str) -> bool { path == folder || path.strip_prefix(folder).is_some_and(|r| r.starts_with('/')) }
/// Without the slashes that would make other folders of it.
fn clean(path: &str) -> String { path.split('/').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/") }

fn objects(world: &mut World) -> Vec<(Entity, String, Option<Folder>)> {
    world.query_filtered::<(Entity, Option<&Name>, &Placed, Option<&Folder>), Without<Unsaved>>().iter(world)
        .map(|(e, n, p, f)| (e, n.map_or_else(|| if p.model.is_empty() { "Object".into() } else { p.model.clone() }, |n| n.to_string()), f.cloned())).collect()
}
pub fn members(world: &mut World, folder: &str) -> Vec<Entity> { world.query_filtered::<(Entity, &Folder), (With<Placed>, Without<Unsaved>)>().iter(world).filter(|(_, f)| within(&f.path, folder)).map(|(e, _)| e).collect() }

fn rows(list: Vec<(Entity, String, Option<Folder>)>, open: &HashSet<String>) -> Vec<Row> {
    let mut folders: BTreeMap<String, (usize, bool)> = BTreeMap::new();
    let mut inside: HashMap<String, Vec<(Entity, String)>> = HashMap::new();
    for (e, name, f) in list {
        let f = f.unwrap_or_default();
        let mut at = 0;
        while at < f.path.len() {
            at = f.path[at..].find('/').map_or(f.path.len(), |i| at + i);
            let known = folders.entry(f.path[..at].to_string()).or_default();
            known.0 += 1;
            known.1 |= f.together && at == f.path.len();
            at += 1;
        }
        inside.entry(f.path).or_default().push((e, name));
    }
    fn walk(at: &str, deep: usize, folders: &BTreeMap<String, (usize, bool)>, inside: &mut HashMap<String, Vec<(Entity, String)>>, open: &HashSet<String>, out: &mut Vec<Row>) {
        let mut here: Vec<&String> = folders.keys().filter(|k| if at.is_empty() { !k.contains('/') } else { k.strip_prefix(at).and_then(|r| r.strip_prefix('/')).is_some_and(|r| !r.contains('/')) }).collect();
        here.sort_by_cached_key(|n| natural(n));
        for f in here {
            let (count, together) = folders[f];
            out.push(Row::Folder { path: f.clone(), deep, count, together });
            if open.contains(f) { walk(f, deep + 1, folders, inside, open, out); }
        }
        let mut list = inside.remove(at).unwrap_or_default();
        list.sort_by_cached_key(|o| natural(&o.1));
        out.extend(list.into_iter().map(|(e, name)| Row::Object { e, name, deep }));
    }
    let mut out = Vec::new();
    walk("", 0, &folders, &mut inside, open, &mut out);
    out
}

fn free(world: &mut World, start: &str) -> String {
    let taken: HashSet<String> = objects(world).into_iter().filter_map(|o| o.2).map(|f| f.path).collect();
    let used = |n: &str| taken.iter().any(|t| within(t, n));
    if !used(start) { return start.into(); }
    let text = start.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    (2..).map(|i| format!("{text} {i}")).find(|n| !used(n)).unwrap()
}
/// Put objects in a folder. None lies outside of all.
fn put(world: &mut World, all: &[Entity], path: &str, together: bool) {
    for e in all { if let Ok(mut e) = world.get_entity_mut(*e) { if path.is_empty() { e.remove::<Folder>(); } else { e.insert(Folder { path: path.into(), together }); } } }
}
/// Objects that belong together, as one.
pub fn group(world: &mut World, all: &[Entity]) -> String {
    if all.len() < 2 { return "Choose several objects first, with Shift+click".into(); }
    // It stays where its parts were, if they shared a folder.
    let first = world.get::<Folder>(all[0]).cloned().unwrap_or_default();
    let shared = if !first.together && all.iter().all(|e| world.get::<Folder>(*e).is_some_and(|f| f.path == first.path)) { format!("{}/", first.path) } else { String::new() };
    let path = free(world, &format!("{shared}Group"));
    put(world, all, &path, true);
    crate::history::commit(world);
    format!("{} objects are a group now. Alt+click chooses one of them", all.len())
}
pub fn ungroup(world: &mut World, all: &[Entity]) -> String {
    let mut n = 0;
    for e in all { if let Some(f) = world.get::<Folder>(*e).filter(|f| f.together).cloned() { n += 1; put(world, &[*e], f.path.rsplit_once('/').map_or("", |p| p.0), false); } }
    crate::history::commit(world);
    if n == 0 { "That is no group".into() } else { String::new() }
}
/// Copies of a group are a group of their own.
pub fn own_groups(world: &mut World, new: &[Entity]) {
    let mut names: Vec<String> = new.iter().filter_map(|e| world.get::<Folder>(*e)).filter(|f| f.together).map(|f| f.path.clone()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let (mine, others): (Vec<Entity>, Vec<Entity>) = members(world, &name).into_iter().partition(|e| new.contains(e));
        if others.is_empty() || mine.len() < 2 { continue; }
        let path = free(world, &name);
        put(world, &mine, &path, true);
    }
}

/// One of a group was chosen: so are the others.
pub fn whole_groups(world: &mut World, mut last: Local<Vec<Entity>>) {
    let now = world.resource::<Editor>().all();
    let new: Vec<Entity> = now.iter().copied().filter(|e| !last.contains(e)).collect();
    let single = std::mem::take(&mut world.resource_mut::<Editor>().list.single) || world.resource::<ButtonInput<KeyCode>>().any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if !single && !new.is_empty() {
        let mut names: Vec<String> = new.iter().filter_map(|e| world.get::<Folder>(*e)).filter(|f| f.together).map(|f| f.path.clone()).collect();
        names.sort();
        names.dedup();
        for n in names { for e in members(world, &n) { let mut editor = world.resource_mut::<Editor>(); if editor.chosen != Some(e) && !editor.also.contains(&e) { editor.also.push(e); } } }
    }
    let now = world.resource::<Editor>().all();
    if *last != now { *last = now; }
}

#[derive(Component)]
pub(crate) struct PutAside;
/// Folders that were put aside are only gone from the editor's picture.
pub fn hide(mut commands: Commands, editor: Res<Editor>, mode: Res<State<Mode>>, mut all: Query<(Entity, Option<&Folder>, &mut Visibility, Has<PutAside>), With<Placed>>) {
    let edit = *mode.get() == Mode::Edit;
    for (e, f, mut v, was) in &mut all {
        let want = edit && !editor.list.aside.is_empty() && f.is_some_and(|f| editor.list.aside.iter().any(|a| within(&f.path, a)));
        if want { v.set_if_neq(Visibility::Hidden); if !was { commands.entity(e).insert(PutAside); } } else if was { *v = Visibility::Inherited; commands.entity(e).remove::<PutAside>(); }
    }
}

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let mut list = objects(world);
    ui.horizontal(|ui| {
        ui.strong(format!("Objects ({})", list.len()));
        ui.menu_button("+ Add", |ui| egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
            let mut add = |ui: &mut egui::Ui, name: &str, command: Command| if ui.button(name).clicked() { editor.commands.push(command); ui.close(); };
            for (i, (name, _)) in world.resource::<Templates>().0.iter().enumerate() { add(ui, name, Command::Make(i)); }
            add(ui, "Empty object", Command::Add);
        }));
        let some = !editor.all().is_empty();
        if ui.add_enabled(some, egui::Button::new("🗀")).on_hover_text("A new folder for what is chosen").clicked() {
            let all = editor.all();
            editor.later(move |world| { let path = free(world, "Folder"); put(world, &all, &path, false); crate::history::commit(world); let mut editor = world.resource_mut::<Editor>(); editor.list.open.insert(path.clone()); editor.list.rename = Some((path.clone(), path)); String::new() });
        }
    });
    ui.add(egui::TextEdit::singleline(&mut editor.filter).hint_text("Search"));
    let filter = editor.filter.to_lowercase();
    let all = editor.all();
    // What was clicked in the level is shown in its folder, unless it is a part of a group.
    let mut show = None;
    if editor.chosen != editor.list.last {
        editor.list.last = editor.chosen;
        show = editor.chosen;
        if let Some(f) = editor.chosen.and_then(|e| world.get::<Folder>(e)) {
            let steps: Vec<usize> = f.path.match_indices('/').map(|m| m.0).chain((!f.together || all.len() == 1).then_some(f.path.len())).collect();
            for at in steps { editor.list.open.insert(f.path[..at].to_string()); }
        }
    }
    let list = if filter.is_empty() { rows(list, &editor.list.open) } else {
        list.retain(|o| o.1.to_lowercase().contains(&filter) || o.2.as_ref().is_some_and(|f| f.path.to_lowercase().contains(&filter)));
        list.sort_by_cached_key(|o| natural(&o.1));
        list.into_iter().map(|(e, name, _)| Row::Object { e, name, deep: 0 }).collect()
    };
    let height = ui.spacing().interact_size.y;
    let mut area = egui::ScrollArea::vertical().id_salt("objects").auto_shrink(false);
    let place = ui.id().with("objects scrolled");
    let (top, tall) = ui.data(|d| d.get_temp::<(f32, f32)>(place)).unwrap_or((0.0, 1e9));
    if let Some(i) = show.and_then(|c| list.iter().position(|r| match r { Row::Object { e, .. } => *e == c, Row::Folder { path, together, .. } => *together && world.get::<Folder>(c).is_some_and(|f| f.path == *path) })) {
        let y = i as f32 * (height + ui.spacing().item_spacing.y);
        if y < top || y + height > top + tall { area = area.vertical_scroll_offset((y - tall * 0.4).max(0.0)); }
    }
    let mut drop: Option<(String, bool, Vec<Entity>)> = None;
    let out = area.show_rows(ui, height, list.len(), |ui, range| for row in &list[range] {
        ui.horizontal(|ui| match row {
            Row::Object { e, name, deep } => {
                ui.add_space(*deep as f32 * 14.0);
                let hidden = world.get::<Native>(*e).is_some_and(|n| n.hidden);
                let text = if hidden { RichText::new(format!("{name} (removed)")).weak() } else { name.into() };
                let r = line(ui, all.contains(e), text);
                if r.clicked() { editor.list.single = true; if ui.input(|i| i.modifiers.shift || i.modifiers.command) { editor.choose_also(*e); } else { editor.choose(Some(*e)); } editor.list.last = editor.chosen; }
                if r.double_clicked() { editor.commands.push(Command::Look); }
                if r.drag_started() { r.dnd_set_drag_payload(Pulled(if all.contains(e) { all.clone() } else { vec![*e] })); }
                // Dropped on an object, it goes where that one is.
                if let Some(p) = r.dnd_release_payload::<Pulled>() { let f = world.get::<Folder>(*e).cloned().unwrap_or_default(); drop = Some((f.path, f.together, p.0.clone())); }
            }
            Row::Folder { path, deep, count, together } => {
                ui.add_space(*deep as f32 * 14.0);
                let open = editor.list.open.contains(path);
                if ui.add(egui::Button::new(if open { "⏷" } else { "⏵" }).frame(false)).clicked() && !editor.list.open.remove(path) { editor.list.open.insert(path.clone()); }
                if let Some((_, new)) = editor.list.rename.as_mut().filter(|r| r.0 == *path) {
                    let mut last = new.rsplit('/').next().unwrap_or("").to_string();
                    let field = ui.add(egui::TextEdit::singleline(&mut last).desired_width(f32::INFINITY));
                    let before = path.rsplit_once('/').map_or(String::new(), |p| format!("{}/", p.0));
                    *new = format!("{before}{}", last.replace('/', "-"));
                    if !field.has_focus() && !field.lost_focus() { field.request_focus(); }
                    if field.lost_focus() {
                        let (old, new) = editor.list.rename.take().unwrap();
                        if !ui.input(|i| i.key_pressed(egui::Key::Escape)) { editor.later(move |world| rename(world, &old, &new)); }
                    }
                    return;
                }
                let aside = editor.list.aside.contains(path);
                let chosen = !all.is_empty() && *together && all.iter().any(|e| world.get::<Folder>(*e).is_some_and(|f| f.path == *path));
                let name = path.rsplit('/').next().unwrap_or(path);
                let mut text = RichText::new(format!("{} {name}  ({count})", if *together { "🔗" } else { "🗀" })).color(Color32::from_rgb(214, 190, 140));
                if aside { text = text.weak().strikethrough(); }
                let r = line(ui, chosen, text).on_hover_text(if *together { "A group: chosen and moved as one" } else { "Click chooses everything in it. Drag objects here" });
                let hover = r.dnd_hover_payload::<Pulled>().is_some();
                if hover { ui.painter().rect_stroke(r.rect, 3.0, egui::Stroke::new(1.5, Color32::from_rgb(255, 180, 70)), egui::StrokeKind::Inside); }
                if let Some(p) = r.dnd_release_payload::<Pulled>() { drop = Some((path.clone(), *together, p.0.clone())); }
                if r.clicked() || r.double_clicked() {
                    let mut all = members(world, path);
                    if ui.input(|i| i.modifiers.shift || i.modifiers.command) { all.extend(editor.all()); all.sort(); all.dedup(); }
                    editor.choose(all.first().copied());
                    editor.also.extend(all.into_iter().skip(1));
                    editor.list.single = true;
                    editor.list.last = editor.chosen;
                }
                if r.double_clicked() { editor.commands.push(Command::Look); }
                if r.drag_started() { let all = members(world, path); r.dnd_set_drag_payload(Pulled(all)); }
                r.context_menu(|ui| {
                    if ui.button("Rename").clicked() { editor.list.rename = Some((path.clone(), path.clone())); ui.close(); }
                    let mut one = *together;
                    if ui.checkbox(&mut one, "Chosen and moved as one").changed() { let p = path.clone(); editor.later(move |world| { let all = members(world, &p); for e in all { let own = world.get::<Folder>(e).cloned().unwrap_or_default(); if own.path == p { put(world, &[e], &p, one); } } crate::history::commit(world); String::new() }); ui.close(); }
                    let mut seen = !aside;
                    if ui.checkbox(&mut seen, "Shown while editing").changed() { if seen { editor.list.aside.remove(path); } else { editor.list.aside.insert(path.clone()); } ui.close(); }
                    ui.menu_button("Follows while playing", |ui| egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        ui.weak("Everything in here moves along with this object");
                        let inside = members(world, path);
                        let mut names: Vec<String> = objects(world).into_iter().filter(|o| !inside.contains(&o.0)).map(|o| o.1).collect();
                        names.sort_by_cached_key(|n| natural(n));
                        names.dedup();
                        for to in std::iter::once("nobody".to_string()).chain(names) {
                            if !ui.button(&to).clicked() { continue; }
                            let inside = inside.clone();
                            editor.later(move |world| {
                                for e in inside { let mut e = world.entity_mut(e); if to == "nobody" { e.remove::<Attach>(); } else { e.insert(Attach { to: to.clone() }); } }
                                crate::history::commit(world);
                                String::new()
                            });
                            ui.close();
                        }
                    }));
                    if ui.button("Dissolve, keep the objects").clicked() { let p = path.clone(); editor.later(move |world| { let up = p.rsplit_once('/').map_or("", |u| u.0).to_string(); rename(world, &p, &up) }); ui.close(); }
                    if ui.button("Delete with everything in it").clicked() { let all = members(world, path); editor.choose(all.first().copied()); editor.also.extend(all.into_iter().skip(1)); editor.commands.push(Command::Delete); ui.close(); }
                });
            }
        });
    });
    // Below the last line is outside of all folders.
    let rest = out.inner_rect.with_min_y((out.inner_rect.min.y + list.len() as f32 * (height + ui.spacing().item_spacing.y) - out.state.offset.y).clamp(out.inner_rect.min.y, out.inner_rect.max.y));
    if rest.height() > 4.0 && let Some(p) = ui.interact(rest, ui.id().with("outside"), Sense::hover()).dnd_release_payload::<Pulled>() { drop = Some((String::new(), false, p.0.clone())); }
    ui.data_mut(|d| d.insert_temp(place, (out.state.offset.y, out.inner_rect.height())));
    if let Some((path, together, all)) = drop { editor.later(move |world| { put(world, &all, &path, together); crate::history::commit(world); String::new() }); }
}
/// The whole line can be clicked, not only its letters.
fn line(ui: &mut egui::Ui, on: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let width = ui.available_width();
    let text = text.into();
    ui.allocate_ui_with_layout(egui::vec2(width, ui.spacing().interact_size.y), egui::Layout::top_down_justified(egui::Align::LEFT), |ui| ui.add(egui::Button::selectable(on, text).truncate().sense(Sense::click_and_drag()))).inner
}

/// Also the folders inside of it.
fn rename(world: &mut World, old: &str, new: &str) -> String {
    let new = clean(new);
    if new == old { return String::new(); }
    for e in members(world, old) {
        let Some(f) = world.get::<Folder>(e).cloned() else { continue };
        let path = clean(&format!("{new}{}", &f.path[old.len()..]));
        // A group that is dissolved leaves no group behind.
        put(world, &[e], &path, f.together && !(new.is_empty() || f.path == old && old.rsplit_once('/').is_some_and(|u| u.0 == new)));
    }
    crate::history::commit(world);
    let mut editor = world.resource_mut::<Editor>();
    if editor.list.open.remove(old) { editor.list.open.insert(new); }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world() -> World { let mut w = World::new(); w.init_resource::<Editor>(); w.init_resource::<ButtonInput<KeyCode>>(); w }
    fn thing(w: &mut World, name: &str, folder: &str, together: bool) -> Entity { let e = w.spawn((Placed::default(), Name::new(name.to_string()))).id(); if !folder.is_empty() { w.entity_mut(e).insert(Folder { path: folder.into(), together }); } e }

    #[test]
    fn folders_lie_in_each_other() {
        let mut w = world();
        thing(&mut w, "rock 10", "", false);
        thing(&mut w, "rock 2", "", false);
        thing(&mut w, "Oak", "Wood/Old trees", false);
        thing(&mut w, "Fir", "Wood", false);
        thing(&mut w, "Shelf", "Woodwork", false);
        let shown = |w: &mut World, open: &[&str]| rows(objects(w), &open.iter().map(|s| s.to_string()).collect()).iter().map(|r| match r { Row::Folder { path, deep, count, .. } => format!("{deep}+{path}:{count}"), Row::Object { name, deep, .. } => format!("{deep} {name}") }).collect::<Vec<_>>().join(", ");
        assert_eq!(shown(&mut w, &[]), "0+Wood:2, 0+Woodwork:1, 0 rock 2, 0 rock 10");
        assert_eq!(shown(&mut w, &["Wood", "Wood/Old trees"]), "0+Wood:2, 1+Wood/Old trees:1, 2 Oak, 1 Fir, 0+Woodwork:1, 0 rock 2, 0 rock 10");
        assert_eq!(members(&mut w, "Wood").len(), 2, "Woodwork is another one");
        assert_eq!((free(&mut w, "Wood"), free(&mut w, "Stones")), ("Wood 2".into(), "Stones".into()));
    }
    #[test]
    fn a_group_is_chosen_as_one() {
        let mut w = world();
        let (a, b, c) = (thing(&mut w, "a", "Cart", true), thing(&mut w, "b", "Cart", true), thing(&mut w, "c", "", false));
        let step = w.register_system(whole_groups);
        w.resource_mut::<Editor>().choose(Some(a));
        w.run_system(step).unwrap();
        assert_eq!(w.resource::<Editor>().all(), [a, b]);
        w.resource_mut::<Editor>().choose(Some(c));
        w.run_system(step).unwrap();
        assert_eq!(w.resource::<Editor>().all(), [c]);
        w.resource_mut::<Editor>().list.single = true;
        w.resource_mut::<Editor>().choose(Some(b));
        w.run_system(step).unwrap();
        w.run_system(step).unwrap();
        assert_eq!(w.resource::<Editor>().all(), [b], "one alone stays alone");
        // Copies are a group of their own.
        let new = [thing(&mut w, "a", "Cart", true), thing(&mut w, "b", "Cart", true)];
        own_groups(&mut w, &new);
        assert_eq!(w.get::<Folder>(new[1]).unwrap().path, "Cart 2");
        assert_eq!(members(&mut w, "Cart"), [a, b]);
    }
}
