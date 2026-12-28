//! A busy demonstration frame built from whatever library it is given.

use glam::{Mat4, Quat, Vec2, Vec3};
use sev_render::*;

/// Instance every drawn node of a model. `pose` gives each joint its local rotation.
pub fn pose(
    scene: &mut Scene,
    model: &Model,
    root: Mat4,
    mut joint: impl FnMut(&str) -> Quat,
    mut style: impl FnMut(&str, &mut Instance) -> bool,
) {
    let mut world: Vec<Mat4> = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let parent = node.parent.map_or(root, |p| world[p]);
        let m = parent * Mat4::from_rotation_translation(joint(&node.name), node.offset);
        world.push(m);
        if let Some(mesh) = node.mesh {
            let hidden = ["cap_", "seam_"].iter().any(|h| node.name.starts_with(h));
            if hidden || node.name == "sword" {
                continue;
            }
            let mut instance = Instance::new(mesh, m);
            if style(&node.name, &mut instance) {
                scene.instances.push(instance);
            }
        }
    }
}

fn hash(n: u32) -> f32 {
    let v = (n as f32 * 91.3458 + 13.7).sin() * 43758.547;
    v - v.floor()
}

fn swing(name: &str, phase: f32, kind: u32) -> Quat {
    let s = phase.sin();
    let side = if name.ends_with("_l") { 1.0 } else { -1.0 };
    match name {
        n if n.starts_with("thigh") => Quat::from_rotation_x(s * side * 0.55),
        n if n.starts_with("shin") => Quat::from_rotation_x((-s * side).max(0.0) * 0.6),
        n if n.starts_with("upper_arm") => {
            let reach = match kind % 3 {
                0 => -1.35,
                1 => -0.5 + s * side * 0.9,
                _ => -0.95,
            };
            Quat::from_rotation_x(reach + s * 0.12) * Quat::from_rotation_z(side * 0.22)
        }
        n if n.starts_with("forearm") => {
            Quat::from_rotation_x(if kind % 3 == 2 { -1.1 } else { -0.25 })
        }
        "torso" => Quat::from_rotation_x(0.16 + 0.04 * s) * Quat::from_rotation_y(s * 0.1),
        "head" => Quat::from_rotation_z(s * 0.16) * Quat::from_rotation_x(-0.22),
        _ => Quat::IDENTITY,
    }
}

fn blob(scene: &mut Scene, at: Vec3, r: f32) {
    scene.decals.push(Decal {
        shape: DecalShape::Blob,
        pos: Vec3::new(at.x, 0.0, at.z),
        yaw: 0.0,
        size: Vec2::splat(r),
        color: [0.0, 0.0, 0.02, 0.55],
        fill: 0.0,
        dashed: false,
    });
}

pub const AMBER: [f32; 4] = [1.0, 0.50, 0.04, 0.95];
pub const MAGENTA: [f32; 4] = [1.0, 0.05, 0.50, 0.95];
/// Outline of each seat: colour, and width in metres.
pub const SEATS: [[f32; 4]; 2] = [[1.0, 0.13, 0.03, 0.035], [0.02, 0.80, 0.85, 0.035]];

#[allow(clippy::too_many_arguments)]
fn decal(
    shape: DecalShape,
    x: f32,
    z: f32,
    yaw: f32,
    size: (f32, f32),
    color: [f32; 4],
    fill: f32,
    dashed: bool,
) -> Decal {
    Decal {
        shape,
        pos: Vec3::new(x, 0.0, z),
        yaw,
        size: Vec2::new(size.0, size.1),
        color,
        fill,
        dashed,
    }
}

/// The stalls, standing: the renderer leaves them to the stage.
fn stalls(scene: &mut Scene, library: &Library) {
    for node in &library.arena.nodes {
        if let Some(mesh) = node.mesh.filter(|_| node.name.starts_with("stall_")) {
            scene
                .instances
                .push(Instance::new(mesh, Mat4::from_translation(node.offset)));
        }
    }
}

