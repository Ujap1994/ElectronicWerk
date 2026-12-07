//! Rules that come with a part: keep-out areas of a footprint (they move
//! with it, spare its own pads) and net ties (pads of a group join their
//! nets on purpose).

#![allow(clippy::unwrap_used, reason = "test helpers")]

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer};
use ew_model::pcb::{BoardShape, FootprintInstance, Net, Pcb, STANDARD_THICKNESS, Stackup, Track};
use ew_model::shape::Geometry;
use ew_model::units::{Point, mm, um};
use ew_pcb::drc::{Options, Report, check};
use serde_json::{Value, json};

fn board() -> Pcb {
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
    pcb
}

fn net(pcb: &mut Pcb, name: &str) -> Id {
    let id = Id::random();
    pcb.nets.insert(Net {
        id,
        name: name.into(),
        class: String::new(),
    });
    id
}

fn pad(number: &str, x: i64, net: Option<Id>) -> Value {
    json!({ "id": Id::random(), "number": number, "shape": "circle", "at": [x, 0],
            "size": [um(600), um(600)], "layers": ["cu.top"], "net": net })
}

fn codes(report: &Report, code: &str) -> usize {
    report.findings.iter().filter(|f| f.code == code).count()
}

/// A module with an antenna: one pad, and a keep-out area for tracks,
/// vias and parts beside it (5 to 15 mm right of the origin).
fn module(at: (i64, i64), rotation: f64, side: &str) -> FootprintInstance {
    serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "MOD",
        "designator": "U1",
        "at": [mm(at.0), mm(at.1)],
        "rotation": rotation,
        "side": side,
        "pads": [pad("1", 0, None), pad("2", mm(6), None)],
        "keepouts": [{
            "name": "Antenna",
            "layers": ["cu.top", "cu.bottom"],
            "outline": [[mm(5), mm(-3)], [mm(15), mm(-3)], [mm(15), mm(3)], [mm(5), mm(3)]],
            "keepout": { "tracks": true, "vias": true, "footprints": true }
        }]
    }))
    .unwrap()
}

fn track(pcb: &mut Pcb, a: Point, b: Point) {
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer: CopperLayer::Top,
        net: None,
        width: um(250),
        start: a,
        end: b,
        mid: None,
        locked: false,
    });
}

#[test]
fn a_keep_out_area_of_a_part_moves_with_it_and_spares_its_own_pads() {
    let mut pcb = board();
    // Pad 2 of the part lies in its own keep-out area: allowed.
    pcb.footprints.insert(module((10, 20), 0.0, "top"));
    let report = check(&pcb, None, &Options::default());
    assert_eq!(codes(&report, "keepout"), 0, "{:?}", report.findings);
    // A track through the area (x 15 to 25 mm on the board) is not.
    track(&mut pcb, Point::mm(20, 10), Point::mm(20, 30));
    let report = check(&pcb, None, &Options::default());
    let found: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.code == "keepout")
        .collect();
    assert_eq!(found.len(), 1, "{:?}", report.findings);
    assert!(
        found[0].message.contains("U1 Antenna"),
        "{}",
        found[0].message
    );
    // Turned by a half turn, the area lies left of the part: the track at
    // x = 20 mm is clear, one at x = 0 mm (10 − 10) is in it.
    let mut pcb = board();
    pcb.footprints.insert(module((20, 20), 180.0, "top"));
    track(&mut pcb, Point::mm(28, 10), Point::mm(28, 30));
    let report = check(&pcb, None, &Options::default());
    assert_eq!(codes(&report, "keepout"), 0, "{:?}", report.findings);
    track(&mut pcb, Point::mm(10, 10), Point::mm(10, 30));
    let report = check(&pcb, None, &Options::default());
    assert_eq!(codes(&report, "keepout"), 1, "{:?}", report.findings);
}

#[test]
fn another_parts_pads_may_not_lie_in_the_area() {
    let mut pcb = board();
    pcb.footprints.insert(module((10, 20), 0.0, "top"));
    let other: FootprintInstance = serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "R",
        "designator": "R1",
        "at": [mm(22), mm(20)],
        "pads": [pad("1", 0, None)]
    }))
    .unwrap();
    pcb.footprints.insert(other);
    let report = check(&pcb, None, &Options::default());
    let found: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.code == "keepout")
        .collect();
    assert_eq!(found.len(), 1, "{:?}", report.findings);
    assert!(found[0].message.contains("R1"), "{}", found[0].message);
}

#[test]
fn pads_of_a_net_tie_may_touch() {
    let mut pcb = board();
    let (a, b) = (net(&mut pcb, "GND"), net(&mut pcb, "AGND"));
    // Two pads of 0.6 mm, 0.5 mm apart: they overlap.
    let tie = |ties: Value| -> FootprintInstance {
        serde_json::from_value(json!({
            "id": Id::random(),
            "footprint": "NetTie",
            "designator": "NT1",
            "at": [mm(30), mm(20)],
            "pads": [pad("1", 0, Some(a)), pad("2", um(500), Some(b))],
            "netTies": ties
        }))
        .unwrap()
    };
    pcb.footprints.insert(tie(json!([])));
    let report = check(&pcb, None, &Options::default());
    assert_eq!(codes(&report, "short"), 1, "{:?}", report.findings);
    let mut pcb = board();
    let (a2, b2) = (net(&mut pcb, "GND"), net(&mut pcb, "AGND"));
    let mut fp = tie(json!([["1", "2"]]));
    fp.pads[0].net = Some(a2);
    fp.pads[1].net = Some(b2);
    pcb.footprints.insert(fp);
    let report = check(&pcb, None, &Options::default());
    assert_eq!(codes(&report, "short"), 0, "{:?}", report.findings);
    assert_eq!(codes(&report, "clearance"), 0, "{:?}", report.findings);
}
