//! The desk for screens: menus, displays and dialogues, made by moving their parts around. What is shown is the real
//! thing, built from the same nodes as in the game.
use crate::{Command, Editor, art, assets, blocks::{PIECES, starter}, widgets};
use bevy::{input::mouse::MouseWheel, platform::collections::HashMap, prelude::*, ui::{ComputedNode, UiGlobalTransform}};
use bevy_egui::egui::{self, Align2, Color32, DragValue, FontId, Pos2, Sense, Stroke, StrokeKind, pos2, vec2};
use std::collections::BTreeMap;
use stillwood::{Engine, prelude::*, settings::ENTRIES};
use stillwood_kit::{prelude::*, screen::{self, Act, Align, Drafts, Enter, Kind, Layout, Moves, Part, PartOf, Place, Screen, ScreenRoot, Values}};

/// Windows to try a screen in.
const SHAPES: [(&str, Vec2); 6] = [("As made", Vec2::ZERO), ("16:9", Vec2::new(1920.0, 1080.0)), ("21:9", Vec2::new(2560.0, 1080.0)), ("4:3", Vec2::new(1024.0, 768.0)), ("Phone", Vec2::new(2340.0, 1080.0)), ("Upright phone", Vec2::new(1080.0, 2340.0))];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key { Undo, Redo, Delete, Copy, Cut, Paste, Duplicate, Escape, All, Nudge(Vec2) }

#[derive(Default)]
pub struct Desk {
    /// The name of the screen that is being made.
    pub open: Option<String>,
    pub docs: BTreeMap<String, Doc>,
    pub key: Option<Key>,
    /// Shown as soon as the game runs.
    pub trying: Option<String>,
    shape: usize,
    /// The level is not seen behind it.
    plain: bool,
    /// Parts stay where they were tied to.
    keep_ties: bool,
    zoom: f32,
    pan: Vec2,
    clip: Vec<Part>,
    style: Option<Part>,
    grab: Option<Grab>,
    /// Lines that a moved part has caught on.
    lines: Vec<[Pos2; 2]>,
    new: Option<usize>,
    write_text: bool,
    built: Option<Built>,
}
/// The nodes that are shown now, and what they were made from.
struct Built { root: Entity, back: Option<Entity>, screen: Screen, place: Place, plain: bool }

pub struct Doc { pub screen: Screen, now: Screen, past: Vec<Screen>, future: Vec<Screen>, saved: Option<Screen>, chosen: Vec<u32>, rects: HashMap<u32, egui::Rect> }
impl Doc {
    fn new(screen: Screen, saved: bool) -> Self { Self { now: screen.clone(), saved: saved.then(|| screen.clone()), screen, past: Vec::new(), future: Vec::new(), chosen: Vec::new(), rects: default() } }
    /// Take a step if something changed.
    fn commit(&mut self) {
        self.screen.number();
        if self.screen == self.now { return; }
        self.past.push(std::mem::replace(&mut self.now, self.screen.clone()));
        if self.past.len() > 200 { self.past.remove(0); }
        self.future.clear();
    }
    pub fn step(&mut self, back: bool) {
        self.commit();
        let Some(s) = (if back { self.past.pop() } else { self.future.pop() }) else { return };
        let old = std::mem::replace(&mut self.now, s.clone());
        if back { self.future.push(old) } else { self.past.push(old) }
        self.screen = s;
        let screen = &self.screen;
        self.chosen.retain(|id| screen.part(*id).is_some());
    }
    pub fn can(&self, back: bool) -> bool { if back { !self.past.is_empty() || self.screen != self.now } else { !self.future.is_empty() } }
    pub fn unsaved(&self) -> bool { self.saved.as_ref() != Some(&self.screen) }
    /// Without those that are inside of another one that is chosen, in the order of the screen.
    fn tops(&self) -> Vec<u32> {
        fn go(parts: &[Part], chosen: &[u32], out: &mut Vec<u32>) { for p in parts { if chosen.contains(&p.id) { out.push(p.id); } else { go(&p.parts, chosen, out); } } }
        let mut out = Vec::new();
        go(&self.screen.parts, &self.chosen, &mut out);
        out
    }
    /// How the part around this one places it.
    fn within(&self, id: u32) -> Layout { self.screen.around(id).map_or(Layout::Free, |p| p.layout) }
}
impl Desk {
    pub fn unsaved(&self) -> bool { self.docs.values().any(Doc::unsaved) }
    pub fn doc(&self) -> Option<&Doc> { self.docs.get(self.open.as_ref()?) }
    pub fn doc_mut(&mut self) -> Option<&mut Doc> { self.docs.get_mut(self.open.as_ref()?) }
    /// Let the game know of everything that is not in a file yet.
    pub fn drafts(&mut self) -> Drafts { Drafts(self.docs.iter_mut().filter_map(|(n, d)| { d.commit(); d.unsaved().then(|| (n.clone(), d.screen.clone())) }).collect()) }
}

/// Open a screen by name, from its file or with changes made before.
pub fn show(world: &World, editor: &mut Editor, name: &str) {
    if !editor.screens.docs.contains_key(name) {
        match screen::load(world, name) { Ok(s) => { editor.screens.docs.insert(name.into(), Doc::new(s, true)); } Err(e) => return editor.say(e) }
    }
    let desk = &mut editor.screens;
    (desk.open, desk.zoom, desk.pan, desk.grab) = (Some(name.into()), 1.0, Vec2::ZERO, None);
    (editor.placing, editor.connecting, editor.brush, editor.flat.tool, editor.canvas.open) = (None, false, None, None, None);
}
/// Take this over as an unsaved change of the screen, or as a new one.
pub fn take(world: &World, editor: &mut Editor, name: &str, screen: Screen) {
    let doc = editor.screens.docs.entry(name.into()).or_insert_with(|| screen::load(world, name).map_or_else(|_| Doc::new(screen.clone(), false), |s| Doc::new(s, true)));
    doc.screen = screen;
    doc.commit();
}
pub fn create(world: &mut World, name: &str, kind: &str) {
    let assets = world.resource::<Engine>().assets.clone();
    let written = art::write_font(&assets);
    world.resource_scope(|world, mut editor: Mut<Editor>| {
        editor.screens.docs.insert(name.into(), Doc::new(starter(kind), false));
        show(world, &mut editor, name);
        editor.say(match written { Ok(()) => format!("This is the screen '{name}'. Ctrl+S saves it"), Err(e) => e });
    });
}
/// Write all that were changed. Returns how many.
pub fn save(world: &mut World) -> Result<usize, String> {
    let mut docs = std::mem::take(&mut world.resource_mut::<Editor>().screens.docs);
    let (mut count, mut result) = (0, Ok(()));
    for (name, d) in &mut docs {
        d.commit();
        if !d.unsaved() { continue; }
        let file = screen::file(world, name);
        match file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&file, d.screen.write())) {
            Ok(()) => { d.saved = Some(d.screen.clone()); count += 1; }
            Err(e) => result = Err(format!("could not write {}: {e}", file.display())),
        }
    }
    world.resource_mut::<Editor>().screens.docs = docs;
    result.map(|_| count)
}
pub fn forget(world: &mut World, name: &str) {
    let desk = &mut world.resource_mut::<Editor>().screens;
    desk.docs.remove(name);
    if desk.open.as_deref() == Some(name) { desk.open = None; }
}

/// Build what is shown, between the panels.
pub fn run(world: &mut World) {
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    if !edit && let Some(name) = world.resource_mut::<Editor>().screens.trying.take() && let Err(e) = screen::open(world, &name) { error!("{e}"); }
    let editor = world.resource::<Editor>();
    let desk = &editor.screens;
    let want = desk.doc().filter(|_| edit && editor.view.width() > 50.0 && editor.view.height() > 50.0).map(|d| {
        let view = editor.view;
        let shape = if desk.shape == 0 { d.screen.size.max(Vec2::ONE) } else { SHAPES[desk.shape].1 };
        let size = shape * ((view.size() - 32.0) / shape).min_element().max(0.01) * desk.zoom.max(0.2);
        let at = view.center() + desk.pan - size * 0.5;
        (d.screen.clone(), Place { at: at.round(), ..Place::whole(size.round(), &d.screen) }, desk.plain)
    });
    let same = match (&desk.built, &want) { (Some(b), Some((s, p, plain))) => b.screen == *s && b.place == *p && b.plain == *plain && world.get_entity(b.root).is_ok(), (None, None) => true, _ => false };
    if !same {
        let old = world.resource_mut::<Editor>().screens.built.take();
        let built = want.map(|(screen, place, plain)| {
            let values = Values::new(world);
            let back = plain.then(|| world.spawn((ScreenRoot, Unsaved, GlobalZIndex(59), BackgroundColor(Color::srgb(0.13, 0.14, 0.16)), Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() })).id());
            Built { root: screen::build(world, &screen, place, 60, &values), back, screen, place, plain }
        });
        // The new one first, so that pictures stay loaded.
        for e in old.into_iter().flat_map(|b| [Some(b.root), b.back]).flatten() { if world.get_entity(e).is_ok() { world.despawn(e); } }
        world.resource_mut::<Editor>().screens.built = built;
    }
    if edit && world.resource::<Editor>().screens.built.is_some() { let values = Values::new(world); screen::refresh(world, &values, true); }
}

