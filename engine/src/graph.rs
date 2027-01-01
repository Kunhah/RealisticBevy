//! Materials made by connecting nodes instead of writing shaders. A `Graph` is a small text file in the `materials`
//! folder; the editor draws it. It becomes a shader for Bevy's full material, with all of its lighting.
//!
//! Give an object a `Look` to cover it with such a material.
use crate::{Engine, level::Placed, material::PlantMaterial, model::SHADOW_LAYER, textures::{Kind, Textures}};
use bevy::{
    asset::uuid::Uuid, camera::visibility::RenderLayers, mesh::MeshVertexBufferLayoutRef, pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline}, prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError}, shader::ShaderRef,
};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet, hash_map::DefaultHasher}, fmt::Write, hash::{Hash, Hasher}, path::PathBuf};

/// Covers the whole object with a material from the `materials` folder, by the name of its file.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Look {
    pub material: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Through {
    #[default]
    Solid,
    /// `Opacity` decides how much of what is behind shows.
    Glass,
    /// Adds its light to what is behind, for holograms and beams.
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// The name of its `Spec`.
    pub kind: String,
    /// Where the editor draws it.
    pub at: (f32, f32),
    /// What inputs without a wire use.
    pub values: Vec<[f32; 4]>,
    /// The picture's file, from the asset folder.
    #[serde(default)]
    pub file: String,
}
impl Node {
    pub fn new(kind: &str, at: (f32, f32)) -> Self {
        Self { kind: kind.into(), at, values: spec(kind).map_or_else(Vec::new, |s| s.inputs.iter().map(|i| i.start).collect()), file: String::new() }
    }
}

/// From the only output of a node to one input of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub from: u32,
    pub to: u32,
    pub input: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: BTreeMap<u32, Node>,
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub through: Through,
    #[serde(default)]
    pub two_sided: bool,
}
impl Default for Graph {
    fn default() -> Self { Self { nodes: BTreeMap::from([(0, Node::new(SURFACE, (560.0, 60.0)))]), wires: Vec::new(), through: Through::Solid, two_sided: false } }
}

/// The node every graph ends in. It has number 0.
pub const SURFACE: &str = "Surface";
/// Numbers and pictures a material can hold.
const VALUES: usize = 128;
pub const PICTURES: usize = 4;

