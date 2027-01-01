//! What a game needs besides pictures, for Stillwood: physics, a player, input, sound, lamps, particles, triggers and
//! doors, animation, people who find their way, and saved games.
//!
//! Almost everything is a component on an object of the level. So it can be set up in the editor without code, and is
//! saved with the level. Objects talk to each other through named signals, see `logic`.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use stillwood::prelude::*;
//! use stillwood_kit::prelude::*;
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, EnginePlugin::default(), KitPlugin::default()))
//!     .add_systems(Startup, |mut commands: Commands| {
//!         commands.spawn((EngineCamera::default(), Transform::default()));
//!         commands.spawn(Sun::default());
//!         commands.insert_resource(BakeScene::default()); // also the ground to stand on
//!         commands.spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 6.0)));
//!         commands.spawn((Block::default(), Body::loose(), Transform::from_xyz(0.0, 3.0, 0.0)));
//!     })
//!     .run();
//! ```
pub mod animation;
pub mod block;
pub mod boxes;
pub mod breaking;
pub mod build;
pub mod combat;
mod curtain;
pub mod doll;
pub mod effects;
pub mod face;
pub mod flat;
pub mod foe;
pub mod input;
pub mod items;
pub mod lake;
pub mod lamp;
pub mod language;
pub mod landscape;
pub mod limbs;
pub mod logic;
pub mod mesh;
pub mod mood;
pub mod moves;
pub mod noise;
pub mod npc;
pub mod particles;
pub mod paths;
pub mod pattern;
pub mod physics;
pub mod player;
pub mod region;
pub mod rooms;
pub mod save;
pub mod screen;
pub mod script;
pub mod sheet;
pub mod sound;
pub mod states;
pub mod talk;
pub mod terrain;
pub mod timeline;
pub mod vehicle;
pub mod walker;
pub mod wares;
pub mod weather;

/// The physics engine below, for joints, forces, ray casts and all else the kit does not wrap.
pub use avian3d;

pub mod prelude {
    pub use crate::{
        KitPlugin, KitSystems,
        animation::{Animate, WalkClips},
        block::{Block, Shape},
        breaking::{Breakable, Hinge, Rope},
        build::{Dungeon, House, Opening, Openings, Roof},
        combat::{Fighter, Grip, Weapon},
        doll::Doll,
        effects::{Bolt, Effect, Mark, Trail},
        face::{Face, Feeling},
        flat::{FlatView, Flipbook, Parallax, Picture, play::{Aim, Checkpoint, Count, Pickup, Shooter}, tiles::{Ledge, Solidity, Tiles}, walk::{Clip, Critter, Hero, Moves, Seen, Stride, Walk2d, Wish}},
        foe::{Foe, Noise},
        input::Controls,
        items::{Bag, Book, Carries, Chest, Item, Loot, Shop, Stack, Workbench},
        lake::Lake,
        lamp::{Lamp, LampKind},
        landscape::{Forest, Landscape},
        limbs::{Feet, LookAt, Ragdoll, Swing},
        logic::{Appear, Attach, Died, Goto, Harm, Health, Mover, Relay, Say, Signal, Teleport, Usable, Way, Zone},
        mood::Mood,
        moves::{Going, Ladder, Skills, Updraft},
        npc::Npc,
        particles::{Emitter, Stop},
        paths::{Along, Path, Ride},
        pattern::Pattern,
        physics::{Body, Form, Motion, Solids},
        player::{Player, PlayerStart, View},
        region::Region,
        rooms::Room,
        save::{Vars, load_game, save_game},
        screen::{Screens, ShowScreen},
        script::Script,
        sound::{Channel, Danger, Footsteps, Music, Sound, Sounds},
        states::Animator,
        talk::{Quest, Talk},
        terrain::Terrain,
        timeline::{Director, Timeline, Viewpoint},
        vehicle::Vehicle,
        walker::{Gait, Steer, Walker},
        weather::Weather,
    };
}

use bevy::prelude::*;
use std::path::PathBuf;
use stillwood::prelude::*;