// ---------------------------------------------------------------- moving parts

enum Grab {
    Move { from: Pos2, start: Screen, rects: HashMap<u32, egui::Rect> },
    Size { id: u32, corner: Vec2, from: Pos2, start: Screen, rects: HashMap<u32, egui::Rect> },
    Band { from: Pos2, old: Vec<u32> },
}

const TIES: [f32; 3] = [0.0, 0.5, 1.0];
/// The place of a part inside of its surroundings, measured from the point it is tied to.
fn tie(part: egui::Rect, around: egui::Rect, anchor: Vec2, scale: f32) -> Vec2 {
    let room = around.size() - part.size();
    let from = part.min - around.min;
    Vec2::new(from.x - room.x * anchor.x, from.y - room.y * anchor.y) / scale
}
/// The side that a part is near to: left, middle or right.
fn near(low: f32, high: f32, from: f32, to: f32) -> f32 { let middle = ((low + high) * 0.5 - from) / (to - from).max(1.0); if middle < 0.34 { 0.0 } else if middle > 0.66 { 1.0 } else { 0.5 } }

/// Where the parts inside of a part are placed: within its border.
fn room(screen: &Screen, rects: &HashMap<u32, egui::Rect>, frame: egui::Rect, around: Option<u32>, scale: f32) -> egui::Rect {
    around.and_then(|id| Some(rects.get(&id)?.shrink(screen.part(id)?.border * scale))).unwrap_or(frame)
}
/// The uppermost box at a point that parts can be put into, but not one of these or inside of them.
fn container(screen: &Screen, rects: &HashMap<u32, egui::Rect>, at: Pos2, not: &[u32], scale: f32) -> Option<u32> {
    fn go(parts: &[Part], rects: &HashMap<u32, egui::Rect>, at: Pos2, not: &[u32], least: f32, found: &mut Option<u32>) {
        for p in parts.iter().filter(|p| !not.contains(&p.id)) {
            if p.kind == Kind::Box && rects.get(&p.id).is_some_and(|r| r.contains(at) && r.size().min_elem() >= least) { *found = Some(p.id); }
            go(&p.parts, rects, at, not, least, found);
        }
    }
    let mut found = None;
    go(&screen.parts, rects, at, not, 36.0 * scale, &mut found);
    found
}
/// Before which of the parts in a row, column or grid a point lies.
fn index_at(list: &[Part], layout: Layout, rects: &HashMap<u32, egui::Rect>, at: Pos2) -> usize {
    let middle = |p: &Part| rects.get(&p.id).map_or(Pos2::ZERO, |r| r.center());
    match layout {
        Layout::Row => list.iter().filter(|p| middle(p).x < at.x).count(),
        Layout::Column => list.iter().filter(|p| middle(p).y < at.y).count(),
        Layout::Free => list.len(),
        Layout::Grid(_) => list.iter().enumerate().min_by(|a, b| middle(a.1).distance(at).total_cmp(&middle(b.1).distance(at))).map_or(0, |(i, p)| i + (at.x > middle(p).x) as usize),
    }
}
/// Put a part where the point is, into what lies there.
fn drop_at(screen: &mut Screen, rects: &HashMap<u32, egui::Rect>, frame: egui::Rect, scale: f32, mut part: Part, at: Pos2) -> u32 {
    let into = container(screen, rects, at, &[], scale);
    let area = room(screen, rects, frame, into, scale);
    let next = screen.all().iter().map(|p| p.0.id).max().unwrap_or(0) + 1;
    part.id = next;
    let (layout, list) = match into { Some(id) => { let p = screen.part_mut(id).unwrap(); (p.layout, &mut p.parts) } None => (Layout::Free, &mut screen.parts) };
    if layout == Layout::Free && part.fill == (false, false) {
        // Its size is not known yet, so from middle to middle.
        let off = (at - area.center()) / scale;
        (part.anchor, part.at) = (Vec2::splat(0.5), Vec2::new(off.x, off.y).round());
    }
    let i = index_at(list, layout, rects, at).min(list.len());
    list.insert(i, part);
    screen.number();
    next
}

