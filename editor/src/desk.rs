//! The desk for boxes and wires: scripts, patterns and the animations of a figure. All three are sheets, which are part of
//! their object, so changes are undone with those of the level. While the game runs it shows what happens in them.
use crate::{Editor, assets, widgets};
use bevy::{platform::collections::HashMap, prelude::*};
use bevy_egui::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, epaint::CubicBezierShape, pos2, vec2};
use stillwood::{graph::Looks, prelude::*};
use stillwood_kit::{logic, pattern, prelude::*, boxes::{self, Boxes, Definition}, script::{self, Debug, Memory}, screen::Values, sheet::{self, Edit, Node, Sheet, Specs, Wire}, states::{self, Rig}, talk};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of { Script, Pattern, Animator, Talk }
type Starters = &'static [(&'static str, fn() -> Sheet)];
impl Of {
    pub fn name(self) -> &'static str { match self { Self::Script => "Script", Self::Pattern => "Pattern", Self::Animator => "Animation", Self::Talk => "Talk" } }
    fn specs(self) -> Specs { match self { Self::Script => script::SPECS, Self::Pattern => pattern::SPECS, Self::Animator => states::SPECS, Self::Talk => talk::SPECS } }
    fn groups(self) -> &'static [&'static str] { match self { Self::Script => &script::GROUPS, Self::Pattern => &pattern::GROUPS, Self::Animator => &states::GROUPS, Self::Talk => &talk::GROUPS } }
    fn starters(self) -> Starters { match self { Self::Script => &script::STARTERS, Self::Pattern => &pattern::STARTERS, Self::Animator => &states::STARTERS, Self::Talk => &talk::STARTERS } }
    fn problem(self, s: &Sheet) -> Option<String> { match self { Self::Script => script::problem(s), Self::Pattern => pattern::problem(s), Self::Animator => states::problem(s), Self::Talk => talk::problem(s) } }
    fn read(self, world: &World, e: Entity) -> Option<Sheet> {
        let e = world.get_entity(e).ok()?;
        match self { Self::Script => e.get::<Script>().map(|s| s.sheet.clone()), Self::Pattern => e.get::<Pattern>().map(|s| s.sheet.clone()), Self::Animator => e.get::<Animator>().map(|s| s.sheet.clone()), Self::Talk => e.get::<Talk>().map(|s| s.sheet.clone()) }
    }
    fn write(self, world: &mut World, e: Entity, sheet: Sheet) {
        let Ok(mut e) = world.get_entity_mut(e) else { return };
        match self {
            Self::Script => if let Some(mut s) = e.get_mut::<Script>() { s.sheet = sheet; },
            Self::Pattern => if let Some(mut s) = e.get_mut::<Pattern>() { s.sheet = sheet; },
            Self::Animator => if let Some(mut s) = e.get_mut::<Animator>() { s.sheet = sheet; },
            Self::Talk => if let Some(mut s) = e.get_mut::<Talk>() { s.sheet = sheet; },
        }
    }
}

