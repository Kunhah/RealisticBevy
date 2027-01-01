//! The panels around the view.
use crate::{Command, Editor, LevelKind, assets::{self, Naming}, book, bring, canvas, desk, flat, folders, history::History, keep, line, screens, shape, speed::{self, Speed}, stage::{self, Thing}, viewport::SIGNS, widgets};
use bevy::{
    camera::primitives::Aabb,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    ecs::reflect::ReflectComponent,
    gizmos::transform_gizmo::{TransformGizmoMode, TransformGizmoSettings, TransformGizmoSpace},
    prelude::*,
    reflect::{ReflectFromReflect, std_traits::ReflectDefault},
};
use bevy_egui::{EguiContext, PrimaryEguiContext, egui};
use bevy_inspector_egui::bevy_inspector::ui_for_value;
use stillwood::{graph::Looks, guest::{Frame, Guest}, level::{GameComponents, Level}, native::Native, prelude::*, settings::{Control, ENTRIES, Group}};

pub fn draw(world: &mut World) {
    let Ok(mut ctx) = world.query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>().single_mut(world) else { return };
    let ctx = ctx.get_mut().clone();
    let mut editor = std::mem::take(&mut *world.resource_mut::<Editor>());
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let mut ui = egui::Ui::new(ctx.clone(), "editor".into(), egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()));

    if world.contains_resource::<Guest>() {
        // The game may draw with the same library, in a style of its own, which it may choose at any moment.
        let (now, ours) = (ctx.global_style(), editor.style.clone());
        let is_ours = editor.game_style.is_some() && (std::sync::Arc::ptr_eq(&now, &ours) || now == ours);
        if edit && !is_ours {
            editor.game_style = Some(now);
            ctx.set_global_style(ours);
        } else if !edit && is_ours && let Some(theirs) = editor.game_style.clone() {
            ctx.set_global_style(theirs);
        }
        if !edit {
            // Its own displays need the edges of the window.
            egui::Area::new("tools".into()).anchor(egui::Align2::CENTER_TOP, [0.0, 4.0]).order(egui::Order::Foreground).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| ui.horizontal(|ui| tools(world, &mut editor, ui, edit)));
            });
            *world.resource_mut::<Editor>() = editor;
            return;
        }
    }
    egui::Panel::top("tools").show(&mut ui, |ui| ui.horizontal(|ui| tools(world, &mut editor, ui, edit)));
    if edit {
        egui::Panel::bottom("status").show(&mut ui, |ui| status(world, &mut editor, ui));
        // The desk for materials needs more room than the browser.
        let making = editor.screens.open.is_some();
        if making {
            egui::Panel::bottom("pieces").resizable(true).default_size(158.0).show(&mut ui, |ui| screens::palette(&mut editor, ui));
        } else if editor.book.open {
            egui::Panel::bottom("book").resizable(true).default_size(ctx.viewport_rect().height() * 0.46).show(&mut ui, |ui| book::draw(world, &mut editor, ui));
        } else if editor.desk.open.is_some() {
            egui::Panel::bottom("desk").resizable(true).default_size(ctx.viewport_rect().height() * 0.46).show(&mut ui, |ui| desk::draw(world, &mut editor, ui, true));
        } else if editor.line.open.is_some() {
            egui::Panel::bottom("line").resizable(true).default_size(ctx.viewport_rect().height() * 0.32).show(&mut ui, |ui| line::draw(world, &mut editor, ui, true));
        } else if editor.canvas.open.is_some() {
            egui::Panel::bottom("desk").resizable(true).default_size(ctx.viewport_rect().height() * 0.46).show(&mut ui, |ui| canvas::draw(world, &mut editor, ui));
        } else {
            world.resource_mut::<stage::Stage>().want = None;
            egui::Panel::bottom("browser").resizable(true).default_size(158.0).show(&mut ui, |ui| assets::draw(world, &mut editor, ui));
        }
        egui::Panel::left("left").default_size(200.0).show(&mut ui, |ui| if making { screens::tree(&mut editor, ui) } else { folders::draw(world, &mut editor, ui) });
        egui::Panel::right("right").default_size(310.0).show(&mut ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if making { return screens::properties(world, &mut editor, ui); }
                inspector(world, &mut editor, ui);
                if !world.contains_resource::<Guest>() { ui.separator(); settings(world, ui); }
            });
        });
    }
    if !edit { desk::show_stop(world, &mut editor); }
    // What happens in a script, an animation or a timeline can be watched.
    if !edit && editor.desk.open.is_some_and(|d| d.1 != desk::Of::Pattern) {
        egui::Panel::bottom("desk while playing").resizable(true).default_size(ctx.viewport_rect().height() * 0.32).show(&mut ui, |ui| desk::draw(world, &mut editor, ui, false));
    } else if !edit && editor.desk.open.is_none() && editor.line.open.is_some() {
        egui::Panel::bottom("line while playing").resizable(true).default_size(ctx.viewport_rect().height() * 0.24).show(&mut ui, |ui| line::draw(world, &mut editor, ui, false));
    }
    let view = ui.available_rect_before_wrap();
    if edit {
        if editor.screens.open.is_some() { screens::desk(world, &mut editor, &mut ui); } else if editor.flat.on { flat::draw_over(world, &editor, &ui); } else { signs(world, &editor, &ui); }
        if editor.screens.open.is_none() { shape::draw(world, &editor, &ui); }
        questions(world, &mut editor, &ctx);
        bring::draw(&mut editor, &ctx);
    }
    speed::draw(world, &mut editor, &ctx);
    editor.view = Rect::new(view.min.x, view.min.y, view.max.x, view.max.y);
    editor.covered = ctx.pointer_latest_pos().and_then(|p| ctx.layer_id_at(p)).is_some_and(|l| l.order != egui::Order::Background);
    *world.resource_mut::<Editor>() = editor;
}

