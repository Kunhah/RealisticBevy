//! Ready-made things for flat levels. They use the pictures that the editor puts into `textures/starter` with the first
//! flat level, and are plain shapes without them.
use super::{FlatView, Flipbook, Parallax, Picture, play::{Aim, Checkpoint, Count, Pickup, Shooter}, tiles::{Ledge, Tiles}, walk::{Clip, Critter, Hero, Moves, Seen, Walk2d}};
use crate::{logic::{Harm, Health, Mover, Usable, Way, Zone}, physics::Body, screen::ShowScreen};
use bevy::prelude::*;
use stillwood::Engine;

pub const FOLDER: &str = "textures/starter";

/// One of the starter pictures, if the game has it.
fn art(e: &EntityWorldMut, name: &str) -> String {
    let file = format!("{FOLDER}/{name}.png");
    e.world().get_resource::<Engine>().filter(|g| g.assets.join(&file).exists()).map(|_| file).unwrap_or_default()
}
/// A picture from a sheet, or this colour without it.
fn drawn(e: &EntityWorldMut, name: &str, (columns, rows, frame): (u32, u32, u32), size: Vec2, color: Color, layer: i32) -> Picture {
    let file = art(e, name);
    if file.is_empty() { Picture { size, color, layer, ..default() } } else { Picture { file, columns, rows, frame, size, layer, ..default() } }
}
/// The sheet of tiles: 8 by 8.
const SHEET: u32 = 8;
fn tile(e: &EntityWorldMut, frame: u32, size: Vec2, color: Color, layer: i32) -> Picture { drawn(e, "tiles", (SHEET, SHEET, frame), size, color, layer) }

/// What the frames of the starter sheets are.
pub fn hero_moves(seen: Seen) -> Moves {
    let no = Clip::default();
    match seen {
        Seen::Side => Moves { stand: Clip::new(0, 2, 2.0), walk: Clip::new(2, 4, 12.0), rise: Clip::new(6, 1, 1.0), fall: Clip::new(7, 1, 1.0), ..default() },
        Seen::Above => Moves { stand: Clip::new(0, 1, 1.0), walk: Clip::new(0, 4, 9.0), rise: no, fall: no, stand_down: Clip::new(4, 1, 1.0), walk_down: Clip::new(4, 4, 9.0), stand_up: Clip::new(8, 1, 1.0), walk_up: Clip::new(8, 4, 9.0), springy: false },
    }
}
const BLUE: Color = Color::srgb(0.25, 0.5, 0.95);
const RED: Color = Color::srgb(0.85, 0.28, 0.3);
const GOLD: Color = Color::srgb(1.0, 0.8, 0.2);
const WOOD: Color = Color::srgb(0.62, 0.42, 0.25);
const GREY: Color = Color::srgb(0.5, 0.53, 0.6);

pub fn hero(e: &mut EntityWorldMut, seen: Seen) {
    let picture = match seen { Seen::Side => drawn(e, "hero", (8, 1, 0), Vec2::ONE, BLUE, 3), Seen::Above => Picture { standing: true, ..drawn(e, "hero_above", (4, 3, 4), Vec2::ONE, BLUE, 3) } };
    let moves = !picture.file.is_empty();
    e.insert((picture, Hero::default(), Health::default(), Walk2d { seen, size: if seen == Seen::Side { Vec2::new(0.6, 0.94) } else { Vec2::new(0.6, 0.6) }, speed: if seen == Seen::Side { 6.5 } else { 5.0 }, ..default() }));
    if moves { e.insert(hero_moves(seen)); }
}
pub fn critter(e: &mut EntityWorldMut, seen: Seen) {
    let picture = Picture { standing: seen == Seen::Above, ..drawn(e, "slime", (4, 1, 0), Vec2::ONE, RED, 3) };
    let moves = !picture.file.is_empty();
    e.insert((picture, Critter { sight: if seen == Seen::Above { 5.0 } else { 0.0 }, ..default() }, Health::default(), Walk2d { seen, size: Vec2::new(0.8, 0.6), speed: 1.8, jump: 0.0, ..default() }));
    if moves { e.insert(Moves { stand: Clip::new(0, 2, 3.0), walk: Clip::new(0, 4, 7.0), ..default() }); }
}
pub fn coin(e: &mut EntityWorldMut) {
    let picture = Picture { round: true, ..drawn(e, "coin", (4, 1, 0), Vec2::splat(0.8), GOLD, 2) };
    let turns = !picture.file.is_empty();
    e.insert((picture, Pickup::default()));
    if turns { e.insert(Flipbook { count: 4, speed: 7.0, ..default() }); }
}

