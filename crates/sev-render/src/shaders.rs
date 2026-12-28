//! WGSL sources. Each pass is the shared header plus its own file.

const COMMON: &str = include_str!("shaders/common.wgsl");
pub(crate) const STEAM: &str = include_str!("shaders/steam.wgsl");
const MESH: &str = include_str!("shaders/mesh.wgsl");
const SHADOW: &str = include_str!("shaders/shadow.wgsl");
const DECAL: &str = include_str!("shaders/decal.wgsl");
const SPRITE: &str = include_str!("shaders/sprite.wgsl");
const TRAIL: &str = include_str!("shaders/trail.wgsl");
const OUTLINE: &str = include_str!("shaders/outline.wgsl");
const POST: &str = include_str!("shaders/post.wgsl");

/// Every shader module the renderer builds, by name.
pub fn shader_sources() -> Vec<(&'static str, String)> {
    vec![
        ("mesh", format!("{COMMON}\n{STEAM}\n{MESH}")),
        ("shadow", format!("{COMMON}\n{SHADOW}")),
        ("decal", format!("{COMMON}\n{DECAL}")),
        ("sprite", format!("{COMMON}\n{SPRITE}")),
        ("trail", format!("{COMMON}\n{TRAIL}")),
        ("outline", format!("{COMMON}\n{OUTLINE}")),
        ("post", POST.to_string()),
    ]
}
