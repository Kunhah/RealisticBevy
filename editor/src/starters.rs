//! Materials to begin with. Each is an ordinary graph that can be changed in every part.
use crate::canvas::height;
use stillwood::graph::{Graph, Node, Through, Wire};

struct Make(Graph);
impl Make {
    fn node(&mut self, kind: &str, values: &[(usize, [f32; 4])]) -> u32 {
        let mut n = Node::new(kind, (0.0, 0.0));
        for (i, v) in values { n.values[*i] = *v; }
        self.0.add(n)
    }
    fn wire(&mut self, from: u32, to: u32, input: usize) { assert!(self.0.connect(Wire { from, to, input })); }
    fn surface(&mut self, values: &[(usize, [f32; 4])]) { for (i, v) in values { self.0.nodes.get_mut(&0).unwrap().values[*i] = *v; } }
}
const fn n(v: f32) -> [f32; 4] { [v; 4] }
const fn c(r: f32, g: f32, b: f32) -> [f32; 4] { [r, g, b, 1.0] }
// The inputs of the surface.
const COLOR: usize = 0; const ROUGH: usize = 1; const METAL: usize = 2; const GLOW: usize = 3; const STRENGTH: usize = 4; const OPACITY: usize = 5; const HEIGHT: usize = 6; const DEPTH: usize = 7;

pub const STARTERS: [&str; 11] = ["Plain", "Rusty metal", "Bricks", "Wood", "Snowy rock", "Tiles", "Lava", "Water", "Glass", "Hologram", "Painted ground"];