/// How the editor shows an input without a wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Number { min: f32, max: f32 },
    Color,
    Vector,
    /// Not edited: the place on the texture, or in the world.
    TexturePlace,
    WorldPlace,
}
pub struct Input { pub name: &'static str, pub start: [f32; 4], pub edit: Edit }
pub struct Spec {
    pub name: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    pub inputs: &'static [Input],
    /// `{0}` is the first input. Everything is a `vec4`; a single number fills all four parts.
    code: &'static str,
}
impl Spec { pub fn picture(&self) -> bool { self.code.contains("{t}") } }

const fn num(name: &'static str, start: f32, min: f32, max: f32) -> Input { Input { name, start: [start; 4], edit: Edit::Number { min, max } } }
const fn col(name: &'static str, r: f32, g: f32, b: f32) -> Input { Input { name, start: [r, g, b, 1.0], edit: Edit::Color } }
const fn vec(name: &'static str, x: f32, y: f32, z: f32) -> Input { Input { name, start: [x, y, z, 0.0], edit: Edit::Vector } }
const UV: Input = Input { name: "Place", start: [0.0; 4], edit: Edit::TexturePlace };
const WORLD: Input = Input { name: "Place", start: [0.0; 4], edit: Edit::WorldPlace };
const fn spec_of(group: &'static str, name: &'static str, help: &'static str, inputs: &'static [Input], code: &'static str) -> Spec { Spec { name, group, help, inputs, code } }

pub const SPECS: &[Spec] = &[
    spec_of("", SURFACE, "What the object finally looks like", &[
        col("Color", 0.6, 0.6, 0.6), num("Roughness", 0.7, 0.0, 1.0), num("Metal", 0.0, 0.0, 1.0), col("Glow", 0.0, 0.0, 0.0), num("Glow strength", 1.0, 0.0, 20.0),
        num("Opacity", 1.0, 0.0, 1.0), num("Height", 0.0, 0.0, 1.0), num("Height strength", 0.02, 0.0, 0.2),
    ], ""),
    spec_of("Input", "Number", "", &[num("Value", 0.5, -10.0, 10.0)], "{0}"),
    spec_of("Input", "Color", "", &[col("Color", 0.8, 0.4, 0.2)], "{0}"),
    spec_of("Input", "Texture place", "Where on the model's texture", &[], "vec4(uv, 0.0, 1.0)"),
    spec_of("Input", "World place", "Metres in the world", &[], "vec4(world, 1.0)"),
    spec_of("Input", "Facing", "The direction the surface faces. Its Y is 1 on top, for snow and moss", &[], "vec4(facing, 0.0)"),
    spec_of("Input", "Painted ground", "What was painted on a Terrain: X, Y, Z and W are the four paints, for Layers", &[], "vec4(paint)"),
    spec_of("Input", "Time", "Grows with every second", &[num("Speed", 1.0, -5.0, 5.0)], "vec4(globals.time * {0}.x)"),
    spec_of("Input", "Edge", "Bright where the surface turns away from the camera", &[num("Sharpness", 3.0, 0.2, 10.0)], "vec4(pow(clamp(1.0 - abs(dot(facing, toward_eye)), 0.0, 1.0), max({0}.x, 0.01)))"),
    spec_of("Input", "Distance", "Metres to the camera", &[], "vec4(distance(world, view.world_position))"),
    spec_of("Picture", "Picture", "A picture laid over the model's texture places", &[UV, vec("Repeat", 1.0, 1.0, 0.0)], "textureSample({t}, pictures, {0}.xy * {1}.xy)"),
    spec_of("Picture", "Data picture", "Roughness, height and the like, read without colour correction", &[UV, vec("Repeat", 1.0, 1.0, 0.0)], "textureSample({t}, pictures, {0}.xy * {1}.xy)"),
    spec_of("Picture", "Picture from all sides", "For models without texture places, such as rocks and blocks", &[WORLD, num("Size in metres", 2.0, 0.1, 20.0)], "all_sides({t}, {0}.xyz / max({1}.x, 0.001), facing)"),
    spec_of("Pattern", "Noise", "Soft, cloudy spots", &[WORLD, num("Size", 1.0, 0.01, 10.0)], "vec4(clouds({0}.xyz / max({1}.x, 0.001)))"),
    spec_of("Pattern", "Cells", "Stones, scales, cracks", &[WORLD, num("Size", 0.5, 0.01, 10.0)], "vec4(cells({0}.xyz / max({1}.x, 0.001)))"),
    spec_of("Pattern", "Checks", "", &[WORLD, num("Size", 0.5, 0.01, 10.0)], "vec4(checks({0}.xyz / max({1}.x, 0.001)))"),
    spec_of("Pattern", "Stripes", "Across one direction", &[WORLD, vec("Direction", 0.0, 1.0, 0.0), num("Size", 0.5, 0.01, 10.0)], "vec4(sin(dot({0}.xyz, {1}.xyz) / max({2}.x, 0.001) * 6.2831853) * 0.5 + 0.5)"),
    spec_of("Pattern", "Bricks", "1 on the bricks, 0 in the gaps", &[UV, vec("Repeat", 4.0, 8.0, 0.0), num("Gap", 0.06, 0.0, 0.5)], "vec4(bricks({0}.xy * {1}.xy, {2}.x))"),
    spec_of("Color", "Mix", "From A to B by the amount", &[col("A", 0.0, 0.0, 0.0), col("B", 1.0, 1.0, 1.0), num("Amount", 0.5, 0.0, 1.0)], "mix({0}, {1}, clamp({2}.x, 0.0, 1.0))"),
    spec_of("Color", "Three colors", "Dark, middle and bright parts of a pattern get their own color", &[num("Amount", 0.5, 0.0, 1.0), col("Low", 0.05, 0.03, 0.02), col("Middle", 0.4, 0.25, 0.12), col("High", 0.9, 0.8, 0.6)], "mix(mix({1}, {2}, clamp({0}.x * 2.0, 0.0, 1.0)), {3}, clamp({0}.x * 2.0 - 1.0, 0.0, 1.0))"),
    spec_of("Color", "Layers", "One color over another, by the four parts of Amounts. Made for Painted ground", &[vec("Amounts", 0.0, 0.0, 0.0), col("Base", 0.085, 0.125, 0.04), col("X", 0.14, 0.09, 0.05), col("Y", 0.2, 0.19, 0.175), col("Z", 0.42, 0.33, 0.2), col("W", 0.78, 0.81, 0.86)], "mix(mix(mix(mix({1}, {2}, clamp({0}.x, 0.0, 1.0)), {3}, clamp({0}.y, 0.0, 1.0)), {4}, clamp({0}.z, 0.0, 1.0)), {5}, clamp({0}.w, 0.0, 1.0))"),
    spec_of("Color", "Levels", "0 below From, 1 above To. Turns soft patterns into sharp ones", &[num("Amount", 0.5, 0.0, 1.0), num("From", 0.4, 0.0, 1.0), num("To", 0.6, 0.0, 1.0)], "levels({0}, {1}.x, {2}.x)"),
    spec_of("Color", "Grey", "How bright a color is", &[col("Color", 0.5, 0.5, 0.5)], "vec4(dot({0}.rgb, vec3(0.2126, 0.7152, 0.0722)))"),
    spec_of("Maths", "Add", "", &[num("A", 0.0, -10.0, 10.0), num("B", 0.0, -10.0, 10.0)], "({0} + {1})"),
    spec_of("Maths", "Subtract", "", &[num("A", 0.0, -10.0, 10.0), num("B", 0.0, -10.0, 10.0)], "({0} - {1})"),
    spec_of("Maths", "Multiply", "", &[num("A", 1.0, -10.0, 10.0), num("B", 1.0, -10.0, 10.0)], "({0} * {1})"),
    spec_of("Maths", "Divide", "", &[num("A", 1.0, -10.0, 10.0), num("B", 1.0, -10.0, 10.0)], "divide({0}, {1})"),
    spec_of("Maths", "Power", "", &[num("A", 0.5, 0.0, 10.0), num("B", 2.0, 0.0, 10.0)], "pow(max({0}, vec4(0.0)), {1})"),
    spec_of("Maths", "Smaller", "", &[num("A", 0.0, -10.0, 10.0), num("B", 1.0, -10.0, 10.0)], "min({0}, {1})"),
    spec_of("Maths", "Larger", "", &[num("A", 0.0, -10.0, 10.0), num("B", 1.0, -10.0, 10.0)], "max({0}, {1})"),
    spec_of("Maths", "Invert", "1 minus the value", &[num("Value", 0.5, 0.0, 1.0)], "(vec4(1.0) - {0})"),
    spec_of("Maths", "Wave", "Goes up and down between 0 and 1. Connect Time to make things pulse", &[num("Value", 0.0, -10.0, 10.0)], "(sin({0}) * 0.5 + 0.5)"),
    spec_of("Maths", "Fraction", "The part after the point, which starts again at every whole number", &[num("Value", 0.0, -10.0, 10.0)], "fract({0})"),
    spec_of("Place", "Move place", "Shift and scale a place before a picture or pattern uses it", &[UV, vec("Shift", 0.0, 0.0, 0.0), vec("Scale", 1.0, 1.0, 1.0)], "vec4({0}.xyz * {2}.xyz + {1}.xyz, 1.0)"),
    spec_of("Place", "Scroll", "Moves with time: water, clouds, conveyor belts", &[UV, vec("Per second", 0.0, 0.1, 0.0)], "vec4({0}.xyz + {1}.xyz * globals.time, 1.0)"),
    spec_of("Place", "Distort", "Bends a place by a pattern", &[UV, num("Pattern", 0.0, 0.0, 1.0), num("Strength", 0.1, 0.0, 2.0)], "vec4({0}.xyz + ({1}.xyz - 0.5) * {2}.x, 1.0)"),
    spec_of("Place", "Join", "One vector from three numbers", &[num("X", 0.0, -10.0, 10.0), num("Y", 0.0, -10.0, 10.0), num("Z", 0.0, -10.0, 10.0)], "vec4({0}.x, {1}.x, {2}.x, 1.0)"),
    spec_of("Place", "Take X", "Also the red part", &[vec("From", 0.0, 0.0, 0.0)], "vec4({0}.x)"),
    spec_of("Place", "Take Y", "Also the green part", &[vec("From", 0.0, 0.0, 0.0)], "vec4({0}.y)"),
    spec_of("Place", "Take Z", "Also the blue part", &[vec("From", 0.0, 0.0, 0.0)], "vec4({0}.z)"),
    spec_of("Place", "Take W", "Also the transparency of a picture", &[vec("From", 0.0, 0.0, 0.0)], "vec4({0}.w)"),
];
pub fn spec(kind: &str) -> Option<&'static Spec> { SPECS.iter().find(|s| s.name == kind) }

const START: &str = concat!(r"import bevy_pbr::render::mesh_view_bindings as weather_view;
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput}, mesh_view_bindings::{view, globals},
};
", include_str!("shaders/weather.txt"), r"@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> v: array<vec4<f32>, 128>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var picture_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var pictures: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var picture_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var picture_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var picture_3: texture_2d<f32>;

// For whole numbers. With whole number maths, as rounding could give one corner two values and make dark specks.
fn hash3(p: vec3<f32>) -> vec3<f32> {
    var q = bitcast<vec3<u32>>(vec3<i32>(round(p))) * 1664525u + 1013904223u;
    q.x += q.y * q.z; q.y += q.z * q.x; q.z += q.x * q.y;
    q ^= q >> vec3(16u);
    q.x += q.y * q.z; q.y += q.z * q.x; q.z += q.x * q.y;
    return vec3<f32>(q >> vec3(8u)) / 16777216.0;
}
fn soft_noise(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i).x, hash3(i + vec3(1.0, 0.0, 0.0)).x, u.x), mix(hash3(i + vec3(0.0, 1.0, 0.0)).x, hash3(i + vec3(1.0, 1.0, 0.0)).x, u.x), u.y);
    let b = mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)).x, hash3(i + vec3(1.0, 0.0, 1.0)).x, u.x), mix(hash3(i + vec3(0.0, 1.0, 1.0)).x, hash3(i + vec3(1.0)).x, u.x), u.y);
    return mix(a, b, u.z);
}
fn clouds(p: vec3<f32>) -> f32 { return soft_noise(p) * 0.533 + soft_noise(p * 2.03 + 17.0) * 0.267 + soft_noise(p * 4.1 + 43.0) * 0.133 + soft_noise(p * 8.3 + 71.0) * 0.067; }
fn cells(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = p - i;
    var near = 8.0; var next = 8.0;
    for (var x = -1; x <= 1; x++) { for (var y = -1; y <= 1; y++) { for (var z = -1; z <= 1; z++) {
        let c = vec3(f32(x), f32(y), f32(z));
        let d = distance(c + hash3(i + c), f);
        if d < near { next = near; near = d; } else if d < next { next = d; }
    } } }
    return clamp(next - near, 0.0, 1.0);
}
fn checks(p: vec3<f32>) -> f32 { let q = floor(p + 0.0001); return abs(q.x + q.y + q.z) % 2.0; }
fn bricks(p: vec2<f32>, gap: f32) -> f32 {
    let row = floor(p.y);
    let q = fract(vec2(p.x + 0.5 * (abs(row) % 2.0), p.y));
    let edge = min(q, 1.0 - q);
    return smoothstep(gap * 0.4, gap * 0.6 + 0.0001, min(edge.x, edge.y * 0.5) );
}
fn levels(a: vec4<f32>, low: f32, high: f32) -> vec4<f32> { return clamp((a - low) / (max(abs(high - low), 0.0001) * select(-1.0, 1.0, high >= low)), vec4(0.0), vec4(1.0)); }
fn divide(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> { return a / select(b, vec4(0.0001), abs(b) < vec4(0.0001)); }
fn all_sides(t: texture_2d<f32>, p: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    var w = pow(abs(n), vec3(4.0));
    w /= w.x + w.y + w.z;
    return textureSample(t, pictures, p.zy * vec2(1.0, -1.0)) * w.x + textureSample(t, pictures, p.xz) * w.y + textureSample(t, pictures, p.xy * vec2(1.0, -1.0)) * w.z;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let world = in.world_position.xyz;
    let facing = normalize(pbr.world_normal);
    let toward_eye = normalize(view.world_position - world);
@if(VERTEX_UVS_A)
    let uv = in.uv;
@else
    let uv = vec2(0.0);
@if(VERTEX_COLORS)
    let paint = in.color;
@else
    let paint = vec4(0.0);
");
const END: &str = r"
    pbr.material.base_color = vec4(max(color.rgb, vec3(0.0)), clamp(opacity.x, 0.0, 1.0));
    pbr.material.perceptual_roughness = clamp(roughness.x, 0.045, 1.0);
    pbr.material.metallic = clamp(metal.x, 0.0, 1.0);
    pbr.material.emissive = vec4(max(glow.rgb, vec3(0.0)) * max(strength.x, 0.0), pbr.material.emissive.a);
    // Bumps from the height, without needing texture places on the model.
    let h = height.x * depth.x;
    let px = dpdx(world); let py = dpdy(world);
    let a = cross(py, facing); let b = cross(facing, px);
    let area = dot(px, a);
    let raw = sign(area) * (dpdx(h) * a + dpdy(h) * b) / max(abs(area), 1e-12);
    // Hard edges in a pattern have no real slope, so none passes 45 degrees.
    let slope = raw / max(length(raw), 1.0);
    let sky = weathered(world, facing, pbr.material.base_color.rgb, pbr.material.perceptual_roughness, pbr.material.metallic, normalize(facing - slope));
    pbr.material.base_color = vec4(sky.color, pbr.material.base_color.a);
    pbr.material.perceptual_roughness = sky.rough; pbr.material.metallic = sky.metal;
    pbr.N = sky.n;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
";

impl Graph {
    pub fn wire_into(&self, to: u32, input: usize) -> Option<&Wire> { self.wires.iter().find(|w| w.to == to && w.input == input) }

    /// Connect two nodes, in place of what was connected to that input. Refused when it would run in a circle.
    pub fn connect(&mut self, wire: Wire) -> bool {
        if wire.from == wire.to || wire.from == 0 || self.needs(wire.from, wire.to) { return false; }
        self.wires.retain(|w| (w.to, w.input) != (wire.to, wire.input));
        self.wires.push(wire);
        true
    }
    /// Whether `node` gets anything from `other`.
    fn needs(&self, node: u32, other: u32) -> bool {
        let (mut list, mut seen) = (vec![node], BTreeSet::new());
        while let Some(n) = list.pop() {
            if n == other { return true; }
            if seen.insert(n) { list.extend(self.wires.iter().filter(|w| w.to == n).map(|w| w.from)); }
        }
        false
    }
    pub fn add(&mut self, node: Node) -> u32 {
        let id = self.nodes.keys().max().map_or(1, |m| m + 1);
        self.nodes.insert(id, node);
        id
    }
    pub fn remove(&mut self, id: u32) {
        if id == 0 { return; }
        self.nodes.remove(&id);
        self.wires.retain(|w| w.from != id && w.to != id);
    }

    /// Repair what an edited file may have wrong, so that the rest can rely on it.
    pub fn check(&mut self) -> Result<(), String> {
        if self.nodes.get(&0).is_none_or(|n| n.kind != SURFACE) { return Err("node 0 has to be the Surface".into()); }
        for n in self.nodes.values_mut() {
            let s = spec(&n.kind).ok_or_else(|| format!("there is no node called '{}'", n.kind))?;
            n.values.truncate(s.inputs.len());
            for i in n.values.len()..s.inputs.len() { n.values.push(s.inputs[i].start); }
        }
        let wires = std::mem::take(&mut self.wires);
        for w in wires { if self.nodes.contains_key(&w.from) && self.nodes.get(&w.to).is_some_and(|n| w.input < n.values.len()) { self.connect(w); } }
        Ok(())
    }

    /// Put the nodes in columns, from the first on the left to the surface on the right.
    pub fn arrange(&mut self, height: impl Fn(&Node) -> f32) {
        let mut column: BTreeMap<u32, usize> = self.nodes.keys().map(|n| (*n, 0)).collect();
        for n in self.order().into_iter().rev() { for w in self.wires.iter().filter(|w| w.to == n) { let c = column[&n] + 1; let old = column.get_mut(&w.from).unwrap(); *old = c.max(*old); } }
        // Unused nodes wait on the far left.
        let used: BTreeSet<u32> = self.order().into_iter().collect();
        let last = column.values().max().unwrap_or(&0) + 1;
        for (n, c) in &mut column { if !used.contains(n) { *c = last; } }
        let mut down = BTreeMap::<usize, f32>::new();
        for (n, c) in column {
            let y = down.entry(c).or_default();
            let node = self.nodes.get_mut(&n).unwrap();
            node.at = (c as f32 * -215.0, *y);
            *y += height(node) + 16.0;
        }
        for node in self.nodes.values_mut() { let c = (node.at.0 / -215.0).round() as usize; node.at.1 -= down[&c] * 0.5; }
    }

    /// The nodes the surface depends on, each after those it needs.
    fn order(&self) -> Vec<u32> {
        fn visit(g: &Graph, n: u32, done: &mut Vec<u32>) {
            if done.contains(&n) { return; }
            let mut from: Vec<_> = g.wires.iter().filter(|w| w.to == n).collect();
            from.sort_by_key(|w| w.input);
            for w in from { visit(g, w.from, done); }
            done.push(n);
        }
        let mut done = Vec::new();
        visit(self, 0, &mut done);
        done
    }

    /// The shader, the numbers it reads, and its pictures. Numbers are kept apart, so that changing one needs no new shader.
    pub fn build(&self) -> Result<(String, [Vec4; VALUES], Vec<(String, Kind)>), String> {
        let (mut code, mut values, mut used, mut files) = (START.to_string(), [Vec4::ZERO; VALUES], 0, Vec::<(String, Kind)>::new());
        for id in self.order() {
            let node = &self.nodes[&id];
            let spec = spec(&node.kind).ok_or_else(|| format!("there is no node called '{}'", node.kind))?;
            let mut inputs = Vec::new();
            for (i, input) in spec.inputs.iter().enumerate() {
                inputs.push(match (self.wire_into(id, i), input.edit) {
                    (Some(w), _) => format!("n{}", w.from),
                    (None, Edit::TexturePlace) => "vec4(uv, 0.0, 1.0)".into(),
                    (None, Edit::WorldPlace) => "vec4(world, 1.0)".into(),
                    (None, _) => {
                        if used == VALUES { return Err(format!("too many values; {VALUES} are possible")); }
                        values[used] = Vec4::from(node.values.get(i).copied().unwrap_or(input.start));
                        used += 1;
                        format!("v[{}]", used - 1)
                    }
                });
            }
            if id == 0 {
                for (name, value) in ["color", "roughness", "metal", "glow", "strength", "opacity", "height", "depth"].iter().zip(&inputs) { let _ = writeln!(code, "    let {name} = {value};"); }
                continue;
            }
            let mut line = spec.code.to_string();
            for (i, value) in inputs.iter().enumerate() { line = line.replace(&format!("{{{i}}}"), value); }
            if spec.picture() {
                if node.file.is_empty() { let _ = writeln!(code, "    let n{id} = vec4(1.0);"); continue; }
                let entry = (node.file.clone(), if node.kind == "Data picture" { Kind::Data } else { Kind::Color });
                let slot = files.iter().position(|f| f.0 == entry.0).unwrap_or_else(|| { files.push(entry); files.len() - 1 });
                if slot >= PICTURES { return Err(format!("too many pictures; {PICTURES} different ones are possible")); }
                line = line.replace("{t}", &format!("picture_{slot}"));
            }
            let _ = writeln!(code, "    let n{id} = {line};");
        }
        code.push_str(END);
        Ok((code, values, files))
    }
}

pub type GraphMaterial = ExtendedMaterial<StandardMaterial, GraphExtension>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(ShaderKey)]
pub struct GraphExtension {
    shader: ShaderKey,
    #[uniform(100)]
    values: [Vec4; VALUES],
    #[texture(101)]
    #[sampler(102)]
    picture_0: Option<Handle<Image>>,
    #[texture(103)]
    picture_1: Option<Handle<Image>>,
    #[texture(104)]
    picture_2: Option<Handle<Image>>,
    #[texture(105)]
    picture_3: Option<Handle<Image>>,
}
/// Made from the text of the shader, so equal graphs share one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShaderKey(Uuid);
impl From<&GraphExtension> for ShaderKey { fn from(e: &GraphExtension) -> Self { e.shader } }

impl MaterialExtension for GraphExtension {
    fn fragment_shader() -> ShaderRef { ShaderRef::Default }
    fn specialize(_: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        // The prepass and shadows only need the shape.
        if descriptor.label.as_deref().is_none_or(|l| l.contains("prepass")) { return Ok(()); }
        if let Some(f) = &mut descriptor.fragment { f.shader = AssetId::<Shader>::Uuid { uuid: key.bind_group_data.0 }.into_handle(); }
        Ok(())
    }
}
trait IntoHandle { fn into_handle(self) -> Handle<Shader>; }
impl IntoHandle for AssetId<Shader> {
    fn into_handle(self) -> Handle<Shader> { match self { AssetId::Uuid { uuid } => Handle::Uuid(uuid, std::marker::PhantomData), _ => unreachable!("only made from a Uuid") } }
}

// ---------------------------------------------------------------- the materials of a project

pub struct Entry {
    pub graph: Graph,
    pub handle: Handle<GraphMaterial>,
    /// Text of the file. None if there is none yet.
    pub saved: Option<String>,
    /// Why the last change could not be shown.
    pub error: Option<String>,
    shown: Option<Graph>,
}
impl Entry { pub fn unsaved(&self) -> bool { self.saved.as_deref() != Some(&to_text(&self.graph)) } }

/// Every material by its name. Change a graph here and it shows at once.
#[derive(Resource, Default)]
pub struct Looks(pub BTreeMap<String, Entry>);

pub fn to_text(graph: &Graph) -> String { ron::ser::to_string_pretty(graph, default()).expect("a graph can be written as text") }
pub fn from_text(text: &str) -> Result<Graph, String> {
    let mut g: Graph = ron::from_str(text).map_err(|e| e.to_string())?;
    g.check()?;
    Ok(g)
}

pub fn folder(engine: &Engine) -> PathBuf { engine.assets.join("materials") }

/// Whether this can be the name of a file.
pub fn good_name(name: &str) -> bool { !name.trim().is_empty() && name.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) }

