//! What the weather does to the picture: wet and snowy surfaces, clouds, less sun, more wind. The kit's `Weather`
//! component sets this; a game may do so as well.
use crate::{camera::Sun, settings::Settings};
use bevy::{light::GlobalAmbientLight, prelude::*, shader::{Shader, Source}};

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Weather {
    /// Surfaces under the sky, from dry to wet with puddles, and from bare to white.
    pub wet: f32,
    pub snow: f32,
    /// How much of the sky is covered. Clouds take the sun away.
    pub clouds: f32,
    /// Times as much wind.
    pub wind: f32,
    /// Lightning, for a moment.
    pub flash: f32,
    /// How far the clouds have drifted, in metres.
    pub drift: Vec2,
}
impl Default for Weather { fn default() -> Self { Self { wet: 0.0, snow: 0.0, clouds: 0.0, wind: 1.0, flash: 0.0, drift: Vec2::ZERO } } }
impl Weather { pub(crate) fn sunlight(&self) -> f32 { 1.0 - 0.94 * self.clouds.clamp(0.0, 1.0).powf(1.5) } }

/// Surfaces react to rain and snow once this is there. It takes a moment, as all their shaders are made again.
#[derive(Resource)]
pub struct WeatheredSurfaces;

pub(crate) const TEXT: &str = include_str!("shaders/weather.txt");
const LAST: &str = "\n    return pbr_input;\n}";
const APPLY: &str = "
@if(!PREPASS_PIPELINE) {
    let under_the_sky = weathered(pbr_input.world_position.xyz, normalize(pbr_input.world_normal), pbr_input.material.base_color.rgb, pbr_input.material.perceptual_roughness, pbr_input.material.metallic, pbr_input.N);
    pbr_input.material.base_color = vec4(under_the_sky.color, pbr_input.material.base_color.a);
    pbr_input.material.perceptual_roughness = under_the_sky.rough;
    pbr_input.material.metallic = under_the_sky.metal;
    pbr_input.N = under_the_sky.n;
}
";

/// Bevy's shader for surfaces with the weather in it, or nothing if it looks different from the one this was made for.
fn patched(source: &str) -> Option<String> {
    let last = source.rfind(LAST)?;
    let (head, tail) = source.split_at(last);
    let first = head.find("/// prepare a basic PbrInput")?;
    Some(format!("import package::render::mesh_view_bindings as weather_view;\n{}{TEXT}\n{}{APPLY}{tail}", &head[..first], &head[first..]))
}
fn patch(wanted: Option<Res<WeatheredSurfaces>>, mut shaders: ResMut<Assets<Shader>>, mut done: Local<bool>) {
    if *done || wanted.is_none() { return; }
    let Some(id) = shaders.iter().find(|(_, s)| s.path.ends_with("bevy_pbr/render/pbr_fragment.wesl")).map(|s| s.0) else { return };
    *done = true;
    let Some(mut s) = shaders.get_mut(id) else { return };
    let Source::Wesl(text) = &s.source else { return };
    match patched(text) { Some(new) => s.source = Source::Wesl(new.into()), None => warn!("surfaces stay dry in the rain: Bevy's shader has changed") }
}

fn apply(weather: Res<Weather>, settings: Res<Settings>, mut ambient: Option<ResMut<GlobalAmbientLight>>, mut suns: Query<&mut DirectionalLight, With<Sun>>, mut was: Local<bool>) {
    let calm = *weather == Weather { drift: weather.drift, ..default() };
    if calm && !*was { return; }
    *was = !calm;
    let both = (weather.wet.clamp(0.0, 1.0) * 100.0).round() + weather.snow.clamp(0.0, 1.0) * 0.99;
    if let Some(a) = &mut ambient && a.color.alpha() != both { a.color = Color::linear_rgba(0.0, 0.0, 0.0, both); a.brightness = 1.0; }
    let want = light_consts::lux::RAW_SUNLIGHT * settings.sun * weather.sunlight();
    for mut s in &mut suns { if s.illuminance != want { s.illuminance = want; } }
}

pub(crate) struct WeatherPlugin;
impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) { app.init_resource::<Weather>().add_systems(PostUpdate, (patch, apply)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_shader_can_be_patched() {
        let home = std::path::PathBuf::from(std::env::var("CARGO_HOME").unwrap_or(format!("{}/.cargo", std::env::var("HOME").unwrap()))).join("registry/src");
        let file = std::fs::read_dir(home).unwrap().flatten().map(|d| d.path().join("bevy_pbr-0.20.1/src/render/pbr_fragment.wesl")).find(|f| f.exists()).expect("Bevy's source");
        let new = patched(&std::fs::read_to_string(file).unwrap()).expect("both places are there");
        assert!(new.contains("fn weathered") && new.contains("under_the_sky.rough"));
    }
}
