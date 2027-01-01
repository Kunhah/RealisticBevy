//! A level editor that runs inside the game, so it shows exactly what players will see. Add `EditorPlugin` after
//! `EnginePlugin`, usually behind a feature so that finished games do not contain it.
mod art;
mod assets;
mod blocks;
mod book;
mod bring;
mod more;
mod speed;
mod canvas;
mod desk;
mod flat;
mod folders;
mod history;
mod keep;
mod line;
mod panels;
mod parts;
mod screens;
mod shape;
mod stage;
mod tale;
mod tongues;
pub mod starters;
mod viewport;
mod widgets;

use bevy::{
    camera::{CameraOutputMode, Hdr, Viewport, visibility::RenderLayers},
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin, FreeCameraState, rotate_freecam_to, run_freecamera_controller},
    gizmos::transform_gizmo::{TransformGizmoCamera, TransformGizmoFocus, TransformGizmoMeshMarker, TransformGizmoMode, TransformGizmoPlugin, TransformGizmoSettings},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::render_resource::BlendState,
    ui::IsDefaultUiCamera,
    window::PrimaryWindow,
};
use std::collections::HashMap;
use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext, input::EguiWantsInput};
use bevy_inspector_egui::DefaultInspectorConfigPlugin;
use history::History;
use std::path::PathBuf;
use stage::{Stage, Thing};
use stillwood::{EditorPresent, Engine, graph::{self, Looks}, guest::{Drafts, Frame, Guest, follow_scene}, level, menu::Menu, native::{self, Native}, prelude::*};
use stillwood_kit::{logic, prelude::*, screen::ScreenRoot, terrain::Brush};
pub use flat::{LevelKind, begin};

/// More entries for the menu of the level, from the program around the editor. They return what to tell the user.
#[derive(Resource, Default, Clone)]
pub struct Extras(pub Vec<(&'static str, fn(&mut World) -> String)>);

/// Needs `EnginePlugin`, whose asset folder it works in, and `KitPlugin`.
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FreeCameraPlugin>() { app.add_plugins(FreeCameraPlugin); }
        // The game around it may have some of these.
        if !app.is_plugin_added::<EguiPlugin>() { app.add_plugins(EguiPlugin::default()); }
        if !app.is_plugin_added::<TransformGizmoPlugin>() { app.add_plugins(TransformGizmoPlugin); }
        if app.world().contains_resource::<Guest>() {
            app.init_resource::<Aside>().add_systems(Update, (rest_time, put_ui_aside, flat_view).after(run_commands))
                .add_systems(PreUpdate, go_along.run_if(resource_exists::<stillwood::guest::Scene>));
        }
        app.add_plugins(DefaultInspectorConfigPlugin)
            // `overlay` chooses the camera for the panels.
            .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
            .insert_resource(EditorPresent)
            .insert_state(Mode::Edit)
            .init_resource::<Editor>()
            .init_resource::<History>()
            .init_resource::<keep::Kept>()
            .add_systems(Last, keep::watch)
            .init_resource::<speed::Speed>()
            .add_systems(First, speed::begin)
            .add_systems(Last, speed::end)
            .init_resource::<Stage>()
            .init_resource::<Extras>()
            .init_resource::<book::Icons>()
            .add_systems(Last, (book::watch, tongues::watch))
            .add_systems(Update, (folders::hide, bring::dropped))
            .init_resource::<assets::Thumbs>()
            .init_resource::<flat::Sheets>()
            .add_systems(PreUpdate, fly.after(bevy::input::InputSystems))
            .add_systems(RunFixedMainLoop, (upright::<true>.before(run_freecamera_controller), upright::<false>.after(rotate_freecam_to)))
            .add_systems(EguiPrimaryContextPass, panels::draw)
            .add_systems(Update, (
                (line::home, keys, run_commands, line::run, line::show).chain(),
                (flat::view, shape::work, viewport::click.run_if(deep), flat::work, folders::whole_groups, viewport::sculpt, viewport::ghost, move_along, focus_gizmo, viewport::outline.run_if(deep)).chain(),
                // Undo and saving see where things stand by themselves, not how a timeline shows them.
                (line::home, history::watch, line::show, stage::watch_materials, stage::run, screens::run).chain(),
            ).chain())
            .add_systems(Update, (follow_mode, overlay, above_desk.after(run_commands)))
            .add_systems(OnEnter(Mode::Edit), back_to_edit);
    }
}

/// Things buttons and shortcuts ask for. Carried out in one place, in order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Command {
    Play,
    Stop,
    Pause,
    Save,
    Undo,
    Redo,
    Delete,
    Duplicate,
    /// Move the camera to the chosen object.
    Look,
    Refresh,
    /// An empty object.
    Add,
    /// One of the `Templates`, in front of the camera.
    Make(usize),
    /// Something new at a place in the level, or on the object that is there.
    Put(Thing, Vec3, Quat, Option<Entity>),
    /// This material on everything chosen.
    Cover(String),
    /// The first sets off the second.
    Connect(Entity, Entity),
    SavePrefab(String),
    /// A name, and one of the starters.
    NewMaterial(String, String),
    CopyMaterial(String),
    Trash(Thing),
    /// A scene of a game that is a guest here.
    Go(String),
    /// A level by the name of its file. A new one of this kind if there is none.
    Open(String, LevelKind),
    NewScreen(String, String),
    /// Go on making this screen.
    ShowScreen(String),
    /// Something in the level that shows a screen.
    PutScreen(ShowScreen),
    SaveAs(String),
}

