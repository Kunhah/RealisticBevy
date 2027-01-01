//! Ready-made screens and pieces of them.
use crate::art;
use bevy::prelude::*;
use stillwood_kit::screen::{Act, Align, Enter, Kind, Layout, Part, Screen};

pub const STARTERS: [&str; 8] = ["Empty", "Main menu", "Pause menu", "Display", "Game over", "Dialogue", "Options", "Inventory"];
/// The palette: a sign, a name, and what it adds.
pub const PIECES: [(&str, &str, fn() -> Part); 21] = [
    ("▭", "Box", || Part { name: "Box".into(), size: Vec2::new(320.0, 200.0), back: PANEL, radius: 10.0, ..default() }),
    ("T", "Text", || text("Text", 24.0)),
    ("🖼", "Picture", || Part { name: "Picture".into(), kind: Kind::Picture, size: Vec2::splat(96.0), ..default() }),
    ("⏺", "Button", || button("Button", vec![])),
    ("▬", "Bar", || Part { name: "Bar".into(), kind: Kind::Bar, size: Vec2::new(240.0, 20.0), back: DARK, color: ACCENT, radius: 6.0, pad: 3.0, value: "coins".into(), most: "10".into(), ..default() }),
    ("⬌", "Slider", || slider("setting:volume", 0.0, "1")),
    ("☑", "Switch", || switch("")),
    ("⌨", "Text field", || Part { name: "Text field".into(), kind: Kind::Field, size: Vec2::new(300.0, 44.0), back: DARK, border: 1.0, edge: LINE, radius: 6.0, pad: 10.0, align: Align::Start, text: "Type here".into(), value: "name".into(), ..default() }),
    ("☰", "Column", || Part { name: "Column".into(), layout: Layout::Column, gap: 10.0, pad: 12.0, size: Vec2::new(280.0, 260.0), ..default() }),
    ("▥", "Row", || Part { name: "Row".into(), layout: Layout::Row, gap: 10.0, pad: 12.0, size: Vec2::new(420.0, 72.0), ..default() }),
    ("▦", "Grid", || Part { name: "Grid".into(), layout: Layout::Grid(4), gap: 8.0, pad: 12.0, parts: (0..8).map(|_| slot()).collect(), ..default() }),
    ("H", "Title", || Part { name: "Title".into(), shadow: true, ..text("Title", 64.0) }),
    ("❤", "Health bar", health),
    ("🔢", "Counter", counter),
    ("▤", "Menu buttons", || column("Buttons", vec![button("Play", vec![Act::NewGame(String::new())]), button("Settings", vec![Act::Settings]), button("Quit", vec![Act::Quit])])),
    ("⬌", "Slider with name", || row("Volume", slider("setting:volume", 0.0, "1"))),
    ("🔘", "Switch with name", || row("Switch", switch(""))),
    ("🔤", "Language button", || Part { name: "Language button".into(), ..button("Language: {language}", vec![Act::Signal("language:next".into())]) }),
    ("💬", "Speech", speech),
    ("E", "Key hint", || Part { name: "Key hint".into(), layout: Layout::Row, gap: 8.0, parts: vec![
        Part { name: "Key".into(), back: Color::srgba(1.0, 1.0, 1.0, 0.92), radius: 5.0, pad: 6.0, parts: vec![Part { color: Color::srgb(0.08, 0.09, 0.11), ..text("{key:use}", 18.0) }], layout: Layout::Row, ..default() }, Part { shadow: true, ..text("Use", 20.0) },
    ], ..default() }),
    ("▩", "Dark frame", || Part { name: "Dark frame".into(), fill: (true, true), at: Vec2::splat(40.0), back: PANEL, radius: 14.0, ..default() }),
];

const PANEL: Color = Color::srgba(0.07, 0.085, 0.11, 0.9);
const DARK: Color = Color::srgba(0.02, 0.03, 0.045, 0.75);
const PLAIN: Color = Color::srgba(0.17, 0.21, 0.28, 0.95);
const ACCENT: Color = Color::srgb(1.0, 0.72, 0.28);
const LIT: Color = Color::srgb(0.78, 0.45, 0.12);
const LINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.25);
const PALE: Color = Color::srgb(0.93, 0.94, 0.96);