#[derive(Default)]
pub struct Desk {
    pub open: Option<(Entity, Of)>,
    view: Option<Rect>,
    /// A wire being drawn, from this output.
    wire: Option<(u32, u32)>,
    picked: Vec<u32>,
    /// The cursor is over the desk, so keys belong to it.
    pub over: bool,
    /// Remove or copy what is picked.
    pub key: Option<Key>,
    menu: Pos2,
    search: String,
    /// The output that a wire was let go from over nothing: the next box is joined to it.
    pending: Option<(u32, u32)>,
    /// Stop or no longer stop at this box.
    stop: Option<u32>,
    /// Make one box of those that are picked.
    gather: bool,
    /// Show what this own box is made of.
    enter: Option<String>,
    /// The sheets the ones before were opened from.
    back: Vec<(Entity, Of)>,
    /// The last stop that was shown.
    shown: Option<(Entity, u32)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key { Delete, Copy }
impl Desk {
    pub fn show(&mut self, e: Entity, of: Of) { if self.open != Some((e, of)) { *self = Self { open: Some((e, of)), search: std::mem::take(&mut self.search), ..Self::default() }; } }
    pub fn close(&mut self) { *self = Self::default(); }
}

const WIDE: f32 = 206.0;
const HEAD: f32 = 24.0;
const ROW: f32 = 19.0;
const FIELD: f32 = 24.0;

fn ports(n: &Node, specs: Specs) -> (usize, usize) {
    let Some(s) = sheet::find(specs, &n.kind) else { return (0, 0) };
    // Some have as many ways as one of their fields says.
    let of = |field: &str, most: usize| if s.fields.iter().any(|f| f.name == field) { (n.num(specs, field) as usize).clamp(1, most) } else { most };
    (if s.name == "All of" { of("Inputs", s.inputs.len()) } else { s.inputs.len() }, if s.name == "In turn" || s.name == boxes::OWN { of("Ways", s.outputs.len()) } else { s.outputs.len() })
}
fn height(n: &Node, specs: Specs) -> f32 { let (i, o) = ports(n, specs); HEAD + i.max(o) as f32 * ROW + 5.0 + sheet::find(specs, &n.kind).map_or(0, |s| s.fields.len()) as f32 * FIELD + 4.0 }
fn rect(n: &Node, specs: Specs) -> Rect { Rect::from_min_size(pos2(n.at.x, n.at.y), vec2(WIDE, height(n, specs))) }
fn port_y(i: u32) -> f32 { HEAD + (i as f32 + 0.5) * ROW + 3.0 }
fn input_at(n: &Node, i: u32) -> Pos2 { pos2(n.at.x, n.at.y + port_y(i)) }
fn output_at(n: &Node, i: u32) -> Pos2 { pos2(n.at.x + WIDE, n.at.y + port_y(i)) }

fn tint(group: &str) -> Color32 {
    match group {
        "When" | "Where" | "Motion" | "Talk" => Color32::from_rgb(168, 74, 88), "Flow" | "Only" | "Change" => Color32::from_rgb(58, 104, 158), "Objects" => Color32::from_rgb(158, 102, 46), "People" => Color32::from_rgb(108, 82, 158),
        "Show" | "Put" | "Moment" | "Then" => Color32::from_rgb(60, 128, 92), "Game" => Color32::from_rgb(142, 126, 42), "Own" => Color32::from_rgb(38, 126, 132), _ => Color32::from_rgb(78, 84, 94),
    }
}
fn color_of(n: &Node, specs: Specs) -> Color32 { tint(sheet::find(specs, &n.kind).map_or("", |s| s.group)) }

fn curve(ui: &egui::Ui, a: Pos2, b: Pos2, color: Color32, wide: f32) {
    let bend = ((b.x - a.x).abs() * 0.5).clamp(30.0, 130.0);
    ui.painter().add(CubicBezierShape::from_points_stroke([a, a + vec2(bend, 0.0), b - vec2(bend, 0.0), b], false, Color32::TRANSPARENT, Stroke::new(wide, color)));
}

/// Also puts the name into an own box.
fn add(sheet: &mut Sheet, specs: Specs, kind: &str, own: &Boxes, at: Vec2) -> u32 {
    let Some(name) = kind.strip_prefix("own:") else { return sheet.add(specs, kind, at) };
    let ways = own.0.get(name).map_or(1, |s| s.nodes.iter().filter(|n| n.kind == boxes::END).map(|n| n.num(specs, "Way") as u32).max().unwrap_or(1)).clamp(1, 4);
    sheet.with(specs, boxes::OWN, (at.x, at.y), &[("Box", name), ("Ways", &ways.to_string())])
}
fn node_menu(ui: &mut egui::Ui, of: Of, search: &mut String, own: &Boxes) -> Option<String> {
    let (mut out, mut mine) = (None, None);
    ui.set_min_width(180.0);
    let field = ui.add(egui::TextEdit::singleline(search).hint_text("Search"));
    if !field.lost_focus() && ui.memory(|m| m.focused().is_none()) { field.request_focus(); }
    let find = search.to_lowercase();
    let mut item = |ui: &mut egui::Ui, s: &'static sheet::Spec| {
        let b = ui.button(s.name);
        let b = if s.help.is_empty() { b } else { b.on_hover_text(s.help) };
        if b.clicked() { out = Some(s.name.to_string()); ui.close(); }
    };
    if find.is_empty() {
        for group in of.groups() { ui.menu_button(*group, |ui| {
            for s in of.specs().iter().filter(|s| s.group == *group && s.name != boxes::OWN) { item(ui, s); }
            if *group == "Own" {
                ui.separator();
                if own.0.is_empty() { ui.weak("Shift+click some boxes, then right-click:\nMake one box of these"); }
                for n in own.0.keys() { if ui.button(n).clicked() { mine = Some(format!("own:{n}")); ui.close(); } }
            }
        }); }
    } else {
        let found: Vec<_> = of.specs().iter().filter(|s| s.name.to_lowercase().contains(&find) || s.help.to_lowercase().contains(&find)).collect();
        for n in own.0.keys().filter(|n| of == Of::Script && n.to_lowercase().contains(&find)) { if ui.button(n).clicked() { mine = Some(format!("own:{n}")); ui.close(); } }
        if found.is_empty() { ui.weak("Nothing found"); }
        let first = found.first().map(|s| s.name);
        for s in found { item(ui, s); }
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && first.is_some() { out = first.map(String::from); ui.close(); }
    }
    let out = out.or(mine);
    if out.is_some() { search.clear(); }
    out
}