#[derive(Resource)]
pub(crate) struct Editor {
    pub chosen: Option<Entity>,
    /// Others that are moved, copied and removed along with it.
    pub also: Vec<Entity>,
    /// To put down with the next clicks.
    pub placing: Option<Thing>,
    /// It is being dragged from the browser.
    pub dragging: bool,
    /// How it is turned.
    pub turn: f32,
    /// Shows where it would stand.
    pub ghost: Option<(Thing, Entity)>,
    /// Put down many while the button is held.
    pub spray: bool,
    /// The next click connects the chosen object with another.
    pub connecting: bool,
    pub brush: Option<Brush>,
    pub brush_size: f32,
    pub brush_power: f32,
    pub browser: assets::Browser,
    pub canvas: canvas::Canvas,
    pub desk: desk::Desk,
    pub book: book::Desk,
    pub line: line::Desk,
    pub shape: shape::Shape,
    pub flat: flat::Desk,
    pub screens: screens::Desk,
    pub naming: Option<(assets::Naming, String)>,
    /// A level to open, once it is clear what becomes of unsaved changes.
    pub leaving: Option<(String, LevelKind)>,
    /// Work from before a crash, until it is clear what becomes of it.
    pub found: Option<keep::Found>,
    pub commands: Vec<Command>,
    /// More to do like a command, for things only one panel asks for. They return what to tell the user.
    pub later: Vec<Box<dyn FnOnce(&mut World) -> String + Send + Sync>>,
    pub filter: String,
    pub list: folders::List,
    pub picker: bring::Picker,
    /// Trees or rocks moved since the light was baked.
    pub stale: bool,
    pub message: Option<(String, f32)>,
    /// The part of the window that shows the level, between the panels.
    pub view: Rect,
    /// The look of the panels, and that of a guest while the panels are shown.
    pub style: std::sync::Arc<bevy_egui::egui::Style>,
    pub game_style: Option<std::sync::Arc<bevy_egui::egui::Style>>,
    /// A menu of the panels is open below the cursor.
    pub covered: bool,
    /// Level, its file and camera from before Play.
    before: Option<(String, Option<PathBuf>, Option<Transform>)>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            chosen: None, also: Vec::new(), placing: None, dragging: false, turn: 0.0, ghost: None, spray: false, connecting: false, brush: None, brush_size: 5.0, brush_power: 0.4,
            browser: default(), canvas: default(), desk: default(), book: default(), line: default(), shape: default(), flat: default(), screens: default(), naming: None, leaving: None, found: None, commands: Vec::new(), later: Vec::new(), list: default(), picker: default(), filter: String::new(), stale: false, message: None, view: Rect::default(), style: default(), game_style: None, covered: false, before: None,
        }
    }
}
impl Editor {
    pub fn all(&self) -> Vec<Entity> { self.chosen.into_iter().chain(self.also.iter().copied()).collect() }
    pub fn choose(&mut self, e: Option<Entity>) { self.chosen = e; self.also.clear(); }
    /// Add to what is chosen, or take away.
    pub fn choose_also(&mut self, e: Entity) {
        if self.chosen == Some(e) { self.chosen = self.also.pop(); } else if self.also.contains(&e) { self.also.retain(|o| *o != e); } else { self.also.extend(self.chosen.replace(e)); }
    }
    pub fn start_placing(&mut self, thing: Thing) { (self.placing, self.dragging, self.turn, self.brush, self.connecting) = (Some(thing), false, 0.0, None, false); }
    pub fn ask_name(&mut self, what: assets::Naming, start: &str) { self.naming = Some((what, start.into())); }
    /// Whether the cursor is over the level and not over a panel.
    pub fn in_view(&self, window: &Window) -> bool { !self.covered && window.cursor_position().is_some_and(|p| self.view.contains(p)) }
    pub fn later(&mut self, act: impl FnOnce(&mut World) -> String + Send + Sync + 'static) { self.later.push(Box::new(act)); }
    pub fn say(&mut self, text: impl Into<String>) { self.message = Some((text.into(), 6.0)); }
}

/// The camera only flies while the right mouse button is held, so that W, E and R stay free for tools.
fn fly(
    (buttons, editor, mode, guest): (Res<ButtonInput<MouseButton>>, Res<Editor>, Res<State<Mode>>, Option<Res<Guest>>),
    window: Single<&Window, With<PrimaryWindow>>,
    mut commands: Commands,
    cameras: Query<(Entity, Option<&FreeCamera>), With<EngineCamera>>,
    mut states: Query<(&mut FreeCameraState, &Transform)>,
    frame: Res<Frame>,
    mut flying: Local<bool>,
) {
    for (e, free) in &cameras {
        if free.is_none() { commands.entity(e).insert(FreeCamera { walk_speed: 5.0 * frame.unit(), run_speed: 18.0 * frame.unit(), ..default() }); }
        commands.entity(e).insert_if_new((TransformGizmoCamera, IsDefaultUiCamera));
    }
    if *mode.get() != Mode::Edit {
        if guest.is_some() { for (mut s, _) in &mut states { if s.enabled { s.enabled = false; } } }
        return;
    }
    if buttons.just_pressed(MouseButton::Right) { *flying = editor.in_view(&window) && !editor.flat.on && editor.screens.open.is_none(); }
    if !buttons.pressed(MouseButton::Right) { *flying = false; }
    for (mut s, t) in &mut states {
        if s.enabled == *flying { continue; }
        s.enabled = *flying;
        // Something else may have turned it in the meantime.
        (s.yaw, s.pitch, _) = (frame.0.rotation.inverse() * t.rotation).to_euler(EulerRot::YXZ);
    }
}

/// Bevy's flying camera takes Y for the way up. In other games it is turned over there and back.
fn upright<const THERE: bool>(frame: Res<Frame>, mut cameras: Query<(&mut Transform, &FreeCameraState)>) {
    let turn = if THERE { frame.0.rotation.inverse() } else { frame.0.rotation };
    if turn.is_near_identity() { return; }
    for (mut t, state) in &mut cameras { if state.enabled { let t = &mut *t; (t.translation, t.rotation) = (turn * t.translation, turn * t.rotation); } }
}

fn keys(
    mut commands: Commands,
    (keys, buttons, wants, mode): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Res<EguiWantsInput>, Res<State<Mode>>),
    mut editor: ResMut<Editor>,
    mut gizmo: ResMut<TransformGizmoSettings>,
) {
    let edit = *mode.get() == Mode::Edit;
    if keys.just_pressed(KeyCode::F5) { editor.commands.push(if edit { Command::Play } else { Command::Stop }); }
    for (key, step) in [(KeyCode::F8, false), (KeyCode::F10, true)] { if !edit && keys.just_pressed(key) { commands.queue(move |w: &mut World| if let Some(mut d) = w.get_resource_mut::<stillwood_kit::script::Debug>() { d.go_on(step); }); } }
    if keys.just_pressed(KeyCode::F6) && !edit { editor.commands.push(Command::Pause); }
    if !edit || wants.wants_any_keyboard_input() || buttons.pressed(MouseButton::Right) { return; }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    if editor.screens.open.is_some() && !(control && keys.just_pressed(KeyCode::KeyS)) {
        use screens::Key;
        let far = if shift { 10.0 } else { 1.0 };
        let list = if control {
            [(KeyCode::KeyZ, if shift { Key::Redo } else { Key::Undo }), (KeyCode::KeyY, Key::Redo), (KeyCode::KeyC, Key::Copy), (KeyCode::KeyX, Key::Cut), (KeyCode::KeyV, Key::Paste), (KeyCode::KeyD, Key::Duplicate), (KeyCode::KeyA, Key::All)]
        } else {
            [(KeyCode::Delete, Key::Delete), (KeyCode::Backspace, Key::Delete), (KeyCode::Escape, Key::Escape), (KeyCode::ArrowLeft, Key::Nudge(Vec2::NEG_X * far)), (KeyCode::ArrowRight, Key::Nudge(Vec2::X * far)), (KeyCode::ArrowUp, Key::Nudge(Vec2::NEG_Y * far)), (KeyCode::ArrowDown, Key::Nudge(Vec2::Y * far))]
        };
        if let Some((_, k)) = list.into_iter().find(|(k, _)| keys.just_pressed(*k)) { editor.screens.key = Some(k); }
        return;
    }
    if editor.canvas.open.is_some() && editor.canvas.over && !(control && keys.just_pressed(KeyCode::KeyS)) {
        let undo = control && keys.just_pressed(KeyCode::KeyZ);
        if undo { editor.canvas.key = Some(if shift { canvas::Key::Redo } else { canvas::Key::Undo }); }
        if control && keys.just_pressed(KeyCode::KeyY) { editor.canvas.key = Some(canvas::Key::Redo); }
        if keys.just_pressed(KeyCode::Delete) { editor.canvas.key = Some(canvas::Key::Delete); }
        return;
    }
    if editor.book.open && editor.book.over && control && (keys.just_pressed(KeyCode::KeyZ) || keys.just_pressed(KeyCode::KeyY)) {
        let back = keys.just_pressed(KeyCode::KeyZ) && !shift;
        editor.later(move |world| world.resource_scope(|world, mut editor: Mut<Editor>| { let mut desk = std::mem::take(&mut editor.book); book::step(world, &mut desk, back); editor.book = desk; String::new() }));
        return;
    }
    // The desk for boxes has keys of its own; undo is that of the level.
    if editor.desk.open.is_some() && editor.desk.over {
        let key = if keys.just_pressed(KeyCode::Delete) { Some(desk::Key::Delete) } else if control && keys.just_pressed(KeyCode::KeyD) { Some(desk::Key::Copy) } else { None };
        if key.is_some() { editor.desk.key = key; return; }
    }
    if editor.line.open.is_some() {
        if editor.line.over && keys.just_pressed(KeyCode::Delete) { editor.line.delete = true; return; }
        if keys.just_pressed(KeyCode::Space) { editor.line.toggle(); return; }
    }
    if control {
        for (key, command) in [
            (KeyCode::KeyS, Command::Save), (KeyCode::KeyD, Command::Duplicate), (KeyCode::KeyY, Command::Redo),
            (KeyCode::KeyZ, if shift { Command::Redo } else { Command::Undo }),
        ] { if keys.just_pressed(key) { editor.commands.push(command); } }
        if keys.just_pressed(KeyCode::KeyG) { let all = editor.all(); editor.later(move |world| if shift { folders::ungroup(world, &all) } else { folders::group(world, &all) }); }
        return;
    }
    for (key, mode) in [(KeyCode::KeyW, TransformGizmoMode::Translate), (KeyCode::KeyE, TransformGizmoMode::Rotate), (KeyCode::KeyR, TransformGizmoMode::Scale)] {
        if keys.just_pressed(key) { gizmo.mode = mode; }
    }
    if keys.just_pressed(KeyCode::Delete) { editor.commands.push(Command::Delete); }
    if keys.just_pressed(KeyCode::KeyF) { editor.commands.push(Command::Look); }
    if keys.just_pressed(KeyCode::KeyC) && editor.chosen.is_some() { editor.connecting = !editor.connecting; }
    // One step at a time: first put tools away, then let go of the object.
    if keys.just_pressed(KeyCode::Escape) && editor.placing.take().is_none() && editor.brush.take().is_none() && editor.flat.tool.take().is_none() && !std::mem::take(&mut editor.connecting) && editor.shape.point.take().is_none() { editor.choose(None); }
}

