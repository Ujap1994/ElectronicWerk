//! A small synthetic board for the power distribution analysis: a power
//! connector feeds three ICs over `+5V` tracks of different widths on the
//! top side, and a `GND` pour covers the bottom side, joined to the ground
//! pins by vias (generated, not a real circuit).
//!
//! The `+5V` trunk (1 mm) splits at one point into a 0.6 mm branch to U1,
//! a 0.5 mm branch to U2 (too thin for a driver that draws 1.5 A) and a
//! 0.3 mm branch to U3. Every bend is 45°.

use std::collections::BTreeMap;

use ew_model::document::{Document, DocumentKind};
use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer};
use ew_model::outputs::OutputJob;
use ew_model::pcb::{
    BoardShape, FilledArea, Net, PadShape, Pcb, STANDARD_THICKNESS, Stackup, Track, Via, Zone,
    ZoneFill,
};
use ew_model::project::{DocumentRef, Project};
use ew_model::rules::Rules;
use ew_model::shape::Geometry;
use ew_model::units::{Point, Size, um};

use crate::rng::Rng;
use crate::routing::{pad, part};

#[allow(
    clippy::cast_possible_truncation,
    reason = "board coordinates in millimetres stay far below i64"
)]
fn mm(v: f64) -> i64 {
    (v * 1e6).round() as i64
}

fn at(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}

