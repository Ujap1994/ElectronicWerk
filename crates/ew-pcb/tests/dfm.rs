//! Manufacturability checks: acid traps, copper slivers, solder mask webs,
//! the aspect ratio of plated holes and the height of silkscreen text.

#![allow(clippy::unwrap_used, reason = "test helpers")]

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::{
    BoardShape, BoardText, FilledArea, Net, Pcb, STANDARD_THICKNESS, Stackup, Track, Via, Zone,
    ZoneFill,
};
use ew_model::shape::Geometry;
use ew_model::text::TextStyle;
use ew_model::units::{Angle, Point, mm, um};
use ew_pcb::drc::{Options, Report, check};
use serde_json::json;

fn board() -> (Pcb, Id, Id) {
    let mut pcb = Pcb::new(Id::random(), "B", Stackup::standard(2, STANDARD_THICKNESS));
    pcb.shapes.insert(BoardShape {
        id: Id::random(),
        layer: Layer::Outline,
        geometry: Geometry::Rect {
            start: Point::mm(0, 0),
            end: Point::mm(60, 40),
        },
        width: um(100),
        filled: false,
    });
    let mut net = |name: &str| {
        let id = Id::random();
        pcb.nets.insert(Net {
            id,
            name: name.into(),
            class: String::new(),
        });
        id
    };
    let (a, b) = (net("A"), net("B"));
    (pcb, a, b)
}

fn track(pcb: &mut Pcb, net: Id, start: Point, end: Point) {
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer: CopperLayer::Top,
        net: Some(net),
        width: um(250),
        start,
        end,
        mid: None,
        locked: false,
    });
}

fn count(report: &Report, code: &str) -> usize {
    report.findings.iter().filter(|f| f.code == code).count()
}

fn run(pcb: &Pcb) -> Report {
    check(pcb, None, &Options::default())
}

#[test]
fn acute_angles_between_tracks_are_acid_traps() {
    let (mut pcb, net, _) = board();
    // A right angle at (10, 10): fine.
    track(&mut pcb, net, Point::mm(10, 10), Point::mm(20, 10));
    track(&mut pcb, net, Point::mm(10, 10), Point::mm(10, 20));
    assert_eq!(count(&run(&pcb), "acid-trap"), 0);
    // 45° at (30, 10).
    track(&mut pcb, net, Point::mm(30, 10), Point::mm(40, 10));
    track(&mut pcb, net, Point::mm(30, 10), Point::mm(37, 17));
    let report = run(&pcb);
    assert_eq!(count(&report, "acid-trap"), 1, "{:?}", report.findings);
    let finding = report
        .findings
        .iter()
        .find(|f| f.code == "acid-trap")
        .unwrap();
    assert_eq!(finding.args["angle"], "45°");
    // A branch leaving a straight track at 45° (a T joint) traps too.
    let (mut pcb, net, _) = board();
    track(&mut pcb, net, Point::mm(10, 30), Point::mm(40, 30));
    track(&mut pcb, net, Point::mm(20, 30), Point::mm(25, 35));
    assert_eq!(count(&run(&pcb), "acid-trap"), 1);
    // A via on the joint fills the wedge.
    pcb.vias.insert(Via {
        id: Id::random(),
        at: Point::mm(20, 30),
        diameter: um(800),
        drill: um(400),
        net: Some(net),
        from: CopperLayer::Top,
        to: CopperLayer::Bottom,
        micro: false,
        fill: None,
        locked: false,
    });
    assert_eq!(count(&run(&pcb), "acid-trap"), 0);
}

fn pad(pcb: &mut Pcb, designator: &str, x: i64, net: Id) {
    let fp = serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "TP",
        "designator": designator,
        "at": [x, mm(20)],
        "pads": [{ "id": Id::random(), "number": "1", "shape": "rect", "at": [0, 0],
                   "size": [mm(1), mm(1)], "layers": ["cu.top", "mask.top"], "net": net }]
    }))
    .unwrap();
    pcb.footprints.insert(fp);
}

