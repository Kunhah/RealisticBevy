//! Small worlds that are really played, without a window.
use bevy::{animation::AnimationPlugin, asset::AssetPlugin, gltf::GltfPlugin, image::ImagePlugin, input::InputPlugin, mesh::MeshPlugin, prelude::*, state::app::StatesPlugin, time::TimeUpdateStrategy, transform::TransformPlugin, world_serialization::WorldSerializationPlugin};
use std::{sync::Arc, time::Duration};
use stillwood::{level, prelude::*};
use stillwood_kit::{avian3d::prelude::*, logic::Progress, npc::{Route, find_path}, prelude::*};

fn hill(x: f32, _: f32) -> f32 { ((x - 20.0) * 0.3).clamp(0.0, 6.0) + ((-x - 20.0) * 2.5).clamp(0.0, 20.0) }

fn world_with(kit: KitPlugin) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, StatesPlugin, InputPlugin, ImagePlugin::default(), MeshPlugin, WorldSerializationPlugin, AnimationPlugin, GltfPlugin::default()));
    app.init_asset::<StandardMaterial>().init_state::<Mode>().init_resource::<Settings>().init_resource::<Library>().init_resource::<Level>().add_message::<LevelRefresh>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(BakeScene { ground: Arc::new(hill), ..default() });
    app.game_component::<Name>().game_component::<Placed>().game_component::<Transform>();
    app.add_plugins(kit);
    app.world_mut().spawn((EngineCamera::default(), Transform::default()));
    app.finish();
    app.cleanup();
    app
}
fn world() -> App { world_with(KitPlugin::default()) }

trait Play {
    fn run_for(&mut self, seconds: f32);
    fn place(&self, e: Entity) -> Vec3;
    fn walk(&mut self, e: Entity, direction: Vec3, seconds: f32);
    fn signal(&mut self, name: &str);
}
impl Play for App {
    fn run_for(&mut self, seconds: f32) { for _ in 0..(seconds * 60.0) as usize { self.update(); } }
    fn place(&self, e: Entity) -> Vec3 { self.world().get::<Transform>(e).unwrap().translation }
    fn walk(&mut self, e: Entity, direction: Vec3, seconds: f32) {
        self.world_mut().get_mut::<Steer>(e).unwrap().direction = direction;
        self.run_for(seconds);
        self.world_mut().get_mut::<Steer>(e).unwrap().direction = Vec3::ZERO;
    }
    fn signal(&mut self, name: &str) { self.world_mut().write_message(Signal::new(name)); }
}
fn block(size: Vec3) -> Block { Block { size, ..default() } }
#[track_caller]
fn near(a: f32, b: f32, by: f32) { assert!((a - b).abs() <= by, "{a} should be {b}, give or take {by}"); }

#[test]
fn the_ground_is_where_the_level_says() {
    let mut app = world();
    app.run_for(0.2);
    app.world_mut().run_system_cached(|query: SpatialQuery| {
        for (x, z) in [(0.0, 0.0), (25.3, 7.0), (30.0, -20.0), (-23.1, 11.0), (12.0, 40.0)] {
            let hit = query.cast_ray(Vec3::new(x, 50.0, z), Dir3::NEG_Y, 100.0, true, &default()).expect("ground");
            near(50.0 - hit.distance, hill(x, z), 0.05);
        }
    }).unwrap();
}

#[test]
fn loose_things_fall_and_fixed_ones_do_not() {
    let mut app = world();
    let loose = app.world_mut().spawn((block(Vec3::ONE), Body::loose(), Transform::from_xyz(0.0, 4.0, 0.0))).id();
    let fixed = app.world_mut().spawn((block(Vec3::ONE), Body::default(), Transform::from_xyz(5.0, 4.0, 0.0))).id();
    let ramp = app.world_mut().spawn((Block { shape: Shape::Ramp, ..block(Vec3::splat(2.0)) }, Body::loose(), Transform::from_xyz(-5.0, 2.0, 0.0))).id();
    app.run_for(4.0);
    near(app.place(loose).y, 0.5, 0.03);
    near(app.place(fixed).y, 4.0, 0.0);
    near(app.place(ramp).y, 1.0, 0.05);
}

#[test]
fn stopping_the_game_puts_everything_away() {
    let mut app = world();
    let e = app.world_mut().spawn((Placed::default(), block(Vec3::ONE), Body::loose(), Visibility::Inherited, Transform::from_xyz(3.0, 4.0, 1.0).with_scale(Vec3::splat(2.0)))).id();
    let walker = app.world_mut().spawn((Placed::default(), Walker::default(), Transform::from_xyz(-3.0, 0.0, 1.0))).id();
    let text = level::to_text(app.world_mut());
    app.run_for(1.0);
    assert!(app.world().get::<RigidBody>(e).is_some() && app.world().get::<Collider>(walker).is_some());
    app.world_mut().resource_mut::<NextState<Mode>>().set(Mode::Edit);
    app.run_for(0.1);
    for e in [e, walker] { assert!(app.world().get::<RigidBody>(e).is_none() && app.world().get::<Collider>(e).is_none()); }
    near(app.world().get::<Transform>(e).unwrap().scale.x, 2.0, 0.0);
    level::apply_text(app.world_mut(), &text).unwrap();
    app.run_for(0.5);
    near(app.place(e).y, 4.0, 0.0);
    assert_eq!(text, level::to_text(app.world_mut()));
    // And once more.
    app.world_mut().resource_mut::<NextState<Mode>>().set(Mode::Play);
    app.run_for(3.0);
    near(app.place(e).y, 1.0, 0.05);
}

#[test]
fn walkers_walk_climb_and_are_stopped() {
    let mut app = world();
    let w = app.world_mut().spawn((Walker::default(), Transform::from_xyz(0.0, 0.5, 0.0))).id();
    // Five steps of 0.25 m up to a platform.
    for i in 0..5 { app.world_mut().spawn((block(Vec3::new(4.0, 0.25 * (i + 1) as f32, 0.4)), Body::default(), Transform::from_xyz(0.0, 0.125 * (i + 1) as f32, -3.0 - i as f32 * 0.4))); }
    app.world_mut().spawn((block(Vec3::new(4.0, 1.25, 3.0)), Body::default(), Transform::from_xyz(0.0, 0.625, -6.3)));
    app.world_mut().spawn((block(Vec3::new(8.0, 3.0, 0.3)), Body::default(), Transform::from_xyz(0.0, 1.5, 3.0)));
    app.run_for(1.0);
    near(app.place(w).y, 0.0, 0.03);
    app.walk(w, Vec3::Z, 3.0);
    near(app.place(w).z, 3.0 - 0.15 - 0.3, 0.05);
    app.walk(w, Vec3::NEG_Z, 1.0);
    near(app.place(w).z, 2.55 - 1.8, 0.2);
    app.walk(w, Vec3::NEG_Z, 3.9);
    near(app.place(w).y, 1.25, 0.05);
    // Down again, without ever leaving the ground.
    app.world_mut().get_mut::<Steer>(w).unwrap().direction = Vec3::Z;
    for _ in 0..200 { app.update(); assert!(app.world().get::<Gait>(w).unwrap().grounded, "at {}", app.place(w)); }
    near(app.place(w).y, 0.0, 0.03);
}

#[test]
fn walkers_climb_gentle_slopes_only() {
    let mut app = world();
    let w = app.world_mut().spawn((Walker::default(), Transform::from_xyz(18.0, 0.1, 0.0))).id();
    app.walk(w, Vec3::X, 6.0);
    near(app.place(w).y, hill(app.place(w).x, 0.0), 0.12);
    assert!(app.place(w).x > 26.0, "{}", app.place(w));
    let w = app.world_mut().spawn((Walker::default(), Transform::from_xyz(-18.0, 0.1, 0.0))).id();
    app.walk(w, Vec3::NEG_X, 5.0);
    assert!(app.place(w).y < 0.7, "{}", app.place(w));
}

#[test]
fn a_jump_is_as_high_as_it_says() {
    let mut app = world();
    let w = app.world_mut().spawn((Walker { jump: 1.0, ..default() }, Transform::default())).id();
    app.run_for(0.5);
    app.world_mut().get_mut::<Steer>(w).unwrap().jump = true;
    let mut top = 0f32;
    for _ in 0..90 { app.update(); top = top.max(app.place(w).y); }
    near(top, 1.0, 0.08);
    near(app.place(w).y, 0.0, 0.03);
}

#[test]
fn walkers_duck_under_things_and_push_others() {
    let mut app = world();
    let w = app.world_mut().spawn((Walker::default(), Transform::default())).id();
    app.world_mut().spawn((block(Vec3::new(3.0, 1.0, 2.0)), Body::default(), Transform::from_xyz(0.0, 1.75, -2.5)));
    app.run_for(0.2);
    app.walk(w, Vec3::NEG_Z, 2.0);
    assert!(app.place(w).z > -1.3, "too tall");
    app.world_mut().get_mut::<Steer>(w).unwrap().crouch = true;
    app.walk(w, Vec3::NEG_Z, 1.5);
    app.world_mut().get_mut::<Steer>(w).unwrap().crouch = false;
    app.run_for(0.3);
    assert!(app.world().get::<Gait>(w).unwrap().crouched, "no room to stand up at {}", app.place(w));
    app.walk(w, Vec3::NEG_Z, 3.0);
    assert!(!app.world().get::<Gait>(w).unwrap().crouched);

    let crate_ = app.world_mut().spawn((block(Vec3::splat(0.6)), Body { density: 60.0, ..Body::loose() }, Transform::from_xyz(8.0, 0.3, 0.0))).id();
    let p = app.world_mut().spawn((Walker::default(), Transform::from_xyz(6.5, 0.0, 0.0))).id();
    app.run_for(0.2);
    for _ in 0..10 { app.walk(p, Vec3::X, 0.25); println!("{} {} {}", app.place(crate_), app.place(p), app.world().get::<LinearVelocity>(crate_).unwrap().0); }
    assert!(app.place(crate_).x > 9.0 && app.place(crate_).x > app.place(p).x + 0.5, "{} {}", app.place(crate_), app.place(p));
}

#[test]
fn lifts_carry_and_doors_open() {
    let mut app = world();
    let lift = Mover { on: "up".into(), offset: Vec3::new(2.0, 3.0, 0.0), seconds: 2.0, ..default() };
    app.world_mut().spawn((block(Vec3::new(2.0, 0.2, 2.0)), Body::driven(), lift, Transform::from_xyz(0.0, 0.1, 0.0)));
    let door = app.world_mut().spawn((block(Vec3::new(1.0, 2.0, 0.1)), Body::driven(), Mover { on: "door".into(), turn: Vec3::Y * 90.0, hinge: Vec3::X * 0.5, ..default() }, Transform::from_xyz(9.0, 1.0, 0.0))).id();
    let w = app.world_mut().spawn((Walker::default(), Transform::from_xyz(0.3, 0.3, 0.0))).id();
    app.run_for(0.5);
    app.signal("up");
    app.signal("door");
    app.run_for(2.5);
    let p = app.place(w);
    (near(p.x, 2.3, 0.1), near(p.y, 3.2, 0.05));
    // Turned around its edge.
    let d = app.place(door);
    (near(d.x, 9.5, 0.02), near(d.z.abs(), 0.5, 0.02));
    app.signal("door");
    app.run_for(1.5);
    near(app.place(door).x, 9.0, 0.02);
}

#[derive(Resource, Default)]
struct Heard(Vec<String>);
fn listen(mut heard: ResMut<Heard>, mut signals: MessageReader<Signal>) { heard.0.extend(signals.read().map(|s| s.name.clone())); }

#[test]
fn zones_and_relays_pass_signals_on() {
    let mut app = world();
    app.init_resource::<Heard>().add_systems(Last, listen);
    app.world_mut().spawn((Zone { who: Who::Anyone, enter: "in".into(), leave: "out".into(), ..default() }, Transform::from_xyz(0.0, 1.0, -4.0)));
    app.world_mut().spawn(Relay { on: "in".into(), send: "late".into(), delay: 0.5, count: 2, once: true });
    let shy = app.world_mut().spawn((block(Vec3::ONE), Body::default(), Appear { on: "late".into(), shown: false }, Transform::from_xyz(5.0, 0.5, 0.0))).id();
    let w = app.world_mut().spawn((Walker { speed: 4.0, ..default() }, Transform::default())).id();
    app.run_for(0.2);
    assert_eq!(app.world().get::<Visibility>(shy), Some(&Visibility::Hidden));
    for _ in 0..2 { app.walk(w, Vec3::NEG_Z, 1.0); app.walk(w, Vec3::Z, 1.0); }
    app.run_for(1.0);
    assert_eq!(app.world().resource::<Heard>().0, ["in", "out", "in", "late", "out"].map(String::from));
    assert_eq!(app.world().get::<Visibility>(shy), Some(&Visibility::Inherited));
}
use stillwood_kit::logic::Who;

