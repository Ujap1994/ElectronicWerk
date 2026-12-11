//! The board for the live 3D view: layers in tiles without normals, walls
//! sharing the vertices of their faces, and updates that send only the
//! tiles an edit changed.

#![allow(clippy::unwrap_used, reason = "test helpers may panic")]
#![allow(clippy::many_single_char_names, reason = "vector maths")]

use std::collections::HashMap;

use ew_board3d::board::{self, BoardOptions, LayerKind};
use ew_board3d::mesh::Mesh;
use ew_board3d::scene;
use ew_model::document::Document;
use ew_model::pcb::Pcb;
use ew_pcb::geom::V;
use ew_synth::{DesignSize, generate};

fn board(size: DesignSize) -> Pcb {
    generate(size, ew_synth::DEFAULT_SEED)
        .documents
        .into_values()
        .find_map(|doc| match doc {
            Document::Pcb(pcb) => Some(pcb),
            _ => None,
        })
        .unwrap()
}

fn live() -> BoardOptions {
    BoardOptions {
        live: true,
        ..BoardOptions::default()
    }
}

fn square(x0: f64, y0: f64, size: f64) -> Vec<V> {
    vec![
        V::new(x0, y0),
        V::new(x0 + size, y0),
        V::new(x0 + size, y0 + size),
        V::new(x0, y0 + size),
    ]
}

/// The normal of a triangle (not normalised).
fn normal(mesh: &Mesh, triangle: usize) -> [f64; 3] {
    let p = |k: usize| {
        let v = mesh.positions[mesh.indices[triangle * 3 + k] as usize];
        [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
    };
    let (a, b, c) = (p(0), p(1), p(2));
    let (u, w) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    [
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ]
}

#[test]
fn a_prism_shares_the_vertices_of_its_face_with_its_walls() {
    // A 10 mm square with a 2 mm square hole, 35 µm high.
    let outline = square(0.0, 0.0, 10e6);
    let mut hole = square(4e6, 4e6, 2e6);
    hole.reverse();
    let mut mesh = Mesh::default();
    mesh.prism(&[vec![outline, hole]], 0.035, Some(0.0), true);
    assert_eq!(mesh.normals.len(), 0);
    // 8 corners on the face plus 8 at the bottom of the walls.
    assert_eq!(mesh.positions.len(), 16);
    // 8 face triangles (a square ring) plus 2 per wall.
    assert_eq!(mesh.triangles(), 8 + 16);
    // The face looks up, the walls away from the copper.
    for t in 0..mesh.triangles() {
        let n = normal(&mesh, t);
        let centre: Vec<f64> = (0..3)
            .map(|axis| {
                (0..3)
                    .map(|k| f64::from(mesh.positions[mesh.indices[t * 3 + k] as usize][axis]))
                    .sum::<f64>()
                    / 3.0
            })
            .collect();
        if n[2].abs() > 1e-12 {
            assert!(n[2] > 0.0, "face {t} looks down");
            continue;
        }
        // Outer walls point away from the middle, hole walls towards it.
        let (dx, dy) = (centre[0] - 5.0, centre[1] - 5.0);
        let outward = n[0] * dx + n[1] * dy > 0.0;
        let on_hole = dx.abs() <= 1.0 + 1e-6 && dy.abs() <= 1.0 + 1e-6;
        assert_eq!(outward, !on_hole, "wall {t} at {centre:?}");
    }
}

#[test]
fn the_live_board_comes_in_tiles_without_normals() {
    let pcb = board(DesignSize::M);
    let resolve = |text: &str| text.to_owned();
    let built = board::build(&pcb, &resolve, &live());
    let tiles = built.layers.iter().filter(|l| l.tile.is_some()).count();
    assert!(tiles > 50, "{tiles} tiles");
    for layer in &built.layers {
        let key = layer.key();
        match layer.kind {
            LayerKind::Barrels => assert!(!layer.mesh.normals.is_empty(), "{key}"),
            _ => assert!(layer.mesh.normals.is_empty(), "{key}"),
        }
        assert!(key.contains('#'), "{key}");
    }
    // The same triangles as the export, the walls on fewer vertices.
    let full = board::build(&pcb, &resolve, &BoardOptions::default());
    let count = |b: &board::Board3d, kind: LayerKind| -> (usize, usize) {
        b.layers
            .iter()
            .filter(|l| l.kind == kind)
            .fold((0, 0), |(t, v), l| {
                (t + l.mesh.triangles(), v + l.mesh.positions.len())
            })
    };
    let (live_silk, _) = count(&built, LayerKind::Silk);
    let (full_silk, _) = count(&full, LayerKind::Silk);
    assert_eq!(live_silk, full_silk);
    let (live_triangles, live_vertices) = count(&built, LayerKind::Copper);
    let (full_triangles, full_vertices) = count(&full, LayerKind::Copper);
    assert!(live_triangles.abs_diff(full_triangles) * 100 < full_triangles);
    assert!(
        live_vertices * 2 < full_vertices,
        "{live_vertices} vs {full_vertices}"
    );
}

#[test]
fn an_edit_sends_only_the_tiles_it_changed() {
    let mut pcb = board(DesignSize::M);
    let resolve = |text: &str| text.to_owned();
    let first = board::build(&pcb, &resolve, &live());
    let (meta, data) = scene::encode(&pcb.name, &first, Vec::new());
    let known: HashMap<String, String> = meta
        .meshes
        .iter()
        .map(|m| (m.key.clone(), m.hash.clone()))
        .collect();
    assert!(meta.meshes.iter().all(|m| !m.reused));

    // Nothing changed: no data at all.
    let again = board::build(&pcb, &resolve, &live());
    let (meta, nothing) = scene::encode_known(&pcb.name, &again, Vec::new(), &known);
    assert_eq!(nothing.len(), 0);
    assert!(meta.meshes.iter().all(|m| m.reused));

    // A part moves: only the tiles around it travel.
    let id = pcb
        .footprints
        .iter()
        .nth(pcb.footprints.len() / 2)
        .unwrap()
        .id;
    let fp = pcb.footprints.get_mut(id).unwrap();
    fp.at.x += 500_000;
    let moved = board::build(&pcb, &resolve, &live());
    let (meta, some) = scene::encode_known(&pcb.name, &moved, Vec::new(), &known);
    let changed: Vec<&str> = meta
        .meshes
        .iter()
        .filter(|m| !m.reused)
        .map(|m| m.key.as_str())
        .collect();
    assert_ne!(changed.len(), 0);
    assert!(
        some.len() * 10 < data.len(),
        "{} of {} bytes",
        some.len(),
        data.len()
    );
    assert!(changed.len() * 10 < meta.meshes.len(), "{changed:?}");
}
