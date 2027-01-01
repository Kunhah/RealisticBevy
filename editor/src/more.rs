//! Panels for water, weather, ways to get about, things to ride, and music.
use crate::{Editor, LevelKind, assets, parts::{num, pair, point, signal}, widgets::{color, file}};
use bevy::prelude::*;
use bevy_egui::egui;
use stillwood::prelude::*;
use stillwood_kit::{face::FEELINGS, lake, moves::Rungs, prelude::*, region, terrain::Field, vehicle::Sort};

/// A lake, a weather and so on "like one of these".
fn start<T: Clone>(ui: &mut egui::Ui, list: &[(&str, fn() -> T)], v: &mut T, keep: impl Fn(&T, &mut T)) -> bool {
    let mut c = false;
    ui.menu_button("Start from…", |ui| for (name, new) in list { if ui.button(*name).clicked() { let mut n = new(); keep(v, &mut n); *v = n; c = true; ui.close(); } });
    c
}

pub fn draw(value: &mut dyn Reflect, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> Option<bool> {
    let me = editor.chosen;
    let mut c = false;
    if let Some(l) = value.downcast_mut::<Lake>() {
        c |= pair(ui, &mut l.size, 0.5, "Size");
        c |= num(ui, &mut l.depth, 0.3, 40.0, "Deep");
        c |= ui.checkbox(&mut l.round, "Round").changed();
        c |= num(ui, &mut l.current, 0.0, 6.0, "Carries along, metres per second");
        c |= color(ui, "Color", &mut l.color);
        if ui.button("Dig it into the ground").on_hover_text("Makes a bed with banks. Undo brings the ground back").clicked() && let Some(place) = me.and_then(|e| world.get::<Transform>(e)).copied() {
            let mut done = false;
            for (mut t, mut f, at) in world.query_filtered::<(&mut Terrain, &mut Field, &Transform), Without<Unsaved>>().iter_mut(world) {
                let before = f.heights.clone();
                lake::dig(&mut f, at.translation, l, &place);
                if f.heights != before { f.write(&mut t); done = true; }
            }
            editor.say(if done { "The ground makes room for the water" } else { "There is no ground of this editor below it" });
        }
        ui.weak("Who falls in swims, light things float, and boats ride on it");
    } else if let Some(l) = value.downcast_mut::<Ladder>() {
        ui.horizontal(|ui| for (r, name) in [(Rungs::Wood, "Wood"), (Rungs::Metal, "Metal"), (Rungs::Vines, "Vines"), (Rungs::None, "Unseen")] { c |= ui.selectable_value(&mut l.look, r, name).changed(); });
        c |= num(ui, &mut l.height, 0.5, 30.0, "High");
        c |= num(ui, &mut l.width, 0.3, 10.0, "Wide");
        if l.look != Rungs::None { c |= color(ui, "Color", &mut l.color); }
        ui.weak("Climbed from its blue side, by walking against it");
    } else if let Some(u) = value.downcast_mut::<Updraft>() {
        c |= point(ui, &mut u.size, "Size");
        c |= num(ui, &mut u.speed, 0.0, 20.0, "Lifts, metres per second");
        ui.weak("Carries players who glide");
    } else if let Some(s) = value.downcast_mut::<Skills>() {
        c |= ui.checkbox(&mut s.ledges, "Pulls up on ledges").on_hover_text("From a jump against something not much higher than the player").changed();
        c |= ui.checkbox(&mut s.walls, "Climbs any wall").on_hover_text("From a jump against it").changed();
        c |= ui.checkbox(&mut s.glide, "Glides").on_hover_text("Jump again in the air").changed();
        if s.walls || s.glide { c |= num(ui, &mut s.stamina, 0.0, 60.0, "Seconds until tired, 0 never"); }
        c |= num(ui, &mut s.breath, 0.0, 120.0, "Seconds under water, 0 without end");
        if me.is_some_and(|e| world.get::<PlayerStart>(e).is_none()) { ui.weak("Belongs on the player start"); }
    } else if let Some(v) = value.downcast_mut::<Vehicle>() {
        ui.horizontal(|ui| for (s, name, new) in [(Sort::Car, "Car", Vehicle::car as fn() -> Vehicle), (Sort::Boat, "Boat", Vehicle::boat), (Sort::Horse, "Horse", Vehicle::horse)] { if ui.selectable_label(v.sort == s, name).clicked() && v.sort != s { *v = new(); c = true; } });
        if v.sort != Sort::Horse {
            c |= num(ui, &mut v.speed, 1.0, 60.0, "Metres per second");
            c |= num(ui, &mut v.power, 0.5, 20.0, "Gets faster");
            c |= num(ui, &mut v.turn, 5.0, 90.0, if v.sort == Sort::Car { "Wheels turn, degrees" } else { "Turns, degrees per second" });
        } else { c |= num(ui, &mut v.turn, 30.0, 360.0, "Turns, degrees per second"); ui.weak("Its speed is in Walker on the same object"); }
        c |= point(ui, &mut v.seat, "Seat");
        c |= color(ui, "Color", &mut v.color);
        c |= color(ui, "Second color", &mut v.second);
        ui.weak("With a model in Placed, that is shown instead. It should look toward +Z");
    } else if let Some(w) = value.downcast_mut::<Weather>() {
        c |= start(ui, &Weather::READY, w, |old, new| { new.on = old.on.clone(); new.lit = old.lit; new.seconds = old.seconds; });
        for (v, name) in [(&mut w.clouds, "Clouds"), (&mut w.rain, "Rain"), (&mut w.snow, "Snow"), (&mut w.fog, "Fog"), (&mut w.storm, "Lightning")] { c |= ui.add(egui::Slider::new(v, 0.0..=1.0).max_decimals(2).text(name)).changed(); }
        c |= num(ui, &mut w.wind, 0.0, 25.0, "Wind, metres per second");
        c |= ui.checkbox(&mut w.heard, "Rain, wind and thunder are heard").changed();
        ui.separator();
        c |= ui.checkbox(&mut w.lit, "From the start").on_hover_text("If several have this, the first one counts").changed();
        c |= signal(ui, world, &mut w.on, "Comes at signal");
        c |= num(ui, &mut w.seconds, 0.5, 120.0, "Seconds until it has come");
        ui.weak("Turn the object to turn the wind");
    } else if let Some(m) = value.downcast_mut::<Music>() {
        let files = assets::sounds(world, ui);
        c |= file(ui, "While all is quiet", "none", &mut m.calm, &files);
        c |= file(ui, "In a fight", "the same", &mut m.danger, &files);
        c |= num(ui, &mut m.volume, 0.0, 1.5, "Loudness");
        c |= num(ui, &mut m.fade, 0.1, 10.0, "Seconds from one to the other");
        c |= num(ui, &mut m.hold, 0.0, 30.0, "Seconds it stays tense");
    } else if let Some(f) = value.downcast_mut::<Face>() {
        egui::ComboBox::from_label("Feels").selected_text(FEELINGS[f.feeling as usize]).show_ui(ui, |ui| for (v, name) in Feeling::ALL.into_iter().zip(FEELINGS) { c |= ui.selectable_value(&mut f.feeling, v, name).changed(); });
        c |= ui.add(egui::Slider::new(&mut f.strength, 0.0..=1.0).max_decimals(2).text("How much")).changed();
        c |= ui.checkbox(&mut f.blinks, "Blinks").changed();
        if let Some(e) = me && world.get::<Doll>(e).is_none() {
            let n = stillwood_kit::face::abilities(world, e);
            ui.weak(if n == 0 { "This model has nothing in its face that can move. It needs morph targets with names such as smile, blink or jawOpen".to_string() } else { format!("{n} parts of its face can move") });
        }
        ui.weak("Talks and scripts change it for a while");
    } else if let Some(r) = value.downcast_mut::<Region>() {
        let own = world.resource::<Level>().path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let levels: Vec<String> = assets::levels(world).into_iter().filter(|l| *l != own).collect();
        if file(ui, "Level", "none", &mut r.level, &levels) { c = true; if let Some(s) = region::measure(world, &r.level) { r.size = s; } }
        c |= pair(ui, &mut r.size, 1.0, "Size");
        c |= num(ui, &mut r.near, 5.0, 300.0, "Comes when this near");
        c |= ui.checkbox(&mut r.far, "Its ground is seen from afar").changed();
        let Some(e) = me else { return Some(c) };
        if r.level.is_empty() {
            ui.label("Make a new part beside the ground, toward");
            ui.horizontal(|ui| for (name, side) in [("− X", IVec2::NEG_X), ("+ X", IVec2::X), ("− Z", IVec2::NEG_Y), ("+ Z", IVec2::Y)] {
                if ui.button(name).clicked() { editor.later(move |world| match region::make_beside(world, e, side) { Ok(n) => { crate::history::commit(world); format!("Made the level '{n}'. Its edges fit the ground here") } Err(e) => e }); }
            });
        } else {
            let level = r.level.clone();
            ui.horizontal(|ui| {
                if ui.button("Open this part").on_hover_text("To change it. This level is under Level as before").clicked() { crate::panels::leave(world, editor, level, LevelKind::Deep); }
                if ui.button("Fit its edges").on_hover_text("Bends its ground so that it meets the grounds around it. This changes its file").clicked() { editor.later(move |world| match region::fit(world, e) { Ok(()) => "The edges fit".into(), Err(e) => e }); }
            });
        }
        ui.weak("Another level as a part of this world. Its player starts, sun, weather and music are left out");
    } else { return None; }
    Some(c)
}