fn tools(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui, edit: bool) {
    let mut button = |ui: &mut egui::Ui, on: bool, text: &str, tip: &str, command: Command| {
        if ui.add_enabled(on, egui::Button::new(text)).on_hover_text(tip).clicked() { editor.commands.push(command); }
    };
    if edit {
        button(ui, true, "▶ Play", "Run the game from here (F5)", Command::Play);
    } else {
        let paused = world.resource::<Time<Virtual>>().is_paused();
        button(ui, true, "■ Stop", "Back to editing. The level returns to how it was (F5)", Command::Stop);
        button(ui, true, if paused { "▶ Continue" } else { "⏸ Pause" }, "F6", Command::Pause);
        ui.label(if paused { "Paused" } else { "Playing. F5 stops, Esc frees the mouse." });
    }
    if edit {
        ui.separator();
        let h = world.resource::<History>();
        let unsaved = h.unsaved(world.resource::<Level>()) || world.resource::<Looks>().0.values().any(|e| e.unsaved()) || editor.screens.unsaved();
        button(ui, unsaved, if unsaved { "Save*" } else { "Save" }, "Ctrl+S", Command::Save);
        if let Some((undo, redo)) = editor.screens.doc().map(|d| (d.can(true), d.can(false))) {
            for (on, name, key) in [(undo, "Undo", screens::Key::Undo), (redo, "Redo", screens::Key::Redo)] { if ui.add_enabled(on, egui::Button::new(name)).clicked() { editor.screens.key = Some(key); } }
        } else {
            let mut button = |on: bool, text: &str, tip: &str, command: Command| if ui.add_enabled(on, egui::Button::new(text)).on_hover_text(tip).clicked() { editor.commands.push(command); };
            button(!h.past.is_empty(), "Undo", "Ctrl+Z", Command::Undo);
            button(!h.future.is_empty(), "Redo", "Ctrl+Shift+Z", Command::Redo);
        }
        level_menu(world, editor, ui);
        screens::menu(world, editor, ui);
        if !world.contains_resource::<Guest>() { book::button(editor, ui); }
        ui.separator();
        if editor.screens.open.is_some() { screens::tools(world, editor, ui); }
        else if editor.flat.on {
            let mut gizmo = world.resource_mut::<TransformGizmoSettings>();
            let mut step = gizmo.snap_translate;
            egui::ComboBox::from_id_salt("steps").width(90.0).selected_text(step.map_or("No steps".into(), |s| format!("Steps of {s}"))).show_ui(ui, |ui| for s in [None, Some(0.125), Some(0.25), Some(0.5), Some(1.0)] { ui.selectable_value(&mut step, s, s.map_or("No steps".into(), |s: f32| s.to_string())); }).response.on_hover_text("Things that are moved keep to these. Ctrl moves freely");
            if step != gizmo.snap_translate { gizmo.snap_translate = step; }
            let can = editor.chosen.is_some();
            if ui.add_enabled(can, egui::Button::selectable(editor.connecting, "Connect (C)")).on_hover_text("Then click another object, which the chosen one shall set off: a lever and a gate").clicked() { editor.connecting = !editor.connecting; }
        } else {
        let stale = editor.stale;
        let unit = world.resource::<Frame>().unit();
        let mut gizmo = world.resource_mut::<TransformGizmoSettings>();
        for (mode, name) in [(TransformGizmoMode::Translate, "Move (W)"), (TransformGizmoMode::Rotate, "Rotate (E)"), (TransformGizmoMode::Scale, "Scale (R)")] {
            if ui.selectable_label(gizmo.mode == mode, name).clicked() { gizmo.mode = mode; }
        }
        let mut local = gizmo.space == TransformGizmoSpace::Local;
        if ui.checkbox(&mut local, "Own axes").on_hover_text("Follow the object's rotation").changed() {
            gizmo.space = if local { TransformGizmoSpace::Local } else { TransformGizmoSpace::World };
        }
        let mut snap = gizmo.snap_translate.is_some();
        if ui.checkbox(&mut snap, "Snap").on_hover_text("0.25 m, 15 degrees").changed() {
            gizmo.snap_translate = snap.then_some(0.25 * unit);
            gizmo.snap_rotate = snap.then_some(15f32.to_radians());
            gizmo.snap_scale = snap.then_some(0.1);
        }
        let can = editor.chosen.is_some();
        if ui.add_enabled(can, egui::Button::selectable(editor.connecting, "Connect (C)")).on_hover_text("Then click another object, which the chosen one shall set off: a button and a door").clicked() { editor.connecting = !editor.connecting; }
        if !world.contains_resource::<Guest>() {
        ui.separator();
        let busy = !world.resource::<Light>().ready;
        let text = if busy { "Baking light..." } else if stale { "Update plants and light*" } else { "Update plants and light" };
        if ui.add_enabled(!busy, egui::Button::new(text)).on_hover_text("Do this after moving trees or rocks").clicked() { editor.commands.push(Command::Refresh); }
        }
        }
    }
    if !edit && world.contains_resource::<Guest>() { return; }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let fps = world.resource::<DiagnosticsStore>().get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
        let mut speed = world.resource_mut::<Speed>();
        if ui.selectable_label(speed.open, format!("{fps:.0} fps")).on_hover_text("What takes how long, and what would help").clicked() { speed.open = !speed.open; }
    });
}