#[test]
fn harm_ends_in_starting_over() {
    let mut app = world();
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 6.0)));
    app.world_mut().spawn((Harm { per_second: 100.0 }, Zone::default(), Transform::from_xyz(0.0, 1.0, 0.0)));
    app.run_for(0.3);
    let p = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap();
    near(app.place(p).z, 6.0, 0.01);
    app.world_mut().get_mut::<Transform>(p).unwrap().translation = Vec3::ZERO;
    app.run_for(0.5);
    let h = app.world().get::<Health>(p).unwrap().points;
    assert!((40.0..60.0).contains(&h), "{h}");
    app.run_for(0.8);
    near(app.place(p).z, 6.0, 0.01);
    near(app.world().get::<Health>(p).unwrap().points, 100.0, 0.0);
}

#[test]
fn the_player_uses_carries_and_throws() {
    let mut app = world();
    app.init_resource::<Heard>().add_systems(Last, listen);
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 0.0)));
    app.world_mut().spawn((block(Vec3::splat(0.3)), Body::default(), Usable { signal: "bell".into(), ..default() }, Transform::from_xyz(0.0, 1.65, -1.5)));
    app.run_for(0.3);
    let press = |app: &mut App, key: KeyCode| {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        // InputPlugin clears "just pressed" at the start of a frame, so go through the message instead.
        let window = Entity::PLACEHOLDER;
        for state in [bevy::input::ButtonState::Pressed, bevy::input::ButtonState::Released] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
            app.world_mut().write_message(bevy::input::keyboard::KeyboardInput { key_code: key, logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified), state, text: None, repeat: false, window });
            app.update();
            app.update();
        }
    };
    press(&mut app, KeyCode::KeyE);
    assert_eq!(app.world().resource::<Heard>().0, ["bell"].map(String::from));
    let p = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap();
    app.world_mut().get_mut::<Player>(p).unwrap().yaw = std::f32::consts::PI;
    let ball = app.world_mut().spawn((block(Vec3::splat(0.3)), Body { density: 100.0, ..Body::loose() }, Transform::from_xyz(0.0, 1.65, 1.5))).id();
    app.world_mut().spawn((block(Vec3::new(0.6, 1.5, 0.6)), Body::default(), Transform::from_xyz(0.0, 0.75, 1.6)));
    app.run_for(0.1);
    press(&mut app, KeyCode::KeyE);
    assert!(app.world().get::<Player>(p).unwrap().held == Some(ball));
    app.world_mut().get_mut::<Player>(p).unwrap().yaw = std::f32::consts::FRAC_PI_2;
    app.run_for(0.7);
    near(app.place(ball).x, -1.35, 0.2);
    near(app.place(ball).y, 1.5, 0.15);
    press(&mut app, KeyCode::KeyE);
    app.run_for(1.5);
    near(app.place(ball).y, 0.15, 0.03);
}

#[test]
fn paths_lead_around_walls() {
    let mut app = world();
    // A wall with its only opening far to one side.
    app.world_mut().spawn((block(Vec3::new(8.0, 3.0, 0.3)), Body::default(), Transform::from_xyz(-1.0, 1.5, -3.0)));
    app.world_mut().spawn((Name::new("There"), Transform::from_xyz(0.0, 0.0, -6.0)));
    let w = app.world_mut().spawn((Npc { patrol: vec!["There".into()], wait: 100.0, ..default() }, Walker { speed: 3.0, ..default() }, Transform::default())).id();
    app.run_for(0.2);
    app.world_mut().run_system_cached(|query: SpatialQuery| {
        let clock = std::time::Instant::now();
        let (path, whole) = find_path(&query, &Walker::default(), Vec3::ZERO, Vec3::new(0.0, 0.0, -6.0), &default()).unwrap();
        println!("around the wall: {:?} in {:?}", path, clock.elapsed());
        assert!(whole && path.iter().any(|p| p.x > 3.0));
        let clock = std::time::Instant::now();
        let (_, whole) = find_path(&query, &Walker::default(), Vec3::ZERO, Vec3::new(-40.0, 20.0, 0.0), &default()).unwrap();
        println!("up a cliff: {:?}", clock.elapsed());
        assert!(!whole);
    }).unwrap();
    app.run_for(6.0);
    let p = app.place(w);
    assert!(p.distance(Vec3::new(0.0, 0.0, -6.0)) < 0.8, "{p} {:?}", app.world().get::<Route>(w));
}

#[test]
fn followers_find_the_player() {
    let mut app = world();
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 6.0)));
    let near_by = app.world_mut().spawn((Npc { follow: true, ..default() }, Transform::from_xyz(0.0, 0.0, -2.0))).id();
    let hidden = app.world_mut().spawn((Npc { follow: true, ..default() }, Transform::from_xyz(8.0, 0.0, 6.0))).id();
    app.world_mut().spawn((block(Vec3::new(0.3, 3.0, 6.0)), Body::default(), Transform::from_xyz(5.0, 1.5, 6.0)));
    app.run_for(6.0);
    near(app.place(near_by).distance(Vec3::new(0.0, 0.0, 6.0)), 1.5, 0.3);
    near(app.place(hidden).x, 8.0, 0.1);
}

#[test]
fn a_saved_game_comes_back() {
    let folder = std::env::temp_dir().join(format!("stillwood_kit_{}", std::process::id()));
    let mut app = world_with(KitPlugin { saves: Some(folder.clone()), levels: folder.clone(), ..default() });
    let w = app.world_mut();
    w.spawn((Placed::default(), PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 6.0)));
    let door = w.spawn((Placed::default(), block(Vec3::ONE), Body::driven(), Mover { on: "door".into(), offset: Vec3::X * 2.0, ..default() }, Transform::from_xyz(5.0, 0.5, 0.0))).id();
    let gone = w.spawn((Placed::default(), Name::new("Gone"), block(Vec3::ONE), Transform::from_xyz(-5.0, 0.5, 0.0))).id();
    app.run_for(0.3);
    app.signal("door");
    app.run_for(0.5);
    let half = app.place(door).x;
    assert!(half > 5.5 && half < 6.5);
    let p = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap();
    app.world_mut().get_mut::<Transform>(p).unwrap().translation.x = 3.0;
    app.world_mut().resource_mut::<Vars>().set("coins", 7);
    save_game(app.world_mut(), "one").unwrap();

    app.world_mut().despawn(gone);
    app.world_mut().resource_mut::<Vars>().set("coins", 0);
    app.world_mut().get_mut::<Transform>(p).unwrap().translation.x = -9.0;
    app.run_for(1.0);
    near(app.place(door).x, 7.0, 0.02);

    load_game(app.world_mut(), "one").unwrap();
    near(app.place(door).x, half, 0.001);
    near(app.place(p).x, 3.0, 0.0);
    assert_eq!(app.world().resource::<Vars>().number("coins"), 7.0);
    assert_eq!(app.world_mut().query::<&Name>().iter(app.world()).filter(|n| n.as_str() == "Gone").count(), 1);
    // The door goes on from where it was, and still knows its way back.
    app.run_for(1.0);
    near(app.place(door).x, 7.0, 0.02);
    app.signal("door");
    app.run_for(1.5);
    near(app.place(door).x, 5.0, 0.02);
    assert!(load_game(app.world_mut(), "two").is_err() && save_game(app.world_mut(), "../bad").is_err());

    // Another level: nothing of this one stays, and what the game remembers does.
    let text = { let mut other = world(); other.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::from_xyz(-7.0, 0.0, 0.0))); level::to_text(other.world_mut()) };
    std::fs::write(folder.join("next.ron"), text).unwrap();
    stillwood_kit::save::go_to(app.world_mut(), "next").unwrap();
    app.run_for(0.3);
    let p = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap();
    near(app.place(p).x, -7.0, 0.01);
    assert_eq!(app.world_mut().query::<&Progress>().iter(app.world()).count(), 0);
    assert_eq!(app.world().resource::<Vars>().number("coins"), 7.0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn attached_things_follow() {
    let mut app = world();
    app.world_mut().spawn((Name::new("Lift"), block(Vec3::ONE), Body::driven(), Mover { offset: Vec3::Y * 2.0, way: Way::Once, on: "go".into(), ..default() }, Transform::from_xyz(0.0, 0.5, 0.0)));
    let lamp = app.world_mut().spawn((Lamp::default(), Attach { to: "Lift".into() }, Transform::from_xyz(1.0, 1.0, 0.0))).id();
    app.run_for(0.2);
    app.signal("go");
    app.run_for(1.5);
    near(app.place(lamp).y, 3.0, 0.03);
    assert!(app.world().get::<PointLight>(lamp).is_some_and(|l| l.intensity > 0.0));
}

#[test]
fn every_template_can_be_saved() {
    let mut app = world();
    let templates = app.world().resource::<Templates>().0.clone();
    for (name, fill) in &templates { fill(&mut app.world_mut().spawn((Placed::default(), Name::new(*name), Transform::from_xyz(0.0, 3.0, 0.0)))); }
    let text = level::to_text(app.world_mut());
    let mut other = world();
    level::apply_text(other.world_mut(), &text).unwrap();
    assert_eq!(text, level::to_text(other.world_mut()));
    other.run_for(1.0);
}

#[test]
fn objects_are_connected_without_code() {
    use stillwood_kit::logic::{connect, links, rename_copies};
    let mut app = world();
    let w = app.world_mut();
    let put = |w: &mut World, name: &str| w.spawn((Placed::default(), Name::new(name.to_string()), Transform::default())).id();
    let (button, door, lamp, wall) = (put(w, "Button"), put(w, "Gate"), put(w, "Lamp"), put(w, "Wall"));
    w.entity_mut(door).insert(Mover { offset: Vec3::X, ..default() });
    w.entity_mut(lamp).insert(Lamp { on: "night".into(), ..default() });
    assert!(connect(w, button, wall).is_err(), "a wall does nothing");
    connect(w, button, door).unwrap();
    assert!(w.get::<Usable>(button).is_some() && w.get::<Mover>(door).unwrap().on == "gate");
    // Nobody sends "night", so the lamp simply listens to the button too.
    connect(w, button, lamp).unwrap();
    assert_eq!(links(w).len(), 2);
    // Someone else's lamp, whose signal must keep working, gets a relay.
    let (other, alarm, bell) = (put(w, "Other"), put(w, "Alarm"), put(w, "Bell"));
    w.entity_mut(bell).insert(Sound::default());
    w.entity_mut(alarm).insert(Zone { enter: "alarm".into(), ..default() });
    connect(w, alarm, bell).unwrap();
    connect(w, button, bell).unwrap();
    assert!(links(w).iter().any(|(a, b, _)| *a == alarm && *b == bell) && w.query::<&Relay>().iter(w).count() == 1);
    // Off again.
    connect(w, button, door).unwrap();
    assert_eq!(w.get::<Mover>(door).unwrap().on, "");
    connect(w, other, door).unwrap();
    assert_ne!(w.get::<Mover>(door).unwrap().on, "");

    // Copies work on their own.
    let copies = [put(w, "Other"), put(w, "Gate")];
    let name = w.get::<Mover>(door).unwrap().on.clone();
    w.entity_mut(copies[0]).insert(Usable { signal: name.clone(), ..default() });
    w.entity_mut(copies[1]).insert((Mover { on: name.clone(), ..default() }, Attach { to: "Other".into() }));
    rename_copies(w, &copies);
    let new = w.get::<Mover>(copies[1]).unwrap().on.clone();
    assert!(new != name && w.get::<Usable>(copies[0]).unwrap().signal == new);
    assert_eq!((w.get::<Name>(copies[0]).unwrap().as_str(), w.get::<Attach>(copies[1]).unwrap().to.as_str()), ("Other 2", "Other 2"));
}

#[test]
fn shaped_ground_is_solid() {
    use stillwood_kit::terrain::{Brush, Field};
    let mut app = world_with(KitPlugin { ground: false, ..default() });
    let ground = app.world_mut().spawn((Placed::default(), Terrain { size: 40.0, cells: 40, ..default() }, Transform::from_xyz(3.0, 1.0, 0.0))).id();
    app.run_for(0.1);
    let mut field = app.world().get::<Field>(ground).unwrap().clone();
    let mut terrain = app.world().get::<Terrain>(ground).unwrap().clone();
    field.stroke(Brush::Raise, Vec2::ZERO, 8.0, 3.0);
    field.write(&mut terrain);
    // As loading a level does.
    app.world_mut().despawn(ground);
    app.world_mut().spawn((Placed::default(), terrain, Transform::from_xyz(3.0, 1.0, 0.0)));
    app.run_for(0.2);
    // Everywhere, also exactly on the lines between its squares.
    app.world_mut().run_system_cached(|query: SpatialQuery| for i in 0..14400 {
        let at = Vec3::new(3.0 + (i % 120 - 60) as f32 * 0.25, 50.0, (i / 120 - 60) as f32 * 0.25);
        assert!(query.cast_ray(at, Dir3::NEG_Y, 100.0, true, &default()).is_some(), "a hole at {at}");
    }).unwrap();
    app.world_mut().run_system_cached(|query: SpatialQuery| for (x, z, y) in [(3.0, 0.0, 4.0), (15.0, 9.0, 1.0)] {
        near(50.0 - query.cast_ray(Vec3::new(x, 50.0, z), Dir3::NEG_Y, 100.0, true, &default()).expect("ground").distance, y, 0.05);
    }).unwrap();
}

/// Things of a loaded level are in their places in the very first frame.
#[test]
fn a_loaded_level_begins_at_its_start() {
    let text = { let mut other = world(); other.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::from_xyz(4.0, 0.0, -6.0).with_rotation(Quat::from_rotation_y(1.0)))); level::to_text(other.world_mut()) };
    let mut app = world();
    level::apply_text(app.world_mut(), &text).unwrap();
    app.run_for(0.1);
    let p = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap();
    near(app.place(p).x, 4.0, 0.01);
    near(app.place(p).z, -6.0, 0.01);
}

