//! A small synthetic board for routing: a ball grid array (BGA), a QFN
//! with an exposed pad, a pin header, a power connector and decoupling
//! capacitors, placed and connected but not routed. It shows the fan-out,
//! bus routing and the autorouter (generated, not a real circuit).
//!
//! The six balls of the BGA's right column run to the six pins on the
//! QFN's left side (a bus `A0`…`A5`), the QFN's right side to the header's
//! first column (`D0`…`D5`, `SCL`, `SDA`), the BGA's left column and two
//! balls of its top row to the header's second column (`IO0`…`IO7`); the
//! inner balls, the exposed pad and some QFN pins are `GND` and `VCC`.

use std::collections::BTreeMap;

use ew_model::document::{Document, DocumentKind};
use ew_model::id::Id;
use ew_model::layer::{Layer, LayerSpec, Side};
use ew_model::outputs::OutputJob;
use ew_model::pcb::{
    BoardShape, Drill, FootprintAttributes, FootprintInstance, FootprintText, FootprintTextKind,
    Graphic, Mounting, Net, Pad, PadKind, PadShape, Pcb, STANDARD_THICKNESS, Stackup,
};
use ew_model::project::{DocumentRef, Project};
use ew_model::rules::{NetClass, Rules};
use ew_model::shape::Geometry;
use ew_model::text::TextStyle;
use ew_model::units::{Angle, Point, Size, um};

use crate::rng::Rng;

/// A pad of the generated parts: SMD on the top side, or through the
/// board.
pub(crate) fn pad(
    id: Id,
    number: &str,
    at: Point,
    size: Size,
    shape: PadShape,
    drill: bool,
) -> Pad {
    Pad {
        id,
        number: number.to_owned(),
        net: None,
        kind: if drill {
            PadKind::ThroughHole
        } else {
            PadKind::Smd
        },
        shape,
        at,
        rotation: Angle::ZERO,
        size,
        drill: drill.then_some(Drill {
            diameter: um(1_000),
            slot_length: None,
            offset: Point::ORIGIN,
        }),
        layers: if drill {
            vec![LayerSpec::AllCopper, LayerSpec::AllMask]
        } else {
            vec![
                LayerSpec::Layer(Layer::TOP_COPPER),
                LayerSpec::Layer(Layer::SolderMask(Side::Top)),
                LayerSpec::Layer(Layer::Paste(Side::Top)),
            ]
        },
        clearance: None,
        mask_margin: None,
        paste_margin: None,
        stack: Vec::new(),
    }
}

/// A footprint around `pads` (centred on the origin) with a courtyard, a
/// silkscreen outline of `body` and the designator above it.
pub(crate) fn part(
    id: Id,
    name: &str,
    designator: &str,
    value: &str,
    at: Point,
    body: Size,
    pads: Vec<Pad>,
) -> FootprintInstance {
    // The outline clears the pads by 0.3 mm (silkscreen never on copper).
    let reach = pads.iter().fold((body.w / 2, body.h / 2), |(w, h), p| {
        (
            w.max(p.at.x.abs() + p.size.w / 2 + um(300)),
            h.max(p.at.y.abs() + p.size.h / 2 + um(300)),
        )
    });
    let (w, h) = reach;
    let through = pads.iter().any(|p| p.drill.is_some());
    FootprintInstance {
        id,
        component: None,
        footprint: name.to_owned(),
        designator: designator.to_owned(),
        value: value.to_owned(),
        at,
        rotation: Angle::ZERO,
        side: Side::Top,
        locked: false,
        pads,
        graphics: vec![
            Graphic {
                layer: Layer::Silkscreen(Side::Top),
                geometry: Geometry::Rect {
                    start: Point::new(-w, -h),
                    end: Point::new(w, h),
                },
                width: um(150),
                filled: false,
            },
            Graphic {
                layer: Layer::Courtyard(Side::Top),
                geometry: Geometry::Rect {
                    start: Point::new(-w - um(250), -h - um(250)),
                    end: Point::new(w + um(250), h + um(250)),
                },
                width: um(50),
                filled: false,
            },
        ],
        texts: vec![FootprintText {
            kind: FootprintTextKind::Designator,
            text: String::new(),
            layer: Layer::Silkscreen(Side::Top),
            at: Point::new(0, h + um(1_200)),
            rotation: Angle::ZERO,
            style: TextStyle::board(),
            visible: true,
        }],
        models: Vec::new(),
        properties: BTreeMap::new(),
        attributes: FootprintAttributes {
            mounting: if through {
                Mounting::ThroughHole
            } else {
                Mounting::Smd
            },
            ..FootprintAttributes::default()
        },
        keepouts: Vec::new(),
        net_ties: Vec::new(),
    }
}

