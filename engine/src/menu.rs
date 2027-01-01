//! The settings menu and the frame rate display. Escape opens the menu; arrow keys, Tab and the mouse work.
use crate::settings::{Control, ENTRIES, Entry, Group, Preset, Settings, SettingsFile};
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
    time::Real,
    ui::RelativeCursorPosition,
};

const PANEL: Color = Color::srgba(0.055, 0.065, 0.055, 0.93);
const TEXT: Color = Color::srgb(0.88, 0.89, 0.84);
const FAINT: Color = Color::srgb(0.60, 0.63, 0.57);
const ACCENT: Color = Color::srgb(0.66, 0.78, 0.40);
const TRACK: Color = Color::srgb(0.17, 0.20, 0.16);
const CHOSEN: Color = Color::srgba(0.66, 0.78, 0.40, 0.13);

/// Whether the menu is open. The game should ignore its own controls meanwhile; it may also open the menu itself.
#[derive(Resource, Default)]
pub struct Menu {
    pub open: bool,
    /// Escape does not open it.
    pub locked: bool,
    /// Escape closes it, but belongs to the game otherwise.
    pub held: bool,
    tab: usize,
    /// 0 is the preset, then the entries of the tab.
    row: usize,
    /// Seconds since a change that has not been saved.
    unsaved: Option<f32>,
}

pub(crate) struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Menu>()
            .add_systems(Startup, spawn_fps)
            .add_systems(Update, ((keyboard, mouse, build, refresh, save).chain(), show_fps));
    }
}

fn rows(tab: usize) -> Vec<Option<&'static Entry>> {
    std::iter::once(None).chain(ENTRIES.iter().filter(|e| e.group == Group::ALL[tab]).map(Some)).collect()
}

fn step(settings: &mut Settings, entry: Option<&Entry>, up: bool) {
    match entry {
        Some(e) => e.step(settings, up),
        None => {
            let i = settings.preset().and_then(|p| Preset::ALL.iter().position(|q| *q == p));
            // From custom settings, start at the nearest end.
            let i = i.map_or(if up { 3 } else { 0 }, |i| if up { (i + 1).min(3) } else { i.saturating_sub(1) });
            settings.apply(Preset::ALL[i]);
        }
    }
}

fn keyboard(keys: Res<ButtonInput<KeyCode>>, mut menu: ResMut<Menu>, mut settings: ResMut<Settings>, (time, mut held): (Res<Time<Real>>, Local<f32>)) {
    if menu.locked && menu.open { menu.open = false; }
    if keys.just_pressed(KeyCode::Escape) && !menu.locked && (menu.open || !menu.held) { menu.open = !menu.open; }
    if !menu.open { return; }
    if keys.just_pressed(KeyCode::Tab) {
        let n = Group::ALL.len();
        let back = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        (menu.tab, menu.row) = ((menu.tab + if back { n - 1 } else { 1 }) % n, 0);
    }
    let list = rows(menu.tab);
    if keys.just_pressed(KeyCode::ArrowDown) { menu.row = (menu.row + 1) % list.len(); }
    if keys.just_pressed(KeyCode::ArrowUp) { menu.row = (menu.row + list.len() - 1) % list.len(); }
    for (key, up) in [(KeyCode::ArrowLeft, false), (KeyCode::ArrowRight, true)] {
        // Holding a key repeats, but not through choices, some of which are slow to apply.
        let repeat = keys.pressed(key) && list[menu.row].is_some_and(|e| matches!(e.control, Control::Range { .. })) && {
            *held += time.delta_secs();
            *held > 0.4
        };
        if keys.just_pressed(key) { *held = 0.0; }
        if keys.just_pressed(key) || repeat {
            if repeat { *held -= 0.06; }
            step(&mut settings, list[menu.row], up);
            menu.unsaved = Some(0.0);
        }
    }
}

/// What a click does.
#[derive(Component, Clone, Copy, PartialEq)]
enum Click {
    Tab(usize),
    Step(usize, bool),
    /// Set the value by the position of the cursor.
    Slide(usize),
    /// Only selects the row.
    Row(usize),
}

