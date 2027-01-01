//! A small adventure to play and to take apart: people to talk to, quests, a shop, a workbench, enemies and treasure.
use bevy::prelude::*;
use stillwood::{graph::Looks, prelude::*};
use stillwood_kit::{doll::Top, items::{Book, Item, Recipe, Stack}, prelude::*, sheet::Sheet, talk::{self, Quest, Step}, terrain::{Brush, Field}};

const HERBS: &str = "Herbs for the healer";
const POND: Vec2 = Vec2::new(-25.0, -13.0);
const CAMP: &str = "The camp behind the hill";

fn book(world: &mut World) {
    let mut b = world.resource::<Book>().clone();
    b.add_ready(&Item::ready().into_iter().map(|i| i.name).collect::<Vec<_>>());
    if b.quest(HERBS).is_none() { b.quests.push(Quest::herbs()); }
    if b.quest(CAMP).is_none() {
        b.quests.push(Quest { name: CAMP.into(), about: "Bandits have settled in the old ruin, and a giant leads them.".into(), steps: vec![
            Step { text: "Defeat the giant in the ruin".into(), rule: "killed:Giant >= 1".into() }, Step { text: "Bring the news to the trader".into(), rule: String::new() },
        ], reward: vec![Stack::new("coins", 80), Stack::new("Iron armor", 1)], signal: "peace".into() });
    }
    if b.recipes.is_empty() {
        let r = |gives: Stack, needs: &[(&str, u32)], place: &str| Recipe { gives, needs: needs.iter().map(|n| Stack::new(n.0, n.1)).collect(), place: place.into() };
        b.recipes = vec![r(Stack::new("Axe", 1), &[("Iron ore", 2), ("Wood", 1)], "Forge"), r(Stack::new("Arrows", 10), &[("Wood", 1)], "Forge"), r(Stack::new("Health potion", 1), &[("Herb", 2)], "")];
    }
    world.insert_resource(b);
}

/// What the trader says: goods, and the quest about the camp.
fn trader() -> Sheet {
    let (s, sp) = (&mut Sheet::default(), talk::SPECS);
    let done = s.with(sp, "Begin", (0.0, -420.0), &[("If", &format!("quest:{CAMP} = done"))]);
    let friend = s.with(sp, "Says", (250.0, -420.0), &[("Text", "My friend! For you the best goods of the valley."), ("Feels", "happy")]);
    let news = s.with(sp, "Begin", (0.0, -240.0), &[("If", &format!("quest:{CAMP} = 2"))]);
    let thanks = s.with(sp, "Says", (250.0, -240.0), &[("Text", "The giant is gone? Then the road is free again. Take this, you have earned it."), ("Feels", "surprised")]);
    let finish = s.with(sp, "Quest", (500.0, -240.0), &[("Quest", CAMP), ("Do", "done")]);
    let begin = s.with(sp, "Begin", (0.0, 0.0), &[]);
    let hello = s.with(sp, "Says", (250.0, 0.0), &[("Text", "Welcome! Potions, arrows, a good blade. And bad news, if you like.")]);
    let ask = s.with(sp, "Answers", (500.0, 0.0), &[("First", "Show me your goods"), ("Second", "What bad news?"), ("Third", "Goodbye"), ("Second if", &format!("!quest:{CAMP}"))]);
    let shop = s.with(sp, "Open shop", (750.0, -60.0), &[]);
    let tell = s.with(sp, "Says", (750.0, 60.0), &[("Text", "Bandits sit in the ruin to the north. Their leader is a giant. Nobody trades here while he lives."), ("Feels", "sad")]);
    let offer = s.with(sp, "Answers", (1000.0, 60.0), &[("First", "I will see to it"), ("Second", "That is not for me")]);
    let start = s.with(sp, "Quest", (1250.0, 20.0), &[("Quest", CAMP)]);
    let luck = s.with(sp, "Says", (1500.0, 20.0), &[("Text", "Take a shield along. They have an archer."), ("Feels", "afraid")]);
    for (a, out, b) in [(done, 0, friend), (friend, 0, shop), (news, 0, thanks), (thanks, 0, finish), (begin, 0, hello), (hello, 0, ask), (ask, 0, shop), (ask, 1, tell), (tell, 0, offer), (offer, 0, start), (start, 0, luck)] { s.join(a, out, b, 0); }
    s.clone()
}