/// Name, and what it is made of.
pub const READY: [(&str, fn(&mut EntityWorldMut)); 21] = [
    ("Flat view", |e| { e.insert(FlatView::default()); }),
    ("Tiles", |e| { let file = art(e, "tiles"); e.insert(Tiles { file, ..default() }); }),
    ("Picture", |e| { e.insert(Picture::default()); }),
    ("Backdrop", |e| { let p = Picture { size: Vec2::new(40.0, 10.0), layer: -10, repeat: Vec2::new(2.0, 1.0), ..drawn(e, "hills", (1, 1, 0), Vec2::ONE, Color::srgb(0.45, 0.7, 0.6), -10) }; e.insert((p, Parallax { follow: Vec2::new(0.6, 0.9) })); }),
    ("Hero", |e| hero(e, Seen::Side)),
    ("Hero from above", |e| hero(e, Seen::Above)),
    ("Critter", |e| critter(e, Seen::Side)),
    ("Critter from above", |e| critter(e, Seen::Above)),
    ("Coin", |e| coin(e)),
    ("Heart", |e| { let p = drawn(e, "heart", (1, 1, 0), Vec2::splat(0.8), Color::srgb(1.0, 0.3, 0.4), 2); e.insert((p, Pickup { number: String::new(), heal: 34.0, ..default() })); }),
    ("Spikes", |e| { let p = tile(e, 48, Vec2::ONE, GREY, 1); e.insert((p, Zone { size: Vec3::new(0.7, 0.5, 1.0), ..default() }, Harm { per_second: 5000.0 })); }),
    ("Crate", |e| { let p = tile(e, 49, Vec2::ONE, WOOD, 2); e.insert((p, Body { friction: 0.4, density: 60.0, ..Body::loose() })); }),
    ("Moving platform", |e| { let p = Picture { size: Vec2::new(3.0, 0.5), color: WOOD, layer: 1, ..default() }; e.insert((p, Body::driven(), Ledge, Mover { offset: Vec3::X * 5.0, seconds: 3.0, wait: 0.6, way: Way::Loop, ..default() })); }),
    ("Gate", |e| { let p = tile(e, 52, Vec2::new(1.0, 2.0), WOOD, 1); e.insert((p, Body::driven(), Mover { on: "gate".into(), offset: Vec3::Y * 2.0, seconds: 0.6, ..default() })); }),
    ("Lever", |e| { let p = tile(e, 53, Vec2::ONE, GREY, 1); e.insert((p, Usable { prompt: "Pull".into(), signal: "gate".into(), ..default() })); }),
    ("Checkpoint", |e| { let p = tile(e, 54, Vec2::ONE, Color::srgb(0.3, 0.8, 0.4), 1); e.insert((p, Zone { size: Vec3::new(1.0, 2.0, 1.0), ..default() }, Checkpoint)); }),
    ("Exit", |e| { let p = tile(e, 55, Vec2::new(1.0, 1.0), Color::srgb(0.55, 0.4, 0.9), 1); e.insert((p, Zone { size: Vec3::new(0.6, 1.0, 1.0), enter: "exit".into(), ..default() }, crate::logic::Goto { on: "exit".into(), level: String::new() })); }),
    ("Turret", |e| { let p = Picture { size: Vec2::splat(0.9), color: GREY, round: true, layer: 2, ..default() }; e.insert((p, Body::default(), Health::default(), Shooter { aim: Aim::Hero, every: 1.4, speed: 7.0, reach: 9.0, harm: 25.0, color: Color::srgb(1.0, 0.45, 0.3), ..default() })); }),
    ("Tower", |e| { let p = Picture { size: Vec2::splat(1.0), color: Color::srgb(0.35, 0.55, 0.75), layer: 2, ..default() }; e.insert((p, Shooter { aim: Aim::Critter, friendly: true, every: 0.8, reach: 5.0, ..default() })); }),
    ("Screen", |e| { e.insert(ShowScreen::default()); }),
    ("Counter", |e| { e.insert(Count::default()); }),
];
