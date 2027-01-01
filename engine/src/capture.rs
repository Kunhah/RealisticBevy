//! Unattended runs for measuring and testing: a timed flight, single screenshots, motion sequences and scripted
//! input. Insert `Capture` to start one. The program exits when it is done.
use crate::{bake, camera::EngineCamera, settings::{Preset, Settings}, textures::Loading};
use bevy::{
    camera::SubCameraView,
    math::DVec2,
    diagnostic::DiagnosticsStore,
    ecs::message::MessageUpdateSystems,
    input::{ButtonState, keyboard::{Key, KeyboardInput, NativeKey, NativeKeyCode}, mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel}, touch::TouchPhase},
    platform::collections::HashMap,
    prelude::*,
    render::{Render, RenderApp, render_resource::PipelineCache, view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk}},
    time::Real,
    window::{PrimaryWindow, WindowEvent},
};
use std::{collections::VecDeque, path::PathBuf, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

const WARMUP_SECONDS: f32 = 5.0;

#[derive(Resource, Clone)]
pub struct Capture {
    pub task: Task,
    /// Where the camera is at a point from 0 to 1 along its flight. For `Bench` and `Motion`.
    pub path: Arc<dyn Fn(f32) -> Transform + Send + Sync>,
    /// Length of the path in metres.
    pub length: f32,
    /// Set this once your scene is complete. Textures and baked light are waited for in any case.
    pub scene_ready: bool,
}

#[derive(Clone, Debug)]
pub enum Task {
    /// Fly along the path and print frame times.
    Bench { seconds: f32 },
    /// Save one picture from where the camera stands.
    Shot { file: PathBuf },
    Motion(Motion),
    Script(VecDeque<Action>),
}

/// Save evenly spaced steps along the path with the wind stopped. `tools/motion.py` scores their flicker.
#[derive(Clone, Debug)]
pub struct Motion {
    pub folder: PathBuf,
    pub steps: u32,
    /// Metres between steps. The default is walking speed at 70 frames a second.
    pub stride: f32,
    /// Average this many renders per step, each shifted by part of a pixel: the ideal, flicker-free picture.
    pub samples: u32,
    /// Start of the walk as a share of the path.
    pub from: f32,
}
impl Default for Motion {
    fn default() -> Self { Self { folder: PathBuf::new(), steps: 24, stride: 0.02, samples: 1, from: 0.3 } }
}

/// One step of simulated input.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Key(KeyCode, ButtonState),
    /// Put the cursor at this pixel.
    Move(DVec2),
    /// Put the cursor this far from the middle of the window, where 1 is its height. Hits the same thing in any window.
    Aim(DVec2),
    /// The left mouse button.
    Button(ButtonState),
    /// The right one.
    Other(ButtonState),
    /// Turn the wheel, upwards if more than 0.
    Roll(f32),
    /// Mouse movement without a cursor, as when looking around.
    Look(Vec2),
    /// One typed character.
    Type(char),
    /// Change a setting directly.
    Set(String, String),
    Wait(f32),
    Shot(PathBuf),
}
impl Action {
    /// Read a list such as `Escape;ArrowDown;click 200 300;drag 1 2 3 4;right 1 2 3 4;roll -2;move 5 6;press;lift;hold KeyW;wait 1;release KeyW;look 90 0;type rock;set haze 0;shot a.png`.
    pub fn parse(text: &str) -> Result<VecDeque<Self>, String> {
        use ButtonState::{Pressed, Released};
        let keys = [
            KeyCode::Escape, KeyCode::Tab, KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Enter, KeyCode::Space,
            KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6, KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD,
            KeyCode::KeyE, KeyCode::KeyF, KeyCode::KeyR, KeyCode::KeyV, KeyCode::KeyT, KeyCode::KeyC, KeyCode::KeyQ, KeyCode::F7, KeyCode::F9, KeyCode::KeyY, KeyCode::KeyZ, KeyCode::Delete, KeyCode::ControlLeft, KeyCode::ShiftLeft, KeyCode::AltLeft, KeyCode::KeyI, KeyCode::KeyX, KeyCode::Backspace,
            KeyCode::KeyB, KeyCode::KeyG, KeyCode::KeyH, KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyM, KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyU, KeyCode::F8, KeyCode::F10, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
        ];
        let key = |name: &str| keys.into_iter().find(|k| format!("{k:?}") == name).ok_or_else(|| format!("unknown key '{name}'"));
        let mut out = VecDeque::new();
        for a in text.split(';').map(str::trim).filter(|a| !a.is_empty()) {
            let words: Vec<&str> = a.split_whitespace().collect();
            let n = |i: usize| words[i].parse::<f64>().map_err(|_| format!("'{a}' needs numbers"));
            match (words[0], words.len()) {
                ("click", 3) => out.extend([Self::Move(DVec2::new(n(1)?, n(2)?)), Self::Button(Pressed), Self::Button(Released)]),
                ("move", 3) => out.push_back(Self::Move(DVec2::new(n(1)?, n(2)?))),
                ("press", 1) => out.push_back(Self::Button(Pressed)),
                ("lift", 1) => out.push_back(Self::Button(Released)),
                ("drag", 5) => out.extend([
                    Self::Move(DVec2::new(n(1)?, n(2)?)), Self::Button(Pressed), Self::Move(DVec2::new(n(3)?, n(4)?)), Self::Button(Released),
                ]),
                ("right", 5) => out.extend([
                    Self::Move(DVec2::new(n(1)?, n(2)?)), Self::Other(Pressed), Self::Move(DVec2::new(n(3)?, n(4)?)), Self::Other(Released),
                ]),
                ("roll", 2) => out.push_back(Self::Roll(n(1)? as f32)),
                ("look", 3) => out.push_back(Self::Look(DVec2::new(n(1)?, n(2)?).as_vec2())),
                ("type", 2) => out.extend(words[1].chars().map(Self::Type)),
                ("hold", 2) => out.push_back(Self::Key(key(words[1])?, Pressed)),
                ("release", 2) => out.push_back(Self::Key(key(words[1])?, Released)),
                ("set", 3) => out.push_back(Self::Set(words[1].into(), words[2].into())),
                ("wait", 2) => out.push_back(Self::Wait(n(1)? as f32)),
                ("shot", 2) => out.push_back(Self::Shot(words[1].into())),
                (name, 1) => {
                    let key = key(name)?;
                    out.extend([Self::Key(key, Pressed), Self::Key(key, Released)]);
                }
                _ => return Err(format!("cannot read '{a}'")),
            }
        }
        Ok(out)
    }
}