pub fn begin(world: &mut World) -> Result<(), String> {
    book(world);
    let templates = world.resource::<Templates>().0.clone();
    let made = |name: &str| templates.iter().find(|t| t.0 == name).expect("a ready thing").1;
    // Land first, as everything else stands on it.
    let mut land = Terrain::valley();
    land.plan.clearing = 30.0;
    let mut f = Field::read(&land);
    f.generate(&land.plan);
    for (from, to) in [(Vec2::new(0.0, -16.0), Vec2::new(0.0, 4.0)), (Vec2::new(0.0, 4.0), Vec2::new(-3.0, 27.0))] { for i in 0..=40 { f.stroke(Brush::Paint(0), from.lerp(to, i as f32 / 40.0), 1.6, 0.35); } }
    for _ in 0..6 { f.stroke(Brush::Paint(0), Vec2::new(-3.0, 27.0), 7.0, 0.4); }
    // A pond west of the village.
    let (pond, water) = (Transform::from_xyz(POND.x, f.height(POND.x, POND.y) - 0.25, POND.y), Lake { size: Vec2::new(16.0, 13.0), depth: 3.5, ..default() });
    stillwood_kit::lake::dig(&mut f, Vec3::ZERO, &water, &pond);
    f.write(&mut land);
    let mut ground = world.spawn((Placed::default(), Name::new("Ground"), land));
    if ground.world().resource::<Looks>().0.contains_key("Painted ground") { ground.insert(Look { material: "Painted ground".into() }); }
    let sun = Sun { direction: Vec3::new(-0.6, 0.55, -0.55).normalize(), ..default() };
    world.spawn((Placed::default(), Name::new("Sun"), sun.pose(), sun));
    let mut lake = world.spawn((Placed::default(), Name::new("Pond"), pond, water));
    if lake.world().resource::<Looks>().0.contains_key("Water") { lake.insert(Look { material: "Water".into() }); }
    world.spawn((Placed::default(), Name::new("Boat"), pond.with_rotation(Quat::from_rotation_y(0.7)), stillwood_kit::vehicle::Vehicle::boat(), Usable { prompt: "Get in".into(), ..default() }));
    let put = |world: &mut World, name: &str, at: (f32, f32, f32), turn: f32, fill: &dyn Fn(&mut EntityWorldMut)| {
        let place = Transform::from_xyz(at.0, f.height(at.0, at.2) + at.1, at.2).with_rotation(Quat::from_rotation_y(turn.to_radians()));
        let mut e = world.spawn((Placed::default(), Name::new(name.to_string()), place));
        fill(&mut e);
        e.id()
    };
    let block = |shape: Shape, size: Vec3, color: Color| move |e: &mut EntityWorldMut| { e.insert((Block { shape, size, color, ..default() }, Body::default())); };
    let (wood, stone) = (Color::srgb(0.4, 0.27, 0.16), Color::srgb(0.5, 0.49, 0.46));

    put(world, "Player start", (0.0, 0.0, -16.0), 180.0, &|e| { e.insert((PlayerStart { view: View::Third, reach: 2.6, ..default() }, Doll { top: Top::Short, coat: false, shirt: Color::srgb(0.24, 0.36, 0.3), ..default() }, Carries { items: vec![Stack::new("Dagger", 1), Stack::new("Apple", 3), Stack::new("coins", 15)] }, Skills::default())); });
    put(world, "Music", (0.0, 3.0, -17.0), 0.0, &|e| { e.insert(Music { calm: "~Calm music".into(), danger: "~Danger music".into(), volume: 0.4, ..default() }); });
    put(world, "Weather", (1.5, 3.0, -17.0), 0.0, &|e| { e.insert(Weather { clouds: 0.35, wind: 3.0, lit: true, ..default() }); });
    put(world, "Welcome", (0.0, 1.0, -15.0), 0.0, &|e| { e.insert((Zone { size: Vec3::new(5.0, 3.0, 5.0), enter: "welcome".into(), once: true, ..default() }, Say { on: "welcome".into(), text: "Left mouse: strike.  Right mouse: guard.  E: talk and take.  I: bag.  J: quests".into(), seconds: 9.0, ..default() })); });

    // The village.
    put(world, "House", (-10.0, 0.0, -4.0), 90.0, &|e| { e.insert((House::default(), Body::default())); });
    put(world, "Hut", (10.5, 0.0, -7.0), -90.0, &|e| { e.insert((House { size: Vec2::new(6.0, 5.0), floors: 1, wall: Color::srgb(0.66, 0.57, 0.44), tiles: Color::srgb(0.34, 0.3, 0.2), ..default() }, Body::default())); });
    put(world, "Healer", (4.2, 0.0, -5.0), -120.0, &|e| { made("Healer with a quest")(e); });
    put(world, "Trader", (-3.9, 0.0, 0.6), 90.0, &|e| { made("Trader")(e); e.insert((Shop { title: "Trader".into(), items: vec![Stack::new("Health potion", 6), Stack::new("Arrows", 0), Stack::new("Bow", 1), Stack::new("Shield", 1), Stack::new("Leather armor", 1), Stack::new("Spear", 1)], ..default() }, Talk { sheet: trader(), ..default() })); });
    put(world, "Counter", (-3.0, 0.5, 0.6), 90.0, &block(Shape::Box, Vec3::new(3.0, 1.0, 0.7), wood));
    for (i, z) in [-0.9, 2.1].into_iter().enumerate() { put(world, &format!("Post {}", i + 1), (-3.0, 1.3, z), 0.0, &block(Shape::Box, Vec3::new(0.12, 2.6, 0.12), wood)); }
    put(world, "Awning", (-3.7, 2.65, 0.6), 0.0, &block(Shape::Box, Vec3::new(2.4, 0.08, 3.6), Color::srgb(0.62, 0.18, 0.14)));
    put(world, "Goods", (-3.0, 1.18, 1.4), 20.0, &block(Shape::Box, Vec3::new(0.5, 0.35, 0.4), Color::srgb(0.6, 0.45, 0.26)));
    put(world, "Workbench", (6.4, 0.45, -11.5), 200.0, &|e| made("Workbench")(e));
    put(world, "Villager", (3.0, 0.0, -11.0), 60.0, &|e| { made("Someone to talk to")(e); e.insert(Npc { patrol: vec!["Villager's way 1".into(), "Villager's way 2".into()], wait: 5.0, ..default() }); });
    for (i, at) in [(3.0, 0.1, -11.0), (-2.5, 0.1, -7.5)].into_iter().enumerate() { put(world, &format!("Villager's way {}", i + 1), at, 0.0, &|_| {}); }
    put(world, "Horse", (-7.0, 0.0, -13.5), 70.0, &|e| made("Horse")(e));
    put(world, "Sword to take", (2.2, 0.62, -13.2), 0.0, &|e| { e.insert(Loot { item: "Sword".into(), touch: false, float: false, ..default() }); });
    put(world, "Stump", (2.2, 0.3, -13.2), 0.0, &block(Shape::Cylinder, Vec3::new(0.8, 0.6, 0.8), wood));
    put(world, "Fire", (0.6, 0.0, 1.6), 0.0, &|e| made("Fire")(e));
    for (i, a) in (0..7).map(|i| (i, i as f32 * std::f32::consts::TAU / 7.0)) { put(world, &format!("Stone {}", i + 1), (0.6 + a.cos() * 0.6, 0.08, 1.6 + a.sin() * 0.6), a.to_degrees() * 3.0, &block(Shape::Ball, Vec3::new(0.34, 0.26, 0.3), stone)); }

    // The dark wood in the east, with herbs and those who guard them.
    for (i, at) in [(20.0, 0.05, -3.0), (24.0, 0.05, 3.5), (18.5, 0.05, 7.0)].into_iter().enumerate() { put(world, &format!("Herb {}", i + 1), at, i as f32 * 70.0, &|e| { e.insert(Loot { item: "Herb".into(), touch: false, float: false, ..default() }); }); }
    for (i, at) in [(21.5, 0.0, 2.0), (22.5, 0.0, 6.5)].into_iter().enumerate() { put(world, &format!("Skeleton {}", i + 1), at, 250.0, &|e| { made("Skeleton")(e); e.insert(Foe { weapon: "Axe".into(), strength: 0.4, call: 0.0, sight: 10.0, leash: 18.0, ..default() }); }); }
    for (i, at) in [(16.5, 0.1, 10.5), (25.5, 0.1, -1.0), (-17.0, 0.1, 8.0)].into_iter().enumerate() { put(world, &format!("Iron ore {}", i + 1), at, i as f32 * 40.0, &|e| { e.insert(Loot { item: "Iron ore".into(), float: false, ..default() }); }); }
    for (i, at) in [(14.0, 0.1, -1.5), (-15.0, 0.1, 3.0)].into_iter().enumerate() { put(world, &format!("Wood {}", i + 1), at, i as f32 * 65.0, &|e| { e.insert(Loot { item: "Wood".into(), float: false, ..default() }); }); }
    let way = |x: f32, z: f32| (x.abs() < 14.0 && z < 3.0) || (x + 3.0).abs() < 9.5 && z < 37.0 || (Vec2::new(x, z) - Vec2::new(21.5, 3.0)).length() < 4.0 || (Vec2::new(x, z) - POND).length() < 12.5;
    let mut n = 0;
    for i in -7i32..=7 { for j in -6i32..=8 {
        let r = |k| stillwood_kit::sheet::chance((i + 50) as u32, (j + 50) as u32, k);
        let (x, z) = (i as f32 * 4.6 + (r(1) - 0.5) * 3.6, j as f32 * 4.6 + (r(2) - 0.5) * 3.6);
        if way(x, z) || r(3) < 0.3 { continue; }
        n += 1;
        let (tall, green) = (4.0 + r(4) * 3.0, Color::srgb(0.13 + r(5) * 0.07, 0.27 + r(6) * 0.1, 0.12));
        put(world, &format!("Trunk {n}"), (x, tall * 0.18, z), 0.0, &block(Shape::Cylinder, Vec3::new(0.34, tall * 0.4, 0.34), wood));
        for (k, (up, wide, high)) in [(0.45, 0.62, 0.5), (0.72, 0.46, 0.42)].into_iter().enumerate() { put(world, &format!("Tree {n} {}", k + 1), (x, tall * up, z), r(7) * 360.0, &|e| { e.insert(Block { shape: Shape::Cone, size: Vec3::new(tall * wide, tall * high, tall * wide), color: green, ..default() }); }); }
    } }

    // The ruin in the north.
    for (i, (x, z, w, h, turn)) in [(-9.0, 24.0, 7.0, 2.6, 90.0), (-9.0, 31.5, 5.0, 1.5, 90.0), (3.0, 25.0, 6.0, 2.0, 90.0), (3.0, 32.0, 6.0, 3.0, 90.0), (-6.5, 35.0, 5.0, 2.8, 0.0), (0.3, 35.0, 5.4, 1.9, 0.0), (-7.2, 20.5, 3.6, 1.3, 0.0), (1.4, 21.5, 3.2, 1.8, 0.0)].into_iter().enumerate() { put(world, &format!("Ruin {}", i + 1), (x, h * 0.5 - 0.15, z), turn, &block(Shape::Box, Vec3::new(w, h, 0.6), stone)); }
    put(world, "Camp fire", (-3.0, 0.0, 27.0), 0.0, &|e| made("Fire")(e));
    put(world, "Bandit 1", (-5.5, 0.0, 22.5), 180.0, &|e| made("Swordsman")(e));
    put(world, "Bandit 2", (-0.8, 0.0, 25.8), 200.0, &|e| made("Swordsman")(e));
    put(world, "Archer", (0.6, 0.0, 30.5), 180.0, &|e| made("Archer")(e));
    put(world, "Giant", (-3.6, 0.0, 31.0), 180.0, &|e| { made("Brute")(e); e.insert(Carries { items: vec![Stack::new("coins", 25), Stack::new("Key", 1)] }); });
    put(world, "Treasure", (-3.0, 0.27, 33.6), 0.0, &|e| { made("Chest")(e); e.insert(Chest { items: vec![Stack::new("coins", 60), Stack::new("Magic staff", 1), Stack::new("Gem", 2)], key: "Key".into(), spend_key: true, ..default() }); });
    put(world, "Peace", (0.0, 3.0, -2.0), 0.0, &|e| { e.insert(Say { on: "peace".into(), text: "The valley is safe. This is the end of the small adventure, and the beginning of your own".into(), seconds: 10.0, ..default() }); });
    // The list is easier to read in folders, and a tree is moved as one.
    let all: Vec<(Entity, String)> = world.query_filtered::<(Entity, &Name), With<Placed>>().iter(world).map(|(e, n)| (e, n.to_string())).collect();
    for (e, n) in all {
        let first = n.split(' ').next().unwrap_or("");
        let (path, together) = match first {
            "Tree" | "Trunk" => (format!("Wood/Tree {}", n.split(' ').nth(1).unwrap_or("")), true),
            "Herb" | "Iron" | "Wood" => ("Things to find".into(), false),
            "Skeleton" => ("Enemies".into(), false),
            "Ruin" | "Treasure" => ("Ruin".into(), false),
            "Bandit" | "Archer" | "Giant" => ("Enemies".into(), false),
            "Counter" | "Goods" | "Post" | "Awning" => ("Village/Market stall".into(), true),
            "House" | "Hut" | "Trader" | "Healer" | "Villager" | "Workbench" => ("Village".into(), false),
            "Pond" | "Boat" | "Horse" => ("To ride".into(), false),
            _ => continue,
        };
        world.entity_mut(e).insert(stillwood::level::Folder { path, together });
    }
    world.write_message(LevelRefresh);
    Ok(())
}
