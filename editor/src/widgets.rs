//! Panels for components that deserve better than a list of their fields. Each returns whether it knows the component.
use crate::{Editor, assets, flat, screens, stage::Thing};
use bevy::prelude::*;
use bevy_egui::egui::{self, Slider, vec2};
use stillwood::{graph::Looks, prelude::*};
use stillwood_kit::{prelude::*, terrain::{Brush, Field, PAINTS}};

pub fn color(ui: &mut egui::Ui, name: &str, c: &mut Color) -> bool {
    let s = c.to_srgba();
    let mut v = egui::Color32::from_rgba_unmultiplied((s.red * 255.0) as u8, (s.green * 255.0) as u8, (s.blue * 255.0) as u8, (s.alpha * 255.0) as u8);
    let changed = ui.horizontal(|ui| { let r = ui.color_edit_button_srgba(&mut v); ui.label(name); r.changed() }).inner;
    if changed { let [r, g, b, a] = v.to_srgba_unmultiplied(); *c = Color::srgba_u8(r, g, b, a); }
    changed
}

pub fn file(ui: &mut egui::Ui, name: &str, none: &str, value: &mut String, files: &[String]) -> bool {
    let mut changed = false;
    let shown = if value.is_empty() { none.to_string() } else { value.rsplit('/').next().unwrap_or("").to_string() };
    egui::ComboBox::from_label(name).truncate().selected_text(shown).show_ui(ui, |ui| {
        if !none.is_empty() { changed |= ui.selectable_value(value, String::new(), none).changed(); }
        for f in files { changed |= ui.selectable_value(value, f.clone(), f.split_once('/').map_or(f.as_str(), |f| f.1)).changed(); }
    });
    changed
}

/// Particles, by themselves or as a part of an effect.
pub fn emitter(m: &mut Emitter, files: &[String], ui: &mut egui::Ui, alone: bool) -> bool {
    let mut changed = false;
    ui.menu_button("Start from…", |ui| for (name, new) in [("Smoke", Emitter::smoke as fn() -> Emitter), ("Fire", Emitter::fire), ("Blaze", Emitter::blaze), ("Steam", Emitter::steam), ("Fountain", Emitter::fountain), ("Rain", Emitter::rain), ("Snow", Emitter::snow), ("Dust", Emitter::dust), ("Fireflies", Emitter::fireflies), ("Magic", Emitter::magic), ("Falling leaves", Emitter::leaves), ("Embers", Emitter::embers), ("Sparks", || Emitter::sparks(""))] {
        if ui.button(name).clicked() { *m = Emitter { on: m.on.clone(), ..new() }; changed = true; ui.close(); }
    });
    // Borrowed anew after each use of `changed`.
    macro_rules! slide { ($v:expr, $min:expr, $max:expr, $name:expr) => { changed |= ui.add(Slider::new($v, $min..=$max).clamping(egui::SliderClamping::Never).max_decimals(3).text($name)).changed() } }
    ui.strong("How many");
    slide!(&mut m.rate, 0.0, 500.0, "Per second");
    slide!(&mut m.life, 0.1, 10.0, "Seconds they live");
    let mut burst = m.burst as f32;
    slide!(&mut burst, 0.0, 300.0, if alone { "At once on a signal" } else { "At once" });
    m.burst = burst.max(0.0) as u32;
    ui.strong("Movement");
    slide!(&mut m.speed, -15.0, 15.0, "Speed");
    slide!(&mut m.spread, 0.0, 180.0, "Spread");
    slide!(&mut m.lift, -15.0, 5.0, "Falls or rises");
    slide!(&mut m.drag, 0.0, 5.0, "Slowed by air");
    slide!(&mut m.swirl, 0.0, 10.0, "Swirls");
    slide!(&mut m.bounce, 0.0, 1.0, "Bounces off the ground");
    ui.horizontal(|ui| { for v in [&mut m.area.x, &mut m.area.y, &mut m.area.z] { changed |= ui.add(egui::DragValue::new(v).speed(0.02).range(0.0..=100.0)).changed(); } ui.label("Size of the source"); changed |= ui.checkbox(&mut m.round, "Round").changed(); });
    ui.strong("Look");
    changed |= crate::parts::life(m, ui);
    if m.life_line.is_empty() {
        slide!(&mut m.size.x, 0.005, 2.0, "Size at first");
        slide!(&mut m.size.y, 0.005, 2.0, "Size at the end");
        changed |= color(ui, "Color at first", &mut m.color);
        changed |= color(ui, "Color at the end", &mut m.end_color);
    }
    slide!(&mut m.stretch, 0.0, 20.0, "Drawn long");
    slide!(&mut m.spin, 0.0, 720.0, "Spins, degrees per second");
    slide!(&mut m.visible, 5.0, 200.0, "Seen from metres");
    changed |= ui.checkbox(&mut m.glowing, "Glows, like fire").changed();
    changed |= file(ui, "Picture", "a soft dot", &mut m.picture, files);
    if !m.picture.is_empty() { ui.horizontal(|ui| { for v in [&mut m.sheet.x, &mut m.sheet.y] { changed |= ui.add(egui::DragValue::new(v).speed(0.05).range(1..=32)).changed(); } ui.label("Frames across and down").on_hover_text("They are played once in the life of each particle"); }); }
    if alone { changed |= ui.horizontal(|ui| { let r = ui.add(egui::TextEdit::singleline(&mut m.on).desired_width(110.0)); ui.label("On signal"); r.changed() }).inner; }
    changed
}