/// Catch on the sides and middles of what lies around. Returns how far to go, and draws the line.
fn catch(values: [f32; 3], targets: &[f32], reach: f32) -> Option<(f32, f32)> {
    values.iter().flat_map(|v| targets.iter().map(move |t| (t - v, *t))).filter(|(d, _)| d.abs() < reach).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

pub fn desk(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let view = ui.available_rect_before_wrap();
    let Some(name) = editor.screens.open.clone() else { return };
    let Some(mut doc) = editor.screens.docs.remove(&name) else { return };
    let Some((root, place)) = editor.screens.built.as_ref().map(|b| (b.root, b.place)) else { editor.screens.docs.insert(name, doc); return };
    let scale = place.scale;
    let frame = egui::Rect::from_min_size(pos2(place.at.x, place.at.y), vec2(place.size.x, place.size.y));
    let nodes: Vec<(u32, egui::Rect)> = world.query::<(&PartOf, &ComputedNode, &UiGlobalTransform)>().iter(world).filter(|n| n.0.screen == root).map(|(of, n, at)| {
        let (m, s) = (at.translation * n.inverse_scale_factor, n.size * n.inverse_scale_factor);
        (of.id, egui::Rect::from_center_size(pos2(m.x, m.y), vec2(s.x, s.y)))
    }).collect();
    // Fresh ones have no size before they are laid out.
    if nodes.iter().any(|n| n.1.area() > 0.0) { doc.rects = nodes.into_iter().collect(); }
    act_on_key(editor, &mut doc);

    let r = ui.interact(view, "screen desk".into(), Sense::click_and_drag());
    let input = ui.input(|i| (i.pointer.latest_pos(), i.modifiers, i.pointer.primary_down()));
    let (cursor, modifiers, down) = (input.0, input.1, input.2);
    let desk = &mut editor.screens;
    // Zoom and move the view.
    let wheel: f32 = world.resource_mut::<Messages<MouseWheel>>().iter_current_update_messages().map(|w| w.y.signum()).sum();
    if wheel != 0.0 && r.hovered() && let Some(p) = cursor {
        let old = desk.zoom.max(0.2);
        desk.zoom = (old * 1.15f32.powf(wheel)).clamp(0.3, 8.0);
        let off = p - view.center();
        desk.pan = Vec2::new(off.x, off.y) - (Vec2::new(off.x, off.y) - desk.pan) * (desk.zoom / old);
    }
    let hand = ui.input(|i| (i.pointer.secondary_down() || i.pointer.middle_down()).then(|| i.pointer.delta()));
    if let Some(d) = hand && r.hovered() { desk.pan += Vec2::new(d.x, d.y); }

    let hits = |doc: &Doc, p: Pos2| -> Vec<u32> { doc.screen.all().iter().rev().map(|x| x.0.id).filter(|id| doc.rects.get(id).is_some_and(|r| r.expand(2.0).contains(p))).collect() };
    let single = (doc.chosen.len() == 1).then(|| doc.chosen[0]);
    let handles: Vec<(Vec2, Pos2)> = single.filter(|_| desk.new.is_none()).and_then(|id| doc.rects.get(&id)).map(|r| {
        let small = r.size().min_elem() < 26.0;
        [(-1, -1), (1, -1), (1, 1), (-1, 1), (0, -1), (0, 1), (-1, 0), (1, 0)].into_iter().filter(|c| !small || c.0 != 0 && c.1 != 0).map(|(x, y)| { let c = Vec2::new(x as f32, y as f32); (c, r.center() + vec2(c.x * r.width() * 0.5, c.y * r.height() * 0.5)) }).collect()
    }).unwrap_or_default();
    let handle = |p: Pos2| handles.iter().find(|h| h.1.distance(p) < 8.0).map(|h| h.0);
    if let Some(p) = cursor.filter(|_| r.hovered() && desk.grab.is_none()) {
        let icon = match handle(p) { Some(c) if c.x == 0.0 => egui::CursorIcon::ResizeVertical, Some(c) if c.y == 0.0 => egui::CursorIcon::ResizeHorizontal, Some(c) if c.x == c.y => egui::CursorIcon::ResizeNwSe, Some(_) => egui::CursorIcon::ResizeNeSw, None => egui::CursorIcon::Default };
        ui.ctx().set_cursor_icon(icon);
    }

    // A new part from the palette.
    if let Some(i) = desk.new {
        let released = ui.input(|i| i.pointer.primary_released());
        if (r.clicked() || released) && let Some(p) = cursor.filter(|p| view.contains(*p)) {
            let id = drop_at(&mut doc.screen, &doc.rects, frame, scale, PIECES[i].2(), p);
            (doc.chosen, desk.new) = (vec![id], None);
        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) { desk.new = None; }
    } else {
        if r.drag_started_by(egui::PointerButton::Primary) && let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            desk.grab = if let (Some(id), Some(corner)) = (single, handle(p)) { Some(Grab::Size { id, corner, from: p, start: doc.screen.clone(), rects: doc.rects.clone() }) } else {
                let found = hits(&doc, p);
                if !found.iter().any(|f| doc.chosen.contains(f)) && let Some(first) = found.first() { if !modifiers.shift { doc.chosen.clear(); } doc.chosen.push(*first); }
                if found.is_empty() { if !modifiers.shift { doc.chosen.clear(); } Some(Grab::Band { from: p, old: doc.chosen.clone() }) }
                else {
                    // With Alt a copy is moved, and the old one stays.
                    if modifiers.alt { duplicate(&mut doc, 0.0); }
                    Some(Grab::Move { from: p, start: doc.screen.clone(), rects: doc.rects.clone() })
                }
            };
        }
        if r.clicked() && let Some(p) = r.interact_pointer_pos() && handle(p).is_none() {
            let found = hits(&doc, p);
            let next = match (found.iter().position(|f| Some(*f) == single), found.is_empty()) { (_, true) => None, (Some(i), _) if !modifiers.shift => Some(found[(i + 1) % found.len()]), _ => Some(found[0]) };
            match next {
                Some(id) if modifiers.shift => if doc.chosen.contains(&id) { doc.chosen.retain(|c| *c != id); } else { doc.chosen.push(id); },
                Some(id) => doc.chosen = vec![id],
                None => if !modifiers.shift { doc.chosen.clear() },
            }
        }
        if r.double_clicked() && let Some(p) = r.interact_pointer_pos() && let Some(id) = hits(&doc, p).into_iter().find(|id| doc.screen.part(*id).is_some_and(|p| matches!(p.kind, Kind::Text | Kind::Button))) { doc.chosen = vec![id]; desk.write_text = true; }
    }

    desk.lines.clear();
    let mut target = None;
    if let (Some(grab), Some(p)) = (&desk.grab, cursor) {
        match grab {
            Grab::Band { from, old } => {
                let area = egui::Rect::from_two_pos(*from, p);
                doc.chosen = old.clone();
                let more: Vec<u32> = doc.screen.all().iter().map(|p| p.0.id).filter(|id| !old.contains(id) && doc.rects.get(id).is_some_and(|r| area.contains_rect(*r))).collect();
                doc.chosen.extend(more);
            }
            Grab::Size { id, corner, from, start, rects } => {
                doc.screen = start.clone();
                let around = start.around(*id);
                let (free, area) = (around.is_none_or(|a| a.layout == Layout::Free), room(start, rects, frame, around.map(|a| a.id), scale));
                let (Some(old), Some(part)) = (rects.get(id), doc.screen.part_mut(*id)) else { return };
                let mut new = *old;
                let by = p - *from;
                if corner.x < 0.0 { new.min.x += by.x; } else if corner.x > 0.0 { new.max.x += by.x; }
                if corner.y < 0.0 { new.min.y += by.y; } else if corner.y > 0.0 { new.max.y += by.y; }
                if !modifiers.command {
                    let (xs, ys) = targets(start, rects, frame, scale, &[*id]);
                    let hold = |v: &mut f32, list: &[f32], up: bool, lines: &mut Vec<[Pos2; 2]>| if let Some((d, t)) = catch([*v; 3], list, 5.0) { *v += d; lines.push(if up { [pos2(t, frame.min.y), pos2(t, frame.max.y)] } else { [pos2(frame.min.x, t), pos2(frame.max.x, t)] }); };
                    if corner.x < 0.0 { hold(&mut new.min.x, &xs, true, &mut desk.lines); } else if corner.x > 0.0 { hold(&mut new.max.x, &xs, true, &mut desk.lines); }
                    if corner.y < 0.0 { hold(&mut new.min.y, &ys, false, &mut desk.lines); } else if corner.y > 0.0 { hold(&mut new.max.y, &ys, false, &mut desk.lines); }
                }
                let least = 4.0 * scale;
                if corner.x < 0.0 { new.min.x = new.min.x.min(new.max.x - least); } else { new.max.x = new.max.x.max(new.min.x + least); }
                if corner.y < 0.0 { new.min.y = new.min.y.min(new.max.y - least); } else { new.max.y = new.max.y.max(new.min.y + least); }
                if modifiers.shift && corner.x != 0.0 && corner.y != 0.0 {
                    let much = (new.width() / old.width().max(1.0)).max(new.height() / old.height().max(1.0));
                    let size = old.size() * much;
                    if corner.x < 0.0 { new.min.x = new.max.x - size.x; } else { new.max.x = new.min.x + size.x; }
                    if corner.y < 0.0 { new.min.y = new.max.y - size.y; } else { new.max.y = new.min.y + size.y; }
                }
                let size = Vec2::new(new.width(), new.height()) / scale;
                let place = tie(new, area, part.anchor, scale);
                if corner.x != 0.0 { if part.fill.0 && free { part.at.x = (if corner.x < 0.0 { new.min.x - area.min.x } else { area.max.x - new.max.x } / scale).round(); } else { part.size.x = size.x.round(); } }
                if corner.y != 0.0 { if part.fill.1 && free { part.at.y = (if corner.y < 0.0 { new.min.y - area.min.y } else { area.max.y - new.max.y } / scale).round(); } else { part.size.y = size.y.round(); } }
                if free { if !part.fill.0 && corner.x != 0.0 { part.at.x = place.x.round(); } if !part.fill.1 && corner.y != 0.0 { part.at.y = place.y.round(); } }
            }
            Grab::Move { from, start, rects } => {
                doc.screen = start.clone();
                let tops = doc.tops();
                let mut by = p - *from;
                let layout = tops.first().map_or(Layout::Free, |id| doc.within(*id));
                if layout != Layout::Free {
                    // Within a row the order changes; outside of it, the part goes where it is dropped.
                    let id = tops[0];
                    let around = start.around(id).map(|a| a.id).unwrap();
                    if rects.get(&around).is_some_and(|r| r.expand(12.0).contains(p)) {
                        if let Some(part) = doc.screen.take(id) { let list = &mut doc.screen.part_mut(around).unwrap().parts; let i = index_at(list, layout, rects, p).min(list.len()); list.insert(i, part); }
                    } else { target = Some(container(start, rects, p, &tops, scale)); }
                    if !down && let Some(into) = target {
                        let part = doc.screen.take(id).unwrap();
                        let new = drop_at(&mut doc.screen, rects, frame, scale, part, p);
                        let _ = into;
                        doc.chosen = vec![new];
                    }
                } else {
                    if modifiers.shift { if by.x.abs() > by.y.abs() { by.y = 0.0; } else { by.x = 0.0; } }
                    let all = tops.iter().filter_map(|id| rects.get(id)).fold(egui::Rect::NOTHING, |a, r| a.union(*r)).translate(by);
                    if !modifiers.command {
                        let (xs, ys) = targets(start, rects, frame, scale, &tops);
                        if let Some((d, t)) = catch([all.min.x, all.center().x, all.max.x], &xs, 5.0) { by.x += d; desk.lines.push([pos2(t, frame.min.y), pos2(t, frame.max.y)]); }
                        if let Some((d, t)) = catch([all.min.y, all.center().y, all.max.y], &ys, 5.0) { by.y += d; desk.lines.push([pos2(frame.min.x, t), pos2(frame.max.x, t)]); }
                    }
                    for id in &tops {
                        if doc.within(*id) != Layout::Free { continue; }
                        let around = start.around(*id).map(|a| a.id);
                        let area = room(start, rects, frame, around, scale);
                        let (Some(old), Some(part)) = (rects.get(id), doc.screen.part_mut(*id)) else { continue };
                        let new = old.translate(by);
                        if !desk.keep_ties { if !part.fill.0 { part.anchor.x = near(new.min.x, new.max.x, area.min.x, area.max.x); } if !part.fill.1 { part.anchor.y = near(new.min.y, new.max.y, area.min.y, area.max.y); } }
                        let at = tie(new, area, part.anchor, scale);
                        if !part.fill.0 { part.at.x = at.x.round(); }
                        if !part.fill.1 { part.at.y = at.y.round(); }
                    }
                }
            }
        }
    }
    if !down { desk.grab = None; }

    // What lies over the picture.
    let paint = ui.painter().with_clip_rect(view);
    let dim = Color32::from_black_alpha(if desk.plain { 90 } else { 150 });
    for r in [egui::Rect::from_min_max(view.min, pos2(view.max.x, frame.min.y)), egui::Rect::from_min_max(pos2(view.min.x, frame.max.y), view.max), egui::Rect::from_min_max(pos2(view.min.x, frame.min.y), pos2(frame.min.x, frame.max.y)), egui::Rect::from_min_max(pos2(frame.max.x, frame.min.y), pos2(view.max.x, frame.max.y))] {
        if r.is_positive() { paint.rect_filled(r, 0.0, dim); }
    }
    paint.rect_stroke(frame, 0.0, Stroke::new(1.0, Color32::from_white_alpha(110)), StrokeKind::Outside);
    let blue = Color32::from_rgb(90, 190, 255);
    let orange = Color32::from_rgb(255, 170, 60);
    if doc.screen.parts.is_empty() { paint.text(frame.center(), Align2::CENTER_CENTER, "Click a piece below, then click here", FontId::proportional(18.0), Color32::from_white_alpha(170)); }
    if desk.grab.is_none() && let Some(p) = cursor.filter(|p| r.hovered() && desk.new.is_none() && view.contains(*p)) && let Some(r) = hits(&doc, p).first().and_then(|id| doc.rects.get(id)) { paint.rect_stroke(*r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(120)), StrokeKind::Outside); }
    for id in &doc.chosen {
        let Some(r) = doc.rects.get(id) else { continue };
        paint.rect_stroke(*r, 0.0, Stroke::new(1.5, if Some(*id) == single { orange } else { blue }), StrokeKind::Outside);
        // The point it is tied to.
        if Some(*id) == single && doc.within(*id) == Layout::Free && let Some(p) = doc.screen.part(*id) {
            let area = room(&doc.screen, &doc.rects, frame, doc.screen.around(*id).map(|a| a.id), scale);
            let at = |r: egui::Rect| pos2(r.min.x + r.width() * p.anchor.x, r.min.y + r.height() * p.anchor.y);
            if p.fill == (false, false) { paint.line_segment([at(area), at(*r)], Stroke::new(1.0, orange.gamma_multiply(0.6))); paint.circle_stroke(at(area), 4.0, Stroke::new(1.5, orange)); }
        }
    }
    if desk.grab.is_none() { for (_, p) in &handles { paint.rect(egui::Rect::from_center_size(*p, vec2(8.0, 8.0)), 1.0, Color32::WHITE, Stroke::new(1.0, orange), StrokeKind::Outside); } }
    for l in &desk.lines { paint.line_segment(*l, Stroke::new(1.0, Color32::from_rgb(255, 90, 170))); }
    if let (Some(Grab::Band { from, .. }), Some(p)) = (&desk.grab, cursor) { paint.rect(egui::Rect::from_two_pos(*from, p), 0.0, blue.gamma_multiply(0.1), Stroke::new(1.0, blue), StrokeKind::Inside); }
    let into = target.or_else(|| cursor.filter(|p| desk.new.is_some() && view.contains(*p)).map(|p| container(&doc.screen, &doc.rects, p, &[], scale)));
    if let Some(into) = into { paint.rect_stroke(into.and_then(|id| doc.rects.get(&id)).copied().unwrap_or(frame), 0.0, Stroke::new(2.0, Color32::from_rgb(120, 230, 140)), StrokeKind::Inside); }
    if let (Some(i), Some(p)) = (desk.new, cursor) { ui.ctx().debug_painter().text(p + vec2(14.0, 10.0), Align2::LEFT_TOP, format!("{} {}", PIECES[i].0, PIECES[i].1), FontId::proportional(15.0), Color32::WHITE); }

    if !down && !ui.ctx().egui_wants_keyboard_input() { doc.commit(); }
    editor.screens.docs.insert(name, doc);
}

