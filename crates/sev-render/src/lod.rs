//! Coarse copies of meshes for the shadow map, whose own dots are 2.5 cm wide: the tiers that have to save cast shadows with these.
//!
//! Corners that share a small cube are drawn together at the middle of them. Only the shape counts: a shadow has no colour.

use crate::library::{MeshStore, Vertex};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Metres.
pub(crate) const SHADOW_CELL: f32 = 0.055;

/// The mesh with its corners drawn together.
pub(crate) fn cluster(vertices: &[Vertex], indices: &[u32], cell: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut cells: HashMap<[i32; 3], u32> = HashMap::new();
    let mut sums: Vec<(Vec3, u32)> = Vec::new();
    let cell_of: Vec<u32> = vertices
        .iter()
        .map(|v| {
            let p = Vec3::from_array(v.pos);
            let at = *cells
                .entry((p / cell).floor().as_ivec3().to_array())
                .or_insert_with(|| {
                    sums.push((Vec3::ZERO, 0));
                    sums.len() as u32 - 1
                });
            let s = &mut sums[at as usize];
            (s.0, s.1) = (s.0 + p, s.1 + 1);
            at
        })
        .collect();
    let out: Vec<Vertex> = sums
        .iter()
        .map(|&(sum, n)| Vertex::new(sum / n as f32, Vec3::Y, 0, [1.0; 4]))
        .collect();

    let mut seen: HashSet<[u32; 3]> = HashSet::new();
    let mut triangles = Vec::new();
    for t in indices.chunks_exact(3) {
        let c = [t[0], t[1], t[2]].map(|i| cell_of[i as usize]);
        if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
            continue;
        }
        // The same three places once for each way round.
        let first = (0..3).min_by_key(|&k| c[k]).unwrap_or(0);
        if seen.insert([c[first], c[(first + 1) % 3], c[(first + 2) % 3]]) {
            triangles.extend(c);
        }
    }
    (out, triangles)
}

/// Gives every mesh from `first` on its coarse copy.
pub(crate) fn build(store: &mut MeshStore, first: usize) {
    for mesh in first..store.mesh_count() {
        let (vertices, indices) = store.mesh_data(crate::MeshId(mesh as u32));
        let (v, i) = cluster(vertices, indices, SHADOW_CELL);
        let range = store.append(&v, &i);
        store.lods.resize(mesh, None);
        store.lods.push(Some(range));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box 20 cm across, each face a grid of 1 cm squares.
    fn fine_box() -> (Vec<Vertex>, Vec<u32>) {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        for axis in 0..3 {
            for side in [-1.0f32, 1.0] {
                let base = v.len() as u32;
                for y in 0..=20u32 {
                    for x in 0..=20u32 {
                        let mut p = [0.0; 3];
                        p[axis] = side * 10.0 / 100.0;
                        // Divided, so that the faces meet in exactly the same places.
                        p[(axis + 1) % 3] = (x as f32 - 10.0) / 100.0;
                        p[(axis + 2) % 3] = (y as f32 - 10.0) / 100.0;
                        let mut n = Vec3::ZERO;
                        n[axis] = side;
                        v.push(Vertex::new(
                            Vec3::from_array(p),
                            n,
                            10,
                            [axis as f32 * 0.3, 0.5, 0.5, 0.0],
                        ));
                    }
                }
                for y in 0..20u32 {
                    for x in 0..20u32 {
                        let a = base + y * 21 + x;
                        let quad = [a, a + 1, a + 22, a, a + 22, a + 21];
                        if side > 0.0 {
                            i.extend(quad);
                        } else {
                            i.extend([quad[0], quad[2], quad[1], quad[3], quad[5], quad[4]]);
                        }
                    }
                }
            }
        }
        (v, i)
    }

    #[test]
    fn a_coarse_copy_keeps_its_size_and_its_skin_closed() {
        let (v, i) = fine_box();
        let (cv, ci) = cluster(&v, &i, 0.05);
        assert!(
            ci.len() < i.len() / 8,
            "{} of {}",
            ci.len() / 3,
            i.len() / 3
        );
        for p in &cv {
            assert!(p.pos.iter().all(|c| c.abs() <= 0.1 + 1e-4));
        }
        let widest = cv.iter().map(|p| p.pos[0]).fold(0.0, f32::max);
        assert!(widest > 0.085, "shrunk to {widest}");
        // Closed: every edge between two places is walked once each way.
        let place = |k: u32| cv[k as usize].pos.map(|c| (c * 1e5) as i32);
        let mut edges = HashSet::new();
        for t in ci.chunks_exact(3) {
            for k in 0..3 {
                edges.insert((place(t[k]), place(t[(k + 1) % 3])));
            }
        }
        for (a, b) in &edges {
            assert!(edges.contains(&(*b, *a)), "open edge");
        }
    }
}