fn text(words: &str, size: f32) -> Part { Part { name: words.into(), kind: Kind::Text, text: words.into(), text_size: size, color: PALE, ..default() } }
fn button(words: &str, acts: Vec<Act>) -> Part { Part { name: words.into(), kind: Kind::Button, text: words.into(), size: Vec2::new(260.0, 48.0), back: PLAIN, lit: LIT, radius: 8.0, color: PALE, text_size: 22.0, acts, ..default() } }
fn column(name: &str, parts: Vec<Part>) -> Part { Part { name: name.into(), layout: Layout::Column, gap: 10.0, parts, ..default() } }
fn slider(value: &str, least: f32, most: &str) -> Part { Part { name: "Slider".into(), kind: Kind::Slider, size: Vec2::new(240.0, 10.0), back: DARK, color: ACCENT, radius: 5.0, value: value.into(), least, most: most.into(), ..default() } }
fn switch(value: &str) -> Part { Part { name: "Switch".into(), kind: Kind::Switch, size: Vec2::splat(30.0), back: DARK, border: 1.0, edge: LINE, color: ACCENT, radius: 6.0, value: value.into(), ..default() } }
fn slot() -> Part { Part { name: "Slot".into(), size: Vec2::splat(72.0), back: DARK, border: 1.0, edge: LINE, radius: 8.0, ..default() } }
/// A name on the left and something to change on the right.
fn row(name: &str, part: Part) -> Part {
    Part { name: name.into(), size: Vec2::new(520.0, 44.0), parts: vec![Part { anchor: Vec2::new(0.0, 0.5), ..text(name, 20.0) }, Part { anchor: Vec2::new(1.0, 0.5), at: Vec2::X * -12.0, ..part }], ..default() }
}
fn health() -> Part {
    Part { name: "Health".into(), kind: Kind::Bar, anchor: Vec2::ZERO, at: Vec2::splat(24.0), size: Vec2::new(240.0, 22.0), back: DARK, color: Color::srgb(0.88, 0.27, 0.3), radius: 7.0, pad: 3.0, value: "health".into(), most: "most health".into(), ..default() }
}
fn counter() -> Part {
    Part { name: "Counter".into(), anchor: Vec2::new(1.0, 0.0), at: Vec2::new(-24.0, 20.0), layout: Layout::Row, gap: 10.0, parts: vec![
        Part { name: "Coin".into(), size: Vec2::splat(22.0), back: ACCENT, border: 3.0, edge: Color::srgb(0.8, 0.5, 0.12), radius: 11.0, ..default() }, Part { shadow: true, name: "Number".into(), ..text("{coins}", 28.0) },
    ], ..default() }
}
fn speech() -> Part {
    Part { name: "Speech".into(), anchor: Vec2::new(0.5, 1.0), at: Vec2::Y * -28.0, size: Vec2::new(860.0, 170.0), back: PANEL, border: 1.0, edge: LINE, radius: 12.0, parts: vec![
        Part { anchor: Vec2::ZERO, at: Vec2::new(28.0, 20.0), color: ACCENT, name: "Who".into(), ..text("Old Miller", 24.0) },
        Part { anchor: Vec2::ZERO, at: Vec2::new(28.0, 58.0), size: Vec2::new(800.0, 0.0), align: Align::Start, name: "Words".into(), ..text("The bridge is out. You will have to take the long way round.", 22.0) },
    ], ..default() }
}