/// Lines that parts can catch on: sides and middles of the surroundings and of what else is in there.
fn targets(screen: &Screen, rects: &HashMap<u32, egui::Rect>, frame: egui::Rect, scale: f32, moved: &[u32]) -> (Vec<f32>, Vec<f32>) {
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    let mut add = |r: egui::Rect| { xs.extend([r.min.x, r.center().x, r.max.x]); ys.extend([r.min.y, r.center().y, r.max.y]); };
    let around = moved.first().and_then(|id| screen.around(*id));
    add(room(screen, rects, frame, around.map(|a| a.id), scale));
    for p in around.map_or(&screen.parts, |a| &a.parts) { if !moved.contains(&p.id) && let Some(r) = rects.get(&p.id) { add(*r); } }
    (xs, ys)
}

fn duplicate(doc: &mut Doc, off: f32) {
    let mut new = Vec::new();
    for id in doc.tops() {
        let next = doc.screen.all().iter().map(|p| p.0.id).max().unwrap_or(0) + 1;
        let Some((list, i)) = doc.screen.list(id) else { continue };
        let mut copy = list[i].clone();
        copy.id = next;
        copy.at += off;
        list.insert(i + 1, copy);
        doc.screen.number();
        new.push(next);
    }
    doc.chosen = new;
}

fn act_on_key(editor: &mut Editor, doc: &mut Doc) {
    let desk = &mut editor.screens;
    match desk.key.take() {
        Some(Key::Undo) => doc.step(true),
        Some(Key::Redo) => doc.step(false),
        Some(Key::Delete) => { for id in doc.tops() { doc.screen.take(id); } doc.chosen.clear(); }
        Some(k @ (Key::Copy | Key::Cut)) => {
            let tops = doc.tops();
            if !tops.is_empty() { desk.clip = tops.iter().filter_map(|id| doc.screen.part(*id).cloned()).collect(); }
            if k == Key::Cut { for id in tops { doc.screen.take(id); } doc.chosen.clear(); }
        }
        Some(Key::Paste) => {
            // Beside what is chosen, or inside of it if it is a box.
            let into = doc.chosen.first().copied();
            let mut new = Vec::new();
            for part in &desk.clip {
                let next = doc.screen.all().iter().map(|p| p.0.id).max().unwrap_or(0) + 1;
                let mut part = Part { id: next, ..part.clone() };
                let same = into.is_some_and(|i| doc.screen.part(i).is_some_and(|p| p.kind != Kind::Box || Part { id: 0, ..p.clone() } == Part { id: 0, ..part.clone() }));
                if same || into.is_none() { part.at += 16.0; }
                match into {
                    Some(id) if !same => doc.screen.part_mut(id).unwrap().parts.push(part),
                    Some(id) => { let (list, i) = doc.screen.list(id).unwrap(); list.insert(i + 1, part); }
                    None => doc.screen.parts.push(part),
                }
                doc.screen.number();
                new.push(next);
            }
            if !new.is_empty() { doc.chosen = new; }
        }
        Some(Key::Duplicate) => duplicate(doc, 16.0),
        // First out to what is around, then nothing.
        Some(Key::Escape) => doc.chosen = if desk.new.take().is_some() { return } else { doc.chosen.first().and_then(|id| doc.screen.around(*id)).map(|p| vec![p.id]).unwrap_or_default() },
        Some(Key::All) => doc.chosen = doc.screen.parts.iter().map(|p| p.id).collect(),
        Some(Key::Nudge(by)) => for id in doc.tops() {
            let layout = doc.within(id);
            if layout == Layout::Free { doc.screen.part_mut(id).unwrap().at += by; continue; }
            let way = if layout == Layout::Column { by.y } else { by.x };
            let Some((list, i)) = doc.screen.list(id) else { continue };
            let to = i as i32 + way.signum() as i32 * (way != 0.0) as i32;
            if to >= 0 && (to as usize) < list.len() { list.swap(i, to as usize); }
        },
        None => {}
    }
}

