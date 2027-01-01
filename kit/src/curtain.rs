//! A dark screen before the first picture. The game waits behind it until models, light and shaders are ready, so that
//! nobody misses the beginning of a cutscene or falls while the picture is still incomplete.
use bevy::prelude::*;
use stillwood::{bake, capture::Compiling, prelude::*};

#[derive(Component)]
struct Curtain;

#[derive(Default)]
struct Wait { over: bool, held: bool, total: f32, quiet: f32 }

/// After so many seconds the game begins anyway.
const MOST: f32 = 40.0;

fn curtain(
    mut w: Local<Wait>, mut commands: Commands, (mode, real, mut clock): (Res<State<Mode>>, Res<Time<Real>>, ResMut<Time<Virtual>>),
    (compiling, loading, scene, light): (Option<Res<Compiling>>, Option<Res<Loading>>, Option<Res<bake::BakeScene>>, Option<Res<bake::Light>>), mut curtains: Query<(Entity, &mut BackgroundColor), With<Curtain>>,
) {
    let dt = real.delta_secs().min(0.1);
    if w.over {
        // It clears within half a second.
        for (e, mut c) in &mut curtains { let a = c.0.alpha() - dt * 2.0; if a <= 0.0 { commands.entity(e).despawn(); } else { c.0.set_alpha(a); } }
        return;
    }
    // The editor shows everything as it comes, and has it ready when Play is pressed. Tests have no pictures.
    let (Some(compiling), Mode::Play) = (compiling, mode.get()) else { w.over = true; if w.held { clock.unpause(); } return };
    if curtains.is_empty() {
        commands.spawn((Curtain, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, BackgroundColor(Color::BLACK), GlobalZIndex(i32::MAX - 10), Pickable::IGNORE));
    }
    clock.pause();
    w.held = true;
    w.total += dt;
    let ready = compiling.is_done() && loading.is_none_or(|l| l.is_done()) && (scene.is_none() || light.is_none_or(|l| l.ready));
    w.quiet = if ready { w.quiet + dt } else { 0.0 };
    if w.quiet > 1.0 || w.total > MOST { w.over = true; clock.unpause(); }
}

pub(crate) struct CurtainPlugin;
impl Plugin for CurtainPlugin { fn build(&self, app: &mut App) { app.add_systems(PreUpdate, curtain); } }