// ---------------------------------------------------------------- timelines, scripts, effects and building

use stillwood_kit::{breaking::Piece, effects, paths::{self, Line}, pattern, script, sheet::Sheet, states, timeline::{self, Again, Key, Track, What}};

fn named(app: &mut App, name: &str, parts: impl Bundle, at: Vec3) -> Entity { app.world_mut().spawn((Placed::default(), Name::new(name.to_string()), Transform::from_translation(at), Visibility::default(), parts)).id() }
fn stop(app: &mut App) { app.world_mut().resource_mut::<NextState<Mode>>().set(Mode::Edit); app.run_for(0.1); }
fn count<C: Component>(app: &mut App) -> usize { app.world_mut().query::<&C>().iter(app.world()).count() }

#[test]
fn timelines_move_light_and_tell() {
    let mut app = world();
    let lamp = named(&mut app, "Lamp", Lamp::default(), Vec3::new(9.0, 1.0, 0.0));
    let gate = named(&mut app, "Gate", (block(Vec3::ONE), Body::driven()), Vec3::new(5.0, 0.5, 0.0));
    let door = named(&mut app, "Door", (block(Vec3::ONE), Mover { on: "end".into(), offset: Vec3::X, ..default() }), Vec3::new(-5.0, 0.5, 0.0));
    let key = |time, x, y| Key { time, value: Vec4::new(x, y, 1.0, 1.0), ease: timeline::Ease::Line, ..default() };
    let line = named(&mut app, "Show", Timeline { on: "go".into(), length: 2.0, tracks: vec![
        Track { target: "Gate".into(), what: What::Place, keys: vec![Key { value: Vec4::ZERO, ..key(0.0, 0.0, 0.0) }, Key { value: Vec4::Y * 2.0, ..key(2.0, 0.0, 0.0) }] },
        Track { target: "Lamp".into(), what: What::Strength, keys: vec![key(0.0, 1.0, 0.0), key(2.0, 0.0, 0.0)] },
        Track { target: "Lamp".into(), what: What::Color, keys: vec![key(0.0, 1.0, 0.0)] },
        Track { what: What::Signal, keys: vec![Key { time: 1.5, text: "end".into(), ..default() }], ..default() },
    ], ..default() }, Vec3::ZERO);
    app.run_for(0.5);
    near(app.place(gate).y, 0.5, 0.01);
    app.signal("go");
    app.run_for(1.0);
    near(app.place(gate).y, 1.5, 0.1);
    let light = app.world().get::<PointLight>(lamp).unwrap();
    near(light.intensity / Lamp::default().lumens, 0.5, 0.05);
    assert_eq!(light.color.to_srgba().green, 0.0);
    near(app.place(door).x, -5.0, 0.01);
    app.run_for(2.5);
    near(app.place(gate).y, 2.5, 0.03);
    near(app.place(door).x, -4.0, 0.01);
    assert!(!app.world().get::<timeline::Clock>(line).unwrap().playing);
    // It goes on in a saved game where it was.
    stop(&mut app);
    assert!(app.world().get::<timeline::Power>(lamp).is_none() && app.world().get::<timeline::Clock>(line).is_none());
}

#[test]
fn cutscenes_hold_the_player_and_the_camera() {
    let mut app = world();
    app.world_mut().spawn((PlayerStart::default(), Transform::default()));
    named(&mut app, "Eye", Viewpoint { look_at: "Thing".into(), ..default() }, Vec3::new(0.0, 5.0, 10.0));
    named(&mut app, "Thing", block(Vec3::ONE), Vec3::ZERO);
    let key = |time, x| Key { time, value: Vec4::splat(x), ..default() };
    named(&mut app, "Film", Timeline { on: "film".into(), length: 1.5, cutscene: true, tracks: vec![Track { target: "Eye".into(), what: What::Camera, keys: vec![key(0.0, 1.0)] }], ..default() }, Vec3::ZERO);
    app.run_for(0.5);
    let camera = |app: &mut App| *app.world_mut().query_filtered::<&Transform, With<EngineCamera>>().single(app.world()).unwrap();
    near(camera(&mut app).translation.y, 1.65, 0.2);
    app.signal("film");
    app.run_for(0.5);
    let c = camera(&mut app);
    assert!(c.translation.distance(Vec3::new(0.0, 5.0, 10.0)) < 0.01 && c.forward().dot(-c.translation.normalize()) > 0.999, "{c:?}");
    assert!(!app.world_mut().query::<&Player>().single(app.world()).unwrap().active);
    app.run_for(1.5);
    near(camera(&mut app).translation.y, 1.65, 0.2);
    assert!(app.world_mut().query::<&Player>().single(app.world()).unwrap().active);
}

/// The example of the desk: asks for coins, and is done once.
#[test]
fn the_quest_to_start_from_is_done_once() {
    let mut app = world();
    let quest = script::STARTERS.iter().find(|s| s.0 == "Quest").unwrap().1();
    named(&mut app, "Giver", Script { sheet: quest }, Vec3::ZERO);
    let mut count = Sheet::default();
    let (hear, add) = (count.with(script::SPECS, "Signal", (0.0, 0.0), &[("Signal", "quest done")]), count.with(script::SPECS, "Set number", (0.0, 0.0), &[("Number", "done"), ("Value", "1")]));
    count.join(hear, 0, add, 0);
    named(&mut app, "Counter", Script { sheet: count }, Vec3::ZERO);
    let player = app.world_mut().spawn((Player::new(&PlayerStart::default(), Transform::default()), Transform::from_xyz(9.0, 0.0, 0.0))).id();
    let visit = |app: &mut App| { for x in [1.0, 9.0] { app.world_mut().get_mut::<Transform>(player).unwrap().translation.x = x; app.run_for(0.2); } app.world().resource::<Vars>().number("done") };
    app.run_for(0.2);
    assert_eq!(visit(&mut app), 0.0, "no coins yet");
    app.world_mut().resource_mut::<Vars>().set("coins", 5);
    assert_eq!(visit(&mut app), 1.0);
    assert_eq!(visit(&mut app), 1.0, "only once");
}

#[test]
fn scripts_decide_wait_and_count() {
    let mut app = world();
    let gate = named(&mut app, "Gate", (block(Vec3::ONE), Body::driven()), Vec3::new(5.0, 0.5, 0.0));
    let mut s = Sheet::default();
    let k = script::SPECS;
    let (hear, check, more, wait, up, stop_) = (s.with(k, "Signal", (0.0, 0.0), &[("Signal", "coin")]), s.with(k, "If", (0.0, 0.0), &[("Rule", "coins >= 3")]), s.with(k, "Set number", (0.0, 0.0), &[("Number", "coins"), ("Value", "1")]), s.with(k, "Wait", (0.0, 0.0), &[("Seconds", "0.5")]), s.with(k, "Move", (0.0, 0.0), &[("Object", "Gate"), ("Y", "coins - 1"), ("Seconds", "0.5")]), s.with(k, "Remove", (0.0, 0.0), &[]));
    s.join(hear, 0, more, 0); s.join(more, 0, check, 0); s.join(check, 0, wait, 0); s.join(wait, 0, up, 0); s.join(up, 1, stop_, 0);
    let me = named(&mut app, "Brain", Script { sheet: s }, Vec3::ZERO);
    app.run_for(0.1);
    for _ in 0..2 { app.signal("coin"); app.run_for(1.5); }
    near(app.place(gate).y, 0.5, 0.01);
    app.signal("coin");
    app.run_for(0.3);
    near(app.place(gate).y, 0.5, 0.01);
    app.run_for(1.0);
    near(app.place(gate).y, 2.5, 0.05);
    assert!(app.world().get_entity(me).is_err(), "it removes itself at the end");
    assert_eq!(app.world().resource::<Vars>().number("coins"), 3.0);
    // A circle without a wait ends.
    let mut s = Sheet::default();
    let (a, b, c) = (s.with(k, "Game begins", (0.0, 0.0), &[]), s.with(k, "Set number", (0.0, 0.0), &[]), s.with(k, "Set number", (0.0, 0.0), &[]));
    s.join(a, 0, b, 0); s.join(b, 0, c, 0); s.join(c, 0, b, 0);
    named(&mut app, "Circle", Script { sheet: s }, Vec3::ZERO);
    app.run_for(0.1);
}

#[test]
fn every_script_box_can_run() {
    let mut app = world();
    app.insert_resource(stillwood::Engine { cache: None, hot_reload: false, assets: "nowhere".into() });
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(3.0, 0.0, 3.0)));
    named(&mut app, "Man", (Walker::default(), Npc::default(), Health::default(), effects::Effect::explosion()), Vec3::new(-3.0, 0.0, 0.0));
    for spec in script::SPECS.iter().filter(|s| !s.inputs.is_empty() && !matches!(s.name, "Go to level" | "Load the game" | "Save the game")) {
        let mut s = Sheet::default();
        let begin = s.with(script::SPECS, "Game begins", (0.0, 0.0), &[]);
        let id = s.with(script::SPECS, spec.name, (0.0, 0.0), &[]);
        for f in spec.fields.iter().filter(|f| matches!(f.edit, stillwood_kit::sheet::Edit::Object)) { s.set(script::SPECS, id, f.name, "Man"); }
        s.join(begin, 0, id, 0);
        if spec.name == "Remove" { s.set(script::SPECS, id, "Object", ""); }
        named(&mut app, spec.name, Script { sheet: s }, Vec3::new(0.0, 3.0, 0.0));
        app.run_for(0.1);
    }
    app.run_for(2.0);
}

#[test]
fn paths_carry_what_rides_them() {
    let mut app = world();
    let path = named(&mut app, "Track", (Path { points: vec![Vec3::ZERO, Vec3::X * 10.0], ground: false, ..default() }, Along::new(paths::Kind::Rails)), Vec3::new(0.0, 1.0, 5.0));
    let cart = named(&mut app, "Cart", (block(Vec3::ONE), Body::driven(), Ride { path: "Track".into(), speed: 2.0, again: Again::Turns, ..default() }), Vec3::ZERO);
    app.run_for(2.6);
    assert!(app.world().get::<Line>(path).is_some());
    near(app.place(cart).x, 5.0, 0.4);
    near(app.place(cart).z, 5.0, 0.05);
    app.run_for(5.0);
    near(app.place(cart).x, 5.0, 0.5);
}