fn run_commands(world: &mut World) {
    let commands = std::mem::take(&mut world.resource_mut::<Editor>().commands);
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    for command in commands {
        // Only these make sense while the game runs.
        if !edit && !matches!(command, Command::Stop | Command::Pause) { continue; }
        run(world, command);
    }
    if edit { for act in std::mem::take(&mut world.resource_mut::<Editor>().later) { let text = act(world); if !text.is_empty() { world.resource_mut::<Editor>().say(text); } } }
    // Undo or a new level may have removed some.
    let gone: Vec<Entity> = world.resource::<Editor>().all().into_iter().filter(|e| world.get_entity(*e).is_err()).collect();
    if !gone.is_empty() { let mut editor = world.resource_mut::<Editor>(); editor.also.retain(|e| !gone.contains(e)); if editor.chosen.is_some_and(|e| gone.contains(&e)) { editor.chosen = editor.also.pop(); } }
}

/// The level is seen in depth, and not covered by a screen that is being made.
fn deep(editor: Res<Editor>) -> bool { !editor.flat.on && editor.screens.open.is_none() }

pub(crate) fn camera(world: &mut World) -> Option<Entity> {
    world.query_filtered::<Entity, With<EngineCamera>>().iter(world).next()
}

fn run(world: &mut World, command: Command) {
    let all: Vec<Entity> = world.resource::<Editor>().all().into_iter().filter(|e| world.get_entity(*e).is_ok()).collect();
    let chosen = all.first().copied();
    match command {
        Command::Play => {
            if *world.resource::<State<Mode>>().get() == Mode::Play { return; }
            line::end(world);
            history::commit(world);
            keep::now(world);
            let text = level::to_text(world);
            let view = camera(world).and_then(|c| world.get::<Transform>(c).copied());
            let path = world.resource::<level::Level>().path.clone();
            let mut editor = world.resource_mut::<Editor>();
            editor.before = Some((text, path, view));
            (editor.placing, editor.brush, editor.connecting) = (None, None, false);
            let drafts = editor.screens.drafts();
            world.insert_resource(drafts);
            world.resource_mut::<NextState<Mode>>().set(Mode::Play);
        }
        // `back_to_edit` restores the level, once the game has really stopped.
        Command::Stop => world.resource_mut::<NextState<Mode>>().set(Mode::Edit),
        Command::Pause => {
            let mut clock = world.resource_mut::<Time<Virtual>>();
            if clock.is_paused() { clock.unpause() } else { clock.pause() }
        }
        Command::Save => {
            let result = level::save(world).and_then(|p| save_drafts(world).and_then(|_| Ok((save_materials(world)?, screens::save(world)?))).map(|n| (p, n)));
            let text = match result { Ok((p, (0, 0))) => format!("Saved {}", p.display()), Ok((p, (m, s))) => format!("Saved {}{}{}", p.display(), if m > 0 { format!(", materials: {m}") } else { String::new() }, if s > 0 { format!(", screens: {s}") } else { String::new() }), Err(e) => { world.resource_mut::<Editor>().say(e); return; } };
            world.resource_mut::<Editor>().say(text);
            keep::saved(world);
        }
        Command::Undo | Command::Redo => history::step(world, command == Command::Undo),
        Command::Delete if shape::remove(world) => history::commit(world),
        Command::Delete => {
            if all.is_empty() { return; }
            for e in all {
                // The game would build its own pieces again at the next start. They are hidden instead.
                match world.get_mut::<Native>(e) { Some(mut n) if n.copy_of.is_empty() => n.hidden = true, _ => { world.despawn(e); } }
            }
            world.resource_mut::<Editor>().choose(None);
            history::commit(world);
        }
        Command::Duplicate => {
            if all.is_empty() { return; }
            let new: Vec<Entity> = all.into_iter().map(|e| copy(world, e)).collect();
            choose_new(world, new);
            history::commit(world);
        }
        Command::Look if world.resource::<Editor>().flat.on => {
            let (Some(e), Some(c)) = (chosen, camera(world)) else { return };
            let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else { return };
            let mut t = world.get_mut::<Transform>(c).unwrap();
            t.translation = at.with_z(t.translation.z);
        }
        Command::Look => {
            let (Some(e), Some(c)) = (chosen, camera(world)) else { return };
            let Some((middle, size)) = viewport::bounds(world, e) else { return };
            let unit = world.resource::<Frame>().unit();
            let mut t = world.get_mut::<Transform>(c).unwrap();
            t.translation = middle - t.forward() * (size.length() * 1.1).clamp(1.5 * unit, 40.0 * unit);
        }
        Command::Refresh => {
            world.write_message(LevelRefresh);
            let mut editor = world.resource_mut::<Editor>();
            editor.stale = false;
            editor.say("Updating plants and light...");
        }
        Command::Add => {
            let at = in_view(world);
            let e = world.spawn((Placed::default(), Name::new("Empty"), new_at(world, at))).id();
            choose_new(world, vec![e]);
            history::commit(world);
        }
        Command::Make(index) => {
            let Some((name, fill)) = world.resource::<Templates>().0.get(index).copied() else { return };
            let at = in_view(world);
            let place = new_at(world, at);
            let mut e = world.spawn((Placed::default(), Name::new(name), place));
            fill(&mut e);
            let e = e.id();
            stock(world, &[e]);
            choose_new(world, vec![e]);
            history::commit(world);
        }
        Command::Put(thing, at, turn, on) => put(world, thing, at, turn, on),
        Command::Cover(name) => {
            for e in &all { world.entity_mut(*e).insert(Look { material: name.clone() }); }
            history::commit(world);
        }
        Command::Connect(from, to) => {
            let result = logic::connect(world, from, to);
            world.resource_mut::<Editor>().say(result.unwrap_or_else(|e| e));
            history::commit(world);
        }
        Command::SavePrefab(name) => {
            let places: Vec<Vec3> = all.iter().filter_map(|e| world.get::<Transform>(*e)).map(|t| t.translation).collect();
            // Its place is the middle, at the lowest point.
            let frame = *world.resource::<Frame>();
            let up = *frame.up();
            let low = all.iter().filter_map(|e| viewport::bounds(world, *e)).map(|(m, s)| m.dot(up) - (s * up).element_sum().abs() * 0.5).fold(f32::MAX, f32::min);
            let middle = places.iter().sum::<Vec3>() / places.len().max(1) as f32;
            let text = level::some_to_text(world, &all, if low == f32::MAX { middle } else { middle + up * (low - middle.dot(up)) });
            let file = stage::prefab_file(world, &name);
            let result = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&file, text));
            world.resource_mut::<Stage>().forget(&Thing::Prefab(name.clone()));
            world.resource_mut::<Editor>().say(match result { Ok(()) => format!("'{name}' is now among the prefabs"), Err(e) => format!("could not write {}: {e}", file.display()) });
        }
        Command::NewMaterial(name, kind) => canvas::create_from(world, &free_material(world, &name), &kind),
        Command::CopyMaterial(name) => {
            let Some(graph) = world.resource::<Looks>().0.get(&name).map(|e| e.graph.clone()) else { return };
            let name = free_material(world, &name);
            canvas::create(world, &name, graph);
        }
        Command::Trash(thing) => {
            let assets = world.resource::<Engine>().assets.clone();
            let (file, name) = match &thing { Thing::Prefab(n) => (stage::prefab_file(world, n), format!("{n}.ron")), Thing::Material(n) => (assets.join("materials").join(format!("{n}.mat")), format!("{n}.mat")), Thing::Screen(n) => (stillwood_kit::screen::file(world, n), format!("{n} (screen).ron")), _ => return };
            let bin = assets.join("trash");
            // Never over something that is already there.
            let to = std::iter::once(name.clone()).chain((2..).map(|i| format!("{i} {name}"))).map(|n| bin.join(n)).find(|p| !p.exists()).unwrap();
            let result = if file.exists() { std::fs::create_dir_all(&bin).and_then(|_| std::fs::rename(&file, &to)) } else { Ok(()) };
            if let (Thing::Material(n), Ok(())) = (&thing, &result) { world.resource_mut::<Looks>().0.remove(n); }
            if let (Thing::Screen(n), Ok(())) = (&thing, &result) { screens::forget(world, n); }
            world.resource_mut::<Stage>().forget(&thing);
            world.resource_mut::<Editor>().say(match result { Ok(()) => format!("Moved {name} to assets/trash"), Err(e) => format!("could not move {}: {e}", file.display()) });
        }
        Command::Go(name) => if let Some(go) = world.get_resource::<Guest>().and_then(|g| g.go) {
            world.resource_mut::<Editor>().choose(None);
            go(world, &name);
        },
        Command::NewScreen(name, kind) => screens::create(world, &name, &kind),
        Command::ShowScreen(name) => world.resource_scope(|world, mut editor: Mut<Editor>| screens::show(world, &mut editor, &name)),
        Command::PutScreen(show) => {
            let at = in_view(world);
            world.spawn((Placed::default(), Name::new(format!("Screen {}", show.screen)), new_at(world, at), show));
            history::commit(world);
        }
        Command::Open(name, kind) => {
            // They were saved or dropped before.
            keep::drop_now(world);
            let path = levels(world).join(format!("{name}.ron"));
            let new = !path.exists();
            { let mut editor = world.resource_mut::<Editor>(); editor.choose(None); editor.screens.open = None; }
            let result = level::open(world, path).and_then(|_| if new { begin(world, kind) } else { Ok(()) });
            if result.is_ok() { history::restart(world); if new { let _ = level::save(world); } }
            world.resource_mut::<Editor>().say(match result { Ok(()) => format!("This is the level '{name}'"), Err(e) => e });
        }
        Command::SaveAs(name) => {
            let path = levels(world).join(format!("{name}.ron"));
            let old = world.resource_mut::<level::Level>().path.replace(path);
            let result = level::save(world);
            if result.is_err() { world.resource_mut::<level::Level>().path = old; } else { keep::saved(world); }
            world.resource_mut::<Editor>().say(match result { Ok(p) => format!("Saved {}", p.display()), Err(e) => e });
        }
    }
}

