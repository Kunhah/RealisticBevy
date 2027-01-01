//! What happens in Play mode: walking through the forest, and behaviours that objects can have.
use crate::{Stage, forest};
use bevy::{camera_controller::free_camera::FreeCameraState, prelude::*};
use stillwood::prelude::*;
use stillwood_kit::{player::spawn_player, prelude::*};

pub struct GamePlugin;
impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        // Saved with the level and shown in the editor.
        app.game_component::<Spin>().game_component::<Bob>()
            .add_systems(Update, ((arrive, fly).chain().in_set(KitSystems::Think), (spin, bob).run_if(in_state(Mode::Play))));
    }
}

/// Turns around its upright axis.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
pub struct Spin {
    /// Degrees per second.
    pub speed: f32,
}
impl Default for Spin {
    fn default() -> Self { Self { speed: 45.0 } }
}

/// Floats up and down.
#[derive(Component, Reflect, Clone, Debug)]
#[reflect(Component, Default)]
pub struct Bob {
    /// Metres.
    pub height: f32,
    /// Seconds for once up and down.
    pub period: f32,
}
impl Default for Bob {
    fn default() -> Self { Self { height: 0.3, period: 2.5 } }
}

fn spin(time: Res<Time>, mut objects: Query<(&Spin, &mut Transform)>) {
    for (s, mut t) in &mut objects { t.rotate_y(s.speed.to_radians() * time.delta_secs()); }
}

fn bob(time: Res<Time>, mut objects: Query<(&Bob, &mut Transform)>) {
    // The difference to the last frame, so that it works together with other movement.
    let at = |b: &Bob, t: f32| (t / b.period.max(0.05) * std::f32::consts::TAU).sin() * b.height;
    let (now, delta) = (time.elapsed_secs(), time.delta_secs());
    for (b, mut t) in &mut objects { t.translation.y += at(b, now) - at(b, now - delta); }
}

// ---------------------------------------------------------------- the player

/// Without a `PlayerStart` in the level, the player begins where the camera is.
fn arrive(
    mut commands: Commands, players: Query<(), With<Player>>, starts: Query<(), With<PlayerStart>>,
    mut camera: Single<(&Transform, &mut FreeCameraState), With<EngineCamera>>, stage: Res<State<Stage>>,
) {
    if camera.1.enabled && players.is_empty() { camera.1.enabled = false; }
    if !players.is_empty() || !starts.is_empty() || *stage.get() != Stage::Running { return; }
    let start = PlayerStart { model: forest::HIKER.into(), ..default() };
    let player = spawn_player(&mut commands, &start, standing(camera.0));
    commands.entity(player).insert(Walker { height: HEIGHT, ..default() });
}

const HEIGHT: f32 = 1.8;

/// The feet of someone who sees what this camera sees, but not below the ground.
pub fn standing(eye: &Transform) -> Transform {
    let p = eye.translation;
    Transform::from_xyz(p.x, (p.y - HEIGHT * 0.92).max(forest::height(p.x, p.z)), p.z).with_rotation(eye.rotation)
}

/// V changes between walking and flying.
fn fly(controls: Controls, player: Single<(&mut Player, &mut Transform, &mut Gait)>, camera: Single<(&Transform, &mut FreeCameraState), (With<EngineCamera>, Without<Player>)>) {
    let ((mut player, mut place, mut gait), (view, mut free)) = (player.into_inner(), camera.into_inner());
    if controls.just_pressed("fly") {
        player.active = !player.active;
        if player.active { player.put(&mut place, &mut gait, standing(view)); }
    }
    let on = !player.active && !controls.blocked();
    if free.enabled != on { free.enabled = on; }
}
