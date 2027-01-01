//! Where the time goes: how long pictures take, what the graphics card and the processor are busy with,
//! which objects cost the most, and what would help. Opened by the frame rate in the upper right corner.
use crate::Editor;
use bevy::{diagnostic::DiagnosticsStore, platform::collections::HashMap, prelude::*, time::Real};
use bevy_egui::egui::{self, Color32, Pos2, Sense, Stroke, pos2, vec2};
use std::{collections::VecDeque, time::Instant};
use stillwood::{prelude::*, water::Water};
use stillwood_kit::prelude::*;

/// Pictures that the curve shows.
const FRAMES: usize = 240;
/// For 60 pictures a second.
const GOAL: f32 = 1000.0 / 60.0;

#[derive(Resource, Default)]
pub struct Speed {
    pub open: bool,
    /// Milliseconds from one picture to the next, and what the game's own work took of that.
    frames: VecDeque<(f32, f32)>,
    began: Option<Instant>,
    age: f32,
    report: Report,
}

#[derive(Clone, Default, Debug)]
pub struct Report {
    /// Steps of drawing and their milliseconds, the longest first.
    pub passes: Vec<(String, f32)>,
    pub drawn: usize,
    pub triangles: usize,
    pub lamps: usize,
    pub shadows: usize,
    pub people: usize,
    pub effects: usize,
    pub water: usize,
    /// Megabytes on the graphics card, about.
    pub pictures: f32,
    pub shapes: f32,
    /// Objects of a kind: name, one of them, how many are drawn, triangles.
    pub heavy: Vec<(String, Entity, usize, usize)>,
}

pub fn begin(mut speed: ResMut<Speed>) { if speed.open { speed.began = Some(Instant::now()); } }
pub fn end(world: &mut World) {
    if !world.resource::<Speed>().open { return; }
    let (step, busy) = (world.resource::<Time<Real>>().delta_secs(), world.resource::<Speed>().began.map_or(0.0, |b| b.elapsed().as_secs_f32()));
    let mut speed = world.resource_mut::<Speed>();
    speed.frames.push_back((step * 1000.0, busy * 1000.0));
    if speed.frames.len() > FRAMES { speed.frames.pop_front(); }
    speed.age += step;
    if speed.age < 0.5 { return; }
    speed.age = 0.0;
    let report = look(world);
    world.resource_mut::<Speed>().report = report;
}

/// A name without the number that copies get.
fn kind(name: &str) -> &str { name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end() }