fn choose_new(world: &mut World, new: Vec<Entity>) {
    logic::rename_copies(world, &new);
    folders::own_groups(world, &new);
    let mut editor = world.resource_mut::<Editor>();
    editor.choose(new.first().copied());
    editor.also.extend(new.into_iter().skip(1));
    editor.list.single = true;
}

fn new_at(world: &World, at: Vec3) -> Transform { Transform { translation: at, ..world.resource::<Frame>().0 } }

fn put(world: &mut World, thing: Thing, at: Vec3, turn: Quat, on: Option<Entity>) {
    let frame = *world.resource::<Frame>();
    let flat = world.resource::<Editor>().flat.on;
    let place = Transform::from_translation(at).with_rotation(turn * frame.0.rotation).with_scale(frame.0.scale);
    let new = match thing {
        Thing::Model(model) => vec![world.spawn((Name::new(short_name(&model)), Placed { model }, place)).id()],
        Thing::Template(i) => {
            let Some((name, fill)) = world.resource::<Templates>().0.get(i).copied() else { return };
            let mut e = world.spawn((Placed::default(), Name::new(name), place));
            fill(&mut e);
            let up = if flat { Vec3::ZERO } else { stage::rest(&e) };
            e.insert(Transform { translation: at + frame.place(up), ..place });
            vec![e.id()]
        }
        Thing::Sound(file) => vec![world.spawn((Placed::default(), Name::new(short_name(&file)), Sound { file, looped: true, ..default() }, place)).id()],
        Thing::Item(item) => vec![world.spawn((Placed::default(), Name::new(item.clone()), Loot { item, ..default() }, Transform { translation: at + frame.place(Vec3::Y * 0.1), ..place })).id()],
        Thing::Prefab(name) => {
            let text = std::fs::read_to_string(stage::prefab_file(world, &name)).map_err(|e| e.to_string());
            match text.and_then(|t| level::add_text(world, &t, at, turn)) { Ok(new) => new, Err(e) => { world.resource_mut::<Editor>().say(format!("could not read '{name}': {e}")); return; } }
        }
        Thing::Screen(screen) => vec![world.spawn((Placed::default(), Name::new(format!("Screen {screen}")), ShowScreen { screen, ..default() }, place)).id()],
        Thing::Picture(file) if flat => {
            let size = flat::natural_size(world, &file, 1, 1).unwrap_or(Vec2::ONE);
            vec![world.spawn((Placed::default(), Name::new(short_name(&file)), Picture { file, size, ..default() }, place)).id()]
        }
        Thing::Material(_) | Thing::Picture(_) => {
            let Some(on) = on else { world.resource_mut::<Editor>().say("Put it on an object"); return };
            let name = match thing {
                Thing::Material(name) => name,
                Thing::Picture(file) => {
                    let name = short_name(&file);
                    // Blocks have no places for pictures that fit, so theirs come from all sides.
                    if !world.resource::<Looks>().0.contains_key(&name) {
                        let graph = starters::from_picture(&file, world.get::<Block>(on).is_some() || world.get::<Terrain>(on).is_some());
                        world.resource_scope(|world, mut looks: Mut<Looks>| looks.insert(&name, graph, &mut world.resource_mut::<Assets<graph::GraphMaterial>>()));
                    }
                    name
                }
                _ => unreachable!(),
            };
            world.entity_mut(on).insert(Look { material: name });
            world.resource_mut::<Editor>().choose(Some(on));
            return history::commit(world);
        }
    };
    stock(world, &new);
    choose_new(world, new);
    history::commit(world);
}
/// What new objects carry must be known to the game.
fn stock(world: &mut World, new: &[Entity]) {
    let n = stillwood_kit::items::stock(world, new);
    if n > 0 { world.resource_mut::<Editor>().say(format!("{} of the ready made items {} now in the desk \"Game\"", n, if n == 1 { "is" } else { "are" })); }
}

