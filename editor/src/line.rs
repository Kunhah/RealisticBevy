//! The desk for timelines: tracks with keys below each other, and the level as it looks at the moment under the needle.
//!
//! What is seen is only a show. Around everything that looks at the level itself, `home` puts all objects back to where
//! they stand, and `show` moves them again. So saving and undo never get to see a pose.
use crate::{Editor, desk, widgets};
use bevy::{prelude::*, time::Real};
use bevy_egui::egui::{self, Align, Align2, Color32, FontId, Layout, Rect, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2};
use stillwood::prelude::*;
use stillwood_kit::{prelude::*, timeline::{self, Again, Clock, Ease, Key, Track, What}};

#[derive(Default)]
pub struct Desk {
    pub open: Option<Entity>,
    pub time: f32,
    playing: bool,
    /// Moving an object sets keys.
    pub record: bool,
    /// See it through the camera of the timeline.
    look: bool,
    /// Every object that is shown elsewhere: where it stands by itself, and where it was put.
    posed: Vec<(Entity, Transform, Transform)>,
    eye: Option<(Entity, Transform, Transform)>,
    /// Track and key.
    pub picked: Vec<(usize, usize)>,
    /// Keys being dragged: the time under the cursor at first, and theirs.
    grab: Option<(f32, Vec<f32>)>,
    track: usize,
    /// Seconds at the left edge, and pixels for each second.
    from: f32,
    zoom: f32,
    pub over: bool,
    pub delete: bool,
    /// The game is about to run, or runs.
    pub held: bool,
}
impl Desk {
    pub fn show(&mut self, e: Entity) { if self.open != Some(e) { *self = Self { open: Some(e), posed: std::mem::take(&mut self.posed), eye: self.eye.take(), ..Self::default() }; } }
    pub fn toggle(&mut self) { self.playing = !self.playing; }
}

/// Everything back to where it stands. What the user has moved since it was shown becomes a key, or a new place.
pub fn home(world: &mut World) {
    let line = &mut world.resource_mut::<Editor>().line;
    let (posed, eye, open, record, time) = (std::mem::take(&mut line.posed), line.eye.take(), line.open, line.record, line.time);
    if let Some((c, old, put)) = eye && let Some(mut t) = world.get_mut::<Transform>(c) && *t == put { *t = old; }
    if posed.is_empty() { return; }
    let names = timeline::by_name(world);
    for (e, home, put) in posed {
        let Some(now) = world.get::<Transform>(e).copied() else { continue };
        let mut back = home;
        // Widgets for turns never give back quite the same number.
        if !now.translation.abs_diff_eq(put.translation, 1e-5) || now.rotation.angle_between(put.rotation) > 1e-3 || !now.scale.abs_diff_eq(put.scale, 1e-5) {
            if record && let Some(line) = open && let Some(mut l) = world.get::<Timeline>(line).cloned() {
                let own = world.get::<Name>(e).map(|n| n.to_string()).unwrap_or_default();
                let target = |t: &Track| timeline::target(line, t, &names) == Some(e);
                keep(&mut l, &target, if e == line { String::new() } else { own }, &home, &put, &now, time);
                world.entity_mut(line).insert(l);
            } else {
                let turn = (now.rotation * put.rotation.inverse()).normalize();
                back = Transform { translation: home.translation + now.translation - put.translation, rotation: (turn * home.rotation).normalize(), scale: home.scale * now.scale / put.scale.max(Vec3::splat(1e-6)) };
            }
        }
        *world.get_mut::<Transform>(e).unwrap() = back;
    }
}
/// Set keys for what has changed between `put` and `now`.
fn keep(line: &mut Timeline, target: &dyn Fn(&Track) -> bool, name: String, home: &Transform, put: &Transform, now: &Transform, time: f32) {
    let near = line.tracks.iter().find(|t| t.what == What::Turn && target(t)).and_then(|t| t.at(time)).map_or(Vec3::ZERO, |v| v.truncate());
    let (old, new) = (timeline::unpose(home, put, near), timeline::unpose(home, now, near));
    for (what, a, b) in [(What::Place, old.0, new.0), (What::Turn, old.1, new.1), (What::Size, old.2, new.2)] {
        if a.abs_diff_eq(b, if what == What::Turn { 0.05 } else { 1e-4 }) { continue; }
        let i = line.tracks.iter().position(|t| t.what == what && target(t)).unwrap_or_else(|| {
            let mut t = Track { target: name.clone(), what, keys: vec![] };
            // It has to come from somewhere.
            if time > 0.0 { t.put(0.0, what.rest()); }
            line.tracks.push(t);
            line.tracks.len() - 1
        });
        line.tracks[i].put(time, (b * 1000.0).round().extend(0.0) / 1000.0);
    }
}