pub(crate) struct CapturePlugin;
impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        let compiling = Compiling::default();
        if let Some(render) = app.get_sub_app_mut(RenderApp) { render.insert_resource(compiling.clone()).add_systems(Render, count_compiling); }
        app.insert_resource(compiling).init_resource::<Ready>().init_resource::<Film>()
            // Stopped from the start, so the wind stands the same way in every sequence.
            .add_systems(PreUpdate, (|mut clock: ResMut<Time<Virtual>>| clock.pause())
                .run_if(resource_added::<Capture>.and_then(|c: Res<Capture>| matches!(c.task, Task::Motion(_)))))
            .add_systems(Update, (fly, shoot, film).run_if(ready))
            // Ahead of everything that reads input.
            .add_systems(First, (ignore_real_input, prepare, play.run_if(ready)).chain().after(MessageUpdateSystems));
    }
}

/// Shaders the graphics driver has yet to compile, counted by the render world.
#[derive(Resource, Clone, Default)]
pub struct Compiling(Arc<AtomicUsize>);
impl Compiling {
    pub fn is_done(&self) -> bool { self.0.load(Ordering::Relaxed) == 0 }
}

fn count_compiling(cache: Res<PipelineCache>, compiling: Res<Compiling>) {
    compiling.0.store(cache.waiting_pipelines().count(), Ordering::Relaxed);
}

/// Whether the task may begin. Once true it stays so.
#[derive(Resource, Default)]
struct Ready(bool);

fn ready(ready: Res<Ready>) -> bool { ready.0 }

/// Wait for the scene, and then for a quiet second without new shaders. Until its shader is there an object is missing
/// from the picture, and some drivers crash when the program ends while they compile.
fn prepare(
    capture: Option<Res<Capture>>,
    (loading, scene, light): (Res<Loading>, Option<Res<bake::BakeScene>>, Res<bake::Light>),
    (compiling, time): (Res<Compiling>, Res<Time<Real>>),
    (mut ready, mut quiet, mut total): (ResMut<Ready>, Local<f32>, Local<f32>),
) {
    if ready.0 || !capture.is_some_and(|c| c.scene_ready) || !loading.is_done() || !(scene.is_none() || light.ready) { return; }
    *total += time.delta_secs();
    // One long frame says nothing about being quiet.
    if compiling.0.load(Ordering::Relaxed) == 0 { *quiet += time.delta_secs().min(0.1); } else { *quiet = 0.0; }
    if *total > 90.0 { warn!("shaders are still compiling after 90 s, starting anyway"); }
    ready.0 = *quiet > 1.0 || *total > 90.0;
}

#[derive(Default)]
struct Run {
    elapsed: f32,
    frames: Vec<f32>,
    passes: HashMap<String, (f64, u32)>,
}

