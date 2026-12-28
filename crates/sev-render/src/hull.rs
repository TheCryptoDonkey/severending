//! The shapes behind the outlines. Flat-shaded meshes split their normals at every edge, so pushing them outwards
//! would tear them open: here the corners are welded first, with one smooth direction for each.

use crate::library::MeshStore;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Position, and the direction in which to push it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct HullVertex {
    pub pos: [f32; 3],
    pub out: [i8; 4],
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HullRange {
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Hulls {
    pub vertices: Vec<HullVertex>,
    pub indices: Vec<u32>,
    /// By mesh. Empty, or missing at the end, for meshes that never get an outline.
    pub ranges: Vec<HullRange>,
}

/// Corners closer than this are one corner.
const WELD: f32 = 1e-4;

impl Hulls {
    /// Give every mesh from `first` on a hull.
    pub fn build(store: &mut MeshStore, first: usize) {
        for mesh in first..store.mesh_count() {
            let (vertices, indices) = store.mesh_data(crate::MeshId(mesh as u32));
            let points: Vec<Vec3> = vertices.iter().map(|v| Vec3::from_array(v.pos)).collect();
            let (points, triangles) = weld(&points, indices);
            let out = directions(&points, &triangles);
            let triangles = close(points.len(), triangles);
            let hulls = &mut store.hulls;
            hulls.ranges.resize(mesh, HullRange::default());
            hulls.ranges.push(HullRange {
                first_index: hulls.indices.len() as u32,
                index_count: triangles.len() as u32 * 3,
                base_vertex: hulls.vertices.len() as i32,
            });
            hulls.indices.extend(triangles.iter().flatten());
            hulls.vertices.extend(points.iter().zip(&out).map(|(p, n)| {
                let s = |v: f32| (v * 127.0).round() as i8;
                HullVertex {
                    pos: p.to_array(),
                    out: [s(n.x), s(n.y), s(n.z), 0],
                }
            }));
        }
    }
}

fn weld(points: &[Vec3], indices: &[u32]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut seen: HashMap<[i32; 3], u32> = HashMap::with_capacity(points.len());
    let mut welded = Vec::new();
    let map: Vec<u32> = points
        .iter()
        .map(|&p| {
            *seen
                .entry((p / WELD).round().as_ivec3().to_array())
                .or_insert_with(|| {
                    welded.push(p);
                    welded.len() as u32 - 1
                })
        })
        .collect();
    let triangles = indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| map[i as usize]))
        .filter(|[a, b, c]| a != b && b != c && a != c)
        .collect();
    (welded, triangles)
}

/// Face normals averaged at each corner, weighted by the angle there so that the triangulation does not matter.
/// A closed piece that is wound inside out (its volume is negative) is turned round, so that it too grows.
fn directions(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let piece = pieces(points.len(), triangles);
    let open = open_pieces(&piece, triangles);
    let mut volume = vec![0.0f32; points.len()];
    let mut origin = vec![None; points.len()];
    for t in triangles {
        let at = piece[t[0] as usize];
        let p = t.map(|i| points[i as usize]);
        let o: Vec3 = *origin[at].get_or_insert(p[0]);
        volume[at] += (p[0] - o).dot((p[1] - o).cross(p[2] - o));
    }
    let mut sum = vec![Vec3::ZERO; points.len()];
    // Away from the neighbours: the way out at the rim of a sheet, where the two sides cancel out.
    let mut away = vec![Vec3::ZERO; points.len()];
    for t in triangles {
        let p = t.map(|i| points[i as usize]);
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        for k in 0..3 {
            let (a, b) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            let angle = a.angle_between(b);
            if angle.is_finite() {
                sum[t[k] as usize] += normal * angle;
            }
            away[t[k] as usize] -= a + b;
        }
    }
    sum.into_iter()
        .zip(away)
        .enumerate()
        .map(|(i, (n, away))| {
            if n.length() > 0.05 {
                let inside_out = volume[piece[i]] < 0.0 && !open.contains(&piece[i]);
                n.normalize() * if inside_out { -1.0 } else { 1.0 }
            } else {
                away.normalize_or_zero()
            }
        })
        .collect()
}

/// Sheets and open ends get a back as well: the faint fill is drawn by whatever faces away from the eye.
fn close(count: usize, mut triangles: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
    let piece = pieces(count, &triangles);
    let open = open_pieces(&piece, &triangles);
    let backs: Vec<[u32; 3]> = triangles
        .iter()
        .filter(|t| open.contains(&piece[t[0] as usize]))
        .map(|t| [t[0], t[2], t[1]])
        .collect();
    triangles.extend(backs);
    triangles
}

/// The pieces with a rim: some edge has a triangle on one side only.
fn open_pieces(piece: &[usize], triangles: &[[u32; 3]]) -> HashSet<usize> {
    let edges = |t: &[u32; 3]| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
    let there: HashSet<(u32, u32)> = triangles.iter().flat_map(edges).collect();
    there
        .iter()
        .filter(|(a, b)| !there.contains(&(*b, *a)))
        .map(|(a, _)| piece[*a as usize])
        .collect()
}

/// Which connected piece each point belongs to, named after one of its points.
fn pieces(count: usize, triangles: &[[u32; 3]]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..count).collect();
    for t in triangles {
        let a = root(&mut parent, t[0] as usize);
        for &other in &t[1..] {
            let b = root(&mut parent, other as usize);
            parent[b] = a;
        }
    }
    (0..count).map(|i| root(&mut parent, i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_shaded_box_is_welded_and_pushed_out_at_every_corner() {
        // Six separate quads: 24 vertices for 8 corners.
        let corner = |x: usize, y: usize, z: usize| {
            Vec3::new(x as f32 - 0.5, y as f32 - 0.5, z as f32 - 0.5)
        };
        let mut points = Vec::new();
        let mut indices = Vec::new();
        for axis in 0..3 {
            for side in 0..2 {
                let at = |u: usize, v: usize| {
                    let mut c = [0; 3];
                    c[axis] = side;
                    c[(axis + 1) % 3] = u;
                    c[(axis + 2) % 3] = v;
                    corner(c[0], c[1], c[2])
                };
                let base = points.len() as u32;
                points.extend([at(0, 0), at(1, 0), at(1, 1), at(0, 1)]);
                let quad = if side == 1 {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 2, 1, 0, 3, 2]
                };
                indices.extend(quad.map(|i| i + base));
            }
        }
        let (welded, triangles) = weld(&points, &indices);
        assert_eq!((welded.len(), triangles.len()), (8, 12));
        for (p, n) in welded.iter().zip(directions(&welded, &triangles)) {
            assert!((n - p.normalize()).length() < 1e-3, "{p} goes {n}");
        }
        // Closed as it is; with a side missing it gets a back.
        assert_eq!(close(8, triangles.clone()).len(), 12);
        assert_eq!(close(8, triangles[2..].to_vec()).len(), 20);
        // Wound inside out it still grows.
        let inside_out: Vec<[u32; 3]> = triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
        for (p, n) in welded.iter().zip(directions(&welded, &inside_out)) {
            assert!((n - p.normalize()).length() < 1e-3, "{p} goes {n}");
        }
    }

    #[test]
    fn a_two_sided_sheet_still_grows_at_its_rim() {
        let p = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y];
        let (welded, triangles) = weld(&p, &[0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2]);
        for (p, n) in welded.iter().zip(directions(&welded, &triangles)) {
            let centre = Vec3::new(0.5, 0.5, 0.0);
            assert!(n.dot(p - centre) > 0.5, "{p} goes {n}");
        }
    }
}
