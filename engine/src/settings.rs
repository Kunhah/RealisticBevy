//! Every adjustable value in one place. The menu, the settings file and `--set` on the command line all work from
//! the table `ENTRIES`, so a new setting only needs a field here and a line there.
use bevy::prelude::*;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntiAliasing {
    /// Multisampling plus a small filter, see `steady.rs`. Works on single frames.
    Filter,
    Smaa,
    /// Blends frames over time. Switches multisampling off.
    Taa,
    Off,
}

/// Change this resource at any time; the engine follows within a frame.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    // Picture
    pub anti_aliasing: AntiAliasing,
    /// Samples per pixel along edges: 1, 2 or 4. What keeps small leaves from flickering.
    pub samples: u32,
    /// Strength of the filter. 0 only blends the samples, 1 matches the detail of an ideally sampled picture.
    pub softness: f32,
    /// Camera exposure in EV100. Higher is darker.
    pub exposure: f32,
    /// How far the eye gets used to the dark of rooms, from 0, not at all, to 1.
    pub adapt: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub bloom: f32,
    pub vignette: f32,
    pub depth_of_field: bool,
    /// Vertical, in degrees.
    pub field_of_view: f32,
    pub vsync: bool,
    pub show_fps: bool,

    // Shadows
    pub shadows: bool,
    pub shadow_map: u32,
    pub cascades: u32,
    /// Metres.
    pub shadow_distance: f32,
    pub soft_shadows: bool,
    pub contact_shadows: bool,

    // Detail
    /// Scales the distances at which models get simpler.
    pub detail_distance: f32,
    /// Metres of walking over which one model turns into the next. 0 switches at once.
    pub fade_length: f32,
    /// Leaves closer than this many metres thin out. 0 is off.
    pub near_fade: f32,
    /// Share of the scattered plants shown, see `Density`.
    pub foliage: f32,
    /// Strength of the wind.
    pub wind: f32,

    // Light and air
    pub sun: f32,
    /// Brightness of the baked bounce light.
    pub bounce: f32,
    pub haze: f32,
    /// Steps per pixel through the haze.
    pub haze_steps: u32,

    // Game: read by `stillwood_kit`, or by a game of your own
    pub volume: f32,
    pub effects_volume: f32,
    pub music_volume: f32,
    /// Scales how far the view turns with the mouse or the right stick.
    pub look_speed: f32,
    pub invert_look: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            anti_aliasing: AntiAliasing::Filter, samples: 2, softness: 1.0, exposure: 12.0, adapt: 1.0, contrast: 1.08, saturation: 1.12,
            bloom: 0.12, vignette: 0.35, depth_of_field: false, field_of_view: 48.0, vsync: false, show_fps: true,
            shadows: true, shadow_map: 1024, cascades: 3, shadow_distance: 50.0, soft_shadows: false, contact_shadows: false,
            detail_distance: 1.0, fade_length: 2.4, near_fade: 0.9, foliage: 1.0, wind: 1.0,
            sun: 1.0, bounce: 1.0, haze: 1.0, haze_steps: 24,
            volume: 0.8, effects_volume: 1.0, music_volume: 0.7, look_speed: 1.0, invert_look: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Low,
    Medium,
    High,
    Ultra,
}
impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];
    pub fn name(self) -> &'static str {
        match self { Preset::Low => "low", Preset::Medium => "medium", Preset::High => "high", Preset::Ultra => "ultra" }
    }
    pub fn from_name(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|p| p.name() == name) }
}

impl Settings {
    /// Set everything that trades quality for speed. Matters of taste, such as exposure, stay as they are.
    pub fn apply(&mut self, preset: Preset) {
        let (samples, map, cascades, distance, steps, foliage, detail) = match preset {
            Preset::Low => (1, 1024, 2, 35.0, 10, 0.4, 0.6),
            Preset::Medium => (2, 1024, 3, 38.0, 16, 0.6, 0.65),
            Preset::High => (2, 1024, 3, 50.0, 24, 1.0, 1.0),
            Preset::Ultra => (4, 2048, 4, 90.0, 48, 1.4, 1.5),
        };
        let ultra = preset == Preset::Ultra;
        *self = Self {
            samples, shadow_map: map, cascades, shadow_distance: distance, haze_steps: steps, foliage, detail_distance: detail,
            soft_shadows: ultra, contact_shadows: ultra, depth_of_field: ultra, shadows: true, anti_aliasing: AntiAliasing::Filter,
            ..self.clone()
        };
    }