#[test]
fn patterns_plant_and_settle() {
    let mut app = world();
    let e = named(&mut app, "Stones", Pattern { sheet: pattern::STARTERS[2].1(), ..default() }, Vec3::new(3.0, 0.0, 0.0));
    app.run_for(0.5);
    assert_eq!(count::<pattern::PutBy>(&mut app), 9);
    let text = level::to_text(app.world_mut());
    assert_eq!(text.matches("block::Block").count(), 0, "what a pattern puts there is not saved");
    app.world_mut().get_mut::<Pattern>(e).unwrap().sheet.set(pattern::SPECS, 1, "Count", "4");
    app.run_for(0.5);
    assert_eq!(count::<pattern::PutBy>(&mut app), 4);
    assert_eq!(pattern::settle(app.world_mut(), e), 4);
    app.run_for(0.5);
    assert!(count::<Block>(&mut app) == 4 && level::to_text(app.world_mut()).contains("Stones 4"));
}

/// The browser photographs patterns far below the level. Their pieces must stay there, and not turn up on the ground.
#[test]
fn photographed_patterns_stay_out_of_the_level() {
    use bevy::camera::visibility::RenderLayers;
    let mut app = world();
    let camera = app.world_mut().spawn_empty().id();
    let root = app.world_mut().spawn((Transform::from_xyz(0.0, -300.0, 0.0), Visibility::default())).id();
    let e = app.world_mut().spawn((ChildOf(root), Pattern { sheet: pattern::STARTERS[2].1(), ..default() }, stillwood_kit::particles::SeenBy(camera), RenderLayers::layer(5))).id();
    app.run_for(0.5);
    let put: Vec<_> = app.world_mut().query_filtered::<(&GlobalTransform, &RenderLayers), With<pattern::PutBy>>().iter(app.world()).map(|(t, l)| (t.translation().y, l.clone())).collect();
    assert_eq!(put.len(), 9);
    for (y, l) in put { near(y, -300.0, 5.0); assert_eq!(l, RenderLayers::layer(5)); }
    app.world_mut().despawn(root);
    app.run_for(0.1);
    assert_eq!((count::<pattern::PutBy>(&mut app), app.world().get_entity(e).is_ok()), (0, false));
}

#[test]
fn houses_can_be_entered_and_climbed() {
    let mut app = world();
    named(&mut app, "House", (House::default(), Body::default()), Vec3::ZERO);
    let w = named(&mut app, "Guest", Walker::default(), Vec3::new(0.0, 0.0, 6.0));
    app.run_for(0.5);
    app.walk(w, Vec3::NEG_Z, 3.0);
    assert!(app.place(w).z < 1.5, "through the door: {}", app.place(w));
    let w = named(&mut app, "Other", Walker::default(), Vec3::new(2.5, 0.0, 6.0));
    app.walk(w, Vec3::NEG_Z, 3.0);
    assert!(app.place(w).z > 3.0, "not through the wall: {}", app.place(w));
    // Up the stairs, which begin at the left of the back wall.
    let w = named(&mut app, "Climber", Walker::default(), Vec3::new(-3.4, 0.05, -2.3));
    app.walk(w, Vec3::X, 4.0);
    assert!(app.place(w).y > 2.6, "upstairs: {}", app.place(w));
}

#[test]
fn holes_in_blocks_let_people_through() {
    let mut app = world();
    let wall = Openings { list: vec![Opening { at: Vec2::new(0.0, -0.45), size: Vec2::new(1.2, 2.1), glass: false }, Opening { at: Vec2::new(2.0, -0.45), size: Vec2::new(1.2, 2.1), glass: true }] };
    named(&mut app, "Wall", (block(Vec3::new(8.0, 3.0, 0.3)), wall, Body::default()), Vec3::new(0.0, 1.5, 0.0));
    let (a, b) = (named(&mut app, "A", Walker::default(), Vec3::new(0.0, 0.0, 2.0)), named(&mut app, "B", Walker::default(), Vec3::new(2.0, 0.0, 2.0)));
    app.run_for(0.3);
    app.walk(a, Vec3::NEG_Z, 2.0);
    app.walk(b, Vec3::NEG_Z, 2.0);
    assert!(app.place(a).z < -1.0 && app.place(b).z > 0.3, "{} {}", app.place(a), app.place(b));
}

#[test]
fn things_break_by_blow_and_signal() {
    let mut app = world();
    let crate_ = |app: &mut App, name: &str, y: f32| named(app, name, (block(Vec3::splat(0.7)), Body { density: 80.0, ..Body::loose() }, Breakable { on: "break".into(), pieces: 10, keep: 1.0, ..default() }), Vec3::new(y, y, 0.0));
    let (low, high) = (crate_(&mut app, "Low", 0.36), crate_(&mut app, "High", 6.0));
    app.run_for(2.0);
    assert!(app.world().get_entity(low).is_ok(), "standing breaks nothing");
    assert!(app.world().get_entity(high).is_err(), "falling 5 m does");
    app.run_for(2.0);
    assert_eq!(count::<Piece>(&mut app), 0, "pieces go after a while");
    app.signal("break");
    app.run_for(0.1);
    assert!(app.world().get_entity(low).is_err());
    assert_eq!(count::<Piece>(&mut app), 10);
}

/// A slow frame has several steps of physics, of which only one is the blow.
#[test]
fn things_break_at_ten_pictures_per_second_too() {
    let mut app = world();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    let all: Vec<Entity> = (0..8).map(|i| named(&mut app, "Crate", (block(Vec3::splat(0.7)), Body { density: 80.0, ..Body::loose() }, Breakable { strength: 60.0, ..default() }), Vec3::new(i as f32 * 3.0, 5.0 + i as f32 * 0.17, 0.0))).collect();
    let low = named(&mut app, "Low", (block(Vec3::splat(0.7)), Body { density: 80.0, ..Body::loose() }, Breakable::default()), Vec3::new(-4.0, 0.36, 0.0));
    for _ in 0..25 { app.update(); }
    assert_eq!(all.iter().filter(|e| app.world().get_entity(**e).is_ok()).count(), 0);
    assert!(app.world().get_entity(low).is_ok());
}

#[test]
fn ropes_hold_and_hinges_turn() {
    let mut app = world();
    let ball = named(&mut app, "Ball", (Block { shape: Shape::Ball, ..block(Vec3::splat(0.5)) }, Body::loose()), Vec3::new(2.0, 6.0, 0.0));
    let rope = named(&mut app, "Hook", Rope { to: "Ball".into(), length: 2.0, cut: "cut".into(), ..default() }, Vec3::new(0.0, 6.0, 0.0));
    let sign = named(&mut app, "Sail", (block(Vec3::new(3.0, 0.3, 0.1)), Body::loose(), Hinge { point: Vec3::ZERO, axis: Vec3::Z, limits: Vec2::ZERO, drive: 90.0, ..default() }), Vec3::new(8.0, 4.0, 0.0));
    let door = named(&mut app, "Door", (block(Vec3::new(1.0, 2.0, 0.1)), Body { density: 60.0, ..Body::loose() }, Hinge::default()), Vec3::new(-6.0, 1.2, 0.0));
    app.run_for(1.0);
    let mut lowest = 9.0f32;
    for _ in 0..240 { app.update(); lowest = lowest.min(app.place(ball).y); near(app.place(ball).distance(Vec3::new(0.0, 6.0, 0.0)).max(2.0), 2.0, 0.15); }
    assert!(lowest < 4.3, "it swings: {lowest}");
    near(app.place(sign).distance(Vec3::new(8.0, 4.0, 0.0)), 0.0, 0.05);
    assert!(app.world().get::<AngularVelocity>(sign).unwrap().z.abs() > 0.8, "it turns by itself");
    near(app.place(door).y, 1.2, 0.05);
    app.signal("cut");
    app.run_for(2.0);
    near(app.place(ball).y, 0.25, 0.1);
    assert!(app.world().get_entity(rope).is_ok());
}

#[test]
fn effects_push_hurt_and_end() {
    let mut app = world();
    let before = app.world().entities().len();
    let boom = named(&mut app, "Boom", Effect { on: "boom".into(), ..Effect::explosion() }, Vec3::ZERO);
    let near_by = named(&mut app, "Crate", (block(Vec3::splat(0.5)), Body::loose()), Vec3::new(1.5, 0.3, 0.0));
    let man = named(&mut app, "Man", (Walker::default(), Health::default()), Vec3::new(0.0, 0.0, 2.0));
    app.run_for(0.5);
    app.signal("boom");
    app.run_for(0.5);
    assert!(app.place(near_by).x > 2.0, "{}", app.place(near_by));
    assert!(app.world().get::<Health>(man).unwrap().points < 90.0);
    app.run_for(32.0);
    assert!(app.world().get_entity(boom).is_ok());
    assert!(count::<Emitter>(&mut app) == 0 && count::<Lamp>(&mut app) == 0 && count::<Mark>(&mut app) == 0, "nothing is left over");
    let _ = before;
}

#[test]
fn new_parts_survive_the_level_file() {
    let mut app = world();
    stop(&mut app);
    named(&mut app, "All", (Timeline::bob(), Script { sheet: script::STARTERS[1].1() }, Pattern { sheet: pattern::STARTERS[0].1(), ..default() }, states::Animator { sheet: states::STARTERS[1].1() }, Effect::explosion(), Path::default(), Along::default()), Vec3::ZERO);
    named(&mut app, "More", (House::default(), Openings::default(), Mood::default(), Rope::default(), Hinge::default(), Breakable::default(), Bolt::default(), Trail::default(), Mark::default(), Emitter::blaze()), Vec3::ZERO);
    named(&mut app, "Rest", (Dungeon::default(), Ride::default(), Viewpoint::default(), LookAt::default(), Feet::default(), Swing::default(), Ragdoll::default()), Vec3::ZERO);
    let text = level::to_text(app.world_mut());
    for word in ["Timeline", "Script", "Pattern", "Animator", "Effect", "Along", "House", "Openings", "Mood", "Rope", "Hinge", "Breakable", "Bolt", "Trail", "Mark", "Dungeon", "Ride", "Viewpoint", "LookAt", "Feet", "Swing", "Ragdoll"] { assert!(text.contains(word), "{word} is saved"); }
    level::apply_text(app.world_mut(), &text).unwrap();
    assert_eq!(text, level::to_text(app.world_mut()));
    app.run_for(0.5);
    // Copies get names and signals of their own, also inside of scripts and timelines.
    let all: Vec<Entity> = app.world_mut().query_filtered::<Entity, (With<Placed>, Without<Unsaved>)>().iter(app.world()).collect();
    let mut gate = Sheet::default();
    gate.with(script::SPECS, "Move", (0.0, 0.0), &[("Object", "Twin")]);
    let a = named(&mut app, "Twin", Script { sheet: gate }, Vec3::ZERO);
    let copy = app.world().get::<Script>(a).cloned().unwrap();
    let b = named(&mut app, "Twin", copy, Vec3::ZERO);
    stillwood_kit::logic::rename_copies(app.world_mut(), &[b]);
    let name = app.world().get::<Name>(b).unwrap().to_string();
    assert_eq!((name.as_str(), app.world().get::<Script>(b).unwrap().sheet.nodes[0].get(script::SPECS, "Object")), ("Twin 2", "Twin 2"));
    assert!(all.len() >= 3);
}

#[test]
fn saved_games_remember_timelines_and_scripts() {
    let folder = std::env::temp_dir().join(format!("stillwood-saves-{}", std::process::id()));
    let mut app = world_with(KitPlugin { saves: Some(folder.clone()), ..default() });
    let key = |time, y| Key { time, value: Vec4::Y * y, ease: timeline::Ease::Line, ..default() };
    named(&mut app, "Lift", (block(Vec3::ONE), Timeline { length: 4.0, tracks: vec![Track { keys: vec![key(0.0, 0.0), key(4.0, 4.0)], ..default() }], ..default() }), Vec3::ZERO);
    app.run_for(2.0);
    save_game(app.world_mut(), "one").unwrap();
    app.run_for(2.5);
    let lift = |app: &mut App| app.world_mut().query_filtered::<&Transform, With<Timeline>>().single(app.world()).unwrap().translation.y;
    near(lift(&mut app), 4.0, 0.05);
    load_game(app.world_mut(), "one").unwrap();
    app.run_for(0.5);
    near(lift(&mut app), 2.5, 0.1);
    app.run_for(3.0);
    near(lift(&mut app), 4.0, 0.05);
    let _ = std::fs::remove_dir_all(folder);
}

