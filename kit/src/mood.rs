//! Places with a light, colour and haze of their own: a cold cave, a golden garden, a sickly swamp.
use crate::{logic::Signal, timeline::Power};
use bevy::{post_process::effect_stack::Vignette, prelude::*, render::view::ColorGrading};
use stillwood::{haze::Air, prelude::*};

/// Works inside of its box, and fades in from the edge. With `everywhere` it is the mood of the whole level.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Mood {
    pub size: Vec3,
    /// Metres from the edge until it has its full strength.
    pub fade: f32,
    pub everywhere: bool,
    /// This signal switches it on and off.
    pub on: String,
    /// Whether it works at the start.
    pub lit: bool,
    /// Steps of a camera: 1 is twice as bright, -1 half.
    pub brightness: f32,
    /// Below 0 is blue, above 0 orange.
    pub warmth: f32,
    /// Below 0 is green, above 0 pink.
    pub tint: f32,
    /// 0 is black and white, 1 as always, 2 garish.
    pub saturation: f32,
    pub contrast: f32,
    /// Darker corners.
    pub vignette: f32,
    /// Times as thick. Only outdoors, where the level has baked light.
    pub haze: f32,
    pub haze_color: Color,
}
impl Default for Mood { fn default() -> Self { Self { size: Vec3::new(10.0, 5.0, 10.0), fade: 2.0, everywhere: false, on: String::new(), lit: true, brightness: 0.0, warmth: 0.0, tint: 0.0, saturation: 1.0, contrast: 1.0, vignette: 0.0, haze: 1.0, haze_color: Color::srgb(0.82, 0.84, 0.86) } } }
impl Mood {
    pub const READY: [(&'static str, fn() -> Mood); 8] = [
        ("Golden evening", || Mood { warmth: 0.09, saturation: 1.15, brightness: 0.1, vignette: 0.25, haze: 2.0, haze_color: Color::srgb(1.0, 0.8, 0.55), ..default() }),
        ("Cold cave", || Mood { warmth: -0.12, saturation: 0.75, brightness: -0.6, vignette: 0.6, haze: 0.3, ..default() }),
        ("Swamp", || Mood { warmth: 0.02, tint: -0.1, saturation: 0.8, brightness: -0.2, haze: 7.0, haze_color: Color::srgb(0.65, 0.78, 0.5), ..default() }),
        ("Moonlit", || Mood { warmth: -0.2, saturation: 0.45, brightness: -1.8, contrast: 1.1, vignette: 0.4, haze: 1.5, haze_color: Color::srgb(0.55, 0.7, 1.0), ..default() }),
        ("Danger", || Mood { warmth: 0.12, tint: 0.1, saturation: 0.7, contrast: 1.25, vignette: 0.8, ..default() }),
        ("Dream", || Mood { tint: 0.05, saturation: 1.25, contrast: 0.85, brightness: 0.4, haze: 4.0, haze_color: Color::srgb(1.0, 0.85, 0.95), ..default() }),
        ("Memory", || Mood { saturation: 0.0, contrast: 1.1, vignette: 0.6, ..default() }),
        ("Thick fog", || Mood { saturation: 0.7, contrast: 0.9, haze: 18.0, ..default() }),
    ];
    /// How strong it is at a place, from 0 to 1.
    fn share(&self, place: &GlobalTransform, eye: Vec3) -> f32 {
        if self.everywhere { return 1.0; }
        let (scale, turn, at) = place.to_scale_rotation_translation();
        let inside = self.size * 0.5 * scale - (turn.inverse() * (eye - at)).abs();
        // In flat levels the camera is far in front of everything.
        let deep = if eye.z == crate::flat::FAR_OFF { inside.x.min(inside.y) } else { inside.min_element() };
        if self.fade <= 0.0 { (deep > 0.0) as u32 as f32 } else { let t = (deep / self.fade).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
    }
}

/// Switched by a signal.
#[derive(Component)]
struct Switched(bool);
fn hear(mut commands: Commands, mut signals: MessageReader<Signal>, moods: Query<(Entity, &Mood, Option<&Switched>)>) {
    for s in signals.read().filter(|s| !s.name.is_empty()) { for (e, m, was) in &moods { if m.on == s.name { commands.entity(e).try_insert(Switched(!was.map_or(m.lit, |w| w.0))); } } }
}

/// The camera without any mood, and what was made of it last.
#[derive(Default)]
struct Base { own: Option<(ColorGrading, Option<Vignette>)>, last: Option<(ColorGrading, Option<Vignette>)>, air: Option<(Air, f32, Vec3)>, now: Option<[f32; 10]>, on: bool }

fn same(a: &ColorGrading, b: &ColorGrading) -> bool { a.global.exposure == b.global.exposure && a.global.temperature == b.global.temperature && a.global.tint == b.global.tint && a.global.post_saturation == b.global.post_saturation && a.midtones.contrast == b.midtones.contrast }

fn feel(mut commands: Commands, moods: Query<(&Mood, &GlobalTransform, Option<&Switched>, Option<&Power>), Without<crate::particles::SeenBy>>, mut cameras: Query<(Entity, &GlobalTransform, &mut ColorGrading, Option<&mut Vignette>), With<EngineCamera>>, air: Option<ResMut<Air>>, time: Res<Time<bevy::time::Real>>, mut base: Local<Base>) {
    let Ok((e, place, mut grading, vignette)) = cameras.single_mut() else { return };
    let eye = place.translation();
    let mut want = [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    // The haze's colour counts from its own, so it is mixed as a difference.
    let own_air = base.air.as_ref().map(|a| a.0.color).or(air.as_ref().map(|a| a.color)).unwrap_or(Vec3::ONE);
    let mut list: Vec<_> = moods.iter().filter(|(m, _, s, _)| s.map_or(m.lit, |s| s.0)).map(|(m, t, _, p)| (m, m.share(t, eye) * p.map_or(1.0, |p| p.0.min(1.0)))).filter(|m| m.1 > 0.0).collect();
    // The smaller one lies on top of the larger.
    list.sort_by(|a, b| (b.0.everywhere, b.0.size.element_product()).partial_cmp(&(a.0.everywhere, a.0.size.element_product())).unwrap_or(std::cmp::Ordering::Equal));
    for (m, share) in list {
        let c = m.haze_color.to_linear().to_vec3() * 0.8 - own_air;
        for (w, v) in want.iter_mut().zip([m.brightness, m.warmth, m.tint, m.saturation, m.contrast, m.vignette, m.haze, c.x, c.y, c.z]) { *w += (v - *w) * share; }
    }
    let idle = want == [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    if idle && !base.on { return; }
    // Something else has changed the camera: that is its own look.
    if base.last.as_ref().is_none_or(|l| !same(&l.0, &grading) || l.1.as_ref().map(|v| v.intensity) != vignette.as_ref().map(|v| v.intensity)) { base.own = Some((grading.clone(), vignette.as_deref().cloned())); }
    // Softly, so that a switch or a cut does not flash.
    let ease = 1.0 - (-5.0 * time.delta_secs()).exp();
    let mut now = base.now.unwrap_or(want);
    for (n, w) in now.iter_mut().zip(want) { *n += (w - *n) * ease; if (*n - w).abs() < 1e-3 { *n = w; } }
    let (own, vig) = base.own.clone().unwrap();
    let mut new = own.clone();
    new.global.exposure += now[0];
    new.global.temperature += now[1];
    new.global.tint += now[2];
    new.global.post_saturation *= now[3].max(0.0);
    new.midtones.contrast *= now[4].max(0.0);
    let dark = vig.as_ref().map_or(0.0, |v| v.intensity) + now[5].max(0.0);
    let frame = (dark > 0.0 || vig.is_some()).then(|| Vignette { intensity: dark, ..vig.clone().unwrap_or_default() });
    if !same(&new, &grading) { *grading = new.clone(); }
    match (&frame, vignette) { (Some(f), Some(mut v)) => if v.intensity != f.intensity { v.intensity = f.intensity; }, (Some(f), None) => { commands.entity(e).insert(f.clone()); } (None, Some(_)) => { commands.entity(e).remove::<Vignette>(); } _ => {} }
    base.last = Some((new, frame));
    if let Some(mut a) = air {
        if base.air.as_ref().is_none_or(|(_, d, c)| *d != a.density || *c != a.color) { base.air = Some((a.clone(), a.density, a.color)); }
        let own = base.air.as_ref().unwrap().0.clone();
        let (d, c) = (own.density * now[6].max(0.0), (own.color + Vec3::new(now[7], now[8], now[9])).max(Vec3::ZERO));
        if a.density != d || a.color != c { (a.density, a.color) = (d, c); }
        base.air = Some((own, d, c));
    }
    base.now = Some(now);
    base.on = !(idle && now == want);
    if !base.on { base.last = None; base.air = None; base.now = None; }
}
fn reset(mut commands: Commands, all: Query<Entity, With<Switched>>) { for e in &all { commands.entity(e).try_remove::<Switched>(); } }
fn marks(mut gizmos: Gizmos, all: Query<(&Mood, &GlobalTransform), Without<crate::particles::SeenBy>>) {
    let c = Color::srgb(0.75, 0.55, 1.0);
    for (m, t) in &all { if m.everywhere { gizmos.sphere(Isometry3d::from_translation(t.translation()), 0.2, c); } else { gizmos.cube(t.mul_transform(Transform::from_scale(m.size)), c); gizmos.cube(t.mul_transform(Transform::from_scale((m.size - m.fade * 2.0).max(Vec3::ZERO))), c.with_alpha(0.25)); } }
}

pub(crate) struct MoodPlugin;
impl Plugin for MoodPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Mood>().add_systems(Update, hear.in_set(crate::KitSystems::React)).add_systems(PostUpdate, feel.after(TransformSystems::Propagate)).add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moods_fade_in_from_the_edge() {
        let m = Mood { size: Vec3::splat(10.0), fade: 2.0, ..default() };
        let at = |x: f32| m.share(&GlobalTransform::IDENTITY, Vec3::X * x);
        assert_eq!((at(0.0), at(6.0), at(4.0)), (1.0, 0.0, 0.5));
    }
}