fn mouse(
    (buttons, mut dragging): (Res<ButtonInput<MouseButton>>, Local<Option<usize>>),
    (mut menu, mut settings): (ResMut<Menu>, ResMut<Settings>),
    targets: Query<(&Click, &RelativeCursorPosition)>,
) {
    if !buttons.pressed(MouseButton::Left) || !menu.open { *dragging = None; return; }
    let list = rows(menu.tab);
    if buttons.just_pressed(MouseButton::Left) {
        for (click, cursor) in &targets {
            if !cursor.cursor_over() { continue; }
            match *click {
                Click::Tab(t) => { (menu.tab, menu.row) = (t, 0); return; }
                Click::Step(row, up) => { menu.row = row; step(&mut settings, list[row], up); menu.unsaved = Some(0.0); }
                Click::Slide(row) => { menu.row = row; *dragging = Some(row); }
                Click::Row(row) => menu.row = row,
            }
        }
    }
    let Some(row) = *dragging else { return };
    // Positions run from -0.5 to 0.5 across the track.
    let Some(x) = targets.iter().find(|(c, _)| **c == Click::Slide(row)).and_then(|(_, p)| p.normalized).map(|p| (p.x + 0.5).clamp(0.0, 1.0)) else { return };
    let before = settings.clone();
    let mut new = before.clone();
    match list[row] {
        None => new.apply(Preset::ALL[((x * 4.0) as usize).min(3)]),
        Some(e) => (e.set)(&mut new, match e.control {
            Control::Choice(options) => options[((x * options.len() as f32) as usize).min(options.len() - 1)].1,
            Control::Range { min, max, step } => (((min + x * (max - min)) / step).round() * step).clamp(min, max),
        }),
    }
    if new != before { *settings = new; menu.unsaved = Some(0.0); }
}

fn save(mut menu: ResMut<Menu>, settings: Res<Settings>, file: Option<Res<SettingsFile>>, time: Res<Time<Real>>, mut exit: MessageReader<AppExit>) {
    let Some(waited) = menu.unsaved else { return };
    // Not at every step while a value is being dragged.
    if menu.open && waited < 0.7 && exit.read().next().is_none() { menu.unsaved = Some(waited + time.delta_secs()); return; }
    menu.unsaved = None;
    if let Some(file) = file { file.save(&settings); }
}

// ---------------------------------------------------------------- drawing

#[derive(Component)]
struct Root;
#[derive(Component)]
struct RowOf(usize);
#[derive(Component)]
struct ValueOf(usize);
#[derive(Component)]
struct FillOf(usize);

fn text(content: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(content), TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color))
}