/// The power demo project.
#[must_use]
#[allow(clippy::too_many_lines, reason = "the whole small board in one piece")]
pub fn generate(seed: u64) -> Project {
    let mut rng = Rng::new(seed);
    let mut id = || Id::from_random_bytes(rng.bytes());
    let mut project = Project::new(id(), "Power demo");
    "A".clone_into(&mut project.manifest.revision);
    "Synthetic board for the power distribution analysis (generated, not a real circuit)."
        .clone_into(&mut project.manifest.description);

    let mut pcb = Pcb::new(id(), "Board", Stackup::standard(2, STANDARD_THICKNESS));
    let mut nets: BTreeMap<&str, Id> = BTreeMap::new();
    for name in ["+5V", "GND"] {
        let net = id();
        pcb.nets.insert(Net {
            id: net,
            name: name.to_owned(),
            class: String::new(),
        });
        nets.insert(name, net);
    }
    let net = |name: &str| nets.get(name).copied();

    // J1: power in, pin 1 +5V above pin 2 GND.
    let mut power = Vec::new();
    for (k, name) in [(0_u8, "+5V"), (1, "GND")] {
        let mut p = pad(
            id(),
            &(k + 1).to_string(),
            Point::new(0, mm(1.27 - f64::from(k) * 2.54)),
            Size::new(um(1_700), um(1_700)),
            if k == 0 {
                PadShape::Rect
            } else {
                PadShape::Circle
            },
            true,
        );
        p.net = net(name);
        power.push(p);
    }
    pcb.footprints.insert(part(
        id(),
        "PinHeader_1x02_P2.54mm",
        "J1",
        "5 V in",
        at(5.0, 17.0),
        Size::new(mm(2.6), mm(5.1)),
        power,
    ));

    // Three SOIC-8 parts: pin 1 is +5V, pin 4 GND.
    for (designator, value, x, y) in [
        ("U1", "MCU", 25.0, 25.0),
        ("U2", "Driver", 25.0, 9.0),
        ("U3", "Sensor", 42.0, 17.0),
    ] {
        let mut pads = Vec::new();
        for pin in 1..=8_u8 {
            let left = pin <= 4;
            let row = if left { pin - 1 } else { 8 - pin };
            let px = if left { -2.475 } else { 2.475 };
            let py = 1.905 - f64::from(row) * 1.27;
            let mut p = pad(
                id(),
                &pin.to_string(),
                at(px, py),
                Size::new(um(1_950), um(600)),
                PadShape::RoundRect { ratio: 250 },
                false,
            );
            p.net = match pin {
                1 => net("+5V"),
                4 => net("GND"),
                _ => None,
            };
            pads.push(p);
        }
        pcb.footprints.insert(part(
            id(),
            "SOIC-8_3.9x4.9mm_P1.27mm",
            designator,
            value,
            at(x, y),
            Size::new(mm(3.9), mm(4.9)),
            pads,
        ));
    }

    // +5V on the top side: the trunk and three branches from one point.
    let mut track = |width: f64, points: &[(f64, f64)], name: &str, id: &mut dyn FnMut() -> Id| {
        for pair in points.windows(2) {
            pcb.tracks.insert(Track {
                id: id(),
                layer: CopperLayer::Top,
                net: net(name),
                width: mm(width),
                start: at(pair[0].0, pair[0].1),
                end: at(pair[1].0, pair[1].1),
                mid: None,
                locked: false,
            });
        }
    };
    track(1.0, &[(5.0, 18.27), (12.0, 18.27)], "+5V", &mut id);
    track(
        0.6,
        &[(12.0, 18.27), (20.635, 26.905), (22.525, 26.905)],
        "+5V",
        &mut id,
    );
    track(
        0.5,
        &[(12.0, 18.27), (19.365, 10.905), (22.525, 10.905)],
        "+5V",
        &mut id,
    );
    track(
        0.3,
        &[
            (12.0, 18.27),
            (30.0, 18.27),
            (30.635, 18.905),
            (39.525, 18.905),
        ],
        "+5V",
        &mut id,
    );
    // The ground pins go down to the pour.
    for (x, y) in [(22.525, 23.095), (22.525, 7.095), (39.525, 15.095)] {
        track(0.5, &[(x, y), (x - 2.5, y)], "GND", &mut id);
        pcb.vias.insert(Via {
            id: id(),
            at: at(x - 2.5, y),
            diameter: um(800),
            drill: um(400),
            net: net("GND"),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        });
    }

    // GND on the bottom side, around the +5V pin of J1.
    let outline = vec![at(1.0, 1.0), at(49.0, 1.0), at(49.0, 33.0), at(1.0, 33.0)];
    let hole: Vec<Point> = (0..16)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::PI / 8.0;
            at(5.0 + 1.4 * a.cos(), 18.27 + 1.4 * a.sin())
        })
        .collect();
    pcb.zones.insert(Zone {
        id: id(),
        name: "GND".to_owned(),
        net: net("GND"),
        layers: vec![CopperLayer::Bottom],
        outline: vec![at(0.5, 0.5), at(49.5, 0.5), at(49.5, 33.5), at(0.5, 33.5)],
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: vec![FilledArea {
            layer: CopperLayer::Bottom,
            points: outline,
            holes: vec![hole],
        }],
        teardrop: false,
        flex: None,
    });

    pcb.shapes.insert(BoardShape {
        id: id(),
        layer: Layer::Outline,
        geometry: Geometry::Rect {
            start: Point::new(0, 0),
            end: at(50.0, 34.0),
        },
        width: um(100),
        filled: false,
    });

    let rules = Rules::new(id(), "Design rules");
    let mut add = |kind: DocumentKind, path: &str, document: Document| {
        let reference = DocumentRef {
            id: document.id(),
            kind,
            path: path.to_owned(),
        };
        project
            .add_document(reference, usize::MAX, document)
            .unwrap_or_default();
    };
    add(DocumentKind::Pcb, "pcb/board.ewpcb", Document::Pcb(pcb));
    add(
        DocumentKind::Rules,
        "rules/design.ewrules",
        Document::Rules(rules),
    );
    let job = OutputJob::fabrication(id(), "Fabrication", &mut id);
    add(
        DocumentKind::OutputJob,
        "outputs/fabrication.ewout",
        Document::OutputJob(job),
    );
    project
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_has_its_supply_nets() {
        let project = generate(7);
        let pcb = project
            .documents
            .values()
            .find_map(|d| match d {
                Document::Pcb(pcb) => Some(pcb),
                _ => None,
            })
            .unwrap();
        assert_eq!(pcb.footprints.len(), 4);
        assert_eq!(pcb.vias.len(), 3);
        assert_eq!(pcb.zones.len(), 1);
        // Every bend of a track is 45°.
        for track in &pcb.tracks {
            let dx = (track.end.x - track.start.x).abs();
            let dy = (track.end.y - track.start.y).abs();
            assert!(dx == 0 || dy == 0 || dx == dy, "{track:?}");
        }
    }
}