pub fn starter(name: &str) -> Screen {
    let base = Screen { font: art::FONT.into(), ..default() };
    let menu = Screen { takes_input: true, ..base.clone() };
    let shade = Color::srgba(0.02, 0.03, 0.05, 0.62);
    let titled = |title: &str, y: f32, parts: Vec<Part>| Part { gap: 26.0, at: Vec2::Y * y, parts: vec![Part { shadow: true, ..text(title, 44.0) }, column("Buttons", parts)], ..column("Middle", vec![]) };
    let mut s = match name {
        "Main menu" => Screen { enter: Enter::Rise, parts: vec![
            Part { anchor: Vec2::new(0.0, 0.5), at: Vec2::new(110.0, 0.0), align: Align::Start, gap: 34.0, parts: vec![
                Part { shadow: true, name: "Title".into(), ..text("My Game", 76.0) },
                Part { align: Align::Start, ..column("Buttons", vec![button("New game", vec![Act::NewGame("start".into())]), button("Continue", vec![Act::Load("game".into())]), button("Settings", vec![Act::Settings]), button("Quit", vec![Act::Quit])]) },
            ], ..column("Left side", vec![]) },
        ], ..menu },
        "Pause menu" => Screen { shade, pause: true, escape: true, enter: Enter::Grow, parts: vec![titled("Paused", -20.0, vec![button("Continue", vec![Act::Close]), button("Save", vec![Act::Save("game".into()), Act::Close]), button("Load", vec![Act::Load("game".into())]), button("Settings", vec![Act::Settings]), button("Quit", vec![Act::Quit])])], ..menu },
        "Display" => Screen { parts: vec![health(), counter()], ..base },
        "Game over" => Screen { shade, pause: true, enter: Enter::Drop, parts: vec![titled("Game over", -20.0, vec![button("Try again", vec![Act::NewGame("start".into())]), button("Quit", vec![Act::Quit])])], ..menu },
        "Dialogue" => {
            let mut box_ = speech();
            box_.parts.push(Part { anchor: Vec2::ONE, at: Vec2::new(-20.0, -16.0), size: Vec2::new(130.0, 38.0), ..button("Go on", vec![Act::Close]) });
            Screen { enter: Enter::Rise, escape: true, parts: vec![box_], ..menu }
        }
        "Options" => Screen { shade, pause: true, escape: true, enter: Enter::Left, parts: vec![Part { size: Vec2::new(640.0, 460.0), back: PANEL, radius: 14.0, parts: vec![
            Part { anchor: Vec2::new(0.5, 0.0), at: Vec2::Y * 26.0, ..text("Options", 36.0) },
            Part { at: Vec2::Y * -4.0, gap: 14.0, ..column("Rows", stillwood::settings::ENTRIES.iter().filter(|e| ["volume", "effects_volume", "music_volume", "look_speed"].contains(&e.key)).map(|e| {
                let (least, most) = match e.control { stillwood::settings::Control::Range { min, max, .. } => (min, max), _ => (0.0, 1.0) };
                row(e.label, slider(&format!("setting:{}", e.key), least, &most.to_string()))
            }).collect()) },
            Part { anchor: Vec2::new(0.5, 1.0), at: Vec2::Y * -24.0, ..button("Done", vec![Act::Close]) },
        ], name: "Window".into(), ..default() }], ..menu },
        "Inventory" => Screen { shade, pause: true, escape: true, enter: Enter::Grow, parts: vec![Part { name: "Window".into(), size: Vec2::new(560.0, 440.0), back: PANEL, radius: 14.0, parts: vec![
            Part { anchor: Vec2::new(0.5, 0.0), at: Vec2::Y * 22.0, ..text("Inventory", 32.0) },
            Part { name: "Slots".into(), at: Vec2::Y * 24.0, layout: Layout::Grid(6), gap: 8.0, parts: (0..24).map(|_| slot()).collect(), ..default() },
        ], ..default() }], ..menu },
        _ => base,
    };
    s.number();
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starters_can_be_written_and_read() {
        for n in STARTERS {
            let s = starter(n);
            assert_eq!(Screen::read(&s.write()).unwrap().write(), s.write(), "{n}");
            assert!(n == "Empty" || !s.parts.is_empty(), "{n}");
        }
        assert!(starter("Options").all().iter().filter(|p| p.0.kind == Kind::Slider).count() >= 2, "there are settings to change");
    }
}
