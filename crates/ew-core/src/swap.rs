//! Pin and gate swapping on the board, with the schematic following in the
//! same undo step (back-annotation).
//!
//! - **Gate swap**: two equal units of a part (the two op amps of an LM358)
//!   change places. In the schematic the two placed units swap their unit
//!   numbers; on the board the pads of the one unit get the nets of the
//!   other.
//! - **Pin swap**: two pins of a part change their nets. In the schematic
//!   the labels, power ports and no-connect flags at the two pin ends change
//!   places (turned with the pins); pins with a wire at their end are not
//!   swapped, because moving a wire end would change more than the two
//!   nets. On the board the two pads swap their nets.

use std::collections::BTreeMap;

use ew_model::document::Document;
use ew_model::id::Id;
use ew_model::library::{Pin, SymbolDef};
use ew_model::pcb::FootprintInstance;
use ew_model::project::Project;
use ew_model::schematic::PlacedSymbol;
use ew_model::units::{Angle, Point};
use ew_schematic::connectivity::{symbol_def, unit_letters};
use ew_schematic::geometry::{pin_direction, pin_point};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::change::Request;
use crate::design::{Outcome, Stage, board_doc, labels, placed, symbols_of};
use crate::error::EngineError;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PartParams {
    #[serde(default)]
    board: Option<String>,
    /// The part, by designator …
    #[serde(default)]
    designator: Option<String>,
    /// … or by the id of its footprint on the board.
    #[serde(default)]
    footprint: Option<Id>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SwapGatesParams {
    #[serde(default)]
    board: Option<String>,
    #[serde(default)]
    designator: Option<String>,
    #[serde(default)]
    footprint: Option<Id>,
    /// The two unit numbers (1 = A).
    units: [u16; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SwapPinsParams {
    #[serde(default)]
    board: Option<String>,
    #[serde(default)]
    designator: Option<String>,
    #[serde(default)]
    footprint: Option<Id>,
    /// The two pin (pad) numbers …
    #[serde(default)]
    pins: Option<[String; 2]>,
    /// … or the two pads by their place in the footprint (the editor's
    /// selection).
    #[serde(default)]
    pad_indexes: Option<[usize; 2]>,
}

/// A placed unit of the part: sheet, placed symbol and its definition.
struct Unit<'a> {
    sheet: Id,
    symbol: &'a PlacedSymbol,
    def: &'a SymbolDef,
}

fn units_of<'a>(project: &'a Project, designator: &str) -> Vec<Unit<'a>> {
    symbols_of(project, designator)
        .into_iter()
        .filter_map(|(sheet, id)| {
            let symbol = placed(project, sheet, id)?;
            let def = symbol_def(project, &symbol.symbol)?;
            Some(Unit { sheet, symbol, def })
        })
        .collect()
}

/// The pins of a unit, without the pins every unit shares (power pins).
fn unit_pins(def: &SymbolDef, unit: u16, alternate: bool) -> Vec<&Pin> {
    def.body(unit, alternate)
        .map(|body| body.pins.iter().collect())
        .unwrap_or_default()
}

/// The pin names of a unit, in order: units with the same names are equal.
fn signature(def: &SymbolDef, unit: u16) -> Vec<String> {
    unit_pins(def, unit, false)
        .iter()
        .map(|pin| pin.name.clone())
        .collect()
}

/// The designator of the part: given, or that of the footprint.
fn designator_of(
    project: &Project,
    board: Option<&str>,
    designator: Option<&String>,
    footprint: Option<Id>,
) -> Result<String, EngineError> {
    if let Some(designator) = designator {
        return Ok(designator.clone());
    }
    let id =
        footprint.ok_or_else(|| EngineError::invalid_params("give a designator or a footprint"))?;
    let (_, pcb) = board_doc(project, board)?;
    pcb.footprints
        .get(id)
        .map(|fp| fp.designator.clone())
        .ok_or_else(|| EngineError::not_found(format!("no footprint {id}")))
}

