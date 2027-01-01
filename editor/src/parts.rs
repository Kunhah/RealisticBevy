//! Panels for what moves, grows, breaks and shines: timelines, scripts, patterns, effects, paths, houses, moods, ropes and
//! the parts of figures.
use crate::{Editor, assets, book, desk::{self, Of}, widgets::{color, emitter, file}};
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, DragValue, Sense, Slider, Stroke, pos2, vec2};
use stillwood::prelude::*;
use stillwood_kit::{effects::{self, Part, Piece}, logic, paths::{self, Kind, Line}, pattern, prelude::*, states, terrain::Field, timeline::Again};

pub(crate) fn num(ui: &mut egui::Ui, v: &mut f32, min: f32, max: f32, name: &str) -> bool { ui.add(Slider::new(v, min..=max).clamping(egui::SliderClamping::Never).max_decimals(2).text(name)).changed() }
pub(crate) fn count(ui: &mut egui::Ui, v: &mut u32, min: u32, max: u32, name: &str) -> bool { ui.add(Slider::new(v, min..=max).text(name)).changed() }
pub(crate) fn point(ui: &mut egui::Ui, v: &mut Vec3, name: &str) -> bool { ui.horizontal(|ui| { let mut c = false; for i in 0..3 { c |= ui.add(DragValue::new(&mut v[i]).speed(0.02).max_decimals(2)).changed(); } ui.label(name); c }).inner }
pub(crate) fn pair(ui: &mut egui::Ui, v: &mut Vec2, min: f32, name: &str) -> bool { ui.horizontal(|ui| { let mut c = false; for i in 0..2 { c |= ui.add(DragValue::new(&mut v[i]).speed(0.02).range(min..=1000.0).max_decimals(2)).changed(); } ui.label(name); c }).inner }
pub(crate) fn text(ui: &mut egui::Ui, v: &mut String, hint: &str, name: &str) -> bool { ui.horizontal(|ui| { let r = ui.add(egui::TextEdit::singleline(v).desired_width(130.0).hint_text(hint)); ui.label(name); r.changed() }).inner }
/// The name of a signal, with those of the level to choose from.
pub(crate) fn signal(ui: &mut egui::Ui, world: &mut World, v: &mut String, name: &str) -> bool {
    let (all, old) = (logic::signals(world), v.clone());
    ui.push_id(name, |ui| ui.horizontal(|ui| { desk::list(ui, v, 156.0, "name", &all); ui.label(name); }));
    *v != old
}
/// The name of an object, and before them words with a meaning.
pub(crate) fn object(ui: &mut egui::Ui, world: &mut World, v: &mut String, none: &str, more: &[&str], name: &str) -> bool {
    let old = v.clone();
    let all: Vec<String> = more.iter().map(|s| s.to_string()).chain(desk::objects(world)).collect();
    ui.push_id(name, |ui| ui.horizontal(|ui| { desk::choose(ui, v, 156.0, none, &all); ui.label(name); }));
    *v != old
}
/// One of the bones of the model, or free text as long as there is none.
fn bone(ui: &mut egui::Ui, bones: &[String], v: &mut String, name: &str) -> bool {
    let old = v.clone();
    ui.push_id(name, |ui| ui.horizontal(|ui| { if bones.is_empty() { ui.add(egui::TextEdit::singleline(v).desired_width(130.0)); } else { desk::choose(ui, v, 156.0, "none", bones); } ui.label(name); }));
    *v != old
}
fn again(ui: &mut egui::Ui, v: &mut Again) -> bool {
    ui.horizontal(|ui| { let mut c = false; for (a, name, help) in [(Again::Once, "Once", "Stays as it is at the end"), (Again::Loop, "Again", "From the start, without end. A signal stops and starts it"), (Again::Turns, "There and back", "Forwards with one signal, back with the next. Without a signal, to and fro")] { c |= ui.selectable_value(v, a, name).on_hover_text(help).changed(); } c }).inner
}
fn opens(ui: &mut egui::Ui, name: &str) -> bool { ui.add_sized([ui.available_width(), 26.0], egui::Button::new(name)).clicked() }