pub fn look(world: &mut World) -> Report {
    let mut r = Report::default();
    if let Some(store) = world.get_resource::<DiagnosticsStore>() {
        // Steps that no longer run keep their last value. Those within others would count twice.
        r.passes = store.iter().filter(|d| d.measurement().is_some_and(|m| m.time.elapsed().as_secs_f32() < 0.5)).filter_map(|d| {
            let name = d.path().as_str().strip_prefix("render/")?.strip_suffix("/elapsed_gpu")?;
            Some((name.to_string(), d.average()? as f32))
        }).collect();
        let names: Vec<String> = r.passes.iter().map(|p| p.0.clone()).collect();
        r.passes.retain(|(n, _)| !names.iter().any(|o| n.strip_prefix(o.as_str()).is_some_and(|rest| rest.starts_with('/'))));
        r.passes.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    let mut sizes: HashMap<AssetId<Mesh>, usize> = default();
    if let Some(meshes) = world.get_resource::<Assets<Mesh>>() {
        for (id, m) in meshes.iter() {
            sizes.insert(id, m.indices().map_or(m.count_vertices(), |i| i.len()) / 3);
            r.shapes += (m.count_vertices() as u64 * m.get_vertex_size() + m.indices().map_or(0, |i| i.len() as u64 * 4)) as f32 / 1048576.0;
        }
    }
    if let Some(images) = world.get_resource::<Assets<Image>>() {
        for (_, i) in images.iter() {
            let (d, block) = (&i.texture_descriptor, i.texture_descriptor.format.block_dimensions());
            let layers = if d.dimension == bevy::render::render_resource::TextureDimension::D3 { 1 } else { d.size.depth_or_array_layers.max(1) };
            let bytes: u64 = (0..d.mip_level_count.max(1)).map(|m| { let s = d.size.mip_level_size(m, d.dimension); s.width.div_ceil(block.0) as u64 * s.height.div_ceil(block.1) as u64 * if layers == 1 { s.depth_or_array_layers as u64 } else { layers as u64 } }).sum::<u64>() * d.format.block_copy_size(None).unwrap_or(4) as u64;
            r.pictures += bytes as f32 / 1048576.0;
        }
    }
    let drawn: Vec<(Entity, usize)> = world.query::<(Entity, &Mesh3d, &ViewVisibility)>().iter(world).filter(|(.., v)| v.get()).map(|(e, m, _)| (e, sizes.get(&m.id()).copied().unwrap_or(0))).collect();
    r.drawn = drawn.len();
    let mut kinds: HashMap<String, (Entity, bevy::platform::collections::HashSet<Entity>, usize)> = default();
    for (e, n) in drawn {
        r.triangles += n;
        // The object of the level that this belongs to.
        let (mut at, mut owner) = (e, None);
        loop { if world.get::<Placed>(at).is_some() { owner = Some(at); } match world.get::<ChildOf>(at) { Some(p) => at = p.0, None => break } }
        let Some(owner) = owner else { continue };
        let name = world.get::<Name>(owner).map_or("Unnamed", |n| kind(n)).to_string();
        let k = kinds.entry(name).or_insert_with(|| (owner, default(), 0));
        k.1.insert(owner);
        k.2 += n;
    }
    r.heavy = kinds.into_iter().map(|(n, (e, all, t))| (n, e, all.len(), t)).collect();
    r.heavy.sort_by(|a, b| b.3.cmp(&a.3).then(a.0.cmp(&b.0)));
    for (p, s, v) in world.query::<(Option<&PointLight>, Option<&SpotLight>, &ViewVisibility)>().iter(world) {
        let Some(shadow) = p.map(|p| p.shadow_maps_enabled).or(s.map(|s| s.shadow_maps_enabled)) else { continue };
        if v.get() { r.lamps += 1; r.shadows += shadow as usize; }
    }
    r.people = world.query_filtered::<(), Or<(With<Npc>, With<Foe>, With<Player>)>>().iter(world).count();
    r.effects = world.query_filtered::<(), Or<(With<Emitter>, With<Effect>)>>().iter(world).count();
    r.water = world.query_filtered::<(), With<Water>>().iter(world).count();
    r
}

/// What a step of drawing is in plain words, and what makes it cheaper.
fn plain(pass: &str) -> (&'static str, &'static str) {
    let has = |all: &[&str]| all.iter().any(|w| pass.contains(w));
    if has(&["egui"]) { ("The editor itself", "Not there in the finished game") }
    else if has(&["shadow"]) { ("Shadows", "Fewer lamps with shadows, or a lower \"Shadow detail\" in the picture settings") }
    else if has(&["prepass"]) { ("Shapes, first look", "Fewer objects and triangles in view") }
    else if has(&["opaque", "alpha_mask"]) { ("Surfaces and light", "Simpler materials, fewer overlapping leaves, or a smaller \"Sharpness\" in the picture settings") }
    else if has(&["transparent", "transmissive"]) { ("Glass, water, smoke", "Fewer or smaller particles that overlap on screen") }
    else if has(&["haze", "volumetric", "fog"]) { ("Haze and light shafts", "\"Haze\" in the picture settings") }
    else if has(&["bloom"]) { ("Glow", "\"Glow\" in the picture settings") }
    else if has(&["ssao", "ambient_occlusion", "gtao"]) { ("Soft corner shadows", "\"Contact shadows\" in the picture settings") }
    else if has(&["resolve", "msaa", "steady", "smaa", "fxaa", "taa"]) { ("Smooth edges", "\"Smooth edges\" in the picture settings") }
    else if has(&["atmosphere", "sky", "lut"]) { ("Sky", "Hardly depends on the level") }
    else if has(&["preprocess", "cull", "cluster", "downsample", "depth_pyramid"]) { ("Sorting out what is seen", "Fewer objects") }
    else if has(&["tonemapping", "upscaling", "post_process", "auto_exposure"]) { ("Colours", "Hardly depends on the level") }
    else if has(&["ui"]) { ("Displays and menus", "Fewer pieces on the screen") }
    else { ("Other", "") }
}

/// What would help the most, the most useful first.
pub fn hints(r: &Report, frame: f32, game: f32) -> Vec<String> {
    let mut all = vec![];
    let card: f32 = r.passes.iter().map(|p| p.1).sum();
    if frame > GOAL * 1.15 {
        all.push(if card > game && card > GOAL * 0.7 { "The graphics card is what takes too long. Look at its longest bar".into() } else if game > GOAL * 0.7 { "The game's own work takes too long: scripts, people, physics or many moving things".into() } else { "Neither the card nor the game is slow. Something else on this computer may be busy".to_string() });
    }
    if let Some((name, _, n, t)) = r.heavy.first().filter(|h| h.3 > 300_000 && h.3 * 5 > r.triangles * 2) { all.push(format!("'{name}' makes {} % of all triangles ({n} in view). A simpler model would help", t * 100 / r.triangles.max(1))); }
    if r.triangles > 6_000_000 { all.push("Very many triangles are in view. Let houses, hills or haze hide what is far away".into()); }
    if r.shadows > 4 { all.push(format!("{} lamps throw shadows. Each draws what is around it six more times: switch off \"Shadows\" for small ones", r.shadows)); }
    if r.lamps > 60 { all.push(format!("{} lamps shine at once. Smaller \"Range\" costs less", r.lamps)); }
    if r.drawn > 6000 { all.push(format!("{} separate pieces are drawn. Many small objects cost more than one large", r.drawn)); }
    if r.people > 60 { all.push(format!("{} people think and walk at the same time", r.people)); }
    if r.pictures > 2500.0 { all.push(format!("Pictures fill {:.1} GB of the graphics card. Many cards have only 3 to 6: use smaller ones", r.pictures / 1024.0)); }
    all
}

/// The curve of the last pictures. Lower is better.
fn curve(ui: &mut egui::Ui, frames: &VecDeque<(f32, f32)>) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
    let p = ui.painter_at(area);
    p.rect_filled(area, 3.0, Color32::from_rgb(18, 19, 22));
    let top = 50f32;
    let y = |ms: f32| area.bottom() - (ms / top).min(1.0) * area.height();
    for (ms, text) in [(GOAL, "60"), (GOAL * 2.0, "30")] {
        p.line_segment([pos2(area.left(), y(ms)), pos2(area.right(), y(ms))], Stroke::new(1.0, Color32::from_gray(60)));
        p.text(pos2(area.right() - 3.0, y(ms)), egui::Align2::RIGHT_BOTTOM, text, egui::FontId::proportional(10.0), Color32::from_gray(130));
    }
    let x = |i: usize| area.left() + i as f32 / (FRAMES - 1) as f32 * area.width();
    for (pick, color) in [(0, Color32::from_rgb(110, 200, 130)), (1, Color32::from_rgb(110, 160, 240))] {
        let line: Vec<Pos2> = frames.iter().enumerate().map(|(i, f)| pos2(x(i), y(if pick == 0 { f.0 } else { f.1 }))).collect();
        p.line(line, Stroke::new(1.5, color));
    }
}
fn bar(ui: &mut egui::Ui, name: &str, ms: f32, tip: String) {
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
    let (p, wide) = (ui.painter(), area.width() - 190.0);
    let color = if ms > 6.0 { Color32::from_rgb(214, 96, 78) } else if ms > 3.0 { Color32::from_rgb(214, 160, 70) } else { Color32::from_rgb(86, 150, 110) };
    p.text(area.left_center(), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.5), ui.visuals().text_color());
    p.rect_filled(egui::Rect::from_min_size(area.min + vec2(135.0, 3.0), vec2((ms / GOAL).min(1.0) * wide, 11.0)), 2.0, color);
    p.text(area.right_center(), egui::Align2::RIGHT_CENTER, format!("{ms:.2} ms"), egui::FontId::proportional(12.0), Color32::from_gray(170));
    if !tip.is_empty() { r.on_hover_text(tip); }
}
fn many(n: usize) -> String { if n >= 1_000_000 { format!("{:.1} million", n as f32 / 1e6) } else if n >= 10_000 { format!("{} thousand", n / 1000) } else { n.to_string() } }