pub fn starter(name: &str) -> Graph {
    let mut m = Make(Graph::default());
    match name {
        "Rusty metal" => {
            let noise = m.node("Noise", &[(1, n(0.35))]);
            let rust = m.node("Levels", &[(1, n(0.46)), (2, n(0.6))]);
            let fine = m.node("Noise", &[(1, n(0.05))]);
            let brown = m.node("Three colors", &[(1, c(0.06, 0.02, 0.01)), (2, c(0.24, 0.085, 0.03)), (3, c(0.42, 0.19, 0.08))]);
            let color = m.node("Mix", &[(0, c(0.5, 0.51, 0.53))]);
            let rough = m.node("Mix", &[(0, n(0.32)), (1, n(0.95))]);
            let metal = m.node("Invert", &[]);
            m.wire(noise, rust, 0); m.wire(fine, brown, 0); m.wire(brown, color, 1);
            m.wire(rust, color, 2); m.wire(rust, rough, 2); m.wire(rust, metal, 0);
            m.wire(color, 0, COLOR); m.wire(rough, 0, ROUGH); m.wire(metal, 0, METAL); m.wire(rust, 0, HEIGHT);
            m.surface(&[(DEPTH, n(0.004))]);
        }
        "Bricks" => {
            let bricks = m.node("Bricks", &[(1, [4.0, 8.0, 0.0, 0.0]), (2, n(0.07))]);
            let noise = m.node("Noise", &[(1, n(0.12))]);
            let red = m.node("Three colors", &[(1, c(0.12, 0.035, 0.025)), (2, c(0.29, 0.085, 0.05)), (3, c(0.42, 0.17, 0.1))]);
            let color = m.node("Mix", &[(0, c(0.36, 0.34, 0.31))]);
            m.wire(noise, red, 0); m.wire(red, color, 1); m.wire(bricks, color, 2);
            m.wire(color, 0, COLOR); m.wire(bricks, 0, HEIGHT);
            m.surface(&[(ROUGH, n(0.9)), (DEPTH, n(0.008))]);
        }
        "Wood" => {
            let noise = m.node("Noise", &[(1, n(0.6))]);
            let bend = m.node("Distort", &[(2, n(0.25))]);
            let place = m.node("World place", &[]);
            let rings = m.node("Stripes", &[(1, [1.0, 0.0, 0.25, 0.0]), (2, n(0.09))]);
            let color = m.node("Three colors", &[(1, c(0.13, 0.055, 0.02)), (2, c(0.27, 0.13, 0.05)), (3, c(0.4, 0.22, 0.1))]);
            m.wire(place, bend, 0); m.wire(noise, bend, 1); m.wire(bend, rings, 0); m.wire(rings, color, 0);
            m.wire(color, 0, COLOR); m.wire(rings, 0, HEIGHT);
            m.surface(&[(ROUGH, n(0.62)), (DEPTH, n(0.0012))]);
        }
        "Snowy rock" => {
            let cells = m.node("Noise", &[(1, n(0.45))]);
            let rock = m.node("Three colors", &[(1, c(0.05, 0.048, 0.045)), (2, c(0.17, 0.16, 0.15)), (3, c(0.33, 0.31, 0.29))]);
            let facing = m.node("Facing", &[]);
            let up = m.node("Take Y", &[]);
            let rag = m.node("Multiply", &[(1, n(0.5))]);
            let sum = m.node("Add", &[]);
            let snow = m.node("Levels", &[(1, n(0.75)), (2, n(0.9))]);
            let color = m.node("Mix", &[(1, c(0.82, 0.86, 0.92))]);
            m.wire(cells, rock, 0); m.wire(facing, up, 0); m.wire(cells, rag, 0); m.wire(up, sum, 0); m.wire(rag, sum, 1); m.wire(sum, snow, 0);
            m.wire(rock, color, 0); m.wire(snow, color, 2);
            m.wire(color, 0, COLOR); m.wire(cells, 0, HEIGHT);
            m.surface(&[(ROUGH, n(0.85)), (DEPTH, n(0.05))]);
        }
        "Tiles" => {
            let checks = m.node("Checks", &[(1, n(0.25))]);
            let color = m.node("Mix", &[(0, c(0.03, 0.03, 0.035)), (1, c(0.75, 0.73, 0.68))]);
            m.wire(checks, color, 2); m.wire(color, 0, COLOR);
            m.surface(&[(ROUGH, n(0.18))]);
        }
        "Lava" => {
            let place = m.node("World place", &[]);
            let flow = m.node("Scroll", &[(1, [0.03, 0.05, 0.02, 0.0])]);
            let noise = m.node("Noise", &[(1, n(0.4))]);
            let bend = m.node("Distort", &[(2, n(0.35))]);
            let cells = m.node("Cells", &[(1, n(0.35))]);
            let crust = m.node("Levels", &[(1, n(0.02)), (2, n(0.16))]);
            let hot = m.node("Invert", &[]);
            let glow = m.node("Three colors", &[(1, c(0.0, 0.0, 0.0)), (2, c(1.0, 0.1, 0.005)), (3, c(1.0, 0.65, 0.12))]);
            m.wire(place, flow, 0); m.wire(flow, bend, 0); m.wire(noise, bend, 1); m.wire(bend, cells, 0); m.wire(cells, crust, 0); m.wire(crust, hot, 0); m.wire(hot, glow, 0);
            m.wire(glow, 0, GLOW); m.wire(crust, 0, HEIGHT);
            m.surface(&[(COLOR, c(0.025, 0.02, 0.018)), (ROUGH, n(0.9)), (STRENGTH, n(1.0)), (DEPTH, n(0.04))]);
        }
        "Water" => {
            m.0.through = Through::Glass;
            let place = m.node("World place", &[]);
            let (a, b) = (m.node("Scroll", &[(1, [0.12, 0.06, 0.05, 0.0])]), m.node("Scroll", &[(1, [-0.08, 0.04, 0.1, 0.0])]));
            let (na, nb) = (m.node("Noise", &[(1, n(0.7))]), m.node("Noise", &[(1, n(0.45))]));
            let sum = m.node("Mix", &[(2, n(0.5))]);
            let edge = m.node("Edge", &[(0, n(2.5))]);
            let clear = m.node("Mix", &[(0, n(0.72)), (1, n(0.97))]);
            for (s, k) in [(a, na), (b, nb)] { m.wire(place, s, 0); m.wire(s, k, 0); }
            m.wire(na, sum, 0); m.wire(nb, sum, 1); m.wire(sum, 0, HEIGHT); m.wire(edge, clear, 2); m.wire(clear, 0, OPACITY);
            m.surface(&[(COLOR, c(0.01, 0.045, 0.05)), (ROUGH, n(0.06)), (DEPTH, n(0.05))]);
        }
        "Glass" => {
            m.0.through = Through::Glass;
            let edge = m.node("Edge", &[(0, n(2.0))]);
            let clear = m.node("Mix", &[(0, n(0.12)), (1, n(0.8))]);
            m.wire(edge, clear, 2); m.wire(clear, 0, OPACITY);
            m.surface(&[(COLOR, c(0.55, 0.75, 0.72)), (ROUGH, n(0.05))]);
        }
        "Hologram" => {
            (m.0.through, m.0.two_sided) = (Through::Light, true);
            let place = m.node("World place", &[]);
            let up = m.node("Scroll", &[(1, [0.0, -0.12, 0.0, 0.0])]);
            let lines = m.node("Stripes", &[(2, n(0.05))]);
            let dim = m.node("Mix", &[(0, n(0.25)), (1, n(1.0))]);
            let edge = m.node("Edge", &[(0, n(1.6))]);
            let all = m.node("Multiply", &[]);
            let color = m.node("Multiply", &[(1, c(0.1, 0.65, 1.0))]);
            m.wire(place, up, 0); m.wire(up, lines, 0); m.wire(lines, dim, 2); m.wire(edge, all, 0); m.wire(dim, all, 1); m.wire(all, color, 0); m.wire(color, 0, GLOW);
            m.surface(&[(COLOR, c(0.0, 0.0, 0.0)), (ROUGH, n(1.0)), (STRENGTH, n(1.5))]);
        }
        "Painted ground" => {
            let paint = m.node("Painted ground", &[]);
            let (wide, fine) = (m.node("Noise", &[(1, n(3.5))]), m.node("Noise", &[(1, n(0.22))]));
            let grass = m.node("Three colors", &[(1, c(0.045, 0.075, 0.02)), (2, c(0.085, 0.125, 0.04)), (3, c(0.17, 0.17, 0.065))]);
            let layers = m.node("Layers", &[]);
            let shade = m.node("Mix", &[(0, n(0.6)), (1, n(1.35))]);
            let color = m.node("Multiply", &[]);
            m.wire(wide, grass, 0); m.wire(paint, layers, 0); m.wire(grass, layers, 1); m.wire(fine, shade, 2); m.wire(layers, color, 0); m.wire(shade, color, 1);
            m.wire(color, 0, COLOR); m.wire(fine, 0, HEIGHT);
            m.surface(&[(ROUGH, n(0.95)), (DEPTH, n(0.03))]);
        }
        _ => {}
    }
    m.0.arrange(height);
    m.0
}

/// A material that shows one picture.
pub fn from_picture(file: &str, all_sides: bool) -> Graph {
    let mut m = Make(Graph::default());
    let p = m.node(if all_sides { "Picture from all sides" } else { "Picture" }, &[]);
    m.0.nodes.get_mut(&p).unwrap().file = file.into();
    m.wire(p, 0, COLOR);
    m.0.arrange(height);
    m.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_starter_is_a_material() {
        for name in STARTERS {
            let g = starter(name);
            g.build().unwrap();
            assert!(name == "Plain" || !g.wires.is_empty(), "{name} is only a plain surface");
        }
    }
}