pub fn draw(value: &mut dyn Reflect, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> Option<bool> {
    let me = editor.chosen;
    let mut c = false;
    if let Some(s) = value.downcast_mut::<Script>() {
        if opens(ui, "Open the desk") && let Some(e) = me { editor.desk.show(e, Of::Script); }
        ui.weak(match s.sheet.nodes.len() { 0 => "Nothing in it yet".to_string(), n => format!("{n} boxes") });
    } else if let Some(a) = value.downcast_mut::<Animator>() {
        if opens(ui, "Open the desk") && let Some(e) = me { editor.desk.show(e, Of::Animator); }
        let clips = me.map(|e| states::clips_of(world, e)).unwrap_or_default();
        ui.weak(if clips.is_empty() { "The model of this object has no animations".to_string() } else { format!("{} boxes. The model has: {}", a.sheet.nodes.len(), clips.join(", ")) });
    } else if let Some(p) = value.downcast_mut::<Pattern>() {
        if opens(ui, "Open the rules") && let Some(e) = me { editor.desk.show(e, Of::Pattern); }
        ui.horizontal(|ui| {
            c |= ui.add(DragValue::new(&mut p.seed).prefix("Seed ")).changed();
            if ui.button("Another").on_hover_text("A new arrangement by the same rules").clicked() { p.seed = p.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % 100_000; c = true; }
        });
        // The numbers of all boxes, to try things out without the desk.
        egui::CollapsingHeader::new("Numbers").default_open(p.sheet.nodes.len() < 7).show(ui, |ui| {
            let mut sets = Vec::new();
            for n in &p.sheet.nodes {
                let Some(spec) = stillwood_kit::sheet::find(pattern::SPECS, &n.kind) else { continue };
                if !spec.fields.iter().any(|f| matches!(f.edit, stillwood_kit::sheet::Edit::Number { .. })) { continue; }
                ui.weak(&n.kind);
                for f in spec.fields { if let stillwood_kit::sheet::Edit::Number { min, max } = f.edit { let mut v = n.num(pattern::SPECS, f.name); if num(ui, &mut v, min, max, f.name) { sets.push((n.id, f.name, format!("{}", (v * 1000.0).round() / 1000.0))); } } }
            }
            for (id, f, v) in sets { p.sheet.set(pattern::SPECS, id, f, &v); c = true; }
        });
    } else if let Some(t) = value.downcast_mut::<Timeline>() {
        if opens(ui, "Open the timeline") && let Some(e) = me { editor.desk.close(); editor.line.show(e); }
        c |= signal(ui, world, &mut t.on, "On signal");
        if t.on.is_empty() { ui.weak("Without a signal it begins with the game"); }
        c |= again(ui, &mut t.again);
        c |= num(ui, &mut t.length, 0.1, 60.0, "Seconds");
        c |= num(ui, &mut t.speed, 0.0, 4.0, "Times as fast");
        c |= ui.checkbox(&mut t.cutscene, "Cutscene").on_hover_text("The player stands still until it is over, with black bars above and below").changed();
        c |= signal(ui, world, &mut t.done, "At its end");
    } else if let Some(v) = value.downcast_mut::<Viewpoint>() {
        c |= signal(ui, world, &mut v.on, "On signal");
        c |= object(ui, world, &mut v.look_at, "straight ahead", &["player"], "Looks at");
        c |= num(ui, &mut v.angle, 5.0, 120.0, "Angle of view");
        c |= num(ui, &mut v.glide, 0.0, 10.0, "Seconds to glide here");
        ui.horizontal(|ui| {
            if ui.button("Put it where I am").on_hover_text("It then sees what you see now").clicked() && let (Some(e), Some(eye)) = (me, crate::camera(world).and_then(|c| world.get::<Transform>(c).copied())) { world.get_mut::<Transform>(e).unwrap().clone_from(&Transform { scale: Vec3::ONE, ..eye }); }
            if ui.button("Go and look").clicked() && let Some(place) = me.and_then(|e| world.get::<Transform>(e).copied()) && let Some(eye) = crate::camera(world) { *world.get_mut::<Transform>(eye).unwrap() = Transform { scale: Vec3::ONE, ..place }; }
        });
    } else if let Some(f) = value.downcast_mut::<Effect>() {
        return Some(effect(f, world, editor, ui));
    } else if let Some(m) = value.downcast_mut::<Mark>() {
        let files = assets::pictures(world, ui);
        c |= file(ui, "Picture", "a soft spot", &mut m.picture, &files);
        c |= color(ui, "Color", &mut m.color);
        c |= num(ui, &mut m.size, 0.1, 30.0, "Metres across");
        c |= num(ui, &mut m.seconds, 0.0, 60.0, "Seconds, 0 stays");
    } else if let Some(t) = value.downcast_mut::<Trail>() {
        c |= num(ui, &mut t.seconds, 0.05, 5.0, "Seconds it stays");
        c |= num(ui, &mut t.wide, 0.01, 3.0, "Wide");
        c |= color(ui, "Color at the object", &mut t.color);
        c |= color(ui, "Color at the end", &mut t.end_color);
        c |= ui.checkbox(&mut t.glowing, "Glows").changed();
        let files = assets::pictures(world, ui);
        c |= file(ui, "Picture", "plain", &mut t.picture, &files);
        c |= num(ui, &mut t.faster, 0.0, 10.0, "Only when faster than");
        c |= signal(ui, world, &mut t.on, "On and off");
        egui::CollapsingHeader::new("Between two points, for blades").show(ui, |ui| { c |= point(ui, &mut t.from, "From"); c |= point(ui, &mut t.to, "To"); });
    } else if let Some(b) = value.downcast_mut::<Bolt>() {
        ui.horizontal(|ui| { ui.label("Start from"); for (name, new) in [("Lightning", Bolt::default as fn() -> Bolt), ("Beam", Bolt::beam)] { if ui.button(name).clicked() { *b = Bolt { to: b.to.clone(), on: b.on.clone(), ..new() }; c = true; } } });
        c |= object(ui, world, &mut b.to, "whatever is ahead", &["player"], "Goes to");
        c |= num(ui, &mut b.reach, 0.5, 100.0, "Reaches metres");
        c |= num(ui, &mut b.wide, 0.01, 1.0, "Wide");
        c |= num(ui, &mut b.wild, 0.0, 0.5, "Wild, 0 is straight");
        c |= count(ui, &mut b.branches, 0, 10, "Branches");
        c |= num(ui, &mut b.flicker, 0.0, 60.0, "Changes per second");
        c |= color(ui, "Color", &mut b.color);
        c |= signal(ui, world, &mut b.on, "On and off");
        c |= num(ui, &mut b.seconds, 0.0, 10.0, "Goes out after, 0 stays");
        c |= num(ui, &mut b.harm, 0.0, 200.0, "Harm per second");
    } else if let Some(p) = value.downcast_mut::<Path>() {
        ui.weak("Pull the white dots in the level. A small ring between two makes a new one, Del removes one, Alt pulls up and down");
        ui.horizontal(|ui| { c |= ui.checkbox(&mut p.soft, "Curves").changed(); c |= ui.checkbox(&mut p.closed, "Closed").on_hover_text("The end is joined to the start").changed(); c |= ui.checkbox(&mut p.ground, "On the ground").changed(); });
        egui::CollapsingHeader::new(format!("Points ({})", p.points.len())).show(ui, |ui| {
            let mut gone = None;
            let many = p.points.len() > 2;
            for (i, v) in p.points.iter_mut().enumerate() { ui.horizontal(|ui| { c |= point(ui, v, ""); if many && ui.small_button("×").clicked() { gone = Some(i); } }); }
            if let Some(i) = gone { p.points.remove(i); c = true; }
            if ui.button("+ Point").clicked() { let n = p.points.len(); let new = if n > 1 { p.points[n - 1] * 2.0 - p.points[n - 2] } else { Vec3::X * n as f32 * 3.0 }; p.points.push(new); c = true; }
        });
        if me.is_some_and(|e| world.get::<Along>(e).is_none()) { ui.weak("Add \"Along\" to build something on it: a road, a fence, a river. Riders and patterns can use it as it is"); }
    } else if let Some(a) = value.downcast_mut::<Along>() {
        ui.horizontal_wrapped(|ui| for (k, name) in Kind::ALL { if ui.selectable_label(a.kind == k, name).clicked() && a.kind != k { *a = Along::new(k); c = true; } });
        c |= num(ui, &mut a.width, 0.02, 20.0, "Wide");
        c |= num(ui, &mut a.height, 0.0, 8.0, "High");
        if matches!(a.kind, Kind::Fence | Kind::Rails) { c |= num(ui, &mut a.gap, 0.2, 10.0, "Metres between"); }
        if a.kind == Kind::Cable { c |= num(ui, &mut a.sag, 0.0, 0.5, "Hangs down"); }
        c |= color(ui, "Color", &mut a.color);
        c |= color(ui, "Edges, posts and sleepers", &mut a.second);
        if matches!(a.kind, Kind::Road | Kind::River | Kind::Rails) && ui.button("Press it into the ground").on_hover_text(if a.kind == Kind::River { "Digs a bed. Undo brings the ground back" } else { "Makes the ground level below it. Undo brings it back" }).clicked() && let Some(e) = me {
            let done = press(world, e, a);
            editor.say(if done { "The ground now follows the path" } else { "There is no ground of this editor below it" });
        }
    } else if let Some(r) = value.downcast_mut::<Ride>() {
        let paths: Vec<String> = { let mut l: Vec<String> = world.query_filtered::<&Name, (With<Path>, With<Placed>, Without<Unsaved>)>().iter(world).map(|n| n.to_string()).collect(); l.sort(); l };
        let old = r.path.clone();
        ui.horizontal(|ui| { desk::choose(ui, &mut r.path, 156.0, "none", &paths); ui.label("Along the path of"); });
        c |= old != r.path;
        c |= num(ui, &mut r.speed, 0.0, 40.0, "Metres per second");
        c |= num(ui, &mut r.start, 0.0, 1.0, "Begins at");
        c |= num(ui, &mut r.above, -2.0, 30.0, "Metres above it");
        c |= again(ui, &mut r.again);
        c |= ui.checkbox(&mut r.turn, "Looks where it goes").changed();
        c |= signal(ui, world, &mut r.on, "On signal");
    } else if let Some(h) = value.downcast_mut::<House>() {
        ui.weak("Pull at the white squares in the level to size it");
        c |= pair(ui, &mut h.size, 2.0, "Wide and deep");
        c |= count(ui, &mut h.floors, 1, 12, "Floors");
        c |= num(ui, &mut h.height, 2.0, 6.0, "Height of a floor");
        ui.horizontal(|ui| { ui.label("Roof"); for (r, name) in [(Roof::Gable, "Gable"), (Roof::Hip, "Hip"), (Roof::Flat, "Flat"), (Roof::None, "None")] { c |= ui.selectable_value(&mut h.roof, r, name).changed(); } });
        if matches!(h.roof, Roof::Gable | Roof::Hip) { c |= num(ui, &mut h.roof_height, 0.2, 10.0, "Height of the roof"); }
        if h.roof != Roof::None { c |= num(ui, &mut h.eaves, 0.0, 2.0, "Reaches over"); }
        c |= pair(ui, &mut h.door, 0.0, "Door");
        c |= pair(ui, &mut h.window, 0.0, "Windows");
        c |= num(ui, &mut h.every, 0.0, 8.0, "Metres for each window, 0 none");
        ui.horizontal(|ui| { c |= ui.checkbox(&mut h.glass, "Glass").changed(); c |= ui.checkbox(&mut h.stairs, "Stairs").changed(); c |= ui.checkbox(&mut h.beams, "Beams").changed(); c |= ui.checkbox(&mut h.ceiling, "Ceiling").on_hover_text("Below the roof. Without one the uppermost floor is open up to it, and its light is less exact").changed(); });
        for (name, v) in [("Walls", &mut h.wall), ("Beams and frames", &mut h.trim), ("Roof", &mut h.tiles), ("Inside", &mut h.inside)] { c |= color(ui, name, v); }
    } else if let Some(d) = value.downcast_mut::<Dungeon>() {
        ui.horizontal(|ui| { c |= ui.add(DragValue::new(&mut d.seed).prefix("Seed ")).changed(); if ui.button("Another").clicked() { d.seed = d.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % 100_000; c = true; } });
        c |= count(ui, &mut d.rooms, 1, 60, "Rooms");
        c |= count(ui, &mut d.smallest, 2, 20, "Smallest room");
        c |= count(ui, &mut d.largest, 2, 30, "Largest room");
        for (i, name) in ["Squares across", "Squares along"].into_iter().enumerate() { c |= count(ui, &mut d.extent[i], 8, 120, name); }
        c |= count(ui, &mut d.way, 1, 6, "Width of the ways");
        c |= num(ui, &mut d.loops, 0.0, 1.0, "More ways than needed");
        c |= num(ui, &mut d.cell, 0.5, 5.0, "Metres of a square");
        c |= num(ui, &mut d.height, 1.5, 12.0, "Height");
        c |= ui.checkbox(&mut d.ceiling, "Ceiling").changed();
        c |= num(ui, &mut d.lamps, 0.0, 200_000.0, "Lamp in each room");
        c |= color(ui, "Walls", &mut d.wall);
        c |= color(ui, "Floor", &mut d.floor);
        ui.weak("A Pattern with the box \"Rooms\" puts things into its rooms");
    } else if let Some(o) = value.downcast_mut::<Openings>() {
        ui.weak("Pull the blue squares in the level to move them, the white ones to size them");
        let size = me.and_then(|e| world.get::<Block>(e)).map(|b| Vec2::new(b.size.x.max(b.size.z), b.size.y));
        if size.is_none() { ui.colored_label(Color32::from_rgb(255, 130, 110), "Needs a Block on the same object"); }
        let half = size.unwrap_or(Vec2::splat(3.0)) * 0.5;
        let mut gone = None;
        for (i, h) in o.list.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| { ui.label(format!("{}", i + 1)); c |= pair(ui, &mut h.size, 0.1, ""); c |= ui.checkbox(&mut h.glass, "Glass").changed(); if ui.small_button("×").clicked() { gone = Some(i); } });
                ui.horizontal(|ui| { c |= ui.add(Slider::new(&mut h.at.x, -half.x..=half.x).show_value(false)).changed(); c |= ui.add(Slider::new(&mut h.at.y, -half.y..=half.y).show_value(false)).changed(); });
            });
        }
        if let Some(i) = gone { o.list.remove(i); c = true; }
        ui.horizontal(|ui| {
            if ui.button("+ Door").clicked() { let s = Vec2::new(1.0, 2.1).min(half * 1.9); o.list.push(Opening { at: Vec2::new(0.0, s.y * 0.5 - half.y), size: s, glass: false }); c = true; }
            if ui.button("+ Window").clicked() { 
                // The first free piece of the wall from the left.
                let s = Vec2::new(1.0, 1.0).min(half * 1.6);
                let free = |x: f32| !o.list.iter().any(|h| (h.at.x - x).abs() < (h.size.x + s.x) * 0.5 + 0.2 && h.at.y.abs() < (h.size.y + s.y) * 0.5);
                let from = s.x * 0.5 + 0.2 - half.x;
                let x = (0..200).map(|i| from + i as f32 * 0.1).take_while(|x| *x <= half.x - s.x * 0.5).find(|x| free(*x)).unwrap_or(0.0);
                o.list.push(Opening { at: Vec2::new(x, 0.0), size: s, glass: true });
                c = true;
            }
        });
    } else if let Some(b) = value.downcast_mut::<Breakable>() {
        c |= num(ui, &mut b.strength, 0.0, 500.0, "Blow it takes, 0 any");
        ui.weak("A crate of 20 kg that falls 3 m strikes with 150. At 0 only a signal or lost health breaks it");
        c |= signal(ui, world, &mut b.on, "Breaks on signal");
        c |= count(ui, &mut b.pieces, 2, 60, "Pieces");
        c |= num(ui, &mut b.burst, 0.0, 15.0, "They fly apart");
        c |= num(ui, &mut b.keep, 0.0, 60.0, "Gone after, 0 stay");
        let files = assets::sounds(world, ui);
        c |= file(ui, "Sound", "none", &mut b.sound, &files);
        c |= signal(ui, world, &mut b.done, "Then sends");
    } else if let Some(r) = value.downcast_mut::<Rope>() {
        c |= object(ui, world, &mut r.to, "nothing yet", &[], "Tied to");
        c |= num(ui, &mut r.length, 0.0, 30.0, "Metres, 0 fits");
        c |= num(ui, &mut r.thick, 0.005, 0.5, "Thick");
        c |= color(ui, "Color", &mut r.color);
        c |= ui.checkbox(&mut r.chain, "A chain").changed();
        c |= point(ui, &mut r.here, "Tied here");
        c |= point(ui, &mut r.there, "Tied there");
        c |= signal(ui, world, &mut r.cut, "Lets go on signal");
    } else if let Some(h) = value.downcast_mut::<Hinge>() {
        ui.weak("The orange line in the level. Pull the blue square to move it");
        ui.horizontal(|ui| { for (a, name) in [(Vec3::Y, "Upright, like a door"), (Vec3::X, "Across, like a sign"), (Vec3::Z, "Ahead, like a wheel")] { if ui.selectable_label(h.axis == a, name.split(',').next().unwrap()).on_hover_text(name).clicked() { h.axis = a; c = true; } } });
        c |= point(ui, &mut h.point, "Place");
        let mut round = h.limits == Vec2::ZERO;
        if ui.checkbox(&mut round, "Turns all the way round").changed() { h.limits = if round { Vec2::ZERO } else { Vec2::new(-110.0, 110.0) }; c = true; }
        if !round { c |= num(ui, &mut h.limits.x, -180.0, 0.0, "One way"); c |= num(ui, &mut h.limits.y, 0.0, 180.0, "Other way"); }
        c |= num(ui, &mut h.drive, -720.0, 720.0, "Turns by itself, degrees per second");
        c |= num(ui, &mut h.spring, 0.0, 10.0, "Goes back");
        c |= object(ui, world, &mut h.to, "the world", &[], "Hangs on");
        if me.and_then(|e| world.get::<Body>(e)).is_none_or(|b| b.motion != Motion::Loose) { ui.colored_label(Color32::from_rgb(255, 190, 100), "Needs a loose Body on the same object"); }
    } else if let Some(r) = value.downcast_mut::<Room>() {
        ui.weak("As large as the room, and a little into its walls. Light comes through windows and doors, and from lamps. Houses and covered dungeons have this by themselves");
        c |= num(ui, &mut r.fill, 0.0, 2000.0, "Light that is there anyway, lux");
        if r.fill > 0.0 { let mut rgb = r.fill_color.to_srgba().to_f32_array_no_alpha(); if ui.horizontal(|ui| { let x = ui.color_edit_button_rgb(&mut rgb).changed(); ui.label("Its colour"); x }).inner { r.fill_color = Color::srgb_from_array(rgb); c = true; } }
        ui.horizontal(|ui| { ui.label("Size"); for v in r.size.as_mut() { c |= ui.add(egui::DragValue::new(v).speed(0.05).range(0.5..=200.0)).changed(); } });
        ui.weak("Press Refresh to bake the light again");
    } else if let Some(m) = value.downcast_mut::<Mood>() {
        ui.menu_button("Start from…", |ui| for (name, new) in Mood::READY { if ui.button(name).clicked() { *m = Mood { size: m.size, fade: m.fade, everywhere: m.everywhere, on: m.on.clone(), lit: m.lit, ..new() }; c = true; ui.close(); } });
        c |= ui.checkbox(&mut m.everywhere, "In the whole level").changed();
        if !m.everywhere { c |= point(ui, &mut m.size, "Size"); c |= num(ui, &mut m.fade, 0.0, 20.0, "Fades in over metres"); ui.weak("Fly into it to see it"); }
        c |= num(ui, &mut m.brightness, -4.0, 4.0, "Brightness");
        c |= num(ui, &mut m.warmth, -0.5, 0.5, "Cold to warm");
        c |= num(ui, &mut m.tint, -0.5, 0.5, "Green to pink");
        c |= num(ui, &mut m.saturation, 0.0, 2.0, "Colors");
        c |= num(ui, &mut m.contrast, 0.5, 2.0, "Contrast");
        c |= num(ui, &mut m.vignette, 0.0, 1.0, "Dark corners");
        c |= num(ui, &mut m.haze, 0.0, 30.0, "Haze, 1 is as always");
        c |= color(ui, "Color of the haze", &mut m.haze_color);
        c |= signal(ui, world, &mut m.on, "On and off");
        if !m.on.is_empty() { c |= ui.checkbox(&mut m.lit, "On at the start").changed(); }
    } else if let Some(l) = value.downcast_mut::<LookAt>() {
        let bones = me.map(|e| states::bones_of(world, e)).unwrap_or_default();
        c |= bone(ui, &bones, &mut l.bone, "Turns");
        c |= object(ui, world, &mut l.at, "nothing", &["player"], "To look at");
        c |= num(ui, &mut l.range, 0.5, 50.0, "From metres away");
        c |= num(ui, &mut l.most, 0.0, 180.0, "Degrees at most");
        c |= num(ui, &mut l.speed, 0.5, 20.0, "Quickly");
    } else if let Some(f) = value.downcast_mut::<Feet>() {
        let bones = me.map(|e| states::bones_of(world, e)).unwrap_or_default();
        c |= bone(ui, &bones, &mut f.left, "Left foot");
        c |= bone(ui, &bones, &mut f.right, "Right foot");
        c |= num(ui, &mut f.reach, 0.05, 1.0, "Metres up or down");
    } else if let Some(s) = value.downcast_mut::<Swing>() {
        let bones = me.map(|e| states::bones_of(world, e)).unwrap_or_default();
        ui.weak("Hair, tails, coats: everything below each of these bones follows late");
        let mut gone = None;
        for (i, b) in s.bones.iter_mut().enumerate() { ui.push_id(i, |ui| ui.horizontal(|ui| { c |= bone(ui, &bones, b, ""); if ui.small_button("×").clicked() { gone = Some(i); } })); }
        if let Some(i) = gone { s.bones.remove(i); c = true; }
        if ui.button("+ Bone").clicked() { s.bones.push(bones.iter().find(|b| ["hair", "tail", "ear"].iter().any(|w| b.to_lowercase().contains(w))).cloned().unwrap_or_default()); c = true; }
        c |= num(ui, &mut s.stiff, 0.0, 1.0, "Stiff");
        c |= num(ui, &mut s.calm, 0.0, 1.0, "Comes to rest");
        c |= num(ui, &mut s.weight, -10.0, 20.0, "Pulled down");
    } else if let Some(r) = value.downcast_mut::<Ragdoll>() {
        c |= signal(ui, world, &mut r.on, "Falls on signal");
        ui.weak("Also when its health is gone");
        c |= num(ui, &mut r.weight, 1.0, 300.0, "Kilograms");
        c |= num(ui, &mut r.thick, 0.05, 0.6, "Thick limbs");
    } else { return game(value, world, editor, ui); }
    Some(c)
}