/// Add after `EnginePlugin`.
#[derive(Clone)]
pub struct KitPlugin {
    /// The usual keys and buttons, before the player changes any.
    pub bindings: input::Bindings,
    /// Keys and buttons are read from here, and written when they change.
    pub controls_file: Option<PathBuf>,
    /// Folder for saved games. With it, F7 saves and F9 loads (`quick save` and `quick load` in the controls).
    pub saves: Option<PathBuf>,
    /// Folder that `Goto` reads levels from.
    pub levels: PathBuf,
    /// Make the ground described by `BakeScene` solid.
    pub ground: bool,
}
impl Default for KitPlugin {
    fn default() -> Self { Self { bindings: default(), controls_file: None, saves: None, levels: "assets/levels".into(), ground: true } }
}

/// The part of the kit for games with a player, physics and rules of their own, see `stillwood_guest`: blocks, lamps,
/// particles, ground, forests and animation. With `solid` also `Body`, for games that have Avian's `PhysicsPlugins`.
#[derive(Default)]
pub struct SceneryPlugin { pub solid: bool }
impl Plugin for SceneryPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(Update, (KitSystems::Prepare, KitSystems::Think, KitSystems::Move, KitSystems::React).chain().run_if(in_state(Mode::Play)))
            .add_message::<logic::Signal>()
            .add_plugins((block::BlockPlugin, lamp::LampPlugin, particles::ParticlePlugin, animation::AnimatePlugin, terrain::TerrainPlugin { scene: false }, landscape::LandscapePlugin))
            .add_plugins((flat::PicturePlugin, screen::ScreenPlugin, states::StatesPlugin, limbs::LimbsPlugin { solid: false }, paths::PathPlugin { game: false }, pattern::PatternPlugin, build::BuildPlugin, doll::DollPlugin, face::FacePlugin, rooms::RoomPlugin { scene: false, bare: false }, lake::LakePlugin { game: false }, moves::MovesPlugin { game: false }));
        if self.solid { app.add_plugins(physics::BodiesPlugin { ground: false }); }
        let plain = ["Figure", "Lamp", "Spot lamp", "Ground", "Forest", "Smoke", "Steam", "Fountain", "Rain", "Snow", "Dust", "Fireflies", "Magic", "Blaze", "Falling leaves", "Embers", "Pattern", "Stone circle", "Stairs", "Spiral stairs", "Road", "Fence", "Wall", "Rails", "Cable", "Pipe", "River", "House", "Tower house", "Dungeon", "Wall with a door", "Lake", "Pool", "Ladder", "Vines"];
        let mut list = app.init_resource::<Templates>().world_mut().resource_mut::<Templates>();
        list.0.extend(TEMPLATES.into_iter().filter(|t| plain.contains(&t.0)));
        let solid = ["Block", "Ramp", "Loose crate", "Ball"];
        if self.solid { list.0.extend(TEMPLATES.into_iter().filter(|t| solid.contains(&t.0))); }
        // As in the full list, but not solid.
        use prelude::*;
        let not: [(&'static str, fn(&mut EntityWorldMut)); 4] = [
            ("Block", |e| { e.insert(Block::default()); }),
            ("Ramp", |e| { e.insert(Block { shape: Shape::Ramp, size: Vec3::new(2.0, 1.0, 3.0), ..default() }); }),
            ("Ball", |e| { e.insert(Block { shape: Shape::Ball, size: Vec3::splat(0.5), ..default() }); }),
            ("Fire", |e| { e.insert((Emitter::fire(), Lamp { flicker: 0.4, color: Color::srgb(1.0, 0.55, 0.22), ..default() })); }),
        ];
        list.0.extend(not.into_iter().filter(|t| !self.solid || t.0 == "Fire"));
    }
}

/// The order of work within `Update`, only in `Mode::Play`. Put your own systems between these, for example a brain
/// for enemies into `Think`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KitSystems {
    /// Bodies and the player are set up.
    Prepare,
    /// Input and people decide where to go: they write `Steer`.
    Think,
    /// Walkers move.
    Move,
    /// Zones, doors and everything else that answers.
    React,
}