/// Names to choose from in the fields.
#[derive(Default)]
pub struct Names { /** What there is while the game runs. */ values: Option<Values>, waits: Vec<(u32, f32)>, stops: Vec<u32>, stopped: Option<u32>, own: Vec<String>, pub objects: Vec<String>, pub signals: Vec<String>, numbers: Vec<String>, buttons: Vec<String>, models: Vec<String>, prefabs: Vec<String>, pictures: Vec<String>, sounds: Vec<String>, materials: Vec<String>, screens: Vec<String>, levels: Vec<String>, clips: Vec<String>, bones: Vec<String>, items: Vec<String>, quests: Vec<String> }
pub fn objects(world: &mut World) -> Vec<String> {
    let mut all: Vec<String> = world.query_filtered::<&Name, (With<Placed>, Without<Unsaved>)>().iter(world).map(|n| n.to_string()).collect();
    all.sort_by_key(|n| n.to_lowercase());
    all.dedup();
    all
}
impl Names {
    fn read(world: &mut World, editor: &Editor, ui: &egui::Ui, e: Entity) -> Self {
        let mut models: Vec<String> = world.resource::<Library>().0.keys().cloned().collect();
        models.extend(assets::models(world, ui));
        Self {
            values: None, waits: vec![], stops: vec![], stopped: None, own: world.get_resource::<Boxes>().map(|b| b.0.keys().cloned().collect()).unwrap_or_default(),
            objects: objects(world), signals: logic::signals(world), numbers: numbers(world), buttons: world.get_resource::<stillwood_kit::input::Bindings>().map(|b| b.0.keys().cloned().collect()).unwrap_or_default(), models,
            prefabs: assets::prefabs(world, ui), pictures: assets::pictures(world, ui), sounds: assets::sounds(world, ui), materials: world.resource::<Looks>().0.keys().cloned().collect(),
            screens: assets::screens(world, ui, editor), levels: assets::levels(world), clips: states::clips_of(world, e), bones: states::bones_of(world, e), items: crate::book::names(world), quests: crate::book::quests(world),
        }
    }
}
/// Numbers that something in the level counts, changes or asks for.
fn numbers(world: &mut World) -> Vec<String> {
    let mut all: std::collections::BTreeSet<String> = ["health", "coins"].map(String::from).into();
    all.extend(world.query::<&stillwood_kit::flat::play::Pickup>().iter(world).map(|p| p.number.clone()));
    all.extend(world.query::<&stillwood_kit::flat::play::Count>().iter(world).map(|p| p.number.clone()));
    for s in world.query::<&Script>().iter(world) { s.sheet.clone().each(script::SPECS, |e| *e == Edit::Count, &mut |v| { all.insert(v.clone()); }); }
    for t in world.query::<&Talk>().iter(world) { t.sheet.clone().each(talk::SPECS, |e| *e == Edit::Count, &mut |v| { all.insert(v.clone()); }); }
    let mut foes: Vec<String> = world.query_filtered::<&Name, With<Foe>>().iter(world).map(|n| format!("killed:{}", stillwood_kit::foe::kind(n))).collect();
    if !foes.is_empty() { foes.push("killed".into()); }
    all.extend(foes);
    let book = world.resource::<stillwood_kit::items::Book>();
    all.extend(book.items.iter().map(|i| format!("item:{}", i.name)));
    all.extend(book.quests.iter().map(|q| format!("quest:{}", q.name)));
    all.remove("");
    all.into_iter().collect()
}

