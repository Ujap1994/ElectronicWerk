//! Imports the synthetic KiCad 10 board and schematic `tests/fixtures/extras`
//! (made with KiCad's own Python module by
//! `scripts/make-kicad-extras-fixture.py`): chamfered and custom pads, a
//! padstack per inner layer, keep-out areas of footprints, a net tie, text
//! boxes, tables and dashed lines.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    reason = "test helpers may panic"
)]

use std::path::PathBuf;

use ew_kicad::import_project;
use ew_model::document::Document;
use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::{FootprintInstance, PadShape, PadStackLayers, Pcb};
use ew_model::schematic::Schematic;
use ew_model::shape::{Geometry, LineStyle};
use ew_model::units::Point;

fn imported() -> ew_kicad::Imported {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extras/extras.kicad_pcb");
    import_project(&path, None).unwrap()
}

fn board(project: &ew_model::project::Project) -> &Pcb {
    project
        .documents
        .values()
        .find_map(|doc| match doc {
            Document::Pcb(pcb) => Some(pcb),
            _ => None,
        })
        .unwrap()
}

fn sheet(project: &ew_model::project::Project) -> &Schematic {
    project
        .documents
        .values()
        .find_map(|doc| match doc {
            Document::Schematic(sheet) => Some(sheet),
            _ => None,
        })
        .unwrap()
}

fn part<'a>(pcb: &'a Pcb, designator: &str) -> &'a FootprintInstance {
    pcb.footprints
        .iter()
        .find(|fp| fp.designator == designator)
        .unwrap()
}

fn mm(p: Point) -> (f64, f64) {
    (p.x as f64 / 1e6, p.y as f64 / 1e6)
}

fn area(points: &[Point]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (mm(points[i]), mm(points[(i + 1) % n]));
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
}

#[test]
fn nothing_is_left_out() {
    let imported = imported();
    let codes: Vec<&str> = imported
        .report
        .findings
        .iter()
        .map(|f| f.code.as_str())
        .collect();
    for code in [
        "chamfered-pad",
        "custom-pad",
        "padstack-inner",
        "padstack-shape",
        "footprint-zone",
        "text-box",
    ] {
        assert!(!codes.contains(&code), "{code}: {:?}", imported.report);
    }
    assert!(
        !imported
            .report
            .findings
            .iter()
            .any(|f| f.message.contains("text_box") || f.message.contains("`table`")),
        "{:?}",
        imported.report
    );
}

#[test]
fn chamfered_pads_keep_their_cut_and_rounded_corners() {
    let imported = imported();
    let fp = part(board(&imported.project), "CHAMFER");
    let PadShape::Custom { points } = &fp.pads[0].shape else {
        panic!("{:?}", fp.pads[0].shape);
    };
    // 2 × 1.5 mm, two corners cut by 0.375 mm, two rounded with 0.375 mm.
    let r: f64 = 0.375;
    let expected = 3.0 - r * r - 2.0 * r * r * (1.0 - std::f64::consts::FRAC_PI_4);
    assert!((area(points) - expected).abs() < 0.002, "{}", area(points));
    // The cut at KiCad's top left (y up here: x < 0, y > 0).
    let vertices: Vec<(f64, f64)> = points.iter().map(|p| mm(*p)).collect();
    assert!(
        vertices.iter().any(|v| near(*v, (-1.0, 0.375))),
        "{vertices:?}"
    );
    assert!(
        vertices.iter().any(|v| near(*v, (-0.625, 0.75))),
        "{vertices:?}"
    );
    // The second pad has one cut corner.
    assert!(matches!(fp.pads[1].shape, PadShape::Custom { .. }));
}

#[test]
fn custom_pads_unite_all_their_shapes() {
    let imported = imported();
    let fp = part(board(&imported.project), "CUSTOM");
    let PadShape::Custom { points } = &fp.pads[0].shape else {
        panic!("{:?}", fp.pads[0].shape);
    };
    let xs = points.iter().map(|p| mm(*p).0);
    let ys = points.iter().map(|p| mm(*p).1);
    let (min_x, max_x) = (
        xs.clone().fold(f64::MAX, f64::min),
        xs.fold(f64::MIN, f64::max),
    );
    let (min_y, max_y) = (
        ys.clone().fold(f64::MAX, f64::min),
        ys.fold(f64::MIN, f64::max),
    );
    // The anchor (1 × 1), the bar to x = 2, the circle of 0.8 mm at x = 2
    // and the 0.6 mm line down to y = 2 (y up here).
    assert!((min_x + 0.5).abs() < 0.01, "{min_x}");
    assert!((max_x - 2.8).abs() < 0.01, "{max_x}");
    assert!((max_y - 0.8).abs() < 0.01, "{max_y}");
    assert!((min_y + 2.3).abs() < 0.01, "{min_y}");
}

