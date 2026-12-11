//! The board for the 3D view: metadata (JSON) plus one binary buffer with
//! the meshes, which the renderer hands to the GPU as it is.
//!
//! Each mesh in the buffer: positions (`f32` × 3 per vertex), normals
//! (`f32` × 3, only for meshes that have them; the live view's layers are
//! shaded flat from their positions) and indices (`u32` × 3 per triangle),
//! at the byte offsets named in its [`MeshInfo`]. Everything is
//! little-endian and 4-byte aligned.
//!
//! Every mesh carries a hash of its content. A view that already shows a
//! mesh with the same key and hash names it in `known`, and the mesh comes
//! back without data ([`MeshInfo::reused`]): after an edit only the pieces
//! that changed travel to the view.

use std::collections::HashMap;

use rayon::prelude::*;
use serde::Serialize;

use crate::board::Board3d;
use crate::mesh::Mesh;
use crate::place::Part;
use crate::stack::{Colors, Levels};

/// Where a mesh lies in the buffer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshInfo {
    /// `body`, `barrels`, `copper:top`, `mask:bottom`, `copper:in1`, …
    pub key: String,
    /// Number of vertices.
    pub vertices: usize,
    /// Number of triangles.
    pub triangles: usize,
    /// Byte offset of the positions.
    pub positions: usize,
    /// Byte offset of the normals (`None`: the mesh has none).
    pub normals: Option<usize>,
    /// Byte offset of the indices.
    pub indices: usize,
    /// Hash of the content (hexadecimal).
    pub hash: String,
    /// Bounds in mm `[x0, y0, z0, x1, y1, z1]`.
    pub bounds: [f64; 6],
    /// The view already has this mesh (`known`): no data in the buffer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reused: bool,
}

/// The board part of the metadata.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardInfo {
    /// Board name.
    pub name: String,
    /// Heights.
    pub levels: Levels,
    /// Material colours.
    pub colors: Colors,
    /// Bounds in mm `[x0, y0, z0, x1, y1, z1]`.
    pub bounds: [f64; 6],
    /// Number of holes.
    pub holes: usize,
    /// Problems found while building.
    pub warnings: Vec<String>,
}

/// The metadata of a 3D scene.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneMeta {
    /// The board.
    pub board: BoardInfo,
    /// The meshes in the buffer.
    pub meshes: Vec<MeshInfo>,
    /// The parts with their models.
    pub parts: Vec<Part>,
}

/// A fast hash of a mesh's content (positions, normals, indices).
fn mesh_hash(mesh: &Mesh) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut h: u64 = (mesh.positions.len() as u64).wrapping_mul(K) ^ mesh.indices.len() as u64;
    let mut eat = |word: u32| {
        h = (h ^ u64::from(word)).wrapping_mul(K).rotate_left(29);
    };
    for p in mesh.positions.iter().chain(&mesh.normals) {
        for v in p {
            eat(v.to_bits());
        }
    }
    for &i in &mesh.indices {
        eat(i);
    }
    h
}

/// A mesh to encode: its key and whether the view already has it.
struct Entry<'m> {
    key: String,
    mesh: &'m Mesh,
    hash: u64,
}

fn push_mesh(entry: &Entry<'_>, reused: bool, data: &mut Vec<u8>, meshes: &mut Vec<MeshInfo>) {
    let mesh = entry.mesh;
    let mut info = MeshInfo {
        key: entry.key.clone(),
        vertices: mesh.positions.len(),
        triangles: mesh.triangles(),
        positions: 0,
        normals: None,
        indices: 0,
        hash: format!("{:016x}", entry.hash),
        bounds: mesh.bounds().unwrap_or_default(),
        reused,
    };
    if !reused {
        data.reserve(mesh.positions.len() * 24 + mesh.indices.len() * 4);
        info.positions = data.len();
        for p in &mesh.positions {
            for v in p {
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        if !mesh.normals.is_empty() {
            info.normals = Some(data.len());
            for n in &mesh.normals {
                for v in n {
                    data.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        info.indices = data.len();
        for i in &mesh.indices {
            data.extend_from_slice(&i.to_le_bytes());
        }
    }
    meshes.push(info);
}

/// Encodes a board and its parts.
#[must_use]
pub fn encode(name: &str, board: &Board3d, parts: Vec<Part>) -> (SceneMeta, Vec<u8>) {
    encode_known(name, board, parts, &HashMap::new())
}

/// Encodes a board and its parts, without the data of the meshes the view
/// already has (`known`: key → hash, as in [`MeshInfo`]).
#[must_use]
pub fn encode_known<S: std::hash::BuildHasher>(
    name: &str,
    board: &Board3d,
    parts: Vec<Part>,
    known: &HashMap<String, String, S>,
) -> (SceneMeta, Vec<u8>) {
    let mut list: Vec<(String, &Mesh)> = vec![("body".into(), &board.body)];
    if !board.flex.is_empty() {
        list.push(("flex".into(), &board.flex));
    }
    list.push(("barrels".into(), &board.barrels));
    list.extend(board.layers.iter().map(|layer| (layer.key(), &layer.mesh)));
    let entries: Vec<Entry<'_>> = list
        .into_par_iter()
        .filter(|(_, mesh)| !mesh.is_empty())
        .map(|(key, mesh)| Entry {
            hash: mesh_hash(mesh),
            key,
            mesh,
        })
        .collect();
    let mut data = Vec::new();
    let mut meshes = Vec::new();
    for entry in &entries {
        let reused = known
            .get(&entry.key)
            .is_some_and(|hash| *hash == format!("{:016x}", entry.hash));
        push_mesh(entry, reused, &mut data, &mut meshes);
    }
    (
        SceneMeta {
            board: BoardInfo {
                name: name.to_owned(),
                levels: board.levels,
                colors: board.colors.clone(),
                bounds: board.bounds,
                holes: board.holes.len(),
                warnings: board.warnings.clone(),
            },
            meshes,
            parts,
        },
        data,
    )
}