/// Which units of a part can swap: the pairs with equal pins.
pub(crate) fn gates(project: &Project, params: &PartParams) -> Result<Outcome, EngineError> {
    let designator = designator_of(
        project,
        params.board.as_deref(),
        params.designator.as_ref(),
        params.footprint,
    )?;
    let units = units_of(project, &designator);
    let def = units
        .first()
        .map(|u| u.def)
        .ok_or_else(|| EngineError::not_found(format!("no part {designator} in the schematic")))?;
    let count = u16::try_from(def.units.len()).unwrap_or(u16::MAX);
    let placed_units: Vec<u16> = units.iter().map(|u| u.symbol.unit).collect();
    let mut pairs = Vec::new();
    for a in 1..=count {
        for b in a + 1..=count {
            if placed_units.contains(&a)
                && placed_units.contains(&b)
                && signature(def, a) == signature(def, b)
                && !signature(def, a).is_empty()
            {
                pairs.push(json!({
                    "units": [a, b],
                    "names": [unit_letters(a), unit_letters(b)],
                }));
            }
        }
    }
    Ok(Outcome::Read(json!({
        "designator": designator,
        "units": count,
        "swappable": pairs,
    })))
}

/// The pads of a footprint with new nets: `swap` maps a pad number to the
/// pad number whose net it takes.
fn pads_with_swapped_nets(
    fp: &FootprintInstance,
    swap: &BTreeMap<String, String>,
) -> Option<Value> {
    let net_of: BTreeMap<&str, Option<Id>> = fp
        .pads
        .iter()
        .map(|pad| (pad.number.as_str(), pad.net))
        .collect();
    let mut changed = false;
    let pads: Vec<_> = fp
        .pads
        .iter()
        .map(|pad| {
            let mut pad = pad.clone();
            if let Some(from) = swap.get(&pad.number)
                && let Some(net) = net_of.get(from.as_str())
            {
                changed |= pad.net != *net;
                pad.net = *net;
            }
            pad
        })
        .collect();
    changed.then(|| json!(pads))
}

/// What the board update would still change for the swapped part once the
/// schematic changed: its link, its pads, and the names of its nets (an
/// unnamed net is named after a pin and its unit letter). Applied to the
/// stage, so the update afterwards finds nothing.
fn follow_up(stage: &mut Stage, doc: Id, designator: &str) -> Result<(), EngineError> {
    use ew_pcb::sync::Change;
    let Some(Document::Pcb(pcb)) = stage.project.document(doc) else {
        return Ok(());
    };
    let nets: std::collections::BTreeSet<String> = pcb
        .footprints
        .iter()
        .filter(|fp| fp.designator == designator)
        .flat_map(|fp| fp.pads.iter().filter_map(|pad| pad.net))
        .filter_map(|id| pcb.nets.get(id).map(|net| net.name.clone()))
        .collect();
    let connectivity = ew_schematic::analyze(&stage.project);
    let diff = ew_pcb::sync::diff(&stage.project, &connectivity, pcb);
    let selected: Vec<usize> = diff
        .changes
        .iter()
        .enumerate()
        .filter(|(_, change)| match change {
            Change::Link { designator: d, .. } | Change::SetPadNet { designator: d, .. } => {
                d == designator
            }
            Change::RenameNet { from, .. } => nets.contains(from),
            _ => false,
        })
        .map(|(index, _)| index)
        .collect();
    if selected.is_empty() {
        return Ok(());
    }
    let edit = ew_pcb::sync::apply(&stage.project, &connectivity, doc, pcb, &diff, &selected);
    stage.push_edit(&edit)
}