/// The object whose desk is open, or another one with such a sheet that was chosen since.
fn follow(world: &World, editor: &mut Editor) -> Option<(Entity, Of, Sheet)> {
    let (e, of) = editor.desk.open?;
    // What an own box is made of stays open until something else is chosen.
    if world.get::<Definition>(e).is_none() && let Some(c) = editor.chosen.filter(|c| *c != e) && of.read(world, c).is_some() { editor.desk.show(c, of); }
    let (e, of) = editor.desk.open?;
    let found = of.read(world, e);
    if found.is_none() { editor.desk.close(); }
    found.map(|s| (e, of, s))
}

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, edit: bool) {
    let Some((e, of, mut sheet)) = follow(world, editor) else { return };
    let (before, specs) = (sheet.clone(), of.specs());
    let mut names = if edit { Names::read(world, editor, ui, e) } else { Names { values: Some(Values::new(world)), waits: world.get::<Memory>(e).filter(|_| of == Of::Script).map(Memory::waits).unwrap_or_default(), ..default() } };
    if of == Of::Script && let Some(d) = world.get_resource::<Debug>() { names.stops = d.stops.iter().filter(|s| s.0 == e).map(|s| s.1).collect(); names.stopped = d.at.filter(|a| a.0 == e).map(|a| a.1); }
    let inside = world.get::<Definition>(e).map(|d| d.0.clone());
    if inside.is_some() { names.objects.splice(0..0, boxes::GAPS.map(|g| format!("{{{g}}}"))); }
    let own = world.get_resource::<Boxes>().cloned().unwrap_or_default();
    let mut all_numbers = None;
    let title = world.get::<Name>(e).map_or("Object".to_string(), |n| n.to_string());
    let mut close = false;
    let mut settle = false;
    let desk = &mut editor.desk;
    desk.picked.retain(|id| sheet.node(*id).is_some());
    ui.horizontal(|ui| {
        if !editor_back(desk, ui) { return; }
        ui.strong(inside.as_ref().map_or_else(|| format!("{} of {title}", of.name()), |n| format!("What '{n}' is made of")));
        if inside.is_some() { ui.weak("The same everywhere it is used"); }
        if !edit {
            if let Some(d) = world.get_resource::<Debug>().filter(|d| d.at.is_some()) {
                let (who, node) = d.at.unwrap();
                let kind = of.read(world, who).and_then(|s| s.node(node).map(|n| n.kind.clone())).unwrap_or_default();
                ui.colored_label(Color32::from_rgb(255, 110, 90), format!("⏸ Stopped before '{kind}'"));
                let (on, step) = (ui.button("Go on").on_hover_text("F8. To the next stop").clicked(), ui.button("One box").on_hover_text("F10. This box only").clicked());
                if on || step { world.resource_mut::<Debug>().go_on(step); }
            }
            ui.menu_button("Numbers now", |ui| all_numbers = Some(egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                let v = names.values.as_ref().unwrap();
                egui::Grid::new("numbers now").striped(true).show(ui, |ui| for n in numbers(world) { let text = v.text(&n); ui.label(&n); if text.is_empty() { ui.weak("0"); } else { ui.strong(text); } ui.end_row(); });
            })));
        }
        if edit {
            ui.menu_button("+ Box", |ui| if let Some(kind) = node_menu(ui, of, &mut desk.search, &own) {
                let at = desk.view.map_or_else(|| sheet.nodes.iter().map(|n| rect(n, specs)).reduce(|a, b| a.union(b)).map_or(Pos2::ZERO, |r| r.center_bottom() + vec2(0.0, 20.0)), |v| v.center());
                desk.picked = vec![add(&mut sheet, specs, &kind, &own, Vec2::new(at.x - WIDE * 0.5, at.y))];
            });
            ui.menu_button("Start from…", |ui| for (name, make) in of.starters() {
                if ui.button(*name).on_hover_text("In place of what is here. Undo brings it back").clicked() { sheet = make(); sheet.arrange(|n| height(n, specs)); desk.view = None; desk.picked.clear(); ui.close(); }
            });
            if ui.button("Tidy up").on_hover_text("Put the boxes in order").clicked() { sheet.arrange(|n| height(n, specs)); desk.view = None; }
        }
        if ui.button("Show all").clicked() { desk.view = None; }
        if of == Of::Pattern && edit && let Some(mut p) = world.get_mut::<Pattern>(e) {
            ui.separator();
            let mut seed = p.seed;
            ui.add(egui::DragValue::new(&mut seed).prefix("Seed "));
            if ui.button("Another").on_hover_text("A new arrangement by the same rules").clicked() { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % 100_000; }
            if seed != p.seed { p.seed = seed; }
            settle = ui.button("Turn into real objects").on_hover_text("Each can then be moved and changed by itself. The rules are gone, but Undo brings them back").clicked();
        }
        if let Some(p) = of.problem(&sheet) { ui.colored_label(Color32::from_rgb(255, 190, 100), p); }
        if of == Of::Animator && edit && names.clips.is_empty() { ui.colored_label(Color32::from_rgb(255, 190, 100), "This object has no model with animations"); }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.button("Close").clicked() { close = true; } if !edit { ui.weak("What happens now"); } });
    });

    let all = sheet.nodes.iter().map(|n| rect(n, specs)).reduce(|a, b| a.union(b)).unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 200.0))).expand(30.0);
    let mut view = desk.view.unwrap_or(all);
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, Color32::from_rgb(24, 25, 28));
    if sheet.nodes.is_empty() { ui.painter().text(area.center(), Align2::CENTER_CENTER, "Right-click for a first box, or choose \"Start from…\" above", FontId::proportional(14.0), Color32::from_gray(130)); }
    // What was used lately shines.
    let lit: HashMap<Wire, f32> = world.get::<Memory>(e).filter(|_| of == Of::Script).map(|m| m.lit.iter().map(|(w, age)| (*w, (1.0 - age / 1.2).clamp(0.0, 1.0))).collect()).unwrap_or_default();
    let mut active: Vec<u32> = world.get::<Rig>(e).filter(|_| of == Of::Animator).map(|r| r.now().to_vec()).unwrap_or_default();
    if of == Of::Talk && let Some(t) = world.get_resource::<talk::Talking>().filter(|t| t.who == Some(e)) { active.push(t.node()); }
    let glow = |c: Color32, s: f32| { let m = |a: u8, b: f32| (a as f32 + (b - a as f32) * s) as u8; Color32::from_rgb(m(c.r(), 255.0), m(c.g(), 225.0), m(c.b(), 110.0)) };

    let done = egui::Scene::new().zoom_range(0.25..=1.4).max_inner_size([1e5, 1e5]).show(ui, &mut view, |ui| {
        let local = ui.ctx().layer_transform_from_global(ui.layer_id());
        let cursor = ui.ctx().pointer_latest_pos().map(|p| local.map_or(p, |t| t * p));
        for w in &sheet.wires {
            let (Some(a), Some(b)) = (sheet.node(w.from), sheet.node(w.to)) else { continue };
            let s = lit.get(w).copied().unwrap_or(0.0);
            curve(ui, output_at(a, w.out), input_at(b, w.into), glow(color_of(a, specs).gamma_multiply(1.6), s), 2.5 + s * 3.0);
        }
        let ids: Vec<u32> = sheet.nodes.iter().map(|n| n.id).collect();
        for id in ids {
            let now = active.contains(&id) || !edit && lit.iter().any(|(w, s)| *s > 0.0 && (w.to == id || w.from == id));
            if draw_node(desk, &mut sheet, of, id, ui, &names, edit, now) { sheet.remove(id); }
        }
        if let Some(from) = desk.wire {
            let target = cursor.and_then(|c| sheet.nodes.iter().filter(|n| n.id != from.0 && ports(n, specs).0 > 0 && rect(n, specs).expand2(vec2(14.0, 0.0)).contains(c))
                .map(|n| (n.id, (((c.y - n.at.y - HEAD - 3.0) / ROW).floor().max(0.0) as u32).min(ports(n, specs).0 as u32 - 1))).last());
            if let (Some(c), Some(n)) = (cursor, sheet.node(from.0)) { curve(ui, output_at(n, from.1), target.and_then(|(n, i)| Some(input_at(sheet.node(n)?, i))).unwrap_or(c), Color32::from_rgb(255, 210, 110), 2.5); }
            if !ui.input(|i| i.pointer.primary_down()) {
                match (target, cursor) {
                    // Patterns are worked out from end to start, which circles would never let end.
                    (Some((to, _)), _) if of == Of::Pattern && sheet.leads(to, from.0) => editor.message = Some(("That would run in a circle".into(), 4.0)),
                    (Some((to, into)), _) => sheet.join(from.0, from.1, to, into),
                    (None, Some(c)) => { desk.pending = Some(from); desk.menu = c; }
                    _ => {}
                }
                desk.wire = None;
            }
            ui.ctx().request_repaint();
        }
    });
    let back = done.response;
    if back.clicked() { desk.picked.clear(); }
    if back.changed() || desk.view.is_none() && desk.over && ui.input(|i| i.pointer.any_down()) { desk.view = Some(view); }
    if edit {
        if back.secondary_clicked() && let Some(p) = back.interact_pointer_pos() { desk.menu = p; desk.pending = None; }
        back.context_menu(|ui| if let Some(kind) = node_menu(ui, of, &mut desk.search, &own) { desk.picked = vec![add(&mut sheet, specs, &kind, &own, Vec2::new(desk.menu.x, desk.menu.y))]; });
        // Let go of a wire over nothing: what shall it lead to?
        if let Some(from) = desk.pending {
            let to_screen = |p: Pos2| area.min + (p - view.min) * (area.width() / view.width().max(1.0));
            let mut keep = true;
            let shown = egui::Area::new("next box".into()).order(egui::Order::Foreground).fixed_pos(to_screen(desk.menu)).constrain(true).show(ui.ctx(), |ui| egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_max_width(200.0);
                node_menu(ui, of, &mut desk.search, &own)
            }).inner);
            if let Some(kind) = shown.inner {
                let id = add(&mut sheet, specs, &kind, &own, Vec2::new(desk.menu.x, desk.menu.y - port_y(0)));
                if sheet.node(id).and_then(|n| sheet::find(specs, &n.kind)).is_some_and(|s| !s.inputs.is_empty()) { sheet.join(from.0, from.1, id, 0); }
                desk.picked = vec![id];
                keep = false;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.expand(4.0).contains(p)) && !egui::Popup::is_any_open(ui.ctx())) { keep = false; }
            if !keep { desk.pending = None; }
        }
        match desk.key.take() {
            Some(Key::Delete) => for id in std::mem::take(&mut desk.picked) { sheet.remove(id); },
            Some(Key::Copy) => copy(&mut sheet, &mut desk.picked),
            None => {}
        }
    }
    desk.over = ui.ctx().pointer_latest_pos().is_some_and(|p| area.contains(p));
    if let Some(id) = desk.stop.take() && let Some(mut d) = world.get_resource_mut::<Debug>() { d.toggle(e, id); }
    let (many, enter) = (std::mem::take(&mut desk.gather), desk.enter.take());
    if !edit { ui.ctx().request_repaint(); } else if sheet != before {
        of.write(world, e, sheet.clone());
        stillwood_kit::items::stock(world, &[e]);
        if let Some(name) = inside && let Err(error) = boxes::store(world, &name, sheet) { editor.say(error); }
    }
    if many { editor.ask_name(assets::Naming::OwnBox, ""); }
    if let Some(name) = enter { open_own(world, editor, &name); }
    if settle { let n = pattern::settle(world, e); editor.say(format!("{n} objects")); editor.choose(None); editor.desk.close(); }
    if close { editor.desk.close(); }
}