/// The clips and bones of the hiker, from the pictures and models of this game.
#[test]
fn figures_change_their_animation_with_their_speed() {
    if !std::path::Path::new("../assets/objects/hiker.glb").exists() { return; }
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin { file_path: "../assets".into(), ..default() }, TransformPlugin, StatesPlugin, InputPlugin, ImagePlugin::default(), MeshPlugin, WorldSerializationPlugin, AnimationPlugin, GltfPlugin::default()));
    app.init_asset::<StandardMaterial>().init_state::<Mode>().init_resource::<Settings>().init_resource::<Library>().init_resource::<Level>().add_message::<LevelRefresh>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0))).insert_resource(BakeScene { ground: Arc::new(hill), ..default() });
    app.game_component::<Name>().game_component::<Placed>().game_component::<Transform>();
    app.add_plugins(KitPlugin::default());
    app.world_mut().spawn((EngineCamera::default(), Transform::default()));
    app.finish(); app.cleanup();
    let root = app.world().resource::<AssetServer>().load(bevy::gltf::GltfAssetLabel::Scene(0).from_asset("objects/hiker.glb"));
    let man = named(&mut app, "Man", (Walker::default(), Swing::default(), LookAt { bone: "none".into(), ..default() }), Vec3::ZERO);
    app.world_mut().spawn((ChildOf(man), bevy::world_serialization::WorldAssetRoot(root), Transform::default(), Visibility::default()));
    for _ in 0..600 { app.update(); std::thread::sleep(Duration::from_millis(5)); if !states::clips_of(app.world(), man).is_empty() && !states::bones_of(app.world(), man).is_empty() { break; } }
    let (clips, bones) = (states::clips_of(app.world(), man), states::bones_of(app.world(), man));
    println!("{clips:?} {bones:?}");
    assert!(!clips.is_empty() && !bones.is_empty());
    let mut s = states::walker();
    for (f, c) in [("Standing", 0), ("Walking", 1), ("Running", 2)] { s.set(states::SPECS, 2, f, clips.get(c).unwrap_or(&clips[0])); }
    app.world_mut().entity_mut(man).insert(states::Animator { sheet: s });
    app.run_for(0.5);
    assert_eq!(app.world().get::<states::Rig>(man).expect("the rig is made").now()[0], 2);
    let hold = |app: &mut App| { let mut out = vec![]; for e in app.world_mut().query_filtered::<Entity, With<bevy::animation::AnimationTargetId>>().iter(app.world()).collect::<Vec<_>>() { out.push(app.world().get::<Transform>(e).unwrap().rotation); } out };
    app.walk(man, Vec3::X, 0.7);
    let a = hold(&mut app);
    app.walk(man, Vec3::X, 4.0);
    let b = hold(&mut app);
    // The only clip of this model breathes, looks around and blinks.
    assert!(a.iter().zip(&b).any(|(a, b)| a.angle_between(*b) > 0.02), "the clip moves the bones");
    // Falls down as a loose body.
    app.world_mut().entity_mut(man).insert(Ragdoll { on: "fall".into(), ..default() });
    app.signal("fall");
    app.run_for(3.0);
    let far: f32 = app.world_mut().query_filtered::<&GlobalTransform, With<bevy::animation::AnimationTargetId>>().iter(app.world()).map(|t| t.translation().y).fold(0.0, f32::max);
    assert!(far < 1.0 && far > -0.2, "the highest bone lies at {far}");
}

/// Bones that no clip moves have nothing that puts them back, so bending them must not add up.
#[test]
fn bones_without_a_clip_come_to_rest_and_go_back() {
    let mut app = world();
    let man = named(&mut app, "Man", (Swing { bones: vec!["hair".into()], ..default() }, LookAt { bone: "head".into(), at: "Bird".into(), ..default() }), Vec3::ZERO);
    named(&mut app, "Bird", (), Vec3::new(3.0, 1.6, 3.0));
    let mut bones = vec![];
    let mut up = man;
    for (name, at) in [("head", Vec3::new(0.0, 1.6, 0.0)), ("hair", Vec3::new(0.0, 0.1, -0.1)), ("hair 2", Vec3::new(0.0, 0.0, -0.2)), ("hair 3", Vec3::new(0.0, 0.0, -0.2))] {
        up = app.world_mut().spawn((Name::new(name), ChildOf(up), Transform::from_translation(at))).id();
        bones.push(up);
    }
    let pose = |app: &App| bones.iter().map(|b| app.world().get::<Transform>(*b).unwrap().rotation).collect::<Vec<_>>();
    app.run_for(4.0);
    let a = pose(&app);
    app.run_for(4.0);
    let b = pose(&app);

    for (a, b) in a.iter().zip(&b) { assert!(a.angle_between(*b) < 0.02, "it is still"); }
    near(b[0].to_euler(EulerRot::YXZ).0.to_degrees(), 45.0, 3.0);
    let down = (b[1] * Vec3::NEG_Z).y;
    assert!(down < -0.001 && down > -0.3, "the hair hangs a little: {down}");
    // Follows late when the figure moves.
    app.world_mut().get_mut::<Transform>(man).unwrap().translation.x += 0.2;
    let most = (0..60).map(|_| { app.update(); let a = pose(&app)[1].angle_between(b[1]); a }).fold(0.0, f32::max);
    assert!(most > 0.3, "it swings: {most}");
    app.world_mut().resource_mut::<NextState<Mode>>().set(Mode::Edit);
    app.run_for(0.1);
    for p in pose(&app) { assert!(p.angle_between(Quat::IDENTITY) < 0.001, "back in its own pose after playing"); }
}

// ---------------------------------------------------------------- items, fights, talks

fn game() -> App {
    let mut app = world();
    app.insert_resource(Book { items: Item::ready(), recipes: vec![stillwood_kit::items::Recipe { gives: Stack::new("Sword", 1), needs: vec![Stack::new("Iron ore", 2), Stack::new("Wood", 1)], place: "Forge".into() }], quests: vec![Quest { name: "Wolves".into(), steps: vec![stillwood_kit::talk::Step { text: "Kill {killed:Wolf} of 2".into(), rule: "killed:Wolf >= 2".into() }, stillwood_kit::talk::Step { text: "Come back".into(), rule: String::new() }], reward: vec![Stack::new("coins", 30)], ..default() }], ..default() });
    app
}
fn the_player(app: &mut App, at: Vec3, carries: Vec<Stack>) -> Entity {
    app.world_mut().spawn((PlayerStart { ..default() }, Carries { items: carries }, Transform::from_translation(at).looking_to(Vec3::Z, Vec3::Y)));
    app.run_for(0.3);
    app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap()
}
/// As from a real keyboard and mouse, which the game reads at the beginning of a frame.
fn tap(app: &mut App, key: KeyCode) {
    use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput, NativeKey}};
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput { key_code: key, logical_key: Key::Unidentified(NativeKey::Unidentified), state, text: None, repeat: false, window: Entity::PLACEHOLDER });
        app.update();
    }
    app.update();
}
fn click(app: &mut App, button: MouseButton) {
    use bevy::input::{ButtonState, mouse::MouseButtonInput};
    for state in [ButtonState::Pressed, ButtonState::Released] { app.world_mut().write_message(MouseButtonInput { button, state, window: Entity::PLACEHOLDER }); app.update(); }
    app.update();
}
fn bag(app: &App, item: &str) -> u32 { stillwood_kit::items::have(app.world(), item) }

#[test]
fn things_are_found_bought_made_and_used() {
    use stillwood_kit::items;
    let mut app = game();
    let me = the_player(&mut app, Vec3::ZERO, vec![Stack::new("coins", 50), Stack::new("Iron ore", 2), Stack::new("Wood", 3)]);
    assert_eq!((bag(&app, "coins"), bag(&app, "Wood")), (50, 3));
    let potion = app.world_mut().spawn((Placed::default(), Loot { item: "Health potion".into(), count: 2, ..default() }, Transform::from_xyz(0.0, 0.2, 2.0))).id();
    app.walk(me, Vec3::Z, 0.0);
    app.world_mut().get_mut::<Transform>(me).unwrap().translation.z = 1.6;
    app.run_for(0.2);
    assert_eq!(bag(&app, "Health potion"), 2, "taken by walking over it");
    assert!(app.world().get_entity(potion).is_err());
    items::use_item(app.world_mut(), "Health potion");
    assert_eq!(bag(&app, "Health potion"), 2, "not wasted while well");
    app.world_mut().get_mut::<Health>(me).unwrap().points = 30.0;
    items::use_item(app.world_mut(), "Health potion");
    near(app.world().get::<Health>(me).unwrap().points, 70.0, 0.1);
    // A locked chest right ahead.
    let chest = app.world_mut().spawn((Placed::default(), Chest { items: vec![Stack::new("Gem", 1)], key: "Key".into(), spend_key: true, ..default() }, Transform::from_xyz(0.0, 1.5, 2.9))).id();
    app.run_for(0.1);
    tap(&mut app, KeyCode::KeyE);
    assert_eq!(bag(&app, "Gem"), 0);
    items::give(app.world_mut(), "Key", 1);
    tap(&mut app, KeyCode::KeyE);
    assert_eq!((bag(&app, "Gem"), bag(&app, "Key")), (1, 0));
    assert!(app.world().get::<Chest>(chest).unwrap().opened);
    tap(&mut app, KeyCode::KeyE);
    assert_eq!(bag(&app, "Gem"), 1, "only once");
    // Buying, selling and making through the windows' own orders.
    let shop = app.world_mut().spawn((Placed::default(), Shop { items: vec![Stack::new("Dagger", 1), Stack::new("Launcher", 1)], ..default() }, Transform::from_xyz(30.0, 0.0, 0.0))).id();
    items::open_window(app.world_mut(), items::Window::Shop(shop, false));
    items::order(app.world_mut(), "buy Dagger");
    items::order(app.world_mut(), "buy Dagger");
    items::order(app.world_mut(), "buy Launcher");
    assert_eq!((bag(&app, "Dagger"), bag(&app, "Launcher"), bag(&app, "coins")), (1, 0, 25), "one was there, the other costs too much");
    items::order(app.world_mut(), "sell Gem");
    assert_eq!(bag(&app, "coins"), 75);
    items::open_window(app.world_mut(), items::Window::Craft("Forge".into()));
    items::order(app.world_mut(), "make 0");
    items::order(app.world_mut(), "make 0");
    assert_eq!((bag(&app, "Sword"), bag(&app, "Iron ore"), bag(&app, "Wood")), (1, 0, 2));
    app.run_for(0.2);
    assert_eq!(app.world().resource::<Bag>().weapon, "Dagger", "the first weapon is in the hand");
    items::order(app.world_mut(), "use Sword");
    assert_eq!(app.world().resource::<Bag>().weapon, "Sword");
    items::order(app.world_mut(), "drop Sword");
    app.run_for(0.2);
    assert_eq!((bag(&app, "Sword"), app.world().resource::<Bag>().weapon.as_str()), (0, ""));
    assert!(app.world_mut().query::<&Loot>().iter(app.world()).any(|l| l.item == "Sword" && !l.touch));
}

#[test]
fn blows_land_in_front_and_not_through_walls() {
    let mut app = game();
    let _me = the_player(&mut app, Vec3::ZERO, vec![Stack::new("Sword", 1)]);
    let thing = |app: &mut App, x: f32, z: f32| app.world_mut().spawn((block(Vec3::new(0.5, 1.8, 0.5)), Body::default(), Health::default(), Transform::from_xyz(x, 0.9, z))).id();
    let (front, back, far) = (thing(&mut app, 0.0, 1.3), thing(&mut app, 0.0, -1.3), thing(&mut app, 0.9, 5.0));
    app.run_for(0.5);
    click(&mut app, MouseButton::Left);
    let points = |app: &App, e| app.world().get::<Health>(e).map_or(0.0, |h| h.points);
    near(points(&app, front), 100.0, 0.0);
    app.run_for(0.4);
    near(points(&app, front), 80.0, 0.1);
    near(points(&app, back) + points(&app, far), 200.0, 0.0);
    app.world_mut().spawn((block(Vec3::new(3.0, 3.0, 0.1)), Body::default(), Transform::from_xyz(0.0, 1.5, 0.8)));
    app.run_for(0.5);
    click(&mut app, MouseButton::Left);
    app.run_for(0.5);
    near(points(&app, front), 80.0, 0.1);
}

#[test]
fn guns_fire_run_empty_and_load_again() {
    let mut app = game();
    let me = the_player(&mut app, Vec3::ZERO, vec![Stack::new("Pistol", 1), Stack::new("Bullets", 9)]);
    let mark = app.world_mut().spawn((block(Vec3::new(2.0, 3.0, 0.5)), Body::default(), Health { points: 1000.0, most: 1000.0, ..default() }, Transform::from_xyz(0.0, 1.5, 15.0))).id();
    app.run_for(0.4);
    // It begins full.
    for _ in 0..7 { click(&mut app, MouseButton::Left); app.run_for(0.3); }
    app.run_for(0.3);
    near(app.world().get::<Health>(mark).unwrap().points, 1000.0 - 7.0 * 18.0, 0.1);
    assert_eq!(app.world().get::<Fighter>(me).unwrap().loaded, 0);
    click(&mut app, MouseButton::Left);
    assert!(app.world().get::<Fighter>(me).unwrap().reloading > 0.0);
    app.run_for(1.5);
    assert_eq!((app.world().get::<Fighter>(me).unwrap().loaded, bag(&app, "Bullets")), (7, 2));
}

