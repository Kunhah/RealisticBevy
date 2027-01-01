//! What the player wants to do, whichever key, mouse button or gamepad button says so. Everything can be changed
//! in a text file or by the game.
use bevy::{
    ecs::system::SystemParam,
    input::{gamepad::{Gamepad, GamepadAxis, GamepadButton}, mouse::AccumulatedMouseMotion},
    platform::collections::HashMap,
    prelude::*,
};
use std::{collections::BTreeMap, fmt, path::PathBuf, str::FromStr};
use stillwood::{menu::Menu, prelude::*};

/// One key or button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(GamepadButton),
}
impl fmt::Display for Button {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self { Self::Key(k) => write!(f, "{k:?}"), Self::Mouse(m) => write!(f, "Mouse{m:?}"), Self::Pad(p) => write!(f, "Pad{p:?}") }
    }
}
impl FromStr for Button {
    type Err = String;
    /// Names are those of Bevy: `KeyW`, `Space`, `MouseLeft`, `PadSouth`.
    fn from_str(s: &str) -> Result<Self, String> {
        let read = if let Some(rest) = s.strip_prefix("Mouse") { ron::from_str(rest).ok().map(Self::Mouse) }
            else if let Some(rest) = s.strip_prefix("Pad") { ron::from_str(rest).ok().map(Self::Pad) }
            else { ron::from_str(s).ok().map(Self::Key) };
        read.ok_or_else(|| format!("there is no key or button '{s}'"))
    }
}
impl Button {
    /// Short enough for a hint on the screen.
    pub fn label(&self) -> String {
        let s = self.to_string();
        s.strip_prefix("Key").or(s.strip_prefix("Digit")).unwrap_or(&s).to_string()
    }
}

/// The buttons of every action. Add actions of your own with `add`.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Bindings(pub BTreeMap<String, Vec<Button>>);
impl Default for Bindings {
    fn default() -> Self {
        let mut b = Self(BTreeMap::new());
        b.read("forward = KeyW, ArrowUp\nback = KeyS, ArrowDown\nleft = KeyA, ArrowLeft\nright = KeyD, ArrowRight\njump = Space, PadSouth\n\
            run = ShiftLeft, PadLeftThumb\ncrouch = KeyC, ControlLeft, PadEast\nuse = KeyE, PadWest\nthrow = MouseLeft, PadRightTrigger2\n\
            view = KeyV, PadSelect\nattack = MouseLeft, PadRightTrigger2\nguard = MouseRight, PadLeftTrigger2\nreload = KeyR, PadNorth\ndodge = AltLeft, PadRightThumb\nlock on = KeyT, MouseMiddle, PadLeftTrigger\n\
            next weapon = KeyQ, PadDPadRight\nlast weapon = KeyZ, PadDPadLeft\nbag = KeyI, PadDPadUp\nquests = KeyJ, PadDPadDown\nquick save = F7\nquick load = F9").expect("the usual keys");
        b
    }
}
impl Bindings {
    /// An action with its usual buttons, such as `add("shoot", "MouseLeft, PadRightTrigger2")`. Later changes by the player win.
    pub fn add(&mut self, action: &str, buttons: &str) -> Result<(), String> {
        let buttons = parse(buttons)?;
        self.0.entry(action.into()).or_insert(buttons);
        Ok(())
    }
    /// Replace all buttons of an action.
    pub fn bind(&mut self, action: &str, buttons: Vec<Button>) { self.0.insert(action.into(), buttons); }

    pub fn to_text(&self) -> String {
        self.0.iter().map(|(a, b)| format!("{a} = {}\n", b.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", "))).collect()
    }
    /// Read what `to_text` wrote. Lines that make sense are used even when others do not; the first mistake is returned.
    pub fn read(&mut self, text: &str) -> Result<(), String> {
        let mut result = Ok(());
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match line.split_once('=').ok_or_else(|| format!("expected 'action = keys' in '{line}'")).and_then(|(a, b)| Ok((a.trim(), parse(b)?))) {
                Ok((action, buttons)) => self.bind(action, buttons),
                Err(e) => result = result.and(Err(e)),
            }
        }
        result
    }
}
fn parse(list: &str) -> Result<Vec<Button>, String> { list.split(',').map(str::trim).filter(|b| !b.is_empty()).map(str::parse).collect() }

#[derive(Resource)]
struct BindingsFile(PathBuf);

/// Ask this in any system: `controls.pressed("jump")`. While the menu is open nothing is pressed.
#[derive(SystemParam)]
pub struct Controls<'w, 's> {
    bindings: Res<'w, Bindings>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    pads: Query<'w, 's, &'static Gamepad>,
    menu: Option<Res<'w, Menu>>,
    screens: Option<Res<'w, crate::screen::Screens>>,
    settings: Res<'w, Settings>,
    time: Res<'w, Time>,
    clock: Res<'w, Time<Virtual>>,
}
impl Controls<'_, '_> {
    /// A menu is open, so the game should not listen.
    pub fn blocked(&self) -> bool { self.menu.as_ref().is_some_and(|m| m.open) || self.screens.as_ref().is_some_and(|s| s.busy()) }