// ---------------------------------------------------------------- panels

pub fn tools(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(name) = editor.screens.open.clone() else { return };
    let desk = &mut editor.screens;
    egui::ComboBox::from_id_salt("shape").selected_text(SHAPES[desk.shape].0).width(90.0).show_ui(ui, |ui| for (i, s) in SHAPES.iter().enumerate() { ui.selectable_value(&mut desk.shape, i, s.0); }).response.on_hover_text("Look at it in a window of another shape");
    let mut level = !desk.plain;
    if ui.checkbox(&mut level, "Level behind").changed() { desk.plain = !level; }
    let mut ties = !desk.keep_ties;
    if ui.checkbox(&mut ties, "Tie to the nearest side").on_hover_text("A part that is moved holds on to the side or corner it is near to, so it stays there in other windows").changed() { desk.keep_ties = !ties; }
    if desk.zoom != 1.0 || desk.pan != Vec2::ZERO { if ui.button("Whole").on_hover_text("See all of it again").clicked() { (desk.zoom, desk.pan) = (1.0, Vec2::ZERO); } }
    if ui.button("▶ Try it").on_hover_text("Run the level with this screen open").clicked() { desk.trying = Some(name); editor.commands.push(Command::Play); }
    if ui.button("Back to the level").clicked() { editor.screens.open = None; }
    let _ = world;
}

pub fn menu(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let title = editor.screens.open.as_ref().map_or("Screens".into(), |n| format!("Screen: {n}{}", if editor.screens.doc().is_some_and(Doc::unsaved) { "*" } else { "" }));
    ui.menu_button(title, |ui| {
        new_menu(editor, ui);
        let names = assets::screens(world, ui, editor);
        if !names.is_empty() { ui.separator(); }
        for n in names { if ui.selectable_label(editor.screens.open.as_ref() == Some(&n), &n).clicked() { show(world, editor, &n); ui.close(); } }
    }).response.on_hover_text("Menus, displays and dialogues");
}
pub fn new_menu(editor: &mut Editor, ui: &mut egui::Ui) {
    ui.menu_button("+ New screen", |ui| for kind in crate::blocks::STARTERS { if ui.button(kind).clicked() { editor.ask_name(assets::Naming::Screen(kind), &kind.to_lowercase()); ui.close(); } });
}

fn sign(p: &Part) -> &'static str {
    match (p.kind, p.layout) { (Kind::Box, Layout::Free) => "▭", (Kind::Box, Layout::Row) => "▥", (Kind::Box, Layout::Column) => "☰", (Kind::Box, Layout::Grid(_)) => "▦", (Kind::Text, _) => "T", (Kind::Picture, _) => "🖼", (Kind::Button, _) => "⏺", (Kind::Bar, _) => "▬", (Kind::Slider, _) => "⬌", (Kind::Switch, _) => "☑", (Kind::Field, _) => "⌨" }
}

/// All parts as a list, to choose them and to drag them into others.
pub fn tree(editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(doc) = editor.screens.doc_mut() else { return };
    ui.strong("Parts");
    ui.weak("Lower ones lie on top. Drag to move one into another.");
    let rows: Vec<(u32, usize, String, Kind)> = doc.screen.all().iter().map(|(p, deep)| (p.id, *deep, format!("{} {}", sign(p), if !p.name.is_empty() { &p.name } else if !p.text.is_empty() { &p.text } else { "Part" }), p.kind)).collect();
    let mut moved: Option<(u32, Option<u32>, i32)> = None;
    egui::ScrollArea::vertical().id_salt("parts").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let dragged: Option<u32> = ui.data(|d| d.get_temp(egui::Id::new("dragged part"))).flatten();
        let mut any = false;
        for (id, deep, text, _) in &rows {
            let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click_and_drag());
            let on = doc.chosen.contains(id);
            if on || r.hovered() { ui.painter().rect_filled(area, 3.0, if on { ui.visuals().selection.bg_fill } else { ui.visuals().widgets.hovered.weak_bg_fill }); }
            ui.painter().with_clip_rect(area).text(area.left_center() + vec2(6.0 + *deep as f32 * 14.0, 0.0), Align2::LEFT_CENTER, text, FontId::monospace(12.0), if on { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() });
            if r.clicked() { if ui.input(|i| i.modifiers.shift || i.modifiers.command) { if on { doc.chosen.retain(|c| c != id); } else { doc.chosen.push(*id); } } else { doc.chosen = vec![*id]; } }
            if r.drag_started() { ui.data_mut(|d| d.insert_temp(egui::Id::new("dragged part"), Some(*id))); }
            if let Some(from) = dragged && from != *id && let Some(p) = ui.input(|i| i.pointer.latest_pos()) && area.contains(p) {
                any = true;
                let part = (p.y - area.min.y) / area.height();
                let how = if part < 0.28 { -1 } else if part > 0.72 { 1 } else { 0 };
                let line = Stroke::new(2.0, Color32::from_rgb(120, 230, 140));
                match how { 0 => { ui.painter().rect_stroke(area, 3.0, line, StrokeKind::Inside); } h => { ui.painter().hline(area.x_range(), if h < 0 { area.min.y } else { area.max.y }, line); } }
                if ui.input(|i| i.pointer.primary_released()) { moved = Some((from, Some(*id), how)); }
            }
        }
        // Below the list: out of everything.
        let rest = ui.available_rect_before_wrap();
        if let Some(from) = dragged && !any && ui.input(|i| i.pointer.primary_released() && i.pointer.latest_pos().is_some_and(|p| rest.contains(p))) { moved = Some((from, None, 1)); }
        if dragged.is_some() && !ui.input(|i| i.pointer.primary_down()) { ui.data_mut(|d| d.insert_temp(egui::Id::new("dragged part"), None::<u32>)); }
    });
    if let Some((from, to, how)) = moved { shift(&mut doc.screen, from, to, how); }
}

/// Move a part before (-1), into (0) or behind (1) another, or to the end.
fn shift(screen: &mut Screen, from: u32, to: Option<u32>, how: i32) {
    // Never into itself.
    if let Some(to) = to && screen.part(from).is_none_or(|p| Screen { parts: vec![p.clone()], ..default() }.part(to).is_some()) { return; }
    let old = screen.around(from).map(|p| p.id);
    let Some(mut part) = screen.take(from) else { return };
    let new = match (to, how) { (Some(to), 0) => Some(to), (Some(to), _) => screen.around(to).map(|p| p.id), (None, _) => None };
    // Its old place means nothing elsewhere.
    if new != old && part.fill == (false, false) { part.at = Vec2::ZERO; part.anchor = Vec2::splat(0.5); }
    match to {
        Some(to) if how == 0 => screen.part_mut(to).unwrap().parts.push(part),
        Some(to) => { let (list, i) = screen.list(to).unwrap(); list.insert(if how < 0 { i } else { i + 1 }, part); }
        None => screen.parts.push(part),
    }
}

pub fn palette(editor: &mut Editor, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.strong("Pieces");
        ui.weak("Click one, then click in the screen. Or drag it there. A box takes in what is put on it.");
    });
    ui.separator();
    egui::ScrollArea::vertical().id_salt("pieces").auto_shrink(false).show(ui, |ui| ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (i, (sign, name, _)) in PIECES.iter().enumerate() {
            let (area, r) = ui.allocate_exact_size(vec2(92.0, 58.0), Sense::click_and_drag());
            let on = editor.screens.new == Some(i);
            ui.painter().rect_filled(area, 6.0, if r.hovered() || on { Color32::from_rgb(52, 56, 64) } else { Color32::from_rgb(36, 38, 43) });
            if on { ui.painter().rect_stroke(area, 6.0, Stroke::new(2.0, Color32::from_rgb(255, 180, 70)), StrokeKind::Inside); }
            ui.painter().text(area.center_top() + vec2(0.0, 22.0), Align2::CENTER_CENTER, sign, FontId::monospace(22.0), Color32::from_gray(215));
            ui.painter().text(area.center_bottom() - vec2(0.0, 11.0), Align2::CENTER_CENTER, name, FontId::proportional(11.5), ui.visuals().text_color());
            if r.drag_started() { editor.screens.new = Some(i); } else if r.clicked() { editor.screens.new = (!on).then_some(i); }
        }
    }));
}