#[test]
fn a_blast_hurts_all_around_and_a_guard_helps() {
    use stillwood_kit::combat::hurt;
    let mut app = game();
    let me = the_player(&mut app, Vec3::ZERO, vec![Stack::new("Launcher", 1), Stack::new("Rockets", 1), Stack::new("Shield", 1), Stack::new("Iron armor", 1)]);
    let post = |app: &mut App, x: f32| app.world_mut().spawn((block(Vec3::new(0.5, 1.8, 0.5)), Body::default(), Health::default(), Transform::from_xyz(x, 0.9, 12.0))).id();
    let all = [post(&mut app, 0.0), post(&mut app, 2.0), post(&mut app, 9.0)];
    app.run_for(0.4);
    click(&mut app, MouseButton::Left);
    app.run_for(1.0);
    let p: Vec<f32> = all.iter().map(|e| app.world().get::<Health>(*e).map_or(0.0, |h| h.points)).collect();
    assert!(p[0] < 40.0 && p[1] < 60.0 && p[1] > p[0] && p[2] == 100.0, "{p:?}");
    let full = app.world().get::<Health>(me).unwrap().points;
    hurt(app.world_mut(), me, 40.0, Vec3::NEG_Z, None, Vec3::ZERO);
    near(app.world().get::<Health>(me).unwrap().points, full - 20.0, 0.1);
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
    app.run_for(0.6);
    hurt(app.world_mut(), me, 40.0, Vec3::NEG_Z, None, Vec3::ZERO);
    near(app.world().get::<Health>(me).unwrap().points, full - 20.0 - 12.0, 0.1);
    hurt(app.world_mut(), me, 40.0, Vec3::Z, None, Vec3::ZERO);
    near(app.world().get::<Health>(me).unwrap().points, full - 32.0 - 20.0, 0.1);
}

#[test]
fn enemies_see_come_strike_and_fall() {
    use stillwood_kit::foe::{Fallen, Mind, Mood};
    let mut app = game();
    let me = the_player(&mut app, Vec3::ZERO, vec![Stack::new("Sword", 1)]);
    // One looks the other way behind a wall, one straight at the player.
    app.world_mut().spawn((block(Vec3::new(6.0, 3.0, 0.3)), Body::default(), Transform::from_xyz(-7.0, 1.5, 5.0)));
    let foe = |app: &mut App, name: &str, at: Vec3, yaw: f32, call: f32| app.world_mut().spawn((Placed::default(), Name::new(name.to_string()), Doll::default(), Foe { weapon: "Sword".into(), call, guard: 0.0, ..default() }, Carries { items: vec![Stack::new("coins", 5)] }, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)))).id();
    let half = std::f32::consts::PI;
    let (a, b) = (foe(&mut app, "Wolf", Vec3::new(0.0, 0.0, 9.0), half, 0.0), foe(&mut app, "Wolf 2", Vec3::new(-12.0, 0.0, 9.0), half, 0.0));
    let mood = |app: &App, e| app.world().get::<Mind>(e).unwrap().mood;
    app.run_for(0.3);
    assert_eq!(mood(&app, a), Mood::Calm, "it takes a moment to notice");
    app.run_for(1.5);
    assert_eq!((mood(&app, a), mood(&app, b)), (Mood::Fights, Mood::Calm));
    app.run_for(4.0);
    assert!(app.place(a).distance(app.place(me)) < 2.2, "it came to {}", app.place(a));
    let left = app.world().get::<Health>(me).unwrap().points;
    assert!(left < 100.0, "it strikes");
    // Struck from behind the wall, the other one wakes up as well.
    stillwood_kit::combat::hurt(app.world_mut(), b, 10.0, Vec3::Z, Some(me), Vec3::ZERO);
    app.run_for(0.2);
    assert_eq!(mood(&app, b), Mood::Fights);
    app.world_mut().resource_scope(|w, _: Mut<Book>| { w.get_mut::<Health>(me).unwrap().points = 1000.0; });
    stillwood_kit::talk::quest(app.world_mut(), "Wolves", "begin");
    for e in [a, b] { app.world_mut().get_mut::<Health>(e).unwrap().points = 0.0; }
    app.run_for(0.3);
    assert!(app.world().get::<Fallen>(a).is_some() && app.world().get::<Foe>(a).is_none());
    assert_eq!(app.world().resource::<Vars>().number("killed:Wolf"), 2.0);
    assert_eq!(app.world().resource::<Vars>().text("quest:Wolves"), "2", "the quest went on by itself");
    assert_eq!(app.world_mut().query::<&Loot>().iter(app.world()).count() + bag(&app, "coins") as usize / 5, 2);
    stillwood_kit::talk::quest(app.world_mut(), "Wolves", "done");
    assert!(bag(&app, "coins") >= 30);
    app.run_for(11.0);
    assert!(app.world().get_entity(a).is_err());
}

#[test]
fn enemies_hear_search_flee_and_friends_help() {
    use stillwood_kit::foe::{Mind, Mood};
    let mut app = game();
    let me = the_player(&mut app, Vec3::new(0.0, 0.0, -30.0), vec![]);
    let half = std::f32::consts::PI;
    let foe = app.world_mut().spawn((Placed::default(), Name::new("Guard"), Foe { search: 3.0, flee: 50.0, ..default() }, Transform::from_xyz(0.0, 0.0, 10.0))).id();
    let mood = |app: &App| app.world().get::<Mind>(foe).unwrap().mood;
    app.run_for(1.0);
    assert_eq!(mood(&app), Mood::Calm, "it looks the other way");
    app.world_mut().write_message(Noise { at: Vec3::new(5.0, 0.0, 14.0), loud: 20.0, by: None });
    app.run_for(0.2);
    assert_eq!(mood(&app), Mood::Wary);
    app.run_for(6.0);
    assert!(app.place(foe).distance(Vec3::new(5.0, 0.0, 14.0)) < 5.0, "it went to look: {}", app.place(foe));
    app.run_for(14.0);
    assert_eq!(mood(&app), Mood::Calm);
    assert!(app.place(foe).distance(Vec3::new(0.0, 0.0, 10.0)) < 1.5, "and back: {}", app.place(foe));
    stillwood_kit::combat::hurt(app.world_mut(), foe, 60.0, Vec3::Z, Some(me), Vec3::ZERO);
    let far = app.place(foe).distance(app.place(me));
    app.run_for(3.0);
    assert!(mood(&app) == Mood::Flees && app.place(foe).distance(app.place(me)) > far + 4.0, "{:?}, {} m", mood(&app), app.place(foe).distance(app.place(me)));
    // A friend sees an enemy and fights it, while the player does nothing.
    app.world_mut().get_mut::<Transform>(me).unwrap().translation = Vec3::new(15.0, 0.0, -15.0);
    let friend = app.world_mut().spawn((Placed::default(), Name::new("Friend"), Foe { friend: true, weapon: "Axe".into(), ..default() }, Transform::from_xyz(-10.0, 0.0, -20.0))).id();
    let other = app.world_mut().spawn((Placed::default(), Name::new("Thief"), Foe::default(), Transform::from_xyz(-10.0, 0.0, -12.0).with_rotation(Quat::from_rotation_y(half)))).id();
    app.run_for(9.0);
    assert!(app.world().get::<Health>(other).is_none_or(|h| h.points < 100.0) && app.world().get::<Health>(me).unwrap().points == 100.0);
    assert!(app.world().get_entity(friend).is_ok());
}

#[test]
fn a_talk_leads_to_a_quest_and_its_reward() {
    use stillwood_kit::talk::{self, Talking};
    let mut app = game();
    let q = "Herbs for the healer";
    app.world_mut().resource_mut::<Book>().quests.push(Quest { name: q.into(), steps: vec![talk::Step { text: "Find herbs".into(), rule: String::new() }], reward: vec![Stack::new("coins", 40)], ..default() });
    let _me = the_player(&mut app, Vec3::ZERO, vec![]);
    let healer = app.world_mut().spawn((Placed::default(), Name::new("Healer"), Npc::default(), Doll::default(), Talk { sheet: talk::STARTERS[3].1(), ..default() }, Transform::from_xyz(0.0, 0.0, 1.8))).id();
    app.run_for(0.3);
    let order = |app: &mut App, what: &str| stillwood_kit::screen::act(app.world_mut(), &stillwood_kit::screen::Act::Do(format!("talk {what}")), "").unwrap();
    tap(&mut app, KeyCode::KeyE);
    assert_eq!(app.world().resource::<Talking>().who, Some(healer));
    app.run_for(3.0);
    // It turned to the player.
    assert!((app.world().get::<Transform>(healer).unwrap().rotation * Vec3::Z).z < -0.95);
    order(&mut app, "0");
    app.run_for(0.1);
    assert_eq!(app.world().resource::<Vars>().text(&format!("quest:{q}")), "1");
    assert_eq!(app.world().resource::<Talking>().who, None, "nothing more to say");
    stillwood_kit::items::give(app.world_mut(), "Herb", 2);
    let words = |app: &mut App| { talk::begin(app.world_mut(), healer); app.run_for(3.0); let mut v = stillwood_kit::screen::Values::new(app.world_mut()).text("talk text").to_string(); v.truncate(12); order(app, "next"); app.run_for(0.1); v };
    assert_eq!(words(&mut app), "You have 2 o");
    stillwood_kit::items::give(app.world_mut(), "Herb", 1);
    assert_eq!(words(&mut app), "Three herbs,");
    assert_eq!((bag(&app, "Herb"), bag(&app, "coins")), (0, 40));
    assert_eq!(words(&mut app), "Thank you ag");
}

#[test]
fn rooms_and_walls_are_described_for_the_light() {
    let mut app = world_with(KitPlugin { ground: false, ..default() });
    app.world_mut().remove_resource::<BakeScene>();
    app.world_mut().spawn((Terrain::default(), Placed::default()));
    app.world_mut().spawn((House::default(), Transform::from_xyz(5.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(1.2))));
    app.world_mut().spawn((Dungeon { ceiling: true, ..default() }, Transform::from_xyz(0.0, 0.0, 60.0)));
    app.world_mut().spawn((stillwood_kit::rooms::Room { fill: 100.0, ..default() }, Transform::from_xyz(-20.0, 1.0, 0.0)));
    app.world_mut().spawn((block(Vec3::ONE), Body::loose(), Transform::from_xyz(0.0, 3.0, -9.0)));
    app.world_mut().spawn((Lamp::default(), Transform::from_xyz(5.0, 2.0, 0.0)));
    app.world_mut().spawn((Lamp { lit: false, ..default() }, Transform::from_xyz(5.0, 2.0, 0.0)));
    app.world_mut().write_message(LevelRefresh);
    app.run_for(0.2);
    let s = app.world().resource::<BakeScene>().clone();
    assert_eq!(s.rooms.len(), 1 + 2 + 1, "one by hand, two floors, a dungeon");
    assert!(s.rooms[0].fill.x > 50.0);
    assert!(s.rooms.iter().any(|r| r.holds(Vec3::new(5.0, 1.0, 0.0), 0.0)) && !s.rooms.iter().any(|r| r.holds(Vec3::new(5.0, 7.5, 0.0), 0.0)));
    let rooms = Dungeon { ceiling: true, ..default() }.plan().rooms.len();
    assert_eq!(s.lamps.len(), 1 + rooms, "the dungeon has a lamp in every room, and one is off");
    let count = s.walls.len();
    assert!(count > 200);
    assert!(!s.walls.iter().any(|t| t.at.iter().any(|p| p.distance(Vec3::new(0.0, 3.0, -9.0)) < 2.0)), "what falls is no wall");
    // The ground is the terrain's, and a new block is seen the next time.
    near((s.ground)(0.0, 0.0), 0.0, 0.05);
    app.world_mut().spawn((block(Vec3::ONE), Transform::from_xyz(0.0, 3.0, -9.0)));
    app.world_mut().write_message(LevelRefresh);
    app.run_for(0.2);
    assert_eq!(app.world().resource::<BakeScene>().walls.len(), count + 12);
}
#[test]
fn a_game_that_describes_its_scene_keeps_it() {
    let mut app = world();
    app.world_mut().spawn(House::default());
    app.world_mut().write_message(LevelRefresh);
    app.run_for(0.2);
    assert!(app.world().resource::<BakeScene>().rooms.is_empty());
}