#[test]
fn narrow_solder_mask_webs_between_pads_of_different_nets() {
    // 1 mm pads, 1.05 mm apart: a web of 0.05 mm.
    let (mut pcb, a, b) = board();
    pad(&mut pcb, "TP1", mm(10), a);
    pad(&mut pcb, "TP2", um(11_050), b);
    let report = run(&pcb);
    assert_eq!(count(&report, "mask-web"), 1, "{:?}", report.findings);
    let finding = report
        .findings
        .iter()
        .find(|f| f.code == "mask-web")
        .unwrap();
    assert_eq!(finding.args["actual"], "0.05 mm");
    // Pads of one net may bridge.
    let (mut pcb, a, _) = board();
    pad(&mut pcb, "TP1", mm(10), a);
    pad(&mut pcb, "TP2", um(11_050), a);
    assert_eq!(count(&run(&pcb), "mask-web"), 0);
    // 0.2 mm is wide enough.
    let (mut pcb, a, b) = board();
    pad(&mut pcb, "TP1", mm(10), a);
    pad(&mut pcb, "TP2", um(11_200), b);
    assert_eq!(count(&run(&pcb), "mask-web"), 0);
}

#[test]
fn small_holes_in_a_thick_board() {
    let (mut pcb, net, _) = board();
    let mut via = |x: i64, drill: i64| {
        pcb.vias.insert(Via {
            id: Id::random(),
            at: Point::mm(x, 30),
            diameter: drill + um(300),
            drill,
            net: Some(net),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        });
    };
    // 1.6 mm board, at most 10:1: 0.15 mm is 10.7:1, 0.3 mm is fine.
    via(10, um(150));
    via(20, um(300));
    let report = run(&pcb);
    assert_eq!(count(&report, "drill-aspect"), 1, "{:?}", report.findings);
    let finding = report
        .findings
        .iter()
        .find(|f| f.code == "drill-aspect")
        .unwrap();
    assert_eq!(finding.args["required"], "10:1");
}

#[test]
fn small_silkscreen_text() {
    let (mut pcb, _, _) = board();
    let mut text = |size: i64| {
        pcb.texts.insert(BoardText {
            id: Id::random(),
            layer: Layer::Silkscreen(Side::Top),
            text: "REV A".into(),
            at: Point::mm(30, 5),
            rotation: Angle::ZERO,
            style: TextStyle {
                size,
                ..TextStyle::board()
            },
            mirrored: false,
        });
    };
    text(um(500));
    text(mm(1));
    assert_eq!(count(&run(&pcb), "silk-text"), 1);
}

fn pour(pcb: &mut Pcb, net: Id, points: Vec<Point>) {
    let outline = points.clone();
    pcb.zones.insert(Zone {
        id: Id::random(),
        name: "GND".into(),
        net: Some(net),
        layers: vec![CopperLayer::Bottom],
        outline,
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: vec![FilledArea {
            layer: CopperLayer::Bottom,
            points,
            holes: Vec::new(),
        }],
        teardrop: false,
        flex: None,
    });
}

#[test]
fn narrow_necks_of_a_pour_are_slivers() {
    // Two squares joined by a neck 0.1 mm wide and 3 mm long; the minimum
    // track width is 0.2 mm.
    let (mut pcb, net, _) = board();
    let p = |x: i64, y: i64| Point::new(um(x), um(y));
    pour(
        &mut pcb,
        net,
        vec![
            p(5_000, 5_000),
            p(10_000, 5_000),
            p(10_000, 7_450),
            p(13_000, 7_450),
            p(13_000, 5_000),
            p(18_000, 5_000),
            p(18_000, 10_000),
            p(13_000, 10_000),
            p(13_000, 7_550),
            p(10_000, 7_550),
            p(10_000, 10_000),
            p(5_000, 10_000),
        ],
    );
    let report = run(&pcb);
    assert_eq!(count(&report, "copper-sliver"), 1, "{:?}", report.findings);
    // A plain rectangle has none.
    let (mut pcb, net, _) = board();
    pour(
        &mut pcb,
        net,
        vec![
            p(5_000, 5_000),
            p(18_000, 5_000),
            p(18_000, 10_000),
            p(5_000, 10_000),
        ],
    );
    assert_eq!(count(&run(&pcb), "copper-sliver"), 0);
}

#[test]
fn every_maker_has_values_for_the_manufacturability_checks() {
    for maker in ew_model::rules::makers() {
        let c = maker.constraints;
        assert!(c.min_track_width > 0 && c.min_clearance > 0, "{}", maker.id);
        assert!(c.min_mask_web > 0 && c.max_aspect_ratio > 0, "{}", maker.id);
        // A via of the minimum drill and ring is no smaller than the minimum via.
        assert!(
            c.min_via_drill + 2 * c.min_annular_ring <= c.min_via_diameter + um(10),
            "{}",
            maker.id
        );
        assert!(maker.url.starts_with("https://"), "{}", maker.id);
    }
}