/// Items, people, enemies and talks.
fn game(value: &mut dyn Reflect, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> Option<bool> {
    use stillwood_kit::{combat::Grip, doll::{Kind as Body, Top}, items::Sort};
    let me = editor.chosen;
    let mut c = false;
    if let Some(l) = value.downcast_mut::<Loot>() {
        let all = book::names(world);
        c |= book::item(ui, world, &mut l.item, "nothing", &all, "Item");
        ui.horizontal(|ui| { c |= ui.add(DragValue::new(&mut l.count).speed(0.1).range(1..=9999)).changed(); ui.label("How many"); });
        ui.horizontal(|ui| { c |= ui.selectable_value(&mut l.touch, true, "Walked over").changed(); c |= ui.selectable_value(&mut l.touch, false, "Taken with the use key").changed(); });
        c |= ui.checkbox(&mut l.float, "Turns and floats").changed();
        c |= signal(ui, world, &mut l.signal, "Signal when taken");
        if l.item != stillwood_kit::items::COINS && ui.button("Change this item").clicked() { editor.book.show_item(world, &l.item); }
    } else if let Some(h) = value.downcast_mut::<Chest>() {
        c |= book::stacks(ui, world, &mut h.items, true, None);
        let keys = book::sorted(world, Sort::Key);
        c |= book::item(ui, world, &mut h.key, "not locked", &keys, "Key");
        if !h.key.is_empty() { c |= ui.checkbox(&mut h.spend_key, "The key is used up").changed(); }
        c |= signal(ui, world, &mut h.signal, "Signal when opened");
    } else if let Some(k) = value.downcast_mut::<Carries>() {
        let player = me.is_some_and(|e| world.get::<PlayerStart>(e).is_some());
        ui.weak(if player { "The player begins a new game with these" } else { "Left behind when it falls" });
        c |= book::stacks(ui, world, &mut k.items, !player, None);
    } else if let Some(s) = value.downcast_mut::<Shop>() {
        c |= text(ui, &mut s.title, "Shop", "Title");
        c |= book::stacks(ui, world, &mut s.items, false, Some("always"));
        let mut share = s.buys * 100.0;
        if num(ui, &mut share, 0.0, 100.0, "% it pays the player") { s.buys = share / 100.0; c = true; }
        ui.weak("What things cost is in the desk \"Game\"");
        if me.is_some_and(|e| world.get::<Talk>(e).is_some()) { ui.weak("As this one also talks, the box \"Open shop\" of the talk opens it"); }
    } else if let Some(w) = value.downcast_mut::<Workbench>() {
        let mut places: Vec<String> = world.resource::<stillwood_kit::items::Book>().recipes.iter().map(|r| r.place.clone()).filter(|p| !p.is_empty()).collect();
        places.sort(); places.dedup();
        let old = w.place.clone();
        ui.horizontal(|ui| { desk::list(ui, &mut w.place, 156.0, "name", &places); ui.label("Kind of place"); });
        c |= w.place != old;
        let n = world.resource::<stillwood_kit::items::Book>().recipes.iter().filter(|r| r.place.is_empty() || r.place == w.place).count();
        ui.weak(format!("{n} recipes can be made here"));
        if ui.button("Open the recipes").clicked() { editor.book.show(book::Tab::Recipes); }
    } else if let Some(t) = value.downcast_mut::<Talk>() {
        if opens(ui, "Open the desk") && let Some(e) = me { editor.book.open = false; editor.desk.show(e, Of::Talk); }
        ui.weak(match t.sheet.nodes.len() { 0 => "Nothing in it yet".to_string(), n => format!("{n} boxes") });
        c |= text(ui, &mut t.name, "that of the object", "Name");
        let pictures: Vec<String> = assets::pictures(world, ui).into_iter().chain(book::names(world).into_iter().map(|n| format!("item:{n}"))).collect();
        ui.horizontal(|ui| { let old = t.portrait.clone(); desk::choose(ui, &mut t.portrait, 156.0, "none", &pictures); ui.label("Portrait"); c |= t.portrait != old; });
        let sounds = assets::sounds(world, ui);
        c |= file(ui, "Voice", "a plain one", &mut t.voice, &sounds);
        c |= signal(ui, world, &mut t.on, "Also begins on signal");
    } else if let Some(f) = value.downcast_mut::<Foe>() {
        ui.horizontal(|ui| { c |= ui.selectable_value(&mut f.friend, false, "Enemy").changed(); c |= ui.selectable_value(&mut f.friend, true, "Friend").on_hover_text("Fights for the player").changed(); });
        ui.menu_button("Start from…", |ui| for (name, new) in [
            ("Guard", Foe { guard: 40.0, call: 18.0, leash: 25.0, ..default() }), ("Coward", Foe { flee: 45.0, strength: 0.7, pause: 1.6, ..default() }), ("Hunter", Foe { sight: 28.0, hearing: 1.8, search: 20.0, ..default() }),
            ("Berserker", Foe { pause: 0.5, guard: 0.0, strength: 1.3, ..default() }), ("Sleepy", Foe { sight: 7.0, angle: 80.0, hearing: 0.4, call: 4.0, ..default() }), ("Boss", Foe { strength: 1.6, armor: 40.0, guard: 30.0, sight: 30.0, pause: 0.9, ..default() }),
        ] { if ui.button(name).clicked() { *f = Foe { friend: f.friend, weapon: f.weapon.clone(), shield: f.shield.clone(), fall: f.fall.clone(), alarm: f.alarm.clone(), ..new }; c = true; ui.close(); } });
        let (weapons, shields) = (book::sorted(world, Sort::Weapon), book::sorted(world, Sort::Shield));
        c |= book::item(ui, world, &mut f.weapon, "bare hands", &weapons, "Weapon");
        c |= book::item(ui, world, &mut f.shield, "none", &shields, "Shield");
        c |= num(ui, &mut f.strength, 0.1, 3.0, "Strength of its blows");
        c |= num(ui, &mut f.armor, 0.0, 90.0, "% of blows it does not feel");
        c |= num(ui, &mut f.pause, 0.1, 4.0, "Seconds between attacks");
        c |= num(ui, &mut f.guard, 0.0, 100.0, "% it guards in time");
        egui::CollapsingHeader::new("What it notices").default_open(true).show(ui, |ui| {
            c |= num(ui, &mut f.sight, 0.0, 60.0, "Sees so many metres");
            c |= num(ui, &mut f.angle, 10.0, 360.0, "Degrees from side to side");
            c |= num(ui, &mut f.hearing, 0.0, 3.0, "Hears. 1 is usual, 0 is deaf");
            c |= num(ui, &mut f.call, 0.0, 60.0, "Calls others within metres");
            c |= signal(ui, world, &mut f.alarm, "Signal when it notices");
        });
        egui::CollapsingHeader::new("When it gives up").show(ui, |ui| {
            c |= num(ui, &mut f.flee, 0.0, 100.0, "% of health at which it flees");
            c |= num(ui, &mut f.search, 0.0, 60.0, "Seconds it searches");
            c |= num(ui, &mut f.leash, 0.0, 100.0, "Metres it follows. 0 is anywhere");
        });
        let clips = me.map(|e| states::clips_of(world, e)).unwrap_or_default();
        if !clips.is_empty() { c |= file(ui, "Animation when it falls", "found by itself", &mut f.fall, &clips); }
        ui.weak("Its health and how fast it runs are in Health and Walker. The places in Npc are its patrol");
    } else if let Some(g) = value.downcast_mut::<Grip>() {
        let bones = me.map(|e| states::bones_of(world, e)).unwrap_or_default();
        c |= bone(ui, &bones, &mut g.bone, "Bone of the hand");
        c |= point(ui, &mut g.at, "Moved");
        c |= point(ui, &mut g.turn, "Turned, degrees");
        ui.weak("How weapons lie in the hand of a model");
    } else if let Some(d) = value.downcast_mut::<Doll>() {
        ui.horizontal(|ui| for (k, name, new) in [(Body::Person, "Person", Doll::default()), (Body::Skeleton, "Skeleton", Doll::skeleton()), (Body::Robot, "Robot", Doll::robot()), (Body::Brute, "Brute", Doll::brute())] { if ui.selectable_label(d.kind == k, name).clicked() && d.kind != k { *d = new; c = true; } });
        if d.kind == Body::Person && ui.button("Someone else").on_hover_text("Another person by chance").clicked() {
            let seed: u32 = ui.data_mut(|m| { let n = m.get_temp_mut_or(egui::Id::new("someone"), me.map_or(1, |e| e.index_u32() * 31)); *n = n.wrapping_add(1); *n });
            *d = Doll::someone(seed); c = true;
        }
        c |= color(ui, if d.kind == Body::Robot { "Plates" } else { "Shirt" }, &mut d.shirt);
        c |= color(ui, "Legs", &mut d.legs);
        c |= color(ui, match d.kind { Body::Skeleton => "Bones", Body::Robot => "Metal", _ => "Skin" }, &mut d.skin);
        egui::ComboBox::from_label("On the head").selected_text(top_name(d.top)).show_ui(ui, |ui| for t in [Top::None, Top::Short, Top::Long, Top::Hat, Top::Hood, Top::Helmet, Top::Crown] { c |= ui.selectable_value(&mut d.top, t, top_name(t)).changed(); });
        c |= color(ui, if d.kind == Body::Robot { "Eyes" } else { "Its color" }, &mut d.hair);
        c |= num(ui, &mut d.bulk, 0.6, 2.0, "Broad");
        c |= ui.checkbox(&mut d.coat, "A long coat").changed();
        ui.weak("A figure that walks, fights and talks by itself, for as long as there is no model. How tall it is comes from Walker");
    } else { return None; }
    Some(c)
}
fn top_name(t: stillwood_kit::doll::Top) -> &'static str { use stillwood_kit::doll::Top::*; match t { None => "nothing", Short => "short hair", Long => "long hair", Hat => "hat", Hood => "hood", Helmet => "helmet", Crown => "crown" } }

fn press(world: &mut World, e: Entity, along: &Along) -> bool {
    let Some(line) = world.get::<Line>(e).cloned() else { return false };
    let mut done = false;
    for (mut t, mut f, place) in world.query::<(&mut Terrain, &mut Field, &Transform)>().iter_mut(world) {
        let before = f.heights.clone();
        paths::press(&mut f, place.translation, &line, along);
        if f.heights != before { f.write(&mut t); done = true; }
    }
    done
}

fn effect(f: &mut Effect, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> bool {
    let mut c = false;
    ui.horizontal(|ui| {
        if ui.button("▶ Try").on_hover_text("Play it here. Shaking, slow motion, harm and flying pieces are for the game").clicked() && let Some(place) = editor.chosen.and_then(|e| world.get::<Transform>(e).copied()) { effects::play(world, f, place, None); }
        ui.menu_button("Start from…", |ui| for (name, new) in Effect::READY { if ui.button(name).clicked() { *f = Effect { on: f.on.clone(), ..new() }; c = true; ui.close(); } });
    });
    c |= signal(ui, world, &mut f.on, "On signal");
    if f.on.is_empty() { c |= num(ui, &mut f.every, 0.0, 30.0, "Again after, 0 once"); }
    // When each part begins, at a glance.
    let long = f.length().max(0.5) * 1.15;
    if f.parts.len() > 1 {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0 + f.parts.len() as f32 * 6.0), Sense::hover());
        ui.painter().rect_filled(area, 3.0, Color32::from_rgb(24, 25, 28));
        for (i, p) in f.parts.iter().enumerate() { let x = area.min.x + 4.0 + p.after / long * (area.width() - 8.0); let y = area.min.y + 5.0 + i as f32 * 6.0; ui.painter().line_segment([pos2(x, y), pos2((x + 26.0).min(area.max.x - 2.0), y)], Stroke::new(3.5, hue(i))); }
    }
    let (mut gone, mut twice) = (None, None);
    let (pictures, sounds) = (assets::pictures(world, ui), assets::sounds(world, ui));
    for (i, p) in f.parts.iter_mut().enumerate() {
        let title = format!("{}   {:.2} s", p.what.title(), p.after);
        egui::CollapsingHeader::new(egui::RichText::new(title).color(hue(i))).id_salt(("part", i)).show(ui, |ui| {
            c |= num(ui, &mut p.after, 0.0, 5.0, "Seconds after the start");
            c |= point(ui, &mut p.at, "Metres away");
            match &mut p.what {
                Part::Particles { emitter: m, seconds } => { c |= num(ui, seconds, 0.0, 10.0, "Goes on for seconds"); c |= emitter(m, &pictures, ui, false); }
                Part::Flash { color: k, lumens, range, seconds } => { c |= color(ui, "Color", k); let mut l = *lumens / 1000.0; if num(ui, &mut l, 0.0, 3000.0, "Thousand lumens") { *lumens = l * 1000.0; c = true; } c |= num(ui, range, 0.5, 60.0, "Range"); c |= num(ui, seconds, 0.02, 5.0, "Seconds"); }
                Part::Ring { color: k, size, seconds, upright } => { c |= color(ui, "Color", k); c |= num(ui, size, 0.1, 40.0, "Metres across"); c |= num(ui, seconds, 0.05, 5.0, "Seconds"); c |= ui.checkbox(upright, "Stands upright").changed(); }
                Part::Mark { picture, color: k, size, seconds } => { c |= file(ui, "Picture", "a soft spot", picture, &pictures); c |= color(ui, "Color", k); c |= num(ui, size, 0.1, 20.0, "Metres across"); c |= num(ui, seconds, 0.0, 120.0, "Seconds, 0 stays"); }
                Part::Sound { file: s, volume } => { c |= file(ui, "File", "none", s, &sounds); c |= num(ui, volume, 0.0, 2.0, "Loudness"); }
                Part::Shake { metres, seconds } => { c |= num(ui, metres, 0.0, 1.0, "Metres"); c |= num(ui, seconds, 0.05, 5.0, "Seconds"); }
                Part::Slow { speed, seconds } => { c |= num(ui, speed, 0.02, 2.0, "Speed, 1 is as always"); c |= num(ui, seconds, 0.02, 5.0, "Seconds"); }
                Part::Debris { count: n, size, speed, color: k, seconds } => { c |= count(ui, n, 1, 80, "Pieces"); c |= num(ui, size, 0.02, 1.0, "Size"); c |= num(ui, speed, 0.0, 25.0, "Speed"); c |= color(ui, "Color", k); c |= num(ui, seconds, 0.5, 30.0, "Seconds"); }
                Part::Blast { radius, speed, harm } => { c |= num(ui, radius, 0.5, 30.0, "Metres around"); c |= num(ui, speed, 0.0, 40.0, "Pushes away"); c |= num(ui, harm, 0.0, 200.0, "Harm in the middle"); }
                Part::Signal { name } => { c |= text(ui, name, "name", "Sends"); }
            }
            ui.horizontal(|ui| { if ui.small_button("Copy").clicked() { twice = Some(i); } if ui.small_button("Remove").clicked() { gone = Some(i); } });
        });
    }
    if let Some(i) = twice { let p = f.parts[i].clone(); f.parts.insert(i + 1, p); c = true; }
    if let Some(i) = gone { f.parts.remove(i); c = true; }
    ui.menu_button("+ Part", |ui| for (name, new) in Part::ALL { if ui.button(name).clicked() { f.parts.push(Piece { what: new(), ..default() }); c = true; ui.close(); } });
    c
}
fn hue(i: usize) -> Color32 { [(255, 170, 80), (120, 190, 255), (150, 220, 120), (240, 130, 150), (200, 160, 255), (240, 220, 110)].map(|(r, g, b)| Color32::from_rgb(r, g, b))[i % 6] }

