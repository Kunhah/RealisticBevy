//! Texture loading. Bevy does not build mipmaps for PNG/JPEG files, and foliage without them shimmers badly, so
//! they are generated here on the CPU before upload.
use crate::material::ALPHA_CUTOFF;
use bevy::{
    asset::{LoadState, RenderAssetUsages},
    ecs::system::SystemParam,
    image::{ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::TextureFormat,
    tasks::ComputeTaskPool,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Color,
    /// Leaves on cards. Their covered area stays the same at every distance.
    Leaves,
    /// Normal maps, roughness and other numbers.
    Data,
}

/// Textures still loading or waiting for mipmaps. Nothing using them is drawn until they are done.
#[derive(Resource, Default)]
pub struct Loading {
    waiting: Vec<(Handle<Image>, Kind)>,
    known: HashMap<AssetId<Image>, Kind>,
    /// Files that could not be loaded.
    pub failed: Vec<String>,
}
impl Loading {
    pub fn is_done(&self) -> bool { self.waiting.is_empty() }
}

/// Load textures the way the engine wants them.
#[derive(SystemParam)]
pub struct Textures<'w> {
    server: Res<'w, AssetServer>,
    loading: ResMut<'w, Loading>,
}
impl Textures<'_> {
    pub fn load(&mut self, path: impl Into<String>, kind: Kind) -> Handle<Image> {
        let handle = self.server.load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = kind != Kind::Data;
                // Stay off the GPU until the mip chain exists.
                s.asset_usage = RenderAssetUsages::MAIN_WORLD;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    mag_filter: ImageFilterMode::Linear,
                    min_filter: ImageFilterMode::Linear,
                    mipmap_filter: ImageFilterMode::Linear,
                    anisotropy_clamp: 8,
                    ..default()
                });
            })
            .load(path.into());
        self.loading.known.insert(handle.id(), kind);
        // The same file can be asked for twice.
        if !self.loading.waiting.iter().any(|(h, _)| *h == handle) { self.loading.waiting.push((handle.clone(), kind)); }
        handle
    }
}

/// Hot reload: a file changed on disk and was loaded again, so it lacks mipmaps.
pub(crate) fn find_changed(
    mut events: MessageReader<AssetEvent<Image>>,
    mut loading: ResMut<Loading>,
    mut images: ResMut<Assets<Image>>,
) {
    for event in events.read() {
        let AssetEvent::Modified { id } = event else { continue };
        let Some(kind) = loading.known.get(id).copied() else { continue };
        // Our own finished images also count as modified. Only fresh ones are still on the CPU alone.
        if !images.get(*id).is_some_and(|i| i.asset_usage == RenderAssetUsages::MAIN_WORLD && i.data.is_some()) { continue; }
        let Some(handle) = images.get_strong_handle(*id) else { continue };
        if let Some(path) = handle.path() { info!("texture changed: {path}"); }
        if !loading.waiting.iter().any(|(h, _)| h.id() == *id) { loading.waiting.push((handle, kind)); }
    }
}

/// Materials hold on to the old picture until they are touched.
pub fn touch<M: Material>(mut events: MessageReader<AssetEvent<Image>>, loading: Res<Loading>, mut materials: ResMut<Assets<M>>) {
    if !events.read().any(|e| matches!(e, AssetEvent::Modified { id } if loading.known.contains_key(id))) { return; }
    let ids: Vec<_> = materials.ids().collect();
    for id in ids { if let Some(mut m) = materials.get_mut(id) { let _: &mut M = &mut m; } }
}

pub(crate) fn build_mips(mut loading: ResMut<Loading>, mut images: ResMut<Assets<Image>>, server: Res<AssetServer>) {
    if loading.is_done() { return; }
    let Loading { waiting, failed, .. } = &mut *loading;
    let mut work = Vec::new();
    waiting.retain(|(handle, kind)| {
        if let Some(LoadState::Failed(e)) = server.get_load_state(handle) {
            error!("could not load a texture: {e}");
            failed.push(handle.path().map_or_else(String::new, |p| p.to_string()));
            return false;
        }
        let Some(image) = images.get(handle) else { return true };
        let (size, format) = (image.texture_descriptor.size, image.texture_descriptor.format);
        // Asking twice at different times finds the finished image.
        if image.texture_descriptor.mip_level_count > 1 || image.data.is_none() { return false; }
        let srgb = format == TextureFormat::Rgba8UnormSrgb;
        if srgb || format == TextureFormat::Rgba8Unorm {
            work.push((handle.id(), size.width as usize, size.height as usize, srgb, *kind == Kind::Leaves));
        } else {
            warn!("{format:?} textures get no mipmaps");
            images.get_mut(handle).unwrap().asset_usage = RenderAssetUsages::RENDER_WORLD;
        }
        false
    });
    let results = ComputeTaskPool::get().scope(|scope| {
        for (id, w, h, srgb, leaves) in work {
            let data = images.get_mut(id).unwrap().data.take().unwrap();
            scope.spawn(async move { (id, mip_chain(data, w, h, srgb, leaves)) });
        }
    });
    for (id, (data, levels)) in results {
        let mut image = images.get_mut(id).unwrap();
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = levels;
        // Free the CPU copy after upload.
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    }
}