fn status(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    if let Some(note) = world.resource::<Level>().note.clone() {
        // Unseen by change detection, which stands for a changed level.
        world.resource_mut::<Level>().bypass_change_detection().note = None;
        editor.say(note);
    }
    let delta = world.resource::<Time<bevy::time::Real>>().delta_secs();
    if let Some((_, left)) = &mut editor.message { *left -= delta; if *left < 0.0 { editor.message = None; } }
    let flat = editor.flat.on;
    let text = match (&editor.placing, &editor.message) {
        _ if editor.screens.open.is_some() && editor.message.is_none() => "Click: choose, again for what is below   Shift+click: several   Alt+drag: a copy   Wheel: zoom   Right mouse: move the view   Arrows: a little further   Ctrl: do not catch on lines".into(),
        (Some(t @ Thing::Picture(_)), _) if flat => format!("Click to place {}. Hold Shift for several, Esc to cancel.", assets::label(world, t)),
        (None, _) if flat && editor.flat.tool.is_some() => "Left mouse: paint   Ctrl: erase   Wheel: zoom   Right mouse: move the view   Esc: put the brush away".into(),
        (None, None) if flat && !editor.connecting => "Click: choose, again for what is below   Drag: move   Wheel: zoom   Right mouse: move the view   Shift+click: several   Ctrl+D: copy   Del: remove".into(),
        (Some(t @ (Thing::Material(_) | Thing::Picture(_))), _) => format!("Click an object to put {} on it. Esc to cancel.", assets::label(world, t)),
        (Some(t), _) => format!("Click to place {}. The mouse wheel turns it. Hold Shift for several, Esc to cancel.", assets::label(world, t)),
        _ if editor.connecting => "Click the object that this one shall set off. Again takes the connection away. Esc to cancel.".into(),
        (_, Some((text, _))) => text.clone(),
        _ => "Right mouse + WASD: fly   Click: choose   Shift+click: several   F: go there   Ctrl+D: copy   Del: remove".into(),
    };
    ui.horizontal(|ui| {
        if !flat && matches!(editor.placing, Some(Thing::Model(_) | Thing::Prefab(_) | Thing::Template(_))) {
            ui.checkbox(&mut editor.spray, "Spray").on_hover_text("Hold the button to scatter many");
            if editor.spray { ui.add(egui::Slider::new(&mut editor.brush_size, 0.5..=40.0).logarithmic(true).text("m around")); }
        }
        ui.label(text);
    });
}