/// Some if this component has a panel of its own, with whether something changed.
pub fn draw(value: &mut dyn Reflect, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> Option<bool> {
    if let Some(p) = value.downcast_mut::<Picture>() { return Some(flat::picture_panel(p, world, ui)); }
    if let Some(t) = value.downcast_mut::<Tiles>() { return Some(flat::tiles_panel(t, world, editor, ui)); }
    if let Some(s) = value.downcast_mut::<ShowScreen>() { return Some(screens::show_panel(s, world, editor, ui)); }
    if let Some(done) = crate::parts::draw(value, world, editor, ui) { return Some(done); }
    if let Some(done) = crate::more::draw(value, world, editor, ui) { return Some(done); }
    let mut changed = false;
    if editor.flat.on && let Some(t) = value.downcast_mut::<Transform>() {
        ui.horizontal(|ui| { for v in [&mut t.translation.x, &mut t.translation.y] { changed |= ui.add(egui::DragValue::new(v).speed(0.05).max_decimals(3)).changed(); } ui.label("Place"); });
        let mut turn = t.rotation.to_euler(EulerRot::XYZ).2.to_degrees();
        if turn.abs() < 0.05 { turn = 0.0; }
        ui.horizontal(|ui| { if ui.add(egui::DragValue::new(&mut turn).speed(1.0).max_decimals(1).suffix("°")).changed() { t.rotation = Quat::from_rotation_z(turn.to_radians()); changed = true; } ui.label("Turned"); });
        return Some(changed);
    }
    let mut slide = |ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str| changed |= ui.add(Slider::new(v, min..=max).clamping(egui::SliderClamping::Never).max_decimals(3).text(name)).changed();
    if let Some(look) = value.downcast_mut::<Look>() {
        let names: Vec<String> = world.resource::<Looks>().0.keys().cloned().collect();
        ui.horizontal(|ui| {
            let (area, r) = ui.allocate_exact_size(vec2(64.0, 64.0), egui::Sense::click());
            if !look.material.is_empty() { assets::paint(world, ui, &Thing::Material(look.material.clone()), area); }
            ui.vertical(|ui| {
                changed |= file(ui, "", "none", &mut look.material, &names);
                if !look.material.is_empty() && (ui.button("Change the material").clicked() || r.clicked()) { editor.canvas.show(&look.material); }
            });
        });
        if !look.material.is_empty() && !names.contains(&look.material) { ui.colored_label(egui::Color32::from_rgb(255, 120, 100), "There is no material with this name"); }
    } else if let Some(m) = value.downcast_mut::<Emitter>() {
        let files = assets::pictures(world, ui);
        changed |= emitter(m, &files, ui, true);
    } else if let Some(sun) = value.downcast_mut::<Sun>() {
        let d = sun.toward();
        let (mut high, mut around) = (d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees());
        slide(ui, &mut high, 2.0, 88.0, "Height in the sky");
        slide(ui, &mut around, -180.0, 180.0, "Compass");
        if changed { let (h, a) = (high.clamp(1.0, 89.0).to_radians(), around.to_radians()); sun.direction = Vec3::new(a.sin() * h.cos(), h.sin(), a.cos() * h.cos()); }
        ui.weak("Its strength and the haze are in the picture settings below");
    } else if let Some(t) = value.downcast_mut::<Terrain>() {
        ui.horizontal_wrapped(|ui| for (b, name) in [(Brush::Raise, "Raise"), (Brush::Lower, "Lower"), (Brush::Smooth, "Smooth"), (Brush::Flatten, "Flatten"), (Brush::Path, "Path")] { brush(ui, editor, b, name); });
        ui.horizontal_wrapped(|ui| { ui.label("Paint"); for (i, name) in PAINTS.into_iter().enumerate() { brush(ui, editor, Brush::Paint(i), name); } brush(ui, editor, Brush::Erase, "Grass"); });
        ui.add(Slider::new(&mut editor.brush_size, 0.5..=40.0).logarithmic(true).text("Brush size"));
        ui.add(Slider::new(&mut editor.brush_power, 0.05..=1.0).text("Strength"));
        if editor.brush.is_some() { ui.weak("Hold the left mouse button over the ground. Esc puts the brush away"); }
        egui::CollapsingHeader::new("Generate a landscape").show(ui, |ui| {
            ui.weak("Replaces what is there. Undo brings it back");
            let before = t.plan.clone();
            let p = &mut t.plan;
            let mut now = ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p.seed).prefix("Seed "));
                if ui.button("Another").clicked() { p.seed = p.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % 100_000; }
                ui.button("Generate").clicked()
            }).inner;
            for (v, max, name) in [(&mut p.hills, 40.0, "Hills"), (&mut p.mountains, 120.0, "Mountains"), (&mut p.crags, 20.0, "Crags"), (&mut p.detail, 2.0, "Bumps"), (&mut p.border, 80.0, "Mountains at the edge"), (&mut p.border_width, 100.0, "Width of the edge"), (&mut p.snow, 120.0, "Snow above"), (&mut p.clearing, 60.0, "Level middle")] { ui.add(Slider::new(v, 0.0..=max).text(name)); }
            ui.add(Slider::new(&mut p.feature_size, 10.0..=300.0).logarithmic(true).text("Wideness"));
            ui.add(Slider::new(&mut p.mountain_start, -1.0..=1.0).text("Fewer mountains"));
            ui.checkbox(&mut p.coast, "A coast on one side");
            if p.coast { ui.add(Slider::new(&mut p.sea_level, -20.0..=10.0).text("Height of the sea")); }
            now |= *p != before;
            if now { let mut f = Field::read(t); f.generate(&t.plan.clone()); f.write(t); changed = true; }
        });
        egui::CollapsingHeader::new("Size").show(ui, |ui| {
            changed |= ui.add(egui::DragValue::new(&mut t.size).speed(1.0).range(8.0..=256.0).suffix(" m")).on_hover_text("Along each side").changed();
            egui::ComboBox::from_label("squares along a side").selected_text(t.cells.to_string()).show_ui(ui, |ui| for n in [32, 64, 128, 256, 512] { changed |= ui.selectable_value(&mut t.cells, n, n.to_string()).changed(); });
        });
    } else if let Some(s) = value.downcast_mut::<Sound>() {
        let files = assets::sounds(world, ui);
        changed |= file(ui, "File", "none", &mut s.file, &files);
        changed |= ui.checkbox(&mut s.looped, "Again and again").changed();
        let mut slide = |ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str| changed |= ui.add(Slider::new(v, min..=max).text(name)).changed();
        slide(ui, &mut s.volume, 0.0, 2.0, "Loudness");
        slide(ui, &mut s.range, 0.0, 100.0, "Heard from metres, 0 is everywhere");
        ui.horizontal(|ui| { changed |= ui.selectable_value(&mut s.channel, Channel::Effects, "Effect").changed(); changed |= ui.selectable_value(&mut s.channel, Channel::Music, "Music").changed(); });
        changed |= ui.horizontal(|ui| { let r = ui.add(egui::TextEdit::singleline(&mut s.on).desired_width(110.0)); ui.label("On signal"); r.changed() }).inner;
    } else if let Some(b) = value.downcast_mut::<Block>() {
        ui.horizontal(|ui| for (s, name) in [(Shape::Box, "Box"), (Shape::Ball, "Ball"), (Shape::Cylinder, "Cylinder"), (Shape::Cone, "Cone"), (Shape::Ramp, "Ramp")] { changed |= ui.selectable_value(&mut b.shape, s, name).changed(); });
        ui.horizontal(|ui| { for v in [&mut b.size.x, &mut b.size.y, &mut b.size.z] { changed |= ui.add(egui::DragValue::new(v).speed(0.02).range(0.01..=500.0)).changed(); } ui.label("Size"); });
        changed |= color(ui, "Color", &mut b.color);
        let mut slide = |ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str| changed |= ui.add(Slider::new(v, min..=max).text(name)).changed();
        slide(ui, &mut b.roughness, 0.05, 1.0, "Roughness");
        slide(ui, &mut b.metal, 0.0, 1.0, "Metal");
        slide(ui, &mut b.glow, 0.0, 10.0, "Glow");
    } else if let Some(f) = value.downcast_mut::<Forest>() {
        let mut files: Vec<String> = world.resource::<Library>().0.keys().cloned().collect();
        files.extend(assets::models(world, ui));
        let mut gone = None;
        for (i, m) in f.models.iter_mut().enumerate() { ui.horizontal(|ui| { ui.push_id(i, |ui| changed |= file(ui, "", "none", m, &files)); if ui.small_button("×").clicked() { gone = Some(i); } }); }
        if let Some(i) = gone { f.models.remove(i); changed = true; }
        if ui.button("+ Model").clicked() { f.models.push(files.first().cloned().unwrap_or_default()); changed = true; }
        if files.is_empty() { ui.weak("Put your .glb files in assets/objects"); }
        let mut slide = |ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str| changed |= ui.add(Slider::new(v, min..=max).text(name)).changed();
        slide(ui, &mut f.radius, 2.0, 180.0, "Metres around");
        slide(ui, &mut f.spacing, 0.5, 30.0, "Metres apart");
        slide(ui, &mut f.groves, 0.0, 1.0, "In groves");
        slide(ui, &mut f.scale.x, 0.1, 5.0, "Smallest");
        slide(ui, &mut f.scale.y, 0.1, 5.0, "Largest");
        slide(ui, &mut f.steepest, 0.0, 89.0, "Steepest ground");
        changed |= ui.checkbox(&mut f.only_grass, "Only on grass").changed();
        changed |= ui.horizontal(|ui| { let r = ui.add(egui::DragValue::new(&mut f.seed)); ui.label("Seed"); r.changed() }).inner;
    } else { return None; }
    Some(changed)
}

fn brush(ui: &mut egui::Ui, editor: &mut Editor, b: Brush, name: &str) {
    let on = editor.brush == Some(b);
    if ui.selectable_label(on, name).clicked() { editor.brush = (!on).then_some(b); editor.placing = None; editor.connecting = false; }
}
