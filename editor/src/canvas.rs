//! The node editor for materials.
use crate::{Editor, assets, stage::{Sample, Stage, Thing}, starters};
use bevy::prelude::*;
use bevy_egui::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, epaint::CubicBezierShape, pos2, vec2};
use stillwood::graph::{Edit, Graph, Looks, Node, SPECS, SURFACE, Through, Wire, spec};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key { Undo, Redo, Delete }

/// The desk with the open material.
#[derive(Default)]
pub struct Canvas {
    pub open: Option<String>,
    view: Option<Rect>,
    /// A wire being drawn, from this node.
    wire: Option<u32>,
    picked: Option<u32>,
    past: Vec<Graph>,
    future: Vec<Graph>,
    now: Option<Graph>,
    sample: Sample,
    /// The cursor is over the desk, so keys belong to it.
    pub over: bool,
    pub key: Option<Key>,
    /// Where the menu for new nodes was opened.
    menu: Pos2,
    search: String,
}
impl Canvas {
    pub fn show(&mut self, name: &str) { *self = Self { open: Some(name.into()), sample: self.sample, ..Self::default() }; }
}

const WIDE: f32 = 178.0;
const HEAD: f32 = 24.0;
const ROW: f32 = 22.0;
const PICTURE: f32 = 100.0;

fn rows(node: &Node) -> usize { spec(&node.kind).map_or(0, |s| s.inputs.len()) }
pub fn height(node: &Node) -> f32 { HEAD + rows(node) as f32 * ROW + if spec(&node.kind).is_some_and(|s| s.picture()) { ROW + PICTURE + 6.0 } else { 0.0 } + 6.0 }
fn rect(node: &Node) -> Rect { Rect::from_min_size(pos2(node.at.0, node.at.1), vec2(WIDE, height(node))) }
fn input_at(node: &Node, i: usize) -> Pos2 { pos2(node.at.0, node.at.1 + HEAD + (i as f32 + 0.5) * ROW + 2.0) }
fn output_at(node: &Node) -> Pos2 { pos2(node.at.0 + WIDE, node.at.1 + HEAD * 0.5) }

fn tint(kind: &str) -> Color32 {
    match spec(kind).map_or("", |s| s.group) {
        "Input" => Color32::from_rgb(168, 74, 88), "Picture" => Color32::from_rgb(158, 102, 46), "Pattern" => Color32::from_rgb(60, 128, 92),
        "Color" => Color32::from_rgb(142, 126, 42), "Maths" => Color32::from_rgb(58, 104, 158), "Place" => Color32::from_rgb(108, 82, 158), _ => Color32::from_rgb(78, 84, 94),
    }
}

fn curve(ui: &egui::Ui, a: Pos2, b: Pos2, color: Color32, wide: f32) {
    let bend = ((b.x - a.x).abs() * 0.5).clamp(24.0, 120.0);
    ui.painter().add(CubicBezierShape::from_points_stroke([a, a + vec2(bend, 0.0), b - vec2(bend, 0.0), b], false, Color32::TRANSPARENT, Stroke::new(wide, color)));
}