impl Looks {
    pub fn insert(&mut self, name: &str, graph: Graph, materials: &mut Assets<GraphMaterial>) {
        let empty = GraphExtension { shader: ShaderKey(Uuid::nil()), values: [Vec4::ZERO; VALUES], picture_0: None, picture_1: None, picture_2: None, picture_3: None };
        let handle = materials.add(ExtendedMaterial { base: StandardMaterial::default(), extension: empty });
        self.0.insert(name.into(), Entry { graph, handle, saved: None, error: None, shown: None });
    }
    pub fn save(&mut self, name: &str, engine: &Engine) -> Result<PathBuf, String> {
        let entry = self.0.get_mut(name).ok_or("there is no such material")?;
        let (folder, text) = (folder(engine), to_text(&entry.graph));
        let (file, half) = (folder.join(format!("{name}.mat")), folder.join(format!("{name}.tmp")));
        std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&half, &text)).and_then(|_| std::fs::rename(&half, &file)).map_err(|e| format!("could not write {}: {e}", file.display()))?;
        entry.saved = Some(text);
        Ok(file)
    }
}

fn read_files(engine: Res<Engine>, mut looks: ResMut<Looks>, mut materials: ResMut<Assets<GraphMaterial>>, (time, mut wait, mut started): (Res<Time<bevy::time::Real>>, Local<f32>, Local<bool>)) {
    *wait -= time.delta_secs();
    if std::mem::replace(&mut *started, true) && (*wait > 0.0 || !engine.hot_reload) { return; }
    *wait = 1.0;
    for file in std::fs::read_dir(folder(&engine)).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "mat")) {
        let (Some(name), Ok(text)) = (file.file_stem().and_then(|s| s.to_str()), std::fs::read_to_string(&file)) else { continue };
        if looks.bypass_change_detection().0.get(name).is_some_and(|e| e.saved.as_ref() == Some(&text)) { continue; }
        match from_text(&text) {
            Ok(graph) => {
                match looks.0.get_mut(name) { Some(e) => e.graph = graph, None => looks.insert(name, graph, &mut materials) }
                looks.0.get_mut(name).unwrap().saved = Some(text);
            }
            Err(e) => {
                error!("could not read the material {}: {e}", file.display());
                // Remembered, so that it is reported once.
                if !looks.0.contains_key(name) { looks.insert(name, Graph::default(), &mut materials); }
                let entry = looks.0.get_mut(name).unwrap();
                (entry.saved, entry.error) = (Some(text), Some(e));
            }
        }
    }
}

