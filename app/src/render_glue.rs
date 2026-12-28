//! The one place that knows how `sev-render` is set up.

use glam::Vec2;
use sev_render::{load_library, Lantern, Library, MeshStore, Scene, Tier};
use sev_sim::{Arena, Place};

include!(concat!(env!("OUT_DIR"), "/models.rs"));

const KEYS: [&str; 13] = [
    "zombie_shuffler",
    "zombie_sprinter",
    "zombie_boxer",
    "zombie_hugger",
    "zombie_drummer",
    "zombie_stitcher",
    "zombie_rammer",
    "zombie_lobber",
    "samurai_a",
    "samurai_b",
    "samurai_c",
    "samurai_d",
    "props",
];

/// The file of a place's model, by `Place::index`.
const PLACES: [&str; 4] = ["arena", "bath", "train", "snow"];

/// Parse the packed models, with the one place's as the arena (the fair's while it has none). A missing or broken file leaves that model
/// empty.
pub fn library(place: Place) -> (Library, MeshStore) {
    let wanted = PLACES[place.index()];
    let stands = if MODELS.iter().any(|(k, _)| *k == wanted) {
        wanted
    } else {
        "arena"
    };
    let files: Vec<(&str, &[u8])> = MODELS
        .iter()
        .filter(|(k, _)| KEYS.contains(k) || *k == stands)
        .map(|&(k, b)| (if k == stands { "arena" } else { k }, b))
        .collect();
    load_library(&files).unwrap_or_else(|e| {
        log::error!("models: {e}");
        load_library(&[]).expect("an empty library always loads")
    })
}

pub struct Renderer {
    inner: sev_render::Renderer,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        tier: Tier,
        place: Place,
    ) -> Renderer {
        let (library, store) = library(place);
        Renderer::of(device, queue, format, tier, place, &library, store)
    }

    /// From models that have been read already.
    pub fn of(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        tier: Tier,
        place: Place,
        library: &Library,
        store: MeshStore,
    ) -> Renderer {
        let arena = Arena::of(place);
        let lanterns: Vec<Lantern> = arena
            .lanterns
            .iter()
            .map(|l| Lantern {
                pos: l.pos.into(),
                radius: l.radius,
                intensity: l.intensity,
            })
            .collect();
        let blockers: Vec<(Vec2, Vec2, f32)> = arena
            .blocks
            .iter()
            .map(|b| (b.min, b.max, b.height))
            .collect();
        Renderer {
            inner: sev_render::Renderer::new(
                device, queue, format, store, library, &lanterns, &blockers, tier,
            ),
        }
    }
    pub fn resize(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        self.inner.resize(device, w, h);
    }
    pub fn set_quality(&mut self, device: &wgpu::Device, tier: Tier, scale: f32) {
        self.inner.set_tier(device, tier);
        self.inner.set_render_scale(device, scale);
    }
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        scene: &Scene,
    ) {
        self.inner.render(device, queue, encoder, view, scene);
    }
}