fn fly(
    mut run: Local<Run>,
    (time, capture, settings, store): (Res<Time<Real>>, Res<Capture>, Res<Settings>, Res<DiagnosticsStore>),
    window: Single<&Window>,
    mut camera: Single<&mut Transform, With<EngineCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Task::Bench { seconds } = capture.task else { return };
    run.elapsed += time.delta_secs();
    // Hold still at first so pipeline compilation and uploads do not count.
    let t = (run.elapsed - WARMUP_SECONDS) / seconds;
    if t < 0.0 { return; }
    **camera = (capture.path)(t.min(1.0));
    run.frames.push(time.delta_secs() * 1000.0);
    for d in store.iter() {
        // Passes that stopped running keep their last value.
        if d.measurement().is_none_or(|m| m.time.elapsed().as_secs_f32() > 0.5) { continue; }
        let path = d.path().as_str();
        if let (Some(name), Some(ms)) = (path.strip_prefix("render/").and_then(|p| p.strip_suffix("/elapsed_gpu")), d.value()) {
            let entry = run.passes.entry(name.to_string()).or_default();
            entry.0 += ms;
            entry.1 += 1;
        }
    }
    if t < 1.0 { return; }

    let mut sorted = run.frames.clone();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    let mean = sorted.iter().sum::<f32>() / n as f32;
    let worst = &sorted[n - (n / 100).max(1)..];
    let low = worst.iter().sum::<f32>() / worst.len() as f32;
    println!("\n=== {} | {:?} | {}x{} | {} frames in {:.0} s ===", settings.preset().map_or("custom", Preset::name), settings.anti_aliasing, window.physical_width(), window.physical_height(), n, seconds);
    println!("average {:.1} fps ({mean:.2} ms) | 1% low {:.1} fps | median {:.2} ms | p99 {:.2} ms", 1000.0 / mean, 1000.0 / low, sorted[n / 2], sorted[n * 99 / 100]);
    let stutters = run.frames.iter().filter(|f| **f > 1.5 * sorted[n / 2]).count();
    println!("stutters (frames over 1.5x the median): {stutters} | longest frame {:.1} ms", sorted[n - 1]);
    let mut passes: Vec<_> = run.passes.iter().map(|(k, (sum, count))| (sum / *count as f64, k)).collect();
    passes.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("GPU time per pass:");
    for (ms, name) in passes.iter().filter(|p| p.0 > 0.05) {
        println!("  {ms:6.2} ms  {name}");
    }
    exit.write(AppExit::Success);
}

fn shoot(mut commands: Commands, (mut frame, mut waited): (Local<u32>, Local<f32>), time: Res<Time<Real>>, capture: Res<Capture>) {
    let Task::Shot { file } = &capture.task else { return };
    *waited += time.delta_secs();
    if *waited < WARMUP_SECONDS { return; }
    *frame += 1;
    // Give TAA time to settle.
    if *frame == 30 {
        commands.spawn(Screenshot::primary_window())
            .observe(save_to_disk(file.clone()))
            .observe(|_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| { exit.write(AppExit::Success); });
    }
}

/// Someone may be typing while a script runs.
fn ignore_real_input(
    capture: Option<Res<Capture>>,
    (mut keys, mut moves, mut buttons, mut motion, mut wheel, mut all): (ResMut<Messages<KeyboardInput>>, ResMut<Messages<CursorMoved>>, ResMut<Messages<MouseButtonInput>>, ResMut<Messages<MouseMotion>>, ResMut<Messages<MouseWheel>>, ResMut<Messages<WindowEvent>>),
) {
    if !capture.is_some_and(|c| matches!(c.task, Task::Script(_))) { return; }
    keys.clear();
    moves.clear();
    buttons.clear();
    motion.clear();
    wheel.clear();
    all.clear();
}