/// Signs for things that cannot be seen, over the level.
fn signs(world: &mut World, editor: &Editor, ui: &egui::Ui) {
    let Ok((camera, eye)) = world.query_filtered::<(&Camera, &GlobalTransform), With<EngineCamera>>().single(world).map(|(c, t)| (c.clone(), *t)) else { return };
    let list: Vec<(Entity, Vec3)> = world.query_filtered::<(Entity, &GlobalTransform), (With<Placed>, Without<Unsaved>, Without<Aabb>, Without<Children>)>().iter(world).map(|(e, t)| (e, t.translation())).collect();
    let kinds = world.resource::<GameComponents>().0.clone();
    let area = ui.available_rect_before_wrap();
    let paint = ui.painter().with_clip_rect(area);
    for (e, at) in list {
        if at.distance(eye.translation()) > SIGNS * world.resource::<Frame>().unit() { continue; }
        let Ok(p) = camera.world_to_viewport(&eye, at) else { continue };
        let entity = world.entity(e);
        let sign = assets::sign(|n| kinds.iter().any(|k| k.name == n && entity.contains_type_id(k.id)));
        let p = egui::pos2(p.x, p.y);
        paint.circle(p, 11.0, egui::Color32::from_black_alpha(150), egui::Stroke::new(1.0, if editor.chosen == Some(e) { egui::Color32::from_rgb(255, 180, 70) } else { egui::Color32::from_white_alpha(60) }));
        paint.text(p, egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(14.0), egui::Color32::WHITE);
    }
}

/// Small windows that ask for something.
fn questions(world: &mut World, editor: &mut Editor, ctx: &egui::Context) {
    if let Some((what, mut text)) = editor.naming.take() {
        let (title, taken) = match &what {
            Naming::Prefab => ("Name of the prefab", stage::prefab_file(world, text.trim()).exists()),
            Naming::Material(_) => ("Name of the material", world.resource::<Looks>().0.contains_key(text.trim())),
            Naming::Screen(_) => ("Name of the new screen", assets::screen_exists(world, editor, text.trim())),
            Naming::Level(_) => ("Name of the new level", crate::levels(world).join(format!("{}.ron", text.trim())).exists()),
            Naming::OwnBox => ("Name of the new box", world.get_resource::<stillwood_kit::boxes::Boxes>().is_some_and(|b| b.0.contains_key(text.trim()))),
            Naming::SaveAs => ("Save the level as", crate::levels(world).join(format!("{}.ron", text.trim())).exists()),
        };
        let (mut done, mut keep) = (false, true);
        let closed = egui::Modal::new("naming".into()).show(ctx, |ui| {
            ui.set_width(280.0);
            ui.strong(title);
            let field = ui.text_edit_singleline(&mut text);
            if !field.has_focus() && !field.lost_focus() { field.request_focus(); }
            let good = stillwood::graph::good_name(&text) && !(taken && matches!(what, Naming::OwnBox | Naming::Material(_) | Naming::Level(_) | Naming::Screen(_)));
            if taken { ui.weak(if good { "This replaces the one with the same name" } else { "There is already one with this name" }); }
            ui.horizontal(|ui| {
                done = (ui.add_enabled(good, egui::Button::new("OK")).clicked() || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) && good;
                keep &= !ui.button("Cancel").clicked();
            });
        }).should_close();
        if done {
            let name = text.trim().to_string();
            match what {
                Naming::Prefab => editor.commands.push(Command::SavePrefab(name)),
                Naming::Material(kind) => editor.commands.push(Command::NewMaterial(name, kind.into())),
                Naming::Screen(kind) => editor.commands.push(Command::NewScreen(name, kind.into())),
                Naming::Level(kind) => leave(world, editor, name, kind),
                Naming::OwnBox => editor.later(move |world| world.resource_scope(|world, mut editor: Mut<Editor>| desk::make_own(world, &mut editor, &name))),
                Naming::SaveAs => editor.commands.push(Command::SaveAs(name)),
            }
        } else if keep && !closed { editor.naming = Some((what, text)); }
    }
    if let Some((name, kind)) = editor.leaving.clone() {
        egui::Modal::new("leaving".into()).show(ctx, |ui| {
            ui.label("This level has changes that are not saved.");
            ui.horizontal(|ui| {
                if ui.button("Save them").clicked() { editor.commands.extend([Command::Save, Command::Open(name.clone(), kind)]); editor.leaving = None; }
                if ui.button("Drop them").clicked() { editor.commands.push(Command::Open(name.clone(), kind)); editor.leaving = None; }
                if ui.button("Stay here").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { editor.leaving = None; }
            });
        });
    }
    if let Some(found) = editor.found.take() {
        let mut answer = None;
        egui::Modal::new("found".into()).show(ctx, |ui| {
            ui.set_width(330.0);
            ui.strong("There is work that was not saved");
            ui.label(format!("From {}: {}.", keep::ago(found.ago), found.what()));
            ui.horizontal(|ui| {
                if ui.button("Go on with it").clicked() { answer = Some(true); }
                if ui.button("Drop it").clicked() { answer = Some(false); }
            });
        });
        match answer { None => editor.found = Some(found), Some(yes) => editor.later(move |world| if yes { match keep::restore(world, found) { Ok(()) => "It is back. Ctrl+S saves it".into(), Err(e) => e } } else { keep::drop_now(world); String::new() }) }
    }
}

