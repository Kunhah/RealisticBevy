//! Distance fields: for every point near a shape, how far away its surface is. Shaders trace rays through them for soft
//! shadows, occlusion and reflections, which needs no ray tracing hardware. Water collides with them on the CPU.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat},
};

#[derive(Clone)]
pub struct DistanceField {
    size: UVec3,
    low: Vec3,
    cell: f32,
    /// Distances beyond this are cut off.
    far: f32,
    values: Vec<i8>,
    /// Where the shape stands. It is mirrored at x = 0 of this place, so one leg gives two.
    pub origin: Vec3,
}

/// The same for shaders.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct FieldShape {
    /// Lowest point, then the size of a cell.
    low: Vec4,
    /// Number of cells, then the farthest distance.
    size: Vec4,
    origin: Vec4,
}

impl DistanceField {
    /// Read a file made by `tools/build_legs.py`.
    pub fn read(bytes: &[u8], origin: Vec3) -> Self {
        let word = |i: usize| <[u8; 4]>::try_from(&bytes[i * 4..i * 4 + 4]).unwrap();
        let size = UVec3::from_array(std::array::from_fn(|i| u32::from_le_bytes(word(i))));
        let f = |i: usize| f32::from_le_bytes(word(3 + i));
        let values: Vec<i8> = bytes[32..].iter().map(|b| *b as i8).collect();
        assert_eq!(values.len(), size.element_product() as usize);
        Self { size, low: Vec3::new(f(0), f(1), f(2)), cell: f(3), far: f(4), values, origin }
    }

    pub fn shape(&self) -> FieldShape { FieldShape { low: self.low.extend(self.cell), size: self.size.as_vec3().extend(self.far), origin: self.origin.extend(0.0) } }

    pub fn image(&self) -> Image {
        let size = Extent3d { width: self.size.x, height: self.size.y, depth_or_array_layers: self.size.z };
        let mut image = Image::new(size, TextureDimension::D3, self.values.iter().map(|v| *v as u8).collect(), TextureFormat::R8Snorm, RenderAssetUsages::RENDER_WORLD);
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        image
    }

    /// Distance to the surface and the direction away from it. `None` when further than the field reaches.
    pub fn sample(&self, p: Vec3) -> Option<(f32, Vec3)> {
        let side = if p.x < self.origin.x { -1.0 } else { 1.0 };
        let mut q = p - self.origin;
        q.x = q.x.abs();
        let g = (q - self.low) / self.cell;
        if g.cmplt(Vec3::ZERO).any() || g.cmpge(self.size.as_vec3() - 1.0).any() { return None; }
        let (i, f) = (g.as_uvec3(), g.fract());
        let at = |x: u32, y: u32, z: u32| self.values[((i.z + z) * self.size.y * self.size.x + (i.y + y) * self.size.x + i.x + x) as usize] as f32 / 127.0 * self.far;
        let c: [f32; 8] = std::array::from_fn(|k| at(k as u32 & 1, k as u32 >> 1 & 1, k as u32 >> 2));
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let x = [l(c[0], c[1], f.x), l(c[2], c[3], f.x), l(c[4], c[5], f.x), l(c[6], c[7], f.x)];
        let d = l(l(x[0], x[1], f.y), l(x[2], x[3], f.y), f.z);
        if d > self.far * 0.98 { return None; }
        let slope = Vec3::new(
            l(l(c[1] - c[0], c[3] - c[2], f.y), l(c[5] - c[4], c[7] - c[6], f.y), f.z) * side,
            l(x[1] - x[0], x[3] - x[2], f.z),
            l(x[2], x[3], f.y) - l(x[0], x[1], f.y),
        );
        Some((d, slope.normalize_or(Vec3::Y)))
    }
}
