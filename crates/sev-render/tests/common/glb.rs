//! A tiny GLB writer and a few procedural shapes, shared by the tests and the `shot` example.
#![allow(dead_code)]

use glam::{Vec2, Vec3};

#[derive(Default, Clone)]
pub struct Geo {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl Geo {
    fn vert(&mut self, p: Vec3, n: Vec3, c: [f32; 4]) -> u32 {
        self.pos.push(p.to_array());
        self.nrm.push(n.to_array());
        self.col.push(c);
        self.pos.len() as u32 - 1
    }

    /// Flat quad, counter-clockwise seen from its front.
    pub fn quad(&mut self, p: [Vec3; 4], c: [f32; 4]) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let i = p.map(|p| self.vert(p, n, c));
        self.idx.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
    }

    /// A box with a bevelled top edge.
    pub fn block(&mut self, centre: Vec3, half: Vec3, bevel: f32, c: [f32; 4]) {
        let b = bevel.min(half.x * 0.5).min(half.z * 0.5).min(half.y);
        let ring = |dx: f32, dz: f32, y: f32| {
            [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
                .map(|(x, z)| centre + Vec3::new(x * dx, y, z * dz))
        };
        let bottom = ring(half.x, half.z, -half.y);
        let shoulder = ring(half.x, half.z, half.y - b);
        let top = ring(half.x - b, half.z - b, half.y);
        for k in 0..4 {
            let l = (k + 1) % 4;
            self.quad([bottom[k], bottom[l], shoulder[l], shoulder[k]], c);
            self.quad([shoulder[k], shoulder[l], top[l], top[k]], c);
        }
        self.quad(top, c);
    }

    /// Smooth surface of revolution about a vertical axis through `centre`; `profile` is (radius, y).
    pub fn lathe(&mut self, centre: Vec3, profile: &[(f32, f32)], sides: usize, c: [f32; 4]) {
        let n = profile.len();
        let base = self.pos.len() as u32;
        for (k, &(r, y)) in profile.iter().enumerate() {
            let a = Vec2::from(profile[k.saturating_sub(1)]);
            let b = Vec2::from(profile[(k + 1).min(n - 1)]);
            let t = b - a;
            let slope = Vec2::new(t.y, -t.x).normalize_or_zero();
            for s in 0..=sides {
                let angle = s as f32 / sides as f32 * std::f32::consts::TAU;
                let dir = Vec3::new(angle.sin(), 0.0, angle.cos());
                let normal = (dir * slope.x + Vec3::Y * slope.y).normalize_or_zero();
                self.vert(centre + dir * r + Vec3::Y * y, normal, c);
            }
        }
        let w = sides as u32 + 1;
        for k in 0..n as u32 - 1 {
            for s in 0..sides as u32 {
                let a = base + k * w + s;
                self.idx.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
    }

    /// A capsule-like shape from the joint at the origin down to `-length`.
    pub fn limb(&mut self, top: f32, length: f32, r0: f32, r1: f32, c: [f32; 4]) {
        let y = top - length;
        let p = [
            (0.0, y - r1 * 0.8),
            (r1 * 0.7, y - r1 * 0.55),
            (r1, y),
            (r0, top),
            (r0 * 0.7, top + r0 * 0.55),
            (0.0, top + r0 * 0.8),
        ];
        self.lathe(Vec3::ZERO, &p, 10, c);
    }

    pub fn ball(&mut self, centre: Vec3, r: f32, c: [f32; 4]) {
        let p: Vec<(f32, f32)> = (0..=8)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 8.0 * std::f32::consts::PI;
                (a.cos() * r, a.sin() * r)
            })
            .collect();
        self.lathe(centre, &p, 14, c);
    }
}

#[derive(Clone)]
pub struct GlbNode {
    pub name: String,
    pub parent: Option<usize>,
    pub offset: Vec3,
    pub geo: Geo,
    /// Further primitives, each with the name of its glTF material.
    pub named: Vec<(&'static str, Geo)>,
}

impl GlbNode {
    pub fn new(name: &str, parent: Option<usize>, offset: Vec3, geo: Geo) -> GlbNode {
        GlbNode {
            name: name.into(),
            parent,
            offset,
            geo,
            named: Vec::new(),
        }
    }