/// Go to another level, or first ask about unsaved changes.
pub(crate) fn leave(world: &World, editor: &mut Editor, name: String, kind: LevelKind) {
    if world.resource::<History>().unsaved(world.resource::<Level>()) { editor.leaving = Some((name, kind)); } else { editor.commands.push(Command::Open(name, kind)); }
}

fn level_menu(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let current = world.resource::<Level>().path.as_ref().and_then(|p| p.file_stem()?.to_str().map(String::from));
    if let Some(guest) = world.get_resource::<Guest>().cloned() {
        ui.menu_button(format!("Scene: {}", current.as_deref().unwrap_or("none")), |ui| {
            for (name, act) in world.resource::<crate::Extras>().0.clone() { if ui.button(name).clicked() { let text = act(world); editor.say(text); ui.close(); } }
            egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| for name in &guest.scenes {
                if ui.selectable_label(current.as_ref() == Some(name), name).clicked() { if current.as_ref() != Some(name) { editor.commands.push(Command::Go(name.clone())); } ui.close(); }
            });
            if guest.scenes.is_empty() { ui.weak("This game has one scene"); }
        });
        return;
    }
    ui.menu_button(format!("Level: {}", current.as_deref().unwrap_or("none")), |ui| {
        ui.menu_button("New", |ui| for (kind, name) in LevelKind::ALL { if ui.button(name).clicked() { editor.ask_name(Naming::Level(kind), if kind == LevelKind::Menu { "menu" } else { "" }); ui.close(); } });
        if ui.button("Save as…").clicked() { editor.ask_name(Naming::SaveAs, current.as_deref().unwrap_or("")); ui.close(); }
        ui.menu_button("Earlier versions", |ui| {
            let all = keep::list(world);
            if all.is_empty() { ui.weak("Every save adds one"); }
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| for (file, age) in all {
                if ui.button(format!("Saved {}", keep::ago(age))).on_hover_text("Takes the place of the level. Undo brings back what is there now").clicked() { editor.later(move |world| match keep::go_back(world, &file) { Ok(()) => "This is the earlier version. Ctrl+Z goes back, Ctrl+S keeps it".into(), Err(e) => e }); ui.close(); }
            });
        });
        for (name, act) in world.resource::<crate::Extras>().0.clone() { if ui.button(name).clicked() { let text = act(world); editor.say(text); ui.close(); } }
        ui.separator();
        let names = assets::levels(world);
        for n in names { if ui.selectable_label(current.as_ref() == Some(&n), &n).clicked() { if current.as_ref() != Some(&n) { leave(world, editor, n, LevelKind::Deep); } ui.close(); } }
    });
}