/// Changes to scenes that were left before saving.
fn save_drafts(world: &mut World) -> Result<(), String> {
    let Some(mut drafts) = world.get_resource_mut::<Drafts>() else { return Ok(()) };
    for (path, text) in std::mem::take(&mut drafts.0) { std::fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?; }
    Ok(())
}

fn save_materials(world: &mut World) -> Result<usize, String> {
    let engine = world.resource::<Engine>().clone();
    let mut looks = world.resource_mut::<Looks>();
    let names: Vec<String> = looks.0.iter().filter(|(_, e)| e.unsaved()).map(|(n, _)| n.clone()).collect();
    for n in &names { looks.save(n, &engine)?; }
    Ok(names.len())
}
fn free_material(world: &World, name: &str) -> String {
    let looks = &world.resource::<Looks>().0;
    std::iter::once(name.to_string()).chain((2..).map(|i| format!("{name} {i}"))).find(|n| !looks.contains_key(n)).unwrap()
}

pub(crate) fn levels(world: &World) -> PathBuf {
    let path = world.resource::<level::Level>().path.clone();
    path.and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_else(|| world.resource::<Engine>().assets.join("levels"))
}

/// What every new level has: light, ground, and a place to begin.
pub fn begin_level(world: &mut World) {
    let mut ground = world.spawn((Placed::default(), Name::new("Ground"), Terrain::valley()));
    if ground.world().resource::<Looks>().0.contains_key("Painted ground") { ground.insert(Look { material: "Painted ground".into() }); }
    world.spawn((Placed::default(), Name::new("Sun"), Sun::default(), Sun::default().pose()));
    world.spawn((Placed::default(), Name::new("Player start"), PlayerStart::default(), Transform::from_xyz(0.0, 0.0, -6.0).with_rotation(Quat::from_rotation_y(std::f32::consts::PI))));
    world.write_message(LevelRefresh);
}