/// Swaps two equal units of a part on the schematic and the board.
pub(crate) fn swap_gates(
    project: &Project,
    params: &SwapGatesParams,
) -> Result<Outcome, EngineError> {
    let designator = designator_of(
        project,
        params.board.as_deref(),
        params.designator.as_ref(),
        params.footprint,
    )?;
    let designator = &designator;
    let [a, b] = params.units;
    if a == b {
        return Err(EngineError::invalid_params("give two different units"));
    }
    let (doc, pcb) = board_doc(project, params.board.as_deref())?;
    let fp = pcb
        .footprints
        .iter()
        .find(|fp| fp.designator == *designator)
        .ok_or_else(|| EngineError::not_found(format!("no {designator} on the board")))?;
    let units = units_of(project, designator);
    let def = units
        .first()
        .map(|u| u.def)
        .ok_or_else(|| EngineError::not_found(format!("no part {designator}")))?;
    if signature(def, a) != signature(def, b) || signature(def, a).is_empty() {
        return Err(EngineError::invalid_params(format!(
            "units {} and {} of {} are not equal",
            unit_letters(a),
            unit_letters(b),
            designator
        )));
    }
    let mut stage = Stage::new(project);
    let mut requests = Vec::new();
    let mut found = (false, false);
    for unit in &units {
        let to = if unit.symbol.unit == a {
            found.0 = true;
            b
        } else if unit.symbol.unit == b {
            found.1 = true;
            a
        } else {
            continue;
        };
        let mut fields = serde_json::Map::new();
        fields.insert("unit".into(), json!(to));
        requests.push(Request::Patch {
            doc: unit.sheet,
            id: unit.symbol.id,
            fields,
        });
    }
    if found != (true, true) {
        return Err(EngineError::invalid_params(format!(
            "both units of {designator} must be placed in the schematic"
        )));
    }
    // The pad of pin i of unit A takes the net of pin i of unit B.
    let mut swap = BTreeMap::new();
    for (pa, pb) in unit_pins(def, a, false)
        .iter()
        .zip(unit_pins(def, b, false).iter())
    {
        swap.insert(pa.number.clone(), pb.number.clone());
        swap.insert(pb.number.clone(), pa.number.clone());
    }
    if let Some(pads) = pads_with_swapped_nets(fp, &swap) {
        let mut fields = serde_json::Map::new();
        fields.insert("pads".into(), pads);
        requests.push(Request::Patch {
            doc,
            id: fp.id,
            fields,
        });
    }
    stage.push(requests)?;
    follow_up(&mut stage, doc, designator)?;
    Ok(stage.commit(
        labels::SWAP_GATES,
        json!({
            "designator": designator,
            "units": [unit_letters(a), unit_letters(b)],
        }),
    ))
}

/// What sits at a pin end in the schematic.
struct AtPin {
    sheet: Id,
    point: Point,
    direction: Point,
    labels: Vec<Id>,
    ports: Vec<Id>,
    flags: Vec<Id>,
    wires: usize,
}