#[test]
fn padstacks_keep_a_shape_per_inner_layer() {
    let imported = imported();
    let pad = &part(board(&imported.project), "STACK").pads[0];
    let layers: Vec<PadStackLayers> = pad.stack.iter().map(|e| e.layers).collect();
    assert_eq!(
        layers,
        [
            PadStackLayers::Layer(1),
            PadStackLayers::Layer(2),
            PadStackLayers::Back
        ]
    );
    let size = |layer| pad.on_copper(layer, false, 4).size.w;
    assert_eq!(size(CopperLayer::Top), 1_800_000);
    assert_eq!(size(CopperLayer::Inner(1)), 1_200_000);
    assert_eq!(size(CopperLayer::Inner(2)), 1_600_000);
    assert_eq!(size(CopperLayer::Bottom), 2_400_000);
    // On the bottom, the inner layers count from the other side.
    assert_eq!(
        pad.on_copper(CopperLayer::Inner(1), true, 4).size.w,
        1_600_000
    );
}

/// A footprint-local point on the board, as the board model places it.
fn placed(fp: &FootprintInstance, p: Point) -> (f64, f64) {
    let (x, y) = mm(p);
    let x = if fp.side == Side::Bottom { -x } else { x };
    let (sin, cos) = fp.rotation.degrees().to_radians().sin_cos();
    let at = mm(fp.at);
    (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos)
}

#[test]
fn keep_out_areas_of_footprints_move_with_the_part() {
    let imported = imported();
    let pcb = board(&imported.project);
    let top = part(pcb, "ANT1");
    let bottom = part(pcb, "ANT2");
    assert_eq!(top.keepouts.len(), 1);
    assert_eq!(bottom.keepouts.len(), 1);
    let keepout = &top.keepouts[0];
    assert_eq!(keepout.name, "Antenna");
    assert!(keepout.keepout.tracks && keepout.keepout.vias && keepout.keepout.footprints);
    assert!(!keepout.keepout.pads);
    assert_eq!(keepout.layers.len(), 4);
    // Both carry the same area in their own coordinates; a bottom part is
    // imported turned by a half turn (as its pads are).
    let own: Vec<(f64, f64)> = keepout.outline.iter().map(|p| mm(*p)).collect();
    for corner in [(-4.0, 1.0), (4.0, 1.0), (4.0, 6.0), (-4.0, 6.0)] {
        assert!(own.iter().any(|p| near(*p, corner)), "{own:?}");
        assert!(
            bottom.keepouts[0]
                .outline
                .iter()
                .any(|p| near(mm(*p), (-corner.0, -corner.1))),
            "{:?}",
            bottom.keepouts[0].outline
        );
    }
    // Placed on the board, they are where KiCad has them (y up: 210 − y).
    let kicad = [
        (38.964_102, 36.133_975),
        (32.035_898, 32.133_975),
        (34.535_898, 27.803_848),
        (41.464_102, 31.803_848),
    ];
    for (x, y) in kicad {
        assert!(
            bottom.keepouts[0]
                .outline
                .iter()
                .any(|p| near(placed(bottom, *p), (x, 210.0 - y))),
            "({x}, {y})"
        );
    }
    for (x, y) in [(14.0, 39.0), (14.0, 31.0), (9.0, 31.0), (9.0, 39.0)] {
        assert!(
            keepout
                .outline
                .iter()
                .any(|p| near(placed(top, *p), (x, 210.0 - y))),
            "({x}, {y})"
        );
    }
}

#[test]
fn net_ties_are_read() {
    let imported = imported();
    let fp = part(board(&imported.project), "TIE");
    assert_eq!(fp.net_ties, vec![vec!["1".to_owned(), "2".to_owned()]]);
}

#[test]
fn text_boxes_and_tables_on_the_board() {
    let imported = imported();
    let pcb = board(&imported.project);
    let silk = Layer::Silkscreen(Side::Top);
    let note = pcb
        .texts
        .iter()
        .find(|t| t.text.starts_with("Made up"))
        .unwrap();
    assert_eq!(
        note.text.replace('\n', " "),
        "Made up for tests: a text box with a border"
    );
    assert!(note.text.contains('\n'), "wrapped: {:?}", note.text);
    for cell in ["Rev", "Date", "A", "2026-12-07"] {
        assert!(
            pcb.texts.iter().any(|t| t.text == cell && t.layer == silk),
            "{cell}"
        );
    }
    let lines = pcb
        .shapes
        .iter()
        .filter(|s| s.layer == silk && matches!(s.geometry, Geometry::Line { .. }))
        .count();
    // The text box frame (4), the table border (4), one row line and one
    // column line of two cells each (4).
    assert_eq!(lines, 12);
}

#[test]
fn text_boxes_tables_and_dashed_lines_on_sheets() {
    let imported = imported();
    let sheet = sheet(&imported.project);
    let note = sheet
        .texts
        .iter()
        .find(|t| t.text.starts_with("A text box"))
        .unwrap();
    assert!(note.text.contains('\n'), "wrapped: {:?}", note.text);
    for cell in ["Signal", "Note", "SCL", "Pull-up on the board"] {
        assert!(sheet.texts.iter().any(|t| t.text == cell), "{cell}");
    }
    let dashed = sheet
        .shapes
        .iter()
        .filter(|s| s.stroke.style == LineStyle::Dash)
        .count();
    // The text box frame and the rectangle.
    assert_eq!(dashed, 2);
    assert!(
        sheet
            .shapes
            .iter()
            .any(|s| s.stroke.style == LineStyle::DashDot)
    );
}