/// Both samurai with their swords, each at a place and turned by an angle.
fn heroes(scene: &mut Scene, library: &Library, stand: [(Vec3, f32); 2]) {
    for (k, (at, yaw)) in stand.into_iter().enumerate() {
        let model = [&library.samurai_a, &library.samurai_b][k];
        let root = Mat4::from_translation(at) * Mat4::from_rotation_y(yaw);
        pose(
            scene,
            model,
            root,
            |n| match n {
                n if n.starts_with("upper_arm") => {
                    Quat::from_rotation_x(-1.25)
                        * Quat::from_rotation_z(if n.ends_with('l') { -0.25 } else { 0.25 })
                }
                "thigh_l" => Quat::from_rotation_x(-0.55),
                "thigh_r" => Quat::from_rotation_x(0.45),
                "shin_l" => Quat::from_rotation_x(0.45),
                n if n.starts_with("scarf") => Quat::from_rotation_x(0.55),
                _ => Quat::IDENTITY,
            },
            |_, inst| {
                inst.outline = SEATS[k];
                true
            },
        );
        if let Some(sword) = model.find("sword").and_then(|i| model.nodes[i].mesh) {
            let angle: f32 = if k == 0 { 1.25 } else { -0.5 };
            let grip = root
                * Mat4::from_translation(Vec3::new(0.0, 1.05, 0.42))
                * Mat4::from_rotation_y(angle);
            scene.instances.push(Instance {
                outline: SEATS[k],
                outfit: 0,
                ..Instance::new(sword, grip)
            });
        }
        blob(scene, at, 0.65);
    }
}

/// Where [`hidden`] looks, and where its two samurai stand: one behind the roof of a stall, one behind a throng.
pub const HIDDEN: [Vec3; 2] = [Vec3::new(-10.2, 0.0, -5.6), Vec3::new(-3.4, 0.0, -1.0)];

/// The two samurai where they are hard to see.
pub fn hidden(library: &Library, time: f32) -> Scene {
    let mut scene = busy(library, Vec3::new(-6.0, 0.0, -1.5), time, false);
    // Everything but the scenery makes room for the scene.
    scene.instances.clear();
    scene.decals.clear();
    scene.trails.clear();
    scene.sprites.clear();
    scene.lights.clear();
    stalls(&mut scene, library);
    heroes(&mut scene, library, HIDDEN.map(|at| (at, 0.4)));
    let models = [&library.shuffler, &library.sprinter, &library.boxer];
    for i in 0..5u32 {
        let at = HIDDEN[1] + Vec3::new(i as f32 * 0.62 - 1.3, 0.0, 0.75 + (i % 2) as f32 * 0.5);
        let root = Mat4::from_translation(at) * Mat4::from_rotation_y(3.0 + hash(i) * 0.6);
        pose(
            &mut scene,
            models[i as usize % 3],
            root,
            |n| swing(n, i as f32, i),
            |_, _| true,
        );
        blob(&mut scene, at, 0.55);
    }
    scene
}