fn show_graphs(mut looks: ResMut<Looks>, mut materials: ResMut<Assets<GraphMaterial>>, mut shaders: ResMut<Assets<Shader>>, mut textures: Textures) {
    for (name, entry) in looks.bypass_change_detection().0.iter_mut() {
        // Moving a node on the desk changes nothing.
        let same = |a: &Graph, b: &Graph| a.wires == b.wires && a.through == b.through && a.two_sided == b.two_sided && a.nodes.len() == b.nodes.len()
            && a.nodes.iter().zip(&b.nodes).all(|((i, n), (j, m))| i == j && n.kind == m.kind && n.values == m.values && n.file == m.file);
        if entry.shown.as_ref().is_some_and(|s| same(s, &entry.graph)) { continue; }
        entry.shown = Some(entry.graph.clone());
        let (code, values, files) = match entry.graph.build() { Ok(b) => b, Err(e) => { entry.error = Some(e); continue } };
        entry.error = None;
        let hash = |salt: u64| { let mut h = DefaultHasher::new(); (salt, &code).hash(&mut h); h.finish() };
        let uuid = Uuid::from_u64_pair(hash(1), hash(2));
        let id = AssetId::Uuid { uuid };
        if !shaders.contains(id) { let _ = shaders.insert(id, Shader::from_wesl(code.clone(), format!("materials/{uuid}.wesl"))); }
        let mut pictures = files.into_iter().map(|(file, kind)| textures.load(file, kind));
        let Some(mut m) = materials.get_mut(&entry.handle) else { warn!("the material {name} is gone"); continue };
        m.base = StandardMaterial {
            alpha_mode: match entry.graph.through { Through::Solid => AlphaMode::Opaque, Through::Glass => AlphaMode::Blend, Through::Light => AlphaMode::Add },
            cull_mode: (!entry.graph.two_sided).then_some(bevy::render::render_resource::Face::Back), double_sided: entry.graph.two_sided, ..default()
        };
        m.extension = GraphExtension { shader: ShaderKey(uuid), values, picture_0: pictures.next(), picture_1: pictures.next(), picture_2: pictures.next(), picture_3: pictures.next() };
    }
}

