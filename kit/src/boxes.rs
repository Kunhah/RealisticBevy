//! Boxes of your own for scripts: a few boxes that belong together, kept in `assets/boxes` and used as one.
//! When a script runs, they are put in the place of the one box that stands for them.
use crate::sheet::{Node, Sheet, Wire};
use bevy::{platform::collections::HashMap, prelude::*};
use std::path::PathBuf;
use stillwood::Engine;

pub const OWN: &str = "Own box";
pub const BEGIN: &str = "Begins here";
pub const END: &str = "Ends here";
/// Fields that differ each time the box is used. Inside they are written as {A}.
pub const GAPS: [&str; 3] = ["A", "B", "C"];
/// A box that holds itself would never end.
const MOST: u32 = 300;

#[derive(Resource, Clone, Debug, Default)]
pub struct Boxes(pub std::collections::BTreeMap<String, Sheet>);

/// What the box is made of, while it is being changed. Its `Script` never runs.
#[derive(Component, Clone, Debug)]
pub struct Definition(pub String);

fn folder(world: &World) -> Option<PathBuf> { Some(world.get_resource::<Engine>()?.assets.join("boxes")) }
pub fn load(world: &mut World) {
    let Some(folder) = folder(world) else { return };
    let mut all = Boxes::default();
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = f.path();
        let (Some(name), true) = (path.file_stem().map(|n| n.to_string_lossy().into_owned()), path.extension().is_some_and(|e| e == "ron")) else { continue };
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| ron::from_str(&t).map_err(|e| e.to_string())) { Ok(s) => { all.0.insert(name, s); } Err(e) => error!("could not read {}: {e}", path.display()) }
    }
    world.insert_resource(all);
}
/// Keep it for this and every other level.
pub fn store(world: &mut World, name: &str, sheet: Sheet) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(&sheet, default()).map_err(|e| e.to_string())?;
    world.get_resource_or_init::<Boxes>().0.insert(name.into(), sheet);
    let Some(folder) = folder(world) else { return Ok(()) };
    std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join(format!("{name}.ron")), text)).map_err(|e| format!("could not write the box '{name}': {e}"))
}

/// A sheet without own boxes: what they are made of is in their place.
#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub sheet: Sheet,
    /// For boxes that came out of another: the one that stands on the desk.
    owner: HashMap<u32, u32>,
    /// The wire on the desk for one that leads into or out of such a box.
    wires: HashMap<Wire, Wire>,
}
impl Flat {
    pub fn new(sheet: &Sheet, boxes: &Boxes) -> Self {
        let mut f = Self { sheet: sheet.clone(), ..default() };
        let get = |n: &Node, i: usize| n.values.get(i).cloned().unwrap_or_default();
        for round in 0.. {
            let Some(i) = f.sheet.nodes.iter().position(|n| n.kind == OWN) else { break };
            let node = f.sheet.nodes.remove(i);
            let (ins, rest): (Vec<Wire>, Vec<Wire>) = std::mem::take(&mut f.sheet.wires).into_iter().partition(|w| w.to == node.id);
            let (outs, mut rest): (Vec<Wire>, Vec<Wire>) = rest.into_iter().partition(|w| w.from == node.id);
            let Some(inner) = boxes.0.get(&get(&node, 0)).filter(|_| round < MOST) else {
                warn!("{}", if round < MOST { format!("there is no box '{}'", get(&node, 0)) } else { "a box holds itself".into() });
                f.sheet.wires = rest;
                continue;
            };
            let top = f.owner.get(&node.id).copied().unwrap_or(node.id);
            let base = f.sheet.nodes.iter().map(|n| n.id).max().unwrap_or(0).max(node.id) + 1;
            let kind = |id: u32| inner.node(id).map_or("", |n| n.kind.as_str());
            let desk = |f: &Self, w: &Wire| f.wires.get(w).copied().unwrap_or(*w);
            // Wires that leave through the way that this end stands for.
            let leave = |end: u32| { let way = inner.node(end).map_or(1.0, |n| get(n, 0).trim().parse::<f32>().unwrap_or(1.0)) as u32; outs.iter().filter(move |o| o.out + 1 == way) };
            for w in &inner.wires {
                match (kind(w.from) == BEGIN, kind(w.to) == END) {
                    (false, false) => rest.push(Wire { from: w.from + base, to: w.to + base, ..*w }),
                    (true, false) => for i in &ins { let new = Wire { from: i.from, out: i.out, to: w.to + base, into: w.into }; let d = desk(&f, i); f.wires.insert(new, d); rest.push(new); },
                    (false, true) => for o in leave(w.to) { let new = Wire { from: w.from + base, out: w.out, to: o.to, into: o.into }; let d = desk(&f, o); f.wires.insert(new, d); rest.push(new); },
                    (true, true) => for i in &ins { for o in leave(w.to) { let new = Wire { from: i.from, out: i.out, to: o.to, into: o.into }; let d = desk(&f, i); f.wires.insert(new, d); rest.push(new); } },
                }
            }
            for n in inner.nodes.iter().filter(|n| n.kind != BEGIN && n.kind != END) {
                let mut n = n.clone();
                n.id += base;
                for v in &mut n.values { for (i, g) in GAPS.iter().enumerate() { if v.contains('{') { *v = v.replace(&format!("{{{g}}}"), &get(&node, i + 2)); } } }
                f.owner.insert(n.id, top);
                f.sheet.nodes.push(n);
            }
            f.sheet.wires = rest;
        }
        f
    }
    /// The box on the desk.
    pub fn top(&self, node: u32) -> u32 { self.owner.get(&node).copied().unwrap_or(node) }
    pub fn desk_wire(&self, w: Wire) -> Wire { self.wires.get(&w).copied().unwrap_or(w) }
    /// Whether this wire leads from one box on the desk to another, and not on inside of one.
    pub fn arrives(&self, w: Wire) -> bool { !self.owner.contains_key(&w.to) || self.wires.contains_key(&w) }
}

