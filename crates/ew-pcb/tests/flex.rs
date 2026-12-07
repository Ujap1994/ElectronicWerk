//! Rigid-flex boards: the flexible part has only some copper layers, no
//! holes, no parts and no sharp corners, keeps pads and vias away from its
//! edge, and pours stop at it on the layers it lacks.

#![allow(clippy::unwrap_used, reason = "test helpers")]

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer};
use ew_model::pcb::{
    BoardShape, Flex, FootprintInstance, Net, Pcb, STANDARD_THICKNESS, Stackup, Track, Via, Zone,
    ZoneFill,
};
use ew_model::shape::Geometry;
use ew_model::units::{Point, mm, um};
use ew_pcb::drc::{Options, check};
use ew_pcb::fill::fill;
use serde_json::json;

const IN1: CopperLayer = CopperLayer::Inner(1);
const IN2: CopperLayer = CopperLayer::Inner(2);

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<Point> {
    vec![
        Point::mm(x0, y0),
        Point::mm(x1, y0),
        Point::mm(x1, y1),
        Point::mm(x0, y1),
    ]
}

fn zone(layers: Vec<CopperLayer>, outline: Vec<Point>) -> Zone {
    Zone {
        id: Id::random(),
        name: String::new(),
        net: None,
        layers,
        outline,
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: Vec::new(),
        teardrop: false,
        flex: None,
    }
}

/// A four-layer board of 60 × 30 mm; between x = 20 and 40 mm it is a flex
/// part with only the two inner layers.
fn board() -> (Pcb, Id, Id) {
    let mut pcb = Pcb::new(Id::random(), "B", Stackup::standard(4, STANDARD_THICKNESS));
    pcb.shapes.insert(BoardShape {
        id: Id::random(),
        layer: Layer::Outline,
        geometry: Geometry::Rect {
            start: Point::mm(0, 0),
            end: Point::mm(60, 30),
        },
        width: um(100),
        filled: false,
    });
    let net = Id::random();
    pcb.nets.insert(Net {
        id: net,
        name: "SIG".into(),
        class: String::new(),
    });
    let mut flex = zone(vec![IN1, IN2], rect(20, 0, 40, 30));
    flex.name = "Cable".into();
    flex.flex = Some(Flex::default());
    let flex_id = flex.id;
    pcb.zones.insert(flex);
    (pcb, net, flex_id)
}

fn track(pcb: &mut Pcb, net: Id, layer: CopperLayer, a: Point, b: Point) -> Id {
    let id = Id::random();
    pcb.tracks.insert(Track {
        id,
        layer,
        net: Some(net),
        width: um(200),
        start: a,
        end: b,
        mid: None,
        locked: false,
    });
    id
}

fn codes(pcb: &Pcb) -> Vec<(String, String)> {
    check(pcb, None, &Options::default())
        .findings
        .into_iter()
        .filter(|f| f.code.starts_with("flex-"))
        .map(|f| (f.code, f.message))
        .collect()
}

#[test]
fn copper_on_layers_the_flex_part_lacks() {
    let (mut pcb, net, _) = board();
    // On an inner layer: fine. On top: not in the flex part.
    track(&mut pcb, net, IN1, Point::mm(10, 10), Point::mm(50, 10));
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        Point::mm(10, 20),
        Point::mm(50, 20),
    );
    let found = codes(&pcb);
    let layer: Vec<_> = found.iter().filter(|(c, _)| c == "flex-layer").collect();
    assert_eq!(layer.len(), 1, "{found:?}");
    assert!(layer[0].1.contains("flexible part Cable"), "{found:?}");
}