/// Build mipmaps for an image made in code. It must be 8-bit RGBA.
pub fn with_mips(mut image: Image, kind: Kind) -> Image {
    let (size, format) = (image.texture_descriptor.size, image.texture_descriptor.format);
    assert!(matches!(format, TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb), "expected an 8-bit RGBA image, got {format:?}");
    let data = image.data.take().expect("an image with data");
    let (data, levels) = mip_chain(data, size.width as usize, size.height as usize, format == TextureFormat::Rgba8UnormSrgb, kind == Kind::Leaves);
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 8, ..ImageSamplerDescriptor::linear()
    });
    image
}

fn mip_chain(mut data: Vec<u8>, mut w: usize, mut h: usize, srgb: bool, cutout: bool) -> (Vec<u8>, u32) {
    let decode: Vec<f32> = (0..256).map(|i| {
        let v = i as f32 / 255.0;
        if srgb { v.powf(2.2) } else { v }
    }).collect();
    let encode: Vec<u8> = (0..=4095).map(|i| {
        let v = i as f32 / 4095.0;
        ((if srgb { v.powf(1.0 / 2.2) } else { v }) * 255.0 + 0.5) as u8
    }).collect();
    let coverage = |px: &[u8], gain: f32| {
        px.chunks_exact(4).filter(|p| p[3] as f32 * gain > ALPHA_CUTOFF * 255.0).count() as f32 / (px.len() / 4) as f32
    };
    let target = if cutout { coverage(&data, 1.0) } else { 0.0 };
    data.reserve(data.len() / 3 + 64);
    let (mut start, mut levels) = (0, 1);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity(nw * nh * 4);
        let source = &data[start..];
        for y in 0..nh {
            for x in 0..nw {
                let (x1, y1) = ((2 * x + 1).min(w - 1), (2 * y + 1).min(h - 1));
                let at = [(2 * x, 2 * y), (x1, 2 * y), (2 * x, y1), (x1, y1)].map(|(a, b)| (b * w + a) * 4);
                for c in 0..3 {
                    let sum: f32 = at.iter().map(|&i| decode[source[i + c] as usize]).sum();
                    next.push(encode[(sum * 0.25 * 4095.0) as usize]);
                }
                next.push((at.iter().map(|&i| source[i + 3] as u32).sum::<u32>() / 4) as u8);
            }
        }
        if cutout {
            // Averaging alpha makes distant leaves vanish. Rescale it to keep the covered area constant.
            let (mut low, mut high) = (0.25, 6.0);
            for _ in 0..10 {
                let mid = (low + high) * 0.5;
                if coverage(&next, mid) < target { low = mid } else { high = mid }
            }
            for p in next.chunks_exact_mut(4) {
                p[3] = (p[3] as f32 * high).min(255.0) as u8;
            }
        }
        start = data.len();
        data.extend_from_slice(&next);
        (w, h, levels) = (nw, nh, levels + 1);
    }
    (data, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips_have_every_level() {
        let (data, levels) = mip_chain(vec![128; 64 * 16 * 4], 64, 16, true, false);
        assert_eq!(levels, 7);
        let texels = 64 * 16 + 32 * 8 + 16 * 4 + 8 * 2 + 4 + 2 + 1;
        assert_eq!(data.len(), texels * 4);
        assert!(data.iter().all(|v| v.abs_diff(128) <= 1), "an even picture stays even");
    }

    #[test]
    fn thin_leaves_keep_their_area() {
        // One pixel in five is a leaf, scattered: plain averaging would drop nearly all of them below the cutoff.
        let mut n = 1u32;
        let data: Vec<u8> = (0..64 * 64).flat_map(|_| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            [90, 120, 40, if (n >> 16) % 5 == 0 { 255 } else { 0 }]
        }).collect();
        let (data, _) = mip_chain(data, 64, 64, true, true);
        let covered = |texels: &[u8]| texels.chunks_exact(4).filter(|p| p[3] as f32 > ALPHA_CUTOFF * 255.0).count() as f32 / (texels.len() / 4) as f32;
        let first = 64 * 64 * 4;
        // The second level, then the third, against the full picture.
        for (a, b) in [(first, first + 4096), (first + 4096, first + 4096 + 1024)] {
            let share = covered(&data[a..b]) / covered(&data[..first]);
            assert!((0.7..1.4).contains(&share), "{share}");
        }
    }
}