/// Turns some boxes of a sheet into one. Returns what that is made of.
pub fn gather(sheet: &mut Sheet, picked: &[u32], name: &str) -> Result<Sheet, String> {
    let specs = crate::script::SPECS;
    let inside = |id: u32| picked.contains(&id);
    let nodes: Vec<Node> = sheet.nodes.iter().filter(|n| inside(n.id)).cloned().collect();
    if nodes.is_empty() { return Err("Choose the boxes first".into()); }
    let mut inner = Sheet { nodes, wires: sheet.wires.iter().filter(|w| inside(w.from) && inside(w.to)).copied().collect() };
    let (low, high) = inner.nodes.iter().fold((Vec2::MAX, Vec2::MIN), |(l, h), n| (l.min(n.at), h.max(n.at)));
    let ins: Vec<Wire> = sheet.wires.iter().filter(|w| !inside(w.from) && inside(w.to)).copied().collect();
    let outs: Vec<Wire> = sheet.wires.iter().filter(|w| inside(w.from) && !inside(w.to)).copied().collect();
    let begin = inner.add(specs, BEGIN, Vec2::new(low.x - 250.0, low.y));
    for w in &ins { inner.join(begin, 0, w.to, w.into); }
    // Outputs that lead to the same boxes share a way.
    let mut ways: Vec<Vec<(u32, u32)>> = Vec::new();
    let mut from: Vec<(u32, u32)> = outs.iter().map(|w| (w.from, w.out)).collect();
    from.sort(); from.dedup();
    for f in from {
        let mut to: Vec<(u32, u32)> = outs.iter().filter(|w| (w.from, w.out) == f).map(|w| (w.to, w.into)).collect();
        to.sort();
        let way = ways.iter().position(|w| *w == to).unwrap_or_else(|| { ways.push(to); ways.len() - 1 });
        let end = match inner.nodes.iter().find(|n| n.kind == END && n.values[0] == (way + 1).to_string()) { Some(n) => n.id, None => inner.with(specs, END, (high.x + 250.0, low.y + way as f32 * 90.0), &[("Way", &(way + 1).to_string())]) };
        inner.join(f.0, f.1, end, 0);
    }
    if ways.len() > 4 { return Err("These boxes lead on in more than four ways".into()); }
    let new = sheet.with(specs, OWN, ((low.x + high.x) * 0.5, (low.y + high.y) * 0.5), &[("Box", name), ("Ways", &ways.len().max(1).to_string())]);
    for w in ins { sheet.join(w.from, w.out, new, 0); }
    for (i, w) in ways.iter().enumerate() { for (to, into) in w { sheet.join(new, i as u32, *to, *into); } }
    for id in picked { sheet.remove(*id); }
    Ok(inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::SPECS;
    #[test]
    fn boxes_in_a_box_do_the_same() {
        let mut s = Sheet::default();
        let ids: Vec<u32> = ["Game begins", "If", "Words", "Wait", "Send signal", "Words"].iter().map(|k| s.add(SPECS, k, Vec2::ZERO)).collect();
        for (a, o, b) in [(0, 0, 1), (1, 0, 2), (1, 1, 3), (2, 0, 4), (3, 0, 5)] { s.join(ids[a], o, ids[b], 0); }
        s.set(SPECS, ids[2], "Text", "{A} and {coins}");
        let inner = gather(&mut s, &ids[1..4], "Mine").unwrap();
        assert_eq!((s.nodes.len(), s.wires.len(), inner.nodes.len()), (4, 3, 6), "a beginning and two ends");
        let own = s.nodes.iter().find(|n| n.kind == OWN).unwrap().id;
        s.set(SPECS, own, "A", "You");
        let mut boxes = Boxes::default();
        boxes.0.insert("Mine".into(), inner);
        let f = Flat::new(&s, &boxes);
        assert_eq!((f.sheet.nodes.len(), f.sheet.wires.len()), (6, 5));
        let find = |k: &str, i: usize| f.sheet.nodes.iter().filter(|n| n.kind == k).nth(i).unwrap();
        let (test, words) = (find("If", 0), f.sheet.nodes.iter().find(|n| n.values.first().is_some_and(|v| v == "You and {coins}")).unwrap());
        let into = f.sheet.after(ids[0], 0).next().unwrap();
        assert_eq!((into.to, f.top(test.id), f.desk_wire(into).to, f.arrives(into)), (test.id, own, own, true));
        let on = f.sheet.after(test.id, 0).next().unwrap();
        assert!(on.to == words.id && !f.arrives(on));
        assert_eq!(f.sheet.node(f.sheet.after(words.id, 0).next().unwrap().to).unwrap().kind, "Send signal");
        // One that holds itself comes to an end.
        let mut again = Sheet::default();
        again.with(SPECS, OWN, (0.0, 0.0), &[("Box", "Again")]);
        boxes.0.insert("Again".into(), again.clone());
        assert!(Flat::new(&again, &boxes).sheet.nodes.is_empty());
    }
}