    /// The preset these settings match, if any.
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| { let mut s = self.clone(); s.apply(*p); s == *self })
    }

    /// Bevy cannot combine TAA with multisampling.
    pub fn msaa(&self) -> Msaa {
        match self.samples {
            _ if self.anti_aliasing == AntiAliasing::Taa => Msaa::Off,
            4 => Msaa::Sample4,
            2 => Msaa::Sample2,
            _ => Msaa::Off,
        }
    }

    /// One `key = value` per line.
    pub fn to_text(&self) -> String {
        ENTRIES.iter().map(|e| format!("{} = {}\n", e.key, e.show(self))).collect()
    }

    /// Change one setting by its key, such as `shadow_map` and `2048`.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let entry = ENTRIES.iter().find(|e| e.key == key).ok_or_else(|| format!("there is no setting '{key}'"))?;
        let value = value.trim();
        let number = match entry.control {
            Control::Choice(options) => options.iter().find(|(name, _)| *name == value).map(|o| o.1)
                .ok_or_else(|| format!("{key} takes {}", options.iter().map(|o| o.0).collect::<Vec<_>>().join(", ")))?,
            Control::Range { min, max, .. } => value.parse::<f32>().ok().filter(|v| (min..=max).contains(v))
                .ok_or_else(|| format!("{key} takes a number from {min} to {max}"))?,
        };
        (entry.set)(self, number);
        Ok(())
    }

    /// Read what `to_text` wrote. Lines that make no sense are reported and skipped.
    pub fn read(&mut self, text: &str) {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let result = line.split_once('=').ok_or_else(|| "expected 'key = value'".to_string()).and_then(|(k, v)| self.set(k.trim(), v));
            if let Err(e) = result { warn!("settings: ignoring '{line}': {e}"); }
        }
    }
}

// ---------------------------------------------------------------- the table

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group { Picture, Shadows, Detail, Light, Game }
impl Group {
    pub const ALL: [Group; 5] = [Group::Picture, Group::Shadows, Group::Detail, Group::Light, Group::Game];
    pub fn name(self) -> &'static str {
        match self { Group::Picture => "Picture", Group::Shadows => "Shadows", Group::Detail => "Detail", Group::Light => "Light and air", Group::Game => "Game" }
    }
}

#[derive(Clone, Copy)]
pub enum Control {
    Choice(&'static [(&'static str, f32)]),
    Range { min: f32, max: f32, step: f32 },
}

/// How to show and change one setting. All values pass through as numbers.
pub struct Entry {
    pub key: &'static str,
    pub label: &'static str,
    pub group: Group,
    pub control: Control,
    pub get: fn(&Settings) -> f32,
    pub set: fn(&mut Settings, f32),
}
impl Entry {
    pub fn show(&self, s: &Settings) -> String {
        let v = (self.get)(s);
        match self.control {
            Control::Choice(options) => options.iter().find(|o| o.1 == v).map_or_else(|| v.to_string(), |o| o.0.into()),
            // Steps add up to values like 0.90000004.
            Control::Range { .. } => format!("{}", (v * 1000.0).round() / 1000.0),
        }
    }
    /// One step up or down.
    pub fn step(&self, s: &mut Settings, up: bool) {
        let v = (self.get)(s);
        let new = match self.control {
            Control::Choice(options) => {
                let i = options.iter().position(|o| o.1 == v).unwrap_or(0);
                options[if up { (i + 1).min(options.len() - 1) } else { i.saturating_sub(1) }].1
            }
            Control::Range { min, max, step } => (((v / step).round() + if up { 1.0 } else { -1.0 }) * step).clamp(min, max),
        };
        (self.set)(s, new);
    }
    /// Position between the lowest and highest value, 0 to 1.
    pub fn position(&self, s: &Settings) -> f32 {
        let v = (self.get)(s);
        match self.control {
            Control::Choice(options) => options.iter().position(|o| o.1 == v).unwrap_or(0) as f32 / (options.len() - 1) as f32,
            Control::Range { min, max, .. } => ((v - min) / (max - min)).clamp(0.0, 1.0),
        }
    }
}

