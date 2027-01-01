//! People: skin, eyes, hair and clothes, on models that move with a skeleton.
//!
//! Such a model is a glTF file without textures. Describe it once in `Characters`: which material belongs to which
//! material name of the file. It can then be placed like any other object, and plays its first animation.
//! Its vertex colours hold baked numbers, not colours: red is how open a point is to the light, green how easily light
//! shines through (ears, nostrils), blue how much dirt has gathered, or on skin how much hair
//! covers it. `tools/build_person.py` makes such files.
use crate::{bake::Light, field::FieldShape, material::{LeafLight, Maps}, settings::Settings, toon::ToonMaterial};
use bevy::{
    gltf::GltfMaterialName,
    light::NotShadowCaster,
    mesh::{MeshVertexBufferLayoutRef, skinning::SkinnedMesh},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{AsBindGroup, CompareFunction, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
    world_serialization::WorldInstanceReady,
};

pub type BodyMaterial = ExtendedMaterial<StandardMaterial, BodyExtension>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tissue {
    /// Light spreads below the surface: soft, reddish edges of shadow, and ears that glow against the sun.
    Skin,
    /// Wet and mirror-like.
    Eye,
    /// Strands on cards with a cutout. They run along the V direction of the texture.
    Hair,
    /// Brows and lashes: finer than a pixel, so they are blended in. Only for small patches, as it is slower per pixel.
    FineHair,
    /// Fabric and leather, with a faint fuzz at the edges and dirt near the ground.
    Cloth,
    /// Sheer knit over skin, see `stocking`.
    Stocking,
}

/// A sheer knit such as nylon tights. It is drawn as one opaque surface that knows the skin below it, so it needs no
/// blending or sorting.
///
/// The mesh needs tangents pointing around the limb, V running from the hem (0) to the toe (1), and in its vertex colours:
/// red = open to the light, green = stretch around, blue = stretch along, where 1 is fabric at rest.
#[derive(Clone, Copy, Debug)]
pub struct Stocking {
    pub thread: Color,
    /// Share of the skin hidden by fabric that is not stretched, 0 to 1.
    pub cover: f32,
    /// Columns and rows of stitches over the whole texture range. Seen only up close.
    pub stitches: Vec2,
    /// The denser band at the hem ends at this V, the denser toe begins at this one.
    pub band: f32,
    pub toe: f32,
}
impl Default for Stocking {
    fn default() -> Self { Self { thread: Color::srgb(0.035, 0.032, 0.036), cover: 0.6, stitches: Vec2::new(360.0, 1300.0), band: 0.08, toe: 0.94 } }
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct Knit {
    /// Colour, then how much light one layer absorbs.
    thread: Vec4,
    /// Stitches around and along, end of the band, start of the toe.
    weave: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(Look)]
pub struct BodyExtension {
    look: Look,
    #[uniform(101)]
    light: LeafLight,
    #[uniform(102)]
    knit: Knit,
    #[texture(103, dimension = "3d")]
    #[sampler(104)]
    field: Option<Handle<Image>>,
    #[texture(105)]
    #[sampler(106)]
    wet: Option<Handle<Image>>,
    #[uniform(107)]
    shape: FieldShape,
    #[texture(108)]
    #[sampler(109)]
    pores: Option<Handle<Image>>,
    /// How often that picture repeats across the skin's own texture, then unused.
    #[uniform(110)]
    pore_scale: Vec4,
    #[texture(111)]
    #[sampler(112)]
    torn: Option<Handle<Image>>,
}
impl From<&BodyExtension> for Look {
    fn from(e: &BodyExtension) -> Self { e.look }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    tissue: Tissue,
    traced: bool,
    pores: bool,
    torn: bool,
}

/// Trace rays through a distance field around this material: soft shadows whose edges bleed red as they do in skin,
/// light shining through thin parts, darkness in hollows, and what the surface mirrors. For `Skin` and `Stocking`.
///
/// `wet` says how wet each place is, by the second texture coordinates of the mesh. Red is wetness.
pub fn traced(mut m: BodyMaterial, field: Handle<Image>, shape: FieldShape, wet: Handle<Image>) -> BodyMaterial {
    let e = &mut m.extension;
    (e.look.traced, e.field, e.wet, e.shape) = (true, Some(field), Some(wet), shape);
    m
}

/// Lines and pores too fine for the skin's own textures, from a small picture that repeats `times` across them.
/// Red and green are the slope of the surface (0.5 is flat), blue is how dark it is. It fades out with distance.
/// Only for `traced` skin.
pub fn pores(mut m: BodyMaterial, picture: Handle<Image>, times: Vec2) -> BodyMaterial {
    let e = &mut m.extension;
    (e.look.pores, e.pores, e.pore_scale) = (true, Some(picture), times.extend(0.0).extend(0.0));
    m
}

/// Holes and runs in a stocking, by its first texture coordinates. Red is 1 where the fabric is gone, green is 1 where
/// only the threads around the limb are left. Whatever lies below shows through holes, so draw the skin as well.
pub fn torn(mut m: BodyMaterial, picture: Handle<Image>) -> BodyMaterial {
    (m.extension.look.torn, m.extension.torn, m.base.alpha_mode) = (true, Some(picture), AlphaMode::Mask(0.5));
    m
}

pub fn body(tissue: Tissue, maps: &Maps, tint: Color) -> BodyMaterial {
    body_from(tissue, maps.base(tint))
}

/// The same for a material of your own, for example without textures.
pub fn body_from(tissue: Tissue, base: StandardMaterial) -> BodyMaterial {
    let base = match tissue {
        // Skin and hair reflect 2.8 and 4.6 percent of light from the front.
        Tissue::Skin => StandardMaterial { reflectance: 0.42, alpha_mode: AlphaMode::Opaque, ..base },
        Tissue::Eye => StandardMaterial { reflectance: 0.4, perceptual_roughness: 0.09, alpha_mode: AlphaMode::Opaque, ..base },
        Tissue::Hair => StandardMaterial { reflectance: 0.5, cull_mode: None, double_sided: false, ..base },
        Tissue::FineHair => StandardMaterial { reflectance: 0.5, cull_mode: None, double_sided: false, alpha_mode: AlphaMode::Blend, ..base },
        Tissue::Cloth => StandardMaterial { reflectance: 0.3, alpha_mode: AlphaMode::Opaque, cull_mode: None, double_sided: true, ..base },
        Tissue::Stocking => StandardMaterial { reflectance: 0.42, alpha_mode: AlphaMode::Opaque, ..base },
    };
    ExtendedMaterial { base, extension: BodyExtension { look: Look { tissue, traced: false, pores: false, torn: false }, light: LeafLight::new(0.0), knit: Knit::default(), field: None, wet: None, shape: FieldShape::default(), pores: None, pore_scale: Vec4::ONE, torn: None } }
}

/// `skin` is what shows through.
pub fn stocking(skin: StandardMaterial, fabric: Stocking) -> BodyMaterial {
    let mut m = body_from(Tissue::Stocking, skin);
    let absorb = -(1.0 - fabric.cover.clamp(0.0, 0.99)).ln();
    m.extension.knit = Knit { thread: fabric.thread.to_linear().to_vec3().extend(absorb), weave: fabric.stitches.extend(fabric.band).extend(fabric.toe) };
    m
}

impl MaterialExtension for BodyExtension {
    fn specialize(_: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>)
        -> Result<(), SpecializedMeshPipelineError> {
        let (Look { tissue, traced, pores, torn }, key) = (key.bind_group_data, key.mesh_key);
        // This hook also runs for the depth prepass and shadow maps.
        let prepass = descriptor.label.as_deref().is_none_or(|l| l.contains("prepass"));
        let Some(fragment) = &mut descriptor.fragment else { return Ok(()) };
        if prepass {
            match tissue {
                Tissue::Hair => {}
                Tissue::Stocking if torn => fragment.shader_defs.push("LEAF_TORN".into()),
                _ => { fragment.shader_defs.push("LEAF_SOLID".into()); return Ok(()); }
            }
            match descriptor.multisample.count {
                2 => fragment.shader_defs.push("LEAF_2X".into()),
                4 => fragment.shader_defs.push("LEAF_4X".into()),
                _ => {}
            }
            return Ok(());
        }
        fragment.shader_defs.push(match tissue { Tissue::Skin => "BODY_SKIN", Tissue::Eye => "BODY_EYE", Tissue::Hair | Tissue::FineHair => "BODY_HAIR", Tissue::Cloth => "BODY_CLOTH", Tissue::Stocking => "BODY_STOCKING" }.into());
        if traced { fragment.shader_defs.push("BODY_TRACED".into()); }
        if torn { fragment.shader_defs.push("BODY_TORN".into()); }
        if pores && traced { fragment.shader_defs.push("BODY_PORES".into()); }
        // Without baked light there is nothing to read, so the general material steps in.
        if key.contains(MeshPipelineKey::IRRADIANCE_VOLUME) { fragment.shader_defs.push("BODY_LIT".into()); }
        if tissue == Tissue::FineHair { fragment.shader_defs.push("BODY_BLEND".into()); }
        if tissue == Tissue::Hair || torn {
            // As for leaves: the prepass has cut out the strands or holes, so each pixel is shaded once.
            if key.contains(MeshPipelineKey::DEPTH_PREPASS) && let Some(depth) = &mut descriptor.depth_stencil {
                depth.depth_write_enabled = Some(false);
                depth.depth_compare = Some(CompareFunction::Equal);
            } else { fragment.shader_defs.push("BODY_DISCARD".into()); }
        }
        Ok(())
    }
    fn fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/body.wesl".into() }
    fn prepass_fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/leaf_prepass.wesl".into() }
}

pub(crate) fn apply_settings(
    (settings, light): (Res<Settings>, Res<Light>),
    mut last: Local<Option<f32>>,
    mut new: MessageReader<AssetEvent<BodyMaterial>>,
    mut materials: ResMut<Assets<BodyMaterial>>,
) {
    let all = *last != Some(settings.bounce) || light.is_changed();
    *last = Some(settings.bounce);
    let mut ids: Vec<_> = new.read().filter_map(|e| if let AssetEvent::Added { id } = e { Some(*id) } else { None }).collect();
    if all { ids = materials.ids().collect(); }
    for id in ids {
        // Hair must not thin out in front of the camera as leaves do.
        if let Some(mut m) = materials.get_mut(id) { m.extension.light.update(&Settings { near_fade: 0.0, ..settings.clone() }, &light); }
    }
}

/// How to dress a glTF file.
#[derive(Clone, Default)]
pub struct Character {
    /// By the name of the material in the file.
    pub materials: HashMap<String, Handle<BodyMaterial>>,
    /// Materials whose shadow nobody would miss, such as eyelashes.
    pub shadowless: Vec<String>,
    /// Drawn like anime instead: these take the place of `materials`.
    pub toon: HashMap<String, Handle<ToonMaterial>>,
    /// The ink line around every part in `toon`.
    pub line: Option<Handle<ToonMaterial>>,
    /// Show this file in place of the one it is registered under. Levels then need not know about it.
    pub file: Option<String>,
}

/// Characters by the path of their file, for example `objects/hiker.glb`.
#[derive(Resource, Default)]
pub struct Characters(pub HashMap<String, Character>);

/// A model has appeared. Should it be a character, dress it and bring it to life.
pub(crate) fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    (characters, server): (Res<Characters>, Res<AssetServer>),
    (roots, children): (Query<&WorldAssetRoot>, Query<&Children>),
    (parts, players): (Query<(&GltfMaterialName, &Mesh3d, Option<&SkinnedMesh>, &Transform, &ChildOf)>, Query<(), With<AnimationPlayer>>),
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Some(path) = roots.get(ready.entity).ok().and_then(|r| r.0.path().map(|p| p.without_label().to_string())) else { return };
    let Some(character) = characters.0.get(&path).or_else(|| characters.0.values().find(|c| c.file.as_ref() == Some(&path))) else { return };
    for e in children.iter_descendants(ready.entity) {
        if let Ok((name, mesh, skin, place, parent)) = parts.get(e) {
            if let Some(m) = character.toon.get(&name.0) {
                commands.entity(e).remove::<MeshMaterial3d<StandardMaterial>>().insert(MeshMaterial3d(m.clone()));
                if let Some(line) = &character.line {
                    let mut hull = commands.spawn((mesh.clone(), *place, MeshMaterial3d(line.clone()), NotShadowCaster, ChildOf(parent.parent())));
                    if let Some(s) = skin { hull.insert(s.clone()); }
                }
                continue;
            }
            match character.materials.get(&name.0) {
                Some(m) => { commands.entity(e).remove::<MeshMaterial3d<StandardMaterial>>().insert(MeshMaterial3d(m.clone())); }
                None => warn!("{path} has a material '{}' that its character does not describe", name.0),
            }
            if character.shadowless.contains(&name.0) { commands.entity(e).insert(NotShadowCaster); }
        }
        if players.contains(e) {
            let (graph, clip) = AnimationGraph::from_clip(server.load(GltfAssetLabel::Animation(0).from_asset(path.clone())));
            let mut player = AnimationPlayer::default();
            player.play(clip).repeat();
            commands.entity(e).insert((AnimationGraphHandle(graphs.add(graph)), player));
        }
    }
}
