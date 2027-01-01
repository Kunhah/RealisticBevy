//! Boxes joined by wires, as the editor draws them. `script`, `pattern` and `states` each have kinds of their own and
//! give them a meaning. A sheet is part of its component, so it is saved, copied and undone with the level.
use crate::screen::Values;
use bevy::{platform::collections::HashSet, prelude::*};
use serde::{Deserialize, Serialize};

#[derive(Reflect, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[reflect(Default)]
pub struct Sheet { pub nodes: Vec<Node>, pub wires: Vec<Wire> }

#[derive(Reflect, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[reflect(Default)]
pub struct Node {
    pub id: u32,
    pub kind: String,
    /// On the desk.
    pub at: Vec2,
    /// What stands in its fields, in the order of `Spec::fields`.
    pub values: Vec<String>,
}

/// From an output of one node to an input of another.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[reflect(Default)]
pub struct Wire { pub from: u32, pub out: u32, pub to: u32, pub into: u32 }

/// How a field is filled in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// Also takes names of numbers and sums, such as `coins * 2`.
    Number { min: f32, max: f32 },
    Text, Signal, Object, Flag, Color,
    /// Such as `coins >= 10`.
    Rule,
    /// The name of a number.
    Count,
    Choice(&'static [&'static str]),
    Item, Quest, Model, Prefab, Picture, Sound, Material, Screen, Level, Path, Clip, Bone, Button,
    /// One of the player's own boxes.
    Own,
}
#[derive(Clone, Copy, Debug)]
pub struct Field { pub name: &'static str, pub edit: Edit, pub start: &'static str }

/// One kind of node.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub name: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    pub inputs: &'static [&'static str],
    pub outputs: &'static [&'static str],
    pub fields: &'static [Field],
}
pub type Specs = &'static [Spec];
pub fn find(specs: Specs, kind: &str) -> Option<&'static Spec> { specs.iter().find(|s| s.name == kind) }

impl Node {
    /// What a field says, or what it begins with.
    pub fn get(&self, specs: Specs, field: &str) -> &str {
        let Some((i, f)) = find(specs, &self.kind).and_then(|s| s.fields.iter().enumerate().find(|(_, f)| f.name == field)) else { return "" };
        self.values.get(i).map_or(f.start, String::as_str)
    }
    pub fn num(&self, specs: Specs, field: &str) -> f32 { self.get(specs, field).trim().parse().unwrap_or(0.0) }
    pub fn flag(&self, specs: Specs, field: &str) -> bool { self.get(specs, field) == "yes" }
    pub fn color(&self, specs: Specs, field: &str) -> Color { Srgba::hex(self.get(specs, field)).map_or(Color::WHITE, Color::Srgba) }
}