const SWITCH: Control = Control::Choice(&[("off", 0.0), ("on", 1.0)]);
const AA: Control = Control::Choice(&[("off", 0.0), ("filter", 1.0), ("smaa", 2.0), ("taa", 3.0)]);

macro_rules! entry {
    ($group:ident, $field:ident, $label:literal, switch) => {
        Entry { key: stringify!($field), label: $label, group: Group::$group, control: SWITCH,
            get: |s| s.$field as u8 as f32, set: |s, v| s.$field = v > 0.5 }
    };
    ($group:ident, $field:ident, $label:literal, whole $($name:literal)+) => {
        Entry { key: stringify!($field), label: $label, group: Group::$group,
            control: Control::Choice(&[$((stringify!($name), $name as f32)),+]), get: |s| s.$field as f32, set: |s, v| s.$field = v as u32 }
    };
    ($group:ident, $field:ident, $label:literal, $min:literal to $max:literal by $step:literal) => {
        Entry { key: stringify!($field), label: $label, group: Group::$group,
            control: Control::Range { min: $min, max: $max, step: $step }, get: |s| s.$field, set: |s, v| s.$field = v }
    };
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "anti_aliasing", label: "Anti-aliasing", group: Group::Picture, control: AA,
        get: |s| match s.anti_aliasing { AntiAliasing::Off => 0.0, AntiAliasing::Filter => 1.0, AntiAliasing::Smaa => 2.0, AntiAliasing::Taa => 3.0 },
        set: |s, v| s.anti_aliasing = match v as u32 { 0 => AntiAliasing::Off, 1 => AntiAliasing::Filter, 2 => AntiAliasing::Smaa, _ => AntiAliasing::Taa },
    },
    entry!(Picture, samples, "Samples per pixel", whole 1 2 4),
    entry!(Picture, softness, "Filter strength", 0.0 to 2.0 by 0.25),
    entry!(Picture, exposure, "Exposure (EV)", 6.0 to 16.0 by 0.25),
    entry!(Picture, adapt, "Eyes adapt indoors", 0.0 to 1.0 by 0.1),
    entry!(Picture, contrast, "Contrast", 0.8 to 1.4 by 0.02),
    entry!(Picture, saturation, "Saturation", 0.0 to 2.0 by 0.04),
    entry!(Picture, bloom, "Bloom", 0.0 to 0.5 by 0.02),
    entry!(Picture, vignette, "Vignette", 0.0 to 1.0 by 0.05),
    entry!(Picture, depth_of_field, "Depth of field", switch),
    entry!(Picture, field_of_view, "Field of view", 30.0 to 100.0 by 2.0),
    entry!(Picture, vsync, "VSync", switch),
    entry!(Picture, show_fps, "Show frame rate", switch),
    entry!(Shadows, shadows, "Shadows", switch),
    entry!(Shadows, shadow_map, "Shadow resolution", whole 512 1024 2048 4096),
    entry!(Shadows, cascades, "Shadow cascades", whole 1 2 3 4),
    entry!(Shadows, shadow_distance, "Shadow distance (m)", 10.0 to 200.0 by 5.0),
    entry!(Shadows, soft_shadows, "Soft shadows", switch),
    entry!(Shadows, contact_shadows, "Contact shadows", switch),
    entry!(Detail, detail_distance, "Detail distance", 0.2 to 4.0 by 0.1),
    entry!(Detail, fade_length, "Detail fade (m)", 0.0 to 8.0 by 0.4),
    entry!(Detail, near_fade, "Leaves near camera fade (m)", 0.0 to 2.0 by 0.1),
    entry!(Detail, foliage, "Foliage density", 0.0 to 1.4 by 0.1),
    entry!(Detail, wind, "Wind", 0.0 to 3.0 by 0.1),
    entry!(Light, sun, "Sunlight", 0.0 to 3.0 by 0.1),
    entry!(Light, bounce, "Bounce light", 0.0 to 3.0 by 0.1),
    entry!(Light, haze, "Haze", 0.0 to 5.0 by 0.1),
    entry!(Light, haze_steps, "Haze quality", whole 6 10 16 24 48),
    entry!(Game, volume, "Volume", 0.0 to 1.0 by 0.05),
    entry!(Game, effects_volume, "Effects", 0.0 to 1.0 by 0.05),
    entry!(Game, music_volume, "Music", 0.0 to 1.0 by 0.05),
    entry!(Game, look_speed, "Look speed", 0.2 to 3.0 by 0.1),
    entry!(Game, invert_look, "Invert up and down", switch),
];