/// How a particle changes over its life: points on a line, each with a size and a colour.
pub fn life(m: &mut Emitter, ui: &mut egui::Ui) -> bool {
    let mut c = false;
    let mut on = !m.life_line.is_empty();
    if ui.checkbox(&mut on, "More moments between start and end").on_hover_text("Size and color at any number of points of a particle's life").changed() {
        m.life_line = if on { vec![Stop { at: 0.0, size: m.size.x, color: m.color }, { let (size, color) = m.look(0.5); Stop { at: 0.5, size, color: color.into() } }, Stop { at: 1.0, size: m.size.y, color: m.end_color }] } else { vec![] };
        c = true;
    }
    if m.life_line.is_empty() { return c; }
    let id = ui.id().with("moment");
    let mut picked: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0).min(m.life_line.len() - 1);
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 74.0), Sense::click_and_drag());
    let paint = ui.painter().with_clip_rect(area.expand(6.0));
    paint.rect_filled(area, 3.0, Color32::from_rgb(24, 25, 28));
    // The colours, as far up as the particle is large.
    let most = m.life_line.iter().map(|s| s.size).fold(0.01, f32::max) * 1.15;
    let (x, y) = (|t: f32| area.min.x + t * area.width(), |s: f32| area.max.y - s / most * area.height());
    const N: usize = 72;
    for i in 0..N {
        let (size, color) = m.look((i as f32 + 0.5) / N as f32);
        let k = Color::from(color).to_srgba();
        // Over a dark ground, as see-through as it is.
        let mix = |v: f32| ((v.clamp(0.0, 1.0) * k.alpha + 0.14 * (1.0 - k.alpha)) * 255.0) as u8;
        paint.rect_filled(egui::Rect::from_min_max(pos2(x(i as f32 / N as f32), y(size)), pos2(x((i + 1) as f32 / N as f32) + 0.5, area.max.y)), 0.0, Color32::from_rgb(mix(k.red), mix(k.green), mix(k.blue)));
    }
    let line: Vec<egui::Pos2> = m.life_line.iter().map(|s| pos2(x(s.at), y(s.size))).collect();
    paint.add(egui::Shape::line(line.clone(), Stroke::new(1.5, Color32::from_white_alpha(170))));
    if let Some(p) = r.interact_pointer_pos() {
        let near = line.iter().enumerate().map(|(i, q)| (i, q.distance(p))).min_by(|a, b| a.1.total_cmp(&b.1));
        if ui.input(|i| i.pointer.primary_pressed()) { if let Some((i, d)) = near && d < 14.0 { picked = i; } }
        else if r.double_clicked() && near.is_none_or(|n| n.1 > 14.0) {
            let at = ((p.x - area.min.x) / area.width()).clamp(0.01, 0.99);
            let (size, color) = m.look(at);
            let i = m.life_line.iter().position(|s| s.at > at).unwrap_or(m.life_line.len());
            m.life_line.insert(i, Stop { at, size, color: color.into() });
            (picked, c) = (i, true);
        } else if r.dragged() && r.drag_delta() != egui::Vec2::ZERO {
            // Between its neighbours; the first and the last stay at their ends.
            let n = m.life_line.len();
            let (low, high) = (if picked == 0 { 0.0 } else { m.life_line[picked - 1].at + 0.01 }, if picked + 1 >= n { 1.0 } else { m.life_line[picked + 1].at - 0.01 });
            let s = &mut m.life_line[picked];
            if picked > 0 && picked + 1 < n { s.at = ((p.x - area.min.x) / area.width()).clamp(low, high.max(low)); }
            // By how far the hand moved, as the scale follows the largest.
            s.size = (s.size - r.drag_delta().y / area.height() * most).max(0.0);
            c = true;
        }
    }
    for (i, p) in line.iter().enumerate() { paint.circle(*p, if i == picked { 6.0 } else { 4.5 }, if i == picked { Color32::from_rgb(255, 190, 90) } else { Color32::WHITE }, Stroke::new(1.0, Color32::BLACK)); }
    ui.data_mut(|d| d.insert_temp(id, picked));
    let many = m.life_line.len();
    let s = &mut m.life_line[picked];
    let mut gone = false;
    ui.horizontal(|ui| { c |= color(ui, "", &mut s.color); c |= ui.add(DragValue::new(&mut s.size).speed(0.01).range(0.0..=50.0).suffix(" m")).changed(); ui.weak("Double-click adds a point"); gone = many > 2 && ui.small_button("×").clicked(); });
    if gone { m.life_line.remove(picked); c = true; }
    c
}