/// A field with a list of known names beside it.
fn with_list(ui: &mut egui::Ui, value: &mut String, label: &str, hint: &str, names: &[String]) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(value).desired_width(130.0).hint_text(hint));
        if !names.is_empty() {
            ui.menu_button("⏷", |ui| egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for n in names { if ui.button(n).clicked() { *value = n.clone(); ui.close(); } }));
        }
        ui.label(label);
    });
}
/// The names of all numbers that something counts or asks for.
fn numbers(world: &mut World, screen: &Screen) -> Vec<String> {
    let mut all: std::collections::BTreeSet<String> = ["health", "most health", "level"].map(String::from).into();
    all.extend(world.query::<&Pickup>().iter(world).map(|p| p.number.clone()));
    all.extend(world.query::<&Count>().iter(world).map(|p| p.number.clone()));
    for (p, _) in screen.all() {
        if !p.value.starts_with("setting:") { all.insert(p.value.clone()); }
        for a in &p.acts { if let Act::Set(n, _) | Act::Add(n, _) = a { all.insert(n.clone()); } }
    }
    all.remove("");
    all.into_iter().collect()
}

pub fn properties(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(name) = editor.screens.open.clone() else { return };
    let Some(mut doc) = editor.screens.docs.remove(&name) else { return };
    let first = doc.chosen.first().copied().filter(|id| doc.screen.part(*id).is_some());
    let numbers = numbers(world, &doc.screen);
    let fonts = assets::fonts(world, ui);
    if let Some(id) = first {
        if doc.chosen.len() > 1 { ui.strong(format!("{} parts", doc.chosen.len())); ui.weak("Changes to size, text and colours go to all of them."); }
        let free = doc.within(id) == Layout::Free;
        let frame = editor.screens.built.as_ref().map(|b| (egui::Rect::from_min_size(pos2(b.place.at.x, b.place.at.y), vec2(b.place.size.x, b.place.size.y)), b.place.scale));
        let area = frame.map(|(f, s)| (room(&doc.screen, &doc.rects, f, doc.screen.around(id).map(|a| a.id), s), s));
        let rect = doc.rects.get(&id).copied();
        let mut part = doc.screen.part(id).unwrap().clone();
        let old = part.clone();
        part_panel(world, editor, ui, &mut part, (free, area, rect), &numbers, &fonts);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (name, key) in [("Copy", Key::Copy), ("Paste", Key::Paste), ("Double", Key::Duplicate), ("Remove", Key::Delete)] { if ui.button(name).clicked() { editor.screens.key = Some(key); } }
            if ui.button("Take its looks").on_hover_text("To give them to others").clicked() { editor.screens.style = Some(part.clone()); }
            if editor.screens.style.is_some() && ui.button("Give looks").on_hover_text("Colours, border and letters of the part they were taken from").clicked() && let Some(s) = &editor.screens.style { looks(&mut part, s); }
            if ui.button("Box around").on_hover_text("Put the chosen parts into a new box").clicked() { editor.screens.write_text = false; wrap(&mut doc, area); }
        });
        // Others follow in what was changed.
        for other in doc.chosen.clone() {
            let Some(p) = doc.screen.part_mut(other) else { continue };
            if other == id { if part != old { let parts = std::mem::take(&mut p.parts); *p = Part { parts, ..part.clone() }; } continue; }
            macro_rules! follow { ($($f:ident)*) => { $(if part.$f != old.$f { p.$f = part.$f.clone(); })* } }
            follow!(size fill layout gap pad align spread color back lit border edge radius text_size shadow font picture slice sharp);
        }
    } else {
        ui.strong(format!("Screen '{name}'"));
        screen_panel(world, editor, ui, &mut doc.screen, &name, &fonts);
    }
    editor.screens.docs.insert(name, doc);
}

fn looks(part: &mut Part, from: &Part) {
    let s = from.clone();
    (part.color, part.back, part.lit, part.border, part.edge, part.radius, part.text_size, part.shadow, part.font) = (s.color, s.back, s.lit, s.border, s.edge, s.radius, s.text_size, s.shadow, s.font);
    if part.kind == s.kind || part.kind != Kind::Picture && s.kind != Kind::Picture { (part.picture, part.slice, part.sharp) = (s.picture, s.slice, s.sharp); }
}

/// A new box around the chosen parts, which stay where they are.
fn wrap(doc: &mut Doc, area: Option<(egui::Rect, f32)>) {
    let tops = doc.tops();
    let (Some(first), Some((area, scale))) = (tops.first().copied(), area) else { return };
    let around = doc.screen.around(first).map(|p| p.id);
    let tops: Vec<u32> = tops.into_iter().filter(|id| doc.screen.around(*id).map(|p| p.id) == around).collect();
    let all = tops.iter().filter_map(|id| doc.rects.get(id)).fold(egui::Rect::NOTHING, |a, r| a.union(*r)).expand(12.0 * scale);
    let free = doc.within(first) == Layout::Free;
    let next = doc.screen.all().iter().map(|p| p.0.id).max().unwrap_or(0) + 1;
    let mut new = Part { id: next, name: "Box".into(), size: Vec2::new(all.width(), all.height()) / scale, back: Color::srgba(0.07, 0.085, 0.11, 0.9), radius: 10.0, ..default() };
    if free { new.at = tie(all, area, new.anchor, scale).round(); }
    new.size = new.size.round();
    let i = doc.screen.list(first).unwrap().1;
    for id in tops {
        let Some(mut p) = doc.screen.take(id) else { continue };
        if let Some(r) = doc.rects.get(&id) && p.fill == (false, false) { p.at = tie(*r, all, p.anchor, scale).round(); }
        new.parts.push(p);
    }
    let list = match around { Some(id) => &mut doc.screen.part_mut(id).unwrap().parts, None => &mut doc.screen.parts };
    list.insert(i.min(list.len()), new);
    doc.chosen = vec![next];
}

fn two(ui: &mut egui::Ui, v: &mut Vec2, name: &str, least: f32) -> bool {
    ui.horizontal(|ui| { let a = ui.add(DragValue::new(&mut v.x).speed(1.0).range(least..=10000.0)).changed(); let b = ui.add(DragValue::new(&mut v.y).speed(1.0).range(least..=10000.0)).changed(); ui.label(name); a || b }).inner
}