/// Every kind of node by group. Returns the chosen one.
fn node_menu(ui: &mut egui::Ui, search: &mut String) -> Option<&'static str> {
    let mut out = None;
    ui.set_min_width(170.0);
    let field = ui.add(egui::TextEdit::singleline(search).hint_text("Search"));
    if !field.lost_focus() && ui.memory(|m| m.focused().is_none()) { field.request_focus(); }
    let find = search.to_lowercase();
    let mut item = |ui: &mut egui::Ui, s: &'static stillwood::graph::Spec| {
        let b = ui.button(s.name);
        let b = if s.help.is_empty() { b } else { b.on_hover_text(s.help) };
        if b.clicked() { out = Some(s.name); ui.close(); }
    };
    if find.is_empty() {
        for group in ["Input", "Picture", "Pattern", "Color", "Maths", "Place"] { ui.menu_button(group, |ui| for s in SPECS.iter().filter(|s| s.group == group) { item(ui, s); }); }
    } else {
        let found: Vec<_> = SPECS.iter().filter(|s| s.name != SURFACE && (s.name.to_lowercase().contains(&find) || s.help.to_lowercase().contains(&find))).collect();
        let first = found.first().map(|s| s.name);
        for s in found { item(ui, s); }
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && first.is_some() { out = first; ui.close(); }
    }
    if out.is_some() { search.clear(); }
    out
}

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(name) = editor.canvas.open.clone() else { return };
    let Some(entry) = world.resource::<Looks>().0.get(&name) else { editor.canvas.open = None; return };
    let (mut graph, error, unsaved) = (entry.graph.clone(), entry.error.clone(), entry.unsaved());
    let before = graph.clone();
    let canvas = &mut editor.canvas;
    if canvas.now.is_none() { canvas.now = Some(graph.clone()); }
    let mut key = canvas.key.take();
    let mut close = false;

    ui.horizontal(|ui| {
        ui.strong(format!("Material: {name}{}", if unsaved { "*" } else { "" }));
        ui.menu_button("+ Node", |ui| if let Some(kind) = node_menu(ui, &mut canvas.search) {
            let at = canvas.view.map_or_else(|| graph.nodes.values().map(rect).reduce(|a, b| a.union(b)).map_or(Pos2::ZERO, |r| r.center_bottom() + vec2(0.0, 20.0)), |v| v.center());
            canvas.picked = Some(graph.add(Node::new(kind, (at.x - WIDE * 0.5, at.y))));
        });
        if ui.add_enabled(!canvas.past.is_empty(), egui::Button::new("Undo")).clicked() { key = Some(Key::Undo); }
        if ui.add_enabled(!canvas.future.is_empty(), egui::Button::new("Redo")).clicked() { key = Some(Key::Redo); }
        if ui.button("Tidy up").on_hover_text("Put the nodes in order").clicked() { graph.arrange(height); canvas.view = None; }
        if ui.button("Show all").clicked() { canvas.view = None; }
        ui.separator();
        for (kind, text, tip) in [(Through::Solid, "Solid", "Hides what is behind"), (Through::Glass, "See-through", "Opacity decides how much of what is behind shows"), (Through::Light, "Light", "Adds its glow to what is behind")] {
            if ui.selectable_label(graph.through == kind, text).on_hover_text(tip).clicked() { graph.through = kind; }
        }
        ui.checkbox(&mut graph.two_sided, "Both sides").on_hover_text("Also seen from behind, for leaves and cloth");
        if let Some(e) = &error { ui.colored_label(Color32::from_rgb(255, 120, 100), e); }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Close").clicked() { close = true; }
            if ui.add_enabled(editor.chosen.is_some(), egui::Button::new("Put on the chosen object")).clicked() { editor.commands.push(crate::Command::Cover(name.clone())); }
        });
    });

    egui::Panel::left("preview").resizable(false).exact_size(236.0).show(ui, |ui| {
        ui.add_space(4.0);
        let mut stage = world.resource_mut::<Stage>();
        stage.want = Some((name.clone(), canvas.sample));
        if let Some((id, _)) = &stage.large {
            let side = ui.available_width().min((ui.available_height() - 30.0).max(60.0));
            let r = ui.add(egui::Image::new(egui::load::SizedTexture::new(*id, vec2(side, side))).corner_radius(4).sense(Sense::drag())).on_hover_text("Drag to turn");
            let d = r.drag_delta() * 0.01;
            if d != egui::Vec2::ZERO { stage.turn = Vec2::new(stage.turn.x - d.x, (stage.turn.y + d.y).clamp(-1.4, 1.4)); }
        }
        ui.horizontal(|ui| for (s, text) in [(Sample::Ball, "Ball"), (Sample::Box, "Box"), (Sample::Sheet, "Sheet")] { ui.selectable_value(&mut canvas.sample, s, text); });
    });

    // Around all nodes at first.
    let all = graph.nodes.values().map(rect).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO).expand(30.0);
    let mut view = canvas.view.unwrap_or(all);
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, Color32::from_rgb(24, 25, 28));
    let pictures = assets::pictures(world, ui);
    let done = egui::Scene::new().zoom_range(0.25..=1.4).max_inner_size([1e5, 1e5]).show(ui, &mut view, |ui| {
        let local = ui.ctx().layer_transform_from_global(ui.layer_id());
        let cursor = ui.ctx().pointer_latest_pos().map(|p| local.map_or(p, |t| t * p));
        // Wires lie below the nodes.
        for w in &graph.wires { curve(ui, output_at(&graph.nodes[&w.from]), input_at(&graph.nodes[&w.to], w.input), tint(&graph.nodes[&w.from].kind).gamma_multiply(1.6), 2.5); }
        let ids: Vec<u32> = graph.nodes.keys().copied().collect();
        for id in ids { if draw_node(world, canvas, &mut graph, id, ui, &pictures) { graph.remove(id); } }

        if let Some(from) = canvas.wire {
            let target = cursor.and_then(|c| graph.nodes.iter().filter(|(n, k)| **n != from && rows(k) > 0 && rect(k).expand2(vec2(14.0, 0.0)).contains(c))
                .map(|(n, k)| (*n, (((c.y - k.at.1 - HEAD - 2.0) / ROW).floor().max(0.0) as usize).min(rows(k) - 1))).last());
            if let (Some(c), Some(k)) = (cursor, graph.nodes.get(&from)) { curve(ui, output_at(k), target.map_or(c, |(n, i)| input_at(&graph.nodes[&n], i)), Color32::from_rgb(255, 210, 110), 2.5); }
            if !ui.input(|i| i.pointer.primary_down()) {
                if let Some((to, input)) = target && !graph.connect(Wire { from, to, input }) { editor.message = Some(("That would run in a circle".into(), 4.0)); }
                canvas.wire = None;
            }
            ui.ctx().request_repaint();
        }
    });
    let desk = done.response;
    if desk.clicked() { canvas.picked = None; }
    // Fits itself until it is first touched, as the panel may still be growing.
    let changed_view = desk.changed() || canvas.view.is_none() && canvas.over && ui.input(|i| i.pointer.any_down());
    if changed_view { canvas.view = Some(view); }
    if desk.secondary_clicked() && let Some(p) = desk.interact_pointer_pos() { canvas.menu = p; }
    desk.context_menu(|ui| if let Some(kind) = node_menu(ui, &mut canvas.search) { canvas.picked = Some(graph.add(Node::new(kind, (canvas.menu.x, canvas.menu.y)))); });
    let global = ui.ctx().pointer_latest_pos();
    canvas.over = global.is_some_and(|p| area.contains(p));

    match key {
        Some(Key::Undo) => if let Some(g) = canvas.past.pop() { canvas.future.push(std::mem::replace(&mut graph, g.clone())); canvas.now = Some(g); },
        Some(Key::Redo) => if let Some(g) = canvas.future.pop() { canvas.past.push(std::mem::replace(&mut graph, g.clone())); canvas.now = Some(g); },
        Some(Key::Delete) => if let Some(id) = canvas.picked.take() { graph.remove(id); },
        None => {}
    }
    // One step for everything until the button is let go.
    if !ui.input(|i| i.pointer.any_down()) && canvas.now.as_ref() != Some(&graph) {
        canvas.past.extend(canvas.now.replace(graph.clone()));
        canvas.future.clear();
        if canvas.past.len() > 200 { canvas.past.remove(0); }
    }
    if graph != before && let Some(e) = world.resource_mut::<Looks>().0.get_mut(&name) { e.graph = graph; }
    if close { canvas.open = None; canvas.over = false; world.resource_mut::<Stage>().want = None; }
}