/// What a mesh was covered with before its object got a `Look`.
#[derive(Component, Clone)]
enum Before { Standard(Handle<StandardMaterial>), Plant(Handle<PlantMaterial>) }

type Covered<'a> = (Entity, Option<&'a MeshMaterial3d<StandardMaterial>>, Option<&'a MeshMaterial3d<PlantMaterial>>, Option<&'a MeshMaterial3d<GraphMaterial>>, Option<&'a Before>, Option<&'a RenderLayers>);

fn cover(
    mut commands: Commands, objects: Query<(Entity, &Look)>, mut removed: RemovedComponents<Look>, looks: Res<Looks>, children: Query<&Children>, parts: Query<Covered, With<Mesh3d>>, live: Query<(), With<Placed>>,
) {
    let mut set = |object: Entity, want: Option<&Handle<GraphMaterial>>| for e in std::iter::once(object).chain(children.iter_descendants(object)) {
        let Ok((e, standard, plant, graph, before, layers)) = parts.get(e) else { continue };
        // Simple shapes that only cast shadows keep doing so.
        if layers.is_some_and(|l| *l == RenderLayers::layer(SHADOW_LAYER)) { continue; }
        let mut e = commands.entity(e);
        match want {
            Some(want) => {
                // The model or block may have put its own material back.
                if let Some(s) = standard { e.try_insert(Before::Standard(s.0.clone())).try_remove::<MeshMaterial3d<StandardMaterial>>(); }
                if let Some(p) = plant { e.try_insert(Before::Plant(p.0.clone())).try_remove::<MeshMaterial3d<PlantMaterial>>(); }
                if graph.is_none_or(|g| g.0 != *want) && (graph.is_some() || standard.is_some() || plant.is_some()) { e.try_insert(MeshMaterial3d(want.clone())); }
            }
            None if graph.is_some() => {
                e.try_remove::<(MeshMaterial3d<GraphMaterial>, Before)>();
                match before { Some(Before::Standard(m)) if standard.is_none() => { e.try_insert(MeshMaterial3d(m.clone())); } Some(Before::Plant(m)) => { e.try_insert(MeshMaterial3d(m.clone())); } _ => {} }
            }
            None => {}
        }
    };
    for e in removed.read().filter(|e| live.contains(*e)) { set(e, None); }
    for (e, look) in &objects { set(e, looks.0.get(&look.material).map(|m| &m.handle)); }
}