// ---------------------------------------------------------------- the file

/// Where settings are kept between runs.
#[derive(Resource, Clone)]
pub struct SettingsFile(pub PathBuf);

impl SettingsFile {
    /// Settings from the file on top of `start`. A missing file is fine.
    pub fn load(&self, mut start: Settings) -> Settings {
        if let Ok(text) = std::fs::read_to_string(&self.0) { start.read(&text); }
        start
    }
    pub fn save(&self, settings: &Settings) {
        if let Some(folder) = self.0.parent() { let _ = std::fs::create_dir_all(folder); }
        if let Err(e) = std::fs::write(&self.0, settings.to_text()) { warn!("could not save the settings to {}: {e}", self.0.display()); }
    }
}

/// Hot reload: read the file again when something else changed it.
pub(crate) fn follow_file(file: Option<Res<SettingsFile>>, mut settings: ResMut<Settings>, (time, mut wait, mut last): (Res<Time<bevy::time::Real>>, Local<f32>, Local<Option<String>>)) {
    let Some(file) = file else { return };
    *wait -= time.delta_secs();
    if *wait > 0.0 { return; }
    *wait = 0.5;
    let Ok(text) = std::fs::read_to_string(&file.0) else { return };
    // The first look only remembers what was loaded at the start.
    let changed = last.as_ref().is_some_and(|l| *l != text) && text != settings.to_text();
    if changed {
        let mut new = settings.clone();
        new.read(&text);
        info!("settings file changed: loaded again");
        settings.set_if_neq(new);
    }
    *last = Some(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip() {
        for p in Preset::ALL {
            let mut s = Settings { exposure: 9.25, wind: 0.3, vsync: true, anti_aliasing: AntiAliasing::Smaa, ..default() };
            s.apply(p);
            let mut back = Settings::default();
            back.read(&s.to_text());
            assert_eq!(s, back);
        }
    }

    #[test]
    fn presets_are_recognised() {
        for p in Preset::ALL {
            let mut s = Settings::default();
            s.apply(p);
            assert_eq!(s.preset(), Some(p));
            s.exposure += 1.0;
            assert_eq!(s.preset(), Some(p), "taste does not change the preset");
            s.shadow_distance += 5.0;
            assert_eq!(s.preset(), None);
        }
        assert_eq!(Settings::default().preset(), Some(Preset::High));
    }

    #[test]
    fn every_entry_steps_within_its_limits() {
        for e in ENTRIES {
            for up in [true, false] {
                let mut s = Settings::default();
                for _ in 0..200 { e.step(&mut s, up); }
                assert_eq!(e.position(&s), if up { 1.0 } else { 0.0 }, "{}", e.key);
                // The end values survive the file as well.
                let mut back = Settings::default();
                back.set(e.key, &e.show(&s)).unwrap();
                assert_eq!((e.get)(&back), (e.get)(&s), "{}", e.key);
            }
        }
    }

    #[test]
    fn bad_values_are_refused() {
        let mut s = Settings::default();
        for (k, v) in [("nothing", "1"), ("samples", "3"), ("bloom", "9"), ("bloom", "NaN"), ("shadows", "maybe")] { assert!(s.set(k, v).is_err(), "{k} {v}"); }
        s.read("# note\n\nsamples = 4\nrubbish\nbloom = -1\n");
        assert_eq!(s, Settings { samples: 4, ..default() });
    }
}