/// Whether to remove it.
fn draw_node(world: &mut World, canvas: &mut Canvas, graph: &mut Graph, id: u32, ui: &mut egui::Ui, pictures: &[String]) -> bool {
    let node = graph.nodes[&id].clone();
    let Some(spec) = spec(&node.kind) else { return false };
    let (area, mut remove) = (rect(&node), false);
    let body = ui.interact(area, ui.id().with(("node", id)), Sense::click_and_drag());
    if body.clicked() || body.drag_started() { canvas.picked = Some(id); }
    if body.dragged() && canvas.wire.is_none() { let d = body.drag_delta(); let n = graph.nodes.get_mut(&id).unwrap(); n.at = (n.at.0 + d.x, n.at.1 + d.y); }
    body.context_menu(|ui| {
        if ui.button("Copy").clicked() { let mut n = node.clone(); n.at = (n.at.0 + 24.0, n.at.1 + 24.0); if id != 0 { canvas.picked = Some(graph.add(n)); } ui.close(); }
        if ui.add_enabled(id != 0, egui::Button::new("Remove (Del)")).clicked() { remove = true; ui.close(); }
    });
    let picked = canvas.picked == Some(id);
    let round = CornerRadius::same(5);
    ui.painter().rect_filled(area, round, Color32::from_rgb(44, 46, 51));
    let head = Rect::from_min_size(area.min, vec2(WIDE, HEAD));
    ui.painter().rect_filled(head, CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, tint(&node.kind));
    ui.painter().text(head.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, spec.name, FontId::proportional(13.5), Color32::WHITE);
    ui.painter().rect_stroke(area, round, Stroke::new(if picked { 2.0 } else { 1.0 }, if picked { Color32::from_rgb(255, 190, 90) } else { Color32::from_rgb(20, 21, 23) }), StrokeKind::Outside);
    if !spec.help.is_empty() { ui.interact(head, ui.id().with(("head", id)), Sense::hover()).on_hover_text(spec.help); }

    let line = |i: f32| Rect::from_min_size(area.min + vec2(11.0, HEAD + 2.0 + i * ROW), vec2(WIDE - 19.0, ROW));
    for (i, input) in spec.inputs.iter().enumerate() {
        let wired = graph.wire_into(id, i).copied();
        ui.scope_builder(UiBuilder::new().id_salt((id, i)).max_rect(line(i as f32)).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.add(egui::Label::new(egui::RichText::new(input.name).size(12.0)).selectable(false));
            if wired.is_some() { return; }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let Some(v) = graph.nodes.get_mut(&id).unwrap().values.get_mut(i) else { return };
                let weak = |ui: &mut egui::Ui, t: &str| { ui.add(egui::Label::new(egui::RichText::new(t).size(11.0).weak()).selectable(false)); };
                match input.edit {
                    Edit::Number { min, max } => {
                        let mut n = v[0];
                        if ui.add(egui::DragValue::new(&mut n).speed((max - min) / 250.0).max_decimals(3)).changed() { *v = [n; 4]; }
                    }
                    Edit::Color => { let mut c = [v[0], v[1], v[2]]; if ui.color_edit_button_rgb(&mut c).changed() { *v = [c[0], c[1], c[2], 1.0]; } }
                    Edit::Vector => { ui.spacing_mut().interact_size.x = 26.0; for k in [2, 1, 0] { ui.add(egui::DragValue::new(&mut v[k]).speed(0.02).max_decimals(2)); } }
                    Edit::TexturePlace => weak(ui, "on the model"),
                    Edit::WorldPlace => weak(ui, "in the world"),
                }
            });
        });
    }
    if spec.picture() {
        let row = line(spec.inputs.len() as f32);
        ui.scope_builder(UiBuilder::new().id_salt((id, "file")).max_rect(row), |ui| {
            let file = &mut graph.nodes.get_mut(&id).unwrap().file;
            let short = file.rsplit('/').next().unwrap_or("").to_string();
            egui::ComboBox::from_id_salt((id, "picture")).width(WIDE - 24.0).truncate().selected_text(if short.is_empty() { "Choose a picture" } else { &short }).show_ui(ui, |ui| {
                if pictures.is_empty() { ui.weak("Put .png and .jpg files in assets/textures"); }
                for p in pictures { ui.selectable_value(file, p.clone(), p.rsplit('/').next().unwrap_or(p)); }
            });
        });
        let at = Rect::from_min_size(pos2(area.center().x - PICTURE * 0.5, row.max.y + 3.0), vec2(PICTURE, PICTURE));
        assets::paint(world, ui, &Thing::Picture(node.file.clone()), at);
    }

    let dot = |ui: &egui::Ui, at: Pos2, on: bool, color: Color32| { ui.painter().circle(at, 5.0, if on { color } else { Color32::from_rgb(30, 31, 34) }, Stroke::new(1.5, color)); };
    for i in 0..spec.inputs.len() {
        let (at, wired) = (input_at(&node, i), graph.wire_into(id, i).copied());
        let port = ui.interact(Rect::from_center_size(at, vec2(18.0, 18.0)), ui.id().with(("in", id, i)), Sense::click_and_drag());
        // Pulling at a connected input takes the wire off.
        if port.drag_started() && let Some(w) = wired { graph.wires.retain(|o| *o != w); canvas.wire = Some(w.from); }
        dot(ui, at, wired.is_some(), if port.hovered() { Color32::WHITE } else { Color32::from_gray(190) });
    }
    if id != 0 {
        let at = output_at(&node);
        let port = ui.interact(Rect::from_center_size(at, vec2(20.0, 20.0)), ui.id().with(("out", id)), Sense::click_and_drag()).on_hover_text("Drag to an input");
        if port.drag_started() { canvas.wire = Some(id); }
        dot(ui, at, graph.wires.iter().any(|w| w.from == id), if port.hovered() { Color32::WHITE } else { tint(&node.kind).gamma_multiply(1.6) });
    }
    remove && id != 0
}

/// Make a material and open it.
pub fn create(world: &mut World, editor_name: &str, graph: Graph) {
    world.resource_scope(|world, mut looks: Mut<Looks>| looks.insert(editor_name, graph, &mut world.resource_mut::<Assets<stillwood::graph::GraphMaterial>>()));
    world.resource_mut::<Editor>().canvas.show(editor_name);
}
pub fn create_from(world: &mut World, name: &str, kind: &str) { create(world, name, starters::starter(kind)); }