/// Every object as it looks at the time under the needle.
pub fn show(world: &mut World) {
    if *world.resource::<State<Mode>>().get() != Mode::Edit { return; }
    let line = &world.resource::<Editor>().line;
    if line.held { return; }
    let (Some(e), time, look) = (line.open, line.time, line.look) else { return };
    let Some(l) = world.get::<Timeline>(e).cloned() else { let d = &mut world.resource_mut::<Editor>().line; *d = default(); timeline::clear(world); return };
    let names = timeline::by_name(world);
    let homes = timeline::homes(world, e, &l, &names);
    let (places, camera) = timeline::show(world, e, &l, time, &homes, &names);
    let mut posed = Vec::new();
    for (on, place) in places { if let Some(mut t) = world.get_mut::<Transform>(on) { posed.push((on, *t, place)); *t = place; } }
    // Things without a track get one when they are moved while recording.
    if world.resource::<Editor>().line.record { for on in world.resource::<Editor>().all() { if !posed.iter().any(|p| p.0 == on) && let Some(t) = world.get::<Transform>(on) { posed.push((on, *t, *t)); } } }
    let mut eye = None;
    if look && let Some(from) = camera && let Some(mut place) = world.get::<Transform>(from).copied() {
        place.scale = Vec3::ONE;
        if let Some(at) = world.get::<Viewpoint>(from).and_then(|v| names.get(&v.look_at)).and_then(|a| world.get::<Transform>(*a)) { place.look_at(at.translation, Vec3::Y); }
        if let Some(c) = crate::camera(world) {
            if world.resource::<Editor>().flat.on { place = Transform::from_translation(place.translation.with_z(world.get::<Transform>(c).unwrap().translation.z)); }
            let mut t = world.get_mut::<Transform>(c).unwrap();
            eye = Some((c, *t, place));
            *t = place;
        }
    }
    let d = &mut world.resource_mut::<Editor>().line;
    (d.posed, d.eye) = (posed, eye);
}
/// While it plays in the editor.
pub fn run(world: &mut World) {
    let dt = world.resource::<Time<Real>>().delta_secs().min(0.1);
    let line = &world.resource::<Editor>().line;
    let (Some(e), true) = (line.open, line.playing) else { return };
    let Some((length, speed, again)) = world.get::<Timeline>(e).map(|l| (l.length.max(0.01), l.speed, l.again)) else { return };
    let d = &mut world.resource_mut::<Editor>().line;
    d.time += dt * speed;
    if d.time >= length { if again == Again::Once { (d.time, d.playing) = (length, false); } else { d.time %= length; } }
}
/// The real game begins: nothing of the show may stay.
pub fn end(world: &mut World) {
    home(world);
    let d = &mut world.resource_mut::<Editor>().line;
    (d.playing, d.held) = (false, true);
    if d.open.is_some() { timeline::clear(world); }
}

const LEFT: f32 = 268.0;
const LANE: f32 = 26.0;
const TALL: f32 = 76.0;
const RULER: f32 = 22.0;
const STEP: f32 = 0.05;
const AXES: [Color32; 4] = [Color32::from_rgb(235, 95, 85), Color32::from_rgb(120, 205, 95), Color32::from_rgb(95, 150, 245), Color32::from_gray(200)];
fn snap(t: f32, free: bool) -> f32 { if free { (t * 1000.0).round() / 1000.0 } else { (t / STEP).round() * STEP } }