    pub fn with(mut self, material: &'static str, geo: Geo) -> GlbNode {
        self.named.push((material, geo));
        self
    }
}

/// How `COLOR_0` is stored.
#[derive(Clone, Copy)]
pub enum Colours {
    F32Rgba,
    F32Rgb,
    U8Rgba,
    U16Rgba,
}

pub fn write_glb(nodes: &[GlbNode], colours: Colours) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut json_nodes = Vec::new();
    let mut materials: Vec<String> = Vec::new();
    let mut add = |bin: &mut Vec<u8>,
                   data: Vec<u8>,
                   component: u32,
                   kind: &str,
                   count: usize,
                   extra: &str| {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
            bin.len(),
            data.len()
        ));
        bin.extend(data);
        accessors.push(format!(
            r#"{{"bufferView":{},"componentType":{component},"count":{count},"type":"{kind}"{extra}}}"#,
            views.len() - 1
        ));
        accessors.len() - 1
    };
    let floats = |v: &[[f32; 3]]| {
        v.iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    for (i, node) in nodes.iter().enumerate() {
        let children: Vec<String> = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent == Some(i))
            .map(|(k, _)| k.to_string())
            .collect();
        let mut extra = String::new();
        if !children.is_empty() {
            extra += &format!(r#","children":[{}]"#, children.join(","));
        }
        let mut primitives = Vec::new();
        let named = node.named.iter().map(|(m, g)| (Some(*m), g));
        for (material, g) in std::iter::once((None, &node.geo)).chain(named) {
            if g.idx.is_empty() {
                continue;
            }
            let n = g.pos.len();
            let min = g
                .pos
                .iter()
                .fold(Vec3::MAX, |m, p| m.min(Vec3::from_array(*p)));
            let max = g
                .pos
                .iter()
                .fold(Vec3::MIN, |m, p| m.max(Vec3::from_array(*p)));
            let bounds = format!(
                r#","min":[{},{},{}],"max":[{},{},{}]"#,
                min.x, min.y, min.z, max.x, max.y, max.z
            );
            let p = add(&mut bin, floats(&g.pos), 5126, "VEC3", n, &bounds);
            let nr = add(&mut bin, floats(&g.nrm), 5126, "VEC3", n, "");
            let c = match colours {
                Colours::F32Rgba => {
                    let d = g
                        .col
                        .iter()
                        .flatten()
                        .flat_map(|f| f.to_le_bytes())
                        .collect();
                    add(&mut bin, d, 5126, "VEC4", n, "")
                }
                Colours::F32Rgb => {
                    let d = g
                        .col
                        .iter()
                        .flat_map(|c| [c[0], c[1], c[2]])
                        .flat_map(f32::to_le_bytes)
                        .collect();
                    add(&mut bin, d, 5126, "VEC3", n, "")
                }
                Colours::U8Rgba => {
                    let d = g
                        .col
                        .iter()
                        .flatten()
                        .map(|f| (f * 255.0).round() as u8)
                        .collect();
                    add(&mut bin, d, 5121, "VEC4", n, r#","normalized":true"#)
                }
                Colours::U16Rgba => {
                    let d = g
                        .col
                        .iter()
                        .flatten()
                        .flat_map(|f| ((f * 65535.0).round() as u16).to_le_bytes())
                        .collect();
                    add(&mut bin, d, 5123, "VEC4", n, r#","normalized":true"#)
                }
            };
            let d = g.idx.iter().flat_map(|i| i.to_le_bytes()).collect();
            let ix = add(&mut bin, d, 5125, "SCALAR", g.idx.len(), "");
            let material = material.map_or(String::new(), |name| {
                materials.push(format!(r#"{{"name":"{name}"}}"#));
                format!(r#","material":{}"#, materials.len() - 1)
            });
            primitives.push(format!(
                r#"{{"attributes":{{"POSITION":{p},"NORMAL":{nr},"COLOR_0":{c}}},"indices":{ix}{material}}}"#
            ));
        }
        if !primitives.is_empty() {
            extra += &format!(r#","mesh":{}"#, meshes.len());
            meshes.push(format!(r#"{{"primitives":[{}]}}"#, primitives.join(",")));
        }
        let o = node.offset;
        json_nodes.push(format!(
            r#"{{"name":"{}","translation":[{},{},{}]{extra}}}"#,
            node.name, o.x, o.y, o.z
        ));
    }
    let roots: Vec<String> = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.parent.is_none())
        .map(|(i, _)| i.to_string())
        .collect();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}]"#,
        roots.join(","),
        json_nodes.join(",")
    );
    if !meshes.is_empty() {
        json += &format!(
            r#","meshes":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]"#,
            meshes.join(","),
            accessors.join(","),
            views.join(","),
            bin.len()
        );
    }
    if !materials.is_empty() {
        json += &format!(r#","materials":[{}]"#, materials.join(","));
    }
    json.push('}');
    while !json.len().is_multiple_of(4) {
        json.push(' ');
    }
    let total = 12 + 8 + json.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(json.as_bytes());
    if !bin.is_empty() {
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
    }
    out
}