impl Plugin for KitPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(save::Folders { saves: self.saves.clone(), levels: self.levels.clone() })
            .configure_sets(Update, (KitSystems::Prepare, KitSystems::Think, KitSystems::Move, KitSystems::React).chain().run_if(in_state(Mode::Play)))
            .add_plugins((
                input::InputPlugin { start: self.bindings.clone(), file: self.controls_file.clone() }, physics::BodiesPlugin { ground: self.ground },
                block::BlockPlugin, walker::WalkerPlugin, player::PlayerPlugin, logic::LogicPlugin, sound::SoundPlugin,
                lamp::LampPlugin, particles::ParticlePlugin, animation::AnimatePlugin, npc::NpcPlugin, save::SavePlugin, terrain::TerrainPlugin { scene: true }, landscape::LandscapePlugin,
            )).add_plugins((flat::FlatPlugin, screen::ScreenPlugin, timeline::TimelinePlugin, script::ScriptPlugin, states::StatesPlugin, limbs::LimbsPlugin { solid: true }, curtain::CurtainPlugin)).add_plugins((language::LanguagePlugin { file: self.controls_file.as_ref().map(|f| f.with_file_name("language.txt")) }, region::RegionPlugin, rooms::RoomPlugin { scene: true, bare: !self.ground }, lake::LakePlugin { game: true }, moves::MovesPlugin { game: true }, vehicle::VehiclePlugin, weather::WeatherPlugin)).add_plugins((paths::PathPlugin { game: true }, pattern::PatternPlugin, build::BuildPlugin, breaking::BreakPlugin, mood::MoodPlugin, items::ItemsPlugin, combat::CombatPlugin, foe::FoePlugin, doll::DollPlugin, face::FacePlugin, talk::TalkPlugin, effects::EffectPlugin, particles::BouncePlugin));
        app.init_resource::<Templates>();
        let mut list = app.world_mut().resource_mut::<Templates>();
        list.0.extend(TEMPLATES);
        list.0.extend(flat::ready::READY);
    }
}

