//! GLB loading. CPU only: the renderer uploads the result.

use crate::hull::Hulls;
use crate::lod;
use crate::scene::{Library, MeshId, Model, Node};
use glam::{Mat3, Vec3};

/// Position, normal (w: the material, see [`material_index`]) and linear colour (alpha is emissive).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4],
    pub color: [u16; 4],
}

impl Vertex {
    pub fn new(pos: Vec3, normal: Vec3, material: i8, color: [f32; 4]) -> Vertex {
        let s = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8;
        let c = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Vertex {
            pos: pos.to_array(),
            normal: [s(normal.x), s(normal.y), s(normal.z), material],
            color: color.map(c),
        }
    }
}

const WATER: i8 = 127;
const MATERIALS: [&str; 9] = [
    "cloth", "skin", "lacquer", "steel", "wood", "stone", "paper", "leather", "wet",
];

/// The surface a glTF material name asks for, as the shader knows it: ten times its place in [`MATERIALS`], counted
/// from one, 127 for water and 0 for anything else. Whatever follows a full stop does not count (`skin.001`).
pub(crate) fn material_index(name: &str) -> i8 {
    let name = name.split('.').next().unwrap_or("");
    if name == "water" {
        return WATER;
    }
    MATERIALS
        .iter()
        .position(|m| *m == name)
        .map_or(0, |i| (i as i8 + 1) * 10)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MeshRange {
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub vertex_count: u32,
    pub min: Vec3,
    pub max: Vec3,
}

/// Every mesh of every model, in one vertex and index array. A [`MeshId`] indexes `meshes`.
#[derive(Clone, Debug, Default)]
pub struct MeshStore {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) meshes: Vec<MeshRange>,
    pub(crate) hulls: Hulls,
    /// By mesh: the coarse copy that casts the shadow. Missing for scenery.
    pub(crate) lods: Vec<Option<MeshRange>>,
}

impl MeshStore {
    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub fn triangle_count(&self, mesh: MeshId) -> usize {
        self.meshes
            .get(mesh.0 as usize)
            .map_or(0, |m| m.index_count as usize / 3)
    }

    /// Where the vertices of a mesh are, in its own frame.
    #[doc(hidden)]
    pub fn positions(&self, mesh: MeshId) -> Vec<Vec3> {
        self.mesh_data(mesh)
            .0
            .iter()
            .map(|v| Vec3::from(v.pos))
            .collect()
    }

    /// Local bounds of a mesh, as (min, max).
    pub fn bounds(&self, mesh: MeshId) -> Option<(Vec3, Vec3)> {
        self.meshes.get(mesh.0 as usize).map(|m| (m.min, m.max))
    }

    /// The materials a mesh uses, ascending.
    #[doc(hidden)]
    pub fn materials(&self, mesh: MeshId) -> Vec<i8> {
        let (vertices, _) = self.mesh_data(mesh);
        // Without the cloth slot.
        let used: std::collections::BTreeSet<i8> = vertices
            .iter()
            .map(|v| match v.normal[3] {
                WATER => WATER,
                byte => (byte + 5) / 10 * 10,
            })
            .collect();
        used.into_iter().collect()
    }

    /// Name materials by hand, from position and colour, for looking at models that do not have any yet.
    #[doc(hidden)]
    pub fn paint(&mut self, mesh: MeshId, name: impl Fn(Vec3, [f32; 4]) -> Option<&'static str>) {
        let m = self.meshes[mesh.0 as usize];
        let v = m.base_vertex as usize;
        for v in &mut self.vertices[v..v + m.vertex_count as usize] {
            let color = v.color.map(|c| f32::from(c) / 65535.0);
            if let Some(name) = name(Vec3::from_array(v.pos), color) {
                v.normal[3] = material_index(name);
            }
        }
    }