#[allow(clippy::type_complexity)]
fn part_panel(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, p: &mut Part, (free, area, rect): (bool, Option<(egui::Rect, f32)>, Option<egui::Rect>), numbers: &[String], fonts: &[String]) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(150.0).hint_text("Name"));
        egui::ComboBox::from_id_salt("kind").selected_text(kind_name(p.kind)).show_ui(ui, |ui| for k in Kind::ALL { ui.selectable_value(&mut p.kind, k, kind_name(k)); });
    });
    let write = std::mem::take(&mut editor.screens.write_text);
    if matches!(p.kind, Kind::Text | Kind::Button | Kind::Field) {
        let field = ui.add(egui::TextEdit::multiline(&mut p.text).desired_rows(if p.kind == Kind::Text { 2 } else { 1 }).desired_width(f32::INFINITY).hint_text("Words"));
        if write { field.request_focus(); }
        ui.horizontal(|ui| {
            ui.menu_button("+ Number", |ui| egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for n in numbers { if ui.button(n).clicked() { p.text += &format!("{{{n}}}"); ui.close(); } })).response.on_hover_text("{coins} shows how many there are");
            ui.menu_button("+ Key", |ui| { let actions: Vec<String> = world.get_resource::<stillwood_kit::input::Bindings>().map(|b| b.0.keys().cloned().collect()).unwrap_or_default(); for n in actions { if ui.button(&n).clicked() { p.text += &format!("{{key:{n}}}"); ui.close(); } } }).response.on_hover_text("The key that the player has chosen for something");
            ui.add(DragValue::new(&mut p.text_size).speed(0.5).range(4.0..=400.0));
            ui.label("Letter size");
        });
        let font = |f: &String| f.clone();
        widgets::file(ui, "Font", "that of the screen", &mut p.font, &fonts.iter().map(font).collect::<Vec<_>>());
        ui.checkbox(&mut p.shadow, "Shadow");
    }

    if p.kind == Kind::Button || !p.acts.is_empty() {
        egui::CollapsingHeader::new("When pressed").id_salt("acts").default_open(true).show(ui, |ui| acts(world, editor, ui, &mut p.acts, numbers));
    }
    if matches!(p.kind, Kind::Bar | Kind::Slider | Kind::Switch | Kind::Field) {
        let mut names = numbers.to_vec();
        if p.kind != Kind::Field { names.extend(ENTRIES.iter().map(|e| format!("setting:{}", e.key))); }
        let before = p.value.clone();
        with_list(ui, &mut p.value, if p.kind == Kind::Bar { "Shows" } else { "Changes" }, "a number", &names);
        // Settings know their limits.
        if p.value != before && let Some(e) = p.value.strip_prefix("setting:").and_then(|k| ENTRIES.iter().find(|e| e.key == k)) && let stillwood::settings::Control::Range { min, max, .. } = e.control { (p.least, p.most) = (min, max.to_string()); }
        if matches!(p.kind, Kind::Bar | Kind::Slider) {
            ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.least).speed(0.1)); ui.label("Least"); });
            with_list(ui, &mut p.most, "Most", "100", numbers);
        }
    }

    egui::CollapsingHeader::new("Place").default_open(true).show(ui, |ui| {
        if free {
            ui.horizontal(|ui| {
                // Nine points to hold on to.
                let (box_, r) = ui.allocate_exact_size(vec2(66.0, 48.0), Sense::click());
                ui.painter().rect(box_, 3.0, Color32::from_gray(28), Stroke::new(1.0, Color32::from_gray(90)), StrokeKind::Inside);
                for y in TIES { for x in TIES {
                    let at = box_.shrink(9.0).lerp_inside(egui::vec2(x, y));
                    let on = p.anchor == Vec2::new(x, y);
                    ui.painter().circle_filled(at, if on { 5.0 } else { 3.0 }, if on { Color32::from_rgb(255, 180, 70) } else { Color32::from_gray(150) });
                    if r.clicked() && r.interact_pointer_pos().is_some_and(|c| (c - at).abs().max_elem() < 14.0) {
                        p.anchor = Vec2::new(x, y);
                        if let (Some((area, scale)), Some(rect)) = (area, rect) { let new = tie(rect, area, p.anchor, scale).round(); if !p.fill.0 { p.at.x = new.x; } if !p.fill.1 { p.at.y = new.y; } }
                    }
                } }
                r.on_hover_text("The side or corner it holds on to when the window has another shape. It stays where it is now");
                ui.vertical(|ui| {
                    two(ui, &mut p.at, "From there", -10000.0);
                    if ui.button("Exactly there").clicked() { p.at = Vec2::ZERO; }
                });
            });
        }
        let was = p.fill;
        ui.horizontal(|ui| { ui.checkbox(&mut p.fill.0, "Full width"); ui.checkbox(&mut p.fill.1, "Full height"); });
        for (now, before, at) in [(p.fill.0, was.0, &mut p.at.x), (p.fill.1, was.1, &mut p.at.y)] { if now != before { *at = 0.0; } }
        two(ui, &mut p.size, "Size, 0 as needed", 0.0);
    });
    if matches!(p.kind, Kind::Box | Kind::Button) {
        egui::CollapsingHeader::new("What is inside").default_open(p.kind == Kind::Box).show(ui, |ui| {
            ui.horizontal(|ui| for (l, name) in [(Layout::Free, "Free"), (Layout::Row, "Row"), (Layout::Column, "Column"), (Layout::Grid(4), "Grid")] {
                let on = std::mem::discriminant(&p.layout) == std::mem::discriminant(&l);
                if ui.selectable_label(on, name).clicked() && !on { p.layout = l; }
            });
            if let Layout::Grid(n) = &mut p.layout { ui.horizontal(|ui| { ui.add(DragValue::new(n).speed(0.05).range(1..=30)); ui.label("Columns"); }); }
            if p.layout != Layout::Free {
                ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.gap).range(0.0..=500.0)); ui.label("Between"); ui.add(DragValue::new(&mut p.pad).range(0.0..=500.0)); ui.label("Around"); });
                align(ui, "Along", &mut p.spread);
                align(ui, "Across", &mut p.align);
                ui.checkbox(&mut p.scroll, "Scrolls when there is too much");
            }
        });
    }
    if matches!(p.kind, Kind::Text | Kind::Button | Kind::Field) && p.layout == Layout::Free { align(ui, "Words", &mut p.align); }
    egui::CollapsingHeader::new("Looks").default_open(true).show(ui, |ui| {
        match p.kind { Kind::Text | Kind::Button | Kind::Field => { widgets::color(ui, "Letters", &mut p.color); } Kind::Box => {} Kind::Picture => { widgets::color(ui, "Colour", &mut p.color); } _ => { widgets::color(ui, "Filled", &mut p.color); } }
        widgets::color(ui, "Background", &mut p.back);
        if p.kind == Kind::Button { widgets::color(ui, "While chosen", &mut p.lit); }
        ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.border).speed(0.1).range(0.0..=60.0)); widgets::color(ui, "Border", &mut p.edge); });
        ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.radius).speed(0.2).range(0.0..=500.0)); ui.label("Round corners"); });
        if p.kind == Kind::Bar { ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.pad).speed(0.1).range(0.0..=60.0)); ui.label("Edge around the filled part"); }); }
        let files = assets::pictures(world, ui);
        widgets::file(ui, "Picture", "none", &mut p.picture, &files);
        if !p.picture.is_empty() {
            ui.horizontal(|ui| { ui.add(DragValue::new(&mut p.slice).speed(0.2).range(0.0..=512.0)); ui.label("Sides that keep their size"); }).response.on_hover_text("For frames: this many pixels at each side of the picture are not stretched");
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.sharp, "Sharp pixels");
                if ui.button("As the file").clicked() && let Ok((w, h)) = image::image_dimensions(world.resource::<Engine>().assets.join(&p.picture)) { p.size = Vec2::new(w as f32, h as f32); }
            });
        }
    });
    with_list(ui, &mut p.when, "Only when", "coins >= 10", numbers);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("moves").width(110.0).selected_text(Moves::ALL.iter().find(|m| m.0 == p.moves).map_or("", |m| m.1)).show_ui(ui, |ui| for (m, name) in Moves::ALL { ui.selectable_value(&mut p.moves, m, name); }).response.on_hover_text("To be seen with Play");
        if p.moves != Moves::No { ui.add(DragValue::new(&mut p.pace).speed(0.02).range(0.05..=20.0).prefix("Speed ")); if !matches!(p.moves, Moves::Spin | Moves::Blink) { ui.add(DragValue::new(&mut p.much).speed(0.02).range(0.0..=20.0).prefix("Much ")); } }
        ui.label("Movement");
    });
}

fn kind_name(k: Kind) -> &'static str { match k { Kind::Box => "Box", Kind::Text => "Text", Kind::Picture => "Picture", Kind::Button => "Button", Kind::Bar => "Bar", Kind::Slider => "Slider", Kind::Switch => "Switch", Kind::Field => "Text field" } }
fn align(ui: &mut egui::Ui, name: &str, a: &mut Align) { ui.horizontal(|ui| { for (v, n) in [(Align::Start, "Start"), (Align::Center, "Middle"), (Align::End, "End")] { ui.selectable_value(a, v, n); } ui.label(name); }); }

fn acts(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, acts: &mut Vec<Act>, numbers: &[String]) {
    let mut gone = None;
    let new = || -> [(&'static str, Act); 17] { [
        ("Go to a level", Act::Level(String::new())), ("New game, at a level", Act::NewGame(String::new())), ("Open a screen on top", Act::Open(String::new())), ("Go to a screen", Act::Switch(String::new())), ("Close this screen", Act::Close),
        ("Send a signal", Act::Signal(String::new())), ("Set a number", Act::Set(String::new(), "1".into())), ("Add to a number", Act::Add(String::new(), 1.0)), ("Save the game", Act::Save("game".into())), ("Load the game", Act::Load("game".into())), ("Open or close the bag", Act::Do("bag".into())), ("Open or close the quests", Act::Do("quests".into())), ("Open or close making things", Act::Do("craft".into())), ("Use an item", Act::Do("use ".into())), ("Settings of the game", Act::Settings), ("Quit", Act::Quit),
        ("Back to the menu level", Act::Level("menu".into())),
    ] };
    let screens = assets::screens(world, ui, editor);
    for (i, a) in acts.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                let name = new().iter().find(|n| std::mem::discriminant(&n.1) == std::mem::discriminant(a) && match (&n.1, &*a) { (Act::Do(x), Act::Do(y)) => x.split(' ').next() == y.split(' ').next(), _ => true }).map_or("", |n| n.0);
                ui.menu_button(format!("{name} ⏷"), |ui| for (n, act) in new() { if ui.button(n).clicked() { *a = act; ui.close(); } });
                if ui.small_button("×").clicked() { gone = Some(i); }
            });
            match a {
                Act::Level(l) | Act::NewGame(l) => with_list(ui, l, "Level", "name", &assets::levels(world)),
                Act::Open(s) | Act::Switch(s) => { with_list(ui, s, "Screen", "name", &screens); if screens.contains(s) && ui.small_button("Change that screen").clicked() { let s = s.clone(); editor.commands.push(Command::ShowScreen(s)); } }
                Act::Signal(s) => with_list(ui, s, "Signal", "name", &stillwood_kit::logic::signals(world)),
                Act::Set(n, v) => { with_list(ui, n, "Number", "name", numbers); ui.horizontal(|ui| { ui.add(egui::TextEdit::singleline(v).desired_width(130.0)); ui.label("becomes"); }); }
                Act::Add(n, v) => { with_list(ui, n, "Number", "name", numbers); ui.horizontal(|ui| { ui.add(DragValue::new(v).speed(0.1)); ui.label("more"); }); }
                Act::Do(what) => if let Some(old) = what.strip_prefix("use ").map(String::from) { let mut v = old.clone(); with_list(ui, &mut v, "Item", "name", &crate::book::names(world)); if v != old { *what = format!("use {v}"); } }
                Act::Save(s) | Act::Load(s) => with_list(ui, s, "Name of the saved game", "game", &[]),
                _ => {}
            }
        });
    }
    if let Some(i) = gone { acts.remove(i); }
    ui.menu_button("+ Something happens", |ui| for (n, act) in new() { if ui.button(n).clicked() { acts.push(act); ui.close(); } });
}