#[test]
fn a_script_stops_at_a_box_and_goes_on() {
    use stillwood_kit::{boxes::{self, Boxes}, script::{Debug, SPECS}, sheet::Sheet};
    let mut app = world();
    let mut s = Sheet::default();
    let begin = s.add(SPECS, "Game begins", Vec2::ZERO);
    let add = |s: &mut Sheet, v: &str| s.with(SPECS, "Set number", (0.0, 0.0), &[("Number", "n"), ("Value", v)]);
    let ids = [add(&mut s, "1"), s.with(SPECS, "Wait", (0.0, 0.0), &[("Seconds", "0.5")]), add(&mut s, "10"), add(&mut s, "100")];
    for (a, b) in [(begin, ids[0]), (ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[3])] { s.join(a, 0, b, 0); }
    let e = app.world_mut().spawn(Script { sheet: s.clone() }).id();
    let n = |app: &App| app.world().resource::<Vars>().number("n");
    app.world_mut().resource_mut::<Debug>().toggle(e, ids[2]);
    app.run_for(1.0);
    assert_eq!(n(&app), 1.0, "it stands before the third");
    assert_eq!(app.world().resource::<Debug>().at, Some((e, ids[2])));
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    app.world_mut().resource_mut::<Debug>().go_on(true);
    app.run_for(0.1);
    assert_eq!((n(&app), app.world().resource::<Debug>().at), (11.0, Some((e, ids[3]))), "one box further");
    app.world_mut().resource_mut::<Debug>().go_on(false);
    app.run_for(0.1);
    assert_eq!((n(&app), app.world().resource::<Debug>().at), (111.0, None));
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());

    // The same through an own box, whose inside is not stepped through.
    app.world_mut().resource_mut::<Vars>().set("n", 0.0);
    let inner = boxes::gather(&mut s, &ids[1..3], "Later").unwrap();
    let mut all = Boxes::default();
    all.0.insert("Later".into(), inner);
    app.insert_resource(all);
    let own = s.nodes.iter().find(|n| n.kind == boxes::OWN).unwrap().id;
    let e = app.world_mut().spawn(Script { sheet: s }).id();
    app.world_mut().resource_mut::<Debug>().toggle(e, own);
    app.run_for(0.8);
    assert_eq!((n(&app), app.world().resource::<Debug>().at), (1.0, Some((e, own))));
    app.world_mut().resource_mut::<Debug>().go_on(false);
    app.run_for(0.8);
    assert_eq!(n(&app), 111.0);
}

fn hold(app: &mut App, key: KeyCode, down: bool) { let mut k = app.world_mut().resource_mut::<ButtonInput<KeyCode>>(); if down { k.press(key); } else { k.release(key); } }
fn player(app: &mut App) -> Entity { app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).unwrap() }
fn going(app: &App, e: Entity) -> Going { app.world().get::<Gait>(e).unwrap().going }

#[test]
fn ladders_lead_up_and_down() {
    let mut app = world();
    app.world_mut().spawn((block(Vec3::new(5.0, 4.0, 4.0)), Body::default(), Transform::from_xyz(0.0, 2.0, -4.5)));
    app.world_mut().spawn((Ladder::default(), Transform::from_xyz(0.0, 0.0, -2.45)));
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 0.0)));
    app.run_for(0.3);
    let p = player(&mut app);
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(2.5);
    assert!(matches!(going(&app, p), Going::Ladder(_)), "{:?} at {}", going(&app, p), app.place(p));
    app.run_for(3.2);
    near(app.place(p).y, 4.0, 0.05);
    assert_eq!(going(&app, p), Going::Foot);
    hold(&mut app, KeyCode::KeyW, false);
    hold(&mut app, KeyCode::KeyS, true);
    app.run_for(8.0);
    near(app.place(p).y, 0.0, 0.05);
    assert!(app.place(p).z > -2.0, "{}", app.place(p));
}

fn pool() -> App {
    let mut app = world();
    app.insert_resource(BakeScene { ground: Arc::new(|x, z| if x.abs() < 8.0 && z.abs() < 8.0 { -4.0 } else { 0.0 }), ..default() });
    app.world_mut().spawn((Lake { size: Vec2::splat(18.0), round: false, ..default() }, Transform::from_xyz(0.0, -0.3, 0.0)));
    app
}
#[test]
fn water_carries_swimmers_and_crates() {
    let mut app = pool();
    let light = app.world_mut().spawn((block(Vec3::ONE), Body::loose(), Transform::from_xyz(4.0, 2.0, 0.0))).id();
    let heavy = app.world_mut().spawn((block(Vec3::ONE), Body { density: 2500.0, ..Body::loose() }, Transform::from_xyz(-4.0, 2.0, 0.0))).id();
    app.world_mut().spawn((PlayerStart::default(), Skills { breath: 2.0, ..default() }, Transform::from_xyz(0.0, 0.0, 10.0)));
    app.run_for(0.3);
    let p = player(&mut app);
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(5.0);
    assert_eq!(going(&app, p), Going::Swim);
    near(app.place(p).y, -0.3 - 1.8 * 0.84, 0.1);
    // Bodies reach 0.3 of their height below the surface.
    near(app.place(light).y, -0.3 + 0.2, 0.08);
    near(app.place(heavy).y, -3.5, 0.05);
    // Down, until the air runs out.
    hold(&mut app, KeyCode::KeyW, false);
    hold(&mut app, KeyCode::KeyC, true);
    app.run_for(4.0);
    assert!(app.place(p).y < -3.5 && app.world().get::<Health>(p).unwrap().points < 95.0, "{} {:?}", app.place(p), app.world().get::<Health>(p));
    hold(&mut app, KeyCode::KeyC, false);
    hold(&mut app, KeyCode::Space, true);
    app.run_for(2.5);
    hold(&mut app, KeyCode::Space, false);
    assert!(app.world().get::<Gait>(p).unwrap().under < 0.5, "it breathes again at {}", app.place(p));
    // Over the edge onto the land.
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(9.0);
    assert_eq!(going(&app, p), Going::Foot);
    assert!(app.place(p).z < -8.0, "{}", app.place(p));
    near(app.place(p).y, 0.0, 0.05);
}

#[test]
fn hands_find_ledges_walls_and_the_air() {
    let mut app = world();
    app.world_mut().spawn((block(Vec3::new(5.0, 2.2, 4.0)), Body::default(), Transform::from_xyz(0.0, 1.1, -4.0)));
    app.world_mut().spawn((block(Vec3::new(5.0, 7.0, 4.0)), Body::default(), Transform::from_xyz(0.0, 3.5, -8.0)));
    app.world_mut().spawn((PlayerStart::default(), Skills { walls: true, ..default() }, Transform::from_xyz(0.0, 0.0, -1.0)));
    app.run_for(0.3);
    let p = player(&mut app);
    let jump = |app: &mut App| { tap(app, KeyCode::Space); };
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(0.8);
    jump(&mut app);
    app.run_for(1.4);
    near(app.place(p).y, 2.2, 0.05);
    app.run_for(2.0);
    jump(&mut app);
    app.run_for(0.6);
    assert!(matches!(going(&app, p), Going::Wall(_)), "{:?} at {}", going(&app, p), app.place(p));
    app.run_for(3.6);
    near(app.place(p).y, 7.0, 0.05);
    // Off the far side, and down slowly.
    app.run_for(1.2);
    jump(&mut app);
    app.run_for(0.2);
    assert_eq!(going(&app, p), Going::Glide, "at {}", app.place(p));
    let high = app.place(p);
    app.run_for(1.5);
    let now = app.place(p);
    assert!(high.y - now.y < 3.5 && (high.z - now.z) > 5.0, "{high} {now}");
    // Rising air carries upward.
    app.world_mut().spawn((Updraft { size: Vec3::new(60.0, 40.0, 60.0), speed: 5.0 }, Transform::from_xyz(0.0, 0.0, -30.0)));
    app.run_for(1.5);
    assert!(app.place(p).y > now.y + 2.0, "{} {now}", app.place(p));
}

#[test]
fn rising_air_lifts_from_flat_ground() {
    let mut app = world();
    app.world_mut().spawn((Updraft::default(), Transform::default()));
    app.world_mut().spawn((PlayerStart::default(), Skills::default(), Transform::default()));
    app.run_for(1.0);
    let jump = |app: &mut App| { tap(app, KeyCode::Space); };
    let p = player(&mut app);
    jump(&mut app);
    app.run_for(0.35);
    jump(&mut app);
    app.run_for(2.0);
    assert!(app.place(p).y > 4.0, "{:?} at {}", going(&app, p), app.place(p));
}

#[test]
fn cars_boats_and_horses_are_ridden() {
    let mut app = world();
    let car = app.world_mut().spawn((Vehicle::car(), Transform::from_xyz(0.0, 0.3, -2.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)))).id();
    app.world_mut().spawn((PlayerStart::default(), Transform::default()));
    app.run_for(1.0);
    let p = player(&mut app);
    near(app.place(car).y, 0.0, 0.08);
    let parked = app.place(car);
    app.run_for(2.0);
    assert!(app.place(car).distance(parked) < 0.02, "it stays where it was parked, at {parked} and not {}", app.place(car));
    app.world_mut().write_message(stillwood_kit::player::Used { what: car, by: p });
    app.run_for(0.2);
    assert_eq!(going(&app, p), Going::Ride(car));
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(1.6);
    let at = app.place(car);
    assert!(at.x > 4.0 && at.z.abs() < 3.0, "{at}");
    assert!(app.place(p).distance(at) < 1.5);
    hold(&mut app, KeyCode::KeyW, false);
    hold(&mut app, KeyCode::KeyS, true);
    app.run_for(1.0);
    hold(&mut app, KeyCode::KeyS, false);
    app.run_for(1.5);
    let up = app.world().get::<Transform>(car).unwrap().up();
    assert!(up.y > 0.98, "it stands on its wheels: {up:?}");
    tap(&mut app, KeyCode::KeyE);
    app.run_for(0.3);
    assert_eq!(going(&app, p), Going::Foot);
    near(app.place(p).y, 0.0, 0.05);

    let mut app = world();
    let horse = app.world_mut().spawn((Vehicle::horse(), Transform::from_xyz(0.0, 0.0, -2.0))).id();
    app.world_mut().spawn((PlayerStart::default(), Transform::default()));
    app.run_for(0.5);
    let p = player(&mut app);
    app.world_mut().write_message(stillwood_kit::player::Used { what: horse, by: p });
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(4.0);
    assert!(app.place(horse).z < -6.0, "it turned to where the rider looks: {}", app.place(horse));
    near(app.place(p).y, 1.52 - 1.8 * 0.53, 0.1);

    let mut app = pool();
    let boat = app.world_mut().spawn((Vehicle::boat(), Transform::from_xyz(0.0, 0.0, 5.0).with_rotation(Quat::from_rotation_y(std::f32::consts::PI)))).id();
    app.world_mut().spawn((PlayerStart::default(), Transform::from_xyz(0.0, 0.0, 10.0)));
    app.run_for(2.0);
    let p = player(&mut app);
    near(app.place(boat).y, -0.3, 0.12);
    app.world_mut().write_message(stillwood_kit::player::Used { what: boat, by: p });
    hold(&mut app, KeyCode::KeyW, true);
    app.run_for(3.0);
    assert!(app.place(boat).z < 0.0, "{}", app.place(boat));
}

#[test]
fn weather_changes_at_a_signal() {
    use stillwood::{haze::Air, weather::Weather as Sky};
    let mut app = world();
    app.insert_resource(Air { density: 0.001, falloff: 0.1, color: Vec3::ONE, glow: 0.5, sky: Vec3::ONE, reach: 100.0 });
    app.world_mut().spawn(Weather { clouds: 0.1, ..default() });
    app.world_mut().spawn(Weather { lit: false, on: "storm".into(), seconds: 1.0, rain: 1.0, storm: 1.0, clouds: 1.0, fog: 0.5, ..default() });
    app.run_for(1.0);
    assert!(app.world().resource::<Sky>().wet == 0.0 && (app.world().resource::<Sky>().clouds - 0.1).abs() < 0.01);
    app.signal("storm");
    app.run_for(20.0);
    let sky = app.world().resource::<Sky>().clone();
    assert!(sky.clouds > 0.99 && (0.6..0.95).contains(&sky.wet), "{sky:?}");
    assert!(app.world().resource::<Air>().density > 0.01);
    let falling = app.world_mut().query::<&Emitter>().iter(app.world()).count();
    assert_eq!(falling, 1);
    // Editing again finds everything as it was.
    app.world_mut().resource_mut::<NextState<Mode>>().set(Mode::Edit);
    app.run_for(4.0);
    assert_eq!(app.world().resource::<Sky>().wet, 0.0);
    near(app.world().resource::<Air>().density, 0.001, 1e-5);
}