/// A way back from what an own box is made of. False once it was taken.
fn editor_back(desk: &mut Desk, ui: &mut egui::Ui) -> bool {
    let Some((e, of)) = desk.back.last().copied() else { return true };
    if !ui.button("⏴ Back").clicked() { return true; }
    let mut back = std::mem::take(&mut desk.back);
    back.pop();
    *desk = Desk { open: Some((e, of)), back, ..default() };
    false
}
fn open_own(world: &mut World, editor: &mut Editor, name: &str) {
    let Some(sheet) = world.get_resource::<Boxes>().and_then(|b| b.0.get(name)).cloned() else { return editor.say(format!("There is no box '{name}'")) };
    let old = world.query::<(Entity, &Definition)>().iter(world).find(|(_, d)| d.0 == name).map(|d| d.0);
    let e = old.unwrap_or_else(|| world.spawn((Definition(name.into()), Unsaved, Name::new(name.to_string()))).id());
    world.entity_mut(e).insert(Script { sheet });
    let mut back = std::mem::take(&mut editor.desk.back);
    back.extend(editor.desk.open);
    editor.desk.show(e, Of::Script);
    editor.desk.back = back;
}
/// The boxes that are picked become one with this name.
pub fn make_own(world: &mut World, editor: &mut Editor, name: &str) -> String {
    let Some((e, of)) = editor.desk.open else { return String::new() };
    let Some(mut sheet) = of.read(world, e) else { return String::new() };
    match boxes::gather(&mut sheet, &editor.desk.picked, name).and_then(|inner| boxes::store(world, name, inner)) {
        Ok(()) => { editor.desk.picked.clear(); of.write(world, e, sheet.clone()); if let Some(d) = world.get::<Definition>(e).map(|d| d.0.clone()) && let Err(e) = boxes::store(world, &d, sheet) { return e; } crate::history::commit(world); editor.stale = true; format!("'{name}' can be used in every script, from the menu \"Own\"") }
        Err(e) => e,
    }
}
/// The game stands still at a box: show it.
pub fn show_stop(world: &mut World, editor: &mut Editor) {
    let at = world.get_resource::<Debug>().and_then(|d| d.at);
    if at == editor.desk.shown { return; }
    if let Some((e, id)) = at {
        editor.desk.show(e, Of::Script);
        if let Some(n) = world.get::<Script>(e).and_then(|s| s.sheet.node(id).cloned()) { editor.desk.view = Some(Rect::from_center_size(rect(&n, script::SPECS).center(), vec2(1100.0, 300.0))); }
    }
    editor.desk.shown = at;
}