pub fn draw(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, edit: bool) {
    let Some(e) = editor.line.open else { return };
    let Some(mut line) = world.get::<Timeline>(e).cloned() else { editor.line.open = None; return };
    let before = line.clone();
    let title = world.get::<Name>(e).map_or("Object".to_string(), |n| n.to_string());
    let chosen = editor.chosen.filter(|c| *c != e).and_then(|c| world.get::<Name>(c)).map(|n| n.to_string());
    let objects = desk::objects(world);
    let signals = if editor.line.picked.is_empty() { vec![] } else { stillwood_kit::logic::signals(world) };
    let d = &mut editor.line;
    // While the game runs the needle shows how far it is.
    if !edit { d.time = world.get::<Clock>(e).map_or(0.0, |c| c.time); ui.ctx().request_repaint(); }
    d.picked.retain(|(t, k)| line.tracks.get(*t).is_some_and(|t| *k < t.keys.len()));
    let mut close = false;
    ui.horizontal(|ui| {
        ui.strong(format!("Timeline of {title}"));
        if ui.add_enabled(edit, egui::Button::new("⏮")).on_hover_text("To the start").clicked() { d.time = 0.0; }
        if ui.add_enabled(edit, egui::Button::new(if d.playing { "⏸" } else { "▶" })).on_hover_text("Play it here").clicked() { d.playing = !d.playing; if d.time >= line.length { d.time = 0.0; } }
        ui.label(format!("{:.2} s of", d.time));
        ui.add_enabled(edit, egui::DragValue::new(&mut line.length).speed(0.05).range(0.1..=600.0).max_decimals(2).suffix(" s"));
        let red = Color32::from_rgb(190, 50, 45);
        let b = egui::Button::new("⏺ Record").selected(d.record);
        if ui.add_enabled(edit, if d.record { b.fill(red) } else { b }).on_hover_text("Go to a time, then move, turn or size any object: that sets a key. Without this, moving an object moves its whole way").clicked() { d.record = !d.record; }
        ui.menu_button("+ Track", |ui| {
            let mut add = |ui: &mut egui::Ui, target: String, what: What, name: &str| if ui.button(name).clicked() {
                let mut t = Track { target, what, keys: vec![] };
                t.put(if what.event() { d.time } else { 0.0 }, what.rest());
                if what == What::Say { t.keys[0].text = "Hello".into(); }
                line.tracks.push(t);
                d.track = line.tracks.len() - 1;
                ui.close();
            };
            let mut one = |ui: &mut egui::Ui, target: String| for (w, name) in What::ALL.iter().filter(|w| w.0.of_object()) { add(ui, target.clone(), *w, name); };
            if let Some(c) = &chosen { ui.menu_button(format!("For {c}"), |ui| one(ui, c.clone())); } else { ui.weak("Choose another object in the level to add tracks for it"); }
            ui.menu_button(format!("For {title}"), |ui| one(ui, String::new()));
            ui.separator();
            for (w, name) in What::ALL.iter().filter(|w| !w.0.of_object()) { add(ui, String::new(), *w, name); }
        });
        if line.tracks.iter().any(|t| t.what == What::Camera) { ui.checkbox(&mut d.look, "Through its camera").on_hover_text("See the level as the timeline shows it"); }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.button("Close").clicked() { close = true; } if ui.button("Show all").clicked() { d.zoom = 0.0; } });
    });
    // The picked key.
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        let Some(&(t, k)) = d.picked.first() else {
            ui.weak(if line.tracks.is_empty() { "Press Record, go to a time and move something. Or add a track" } else { "Double-click in a track sets a key. Drag keys to another time, Shift chooses several, Del removes them" });
            return;
        };
        let (what, several) = (line.tracks[t].what, d.picked.len());
        let key = &mut line.tracks[t].keys[k];
        let was = key.clone();
        if several > 1 { ui.label(format!("{several} keys")); }
        ui.add(egui::DragValue::new(&mut key.time).speed(0.02).range(0.0..=600.0).max_decimals(2).suffix(" s"));
        value(ui, what, key, &signals);
        if !what.event() {
            egui::ComboBox::from_id_salt("ease").selected_text(Ease::ALL.iter().find(|x| x.0 == key.ease).map_or("", |x| x.1)).show_ui(ui, |ui| for (x, name) in Ease::ALL { ui.selectable_value(&mut key.ease, x, name); }).response.on_hover_text("The way to the next key");
            let ease = key.ease;
            if ease != was.ease { for (t, k) in &d.picked { line.tracks[*t].keys[*k].ease = ease; } }
        }
        if ui.button("Copy to the needle").on_hover_text("The same key again at the time of the needle").clicked() { for (t, k) in d.picked.clone() { let key = line.tracks[t].keys[k].clone(); let i = line.tracks[t].put(d.time, key.value); (line.tracks[t].keys[i].text, line.tracks[t].keys[i].ease) = (key.text, key.ease); } d.picked.clear(); }
        if ui.button("Remove").clicked() { d.delete = true; }
    });
    ui.separator();

    let area = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(area);
    let lanes = Rect::from_min_max(pos2(area.min.x + LEFT, area.min.y), area.max);
    // All of it until the first zoom.
    if d.zoom <= 0.0 { d.from = -0.1; }
    let zoom = if d.zoom <= 0.0 { (lanes.width() - 30.0) / (line.length * 1.04 + 0.1) } else { d.zoom };
    let from = d.from;
    let x_of = move |t: f32| lanes.min.x + (t - from) * zoom;
    let time_at = move |x: f32| (x - lanes.min.x) / zoom + from;
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(area, 0.0, Color32::from_rgb(28, 29, 32));
    painter.rect_filled(Rect::from_min_max(pos2(x_of(0.0).max(lanes.min.x), lanes.min.y), pos2(x_of(line.length).min(lanes.max.x), lanes.max.y)), 0.0, Color32::from_rgb(36, 38, 42));
    let ruler = Rect::from_min_size(lanes.min, vec2(lanes.width(), RULER));
    let gap = [0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|g| g * zoom > 46.0).unwrap_or(120.0);
    let mut t = (from / gap).floor() * gap;
    while x_of(t) < lanes.max.x {
        if t > -1e-4 && x_of(t) >= lanes.min.x {
            painter.vline(x_of(t), lanes.y_range(), Stroke::new(1.0, Color32::from_white_alpha(12)));
            painter.text(pos2(x_of(t) + 3.0, ruler.center().y), Align2::LEFT_CENTER, format!("{}", (t * 100.0).round() / 100.0), FontId::proportional(10.5), Color32::from_gray(150));
        }
        t += gap;
    }
    let (pointer, free, shift) = ui.input(|i| (i.pointer.latest_pos(), i.modifiers.command, i.modifiers.shift));
    let back = ui.interact(lanes, ui.id().with("lanes"), Sense::click_and_drag());
    let head = ui.interact(ruler, ui.id().with("ruler"), Sense::click_and_drag());
    if edit && (head.dragged() || head.clicked()) && let Some(p) = head.interact_pointer_pos() { d.time = snap(time_at(p.x), free).clamp(0.0, line.length); d.playing = false; }
    d.over = pointer.is_some_and(|p| area.contains(p));
    if pointer.is_some_and(|p| lanes.contains(p)) {
        let (wheel, pan) = ui.input(|i| (i.smooth_scroll_delta().y, i.pointer.middle_down().then(|| i.pointer.delta().x).unwrap_or(0.0)));
        if wheel != 0.0 && !shift { let at = time_at(pointer.unwrap().x); let new = (zoom * (wheel * 0.004).exp()).clamp(3.0, 2000.0); d.from = (at - (pointer.unwrap().x - lanes.min.x) / new).max(-0.1); d.zoom = new; }
        if pan != 0.0 { d.zoom = zoom; d.from = (d.from - pan / zoom).max(-0.1); }
    }

    let (mut gone, mut pressed, mut add) = (None, None, None);
    let mut y = area.min.y + RULER;
    let many = line.tracks.len();
    // Too many for the panel: the wheel over the names scrolls.
    let whole = many as f32 * LANE + if many > 0 { TALL - LANE } else { 0.0 };
    let id = ui.id().with("scrolled");
    let mut down: f32 = ui.data(|m| m.get_temp(id)).unwrap_or(0.0);
    if pointer.is_some_and(|p| area.contains(p) && p.x < lanes.min.x) { down += -ui.input(|i| i.smooth_scroll_delta().y); }
    down = down.clamp(0.0, (whole - area.height() + RULER).max(0.0));
    ui.data_mut(|m| m.insert_temp(id, down));
    y -= down;
    let clip = Rect::from_min_max(pos2(area.min.x, area.min.y + RULER), area.max);
    let painter = ui.painter().with_clip_rect(clip);
    for i in 0..many {
        let tall = if d.track == i { TALL } else { LANE };
        let row = Rect::from_min_size(pos2(area.min.x, y), vec2(area.width(), tall));
        y += tall;
        if row.max.y < clip.min.y || row.min.y > clip.max.y { continue; }
        let lane = Rect::from_min_max(pos2(lanes.min.x, row.min.y), row.max);
        let track = &mut line.tracks[i];
        if d.track == i { painter.rect_filled(row, 0.0, Color32::from_white_alpha(9)); }
        painter.hline(row.x_range(), row.max.y, Stroke::new(1.0, Color32::from_black_alpha(120)));
        let mut left = ui.new_child(UiBuilder::new().id_salt(("track", i)).max_rect(Rect::from_min_size(row.min + vec2(4.0, 1.0), vec2(LEFT - 10.0, LANE - 2.0))).layout(Layout::left_to_right(Align::Center)));
        left.set_clip_rect(clip);
        if !edit { left.disable(); }
        if track.what.of_object() {
            left.push_id("target", |ui| desk::choose(ui, &mut track.target, 124.0, &title, &objects));
        }
        let name = What::ALL.iter().find(|w| w.0 == track.what).map_or("", |w| w.1);
        if left.add(egui::Button::new(name).selected(d.track == i).frame(false)).clicked() { d.track = i; }
        left.with_layout(Layout::right_to_left(Align::Center), |ui| if ui.small_button("×").on_hover_text("Remove this track").clicked() { gone = Some(i); });
        let clipped = ui.painter().with_clip_rect(lane.intersect(clip));
        // The curve, higher values higher up.
        if d.track == i && !track.what.event() && track.keys.len() > 1 {
            let count = track.what.count();
            let all = || track.keys.iter().flat_map(|k| k.value.to_array().into_iter().take(count));
            let (low, high) = (all().fold(f32::MAX, f32::min), all().fold(f32::MIN, f32::max));
            let (low, high) = if high - low < 1e-3 { (low - 1.0, high + 1.0) } else { let r = (high - low) * 0.12; (low - r, high + r) };
            for c in 0..count {
                let points: Vec<egui::Pos2> = (0..=(lane.width() / 4.0) as i32).map(|k| lane.min.x + k as f32 * 4.0).map(|x| pos2(x, lane.max.y - (timeline::curve(&track.keys, time_at(x)).map_or(0.0, |v| v[c]) - low) / (high - low) * lane.height())).collect();
                clipped.add(egui::Shape::line(points, Stroke::new(1.5, AXES[if count == 1 { 3 } else { c }].gamma_multiply(0.75))));
            }
        } else if track.keys.len() > 1 && !track.what.event() {
            clipped.hline(x_of(track.keys[0].time)..=x_of(track.keys.last().unwrap().time), lane.center().y, Stroke::new(2.0, Color32::from_gray(80)));
        }
        for (k, key) in track.keys.iter().enumerate() {
            let at = pos2(x_of(key.time), lane.center().y);
            let on = d.picked.contains(&(i, k));
            let near = edit && pointer.is_some_and(|p| p.distance(at) < 8.0 && lanes.contains(p));
            let fill = if on { Color32::from_rgb(255, 190, 90) } else if track.what == What::Color { let c = Color::srgb(key.value.x, key.value.y, key.value.z).to_srgba().to_u8_array(); Color32::from_rgb(c[0], c[1], c[2]) } else if near { Color32::WHITE } else { Color32::from_gray(190) };
            let r = if near { 7.0 } else { 6.0 };
            clipped.add(egui::Shape::convex_polygon(vec![at - vec2(0.0, r), at + vec2(r, 0.0), at + vec2(0.0, r), at - vec2(r, 0.0)], fill, Stroke::new(1.0, Color32::BLACK)));
            if track.what.event() { clipped.text(at + vec2(10.0, 0.0), Align2::LEFT_CENTER, &key.text, FontId::proportional(11.0), Color32::from_gray(170)); }
            if near && ui.input(|n| n.pointer.primary_pressed()) { pressed = Some((i, k)); }
        }
        if edit && let Some(p) = pointer && lane.intersect(clip).contains(p) {
            if back.clicked() && pressed.is_none() { d.track = i; }
            if back.double_clicked() && !track.keys.iter().any(|k| (x_of(k.time) - p.x).abs() < 8.0) { add = Some((i, snap(time_at(p.x), free).max(0.0))); }
        }
    }
    if many == 0 { painter.text(lanes.center(), Align2::CENTER_CENTER, "No tracks yet", FontId::proportional(13.0), Color32::from_gray(110)); }

    if let Some((i, k)) = pressed {
        let one = (i, k);
        d.track = i;
        if shift { if d.picked.contains(&one) { d.picked.retain(|p| *p != one); } else { d.picked.insert(0, one); } } else if !d.picked.contains(&one) { d.picked = vec![one]; }
        if let Some(p) = pointer { d.grab = Some((time_at(p.x), d.picked.iter().map(|(t, k)| line.tracks[*t].keys[*k].time).collect())); }
    } else if back.clicked() && pointer.is_some_and(|p| !ruler.contains(p)) && d.grab.is_none() && !back.double_clicked() { d.picked.clear(); }
    if let Some((start, times)) = d.grab.clone() {
        if ui.input(|i| i.pointer.primary_down()) && times.len() == d.picked.len() {
            if let Some(p) = pointer && ui.input(|i| i.pointer.is_decidedly_dragging()) {
                for ((t, k), old) in d.picked.iter().zip(&times) { line.tracks[*t].keys[*k].time = snap(old + time_at(p.x) - start, free).max(0.0); }
                order(&mut line, &mut d.picked);
            }
        } else { d.grab = None; }
    }
    if let Some((i, time)) = add {
        let t = &mut line.tracks[i];
        let k = t.put(time, t.at(time).unwrap_or(t.what.rest()));
        if t.what == What::Say { t.keys[k].text = "Hello".into(); }
        d.picked = vec![(i, k)];
        d.time = time.min(line.length);
    }
    if std::mem::take(&mut d.delete) {
        let mut list = std::mem::take(&mut d.picked);
        list.sort_by(|a, b| b.cmp(a));
        for (t, k) in list { line.tracks[t].keys.remove(k); }
    }
    if let Some(i) = gone { line.tracks.remove(i); d.picked.clear(); }
    // A key that was given another time in its field.
    if d.grab.is_none() { order(&mut line, &mut d.picked); }
    // The needle.
    let x = x_of(d.time);
    if x >= lanes.min.x {
        let c = if d.record { Color32::from_rgb(255, 90, 80) } else { Color32::from_rgb(255, 190, 90) };
        let painter = ui.painter().with_clip_rect(area);
        painter.vline(x, lanes.y_range(), Stroke::new(1.5, c));
        painter.rect(Rect::from_center_size(pos2(x, ruler.center().y), vec2(9.0, RULER - 6.0)), 2.0, c, Stroke::NONE, StrokeKind::Inside);
    }
    if d.playing { ui.ctx().request_repaint(); }
    d.time = d.time.clamp(0.0, line.length.max(0.0));
    if edit && line != before { world.entity_mut(e).insert(line); timeline::clear(world); }
    // `show` cleans up what is left of it.
    if close { d.open = None; d.playing = false; d.record = false; d.over = false; if edit { timeline::clear(world); } }
}