fn at_pin(project: &Project, units: &[Unit<'_>], number: &str) -> Result<AtPin, EngineError> {
    for unit in units {
        let Some(pin) = unit_pins(unit.def, unit.symbol.unit, unit.symbol.alternate)
            .into_iter()
            .find(|pin| pin.number == number)
        else {
            continue;
        };
        let point = pin_point(unit.symbol, pin);
        let Some(Document::Schematic(sheet)) = project.document(unit.sheet) else {
            continue;
        };
        return Ok(AtPin {
            sheet: unit.sheet,
            point,
            direction: pin_direction(unit.symbol, pin),
            labels: sheet
                .labels
                .iter()
                .filter(|l| l.at == point)
                .map(|l| l.id)
                .collect(),
            ports: sheet
                .power_ports
                .iter()
                .filter(|p| p.at == point)
                .map(|p| p.id)
                .collect(),
            flags: sheet
                .no_connects
                .iter()
                .filter(|n| n.at == point)
                .map(|n| n.id)
                .collect(),
            wires: sheet
                .wires
                .iter()
                .filter(|w| w.start == point || w.end == point)
                .count(),
        });
    }
    Err(EngineError::not_found(format!(
        "pin {number} is not in the schematic"
    )))
}

/// The angle that turns direction `from` into direction `to` (both steps
/// of 90°).
fn turn(from: Point, to: Point) -> Angle {
    let step = |p: Point| -> i64 {
        match (p.x.signum(), p.y.signum()) {
            (1, _) => 0,
            (_, 1) => 90,
            (-1, _) => 180,
            _ => 270,
        }
    };
    Angle::from_degrees((step(to) - step(from)).rem_euclid(360))
}

fn moved(
    project: &Project,
    from: &AtPin,
    to: &AtPin,
    requests: &mut Vec<Request>,
) -> Result<(), EngineError> {
    let Some(Document::Schematic(sheet)) = project.document(from.sheet) else {
        return Err(EngineError::internal("the sheet is missing"));
    };
    let angle = turn(from.direction, to.direction);
    let rotated = |r: Angle| {
        Angle::from_millidegrees(
            (i64::from(r.millidegrees()) + i64::from(angle.millidegrees())).rem_euclid(360_000),
        )
    };
    let patch = |id: Id, rotation: Option<Angle>, requests: &mut Vec<Request>| {
        let mut fields = serde_json::Map::new();
        fields.insert("at".into(), json!(to.point));
        if let Some(rotation) = rotation {
            fields.insert("rotation".into(), json!(rotation));
        }
        // Units of one part may lie on different sheets: then the item
        // moves to the other sheet.
        if from.sheet == to.sheet {
            requests.push(Request::Patch {
                doc: from.sheet,
                id,
                fields,
            });
        }
    };
    if from.sheet != to.sheet {
        return Err(EngineError::invalid_params(
            "the two pins are on different sheets; swap pins of units on one sheet",
        ));
    }
    for id in &from.labels {
        let rotation = sheet.labels.get(*id).map(|l| rotated(l.rotation));
        patch(*id, rotation, requests);
    }
    for id in &from.ports {
        let rotation = sheet.power_ports.get(*id).map(|p| rotated(p.rotation));
        patch(*id, rotation, requests);
    }
    for id in &from.flags {
        patch(*id, None, requests);
    }
    Ok(())
}

/// Swaps the nets of two pins of a part on the schematic and the board.
pub(crate) fn swap_pins(
    project: &Project,
    params: &SwapPinsParams,
) -> Result<Outcome, EngineError> {
    let designator = designator_of(
        project,
        params.board.as_deref(),
        params.designator.as_ref(),
        params.footprint,
    )?;
    let designator = &designator;
    let (doc, pcb) = board_doc(project, params.board.as_deref())?;
    let fp = pcb
        .footprints
        .iter()
        .find(|fp| fp.designator == *designator)
        .ok_or_else(|| EngineError::not_found(format!("no {designator} on the board")))?;
    let [a, b] = match (&params.pins, params.pad_indexes) {
        (Some(pins), _) => pins.clone(),
        (None, Some([i, j])) => {
            let number = |index: usize| {
                fp.pads
                    .get(index)
                    .map(|pad| pad.number.clone())
                    .ok_or_else(|| {
                        EngineError::invalid_params(format!("{designator} has no pad {index}"))
                    })
            };
            [number(i)?, number(j)?]
        }
        (None, None) => return Err(EngineError::invalid_params("give two pins")),
    };
    let (a, b) = (&a, &b);
    if a == b {
        return Err(EngineError::invalid_params("give two different pins"));
    }
    let units = units_of(project, designator);
    let at_a = at_pin(project, &units, a)?;
    let at_b = at_pin(project, &units, b)?;
    for (number, at) in [(a, &at_a), (b, &at_b)] {
        if at.wires > 0 {
            return Err(EngineError::invalid_params(format!(
                "pin {number} of {designator} has a wire at its end; give it a net label instead of the wire to swap it"
            )));
        }
    }
    let mut requests = Vec::new();
    moved(project, &at_a, &at_b, &mut requests)?;
    moved(project, &at_b, &at_a, &mut requests)?;
    let swap = BTreeMap::from([(a.clone(), b.clone()), (b.clone(), a.clone())]);
    if let Some(pads) = pads_with_swapped_nets(fp, &swap) {
        let mut fields = serde_json::Map::new();
        fields.insert("pads".into(), pads);
        requests.push(Request::Patch {
            doc,
            id: fp.id,
            fields,
        });
    }
    if requests.is_empty() {
        return Err(EngineError::invalid_params(format!(
            "pins {a} and {b} of {designator} have nothing to swap"
        )));
    }
    let mut stage = Stage::new(project);
    stage.push(requests)?;
    follow_up(&mut stage, doc, designator)?;
    Ok(stage.commit(
        labels::SWAP_PINS,
        json!({ "designator": designator, "pins": [a, b] }),
    ))
}