fn inspector(world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(e) = editor.chosen.filter(|e| world.get_entity(*e).is_ok()) else {
        ui.weak("Nothing chosen");
        return;
    };
    if !editor.also.is_empty() {
        ui.horizontal(|ui| {
            ui.strong(format!("{} objects", editor.also.len() + 1));
            if ui.button("Make a prefab").clicked() { editor.ask_name(Naming::Prefab, ""); }
        });
        ui.weak("They move together. The values below belong to the last one.");
    }
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut missing = Vec::new();
    for kind in world.resource::<GameComponents>().0.clone() {
        let (Some(access), Some(rebuild)) = (registry.get_type_data::<ReflectComponent>(kind.id), registry.get_type_data::<ReflectFromReflect>(kind.id)) else { continue };
        // Edit a copy: the widgets need the world as well.
        let Some(mut value) = access.reflect(world.entity(e)).and_then(|v| rebuild.from_reflect(v.as_partial_reflect())) else { missing.push(kind); continue };
        if kind.name == "Folder" { continue; }
        let fixed = ["Name", "Placed", "Transform"].contains(&kind.name.as_str());
        if let Some(native) = value.downcast_mut::<Native>() {
            ui.weak(if native.copy_of.is_empty() { "The game builds this piece. Your changes are laid over it." } else { "A copy of a piece that the game builds." });
            if ui.checkbox(&mut native.hidden, "Removed").changed() { world.entity_mut(e).insert(native.clone()); }
            continue;
        }
        // Its looks come from the game.
        if kind.name == "Placed" && world.get::<Native>(e).is_some() { continue; }
        let mut remove = false;
        let mut changed = false;
        egui::CollapsingHeader::new(&kind.name).id_salt((&kind.name, "component")).default_open(true).show(ui, |ui| {
            if let Some(name) = value.downcast_mut::<Name>() {
                let mut text = name.to_string();
                if ui.text_edit_singleline(&mut text).changed() { name.set(text); changed = true; }
            } else if let Some(placed) = value.downcast_mut::<Placed>() {
                egui::ComboBox::from_id_salt("model").selected_text(if placed.model.is_empty() { "none" } else { &placed.model }).show_ui(ui, |ui| {
                    changed |= ui.selectable_value(&mut placed.model, String::new(), "none").changed();
                    for name in world.resource::<Library>().0.keys() { changed |= ui.selectable_value(&mut placed.model, name.clone(), name).changed(); }
                });
            } else {
                changed = ui.push_id(&kind.name, |ui| widgets::draw(&mut *value, world, editor, ui).unwrap_or_else(|| ui_for_value(&mut *value, ui, world))).inner;
            }
            if !fixed { remove = ui.small_button("Remove").clicked(); }
        });
        let mut target = world.entity_mut(e);
        if remove { access.remove(&mut target); } else if changed { access.insert(&mut target, value.as_partial_reflect(), &registry); stillwood_kit::items::stock(world, &[e]); }
    }
    if missing.is_empty() { return; }
    ui.menu_button("Add component", |ui| {
        for kind in missing {
            if kind.name == "Native" { continue; }
            if !ui.button(&kind.name).clicked() { continue; }
            if let (Some(access), Some(start)) = (registry.get_type_data::<ReflectComponent>(kind.id), registry.get_type_data::<ReflectDefault>(kind.id)) {
                access.insert(&mut world.entity_mut(e), start.default().as_partial_reflect(), &registry);
            }
            ui.close();
        }
    });
}

/// The same table that drives the game's own menu.
fn settings(world: &mut World, ui: &mut egui::Ui) {
    let mut new = world.resource::<Settings>().clone();
    egui::CollapsingHeader::new("Picture settings").show(ui, |ui| {
        ui.horizontal(|ui| for p in Preset::ALL {
            if ui.selectable_label(new.preset() == Some(p), p.name()).clicked() { new.apply(p); }
        });
        for group in Group::ALL {
            ui.collapsing(group.name(), |ui| for entry in ENTRIES.iter().filter(|e| e.group == group) {
                let mut v = (entry.get)(&new);
                match entry.control {
                    Control::Choice(options) => {
                        egui::ComboBox::from_label(entry.label).selected_text(entry.show(&new)).show_ui(ui, |ui| for (name, value) in options {
                            ui.selectable_value(&mut v, *value, *name);
                        });
                    }
                    Control::Range { min, max, step } => { ui.add(egui::Slider::new(&mut v, min..=max).step_by(step as f64).text(entry.label)); }
                }
                (entry.set)(&mut new, v);
            });
        }
        if ui.button("Save as the game's settings").clicked() && let Some(file) = world.get_resource::<stillwood::settings::SettingsFile>() { file.save(&new); }
    });
    if new != *world.resource::<Settings>() { *world.resource_mut::<Settings>() = new; }
}