/// The routing demo project.
#[must_use]
#[allow(clippy::too_many_lines, reason = "the whole small board in one piece")]
pub fn generate(seed: u64) -> Project {
    let mut rng = Rng::new(seed);
    let mut id = || Id::from_random_bytes(rng.bytes());
    let mut project = Project::new(id(), "Routing demo");
    "A".clone_into(&mut project.manifest.revision);
    "Synthetic board for fan-out, bus routing and the autorouter (generated, not a real circuit)."
        .clone_into(&mut project.manifest.description);

    let mut pcb = Pcb::new(id(), "Board", Stackup::standard(4, STANDARD_THICKNESS));
    let mut nets: BTreeMap<String, Id> = BTreeMap::new();
    let mut net = |name: &str, pcb: &mut Pcb, make: &mut dyn FnMut() -> Id| -> Id {
        *nets.entry(name.to_owned()).or_insert_with(|| {
            let id = make();
            pcb.nets.insert(Net {
                id,
                name: name.to_owned(),
                class: String::new(),
            });
            id
        })
    };
    let round = PadShape::Circle;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "board coordinates in millimetres stay far below i64"
    )]
    let mm = |v: f64| (v * 1e6).round() as i64;

    // U1: BGA, 6 × 6 balls at 1 mm, rows A–F (top to bottom), columns 1–6.
    let rows = ["A", "B", "C", "D", "E", "F"];
    let mut balls = Vec::new();
    for (r, row) in (0_u8..).zip(rows.iter()) {
        for c in 0..6_u8 {
            let at = Point::new(mm(f64::from(c) - 2.5), mm(f64::from(r) - 2.5));
            let name = format!("{row}{}", c + 1);
            let net_name = match (r, c) {
                (_, 5) => Some(format!("A{r}")),
                (_, 0) => Some(format!("IO{r}")),
                (0, 1) => Some("IO6".to_owned()),
                (0, 2) => Some("IO7".to_owned()),
                (0, 3) | (5, 2 | 4) => Some("GND".to_owned()),
                (0, 4) | (5, 1 | 3) => Some("VCC".to_owned()),
                (_, _) if (r + c) % 2 == 0 => Some("GND".to_owned()),
                _ => Some("VCC".to_owned()),
            };
            let mut ball = pad(
                id(),
                &name,
                at,
                Size::new(um(450), um(450)),
                round.clone(),
                false,
            );
            ball.net = net_name.map(|n| net(&n, &mut pcb, &mut id));
            balls.push(ball);
        }
    }
    pcb.footprints.insert(part(
        id(),
        "BGA-36_6x6_6.0x6.0mm_P1.0mm",
        "U1",
        "MCU",
        Point::new(mm(16.0), mm(22.0)),
        Size::new(mm(7.0), mm(7.0)),
        balls,
    ));

    // U2: QFN-24, 4 × 4 mm, 0.5 mm pitch, pin 1 top left, counter-
    // clockwise; the exposed pad is GND.
    let mut qfn = Vec::new();
    let side_nets: [[&str; 6]; 4] = [
        ["A0", "A1", "A2", "A3", "A4", "A5"],
        ["GND", "SCL", "SDA", "", "VCC", "GND"],
        ["D0", "D1", "D2", "D3", "D4", "D5"],
        ["VCC", "GND", "", "", "", "VCC"],
    ];
    for (side, names) in side_nets.iter().enumerate() {
        for (k, name) in (0_u8..).zip(names.iter()) {
            let t = mm(f64::from(k) * 0.5 - 1.25);
            let (at, size) = match side {
                // Left, top to bottom.
                0 => (Point::new(mm(-1.95), t), Size::new(um(750), um(250))),
                // Bottom, left to right.
                1 => (Point::new(t, mm(1.95)), Size::new(um(250), um(750))),
                // Right, bottom to top.
                2 => (Point::new(mm(1.95), -t), Size::new(um(750), um(250))),
                // Top, right to left.
                _ => (Point::new(-t, mm(-1.95)), Size::new(um(250), um(750))),
            };
            let number = (side * 6 + usize::from(k) + 1).to_string();
            let mut p = pad(
                id(),
                &number,
                at,
                size,
                PadShape::RoundRect { ratio: 250 },
                false,
            );
            if !name.is_empty() {
                p.net = Some(net(name, &mut pcb, &mut id));
            }
            qfn.push(p);
        }
    }
    let mut exposed = pad(
        id(),
        "25",
        Point::ORIGIN,
        Size::new(um(2_600), um(2_600)),
        PadShape::Rect,
        false,
    );
    exposed.net = Some(net("GND", &mut pcb, &mut id));
    qfn.push(exposed);
    pcb.footprints.insert(part(
        id(),
        "QFN-24_4x4mm_P0.5mm_EP2.6x2.6mm",
        "U2",
        "IO expander",
        Point::new(mm(38.0), mm(22.0)),
        Size::new(mm(4.0), mm(4.0)),
        qfn,
    ));

    // J1: 2 × 8 header at 2.54 mm; pins 1–8 on the left, 9–16 on the
    // right, top to bottom.
    let left = ["D0", "D1", "D2", "D3", "D4", "D5", "SCL", "SDA"];
    let mut header = Vec::new();
    for column in 0..2_u8 {
        for row in 0..8_u8 {
            let number = column * 8 + row + 1;
            let at = Point::new(
                mm(f64::from(column) * 2.54 - 1.27),
                mm(f64::from(row) * 2.54 - 8.89),
            );
            let shape = if number == 1 {
                PadShape::Rect
            } else {
                PadShape::Circle
            };
            let mut p = pad(
                id(),
                &number.to_string(),
                at,
                Size::new(um(1_700), um(1_700)),
                shape,
                true,
            );
            let name = if column == 0 {
                left[usize::from(row)].to_owned()
            } else {
                format!("IO{row}")
            };
            p.net = Some(net(&name, &mut pcb, &mut id));
            header.push(p);
        }
    }
    pcb.footprints.insert(part(
        id(),
        "PinHeader_2x08_P2.54mm",
        "J1",
        "Header",
        Point::new(mm(52.0), mm(22.0)),
        Size::new(mm(5.1), mm(20.4)),
        header,
    ));

    // J2: power in.
    let mut power = Vec::new();
    for (k, name) in (0_u8..).zip(["VCC", "GND"].iter()) {
        let shape = if k == 0 {
            PadShape::Rect
        } else {
            PadShape::Circle
        };
        let mut p = pad(
            id(),
            &(k + 1).to_string(),
            Point::new(mm(f64::from(k) * 2.54 - 1.27), 0),
            Size::new(um(1_700), um(1_700)),
            shape,
            true,
        );
        p.net = Some(net(name, &mut pcb, &mut id));
        power.push(p);
    }
    pcb.footprints.insert(part(
        id(),
        "PinHeader_1x02_P2.54mm",
        "J2",
        "Power",
        Point::new(mm(8.0), mm(38.0)),
        Size::new(mm(5.1), mm(2.6)),
        power,
    ));

    // Decoupling capacitors (0603) next to both ICs.
    for (designator, x, y) in [
        ("C1", 16.0, 31.0),
        ("C2", 16.0, 13.0),
        ("C3", 38.0, 29.0),
        ("C4", 38.0, 15.0),
    ] {
        let mut pads = Vec::new();
        for (k, name) in (0_u8..).zip(["VCC", "GND"].iter()) {
            let mut p = pad(
                id(),
                &(k + 1).to_string(),
                Point::new(mm(f64::from(k) * 1.6 - 0.8), 0),
                Size::new(um(900), um(950)),
                PadShape::RoundRect { ratio: 250 },
                false,
            );
            p.net = Some(net(name, &mut pcb, &mut id));
            pads.push(p);
        }
        pcb.footprints.insert(part(
            id(),
            "C_0603_1608Metric",
            designator,
            "100n",
            Point::new(mm(x), mm(y)),
            Size::new(mm(1.6), mm(0.8)),
            pads,
        ));
    }

    pcb.shapes.insert(BoardShape {
        id: id(),
        layer: Layer::Outline,
        geometry: Geometry::Rect {
            start: Point::new(0, 0),
            end: Point::new(mm(60.0), mm(44.0)),
        },
        width: um(100),
        filled: false,
    });

    // Rules for fine-pitch parts: 0.2 mm tracks, 0.15 mm clearance and
    // 0.5 mm vias, so dog-bones fit between the balls of the BGA.
    let mut rules = Rules::new(id(), "Design rules");
    rules.constraints.min_clearance = um(150);
    rules.constraints.min_track_width = um(150);
    rules.constraints.min_via_diameter = um(450);
    rules.constraints.min_via_drill = um(200);
    rules.constraints.min_annular_ring = um(100);
    rules.constraints.min_hole = um(200);
    rules.net_classes = vec![NetClass {
        clearance: um(150),
        track_width: um(200),
        via_diameter: um(500),
        via_drill: um(250),
        ..NetClass::default_class()
    }];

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
    fn the_board_has_its_parts_and_nets() {
        let project = generate(7);
        let pcb = project
            .documents
            .values()
            .find_map(|d| match d {
                Document::Pcb(pcb) => Some(pcb),
                _ => None,
            })
            .unwrap();
        let designators: Vec<&str> = pcb
            .footprints
            .iter()
            .map(|f| f.designator.as_str())
            .collect();
        for d in ["U1", "U2", "J1", "J2", "C1", "C4"] {
            assert!(designators.contains(&d), "{designators:?}");
        }
        assert!(pcb.nets.iter().any(|n| n.name == "A5"));
        assert!(pcb.nets.iter().any(|n| n.name == "IO7"));
        assert!(pcb.tracks.is_empty());
    }
}