impl Sheet {
    pub fn node(&self, id: u32) -> Option<&Node> { self.nodes.iter().find(|n| n.id == id) }
    pub fn add(&mut self, specs: Specs, kind: &str, at: Vec2) -> u32 {
        let id = self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        let values = find(specs, kind).map(|s| s.fields.iter().map(|f| f.start.to_string()).collect()).unwrap_or_default();
        self.nodes.push(Node { id, kind: kind.into(), at, values });
        id
    }
    /// The same with some fields filled in.
    pub fn with(&mut self, specs: Specs, kind: &str, at: (f32, f32), fields: &[(&str, &str)]) -> u32 {
        let id = self.add(specs, kind, Vec2::new(at.0, at.1));
        for (name, value) in fields { self.set(specs, id, name, value); }
        id
    }
    pub fn set(&mut self, specs: Specs, id: u32, field: &str, value: &str) {
        let Some(n) = self.nodes.iter_mut().find(|n| n.id == id) else { return };
        let Some(spec) = find(specs, &n.kind) else { return };
        let Some(i) = spec.fields.iter().position(|f| f.name == field) else { return };
        while n.values.len() <= i { n.values.push(spec.fields[n.values.len()].start.into()); }
        n.values[i] = value.into();
    }
    pub fn join(&mut self, from: u32, out: u32, to: u32, into: u32) { let w = Wire { from, out, to, into }; if !self.wires.contains(&w) { self.wires.push(w); } }
    pub fn remove(&mut self, id: u32) { self.nodes.retain(|n| n.id != id); self.wires.retain(|w| w.from != id && w.to != id); }
    /// Where the wires from an output lead, in order.
    pub fn after(&self, from: u32, out: u32) -> impl Iterator<Item = Wire> { self.wires.iter().copied().filter(move |w| w.from == from && w.out == out) }
    pub fn before(&self, to: u32, into: u32) -> impl Iterator<Item = Wire> { self.wires.iter().copied().filter(move |w| w.to == to && w.into == into) }
    /// Whether one can be reached from the other along the wires.
    pub fn leads(&self, from: u32, to: u32) -> bool {
        let (mut list, mut seen) = (vec![from], HashSet::<u32>::default());
        while let Some(n) = list.pop() { if n == to { return true; } if seen.insert(n) { list.extend(self.wires.iter().filter(|w| w.from == n).map(|w| w.to)); } }
        false
    }
    /// Every field of this sort, to be looked at and changed.
    pub fn each(&mut self, specs: Specs, want: impl Fn(&Edit) -> bool, f: &mut dyn FnMut(&mut String)) {
        for n in &mut self.nodes {
            let Some(spec) = find(specs, &n.kind) else { continue };
            for (i, field) in spec.fields.iter().enumerate() { if want(&field.edit) && let Some(v) = n.values.get_mut(i) { f(v); } }
        }
    }
    /// Put the nodes in columns, in the order the wires run.
    pub fn arrange(&mut self, height: impl Fn(&Node) -> f32) {
        let mut column: bevy::platform::collections::HashMap<u32, usize> = self.nodes.iter().map(|n| (n.id, 0)).collect();
        // Wires that run back to where they came from do not count; the number of rounds ends circles.
        for _ in 0..self.nodes.len() { for w in &self.wires { let c = column[&w.from] + 1; if c > column[&w.to] && c < self.nodes.len() && !(self.leads(w.to, w.from) && w.to < w.from) { column.insert(w.to, c); } } }
        let mut list: Vec<usize> = column.values().copied().collect();
        list.sort(); list.dedup();
        for (i, c) in list.into_iter().enumerate() {
            let mut order: Vec<usize> = (0..self.nodes.len()).filter(|n| column[&self.nodes[*n].id] == c).collect();
            order.sort_by(|a, b| self.nodes[*a].at.y.total_cmp(&self.nodes[*b].at.y));
            let mut y = 0.0;
            for n in order { self.nodes[n].at = Vec2::new(i as f32 * 250.0, y); y += height(&self.nodes[n]) + 22.0; }
        }
    }
}

/// Works out sums such as `(coins + 1) * 2`. Words are the names of numbers. `random` is a share from 0 to 1.
pub fn maths(text: &str, values: &Values, random: f32) -> Option<f32> {
    struct Read<'a> { rest: &'a str, values: &'a Values, random: f32 }
    impl Read<'_> {
        fn next(&mut self, signs: &[char]) -> Option<char> { self.rest = self.rest.trim_start(); let c = self.rest.chars().next().filter(|c| signs.contains(c))?; self.rest = &self.rest[c.len_utf8()..]; Some(c) }
        fn sum(&mut self) -> Option<f32> { let mut a = self.product()?; while let Some(s) = self.next(&['+', '-']) { let b = self.product()?; a = if s == '+' { a + b } else { a - b }; } Some(a) }
        fn product(&mut self) -> Option<f32> { let mut a = self.one()?; while let Some(s) = self.next(&['*', '/']) { let b = self.one()?; a = if s == '*' { a * b } else if b == 0.0 { 0.0 } else { a / b }; } Some(a) }
        fn one(&mut self) -> Option<f32> {
            if self.next(&['-']).is_some() { return Some(-self.one()?); }
            if self.next(&['(']).is_some() { let v = self.sum()?; self.next(&[')'])?; return Some(v); }
            self.rest = self.rest.trim_start();
            let end = self.rest.find(['+', '-', '*', '/', '(', ')']).unwrap_or(self.rest.len());
            let word = self.rest[..end].trim();
            self.rest = &self.rest[end..];
            if word.is_empty() { None } else if word == "random" { Some(self.random) } else { Some(self.values.number(word)) }
        }
    }
    let mut r = Read { rest: text, values, random };
    let v = r.sum()?;
    r.rest.trim().is_empty().then_some(v)
}

/// Numbers that look random, but are the same every time. From 0 to 1.
pub fn chance(seed: u32, a: u32, b: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ a.wrapping_mul(0x8da6_b343) ^ b.wrapping_mul(0xd816_3841);
    h ^= h >> 15; h = h.wrapping_mul(0x2c1b_3c6d); h ^= h >> 12; h = h.wrapping_mul(0x297a_2d39); h ^= h >> 15;
    (h >> 8) as f32 / (1 << 24) as f32
}