pub(crate) struct GraphPlugin;
impl Plugin for GraphPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<GraphMaterial>::default()).init_resource::<Looks>()
            .add_systems(PreUpdate, (read_files, show_graphs).chain())
            .add_systems(PostUpdate, cover.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of every node, all of them used.
    pub fn everything() -> Graph {
        let mut g = Graph::default();
        let mut last = None;
        for s in SPECS.iter().filter(|s| s.name != SURFACE) {
            let mut n = Node::new(s.name, (0.0, 0.0));
            if s.picture() { n.file = "textures/a.png".into(); }
            let id = g.add(n);
            let sum = g.add(Node::new("Add", (0.0, 0.0)));
            assert!(g.connect(Wire { from: id, to: sum, input: 0 }));
            if let Some(l) = last { assert!(g.connect(Wire { from: l, to: sum, input: 1 })); }
            last = Some(sum);
        }
        g.connect(Wire { from: last.unwrap(), to: 0, input: 0 });
        g
    }

    #[test]
    fn every_node_has_its_place_in_the_shader() {
        let (code, _, files) = everything().build().unwrap();
        assert!(!code.contains("{t}") && !code.contains("{0}") && !code.contains("{1}") && !code.contains("{2}") && !code.contains("{3}") && !code.contains("{5}"));
        assert_eq!(files.len(), 1);
        assert_eq!(from_text(&to_text(&everything())).unwrap(), everything());
    }

    #[test]
    fn numbers_do_not_change_the_shader() {
        let mut g = everything();
        let a = g.build().unwrap();
        g.nodes.values_mut().for_each(|n| n.values.iter_mut().for_each(|v| v[0] += 0.1));
        let b = g.build().unwrap();
        assert!(a.0 == b.0 && a.1 != b.1);
    }

    #[test]
    fn circles_are_refused() {
        let mut g = Graph::default();
        let (a, b) = (g.add(Node::new("Add", (0.0, 0.0))), g.add(Node::new("Add", (0.0, 0.0))));
        assert!(g.connect(Wire { from: a, to: b, input: 0 }) && g.connect(Wire { from: b, to: 0, input: 0 }));
        assert!(!g.connect(Wire { from: b, to: a, input: 0 }) && !g.connect(Wire { from: a, to: a, input: 0 }));
        g.remove(a);
        assert_eq!(g.wires.len(), 1);
        assert!(from_text("(nodes: {}, wires: [])").is_err());
    }
}