#[test]
fn holes_parts_and_the_edge() {
    let (mut pcb, net, _) = board();
    // A via inside, a via 0.5 mm outside the edge, one far away.
    for (x, y) in [(mm(30), mm(15)), (um(40_500), mm(5)), (mm(50), mm(5))] {
        pcb.vias.insert(Via {
            id: Id::random(),
            at: Point::new(x, y),
            diameter: um(600),
            drill: um(300),
            net: Some(net),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        });
    }
    // A part on the flex part (courtyard 2 × 2 mm).
    let fp: FootprintInstance = serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "R",
        "designator": "R7",
        "at": [mm(30), mm(25)],
        "pads": [],
        "graphics": [{ "layer": "courtyard.top",
                       "geometry": { "rect": { "start": [mm(-1), mm(-1)], "end": [mm(1), mm(1)] } },
                       "width": um(50) }]
    }))
    .unwrap();
    pcb.footprints.insert(fp);
    let found = codes(&pcb);
    let count = |code: &str| found.iter().filter(|(c, _)| c == code).count();
    assert_eq!(count("flex-hole"), 1, "{found:?}");
    assert_eq!(count("flex-part"), 1, "{found:?}");
    assert!(
        found
            .iter()
            .any(|(c, m)| c == "flex-part" && m.contains("R7")),
        "{found:?}"
    );
    // The via inside touches no edge; the one 0.5 mm outside does.
    assert_eq!(count("flex-transition"), 1, "{found:?}");
}

#[test]
fn sharp_corners_but_not_straight_joints_or_arcs() {
    let (mut pcb, net, _) = board();
    // A 45° bend inside the flex part, and a straight joint.
    track(&mut pcb, net, IN1, Point::mm(22, 5), Point::mm(27, 5));
    track(&mut pcb, net, IN1, Point::mm(27, 5), Point::mm(32, 10));
    track(&mut pcb, net, IN2, Point::mm(22, 20), Point::mm(30, 20));
    track(&mut pcb, net, IN2, Point::mm(30, 20), Point::mm(38, 20));
    let found = codes(&pcb);
    let corners: Vec<_> = found.iter().filter(|(c, _)| c == "flex-corner").collect();
    assert_eq!(corners.len(), 1, "{found:?}");
}

#[test]
fn pours_stop_at_the_flex_part_on_the_layers_it_lacks() {
    let (mut pcb, net, _) = board();
    let mut pour = zone(vec![CopperLayer::Top, IN1], rect(0, 0, 60, 30));
    pour.net = Some(net);
    // No pad joins the pour: keep its islands.
    pour.fill.island_removal = ew_model::pcb::IslandRemoval::Never;
    let id = pour.id;
    pcb.zones.insert(pour);
    let filled = fill(&pcb, None, Some(&[id]));
    let areas = &filled[0].areas;
    let inside = |p: Point| p.x > mm(20) + um(100) && p.x < mm(40) - um(100);
    // On top, no corner of the fill lies inside the flex part.
    for area in areas.iter().filter(|a| a.layer == CopperLayer::Top) {
        assert!(!area.points.iter().any(|p| inside(*p)), "{:?}", area.points);
    }
    // On the inner layer the pour runs through.
    let inner: i64 = areas
        .iter()
        .filter(|a| a.layer == IN1)
        .flat_map(|a| a.points.iter())
        .map(|p| p.x)
        .max()
        .unwrap();
    assert!(inner > mm(50));
    assert!(areas.iter().filter(|a| a.layer == CopperLayer::Top).count() >= 2);
}

#[test]
fn a_pad_wholly_inside_a_keepout_area_is_found() {
    let (mut pcb, _, flex) = board();
    pcb.zones.remove(flex);
    let mut keepout = zone(vec![CopperLayer::Top], rect(10, 10, 20, 20));
    keepout.keepout = Some(ew_model::pcb::Keepout {
        pads: true,
        ..ew_model::pcb::Keepout::default()
    });
    pcb.zones.insert(keepout);
    let fp: FootprintInstance = serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "TP",
        "designator": "TP1",
        "at": [mm(15), mm(15)],
        "pads": [{ "id": Id::random(), "number": "1", "shape": "rect", "at": [0, 0],
                   "size": [mm(1), mm(1)], "layers": ["cu.top"] }]
    }))
    .unwrap();
    pcb.footprints.insert(fp);
    let report = check(&pcb, None, &Options::default());
    assert!(
        report.findings.iter().any(|f| f.code == "keepout"),
        "{:?}",
        report.findings
    );
}