pub fn draw(world: &mut World, editor: &mut Editor, ctx: &egui::Context) {
    if !world.resource::<Speed>().open { return; }
    let mut open = true;
    let (mut chosen, mut speed) = (None, std::mem::take(&mut *world.resource_mut::<Speed>()));
    let below = editor.view.min.y.max(28.0);
    egui::Window::new("Speed").open(&mut open).default_width(380.0).resizable(false).anchor(egui::Align2::RIGHT_TOP, [-(ctx.viewport_rect().max.x - editor.view.max.x).max(0.0) - 8.0, below + 8.0]).show(ctx, |ui| {
        ui.set_width(380.0);
        let n = speed.frames.len().max(1) as f32;
        let (frame, game) = speed.frames.iter().fold((0.0, 0.0), |a, f| (a.0 + f.0 / n, a.1 + f.1 / n));
        let worst = speed.frames.iter().map(|f| f.0).fold(0.0, f32::max);
        let (r, card) = (&speed.report, speed.report.passes.iter().map(|p| p.1).sum::<f32>());
        ui.horizontal(|ui| { ui.strong(format!("{:.0} pictures a second", 1000.0 / frame.max(0.01))); ui.weak(format!("{frame:.1} ms each, the longest {worst:.0} ms")); });
        curve(ui, &speed.frames);
        egui::ScrollArea::vertical().max_height((ctx.viewport_rect().height() - below - 190.0).max(120.0)).show(ui, |ui| {
            for h in hints(r, frame, game) { ui.colored_label(Color32::from_rgb(255, 190, 100), format!("• {h}")); }
            ui.add_space(4.0);
            bar(ui, "Processor: game", game, "Scripts, people, physics, animation, and this editor".into());
            bar(ui, "Graphics card", card, "All that is below".into());
            // Several steps with the same meaning are one.
            let mut sums: Vec<(&str, &str, f32, Vec<String>)> = vec![];
            for (name, ms) in &r.passes { let (text, help) = plain(name); match sums.iter_mut().find(|s| s.0 == text) { Some(s) => { s.2 += ms; s.3.push(format!("{name} {ms:.2}")); } None => sums.push((text, help, *ms, vec![format!("{name} {ms:.2}")])) } }
            sums.sort_by(|a, b| b.2.total_cmp(&a.2));
            for (text, help, ms, parts) in sums.iter().filter(|s| s.2 > 0.02) { bar(ui, &format!("    {text}"), *ms, format!("{help}\n\n{}", parts.join("\n")).trim().into()); }
            if r.passes.is_empty() { ui.weak("This graphics card does not say what takes how long"); }
            ui.separator();
            ui.label(format!("{} triangles in {} pieces.  {} lamps, {} with shadows.  {} people.  {} effects.  {} waters", many(r.triangles), r.drawn, r.lamps, r.shadows, r.people, r.effects, r.water));
            ui.label(format!("On the graphics card: pictures {:.0} MB, shapes {:.0} MB", r.pictures, r.shapes));
            ui.separator();
            ui.weak("What has the most triangles in this view. A click chooses it");
            egui::Grid::new("heavy").striped(true).num_columns(3).min_col_width(90.0).show(ui, |ui| for (name, e, n, t) in r.heavy.iter().take(10) {
                if ui.selectable_label(editor.chosen == Some(*e), name).clicked() { chosen = Some(*e); }
                ui.weak(if *n > 1 { format!("{n} of them") } else { String::new() });
                ui.label(many(*t));
                ui.end_row();
            });
        });
    });
    speed.open = open;
    if !open { speed.frames.clear(); }
    *world.resource_mut::<Speed>() = speed;
    if let Some(e) = chosen && world.get_entity(e).is_ok() { editor.choose(Some(e)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heavy_things_are_named() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let (ball, cube) = (meshes.add(Sphere::new(1.0).mesh().uv(32, 16)), meshes.add(Cuboid::default()));
        world.insert_resource(meshes);
        let seen = ViewVisibility::VISIBLE;
        for (name, mesh) in [("Stone 1", &cube), ("Stone 2", &cube), ("Globe", &ball)] {
            let owner = world.spawn((Placed::default(), Name::new(name))).id();
            world.spawn((Mesh3d(mesh.clone()), seen, ChildOf(owner)));
        }
        world.spawn((Placed::default(), Name::new("Behind"), Mesh3d(ball.clone())));
        world.spawn((PointLight { shadow_maps_enabled: true, ..default() }, seen));
        let r = look(&mut world);
        assert_eq!(r.heavy.iter().map(|h| (h.0.as_str(), h.2)).collect::<Vec<_>>(), [("Globe", 1), ("Stone", 2)]);
        assert_eq!((r.drawn, r.triangles, r.lamps, r.shadows), (3, 24 + r.heavy[0].3, 1, 1));
        assert!(hints(&r, 10.0, 2.0).is_empty());
        let slow = Report { passes: vec![("main_opaque_pass_3d".into(), 20.0)], shadows: 9, ..r };
        let h = hints(&slow, 25.0, 2.0);
        assert!(h[0].contains("graphics card") && h.iter().any(|h| h.contains("9 lamps")), "{h:?}");
    }
}