/// Everything else that is chosen follows the one with the handles.
fn move_along(editor: Res<Editor>, state: Res<bevy::gizmos::transform_gizmo::TransformGizmoState>, mut places: Query<&mut Transform>, mut last: Local<Option<(Entity, Transform)>>) {
    let now = editor.chosen.and_then(|e| Some((e, *places.get(e).ok()?)));
    if let (Some((a, old)), Some((b, new))) = (*last, now) && a == b && old != new && state.active {
        let (turn, grow) = (new.rotation * old.rotation.inverse(), new.scale / old.scale);
        for e in &editor.also {
            let Ok(mut t) = places.get_mut(*e) else { continue };
            t.translation = new.translation + turn * ((t.translation - old.translation) * grow);
            t.rotation = turn * t.rotation;
            t.scale *= grow;
        }
    }
    *last = now;
}

/// In front of the camera, for things without a place to click.
fn in_view(world: &mut World) -> Vec3 {
    if world.resource::<Editor>().flat.on { return camera(world).and_then(|c| world.get::<Transform>(c)).map_or(Vec3::ZERO, |t| t.translation.round().with_z(0.0)); }
    camera(world).and_then(|c| world.get::<Transform>(c)).map_or(Vec3::ZERO, |t| t.translation + t.forward() * 4.0 * world.resource::<Frame>().unit())
}

