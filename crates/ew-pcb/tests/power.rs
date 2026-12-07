//! The power distribution analysis against resistances worked out by hand:
//! a track, a copper area, a via barrel, a junction in the middle of a
//! track, and loads that are not connected.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    reason = "test helpers; board sizes fit f64"
)]

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::pcb::{
    FilledArea, FootprintInstance, Net, PadRef, Pcb, PowerLoad, PowerNet, STANDARD_THICKNESS,
    Stackup, StackupLayer, Track, Via, Zone, ZoneFill,
};
use ew_model::units::{Point, mm, um};
use ew_pcb::power::{Options, analyse, resistivity};
use serde_json::json;

/// Resistivity at the default 25 °C (Ω·m).
fn rho() -> f64 {
    resistivity(25.0)
}

fn board() -> (Pcb, Id) {
    let mut pcb = Pcb::new(Id::random(), "B", Stackup::standard(2, STANDARD_THICKNESS));
    let net = Id::random();
    pcb.nets.insert(Net {
        id: net,
        name: "+5V".into(),
        class: String::new(),
    });
    (pcb, net)
}

/// A part with one SMD pad of the net.
fn pad(pcb: &mut Pcb, net: Id, designator: &str, at: Point, size: (i64, i64), layer: &str) {
    let fp: FootprintInstance = serde_json::from_value(json!({
        "id": Id::random(),
        "footprint": "Pad",
        "designator": designator,
        "at": [at.x, at.y],
        "pads": [{ "id": Id::random(), "number": "1", "net": net, "shape": "rect",
                   "at": [0, 0], "size": [size.0, size.1], "layers": [layer] }]
    }))
    .unwrap();
    pcb.footprints.insert(fp);
}

fn track(pcb: &mut Pcb, net: Id, layer: CopperLayer, width: i64, a: Point, b: Point) {
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer,
        net: Some(net),
        width,
        start: a,
        end: b,
        mid: None,
        locked: false,
    });
}

fn load(designator: &str, current: f64) -> PowerLoad {
    PowerLoad {
        pad: PadRef {
            designator: designator.into(),
            pad: "1".into(),
        },
        current,
    }
}

fn setup(loads: Vec<PowerLoad>) -> PowerNet {
    PowerNet {
        net: "+5V".into(),
        source: PadRef {
            designator: "J1".into(),
            pad: "1".into(),
        },
        voltage: 5.0,
        loads,
    }
}

fn close(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance * expected.abs(),
        "{value} is not within {tolerance} of {expected}"
    );
}