    fn any(&self, action: &str, test: impl Fn(&Button) -> bool) -> bool {
        !self.blocked() && self.bindings.0.get(action).is_some_and(|b| b.iter().any(test))
    }
    pub fn pressed(&self, action: &str) -> bool {
        self.any(action, |b| match b {
            Button::Key(k) => self.keys.pressed(*k),
            Button::Mouse(m) => self.mouse.pressed(*m),
            Button::Pad(p) => self.pads.iter().any(|g| g.pressed(*p)),
        })
    }
    pub fn just_pressed(&self, action: &str) -> bool {
        self.any(action, |b| match b {
            Button::Key(k) => self.keys.just_pressed(*k),
            Button::Mouse(m) => self.mouse.just_pressed(*m),
            Button::Pad(p) => self.pads.iter().any(|g| g.just_pressed(*p)),
        })
    }
    fn stick(&self, x: GamepadAxis, y: GamepadAxis) -> Vec2 {
        self.pads.iter().map(|g| Vec2::new(g.get(x).unwrap_or(0.0), g.get(y).unwrap_or(0.0))).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec2::ZERO)
    }
    /// Right and forward, at most 1 long.
    pub fn walk(&self) -> Vec2 {
        if self.blocked() { return Vec2::ZERO; }
        let axis = |plus, minus| self.pressed(plus) as i32 as f32 - self.pressed(minus) as i32 as f32;
        (Vec2::new(axis("right", "left"), axis("forward", "back")) + self.stick(GamepadAxis::LeftStickX, GamepadAxis::LeftStickY)).clamp_length_max(1.0)
    }
    /// How far to turn the view this frame, in radians: to the right and up.
    pub fn look(&self) -> Vec2 {
        if self.blocked() || self.clock.is_paused() { return Vec2::ZERO; }
        let stick = self.stick(GamepadAxis::RightStickX, GamepadAxis::RightStickY);
        // Squared, for small corrections. The mouse has already moved by an amount, the stick turns at a speed.
        let turn = Vec2::new(self.motion.delta.x, -self.motion.delta.y) * 0.0022 + stick * stick.length() * 2.8 * self.time.delta_secs();
        turn * self.settings.look_speed * Vec2::new(1.0, if self.settings.invert_look { -1.0 } else { 1.0 })
    }
    /// The button to name in a hint: that of the gamepad while one is connected.
    pub fn hint(&self, action: &str) -> String {
        let Some(list) = self.bindings.0.get(action) else { return String::new() };
        let pad = !self.pads.is_empty();
        list.iter().find(|b| matches!(b, Button::Pad(_)) == pad).or(list.first()).map_or_else(String::new, Button::label)
    }
}

/// Set this to an action, and the next button pressed is bound to it. Escape cancels.
#[derive(Resource, Default)]
pub struct Rebind(pub Option<String>);

fn rebind(
    mut wanted: ResMut<Rebind>, mut bindings: ResMut<Bindings>,
    (keys, mouse, pads): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Query<&Gamepad>),
) {
    let Some(action) = wanted.0.clone() else { return };
    if keys.just_pressed(KeyCode::Escape) { wanted.0 = None; return; }
    let new = keys.get_just_pressed().next().map(|k| Button::Key(*k)).or(mouse.get_just_pressed().next().map(|m| Button::Mouse(*m)))
        .or(pads.iter().flat_map(|g| g.get_just_pressed()).next().map(|p| Button::Pad(*p)));
    let Some(new) = new else { return };
    // The buttons of the other device stay.
    let pad = |b: &Button| matches!(b, Button::Pad(_));
    let mut list = bindings.0.get(&action).cloned().unwrap_or_default();
    list.retain(|b| pad(b) != pad(&new));
    list.insert(0, new);
    bindings.bind(&action, list);
    wanted.0 = None;
}

fn save(bindings: Res<Bindings>, file: Option<Res<BindingsFile>>, mut last: Local<HashMap<(), String>>) {
    let Some(file) = file else { return };
    let text = bindings.to_text();
    // The first look only remembers what was loaded, and makes a file to edit when there is none.
    if last.insert((), text.clone()).is_none() && file.0.exists() { return; }
    if let Err(e) = std::fs::write(&file.0, text) { warn!("could not save the controls to {}: {e}", file.0.display()); }
}

pub(crate) struct InputPlugin { pub start: Bindings, pub file: Option<PathBuf> }
impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.start.clone()).init_resource::<Rebind>();
        if let Some(path) = &self.file {
            if let Ok(text) = std::fs::read_to_string(path) && let Err(e) = app.world_mut().resource_mut::<Bindings>().read(&text) { warn!("controls: {e}"); }
            app.insert_resource(BindingsFile(path.clone()));
        }
        app.add_systems(PreUpdate, rebind.after(bevy::input::InputSystems)).add_systems(Last, save.run_if(resource_changed::<Bindings>));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_survive_the_file() {
        let mut b = Bindings::default();
        b.add("shoot", "MouseLeft, PadRightTrigger2").unwrap();
        b.bind("jump", vec![Button::Key(KeyCode::KeyJ)]);
        let mut back = Bindings::default();
        back.read(&b.to_text()).unwrap();
        assert_eq!(b, back);
        back.add("jump", "KeyK").unwrap();
        assert_eq!(back.0["jump"], [Button::Key(KeyCode::KeyJ)], "the player's choice wins");
        assert!(back.read("jump = Nonsense\nuse = KeyF").is_err());
        assert_eq!(back.0["use"], [Button::Key(KeyCode::KeyF)], "good lines are still used");
    }
}