/// Feed the script to the same input messages a keyboard and mouse produce.
fn play(
    mut commands: Commands,
    (mut capture, mut settings, time, mut wait): (ResMut<Capture>, ResMut<Settings>, Res<Time<Real>>, Local<Option<f32>>),
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    (mut keys, mut buttons, mut moves, mut motion, mut wheel, mut all, mut exit): (MessageWriter<KeyboardInput>, MessageWriter<MouseButtonInput>, MessageWriter<CursorMoved>, MessageWriter<MouseMotion>, MessageWriter<MouseWheel>, MessageWriter<WindowEvent>, MessageWriter<AppExit>),
) {
    let Task::Script(actions) = &mut capture.bypass_change_detection().task else { return };
    let left = wait.get_or_insert(WARMUP_SECONDS);
    *left -= time.delta_secs();
    if *left > 0.0 { return; }
    // Long enough for a frame or more between any two steps.
    *left = 0.1;
    let (window, mut view) = window.into_inner();
    match actions.pop_front() {
        Some(Action::Key(key_code, state)) => {
            let logical_key = match key_code { KeyCode::ShiftLeft => Key::Shift, KeyCode::ControlLeft => Key::Control, _ => Key::Unidentified(NativeKey::Unidentified) };
            keys.write(KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window });
        }
        Some(action @ (Action::Move(_) | Action::Aim(_))) => {
            let p = match action {
                Action::Aim(p) => p * view.physical_height() as f64 + view.physical_size().as_dvec2() * 0.5,
                Action::Move(p) => p,
                _ => unreachable!(),
            };
            view.set_physical_cursor_position(Some(p));
            let moved = CursorMoved { window, position: p.as_vec2() / view.scale_factor(), delta: None };
            all.write(moved.clone().into());
            moves.write(moved);
        }
        Some(Action::Roll(y)) => {
            let turned = MouseWheel { unit: MouseScrollUnit::Line, x: 0.0, y, window, phase: TouchPhase::Moved };
            all.write(turned.into());
            wheel.write(turned);
        }
        Some(action @ (Action::Button(state) | Action::Other(state))) => {
            let button = MouseButtonInput { button: if matches!(action, Action::Button(_)) { MouseButton::Left } else { MouseButton::Right }, state, window };
            all.write(button.into());
            buttons.write(button);
        }
        Some(Action::Look(delta)) => { motion.write(MouseMotion { delta }); }
        Some(Action::Type(c)) => {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                keys.write(KeyboardInput {
                    key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified), logical_key: Key::Character(c.to_string().into()),
                    state, text: Some(c.to_string().into()), repeat: false, window,
                });
            }
        }
        Some(Action::Set(k, v)) => if let Err(e) = settings.set(&k, &v) { error!("{e}"); },
        Some(Action::Wait(s)) => *left = s,
        Some(Action::Shot(file)) => { commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file)); *left = 0.5; }
        None => { exit.write(AppExit::Success); }
    }
}

#[derive(Resource, Default)]
struct Film {
    /// Pictures still being averaged, by step: summed bytes and how many renders they hold.
    open: HashMap<u32, (Vec<u32>, u32)>,
    saved: u32,
}

/// Walk the path in equal steps with the wind stopped, so that any flicker comes from rendering alone.
fn film(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut waited: Local<f32>,
    (time, capture): (Res<Time<Real>>, Res<Capture>),
    window: Single<&Window>,
    camera: Single<(&mut Transform, &mut Camera), With<EngineCamera>>,
) {
    let Task::Motion(m) = capture.task.clone() else { return };
    *waited += time.delta_secs();
    let step = *frame / m.samples;
    let (mut transform, mut camera) = camera.into_inner();
    *transform = (capture.path)(m.from + step.min(m.steps - 1) as f32 * m.stride / capture.length);
    // Longer than the benchmark: here a single unfinished picture would spoil the result.
    if *waited < WARMUP_SECONDS + 2.0 || step >= m.steps { return; }

    let halton = |base: u32| {
        let (mut i, mut f, mut r) = (*frame % m.samples + 1, 1.0, 0.0);
        while i > 0 { f /= base as f32; r += f * (i % base) as f32; i /= base; }
        r - 0.5
    };
    if m.samples > 1 {
        let full_size = window.physical_size();
        camera.sub_camera_view = Some(SubCameraView { full_size, offset: Vec2::new(halton(2), halton(3)), size: full_size });
    }
    commands.spawn(Screenshot::primary_window()).observe(move |shot: On<ScreenshotCaptured>, mut film: ResMut<Film>, mut exit: MessageWriter<AppExit>| {
        let image = shot.image.clone().try_into_dynamic().expect("readable screenshot").to_rgb8();
        let (sum, count) = film.open.entry(step).or_insert_with(|| (vec![0; image.as_raw().len()], 0));
        sum.iter_mut().zip(image.as_raw()).for_each(|(s, v)| *s += *v as u32);
        *count += 1;
        if *count < m.samples { return; }
        let bytes: Vec<u8> = sum.iter().map(|s| ((s + m.samples / 2) / m.samples) as u8).collect();
        let mut file = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
        file.extend(bytes);
        std::fs::create_dir_all(&m.folder).and_then(|_| std::fs::write(m.folder.join(format!("{step:04}.ppm")), file)).expect("saving a frame");
        film.open.remove(&step);
        film.saved += 1;
        if film.saved == m.steps { exit.write(AppExit::Success); }
    });
    *frame += 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_read() {
        let a = Action::parse("Escape; drag 1 2 3 4;set haze 0; ").unwrap();
        assert_eq!(a.len(), 7);
        assert_eq!(a[6], Action::Set("haze".into(), "0".into()));
        for bad in ["Escapee", "click 1", "click a b", "wait x"] { assert!(Action::parse(bad).is_err(), "{bad}"); }
    }
}