/// Two samurai, about forty zombies and pieces, every telegraph, trails and particles.
pub fn busy(library: &Library, focus: Vec3, time: f32, crowd: bool) -> Scene {
    let mut scene = Scene {
        time,
        focus,
        ..Scene::default()
    };
    scene.camera = Camera {
        eye: focus + Vec3::new(0.0, 14.0, 11.0),
        target: focus + Vec3::new(0.0, 0.3, -0.3),
        fov_y: 0.62,
    };
    let models = [&library.shuffler, &library.sprinter, &library.boxer];
    let count = if crowd { 40 } else { 5 };
    for i in 0..count {
        let a = i as f32 * 2.39996;
        let r =
            2.9 + (i as f32 / count as f32).sqrt() * if crowd { 8.5 } else { 5.0 } + hash(i) * 0.8;
        let mut at = focus + Vec3::new(a.cos() * r * 1.35, 0.0, a.sin() * r * 0.75);
        at.x = at.x.clamp(-22.0, 22.0);
        let to = focus - at;
        let yaw = to.x.atan2(to.z) + (hash(i + 7) - 0.5) * 0.7;
        let kind = i % 3;
        let phase = time * 6.0 + i as f32 * 1.7;
        let split = i % 7 == 3;
        let root = Mat4::from_translation(at) * Mat4::from_rotation_y(yaw);
        let flash = if i == 8 { 0.85 } else { 0.0 };
        let opacity = if i == 12 { 0.45 } else { 1.0 };
        let glow = if i == 5 {
            [1.6, 0.12, 0.7]
        } else if i == 10 {
            [1.4, 0.65, 0.05]
        } else {
            [0.0; 3]
        };
        pose(
            &mut scene,
            models[kind as usize],
            root,
            |n| swing(n, phase, i),
            |name, inst| {
                inst.flash = flash;
                inst.opacity = opacity;
                inst.glow = glow;
                // Some have lost their upper half: draw the legs only.
                !split
                    || ["pelvis", "thigh", "shin", "foot"]
                        .iter()
                        .any(|p| name.starts_with(p))
            },
        );
        blob(&mut scene, at, 0.55);
        if split {
            // The upper half crawls nearby.
            let near = at + Vec3::new(0.9, -0.62, 0.3);
            let root = Mat4::from_translation(near)
                * Mat4::from_rotation_y(yaw + 0.5)
                * Mat4::from_translation(Vec3::new(0.0, 0.9, 0.0))
                * Mat4::from_rotation_x(0.5)
                * Mat4::from_translation(Vec3::new(0.0, -0.93, 0.0));
            pose(
                &mut scene,
                models[kind as usize],
                root,
                |n| swing(n, phase, 0),
                |name, _| {
                    !["pelvis", "thigh", "shin", "foot"]
                        .iter()
                        .any(|p| name.starts_with(p))
                },
            );
            blob(&mut scene, near, 0.5);
        }
    }

    let stand = [
        (focus + Vec3::new(-0.9, 0.0, 0.2), -0.6f32),
        (focus + Vec3::new(2.0, 0.55, 1.5), 2.2),
    ];
    stalls(&mut scene, library);
    heroes(&mut scene, library, stand);
    let (at, yaw) = stand[0];
    let points = (0..12)
        .map(|i| {
            let t = i as f32 / 11.0;
            let a = yaw + 1.25 - 3.0 * (1.0 - t);
            let dir = Vec3::new(a.sin(), 0.0, a.cos());
            let hub = at
                + Vec3::new(0.0, 1.05 + (1.0 - t) * 0.25, 0.0)
                + Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.42;
            (hub + dir * 0.8, hub + dir * 2.75)
        })
        .collect();
    scene.trails.push(Trail {
        points,
        color: [1.0, 0.22, 0.06],
        alpha: 0.95,
    });
    scene.lights.push(PointLight {
        pos: at + Vec3::new(1.8, 1.4, 0.8),
        radius: 3.5,
        color: [1.2, 0.9, 0.7],
    });

    let f = focus;
    scene.decals.extend([
        decal(
            DecalShape::Arc { half_angle: 1.2 },
            f.x - 4.4,
            f.z + 1.2,
            1.9,
            (1.9, 0.0),
            AMBER,
            0.65,
            false,
        ),
        decal(
            DecalShape::Arc { half_angle: 1.2 },
            f.x + 4.6,
            f.z - 0.9,
            -1.2,
            (1.9, 0.0),
            MAGENTA,
            0.4,
            true,
        ),
        decal(
            DecalShape::Lane,
            f.x + 6.8,
            f.z + 3.4,
            -2.1,
            (0.7, 6.0),
            MAGENTA,
            0.55,
            true,
        ),
        decal(
            DecalShape::Disc,
            f.x - 3.2,
            f.z + 4.0,
            0.0,
            (1.2, 0.0),
            AMBER,
            0.5,
            false,
        ),
        decal(
            DecalShape::Ring { thickness: 0.2 },
            f.x + 2.0,
            f.z + 1.5,
            0.0,
            (1.3, 0.0),
            [0.1, 0.9, 1.0, 0.95],
            0.66,
            false,
        ),
        decal(
            DecalShape::Chevrons,
            f.x,
            f.z - 7.2,
            std::f32::consts::PI,
            (2.1, 5.0),
            [0.25, 1.0, 0.75, 0.95],
            0.0,
            false,
        ),
        decal(
            DecalShape::Shock,
            f.x - 7.0,
            f.z - 2.0,
            0.0,
            (2.2, 0.0),
            [1.0, 0.9, 0.7, 0.9],
            0.6,
            false,
        ),
    ]);

    let burst = f + Vec3::new(1.2, 1.2, 1.0);
    for i in 0..36 {
        let a = i as f32 * 2.39996;
        let r = 0.2 + hash(i) * 1.3;
        let p = burst + Vec3::new(a.cos() * r, hash(i + 3) * 0.9 - 0.3, a.sin() * r * 0.6);
        let (shape, size, color, additive) = match i % 6 {
            0 => (SpriteShape::Star, 0.34, [1.0, 0.80, 0.22, 1.0], false),
            1 => (SpriteShape::Spark, 0.7, [1.0, 0.55, 0.18, 1.0], true),
            2 => (SpriteShape::Puff, 0.6, [0.55, 0.52, 0.72, 0.55], false),
            3 => (SpriteShape::Petal, 0.24, [1.0, 0.35, 0.52, 1.0], false),
            4 => (SpriteShape::Paper, 0.24, [0.95, 0.90, 0.74, 1.0], false),
            _ => (SpriteShape::Glow, 0.5, [1.0, 0.55, 0.20, 0.55], true),
        };
        scene.sprites.push(Sprite {
            shape,
            pos: p,
            size,
            rot: a,
            color,
            additive,
        });
    }
    scene
}