/// The same boxes again, with the wires between them.
fn copy(sheet: &mut Sheet, picked: &mut Vec<u32>) {
    let mut new: HashMap<u32, u32> = default();
    for id in picked.iter() {
        let Some(mut n) = sheet.node(*id).cloned() else { continue };
        let next = sheet.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        new.insert(*id, next);
        n.id = next;
        n.at += Vec2::splat(26.0);
        sheet.nodes.push(n);
    }
    let wires: Vec<Wire> = sheet.wires.iter().filter_map(|w| Some(Wire { from: *new.get(&w.from)?, to: *new.get(&w.to)?, ..*w })).collect();
    sheet.wires.extend(wires);
    *picked = picked.iter().filter_map(|id| new.get(id).copied()).collect();
}

/// Whether to remove it.
fn draw_node(desk: &mut Desk, sheet: &mut Sheet, of: Of, id: u32, ui: &mut egui::Ui, names: &Names, edit: bool, now: bool) -> bool {
    let specs = of.specs();
    let Some(node) = sheet.node(id).cloned() else { return false };
    let (area, mut remove) = (rect(&node, specs), false);
    let spec = sheet::find(specs, &node.kind);
    let body = ui.interact(area, ui.id().with(("box", id)), Sense::click_and_drag());
    if edit {
        let shift = ui.input(|i| i.modifiers.shift);
        if body.clicked() { if shift { if desk.picked.contains(&id) { desk.picked.retain(|p| *p != id); } else { desk.picked.push(id); } } else { desk.picked = vec![id]; } }
        if body.drag_started() && !desk.picked.contains(&id) { desk.picked = vec![id]; }
        if body.dragged() && desk.wire.is_none() { let d = body.drag_delta(); for n in sheet.nodes.iter_mut().filter(|n| desk.picked.contains(&n.id)) { n.at += Vec2::new(d.x, d.y); } }
        body.context_menu(|ui| {
            if of == Of::Script {
                if ui.button(if names.stops.contains(&id) { "No longer stop here" } else { "Stop here while playing" }).clicked() { desk.stop = Some(id); ui.close(); }
                if node.kind == boxes::OWN { if ui.button("Show what it is made of").clicked() { desk.enter = Some(node.get(specs, "Box").into()); ui.close(); } }
                if ui.button("Make one box of these").on_hover_text("Shift+click chooses several. The new box can be used in every script").clicked() { if !desk.picked.contains(&id) { desk.picked = vec![id]; } desk.gather = true; ui.close(); }
                ui.separator();
            }
            if ui.button("Copy (Ctrl+D)").clicked() { desk.picked = vec![id]; desk.key = Some(Key::Copy); ui.close(); }
            if ui.button("Take off all wires").clicked() { sheet.wires.retain(|w| w.from != id && w.to != id); ui.close(); }
            if ui.button("Remove (Del)").clicked() { remove = true; ui.close(); }
        });
    }
    if !edit && of == Of::Script { body.context_menu(|ui| if ui.button(if names.stops.contains(&id) { "No longer stop here" } else { "Stop here" }).clicked() { desk.stop = Some(id); ui.close(); }); }
    if edit && node.kind == boxes::OWN && body.double_clicked() { desk.enter = Some(node.get(specs, "Box").into()); }
    let picked = desk.picked.contains(&id);
    ui.painter().rect_filled(area, CornerRadius::same(5), Color32::from_rgb(44, 46, 51));
    let head = Rect::from_min_size(area.min, vec2(WIDE, HEAD));
    ui.painter().rect_filled(head, CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, color_of(&node, specs));
    ui.painter().text(head.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, Some(node.get(specs, "Box")).filter(|n| node.kind == boxes::OWN && !n.is_empty()).unwrap_or(&node.kind), FontId::proportional(13.5), Color32::WHITE);
    if names.stops.contains(&id) { ui.painter().circle(head.right_center() - vec2(12.0, 0.0), 6.0, Color32::from_rgb(230, 60, 50), Stroke::new(1.5, Color32::WHITE)); }
    if let Some((_, left)) = names.waits.iter().find(|w| w.0 == id) { ui.painter().text(head.right_center() - vec2(24.0, 0.0), Align2::RIGHT_CENTER, format!("{left:.1} s"), FontId::proportional(12.0), Color32::from_rgb(255, 240, 170)); }
    let (wide, edge) = if names.stopped == Some(id) { (4.0, Color32::from_rgb(255, 90, 70)) } else if now { (3.0, Color32::from_rgb(255, 225, 110)) } else if picked { (2.0, Color32::from_rgb(255, 190, 90)) } else { (1.0, Color32::from_rgb(20, 21, 23)) };
    ui.painter().rect_stroke(area, CornerRadius::same(5), Stroke::new(wide, edge), StrokeKind::Outside);
    let Some(spec) = spec else { return remove };
    if !spec.help.is_empty() { ui.interact(head, ui.id().with(("head", id)), Sense::hover()).on_hover_text(spec.help); }

    let (inputs, outputs) = ports(&node, specs);
    let small = FontId::proportional(11.5);
    let dot = |ui: &egui::Ui, at: Pos2, on: bool, color: Color32| { ui.painter().circle(at, 5.0, if on { color } else { Color32::from_rgb(30, 31, 34) }, Stroke::new(1.5, color)); };
    for i in 0..inputs as u32 {
        let at = input_at(&node, i);
        ui.painter().text(at + vec2(11.0, 0.0), Align2::LEFT_CENTER, spec.inputs[i as usize], small.clone(), Color32::from_gray(190));
        let port = ui.interact(Rect::from_center_size(at, vec2(18.0, 18.0)), ui.id().with(("in", id, i)), Sense::click_and_drag());
        let last = sheet.before(id, i).last();
        // Pulling at a connected input takes the newest wire off.
        if edit && port.drag_started() && let Some(w) = last { sheet.wires.retain(|o| *o != w); desk.wire = Some((w.from, w.out)); }
        dot(ui, at, last.is_some(), if port.hovered() { Color32::WHITE } else { Color32::from_gray(190) });
    }
    for i in 0..outputs as u32 {
        let at = output_at(&node, i);
        ui.painter().text(at - vec2(11.0, 0.0), Align2::RIGHT_CENTER, spec.outputs[i as usize], small.clone(), Color32::from_gray(190));
        let port = ui.interact(Rect::from_center_size(at, vec2(20.0, 20.0)), ui.id().with(("out", id, i)), Sense::click_and_drag()).on_hover_text("Drag to another box, or let go over nothing for a new one");
        if edit && port.drag_started() { desk.wire = Some((id, i)); }
        dot(ui, at, sheet.after(id, i).next().is_some(), if port.hovered() { Color32::WHITE } else { color_of(&node, specs).gamma_multiply(1.6) });
    }
    let top = HEAD + inputs.max(outputs) as f32 * ROW + 5.0;
    for (i, field) in spec.fields.iter().enumerate() {
        let line = Rect::from_min_size(area.min + vec2(10.0, top + i as f32 * FIELD), vec2(WIDE - 18.0, FIELD - 2.0));
        let mut value = node.values.get(i).cloned().unwrap_or(field.start.into());
        let old = value.clone();
        ui.scope_builder(UiBuilder::new().id_salt((id, "field", i)).max_rect(line).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add(egui::Label::new(egui::RichText::new(field.name).size(12.0)).selectable(false));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // What a rule or a sum comes to now.
                if let Some(v) = &names.values {
                    match field.edit {
                        Edit::Rule if !value.trim().is_empty() => { let yes = v.holds(&value); ui.colored_label(if yes { Color32::from_rgb(130, 220, 120) } else { Color32::from_rgb(255, 130, 110) }, if yes { "yes" } else { "no" }); }
                        Edit::Number { .. } if value.trim().parse::<f32>().is_err() => if let Some(n) = sheet::maths(&value, v, 0.5) { ui.colored_label(Color32::from_rgb(255, 225, 110), format!("= {}", (n * 100.0).round() / 100.0)); },
                        Edit::Count => { let t = v.text(&value); ui.colored_label(Color32::from_rgb(255, 225, 110), if t.is_empty() { "0" } else { t }); }
                        _ => {}
                    }
                }
                if !edit { ui.disable(); }
                fill(ui, field, &mut value, names, of)
            });
        });
        if value != old { sheet.set(specs, id, field.name, &value); }
    }
    remove
}