pub(crate) fn short_name(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model);
    name.rsplit_once('.').map_or(name, |(a, _)| a).to_string()
}

/// A second object with the same game components.
fn copy(world: &mut World, from: Entity) -> Entity {
    if world.get::<Native>(from).is_some() && let Some(to) = native::copy(world, from, None) {
        if let Some(mut t) = world.get_mut::<Transform>(to) { t.translation += Vec3::new(0.5, 0.0, 0.5); }
        return to;
    }
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let to = world.spawn_empty().id();
    for kind in world.resource::<level::GameComponents>().clone().0 {
        let Some(access) = registry.get_type_data::<ReflectComponent>(kind.id) else { continue };
        let Some(value) = access.reflect(world.entity(from)).and_then(|v| v.to_dynamic().ok()) else { continue };
        access.insert(&mut world.entity_mut(to), &*value, &registry);
    }
    let off = if world.resource::<Editor>().flat.on { Vec3::new(0.5, -0.5, 0.0) } else { Vec3::new(0.5, 0.0, 0.5) };
    if let Some(mut t) = world.get_mut::<Transform>(to) { t.translation += off; }
    to
}

/// The handles belong to the chosen object.
fn focus_gizmo(
    mut commands: Commands,
    (editor, mode, mut settings): (Res<Editor>, Res<State<Mode>>, ResMut<TransformGizmoSettings>),
    window: Single<&Window, With<PrimaryWindow>>,
    old: Query<Entity, With<TransformGizmoFocus>>,
) {
    // Handles that reach below a panel must not catch clicks meant for it.
    settings.axis_hit_distance = if editor.in_view(&window) && !editor.shape.busy() { TransformGizmoSettings::default().axis_hit_distance } else { -1.0 };
    let want = editor.chosen.filter(|_| *mode.get() == Mode::Edit && editor.placing.is_none() && editor.brush.is_none() && !editor.connecting && !editor.flat.on && editor.screens.open.is_none());
    for e in &old { if Some(e) != want { commands.entity(e).remove::<TransformGizmoFocus>(); } }
    if let Some(e) = want && !old.contains(e) { commands.entity(e).try_insert(TransformGizmoFocus); }
}

/// The game's own settings menu stays out of the way while editing.
fn follow_mode(mode: Res<State<Mode>>, menu: Option<ResMut<Menu>>) {
    let Some(mut menu) = menu else { return };
    let locked = *mode.get() == Mode::Edit;
    if menu.locked != locked { menu.locked = locked; }
}

/// Bevy draws the handles with a camera of their own; the panels use it too, to cover them. By default it wipes the picture below and has another field of view.
fn overlay(
    mut commands: Commands,
    main: Single<(&Projection, Has<Hdr>), With<EngineCamera>>,
    mut others: Query<(Entity, &mut Camera, &mut Projection), (With<Camera3d>, Without<EngineCamera>, With<RenderLayers>)>,
    handles: Query<&RenderLayers, With<TransformGizmoMeshMarker>>,
    layers: Query<&RenderLayers>,
    mut done: Local<bool>,
) {
    for (e, mut camera, mut projection) in &mut others {
        // The game may have such cameras as well. This one sees the handles.
        if camera.order != 1 || !layers.get(e).is_ok_and(|l| handles.iter().next().is_some_and(|h| h == l)) { continue; }
        if !*done {
            *done = true;
            camera.clear_color = ClearColorConfig::Custom(Color::NONE);
            camera.output_mode = CameraOutputMode::Write { blend_state: Some(BlendState::ALPHA_BLENDING), clear_color: ClearColorConfig::None };
            commands.entity(e).insert((Tonemapping::None, DebandDither::Disabled, Msaa::Sample4, PrimaryEguiContext));
            if main.1 { commands.entity(e).insert(Hdr); }
        }
        let (Projection::Perspective(from), Projection::Perspective(to)) = (main.0, &*projection) else { continue };
        if from.fov != to.fov { *projection = main.0.clone(); }
    }
}