/// Keys in the order of their time. Those that are picked stay picked.
fn order(line: &mut Timeline, picked: &mut [(usize, usize)]) {
    for (i, t) in line.tracks.iter_mut().enumerate() {
        if t.keys.is_sorted_by(|a, b| a.time <= b.time) { continue; }
        let mut list: Vec<(usize, Key)> = std::mem::take(&mut t.keys).into_iter().enumerate().collect();
        list.sort_by(|a, b| a.1.time.total_cmp(&b.1.time));
        let old: Vec<usize> = list.iter().map(|l| l.0).collect();
        for p in picked.iter_mut().filter(|p| p.0 == i) { p.1 = old.iter().position(|o| *o == p.1).unwrap(); }
        t.keys = list.into_iter().map(|l| l.1).collect();
    }
}

fn value(ui: &mut egui::Ui, what: What, key: &mut Key, signals: &[String]) {
    let v = &mut key.value;
    let drag = |ui: &mut egui::Ui, v: &mut f32, speed: f32, end: &str| { ui.add(egui::DragValue::new(v).speed(speed).max_decimals(3).suffix(end)); };
    match what {
        What::Place | What::Turn | What::Size => for i in 0..3 { ui.colored_label(AXES[i], ["X", "Y", "Z"][i]); let (s, u) = match what { What::Place => (0.02, " m"), What::Turn => (1.0, "°"), _ => (0.01, "") }; drag(ui, &mut v[i], s, u); },
        What::Color => { let mut c = Color::srgba(v.x, v.y, v.z, v.w); if widgets::color(ui, "", &mut c) { let s = c.to_srgba(); *v = Vec4::new(s.red, s.green, s.blue, s.alpha); } }
        What::Show | What::Camera => { let mut on = v.x >= 0.5; if ui.checkbox(&mut on, if what == What::Show { "Seen" } else { "The game is seen from here" }).changed() { v.x = on as u8 as f32; } }
        What::Frame => { let mut n = v.x.max(0.0) as u32; if ui.add(egui::DragValue::new(&mut n).prefix("Frame ")).changed() { v.x = n as f32; } }
        What::Strength | What::Speed => drag(ui, &mut v.x, 0.01, " times"),
        What::Signal => desk::list(ui, &mut key.text, 160.0, "name of a signal", signals),
        What::Say => { ui.add(egui::TextEdit::singleline(&mut key.text).desired_width(260.0)); drag(ui, &mut v.x, 0.05, " s"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world() -> (World, Entity, Entity) {
        let mut world = World::new();
        world.insert_resource(State::new(Mode::Edit));
        world.init_resource::<Editor>();
        let line = world.spawn((Placed::default(), Name::new("Line"), Transform::default(), Timeline::default())).id();
        let crate_ = world.spawn((Placed::default(), Name::new("Crate"), Transform::from_xyz(5.0, 0.0, 0.0))).id();
        world.resource_mut::<Editor>().line.open = Some(line);
        (world, line, crate_)
    }
    #[test]
    fn moving_something_while_recording_sets_keys_and_nothing_else() {
        let (mut world, line, thing) = world();
        // Known to the timeline by a first key.
        world.get_mut::<Timeline>(line).unwrap().tracks.push(Track { target: "Crate".into(), what: What::Place, keys: vec![Key::default()] });
        { let d = &mut world.resource_mut::<Editor>().line; d.record = true; d.time = 2.0; }
        show(&mut world);
        world.get_mut::<Transform>(thing).unwrap().translation.y = 3.0;
        home(&mut world);
        assert_eq!(world.get::<Transform>(thing).unwrap().translation, Vec3::new(5.0, 0.0, 0.0), "it stands where it stood");
        let track = &world.get::<Timeline>(line).unwrap().tracks[0];
        assert_eq!(track.keys.len(), 2);
        assert_eq!(track.at(2.0).unwrap().truncate(), Vec3::Y * 3.0);
        // Seen half way up at half the time, and again back home.
        world.resource_mut::<Editor>().line.time = 1.0;
        show(&mut world);
        assert!((world.get::<Transform>(thing).unwrap().translation.y - 1.5).abs() < 1e-4);
        home(&mut world);
        assert_eq!(world.get::<Timeline>(line).unwrap().tracks[0].keys.len(), 2, "looking at it changes nothing");
    }
    #[test]
    fn without_recording_the_whole_way_is_moved() {
        let (mut world, line, thing) = world();
        world.get_mut::<Timeline>(line).unwrap().tracks.push(Track { target: "Crate".into(), what: What::Place, keys: vec![Key { value: Vec4::Y, ..default() }] });
        show(&mut world);
        world.get_mut::<Transform>(thing).unwrap().translation.x += 2.0;
        home(&mut world);
        assert_eq!(world.get::<Transform>(thing).unwrap().translation, Vec3::new(7.0, 0.0, 0.0));
    }
    #[test]
    fn picked_keys_stay_picked_in_a_new_order() {
        let k = |time| Key { time, ..default() };
        let mut line = Timeline { tracks: vec![Track { keys: vec![k(3.0), k(1.0), k(2.0)], ..default() }], ..default() };
        let mut picked = vec![(0, 0), (0, 2)];
        order(&mut line, &mut picked);
        assert_eq!(picked, [(0, 2), (0, 1)]);
    }
}
