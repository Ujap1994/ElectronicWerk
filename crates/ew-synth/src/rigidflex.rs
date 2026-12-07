//! A small synthetic rigid-flex board: two rigid parts with a six-pin
//! header each, joined by a narrow flexible strip that has only the two
//! inner copper layers. The signals run straight through the strip on the
//! inner layers (generated, not a real circuit).

use std::collections::BTreeMap;

use ew_model::document::{Document, DocumentKind};
use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer};
use ew_model::outputs::OutputJob;
use ew_model::pcb::{
    BoardShape, Flex, Net, PadShape, Pcb, STANDARD_THICKNESS, Stackup, Track, Zone, ZoneFill,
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

/// The pins of the headers, from the bottom: their nets and inner layers.
const PINS: [(&str, CopperLayer); 6] = [
    ("GND", CopperLayer::Inner(2)),
    ("SIG1", CopperLayer::Inner(1)),
    ("SIG2", CopperLayer::Inner(2)),
    ("SIG3", CopperLayer::Inner(1)),
    ("SIG4", CopperLayer::Inner(2)),
    ("+3V3", CopperLayer::Inner(1)),
];

/// The rigid-flex demo project.
#[must_use]
#[allow(clippy::too_many_lines, reason = "the whole small board in one piece")]
pub fn generate(seed: u64) -> Project {
    let mut rng = Rng::new(seed);
    let mut id = || Id::from_random_bytes(rng.bytes());
    let mut project = Project::new(id(), "Rigid-flex demo");
    "A".clone_into(&mut project.manifest.revision);
    "Synthetic rigid-flex board: two rigid parts joined by a flexible strip (generated, not a real circuit)."
        .clone_into(&mut project.manifest.description);

    let mut pcb = Pcb::new(id(), "Board", Stackup::standard(4, STANDARD_THICKNESS));
    let mut nets: BTreeMap<&str, Id> = BTreeMap::new();
    for (name, _) in PINS {
        let net = id();
        pcb.nets.insert(Net {
            id: net,
            name: name.to_owned(),
            class: String::new(),
        });
        nets.insert(name, net);
    }

    // The two headers, one on each rigid part.
    for (designator, x) in [("J1", 10.0), ("J2", 70.0)] {
        let mut pads = Vec::new();
        for (k, (name, _)) in (0_u8..).zip(PINS) {
            let mut p = pad(
                id(),
                &(k + 1).to_string(),
                Point::new(0, mm((f64::from(k) - 2.5) * 2.54)),
                Size::new(um(1_700), um(1_700)),
                if k == 0 {
                    PadShape::Rect
                } else {
                    PadShape::Circle
                },
                true,
            );
            p.net = nets.get(name).copied();
            pads.push(p);
        }
        pcb.footprints.insert(part(
            id(),
            "PinHeader_1x06_P2.54mm",
            designator,
            "Header",
            at(x, 15.0),
            Size::new(mm(2.6), mm(15.3)),
            pads,
        ));
    }

    // The signals: straight through the strip on the inner layers.
    for (k, (name, layer)) in (0_u8..).zip(PINS) {
        let y = 15.0 + (f64::from(k) - 2.5) * 2.54;
        pcb.tracks.insert(Track {
            id: id(),
            layer,
            net: nets.get(name).copied(),
            width: if name.starts_with("SIG") {
                um(250)
            } else {
                um(500)
            },
            start: at(10.0, y),
            end: at(70.0, y),
            mid: None,
            locked: false,
        });
    }

    // Outline: the rigid parts full height, the strip narrower.
    let outline: Vec<Point> = [
        (0.0, 0.0),
        (25.0, 0.0),
        (25.0, 6.0),
        (55.0, 6.0),
        (55.0, 0.0),
        (80.0, 0.0),
        (80.0, 30.0),
        (55.0, 30.0),
        (55.0, 24.0),
        (25.0, 24.0),
        (25.0, 30.0),
        (0.0, 30.0),
    ]
    .iter()
    .map(|&(x, y)| at(x, y))
    .collect();
    pcb.shapes.insert(BoardShape {
        id: id(),
        layer: Layer::Outline,
        geometry: Geometry::Polygon { points: outline },
        width: um(100),
        filled: false,
    });

    // The flexible strip: only the inner layers.
    pcb.zones.insert(Zone {
        id: id(),
        name: "Strip".to_owned(),
        net: None,
        layers: vec![CopperLayer::Inner(1), CopperLayer::Inner(2)],
        outline: vec![at(25.0, 6.0), at(55.0, 6.0), at(55.0, 24.0), at(25.0, 24.0)],
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: Vec::new(),
        teardrop: false,
        flex: Some(Flex::default()),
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
    fn the_strip_is_a_flexible_part() {
        let project = generate(7);
        let pcb = project
            .documents
            .values()
            .find_map(|d| match d {
                Document::Pcb(pcb) => Some(pcb),
                _ => None,
            })
            .unwrap();
        let flex: Vec<_> = pcb.zones.iter().filter(|z| z.flex.is_some()).collect();
        assert_eq!(flex.len(), 1);
        assert_eq!(pcb.tracks.len(), 6);
        assert!(pcb.tracks.iter().all(|t| flex[0].layers.contains(&t.layer)));
    }
}