#[test]
fn music_follows_danger_and_walls_dull_sounds() {
    use stillwood_kit::sound::Playing;
    let mut app = world();
    app.world_mut().spawn(Music { fade: 0.2, ..default() });
    app.world_mut().spawn((PlayerStart::default(), Transform::default()));
    app.world_mut().spawn((Sound { file: "~Machine".into(), looped: true, ..default() }, Transform::from_xyz(0.0, 1.0, -8.0)));
    app.run_for(1.0);
    let hum = app.world_mut().query::<(&Playing, Entity)>().iter(app.world()).find(|p| p.0.range > 0.0).unwrap().1;
    near(app.world().get::<Playing>(hum).unwrap().open(), 1.0, 0.02);
    app.world_mut().spawn((block(Vec3::new(20.0, 6.0, 0.3)), Body::default(), Transform::from_xyz(0.0, 3.0, -4.0)));
    app.run_for(1.5);
    near(app.world().get::<Playing>(hum).unwrap().open(), 0.22, 0.03);
    let loud = |app: &mut App| { let mut v: Vec<f32> = app.world_mut().query::<&Playing>().iter(app.world()).filter(|p| p.range <= 0.0).map(|p| p.volume).collect(); v.sort_by(f32::total_cmp); v };
    assert_eq!(loud(&mut app), [0.0, 0.6]);
    let p = player(&mut app);
    app.world_mut().get_mut::<Health>(p).unwrap().most = 1e6;
    app.world_mut().get_mut::<Health>(p).unwrap().points = 1e6;
    app.world_mut().spawn((Foe { sight: 30.0, ..default() }, Transform::from_xyz(0.5, 0.0, -3.0)));
    app.run_for(3.0);
    assert_eq!(app.world().resource::<Danger>().0, 1.0);
}

#[test]
fn the_world_goes_on_in_other_levels() {
    let folder = std::env::temp_dir().join(format!("stillwood-regions-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("levels")).unwrap();
    let kit = || KitPlugin { levels: folder.join("levels"), saves: Some(folder.join("saves")), ..default() };
    // The other level: ground at 2 m, a loose crate, a door, its own player start.
    let mut other = world_with(kit());
    let ground = Terrain { size: 64.0, cells: 16, ..default() };
    let w = other.world_mut();
    let list = [
        w.spawn((Placed::default(), Name::new("Ground"), Transform::from_xyz(0.0, 2.0, 0.0), ground.clone())).id(),
        w.spawn((Placed::default(), Name::new("Crate"), Transform::from_xyz(3.0, 2.5, 0.0), block(Vec3::ONE), Body::loose())).id(),
        w.spawn((Placed::default(), Name::new("Door"), Transform::from_xyz(-3.0, 3.0, 0.0), block(Vec3::ONE), Body::default(), Mover { on: "open".into(), offset: Vec3::Y * 2.0, seconds: 0.5, ..default() })).id(),
        w.spawn((Placed::default(), PlayerStart::default(), Transform::default())).id(),
    ];
    std::fs::write(folder.join("levels/part.ron"), level::some_to_text(w, &list, Vec3::ZERO)).unwrap();

    let mut app = world_with(kit());
    app.world_mut().spawn((Placed::default(), Name::new("Ground"), Transform::default(), ground));
    app.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::default()));
    let region = app.world_mut().spawn((Placed::default(), Region { level: "part".into(), size: Vec2::splat(64.0), near: 20.0, far: true }, Transform::from_xyz(64.0, 0.0, 0.0))).id();
    let find = |app: &mut App, name: &str| app.world_mut().query::<(Entity, &Name, &level::Piece)>().iter(app.world()).find(|n| n.1.as_str() == name && n.2.of == region).map(|n| n.0);
    let come = |app: &mut App, x: f32| { let e = player(app); app.world_mut().get_mut::<Transform>(e).unwrap().translation = Vec3::new(x, 2.2, 0.0); };
    app.run_for(0.3);
    assert_eq!(find(&mut app, "Crate"), None);
    // Straight into it: the ground is there at once.
    come(&mut app, 50.0);
    app.run_for(1.0);
    let me = player(&mut app);
    near(app.place(me).y, 2.0, 0.1);
    let crate_ = find(&mut app, "Crate").expect("the crate came");
    near(app.place(crate_).x, 67.0, 0.05);
    assert_eq!(app.world_mut().query::<&PlayerStart>().iter(app.world()).count(), 1);
    // What happens there stays so, also in a saved game.
    app.world_mut().get_mut::<Position>(crate_).unwrap().0.x = 72.0;
    app.world_mut().get_mut::<Transform>(crate_).unwrap().translation.x = 72.0;
    app.signal("open");
    app.run_for(1.5);
    let door = find(&mut app, "Door").unwrap();
    near(app.place(door).y, 5.0, 0.05);
    save_game(app.world_mut(), "there").unwrap();
    come(&mut app, -15.0);
    app.run_for(0.5);
    assert_eq!(find(&mut app, "Crate"), None);
    come(&mut app, 25.0);
    for _ in 0..200 { std::thread::sleep(Duration::from_millis(2)); app.update(); if find(&mut app, "Door").is_some() { break; } }
    app.run_for(0.5);
    let (c, d) = (find(&mut app, "Crate").unwrap(), find(&mut app, "Door").unwrap());
    near(app.place(c).x, 72.0, 0.1);
    near(app.place(d).y, 5.0, 0.05);
    // Nothing of it is written into this level.
    assert!(!level::to_text(app.world_mut()).contains("Crate"));

    let mut again = world_with(kit());
    again.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::default()));
    again.run_for(0.2);
    load_game(again.world_mut(), "there").unwrap();
    again.run_for(0.5);
    let c = again.world_mut().query::<(&Transform, &Name)>().iter(again.world()).find(|n| n.1.as_str() == "Crate").expect("the crate is there again").0.translation;
    near(c.x, 72.0, 0.1);
    let me = player(&mut again);
    near(again.place(me).y, 2.0, 0.1);

    // A whole level stays as it was left, if the book says so.
    for as_left in [false, true] {
        let mut app = world_with(kit());
        app.world_mut().resource_mut::<Book>().as_left = as_left;
        let crate_at = |app: &mut App| app.world_mut().query::<(&Transform, &Name)>().iter(app.world()).find(|n| n.1.as_str() == "Crate").unwrap().0.translation.x;
        stillwood_kit::save::go_to(app.world_mut(), "part").unwrap();
        app.run_for(0.2);
        let e = app.world_mut().query::<(Entity, &Name)>().iter(app.world()).find(|n| n.1.as_str() == "Crate").unwrap().0;
        app.world_mut().get_mut::<Position>(e).unwrap().0.x = 8.0;
        app.world_mut().get_mut::<Transform>(e).unwrap().translation.x = 8.0;
        app.run_for(0.2);
        std::fs::write(folder.join("levels/inside.ron"), "(resources: {}, entities: {})").unwrap();
        stillwood_kit::save::go_to(app.world_mut(), "inside").unwrap();
        app.run_for(0.2);
        stillwood_kit::save::go_to(app.world_mut(), "part").unwrap();
        app.run_for(0.2);
        near(crate_at(&mut app), if as_left { 8.0 } else { 3.0 }, 0.1);
        // Going to where one is begins anew.
        stillwood_kit::save::go_to(app.world_mut(), "part").unwrap();
        near(crate_at(&mut app), 3.0, 0.1);
    }

    // Ground that goes on from here.
    app.world_mut().spawn((Placed::default(), Name::new("Day"), Sun::default(), Transform::from_xyz(0.0, 9.0, 0.0)));
    let start = app.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::from_xyz(5.0, 0.0, 2.0))).id();
    let new = stillwood_kit::region::make_beside(app.world_mut(), region, IVec2::new(0, 1)).unwrap();
    let text = std::fs::read_to_string(folder.join(format!("levels/{new}.ron"))).unwrap();
    assert!(text.contains("\"Day\"") && text.matches("PlayerStart\"").count() == 1, "it can be worked on alone");
    near(app.place(start).x, 5.0, 0.0);
    assert!(folder.join(format!("levels/{new}.ron")).exists());
    near(app.place(region).z, 64.0, 0.01);
    app.run_for(0.2);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn nobody_stumbles_where_two_grounds_meet() {
    let mut app = world_with(KitPlugin { ground: false, ..default() });
    let flat = Terrain { size: 32.0, cells: 32, ..default() };
    for x in [0.0, 32.0] { app.world_mut().spawn((Placed::default(), flat.clone(), Transform::from_xyz(x, 0.0, 0.0))); }
    let e = app.world_mut().spawn((Walker::default(), Transform::from_xyz(12.0, 0.1, 0.3))).id();
    app.run_for(0.5);
    app.walk(e, Vec3::X, 5.0);
    assert!(app.place(e).x > 18.0, "{}", app.place(e));
    near(app.place(e).y, 0.0, 0.05);
    app.walk(e, Vec3::NEG_X, 5.0);
    assert!(app.place(e).x < 14.0, "{}", app.place(e));
}

#[test]
fn faces_show_what_is_felt() {
    use bevy::mesh::morph::MorphWeights;
    use stillwood_kit::{doll::Speaking, face::Shows};
    let mut app = world();
    // A model as a phone would name its face.
    let mut mesh = Cuboid::default().mesh().build();
    mesh.set_morph_target_names(["mouthSmileLeft", "eyeBlinkLeft", "jawOpen", "tail"].map(String::from).to_vec());
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let e = app.world_mut().spawn((Placed::default(), Face { feeling: Feeling::Happy, ..default() })).id();
    let part = app.world_mut().spawn((ChildOf(e), Transform::default(), MorphWeights::new(vec![0.0, 0.0, 0.0, 0.3], Some(mesh)).unwrap())).id();
    app.run_for(1.5);
    let w = |app: &App| app.world().get::<MorphWeights>(part).unwrap().weights().to_vec();
    assert!(w(&app)[0] > 0.9 && w(&app)[3] == 0.3, "{:?}", w(&app));
    let (mut shut, mut open) = (0.0f32, 0.0f32);
    app.world_mut().entity_mut(e).insert(Speaking);
    for _ in 0..500 { app.update(); shut = shut.max(w(&app)[1]); open = open.max(w(&app)[2]); }
    assert!(shut > 0.8 && open > 0.4, "blinks {shut}, speaks {open}");
    app.world_mut().entity_mut(e).remove::<Speaking>().insert(Shows { feeling: Feeling::Sad, left: 1.0 });
    app.run_for(0.8);
    assert!(w(&app)[0] < 0.1);
    app.run_for(1.5);
    assert!(w(&app)[0] > 0.9);
    // Built people have a face by themselves.
    app.world_mut().spawn((Placed::default(), Doll::default(), Transform::from_xyz(3.0, 0.0, 0.0)));
    app.run_for(0.5);
}

#[test]
fn a_game_speaks_another_language() {
    use stillwood_kit::language::{Language, Languages};
    let mut app = world();
    app.world_mut().spawn((Placed::default(), PlayerStart::default(), Transform::default()));
    app.update();
    app.world_mut().resource_mut::<Languages>().list.push(Language { name: "Deutsch".into(), words: [("Good day".to_string(), "Guten Tag".to_string())].into(), ..default() });
    let words = app.world_mut().spawn(Text::new("Good day")).id();
    let seen = |app: &App| app.world().get::<Text>(words).unwrap().0.clone();
    app.run_for(0.1);
    assert_eq!(seen(&app), "Good day");
    app.signal("language:next");
    app.run_for(0.1);
    // After a picture it is what was drawn.
    assert_eq!(seen(&app), "Guten Tag");
    // Who compares or changes words sees their own, and nothing is laid out again without need.
    app.world_mut().get_mut::<Text>(words).unwrap().0 = "Bag".into();
    app.run_for(0.1);
    assert_eq!(seen(&app), "Tasche");
    app.signal("language:next");
    app.run_for(0.1);
    assert_eq!(seen(&app), "Bag");
}