fn back_to_edit(world: &mut World) {
    world.resource_mut::<Editor>().line.held = false;
    let Some((text, path, view)) = world.resource_mut::<Editor>().before.take() else { return };
    world.resource_mut::<Time<Virtual>>().unpause();
    // The player went elsewhere, and there it is where editing goes on.
    if world.resource::<level::Level>().path != path { return; }
    if let Err(e) = level::apply_text(world, &text) { error!("could not restore the level: {e}"); }
    if let (Some(c), Some(view)) = (camera(world), view) { world.entity_mut(c).insert(view); }
}

/// What was changed about a guest game while it is edited.
#[derive(Resource, Default)]
struct Aside { ui: HashMap<Entity, Visibility>, view: Option<Projection>, part: Option<Viewport> }

/// A desk that is open while playing takes the lower part of the window. The game gets the rest, so that its words and displays are seen.
fn above_desk(mode: Res<State<Mode>>, editor: Res<Editor>, guest: Option<Res<Guest>>, window: Single<&Window, With<PrimaryWindow>>, mut camera: Single<&mut Camera, With<EngineCamera>>, mut ours: Local<bool>) {
    let open = *mode.get() == Mode::Play && guest.is_none() && (editor.desk.open.is_some_and(|d| d.1 != desk::Of::Pattern) || editor.line.open.is_some());
    let all = window.physical_size();
    let tall = ((editor.view.max.y * window.scale_factor()) as u32).min(all.y);
    // Too small to be a picture, as for a moment while the window changes.
    let want = (open && tall > 64 && tall < all.y && all.x > 0).then(|| UVec2::new(all.x, tall));
    if want.is_none() && !*ours { return; }
    if camera.viewport.as_ref().map(|v| v.physical_size) != want { camera.viewport = want.map(|physical_size| Viewport { physical_size, ..default() }); }
    *ours = want.is_some();
}

/// The game's clock stands while editing.
fn rest_time(mode: Res<State<Mode>>, guest: Res<Guest>, mut clock: ResMut<Time<Virtual>>, mut was: Local<bool>) {
    let edit = *mode.get() == Mode::Edit;
    if edit && !guest.keep_time { if !clock.is_paused() { clock.pause(); } } else if *was && !edit { clock.unpause(); }
    *was = edit;
}

/// Menus and displays of the game would cover the level.
fn put_ui_aside(mode: Res<State<Mode>>, mut aside: ResMut<Aside>, mut roots: Query<(Entity, &mut Visibility), (With<Node>, Without<ChildOf>, Without<ScreenRoot>)>) {
    if *mode.get() == Mode::Edit {
        for (e, mut v) in &mut roots { if *v != Visibility::Hidden { aside.ui.insert(e, *v); *v = Visibility::Hidden; } }
    } else if !aside.ui.is_empty() {
        for (e, old) in aside.ui.drain() { if let Ok((_, mut v)) = roots.get_mut(e) { *v = old; } }
    }
}

/// Flying around needs perspective, which games seen from above may not have.
fn flat_view(mode: Res<State<Mode>>, frame: Res<Frame>, mut aside: ResMut<Aside>, camera: Single<(&mut Projection, &mut Camera), With<EngineCamera>>) {
    let edit = *mode.get() == Mode::Edit;
    let (mut camera, mut place) = camera.into_inner();
    // Nor does the game's part of the window fit between the panels.
    if edit && place.viewport.is_some() { aside.part = place.viewport.take(); } else if !edit && let Some(old) = aside.part.take() { place.viewport = Some(old); }
    if edit && matches!(*camera, Projection::Orthographic(_)) {
        aside.view = Some(camera.clone());
        *camera = Projection::Perspective(PerspectiveProjection { fov: 50f32.to_radians(), near: 0.05 * frame.unit(), far: 2000.0 * frame.unit(), ..default() });
    } else if !edit && let Some(old) = aside.view.take() { *camera = old; }
}

/// The game shows another scene. Keep what was changed here, then load its level.
fn go_along(world: &mut World) {
    let (scene, level) = (world.resource::<stillwood::guest::Scene>().0.clone(), world.resource::<level::Level>());
    let (old, saved) = (level.path.clone(), level.saved.clone());
    if scene.is_empty() || old.as_ref().and_then(|p| p.file_stem()?.to_str()) == Some(scene.as_str()) { return; }
    if let Some(old) = old {
        let before = world.resource_mut::<Editor>().before.take();
        let text = match before { Some((text, ..)) => text, None => level::to_text(world) };
        let first = world.resource::<History>().past.is_empty();
        if saved.as_ref() != Some(&text) && !(saved.is_none() && first) { world.resource_mut::<Drafts>().0.insert(old, text); }
        // So that Stop has something to go back to.
        if *world.resource::<State<Mode>>().get() == Mode::Play { world.resource_mut::<Editor>().before = Some((String::new(), None, None)); }
    }
    world.resource_mut::<Editor>().choose(None);
    follow_scene(world);
    *world.resource_mut::<History>() = History::default();
}
