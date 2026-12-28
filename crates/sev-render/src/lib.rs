//! Severending's renderer. The stage fills a [`Scene`]; [`Renderer`] draws it. See `docs/SPEC.md`, "Look" and "Performance budget".

mod arena;
mod hull;
mod library;
mod lightmap;
mod lod;
mod outfits;
mod renderer;
pub mod scene;
mod shaders;
#[cfg(test)]
mod steam_test;

pub use library::{load_library, MeshStore};
pub use renderer::Renderer;
#[doc(hidden)]
pub use renderer::{SAVE_CASTERS, SAVE_DITHER, SAVE_LIGHTS, SAVE_TAPS};
pub use scene::*;
#[doc(hidden)]
pub use shaders::shader_sources;

#[doc(hidden)]
pub use lightmap::{bake, LightMap};

/// A warm paper lantern baked into the light map.
#[derive(Clone, Copy, Debug)]
pub struct Lantern {
    pub pos: glam::Vec3,
    pub radius: f32,
    pub intensity: f32,
}

/// Limits to request from the adapter: GLES 3 level, raised to the adapter's texture sizes, so the same
/// request works on Vulkan phones and on the GLES fallback.
pub fn pick_adapter_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let have = adapter.limits();
    wgpu::Limits::downlevel_webgl2_defaults()
        .using_resolution(have.clone())
        .or_worse_values_from(&have)
}

/// Optional features worth requesting. Without them the renderer falls back to a wider HDR format.
pub fn pick_adapter_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    adapter.features() & wgpu::Features::RG11B10UFLOAT_RENDERABLE
}