    /// Append a mesh whose indices are relative to its own first vertex.
    pub(crate) fn push(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId {
        let range = self.append(vertices, indices);
        self.meshes.push(range);
        MeshId(self.meshes.len() as u32 - 1)
    }

    /// Stores triangles without making a mesh of them.
    pub(crate) fn append(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshRange {
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in vertices {
            let p = Vec3::from_array(v.pos);
            min = min.min(p);
            max = max.max(p);
        }
        let range = MeshRange {
            first_index: self.indices.len() as u32,
            index_count: indices.len() as u32,
            base_vertex: self.vertices.len() as i32,
            vertex_count: vertices.len() as u32,
            min,
            max,
        };
        self.vertices.extend_from_slice(vertices);
        self.indices.extend_from_slice(indices);
        range
    }

    pub(crate) fn mesh_data(&self, mesh: MeshId) -> (&[Vertex], &[u32]) {
        let m = &self.meshes[mesh.0 as usize];
        let v = m.base_vertex as usize;
        let i = m.first_index as usize;
        (
            &self.vertices[v..v + m.vertex_count as usize],
            &self.indices[i..i + m.index_count as usize],
        )
    }
}

/// Parse the game's models. Keys are `zombie_shuffler`, `zombie_sprinter`, `zombie_boxer`, `zombie_hugger`,
/// `zombie_drummer`, `zombie_stitcher`, `zombie_rammer`, `zombie_lobber`, `samurai_a` to `samurai_d`, `arena` and `props`. A missing file gives an empty model.
pub fn load_library(files: &[(&str, &[u8])]) -> Result<(Library, MeshStore), String> {
    let mut library = Library::default();
    let mut store = MeshStore::default();
    for &(key, bytes) in files {
        let slot = match key {
            "zombie_shuffler" => &mut library.shuffler,
            "zombie_sprinter" => &mut library.sprinter,
            "zombie_boxer" => &mut library.boxer,
            "zombie_hugger" => &mut library.hugger,
            "zombie_drummer" => &mut library.drummer,
            "zombie_stitcher" => &mut library.stitcher,
            "zombie_rammer" => &mut library.rammer,
            "zombie_lobber" => &mut library.lobber,
            "samurai_a" => &mut library.samurai_a,
            "samurai_b" => &mut library.samurai_b,
            "samurai_c" => &mut library.samurai_c,
            "samurai_d" => &mut library.samurai_d,
            "arena" => &mut library.arena,
            "props" => &mut library.props,
            other => return Err(format!("unknown model key `{other}`")),
        };
        let first = store.mesh_count();
        *slot = load_model(bytes, &mut store).map_err(|e| format!("{key}: {e}"))?;
        if let Some(seat) = ["samurai_a", "samurai_b", "samurai_c", "samurai_d"]
            .iter()
            .position(|k| *k == key)
        {
            let model = [
                &library.samurai_a,
                &library.samurai_b,
                &library.samurai_c,
                &library.samurai_d,
            ][seat];
            library.crests[seat] = crest(model, &store);
        }
        // Scenery never gets an outline, and it is by far the largest.
        if key != "arena" {
            Hulls::build(&mut store, first);
            lod::build(&mut store, first);
        }
    }
    Ok((library, store))
}

/// The vertices of the head that could be the first to reach the floor in a roll: the farthest each way round the side view.
fn crest(model: &Model, store: &MeshStore) -> Vec<Vec3> {
    let Some(mesh) = model.find("head").and_then(|i| model.nodes[i].mesh) else {
        return Vec::new();
    };
    let points = store.positions(mesh);
    let mut out: Vec<Vec3> = (0..32)
        .filter_map(|k| {
            let (s, c) = (k as f32 / 32.0 * std::f32::consts::TAU).sin_cos();
            let far = |p: &Vec3| p.y * c + p.z * s;
            points
                .iter()
                .copied()
                .max_by(|a, b| far(a).total_cmp(&far(b)))
        })
        .collect();
    out.dedup();
    out
}

fn load_model(bytes: &[u8], store: &mut MeshStore) -> Result<Model, String> {
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let blob = gltf.blob.as_deref();
    let mut model = Model::default();
    let scene = gltf.default_scene().or_else(|| gltf.scenes().next());
    let Some(scene) = scene else {
        return Ok(model);
    };
    // Depth first, so parents always come before their children.
    let mut stack: Vec<(gltf::Node, Option<usize>, Mat3)> =
        scene.nodes().map(|n| (n, None, Mat3::IDENTITY)).collect();
    stack.reverse();
    while let Some((node, parent, parent_linear)) = stack.pop() {
        if model.nodes.len() > 20_000 {
            return Err("too many nodes".into());
        }
        let matrix = glam::Mat4::from_cols_array_2d(&node.transform().matrix());
        // Stray rotations and scales are baked into vertices and child offsets, so the tree stays translation only.
        let linear = parent_linear * Mat3::from_mat4(matrix);
        let offset = parent_linear * matrix.w_axis.truncate();
        let name = node.name().unwrap_or("").to_string();
        let mesh = match node.mesh() {
            Some(m) => load_mesh(&m, blob, linear, name.starts_with("static_water"), store)?,
            None => None,
        };
        let index = model.nodes.len();
        model.nodes.push(Node {
            name,
            parent,
            offset,
            mesh,
        });
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push((child, Some(index), linear));
        }
    }
    Ok(model)
}

fn load_mesh(
    mesh: &gltf::Mesh,
    blob: Option<&[u8]>,
    linear: Mat3,
    water: bool,
    store: &mut MeshStore,
) -> Result<Option<MeshId>, String> {
    use gltf::mesh::util::ReadColors;
    let normal_matrix = if linear.determinant().abs() > 1e-8 {
        linear.inverse().transpose()
    } else {
        linear
    };
    let mirrored = linear.determinant() < 0.0;
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for prim in mesh.primitives() {
        if prim.mode() != gltf::mesh::Mode::Triangles {
            continue;
        }
        check_accessors(&prim, blob)?;
        let reader = prim.reader(|b| match b.source() {
            gltf::buffer::Source::Bin => blob,
            gltf::buffer::Source::Uri(_) => None,
        });
        let Some(positions) = reader.read_positions() else {
            continue;
        };
        let positions: Vec<Vec3> = positions.map(|p| linear * Vec3::from_array(p)).collect();
        let count = positions.len();
        let normals: Option<Vec<Vec3>> = reader.read_normals().map(|n| {
            n.map(|n| (normal_matrix * Vec3::from_array(n)).normalize_or_zero())
                .collect()
        });
        let colors: Vec<[f32; 4]> = match reader.read_colors(0) {
            None => vec![[1.0, 1.0, 1.0, 0.0]; count],
            Some(c) => {
                let has_alpha = matches!(
                    c,
                    ReadColors::RgbaU8(_) | ReadColors::RgbaU16(_) | ReadColors::RgbaF32(_)
                );
                c.into_rgba_f32()
                    .map(|c| {
                        if has_alpha {
                            c
                        } else {
                            [c[0], c[1], c[2], 0.0]
                        }
                    })
                    .collect()
            }
        };
        if colors.len() != count || normals.as_ref().is_some_and(|n| n.len() != count) {
            return Err("attribute counts differ".into());
        }
        let mut local: Vec<u32> = match reader.read_indices() {
            Some(i) => i.into_u32().collect(),
            None => (0..count as u32).collect(),
        };
        local.truncate(local.len() / 3 * 3);
        if local.iter().any(|&i| i as usize >= count) {
            return Err("index out of range".into());
        }
        if mirrored {
            for tri in local.chunks_exact_mut(3) {
                tri.swap(1, 2);
            }
        }
        let material = if water {
            WATER
        } else {
            material_index(prim.material().name().unwrap_or(""))
        };
        // Which of a zombie's three cloth colours a corner wears: a quarter for each along U. None is 0.
        let slots: Vec<i8> = match reader.read_tex_coords(0) {
            Some(uv) if material != WATER => uv
                .into_f32()
                .map(|uv| (uv[0] * 4.0).round().clamp(0.0, 3.0) as i8)
                .collect(),
            _ => vec![0; count],
        };
        if slots.len() != count {
            return Err("attribute counts differ".into());
        }
        let base = vertices.len() as u32;
        match normals {
            Some(normals) => {
                for i in 0..count {
                    vertices.push(Vertex::new(
                        positions[i],
                        normals[i],
                        material + slots[i],
                        colors[i],
                    ));
                }
                indices.extend(local.iter().map(|i| i + base));
            }
            None => {
                // No normals: flat shade.
                for tri in local.chunks_exact(3) {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| positions[i as usize]);
                    let n = (b - a).cross(c - a).normalize_or_zero();
                    for &i in tri {
                        indices.push(vertices.len() as u32);
                        vertices.push(Vertex::new(
                            positions[i as usize],
                            n,
                            material + slots[i as usize],
                            colors[i as usize],
                        ));
                    }
                }
            }
        }
    }
    Ok((!indices.is_empty()).then(|| store.push(&vertices, &indices)))
}

/// The `gltf` reader panics on accessors that run past the binary chunk, so check them first.
fn check_accessors(prim: &gltf::Primitive, blob: Option<&[u8]>) -> Result<(), String> {
    let len = blob.map_or(0, <[u8]>::len);
    let attributes = prim.attributes().map(|(_, a)| a);
    for accessor in attributes.chain(prim.indices()) {
        let Some(view) = accessor.view() else {
            continue;
        };
        let stride = view.stride().unwrap_or(accessor.size());
        let end = accessor.count().saturating_sub(1) * stride + accessor.size() + accessor.offset();
        if end > view.length() || view.offset() + view.length() > len {
            return Err("accessor out of range".into());
        }
    }
    Ok(())
}