#[test]
fn a_track_drops_by_its_resistance() {
    let (mut pcb, net) = board();
    pad(
        &mut pcb,
        net,
        "J1",
        Point::mm(0, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U1",
        Point::mm(100, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        mm(1),
        Point::mm(0, 0),
        Point::mm(100, 0),
    );
    let report = analyse(&pcb, &setup(vec![load("U1", 1.0)]), &Options::default()).unwrap();
    // R = ρ·L / (w·t) = ρ · 0.1 m / (1 mm · 35 µm).
    let r = rho() * 0.1 / (1e-3 * 35e-6);
    close(report.loads[0].drop.unwrap(), r, 1e-6);
    close(report.loads[0].voltage.unwrap(), 5.0 - r, 1e-9);
    close(report.loss, r, 1e-6);
    close(report.tracks[0].current, 1.0, 1e-6);
    assert!(report.converged);
    // A 1 mm track of 35 µm copper carries about 2 A at 10 K (IPC-2152).
    assert!(report.tracks[0].limit > 1.8 && report.tracks[0].limit < 2.2);
}

#[test]
fn a_copper_area_drops_by_its_squares() {
    let (mut pcb, net) = board();
    // 20 × 10 mm of copper, fed along one short side and loaded along the
    // other: 18 mm between the pads are 1.8 squares.
    pad(
        &mut pcb,
        net,
        "J1",
        Point::new(um(500), mm(5)),
        (mm(1), mm(10)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U1",
        Point::new(mm(19) + um(500), mm(5)),
        (mm(1), mm(10)),
        "cu.top",
    );
    pcb.zones.insert(Zone {
        id: Id::random(),
        name: String::new(),
        net: Some(net),
        layers: vec![CopperLayer::Top],
        outline: vec![
            Point::mm(0, 0),
            Point::mm(20, 0),
            Point::mm(20, 10),
            Point::mm(0, 10),
        ],
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: vec![FilledArea {
            layer: CopperLayer::Top,
            points: vec![
                Point::mm(0, 0),
                Point::mm(20, 0),
                Point::mm(20, 10),
                Point::mm(0, 10),
            ],
            holes: Vec::new(),
        }],
        teardrop: false,
        flex: None,
    });
    let options = Options {
        cell: Some(100_000.0),
        ..Options::default()
    };
    let report = analyse(&pcb, &setup(vec![load("U1", 10.0)]), &options).unwrap();
    let r = rho() / 35e-6 * 1.8;
    close(report.loads[0].drop.unwrap(), 10.0 * r, 0.03);
    assert!(report.converged);
    // 10 A over 10 mm: 1 A/mm.
    let spot = &report.spots[0];
    close(spot.density, 1.0, 0.05);
    assert_eq!(report.layers.len(), 1);
    assert_eq!(report.layers[0].columns, 200);
}

#[test]
fn a_via_joins_the_layers_with_its_barrel() {
    let (mut pcb, net) = board();
    pad(
        &mut pcb,
        net,
        "J1",
        Point::mm(0, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U1",
        Point::mm(20, 0),
        (mm(1), mm(1)),
        "cu.bottom",
    );
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        mm(1),
        Point::mm(0, 0),
        Point::mm(10, 0),
    );
    track(
        &mut pcb,
        net,
        CopperLayer::Bottom,
        mm(1),
        Point::mm(10, 0),
        Point::mm(20, 0),
    );
    pcb.vias.insert(Via {
        id: Id::random(),
        at: Point::mm(10, 0),
        diameter: um(600),
        drill: um(300),
        net: Some(net),
        from: CopperLayer::Top,
        to: CopperLayer::Bottom,
        micro: false,
        fill: None,
        locked: false,
    });
    let report = analyse(&pcb, &setup(vec![load("U1", 1.0)]), &Options::default()).unwrap();
    // The height between the middles of the two copper layers.
    let mut z = 0.0;
    let mut middles = Vec::new();
    for layer in &pcb.stackup.layers {
        let t = layer.thickness() as f64 * 1e-9;
        if matches!(layer, StackupLayer::Copper { .. }) {
            middles.push(z + t / 2.0);
        }
        z += t;
    }
    let height = middles[1] - middles[0];
    let barrel = rho() * height / (std::f64::consts::PI * (300e-6 - 25e-6) * 25e-6);
    let tracks = 2.0 * rho() * 0.01 / (1e-3 * 35e-6);
    close(report.loads[0].drop.unwrap(), tracks + barrel, 1e-6);
    close(report.vias[0].current, 1.0, 1e-6);
    // A 0.3 mm via with 25 µm plating carries a few amperes.
    assert!(report.vias[0].limit > 1.0 && report.vias[0].limit < 5.0);
}

#[test]
fn a_track_ending_on_another_splits_it() {
    let (mut pcb, net) = board();
    pad(
        &mut pcb,
        net,
        "J1",
        Point::mm(0, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U1",
        Point::mm(40, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U2",
        Point::mm(20, 20),
        (mm(1), mm(1)),
        "cu.top",
    );
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        mm(1),
        Point::mm(0, 0),
        Point::mm(40, 0),
    );
    // The branch ends on the middle of the first track.
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        mm(1),
        Point::mm(20, 0),
        Point::mm(20, 20),
    );
    let report = analyse(
        &pcb,
        &setup(vec![load("U1", 0.0), load("U2", 1.0)]),
        &Options::default(),
    )
    .unwrap();
    let r = rho() * 0.02 / (1e-3 * 35e-6);
    // U2 draws through 20 mm of the main track and the 20 mm branch; U1
    // draws nothing and sees the drop at the junction.
    close(report.loads[1].drop.unwrap(), 2.0 * r, 1e-6);
    close(report.loads[0].drop.unwrap(), r, 1e-6);
    close(report.max_drop, 2.0 * r, 1e-6);
}

#[test]
fn loads_without_copper_are_reported() {
    let (mut pcb, net) = board();
    pad(
        &mut pcb,
        net,
        "J1",
        Point::mm(0, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U1",
        Point::mm(10, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    pad(
        &mut pcb,
        net,
        "U2",
        Point::mm(30, 0),
        (mm(1), mm(1)),
        "cu.top",
    );
    track(
        &mut pcb,
        net,
        CopperLayer::Top,
        mm(1),
        Point::mm(0, 0),
        Point::mm(10, 0),
    );
    let mut negative = setup(vec![load("U1", 1.0), load("U2", 1.0), load("U9", 1.0)]);
    negative.voltage = -12.0;
    let report = analyse(&pcb, &negative, &Options::default()).unwrap();
    let r = rho() * 0.01 / (1e-3 * 35e-6);
    // A negative supply: the load is less negative than the source.
    close(report.loads[0].voltage.unwrap(), -12.0 + r, 1e-9);
    assert_eq!(report.loads[1].drop, None);
    assert_eq!(report.loads[2].drop, None);
    assert_eq!(report.missing[0].designator, "U9");
    close(report.current, 1.0, 1e-9);

    // An unknown net or source pad.
    let mut wrong = setup(Vec::new());
    wrong.source.designator = "J7".into();
    assert!(analyse(&pcb, &wrong, &Options::default()).is_err());
    wrong.net = "VCC".into();
    assert!(analyse(&pcb, &wrong, &Options::default()).is_err());
}