/// What the editor offers under "Add".
const TEMPLATES: [(&str, fn(&mut EntityWorldMut)); 93] = {
    use prelude::*;
    [
        ("Player start", |e| { e.insert(PlayerStart::default()); }),
        ("Block", |e| { e.insert((Block::default(), Body::default())); }),
        ("Ramp", |e| { e.insert((Block { shape: Shape::Ramp, size: Vec3::new(2.0, 1.0, 3.0), ..default() }, Body::default())); }),
        ("Loose crate", |e| { e.insert((Block { size: Vec3::splat(0.6), color: Color::srgb(0.55, 0.38, 0.22), ..default() }, Body::loose())); }),
        ("Ball", |e| { e.insert((Block { shape: Shape::Ball, size: Vec3::splat(0.5), ..default() }, Body { bounce: 0.6, ..Body::loose() })); }),
        ("Door", |e| {
            e.insert((Block { size: Vec3::new(1.2, 2.2, 0.12), color: Color::srgb(0.42, 0.27, 0.16), ..default() }, Body::driven(),
                Mover { on: "door".into(), offset: Vec3::new(1.15, 0.0, 0.0), ..default() }, Usable { prompt: "Open".into(), signal: "door".into(), ..default() }));
        }),
        ("Lift", |e| {
            e.insert((Block { size: Vec3::new(2.0, 0.2, 2.0), color: Color::srgb(0.35, 0.4, 0.45), ..default() }, Body::driven(),
                Mover { offset: Vec3::Y * 3.0, seconds: 4.0, wait: 1.5, way: Way::Loop, ..default() }));
        }),
        ("Zone", |e| { e.insert(Zone::default()); }),
        ("Lamp", |e| { e.insert(Lamp::default()); }),
        ("Spot lamp", |e| { e.insert(Lamp { kind: LampKind::Spot { angle: 35.0 }, ..default() }); }),
        ("Ground", |e| { e.insert(Terrain::default()); }),
        ("Forest", |e| { e.insert(Forest::default()); }),
        ("Water", |e| { e.insert((Block { size: Vec3::new(40.0, 0.04, 40.0), color: Color::srgba(0.1, 0.24, 0.3, 0.8), roughness: 0.08, ..default() }, Look { material: "Water".into() })); }),
        ("Button", |e| { e.insert((Block { size: Vec3::new(0.16, 0.16, 0.08), color: Color::srgb(0.8, 0.2, 0.12), glow: 0.3, ..default() }, Body::default(), Usable { prompt: "Press".into(), ..default() })); }),
        ("Relay", |e| { e.insert(Relay::default()); }),
        ("Message", |e| { e.insert(Say { text: "Hello".into(), ..default() }); }),
        ("Smoke", |e| { e.insert(Emitter::smoke()); }),
        ("Fire", |e| { e.insert((Emitter::fire(), Lamp { flicker: 0.4, color: Color::srgb(1.0, 0.55, 0.22), ..default() })); }),
        ("Steam", |e| { e.insert(Emitter::steam()); }),
        ("Fountain", |e| { e.insert(Emitter::fountain()); }),
        ("Rain", |e| { e.insert(Emitter::rain()); }),
        ("Snow", |e| { e.insert(Emitter::snow()); }),
        ("Dust", |e| { e.insert(Emitter::dust()); }),
        ("Fireflies", |e| { e.insert(Emitter::fireflies()); }),
        ("Magic", |e| { e.insert(Emitter::magic()); }),
        ("Sound", |e| { e.insert(Sound::default()); }),
        ("Person", |e| { e.insert((Walker::default(), Npc::default())); }),
        ("Explosion", |e| { e.insert(Effect { on: "boom".into(), ..Effect::explosion() }); }),
        ("Effect", |e| { e.insert(Effect::hit()); }),
        ("Portal", |e| { e.insert(Effect::portal()); }),
        ("Blaze", |e| { e.insert((Emitter::blaze(), Lamp { flicker: 0.4, color: Color::srgb(1.0, 0.55, 0.22), ..default() })); }),
        ("Falling leaves", |e| { e.insert(Emitter::leaves()); }),
        ("Embers", |e| { e.insert(Emitter::embers()); }),
        ("Lightning", |e| { e.insert(Bolt::default()); }),
        ("Beam", |e| { e.insert(Bolt::beam()); }),
        ("Mark", |e| { e.insert(Mark::default()); }),
        ("Comet", |e| { e.insert((Trail::default(), Block { shape: Shape::Ball, size: Vec3::splat(0.25), color: Color::srgb(0.6, 0.85, 1.0), glow: 4.0, ..default() }, Timeline { length: 4.0, again: crate::timeline::Again::Loop, tracks: vec![crate::timeline::Track { keys: (0..=8).map(|i| { let (s, c) = (i as f32 / 8.0 * std::f32::consts::TAU).sin_cos(); crate::timeline::Key { time: i as f32 * 0.5, value: Vec4::new(c * 2.0, s * 0.5 + 1.0, s * 2.0, 0.0), ease: crate::timeline::Ease::Line, ..default() } }).collect(), ..default() }], ..default() })); }),
        ("Timeline", |e| { e.insert((Block { size: Vec3::splat(0.6), color: Color::srgb(0.75, 0.6, 0.3), ..default() }, Timeline::bob())); }),
        ("Cutscene", |e| { e.insert(Timeline { on: "cutscene".into(), length: 6.0, cutscene: true, ..default() }); }),
        ("Viewpoint", |e| { e.insert(Viewpoint::default()); }),
        ("Script", |e| { e.insert(Script::default()); }),
        ("Pattern", |e| { e.insert(Pattern { sheet: pattern::STARTERS[0].1(), ..default() }); }),
        ("Stone circle", |e| { e.insert(Pattern { sheet: pattern::STARTERS[2].1(), ..default() }); }),
        ("Stairs", |e| { e.insert(Pattern { sheet: pattern::STARTERS[3].1(), ..default() }); }),
        ("Spiral stairs", |e| { e.insert(Pattern { sheet: pattern::STARTERS[4].1(), ..default() }); }),
        ("Road", |e| { e.insert((Path::default(), Along::new(paths::Kind::Road))); }),
        ("Fence", |e| { e.insert((Path { soft: false, ..default() }, Along::new(paths::Kind::Fence), Body::default())); }),
        ("Wall", |e| { e.insert((Path { soft: false, ..default() }, Along::new(paths::Kind::Wall), Body::default())); }),
        ("Rails", |e| { e.insert((Path::default(), Along::new(paths::Kind::Rails))); }),
        ("Cable", |e| { e.insert((Path { soft: false, ..default() }, Along { height: 4.0, ..Along::new(paths::Kind::Cable) })); }),
        ("Pipe", |e| { e.insert((Path { ground: false, soft: false, ..default() }, Along::new(paths::Kind::Pipe), Body::default())); }),
        ("River", |e| { e.insert((Path::default(), Along::new(paths::Kind::River), Look { material: "Water".into() })); }),
        ("House", |e| { e.insert((House::default(), Body::default())); }),
        ("Tower house", |e| { e.insert((House { size: Vec2::splat(5.0), floors: 5, roof: Roof::Hip, roof_height: 3.5, every: 2.2, ..default() }, Body::default())); }),
        ("Dungeon", |e| { e.insert((Dungeon::default(), Body::default())); }),
        ("Wall with a door", |e| { e.insert((Block { size: Vec3::new(5.0, 3.0, 0.25), color: Color::srgb(0.78, 0.74, 0.66), ..default() }, Openings { list: vec![Opening { at: Vec2::new(0.9, -0.45), size: Vec2::new(1.1, 2.1), glass: false }, Opening { at: Vec2::new(-1.2, 0.1), size: Vec2::new(1.2, 1.1), glass: true }] }, Body::default())); }),
        ("Breakable crate", |e| { e.insert((Block { size: Vec3::splat(0.7), color: Color::srgb(0.6, 0.42, 0.24), ..default() }, Body { density: 80.0, ..Body::loose() }, Breakable::default())); }),
        ("Rope", |e| { e.insert(Rope::default()); }),
        ("Hanging sign", |e| { e.insert((Block { size: Vec3::new(1.0, 0.6, 0.06), color: Color::srgb(0.5, 0.36, 0.22), ..default() }, Body { density: 120.0, ..Body::loose() }, Hinge { point: Vec3::new(0.0, 0.4, 0.0), axis: Vec3::X, limits: Vec2::new(-80.0, 80.0), ..default() })); }),
        ("Swing door", |e| { e.insert((Block { size: Vec3::new(1.0, 2.0, 0.06), color: Color::srgb(0.45, 0.3, 0.18), ..default() }, Body { density: 90.0, ..Body::loose() }, Hinge { point: Vec3::new(-0.5, 0.0, 0.0), spring: 0.6, ..default() })); }),
        ("Windmill sail", |e| { e.insert((Block { size: Vec3::new(4.0, 0.4, 0.08), color: Color::srgb(0.8, 0.76, 0.68), ..default() }, Body { density: 60.0, ..Body::loose() }, Hinge { point: Vec3::ZERO, axis: Vec3::Z, limits: Vec2::ZERO, drive: 60.0, ..default() })); }),
        ("Figure", |e| { let d = Doll::someone(e.id().index_u32()); e.insert(d); }),
        ("Someone to talk to", |e| { let d = Doll::someone(e.id().index_u32() + 7); e.insert((d, Npc::default(), Talk { sheet: talk::STARTERS[1].1(), ..default() })); }),
        ("Trader", |e| { e.insert((Doll { top: doll::Top::Hat, coat: true, shirt: Color::srgb(0.4, 0.3, 0.5), ..default() }, Npc::default(), Shop { title: "Trader".into(), items: vec![Stack::new("Health potion", 5), Stack::new("Sword", 1), Stack::new("Arrows", 0)], ..default() }, Talk { sheet: talk::STARTERS[2].1(), ..default() })); }),
        ("Healer with a quest", |e| { e.insert((Doll { top: doll::Top::Hood, coat: true, shirt: Color::srgb(0.75, 0.72, 0.62), ..default() }, Npc::default(), Talk { sheet: talk::STARTERS[3].1(), ..default() })); }),
        ("Swordsman", |e| { e.insert((Doll { top: doll::Top::Helmet, hair: Color::srgb(0.5, 0.52, 0.56), shirt: Color::srgb(0.45, 0.12, 0.1), ..default() }, Foe { weapon: "Sword".into(), shield: "Shield".into(), guard: 35.0, ..default() }, Health { points: 80.0, most: 80.0, ..default() }, Carries { items: vec![Stack::new("coins", 5), Stack { chance: 25.0, ..Stack::new("Health potion", 1) }] })); }),
        ("Archer", |e| { e.insert((Doll { top: doll::Top::Hood, shirt: Color::srgb(0.24, 0.32, 0.2), ..default() }, Foe { weapon: "Bow".into(), sight: 24.0, pause: 1.8, strength: 0.5, ..default() }, Health { points: 50.0, most: 50.0, ..default() }, Carries { items: vec![Stack::new("Arrows", 5), Stack { chance: 50.0, ..Stack::new("coins", 4) }] })); }),
        ("Skeleton", |e| { e.insert((Doll::skeleton(), Foe { weapon: "Axe".into(), strength: 0.6, call: 0.0, ..default() }, Health { points: 45.0, most: 45.0, ..default() })); }),
        ("Brute", |e| { e.insert((Doll::brute(), Walker { height: 2.3, radius: 0.45, speed: 1.4, run: 3.2, ..default() }, Foe { weapon: "Hammer".into(), pause: 2.0, armor: 20.0, guard: 0.0, ..default() }, Health { points: 220.0, most: 220.0, ..default() }, Carries { items: vec![Stack::new("coins", 25)] })); }),
        ("Robot", |e| { e.insert((Doll::robot(), Foe { weapon: "Rifle".into(), strength: 0.35, sight: 26.0, armor: 25.0, guard: 0.0, ..default() }, Health { points: 70.0, most: 70.0, ..default() })); }),
        ("Companion", |e| { e.insert((Doll { top: doll::Top::Long, shirt: Color::srgb(0.2, 0.4, 0.42), ..default() }, Npc { follow: true, hurry: true, near: 2.5, sight: 40.0, ..default() }, Foe { friend: true, weapon: "Spear".into(), ..default() }, Health { points: 120.0, most: 120.0, ..default() })); }),
        ("Loot", |e| { e.insert(Loot { item: "Health potion".into(), ..default() }); }),
        ("Coins", |e| { e.insert(Loot::default()); }),
        ("Weapon to take", |e| { e.insert(Loot { item: "Sword".into(), touch: false, ..default() }); }),
        ("Chest", |e| { e.insert((Block { size: Vec3::new(0.9, 0.55, 0.55), color: Color::srgb(0.42, 0.26, 0.13), ..default() }, Body::default(), Chest { items: vec![Stack::new("coins", 20), Stack::new("Health potion", 2)], ..default() })); }),
        ("Shop", |e| { e.insert((Block { size: Vec3::new(2.4, 1.0, 0.7), color: Color::srgb(0.5, 0.36, 0.22), ..default() }, Body::default(), Shop { items: vec![Stack::new("Health potion", 0), Stack::new("Arrows", 0)], ..default() })); }),
        ("Workbench", |e| { e.insert((Block { size: Vec3::new(1.6, 0.9, 0.8), color: Color::srgb(0.35, 0.33, 0.32), ..default() }, Body::default(), Workbench::default())); }),
        ("Mood", |e| { e.insert(Mood::READY[1].1()); }),
        ("Room light", |e| { e.insert(Room::default()); }),
        ("Lake", |e| { e.insert((Lake::default(), Look { material: "Water".into() })); }),
        ("Pool", |e| { e.insert(Lake { size: Vec2::new(8.0, 5.0), depth: 2.5, round: false, color: Color::srgba(0.1, 0.42, 0.5, 0.6), ..default() }); }),
        ("Ladder", |e| { e.insert(Ladder::default()); }),
        ("Vines", |e| { e.insert(Ladder { look: moves::Rungs::Vines, width: 1.2, color: Color::srgb(0.3, 0.26, 0.14), ..default() }); }),
        ("Weather", |e| { e.insert(Weather::default()); }),
        ("Rainstorm", |e| { e.insert(Weather::READY[4].1()); }),
        ("Snowfall", |e| { e.insert(Weather::READY[5].1()); }),
        ("Music", |e| { e.insert(Music::default()); }),
        ("Stream sound", |e| { e.insert(Sound { file: "~Stream".into(), looped: true, ..default() }); }),
        ("Part of the world", |e| { e.insert(Region::default()); }),
        ("Updraft", |e| { e.insert(Updraft::default()); }),
        ("Car", |e| { e.insert((Vehicle::car(), Usable { prompt: "Get in".into(), ..default() })); }),
        ("Boat", |e| { e.insert((Vehicle::boat(), Usable { prompt: "Get in".into(), ..default() })); }),
        ("Horse", |e| { e.insert((Vehicle::horse(), vehicle::trot(), Usable { prompt: "Mount".into(), ..default() })); }),
    ]
};