/// The widget that suits a field.
fn fill(ui: &mut egui::Ui, field: &sheet::Field, v: &mut String, names: &Names, of: Of) {
    let room = ui.available_width();
    match field.edit {
        Edit::Number { min, max } => match v.trim().parse::<f32>() {
            Ok(mut n) => {
                if ui.add(egui::DragValue::new(&mut n).speed(((max - min) / 300.0).clamp(0.005, 1.0)).max_decimals(2)).on_hover_text(format!("Mostly from {min} to {max}")).changed() { *v = format!("{n}"); }
                if of == Of::Script && ui.add(egui::Button::new(egui::RichText::new("ƒ").size(11.0)).small().frame(false)).on_hover_text("Write a sum with the numbers of the game: coins * 2").clicked() { *v = "coins".into(); }
            }
            Err(_) => { if ui.add(egui::Button::new(egui::RichText::new("×").size(11.0)).small().frame(false)).on_hover_text("A plain number again").clicked() { *v = field.start.into(); } ui.add(egui::TextEdit::singleline(v).desired_width(room - 18.0)).on_hover_text("Numbers of the game, + - * / ( ) and random"); }
        },
        Edit::Text => { ui.add(egui::TextEdit::singleline(v).desired_width(room)); }
        Edit::Rule => { ui.add(egui::TextEdit::singleline(v).desired_width(room).hint_text("coins >= 10")); }
        Edit::Signal => list(ui, v, room, "name", &names.signals),
        Edit::Count => list(ui, v, room, "name", &names.numbers),
        Edit::Flag => { let mut on = v == "yes"; if ui.checkbox(&mut on, "").changed() { *v = if on { "yes" } else { "no" }.into(); } }
        Edit::Color => { let mut c = Srgba::hex(&*v).map_or(Color::WHITE, Color::Srgba); if widgets::color(ui, "", &mut c) { *v = c.to_srgba().to_hex(); } }
        Edit::Choice(all) => { egui::ComboBox::from_id_salt("choice").width(room - 8.0).truncate().selected_text(v.as_str()).show_ui(ui, |ui| for a in all { ui.selectable_value(v, a.to_string(), *a); }); }
        Edit::Object | Edit::Path => {
            let mut all: Vec<String> = if of == Of::Script { ["player", "who caused it"].map(String::from).to_vec() } else { vec![] };
            all.extend(names.objects.iter().cloned());
            choose(ui, v, room, if field.name == "From" || field.name == "To" && field.start == "player" { "none" } else { "itself" }, &all);
        }
        Edit::Model => choose(ui, v, room, "none", &names.models), Edit::Prefab => choose(ui, v, room, "none", &names.prefabs), Edit::Picture if of == Of::Talk => { let all: Vec<String> = names.pictures.iter().cloned().chain(names.items.iter().map(|i| format!("item:{i}"))).collect(); choose(ui, v, room, "that of the talk", &all); } Edit::Picture => choose(ui, v, room, "none", &names.pictures), Edit::Sound => choose(ui, v, room, "none", &names.sounds),
        Edit::Material => choose(ui, v, room, "none", &names.materials), Edit::Screen => choose(ui, v, room, "none", &names.screens), Edit::Level => choose(ui, v, room, "none", &names.levels),
        Edit::Clip => if names.clips.is_empty() { ui.add(egui::TextEdit::singleline(v).desired_width(room)); } else { choose(ui, v, room, "none", &names.clips) },
        Edit::Bone => if names.bones.is_empty() { ui.add(egui::TextEdit::singleline(v).desired_width(room)); } else { choose(ui, v, room, "none", &names.bones) },
        Edit::Item => choose(ui, v, room, "none", &names.items), Edit::Quest => choose(ui, v, room, "none", &names.quests),
        Edit::Button => choose(ui, v, room, "none", &names.buttons),
        Edit::Own => choose(ui, v, room, "none", &names.own),
    }
}
/// One of a list, with a field to search in it when it is long.
pub fn choose(ui: &mut egui::Ui, v: &mut String, wide: f32, none: &str, all: &[String]) {
    let short = |s: &str| s.rsplit('/').next().unwrap_or(s).to_string();
    let lost = ui.is_enabled() && !v.is_empty() && !all.contains(v);
    let text = egui::RichText::new(if v.is_empty() { none.to_string() } else { short(v) });
    let r = egui::ComboBox::from_id_salt("choose").width((wide - 8.0).max(40.0)).truncate().selected_text(if lost { text.color(Color32::from_rgb(255, 130, 110)) } else { text }).show_ui(ui, |ui| {
        let id = ui.id().with("find");
        let mut find: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        if all.len() > 12 { ui.add(egui::TextEdit::singleline(&mut find).hint_text("Search").desired_width(150.0)); ui.data_mut(|d| d.insert_temp(id, find.clone())); }
        let find = find.to_lowercase();
        if find.is_empty() { ui.selectable_value(v, String::new(), none); }
        for a in all.iter().filter(|a| a.to_lowercase().contains(&find)) { ui.selectable_value(v, a.clone(), short(a)); }
    });
    if lost { r.response.on_hover_text(format!("There is no '{v}'")); }
}
/// Free text with known names beside it.
pub fn list(ui: &mut egui::Ui, v: &mut String, wide: f32, hint: &str, all: &[String]) {
    if !all.is_empty() { ui.menu_button("⏷", |ui| { egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| for n in all { if ui.button(n).clicked() { *v = n.clone(); ui.close(); } }); }); }
    ui.add(egui::TextEdit::singleline(v).desired_width(wide - if all.is_empty() { 0.0 } else { 26.0 }).hint_text(hint));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_keep_the_wires_between_them() {
        let mut s = Sheet::default();
        let ids: Vec<u32> = ["Game begins", "Wait", "Words"].iter().map(|k| s.add(script::SPECS, k, Vec2::ZERO)).collect();
        s.join(ids[0], 0, ids[1], 0);
        s.join(ids[1], 0, ids[2], 0);
        let mut picked = ids[1..].to_vec();
        copy(&mut s, &mut picked);
        assert_eq!((s.nodes.len(), s.wires.len()), (5, 3));
        assert_eq!(s.after(picked[0], 0).next().unwrap().to, picked[1]);
    }
    #[test]
    fn every_box_has_a_place_for_its_ports_and_fields() {
        for of in [Of::Script, Of::Pattern, Of::Animator, Of::Talk] {
            for spec in of.specs() {
                assert!(of.groups().contains(&spec.group), "{}", spec.name);
                let mut s = Sheet::default();
                let id = s.add(of.specs(), spec.name, Vec2::ZERO);
                let n = s.node(id).unwrap();
                let (i, o) = ports(n, of.specs());
                assert!(i <= spec.inputs.len() && o <= spec.outputs.len());
                assert!(height(n, of.specs()) >= HEAD + i.max(o) as f32 * ROW + spec.fields.len() as f32 * FIELD);
            }
        }
    }
}
