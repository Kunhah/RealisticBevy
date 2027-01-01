//! Lamps for the level. The sun is `stillwood::camera::Sun`.
use crate::flat::FlatView;
use crate::{KitSystems, logic::{Progress, Signal}, timeline::{Power, Tint, color_of}};
use bevy::prelude::*;
use stillwood::{guest::Frame, prelude::*};

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub enum LampKind {
    #[default]
    Point,
    /// Shines along the object's -Z. The angle is from the middle to the edge, in degrees.
    Spot { angle: f32 },
}

/// A lamp costs little without shadows; keep those for the few that need them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Lamp {
    pub kind: LampKind,
    pub color: Color,
    /// A household bulb has 800, a street lamp 10 000. At the exposure for daylight (12) neither is noticed; with 6 or
    /// 7 they light up a room.
    pub lumens: f32,
    /// Nothing beyond this many metres is lit.
    pub range: f32,
    pub shadows: bool,
    /// 0 is steady, 1 flickers down to darkness.
    pub flicker: f32,
    /// This signal switches it on and off.
    pub on: String,
    /// Whether it is on at the start.
    pub lit: bool,
}
impl Default for Lamp {
    fn default() -> Self { Self { kind: LampKind::Point, color: Color::srgb(1.0, 0.82, 0.6), lumens: 20_000.0, range: 12.0, shadows: false, flicker: 0.0, on: String::new(), lit: true } }
}

fn switch(mut signals: MessageReader<Signal>, mut lamps: Query<(&Lamp, &mut Progress)>) {
    for s in signals.read().filter(|s| !s.name.is_empty()) {
        for (l, mut p) in &mut lamps { if l.on == s.name { p.lit = Some(!p.lit.unwrap_or(l.lit)); } }
    }
}

fn shine(
    mut commands: Commands, mut removed: RemovedComponents<Lamp>, time: Res<Time>, frame: Res<Frame>, flat: Query<(), With<FlatView>>,
    mut lamps: Query<(Entity, Ref<Lamp>, Option<&Progress>, Option<&mut PointLight>, Option<&mut SpotLight>, (Option<&Tint>, Option<&Power>))>,
) {
    for e in removed.read() { if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(PointLight, SpotLight)>(); } }
    for (e, lamp, progress, point, spot, (tint, strength)) in &mut lamps {
        let color = color_of(&lamp, tint);
        let lit = progress.and_then(|p| p.lit).unwrap_or(lamp.lit);
        // Light thins out with the square of the distance, whatever that is measured in.
        let (unit, range) = (frame.unit(), lamp.range * frame.unit());
        let mut power = if lit { lamp.lumens.max(0.0) } else { 0.0 } * unit * unit * strength.map_or(1.0, |p| p.0);
        // Pictures count as brightly lit without lamps, so to be noticed there they have to be much stronger.
        if !flat.is_empty() { power *= 40.0; }
        if lamp.flicker > 0.0 {
            // Each lamp has its own rhythm.
            let t = time.elapsed_secs() * 9.0 + e.index_u32() as f32 * 7.3;
            let wave = 0.5 + 0.5 * (t.sin() * 0.5 + (t * 2.27 + 1.0).sin() * 0.3 + (t * 5.11).sin() * 0.2);
            power *= 1.0 - lamp.flicker.min(1.0) * wave;
        }
        if lamp.is_changed() || (point.is_none() && spot.is_none()) {
            let mut e = commands.entity(e);
            match lamp.kind {
                LampKind::Point => e.try_remove::<SpotLight>().try_insert(PointLight { color, intensity: power, range, shadow_maps_enabled: lamp.shadows, ..default() }),
                LampKind::Spot { angle } => {
                    let outer_angle = angle.clamp(1.0, 85.0).to_radians();
                    e.try_remove::<PointLight>().try_insert(SpotLight { color, intensity: power, range, shadow_maps_enabled: lamp.shadows, outer_angle, inner_angle: outer_angle * 0.7, ..default() })
                }
            };
            continue;
        }
        if let Some(mut p) = point && (p.intensity != power || p.color != color) { (p.intensity, p.color) = (power, color); }
        if let Some(mut s) = spot && (s.intensity != power || s.color != color) { (s.intensity, s.color) = (power, color); }
    }
}

/// In flat levels lamps hang in front of the pictures. In the same plane they would only graze them.
fn lift(flat: Query<(), With<FlatView>>, mut lamps: Query<(&Lamp, &mut GlobalTransform)>) {
    if flat.is_empty() { return; }
    for (l, mut place) in &mut lamps {
        let (z, (scale, turn, at)) = (l.range * 0.35, place.to_scale_rotation_translation());
        if at.z != z { *place = Transform { translation: at.with_z(z), rotation: turn, scale }.into(); }
    }
}

pub(crate) struct LampPlugin;
impl Plugin for LampPlugin {
    fn build(&self, app: &mut App) { app.init_resource::<Frame>().game_component::<Lamp>().add_systems(Update, (switch.in_set(KitSystems::React), shine.after(KitSystems::React)))
        .add_systems(PostUpdate, lift.after(TransformSystems::Propagate).before(bevy::light::SimulationLightSystems::AssignLightsToClusters)); }
}