/// The panel is rebuilt only when it opens or the tab changes.
fn build(mut commands: Commands, menu: Res<Menu>, mut shown: Local<Option<usize>>, old: Query<Entity, With<Root>>) {
    let want = menu.open.then_some(menu.tab);
    if *shown == want { return; }
    *shown = want;
    old.iter().for_each(|e| commands.entity(e).despawn());
    let Some(tab) = want else { return };
    // To one side, so the effect of a change stays visible.
    commands.spawn((Root, GlobalZIndex(100), BackgroundColor(PANEL), Node {
        position_type: PositionType::Absolute, left: px(0), top: px(0), bottom: px(0), width: px(500), padding: UiRect::axes(px(22), px(18)),
        flex_direction: FlexDirection::Column, row_gap: px(3), ..default()
    })).with_children(|panel| {
        panel.spawn((text("Settings", 24.0, TEXT), Node { margin: UiRect::bottom(px(12)), ..default() }));
        panel.spawn(Node { column_gap: px(22), margin: UiRect::bottom(px(10)), ..default() }).with_children(|bar| {
            for (i, group) in Group::ALL.into_iter().enumerate() {
                let on = i == tab;
                bar.spawn((Click::Tab(i), RelativeCursorPosition::default(), BorderColor::all(if on { ACCENT } else { Color::NONE }),
                    Node { padding: UiRect::vertical(px(7)), border: UiRect::bottom(px(2)), ..default() }))
                    .with_child(text(group.name(), 15.0, if on { TEXT } else { FAINT }));
            }
        });
        for (i, entry) in rows(tab).into_iter().enumerate() {
            panel.spawn((RowOf(i), Click::Row(i), RelativeCursorPosition::default(), BackgroundColor(Color::NONE), Node {
                height: px(32), align_items: AlignItems::Center, padding: UiRect::horizontal(px(8)), border_radius: BorderRadius::all(px(3)), ..default()
            })).with_children(|row| {
                row.spawn((text(entry.map_or("Quality preset", |e| e.label), 15.0, TEXT), Node { width: px(205), ..default() }));
                let arrow = |sign: &'static str, up: bool| (Click::Step(i, up), RelativeCursorPosition::default(),
                    Node { width: px(26), height: px(30), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
                    children![text(sign, 16.0, FAINT)]);
                row.spawn(arrow("<", false));
                // Taller than it looks, so it is easy to hit.
                row.spawn((Click::Slide(i), RelativeCursorPosition::default(), Node { width: px(100), height: px(30), align_items: AlignItems::Center, ..default() }))
                    .with_children(|track| {
                        track.spawn((BackgroundColor(TRACK), Node { width: percent(100), height: px(5), ..default() }))
                            .with_child((FillOf(i), BackgroundColor(ACCENT), Node { height: percent(100), ..default() }));
                    });
                row.spawn(arrow(">", true));
                row.spawn((ValueOf(i), text("", 15.0, TEXT), Node { margin: UiRect::left(px(8)), ..default() }));
            });
        }
        panel.spawn((text("Up/Down: choose   Left/Right: change   Tab: next page   Esc: close", 13.0, FAINT), Node { margin: UiRect::top(px(14)), ..default() }));
    });
}

fn refresh(
    (menu, settings): (Res<Menu>, Res<Settings>),
    new: Query<(), Added<Root>>,
    mut row_colors: Query<(&RowOf, &mut BackgroundColor)>,
    mut values: Query<(&ValueOf, &mut Text)>,
    mut fills: Query<(&FillOf, &mut Node)>,
) {
    if !menu.open || !(menu.is_changed() || settings.is_changed() || !new.is_empty()) { return; }
    let list = rows(menu.tab);
    for (row, mut color) in &mut row_colors { color.set_if_neq(BackgroundColor(if row.0 == menu.row { CHOSEN } else { Color::NONE })); }
    for (row, mut text) in &mut values {
        let new = match list.get(row.0) {
            Some(Some(e)) => e.show(&settings),
            _ => settings.preset().map_or("custom", Preset::name).into(),
        };
        text.set_if_neq(Text(new));
    }
    for (row, mut node) in &mut fills {
        let part = match list.get(row.0) {
            Some(Some(e)) => e.position(&settings),
            _ => settings.preset().map_or(0.0, |p| (p as u8 as f32 + 1.0) / 4.0),
        };
        let width = percent(part * 100.0);
        if node.width != width { node.width = width; }
    }
}

// ---------------------------------------------------------------- frame rate

#[derive(Component)]
struct Fps;

fn spawn_fps(mut commands: Commands) {
    commands.spawn((Fps, text("", 15.0, Color::WHITE), TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK }, Node { position_type: PositionType::Absolute, top: px(12), right: px(14), ..default() }));
}

fn show_fps(mut fps: Single<&mut Text, With<Fps>>, settings: Res<Settings>, diagnostics: Res<DiagnosticsStore>, editor: Option<Res<crate::EditorPresent>>, (time, mut wait): (Res<Time<Real>>, Local<f32>)) {
    *wait -= time.delta_secs();
    if *wait > 0.0 && !settings.is_changed() { return; }
    *wait = 0.25;
    let read = |path| diagnostics.get(path).and_then(|d| d.smoothed()).unwrap_or(0.0);
    // The editor has its own.
    let new = if settings.show_fps && editor.is_none() { format!("{:.0} fps   {:.1} ms", read(&FrameTimeDiagnosticsPlugin::FPS), read(&FrameTimeDiagnosticsPlugin::FRAME_TIME)) } else { String::new() };
    fps.set_if_neq(Text(new));
}