fn screen_panel(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, s: &mut Screen, name: &str, fonts: &[String]) {
    ui.horizontal(|ui| {
        if ui.button("As a display").on_hover_text("Lies over the game, which goes on").clicked() { (s.takes_input, s.pause, s.escape) = (false, false, false); }
        if ui.button("As a menu").on_hover_text("Takes mouse and keys, and the game waits").clicked() { (s.takes_input, s.pause) = (true, true); }
    });
    ui.checkbox(&mut s.takes_input, "Takes mouse and keys from the game");
    ui.checkbox(&mut s.pause, "The game waits meanwhile");
    ui.checkbox(&mut s.escape, "Escape closes it");
    widgets::color(ui, "Laid over the game", &mut s.shade);
    egui::ComboBox::from_label("Comes in").selected_text(enter_name(s.enter)).show_ui(ui, |ui| for e in [Enter::AtOnce, Enter::Rise, Enter::Drop, Enter::Left, Enter::Grow] { ui.selectable_value(&mut s.enter, e, enter_name(e)); });
    widgets::file(ui, "Font", "the plain one", &mut s.font, fonts);
    let sounds = assets::sounds(world, ui);
    widgets::file(ui, "Sound of buttons", "none", &mut s.click, &sounds);
    two(ui, &mut s.size, "Made for this window", 100.0);
    ui.separator();
    let shows: Vec<ShowScreen> = world.query_filtered::<&ShowScreen, With<Placed>>().iter(world).filter(|x| x.screen == name).cloned().collect();
    if shows.is_empty() {
        ui.weak("This level does not show this screen.");
        for (text, show) in [("Show it from the start", ShowScreen { screen: name.into(), ..default() }), ("Show it with Escape", ShowScreen { screen: name.into(), at_start: false, key: "Escape".into(), ..default() })] {
            if ui.button(text).clicked() { editor.commands.push(Command::PutScreen(show)); }
        }
    } else { for x in shows { ui.weak(match (x.at_start, x.key.is_empty(), x.on.is_empty()) { (true, ..) => "This level shows it from the start.".to_string(), (_, false, _) => format!("This level shows it with the key {}.", x.key), (_, _, false) => format!("This level shows it on the signal '{}'.", x.on), _ => "It is in this level, but nothing shows it.".into() }); } }
}
fn enter_name(e: Enter) -> &'static str { match e { Enter::AtOnce => "at once", Enter::Rise => "from below", Enter::Drop => "from above", Enter::Left => "from the left", Enter::Grow => "growing" } }

/// The panel of a `ShowScreen`.
pub fn show_panel(s: &mut ShowScreen, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> bool {
    let old = s.clone();
    let names = assets::screens(world, ui, editor);
    widgets::file(ui, "Screen", "none", &mut s.screen, &names);
    ui.horizontal(|ui| {
        if names.contains(&s.screen) && ui.button("Change the screen").clicked() { editor.commands.push(Command::ShowScreen(s.screen.clone())); }
        new_menu(editor, ui);
    });
    ui.checkbox(&mut s.at_start, "From the start");
    with_list(ui, &mut s.key, "Key", "none", &["Escape", "Tab", "KeyI", "KeyM", "Enter", "PadStart", "PadSelect"].map(String::from));
    with_list(ui, &mut s.on, "On signal", "none", &stillwood_kit::logic::signals(world));
    *s != old
}


#[cfg(test)]
mod tests {
    use super::*;
    fn made() -> Screen {
        let leaf = |n: &str| Part { name: n.into(), ..default() };
        let mut s = Screen { parts: vec![Part { name: "row".into(), layout: Layout::Row, parts: vec![leaf("a"), leaf("b"), leaf("c")], ..default() }, leaf("d")], ..default() };
        s.number();
        s
    }
    fn id(s: &Screen, n: &str) -> u32 { s.all().iter().find(|p| p.0.name == n).unwrap().0.id }
    fn names(s: &Screen) -> String { s.all().iter().map(|p| format!("{}{}", p.0.name, p.1)).collect::<Vec<_>>().join(" ") }

    #[test]
    fn parts_move_in_the_tree() {
        let mut s = made();
        let (row, a, c, d) = (id(&s, "row"), id(&s, "a"), id(&s, "c"), id(&s, "d"));
        shift(&mut s, d, Some(a), 1);
        assert_eq!(names(&s), "row0 a1 d1 b1 c1");
        shift(&mut s, c, None, 1);
        assert_eq!(names(&s), "row0 a1 d1 b1 c0");
        shift(&mut s, row, Some(a), 0);
        assert_eq!(names(&s), "row0 a1 d1 b1 c0", "nothing goes into itself");
        shift(&mut s, c, Some(row), 0);
        assert_eq!(names(&s), "row0 a1 d1 b1 c1");
    }

    #[test]
    fn a_tied_part_stays_where_it_is() {
        let (area, part) = (egui::Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 200.0)), egui::Rect::from_min_size(pos2(300.0, 60.0), vec2(80.0, 40.0)));
        for x in TIES { for y in TIES {
            let at = tie(part, area, Vec2::new(x, y), 2.0) * 2.0;
            // As the nodes are laid out: the point of the surroundings, less the same point of the part, and then away.
            let left = area.min.x + (area.width() - part.width()) * x + at.x;
            let top = area.min.y + (area.height() - part.height()) * y + at.y;
            assert!((left - part.min.x).abs() < 0.001 && (top - part.min.y).abs() < 0.001);
        } }
        assert_eq!((near(0.0, 40.0, 0.0, 400.0), near(180.0, 220.0, 0.0, 400.0), near(350.0, 400.0, 0.0, 400.0)), (0.0, 0.5, 1.0));
    }

    #[test]
    fn new_parts_go_into_what_lies_there() {
        let mut s = made();
        let mut rects = HashMap::default();
        let frame = egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        for (n, r) in [("row", [100.0, 100.0, 300.0, 60.0]), ("a", [100.0, 100.0, 90.0, 20.0]), ("b", [200.0, 100.0, 90.0, 20.0]), ("c", [300.0, 100.0, 90.0, 20.0]), ("d", [500.0, 500.0, 20.0, 20.0])] { rects.insert(id(&s, n), egui::Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3]))); }
        drop_at(&mut s, &rects, frame, 1.0, Part { name: "new".into(), ..default() }, pos2(195.0, 110.0));
        assert_eq!(names(&s), "row0 a1 new1 b1 c1 d0");
        let e = drop_at(&mut s, &rects, frame, 1.0, Part { name: "e".into(), ..default() }, pos2(600.0, 200.0));
        assert_eq!((names(&s).as_str(), s.part(e).unwrap().at), ("row0 a1 new1 b1 c1 d0 e0", Vec2::new(200.0, -100.0)));
    }

    #[test]
    fn steps_can_be_undone() {
        let mut d = Doc::new(made(), true);
        d.screen.parts.pop();
        d.commit();
        assert!(d.unsaved() && d.can(true));
        d.step(true);
        assert_eq!(d.screen.parts.len(), 2);
        assert!(!d.unsaved() && d.can(false));
        d.step(false);
        assert_eq!(d.screen.parts.len(), 1);
    }
}
