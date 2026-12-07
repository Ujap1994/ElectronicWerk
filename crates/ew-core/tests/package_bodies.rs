//! Bodies for parts without a 3D model: the footprints of the footprint
//! wizard (as many boards use them) get a body of the right kind and size.

#![allow(clippy::unwrap_used, reason = "test helpers may panic")]

use std::collections::BTreeMap;

use ew_model::id::Id;
use ew_model::layer::Side;
use ew_model::pcb::FootprintInstance;
use ew_model::units::{Angle, Point};

fn instance(preset: &str) -> FootprintInstance {
    let wizard = ew_libedit::wizard::presets()
        .into_iter()
        .find(|p| p.name == preset)
        .unwrap()
        .wizard;
    let name = ew_libedit::wizard::suggest_name(&wizard);
    let def = ew_libedit::wizard::generate(&wizard, &name).unwrap();
    FootprintInstance {
        id: Id::random(),
        component: None,
        footprint: def.name.clone(),
        designator: "U1".into(),
        value: String::new(),
        at: Point::ORIGIN,
        rotation: Angle::ZERO,
        side: Side::Top,
        locked: false,
        pads: def.pads.clone(),
        graphics: def.graphics.clone(),
        texts: def.texts.clone(),
        models: Vec::new(),
        properties: BTreeMap::new(),
        attributes: def.attributes,
        keepouts: Vec::new(),
        net_ties: Vec::new(),
    }
}

/// The box of all meshes: [x0, y0, z0, x1, y1, z1] (mm).
fn bounds(preset: &str) -> [f32; 6] {
    let meshes = ew_board3d::generated::package_meshes(&instance(preset)).unwrap();
    let mut b = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    for (_, mesh) in &meshes {
        assert!(!mesh.is_empty(), "{preset}");
        for p in &mesh.positions {
            for k in 0..3 {
                b[k] = b[k].min(p[k]);
                b[k + 3] = b[k + 3].max(p[k]);
            }
        }
    }
    b
}

#[test]
fn wizard_footprints_get_bodies_of_their_size() {
    // An 0603 chip: 1.6 × 0.8 mm, below a millimetre high.
    let chip = bounds("0603");
    assert!((chip[3] - chip[0] - 1.6).abs() < 0.3, "{chip:?}");
    assert!(chip[5] > 0.2 && chip[5] < 1.0, "{chip:?}");
    // SOIC-8: leads reach the 6 mm span, the body is about 1.6 mm high.
    let soic = bounds("SOIC-8");
    assert!((soic[3] - soic[0] - 6.0).abs() < 0.8, "{soic:?}");
    assert!(soic[5] > 1.0 && soic[5] < 2.0, "{soic:?}");
    // QFN-16 3×3: flat, within its outline.
    let qfn = bounds("QFN-16 3x3");
    assert!(qfn[3] - qfn[0] < 3.6, "{qfn:?}");
    assert!(qfn[5] < 1.0, "{qfn:?}");
    // TO-92: standing, its leads through the board.
    let to92 = bounds("TO-92");
    assert!(to92[2] < -1.0 && to92[5] > 4.0, "{to92:?}");
    // A JSON form for the 3D view.
    let json = ew_core::board3d::package_mesh_json(&instance("SOIC-8"));
    assert_eq!(json["success"], true);
    assert!(
        json["meshes"][0]["index"]["array"]
            .as_array()
            .unwrap()
            .len()
            > 30
    );
}
