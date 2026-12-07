//! The design rules check.
//!
//! [`check`] runs every check over a board; with a region it only checks
//! the items in that region (online DRC after an edit), and [`merge`]
//! combines the result with the previous report.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Side};
use ew_model::pcb::{PadKind, Pcb, ViaType, net_tie_group};
use ew_model::rules::{ErcSeverity, Rules};
use ew_model::units::Point;
use rayon::prelude::*;
use serde::Serialize;

use crate::connectivity::{self, Airwire, Connectivity};
use crate::geom::{BBox, Core, Shape, V};
use crate::items::{Board, CopperItem, ItemRef};
use crate::rules::{Limit, Props, RuleError, RuleSet, ZoneTest};

mod dfm;

/// An object a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    /// The board object (a pad's footprint).
    pub id: Id,
    /// The pad index, for pads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad: Option<usize>,
}

impl Target {
    const fn of(item: ItemRef) -> Self {
        match item {
            ItemRef::Pad { footprint, index } => Self {
                id: footprint,
                pad: Some(index),
            },
            _ => Self {
                id: item.object(),
                pad: None,
            },
        }
    }

    /// A whole object.
    #[must_use]
    pub const fn object(id: Id) -> Self {
        Self { id, pad: None }
    }

    fn key(self) -> String {
        match self.pad {
            Some(pad) => format!("{}#{pad}", self.id),
            None => self.id.to_string(),
        }
    }
}

/// One finding of the design rules check.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Check code, for example `clearance`.
    pub code: String,
    /// Severity.
    pub severity: ErcSeverity,
    /// English description.
    pub message: String,
    /// Values for translated messages.
    pub args: BTreeMap<String, String>,
    /// Where to look.
    pub at: Point,
    /// The copper layer, if the finding is on one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// Where to look in the 3D view (mm, board coordinates, z from the
    /// bottom of the board), for findings of the enclosure check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
    /// The objects concerned.
    pub targets: Vec<Target>,
    /// A stable key (for accepting a finding).
    pub key: String,
    /// Accepted by the user: kept, but not counted.
    pub excluded: bool,
}

/// At most this many findings of one code are listed in a report; the
/// others are counted (a board with a million clearance errors would need
/// gigabytes for the list, and nobody reads it).
pub const LISTED_PER_CODE: usize = 10_000;

/// Findings of one code that are counted but not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hidden {
    /// Check code.
    pub code: String,
    /// Severity.
    pub severity: ErcSeverity,
    /// How many are not listed.
    pub count: usize,
    /// Where they are and a hash of their keys, so that a check of a region
    /// can replace those it finds again (not sent: 24 bytes each instead of
    /// a whole finding).
    #[serde(skip)]
    pub at: Vec<(Point, u64)>,
}

/// The hash of a finding key (FNV-1a).
fn key_hash(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Counts of a report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    /// Errors.
    pub errors: usize,
    /// Warnings.
    pub warnings: usize,
    /// Accepted findings.
    pub excluded: usize,
    /// Unrouted connections.
    pub unrouted: usize,
}

/// The result of a check.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Findings, ordered by severity and code.
    pub findings: Vec<Finding>,
    /// Counts.
    pub counts: Counts,
    /// Unrouted connections (the ratsnest).
    pub airwires: Vec<Airwire>,
    /// Syntax errors in custom rules.
    pub rule_errors: Vec<RuleError>,
    /// Findings counted but not listed (more than [`LISTED_PER_CODE`] of one
    /// code).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Hidden>,
}

/// Codes of checks that look at items in one place; the others look at the
/// whole board and always run in full.
pub const LOCAL_CODES: &[&str] = &[
    "short",
    "clearance",
    "creepage",
    "track-width",
    "track-current",
    "via-diameter",
    "via-drill",
    "annular-ring",
    "via-type",
    "via-in-pad",
    "via-layers",
    "impedance",
    "pair-gap",
    "hole-size",
    "hole-to-hole",
    "copper-to-edge",
    "outside-board",
    "keepout",
    "flex-layer",
    "flex-hole",
    "flex-part",
    "flex-corner",
    "acid-trap",
    "copper-sliver",
    "mask-web",
    "drill-aspect",
    "silk-text",
    "flex-transition",
    "courtyard-overlap",
    "silk-over-pad",
    "silk-width",
    "dangling-track",
    "dangling-via",
];

/// Options of a check.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Only check items in this area (online DRC).
    pub region: Option<BBox>,
    /// Findings from other sources (schematic parity) to include.
    pub extra: Vec<Finding>,
}

/// Formats nanometres as millimetres.
#[must_use]
pub fn mm(value: f64) -> String {
    let text = format!("{:.3}", value / 1e6);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} mm")
}

/// The name and net class of a net.
pub(crate) struct NetInfo {
    pub(crate) name: String,
    pub(crate) class: String,
}

/// The name and class of every net of a board.
pub(crate) fn net_table(pcb: &Pcb, set: &RuleSet) -> HashMap<Id, NetInfo> {
    pcb.nets
        .iter()
        .map(|net| {
            (
                net.id,
                NetInfo {
                    name: net.name.clone(),
                    class: set.class_name(&net.name, &net.class),
                },
            )
        })
        .collect()
}

/// The rule properties of a copper item on a layer.
pub(crate) fn item_props<'a>(
    board: &'a Board<'a>,
    net: &'a NetInfo,
    item: &'a CopperItem,
    layer: Option<CopperLayer>,
) -> Props<'a> {
    let mut props = Props {
        kind: item.item.kind(),
        net: &net.name,
        netclass: &net.class,
        layer,
        at: item.shape.anchor(),
        shape: Some(&item.shape),
        ..Props::default()
    };
    match item.item {
        ItemRef::Pad { footprint, index } => {
            if let Some(fp) = board.footprint(footprint) {
                props.designator = &fp.designator;
                props.footprint = &fp.footprint;
                props.side = fp.side.as_str();
                if let Some(pad) = fp.pads.get(index) {
                    props.pad = &pad.number;
                    props.diameter = Some(pad.size.w.min(pad.size.h) as f64);
                    props.drill = pad.drill.map(|d| d.diameter as f64);
                }
            }
        }
        ItemRef::Track { id } => {
            props.width = board.pcb.tracks.get(id).map(|t| t.width as f64);
        }
        ItemRef::Via { id } => {
            if let Some(via) = board.pcb.vias.get(id) {
                props.diameter = Some(via.diameter as f64);
                props.drill = Some(via.drill as f64);
                props.via_type = via.via_type().as_str();
            }
        }
        ItemRef::Zone { .. } | ItemRef::Shape { .. } => {}
    }
    props
}

pub(crate) struct Zones<'a> {
    pcb: &'a Pcb,
    shapes: HashMap<String, Vec<Shape>>,
    /// Courtyards by designator.
    courtyards: HashMap<String, Vec<Shape>>,
}

impl<'a> Zones<'a> {
    pub(crate) fn new(pcb: &'a Pcb, board: &Board<'_>) -> Self {
        let mut courtyards: HashMap<String, Vec<Shape>> = HashMap::new();
        for courtyard in &board.courtyards {
            if let Some(fp) = pcb.footprints.get(courtyard.footprint) {
                courtyards
                    .entry(fp.designator.clone())
                    .or_default()
                    .extend(courtyard.shapes.iter().cloned());
            }
        }
        let mut shapes: HashMap<String, Vec<Shape>> = HashMap::new();
        for zone in pcb
            .zones
            .iter()
            .filter(|z| !z.name.is_empty() && z.outline.len() >= 3)
        {
            shapes
                .entry(zone.name.clone())
                .or_default()
                .push(Shape::polygon(
                    zone.outline.iter().map(|p| V::of(*p)).collect(),
                    Vec::new(),
                    0.0,
                ));
        }
        for room in pcb.rooms.iter().filter(|r| r.outline.len() >= 3) {
            shapes
                .entry(format!("{}{}", crate::rules::ROOM_PREFIX, room.name))
                .or_default()
                .push(Shape::polygon(
                    room.outline.iter().map(|p| V::of(*p)).collect(),
                    Vec::new(),
                    0.0,
                ));
        }
        Self {
            pcb,
            shapes,
            courtyards,
        }
    }
}

impl ZoneTest for Zones<'_> {
    fn inside(&self, name: &str, p: V) -> bool {
        let _ = self.pcb;
        self.shapes
            .get(name)
            .is_some_and(|shapes| shapes.iter().any(|s| s.contains(p)))
    }

    fn courtyard(&self, designator: &str, item: &Props<'_>) -> bool {
        self.courtyards.get(designator).is_some_and(|shapes| {
            shapes.iter().any(|s| match item.shape {
                Some(shape) => s.touches(shape),
                None => s.contains(item.at),
            })
        })
    }
}

struct Context<'a> {
    board: Board<'a>,
    rules: RuleSet,
    nets: HashMap<Id, NetInfo>,
    zones: Zones<'a>,
    settings: &'a ew_model::rules::DrcSettings,
    exclusions: HashSet<&'a str>,
    findings: HashMap<String, Finding>,
    /// Findings kept per code, and those only counted beyond the limit.
    per_code: HashMap<String, usize>,
    hidden: BTreeMap<String, Hidden>,
    no_net: NetInfo,
}

#[derive(Default)]
struct Detail {
    args: Vec<(&'static str, String)>,
    layer: Option<CopperLayer>,
}

impl Context<'_> {
    fn net(&self, net: Option<Id>) -> &NetInfo {
        net.and_then(|id| self.nets.get(&id))
            .unwrap_or(&self.no_net)
    }

    fn props<'s>(&'s self, item: &'s CopperItem, layer: Option<CopperLayer>) -> Props<'s> {
        item_props(&self.board, self.net(item.net), item, layer)
    }

    fn describe(&self, item: ItemRef) -> String {
        match item {
            ItemRef::Pad { footprint, index } => self.board.footprint(footprint).map_or_else(
                || "pad".to_owned(),
                |fp| {
                    let number = fp.pads.get(index).map_or("?", |p| p.number.as_str());
                    format!("pad {}-{number}", fp.designator)
                },
            ),
            ItemRef::Track { .. } => "track".to_owned(),
            ItemRef::Via { .. } => "via".to_owned(),
            ItemRef::Zone { id, .. } => {
                let name = self
                    .board
                    .pcb
                    .zones
                    .get(id)
                    .map(|z| z.name.as_str())
                    .unwrap_or_default();
                if name.is_empty() {
                    "zone".to_owned()
                } else {
                    format!("zone {name}")
                }
            }
            ItemRef::Shape { .. } => "copper shape".to_owned(),
        }
    }

    fn label(&self, index: usize) -> String {
        let item = &self.board.copper[index];
        let net = &self.net(item.net).name;
        let what = self.describe(item.item);
        if net.is_empty() {
            what
        } else {
            format!("{what} ({net})")
        }
    }

    fn report(&mut self, code: &str, message: String, at: V, targets: Vec<Target>, detail: Detail) {
        let severity = self.settings.severity(code);
        if severity == ErcSeverity::Ignore {
            return;
        }
        let mut sorted = targets.clone();
        sorted.sort();
        let mut key = format!("{code}:");
        for (i, target) in sorted.iter().enumerate() {
            if i > 0 {
                key.push('/');
            }
            key.push_str(&target.key());
        }
        if let Some(layer) = detail.layer {
            let _ = write!(key, ":{layer}");
        }
        let excluded = self.exclusions.contains(key.as_str());
        // Beyond the limit a finding is only counted (accepted ones are
        // always kept, so they can be taken back).
        if !excluded && !self.findings.contains_key(&key) {
            let kept = self.per_code.entry(code.to_owned()).or_insert(0);
            if *kept >= LISTED_PER_CODE {
                let hidden = self.hidden.entry(code.to_owned()).or_insert(Hidden {
                    code: code.to_owned(),
                    severity,
                    count: 0,
                    at: Vec::new(),
                });
                hidden.count += 1;
                hidden.at.push((at.point(), key_hash(&key)));
                return;
            }
            *kept += 1;
        }
        let finding = Finding {
            code: code.to_owned(),
            severity,
            message,
            args: detail
                .args
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
            at: at.point(),
            layer: detail.layer.map(|l| l.to_string()),
            point: None,
            targets,
            key: key.clone(),
            excluded,
        };
        self.findings.entry(key).or_insert(finding);
    }

    fn first_layer(&self, bits: u64) -> Option<CopperLayer> {
        self.board.layers_of(bits).next()
    }
}

/// Measurements this much below a limit still pass (500 nm), so that
/// rounding in generated geometry (zone fills) never shows up as a
/// violation.
pub const EPSILON: f64 = 500.0;

type Region<'r> = dyn Fn(BBox) -> bool + Sync + 'r;

fn meeting_point(a: BBox, b: BBox) -> V {
    let min = V::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let max = V::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y));
    if min.x <= max.x && min.y <= max.y {
        BBox { min, max }.center()
    } else {
        a.center().add(b.center()).scale(0.5)
    }
}

/// Runs the design rules check on a board.
#[must_use]
pub fn check(pcb: &Pcb, rules: Option<&Rules>, options: &Options) -> Report {
    check_with(pcb, rules, options, None).0
}

/// Runs the design rules check on a board, reusing the connectivity an
/// earlier check of it found for the copper that did not change (the
/// online check after an edit). Returns what the next check can reuse.
#[must_use]
pub fn check_with(
    pcb: &Pcb,
    rules: Option<&Rules>,
    options: &Options,
    memory: Option<&connectivity::Memory>,
) -> (Report, connectivity::Memory) {
    let defaults = ew_model::rules::DrcSettings::default();
    let mut set = RuleSet::new(rules);
    set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
    let nets = net_table(pcb, &set);
    let board = Board::new(pcb);
    let zones = Zones::new(pcb, &board);
    let mut ctx = Context {
        board,
        rules: set,
        nets,
        zones,
        settings: rules.map_or(&defaults, |r| &r.drc),
        exclusions: pcb.drc_exclusions.iter().map(String::as_str).collect(),
        findings: HashMap::new(),
        per_code: HashMap::new(),
        hidden: BTreeMap::new(),
        no_net: NetInfo {
            name: String::new(),
            class: ew_model::rules::DEFAULT_NET_CLASS.to_owned(),
        },
    };
    let region = options
        .region
        .map(|r| r.grow(ctx.rules.max_clearance().max(ctx.rules.max_creepage())));
    let in_region = move |bbox: BBox| region.is_none_or(|r| r.intersects(bbox));
    let (conn, memory) = connectivity::analyze_with(&ctx.board, memory);

    copper_clearance(&mut ctx, &in_region);
    creepages(&mut ctx, &in_region);
    widths_and_holes(&mut ctx, &in_region);
    via_types(&mut ctx, &in_region);
    vias_in_pads(&mut ctx, &in_region);
    impedances(&mut ctx, &in_region);
    pair_gaps(&mut ctx, &in_region);
    lengths(&mut ctx);
    hole_spacing(&mut ctx, &in_region);
    edges_and_outline(&mut ctx, &in_region);
    keepouts(&mut ctx, &in_region);
    flex_regions(&mut ctx, &in_region);
    courtyards(&mut ctx, &in_region);
    silkscreen(&mut ctx, &in_region);
    dfm::run(&mut ctx, &in_region);
    dangling(&mut ctx, &conn, &in_region);
    board_checks(&mut ctx, &conn);

    let rule_errors = ctx.rules.errors.clone();
    for error in &rule_errors {
        ctx.report(
            "rule-error",
            format!(
                "Rule {}: {} (at character {})",
                error.rule, error.message, error.position
            ),
            V::default(),
            Vec::new(),
            Detail {
                args: vec![
                    ("rule", error.rule.clone()),
                    ("error", error.message.clone()),
                    ("position", error.position.to_string()),
                ],
                layer: None,
            },
        );
    }
    let mut findings: Vec<Finding> = ctx.findings.into_values().collect();
    for mut extra in options.extra.iter().cloned() {
        extra.excluded = pcb.drc_exclusions.contains(&extra.key);
        findings.push(extra);
    }
    sort(&mut findings);
    let hidden: Vec<Hidden> = std::mem::take(&mut ctx.hidden).into_values().collect();
    let counts = count(&findings, &hidden, conn.airwires.len());
    (
        Report {
            findings,
            counts,
            airwires: conn.airwires,
            rule_errors,
            hidden,
        },
        memory,
    )
}

fn order(a: &Finding, b: &Finding) -> std::cmp::Ordering {
    a.severity
        .cmp(&b.severity)
        .then_with(|| a.code.cmp(&b.code))
        .then_with(|| a.at.x.cmp(&b.at.x))
        .then_with(|| a.at.y.cmp(&b.at.y))
        .then_with(|| a.key.cmp(&b.key))
}

fn sort(findings: &mut [Finding]) {
    findings.sort_by(order);
}

fn count(findings: &[Finding], hidden: &[Hidden], unrouted: usize) -> Counts {
    let mut counts = Counts {
        unrouted,
        ..Counts::default()
    };
    for h in hidden {
        match h.severity {
            ErcSeverity::Error => counts.errors += h.count,
            ErcSeverity::Warning => counts.warnings += h.count,
            ErcSeverity::Ignore => {}
        }
    }
    for finding in findings {
        if finding.excluded {
            counts.excluded += 1;
        } else if finding.severity == ErcSeverity::Error {
            counts.errors += 1;
        } else if finding.severity == ErcSeverity::Warning {
            counts.warnings += 1;
        }
    }
    counts
}

/// Combines a region check with the previous report: local findings in the
/// region are replaced, board-wide findings come from the new report. Both
/// lists are sorted, so they are merged in one pass.
#[must_use]
pub fn merge(previous: Report, fresh: Report, region: BBox, max_clearance: f64) -> Report {
    let area = region.grow(max_clearance);
    let inside = |p: Point| area.intersects(BBox::of(V::of(p)));
    let mut fresh_findings = fresh.findings;
    sort(&mut fresh_findings);
    let fresh_keys: crate::fast::FastSet<&str> =
        fresh_findings.iter().map(|f| f.key.as_str()).collect();
    let fresh_hashes: crate::fast::FastSet<u64> = fresh_findings
        .iter()
        .map(|f| key_hash(&f.key))
        .chain(
            fresh
                .hidden
                .iter()
                .flat_map(|h| h.at.iter().map(|(_, k)| *k)),
        )
        .collect();
    // The findings are sorted by code: the answer for one code serves the
    // next finding too.
    let mut last_code: Option<(String, bool)> = None;
    let mut local = |code: &str| -> bool {
        if let Some((last, answer)) = &last_code
            && last == code
        {
            return *answer;
        }
        let answer = LOCAL_CODES.contains(&code);
        last_code = Some((code.to_owned(), answer));
        answer
    };
    let mut kept = previous.findings;
    kept.retain(|f| !inside(f.at) && local(&f.code) && !fresh_keys.contains(f.key.as_str()));
    drop(fresh_keys);
    // The few new findings go in at their place, the rest is moved once.
    let mut findings = Vec::with_capacity(kept.len() + fresh_findings.len());
    let mut rest = kept.into_iter();
    for finding in fresh_findings {
        let before = rest
            .as_slice()
            .partition_point(|f| order(f, &finding) != std::cmp::Ordering::Greater);
        findings.extend(rest.by_ref().take(before));
        findings.push(finding);
    }
    findings.extend(rest);
    // Findings beyond the listing limit: those of the earlier check outside
    // the region stay, the region's come from the new check (as the listed
    // ones). Without their places they stay as an estimate.
    let mut hidden: Vec<Hidden> = previous
        .hidden
        .into_iter()
        .filter(|h| local(&h.code))
        .filter_map(|mut h| {
            if h.at.len() == h.count {
                h.at.retain(|(p, key)| !inside(*p) && !fresh_hashes.contains(key));
                h.count = h.at.len();
            }
            (h.count > 0).then_some(h)
        })
        .collect();
    for h in fresh.hidden {
        match hidden.iter_mut().find(|own| own.code == h.code) {
            Some(own) => {
                own.count += h.count;
                own.at.extend(h.at);
            }
            None => hidden.push(h),
        }
    }
    let counts = count(&findings, &hidden, fresh.airwires.len());
    Report {
        findings,
        counts,
        airwires: fresh.airwires,
        rule_errors: fresh.rule_errors,
        hidden,
    }
}

fn pad_clearance(ctx: &Context<'_>, item: &CopperItem) -> Option<f64> {
    match item.item {
        ItemRef::Pad { footprint, index } => ctx
            .board
            .footprint(footprint)
            .and_then(|fp| fp.pads.get(index))
            .and_then(|pad| pad.clearance)
            .map(|c| c as f64),
        ItemRef::Zone { id, .. } => ctx
            .board
            .pcb
            .zones
            .get(id)
            .map(|zone| zone.fill.clearance as f64),
        _ => None,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one pass over the candidate pairs with the rule lookup"
)]
fn copper_clearance(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let reach = ctx.rules.max_clearance()
        + ctx
            .board
            .pcb
            .footprints
            .iter()
            .flat_map(|fp| fp.pads.iter().filter_map(|p| p.clearance))
            .max()
            .unwrap_or(0) as f64;
    let shared_ctx: &Context<'_> = ctx;
    let hits: Vec<(usize, usize, f64, Limit, u64)> = (0..shared_ctx.board.copper.len())
        .into_par_iter()
        .flat_map_iter(|i| clearance_hits(shared_ctx, i, reach, in_region))
        .collect();
    report_clearance(ctx, hits);
}

#[allow(clippy::many_single_char_names, reason = "a, b, i, j: the pair")]
fn clearance_hits(
    ctx: &Context<'_>,
    i: usize,
    reach: f64,
    in_region: &Region<'_>,
) -> Vec<(usize, usize, f64, Limit, u64)> {
    let mut hits = Vec::new();
    let a = &ctx.board.copper[i];
    if !in_region(a.bbox) {
        return hits;
    }
    {
        for j in ctx.board.copper_near(a.bbox.grow(reach)) {
            let b = &ctx.board.copper[j];
            if j == i || (j < i && in_region(b.bbox)) {
                continue;
            }
            let shared = a.layers & b.layers;
            if shared == 0 || a.item == b.item {
                continue;
            }
            if matches!((a.net, b.net), (Some(x), Some(y)) if x == y) {
                continue;
            }
            if net_tied(ctx.board.pcb, a.item, b.item) {
                continue;
            }
            if matches!((a.item, b.item), (ItemRef::Zone { id: x, .. }, ItemRef::Zone { id: y, .. }) if x == y)
            {
                continue;
            }
            let layers: Vec<CopperLayer> = if ctx.rules.has_layer_rules() {
                ctx.board.layers_of(shared).collect()
            } else {
                ctx.first_layer(shared).into_iter().collect()
            };
            for layer in layers {
                let (pa, pb) = (ctx.props(a, Some(layer)), ctx.props(b, Some(layer)));
                let mut limit = ctx.rules.clearance(&pa, &pb, &ctx.zones);
                for own in [pad_clearance(ctx, a), pad_clearance(ctx, b)]
                    .into_iter()
                    .flatten()
                {
                    if own > limit.value {
                        limit = Limit {
                            value: own,
                            source: if matches!(a.item, ItemRef::Zone { .. })
                                || matches!(b.item, ItemRef::Zone { .. })
                            {
                                crate::rules::Source::Zone
                            } else {
                                crate::rules::Source::Pad
                            },
                        };
                    }
                }
                if let Some(gap) = a.shape.gap(&b.shape, limit.value - EPSILON) {
                    let bit = ctx.board.layer_bit(layer).unwrap_or(shared);
                    hits.push((i, j, gap, limit, bit));
                    break;
                }
            }
        }
    }
    hits
}

/// Two pads of one part in the same net tie group: they join their nets
/// on purpose and may touch.
fn net_tied(pcb: &Pcb, a: ItemRef, b: ItemRef) -> bool {
    let (
        ItemRef::Pad {
            footprint,
            index: first,
        },
        ItemRef::Pad {
            footprint: other,
            index: second,
        },
    ) = (a, b)
    else {
        return false;
    };
    if footprint != other {
        return false;
    }
    let Some(fp) = pcb.footprints.get(footprint) else {
        return false;
    };
    if fp.net_ties.is_empty() {
        return false;
    }
    let group = |index: usize| {
        fp.pads
            .get(index)
            .and_then(|pad| net_tie_group(&fp.net_ties, &pad.number))
    };
    matches!((group(first), group(second)), (Some(x), Some(y)) if x == y)
}

fn report_clearance(ctx: &mut Context<'_>, hits: Vec<(usize, usize, f64, Limit, u64)>) {
    for (i, j, gap, limit, bit) in hits {
        let (a, b) = (&ctx.board.copper[i], &ctx.board.copper[j]);
        let short = gap <= 0.0 && a.net.is_some() && b.net.is_some();
        let at = meeting_point(a.bbox, b.bbox);
        let layer = ctx.first_layer(bit);
        let (la, lb) = (ctx.label(i), ctx.label(j));
        let targets = vec![Target::of(a.item), Target::of(b.item)];
        if short {
            ctx.report(
                "short",
                format!("{la} touches {lb}: the nets are shorted"),
                at,
                targets,
                Detail {
                    args: vec![("a", la), ("b", lb)],
                    layer,
                },
            );
        } else {
            let actual = gap.max(0.0);
            ctx.report(
                "clearance",
                format!(
                    "Clearance {} between {la} and {lb} is less than {} ({})",
                    mm(actual),
                    mm(limit.value),
                    limit.source
                ),
                at,
                targets,
                Detail {
                    args: vec![
                        ("a", la),
                        ("b", lb),
                        ("actual", mm(actual)),
                        ("required", mm(limit.value)),
                        ("source", limit.source.to_string()),
                    ],
                    layer,
                },
            );
        }
    }
}

/// Creepage on the outer layers: for the pairs a custom rule asks it of,
/// the path along the surface around cut-outs, slots and non-plated holes.
#[allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "a, b, i, j: the pair"
)]
fn creepages(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let reach = ctx.rules.max_creepage();
    if reach <= 0.0 {
        return;
    }
    let ring_area = |ring: &[V]| {
        let n = ring.len();
        (0..n)
            .map(|i| ring[i].cross(ring[(i + 1) % n]))
            .sum::<f64>()
            .abs()
    };
    let rings = &ctx.board.outline.rings;
    let largest =
        (0..rings.len()).max_by(|x, y| ring_area(&rings[*x]).total_cmp(&ring_area(&rings[*y])));
    let mut obstacles: Vec<crate::creepage::Obstacle> = rings
        .iter()
        .enumerate()
        .map(|(i, ring)| crate::creepage::Obstacle {
            ring: ring.clone(),
            outline: Some(i) == largest,
        })
        .collect();
    for hole in ctx.board.holes.iter().filter(|h| !h.plated) {
        for outline in hole.shape.outlines(1_000.0, 5_000.0) {
            if let Some(ring) = outline.into_iter().next() {
                obstacles.push(crate::creepage::Obstacle {
                    ring,
                    outline: false,
                });
            }
        }
    }
    let outer = [CopperLayer::Top, CopperLayer::Bottom]
        .into_iter()
        .filter_map(|layer| ctx.board.layer_bit(layer))
        .fold(0_u64, |bits, bit| bits | bit);
    let mut hits = Vec::new();
    for i in 0..ctx.board.copper.len() {
        let a = &ctx.board.copper[i];
        if !in_region(a.bbox) || a.layers & outer == 0 {
            continue;
        }
        for j in ctx.board.copper_near(a.bbox.grow(reach)) {
            let b = &ctx.board.copper[j];
            if j == i || (j < i && in_region(b.bbox)) || a.item == b.item {
                continue;
            }
            if matches!((a.net, b.net), (Some(x), Some(y)) if x == y) {
                continue;
            }
            let shared = a.layers & b.layers & outer;
            let Some(layer) = ctx.first_layer(shared) else {
                continue;
            };
            let (pa, pb) = (ctx.props(a, Some(layer)), ctx.props(b, Some(layer)));
            let Some(limit) = ctx.rules.creepage(&pa, &pb, &ctx.zones) else {
                continue;
            };
            // At least as long as the straight distance: far apart is fine;
            // touching is a clearance problem.
            let Some(gap) = a.shape.gap(&b.shape, limit.value - EPSILON) else {
                continue;
            };
            if gap <= 0.0 {
                continue;
            }
            if let Some(path) = crate::creepage::creepage(
                &a.shape,
                &b.shape,
                gap,
                &obstacles,
                limit.value - EPSILON,
            ) {
                let bit = ctx.board.layer_bit(layer).unwrap_or(shared);
                hits.push((i, j, path, limit, bit));
            }
        }
    }
    for (i, j, path, limit, bit) in hits {
        let (a, b) = (&ctx.board.copper[i], &ctx.board.copper[j]);
        let at = meeting_point(a.bbox, b.bbox);
        let layer = ctx.first_layer(bit);
        let (la, lb) = (ctx.label(i), ctx.label(j));
        let targets = vec![Target::of(a.item), Target::of(b.item)];
        ctx.report(
            "creepage",
            format!(
                "Creepage {} between {la} and {lb} is less than {} ({})",
                mm(path),
                mm(limit.value),
                limit.source
            ),
            at,
            targets,
            Detail {
                args: vec![
                    ("a", la),
                    ("b", lb),
                    ("actual", mm(path)),
                    ("required", mm(limit.value)),
                    ("source", limit.source.to_string()),
                ],
                layer,
            },
        );
    }
}

/// Tracks of net classes with an impedance profile: the impedance their
/// width gives on their layer within the profile's tolerance.
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn impedances(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let mut found = Vec::new();
    for track in ctx.board.pcb.tracks.iter().filter(|t| t.mid.is_none()) {
        let at = V::of(track.start).add(V::of(track.end)).scale(0.5);
        if !in_region(BBox::of(V::of(track.start)).with(V::of(track.end))) {
            continue;
        }
        let class_name = ctx.net(track.net).class.clone();
        let Some(profile) = ctx.rules.profile(&class_name) else {
            continue;
        };
        let class = ctx.rules.class(&class_name);
        let min_gap = ctx.rules.constraints.min_clearance.max(class.clearance) as f64;
        let Some(layout) = crate::impedance::layout(
            profile,
            &ctx.board.pcb.stackup,
            track.layer,
            ctx.rules.constraints.min_track_width as f64,
            min_gap,
        ) else {
            continue;
        };
        let Some(structure) = crate::impedance::structure(&ctx.board.pcb.stackup, track.layer)
        else {
            continue;
        };
        let kind = if profile.differential {
            crate::impedance::Kind::Differential
        } else {
            crate::impedance::Kind::Single
        };
        let value = crate::impedance::impedance(&structure, kind, track.width as f64, layout.gap);
        if crate::impedance::within(profile, value) {
            continue;
        }
        let ohms = format!("{value:.0} Ω");
        found.push((
            format!(
                "Track width {} gives {ohms}, outside {} Ω ± {} % ({}); {} would fit",
                mm(track.width as f64),
                profile.target,
                profile.tolerance,
                profile.name,
                mm(layout.width)
            ),
            at,
            ItemRef::Track { id: track.id },
            vec![
                ("width", mm(track.width as f64)),
                ("impedance", ohms),
                ("target", profile.target.to_string()),
                ("tolerance", profile.tolerance.to_string()),
                ("profile", profile.name.clone()),
                ("expected", mm(layout.width)),
            ],
            track.layer,
        ));
    }
    for (message, at, item, args, layer) in found {
        ctx.report(
            "impedance",
            message,
            at,
            vec![Target::of(item)],
            Detail {
                args,
                layer: Some(layer),
            },
        );
    }
}

/// Differential pairs whose net class follows a differential impedance
/// profile: the gap between their coupled (parallel, side by side) tracks
/// is the profile's gap on that layer, within 10 % (at least 10 µm).
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn pair_gaps(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let pcb = ctx.board.pcb;
    let mut found = Vec::new();
    for pair in crate::pairs::pairs(pcb) {
        let class_name = ctx.net(Some(pair.positive)).class.clone();
        let Some(profile) = ctx
            .rules
            .profile(&class_name)
            .filter(|profile| profile.differential)
        else {
            continue;
        };
        let class = ctx.rules.class(&class_name);
        let min_gap = ctx.rules.constraints.min_clearance.max(class.clearance) as f64;
        let straight = |net: Id| {
            pcb.tracks
                .iter()
                .filter(move |t| t.net == Some(net) && t.mid.is_none() && t.start != t.end)
        };
        for p in straight(pair.positive) {
            for n in straight(pair.negative).filter(|n| n.layer == p.layer) {
                let (a, b) = (V::of(p.start), V::of(p.end));
                let (c, d) = (V::of(n.start), V::of(n.end));
                let dir = b.sub(a).unit();
                if dir.cross(d.sub(c).unit()).abs() > 0.01 {
                    continue;
                }
                let Some(layout) = crate::impedance::layout(
                    profile,
                    &pcb.stackup,
                    p.layer,
                    ctx.rules.constraints.min_track_width as f64,
                    min_gap,
                ) else {
                    continue;
                };
                let expected = layout.gap;
                // Where both run side by side.
                let (s0, s1) = (c.sub(a).dot(dir), d.sub(a).dot(dir));
                let lo = s0.min(s1).max(0.0);
                let hi = s0.max(s1).min(b.dist(a));
                let width = (p.width + n.width) as f64 / 2.0;
                if hi - lo < expected + width {
                    continue;
                }
                let normal = V::new(-dir.y, dir.x);
                let gap = c.sub(a).dot(normal).abs() - width;
                // Tracks further apart are not coupled (they lead to their pads).
                if gap > 3.0 * (expected + width) {
                    continue;
                }
                if (gap - expected).abs() <= (expected * 0.1).max(10_000.0) {
                    continue;
                }
                let at = a
                    .add(dir.scale(f64::midpoint(lo, hi)))
                    .add(normal.scale(c.sub(a).dot(normal) / 2.0));
                if !in_region(BBox::of(at)) {
                    continue;
                }
                found.push((
                    format!(
                        "Gap {} between the tracks of the pair {} differs from {} ({})",
                        mm(gap),
                        pair.name,
                        mm(expected),
                        profile.name
                    ),
                    at,
                    vec![
                        Target::of(ItemRef::Track { id: p.id }),
                        Target::of(ItemRef::Track { id: n.id }),
                    ],
                    vec![
                        ("actual", mm(gap)),
                        ("expected", mm(expected)),
                        ("pair", pair.name.clone()),
                        ("profile", profile.name.clone()),
                    ],
                    p.layer,
                ));
            }
        }
    }
    for (message, at, targets, args, layer) in found {
        ctx.report(
            "pair-gap",
            message,
            at,
            targets,
            Detail {
                args,
                layer: Some(layer),
            },
        );
    }
}

/// Length rules: the skew of differential pairs and the lengths of length
/// groups. Reported at the longest track of the net that is too short.
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn lengths(ctx: &mut Context<'_>) {
    let pcb = ctx.board.pcb;
    if !crate::length::has_rules(pcb, &ctx.rules) {
        return;
    }
    let report = crate::length::report(pcb, &ctx.rules);
    let place = |net: Id| -> Option<(V, Target, CopperLayer)> {
        pcb.tracks
            .iter()
            .filter(|t| t.net == Some(net))
            .max_by(|a, b| {
                crate::length::track_length(a).total_cmp(&crate::length::track_length(b))
            })
            .map(|t| {
                (
                    V::of(t.start).add(V::of(t.end)).scale(0.5),
                    Target::of(ItemRef::Track { id: t.id }),
                    t.layer,
                )
            })
    };
    let mut found = Vec::new();
    for pair in report.pairs.iter().filter(|p| !p.ok) {
        let shorter = if pair.positive.length < pair.negative.length {
            &pair.positive
        } else {
            &pair.negative
        };
        let Some((at, target, layer)) = place(shorter.net) else {
            continue;
        };
        found.push((
            "pair-skew",
            format!(
                "The nets of the pair {} differ by {} in length, more than {}",
                pair.name,
                mm(pair.skew),
                mm(pair.max_skew)
            ),
            at,
            target,
            vec![
                ("pair", pair.name.clone()),
                ("skew", mm(pair.skew)),
                ("max", mm(pair.max_skew)),
                ("net", shorter.name.clone()),
            ],
            layer,
        ));
    }
    for group in report.groups.iter().filter(|g| !g.ok) {
        for net in &group.nets {
            let short = group.longest - net.length;
            if short <= group.tolerance + 0.5 {
                continue;
            }
            let Some((at, target, layer)) = place(net.net) else {
                continue;
            };
            found.push((
                "length-match",
                format!(
                    "Net {} is {} shorter than the longest net of the group {}, more than {}",
                    net.name,
                    mm(short),
                    group.name,
                    mm(group.tolerance)
                ),
                at,
                target,
                vec![
                    ("net", net.name.clone()),
                    ("short", mm(short)),
                    ("group", group.name.clone()),
                    ("tolerance", mm(group.tolerance)),
                ],
                layer,
            ));
        }
    }
    for (code, message, at, target, args, layer) in found {
        ctx.report(
            code,
            message,
            at,
            vec![target],
            Detail {
                args,
                layer: Some(layer),
            },
        );
    }
}

/// Blind, buried and microvias: allowed by the design rules, on layers of
/// the board, microvias between neighbouring layers only.
/// Vias in SMD pads that are not filled and capped (IPC-4761 type VII):
/// solder runs into the hole while the part is soldered.
fn vias_in_pads(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let mut found = Vec::new();
    for via in &ctx.board.pcb.vias {
        let at = V::of(via.at);
        if !in_region(BBox::of(at)) || via.fill == Some(ew_model::pcb::ViaFill::FilledCapped) {
            continue;
        }
        for j in ctx.board.copper_near(BBox::of(at)) {
            let pad = &ctx.board.copper[j];
            let ItemRef::Pad { footprint, index } = pad.item else {
                continue;
            };
            let smd = ctx
                .board
                .footprint(footprint)
                .and_then(|fp| fp.pads.get(index))
                .is_some_and(|p| p.kind == PadKind::Smd);
            if smd && pad.shape.contains(at) {
                found.push((via.id, j, at));
                break;
            }
        }
    }
    for (via, pad, at) in found {
        let label = ctx.label(pad);
        let targets = vec![
            Target::of(ItemRef::Via { id: via }),
            Target::of(ctx.board.copper[pad].item),
        ];
        ctx.report(
            "via-in-pad",
            format!(
                "Via in {label}: fill and cap it (IPC-4761 type VII) so that no solder runs into the hole"
            ),
            at,
            targets,
            Detail {
                args: vec![("pad", label)],
                layer: None,
            },
        );
    }
}

fn via_types(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let constraints = ctx.rules.constraints;
    let mut found = Vec::new();
    for via in &ctx.board.pcb.vias {
        let at = V::of(via.at);
        if !in_region(BBox::of(at)) {
            continue;
        }
        let item = ItemRef::Via { id: via.id };
        let index = |layer: CopperLayer| ctx.board.stack.iter().position(|l| *l == layer);
        let kind = via.via_type();
        let (from, to) = (index(via.from), index(via.to));
        let number = |i: Option<usize>, layer: CopperLayer| {
            i.map_or_else(|| layer.to_string(), |i| (i + 1).to_string())
        };
        let layers = format!("{}–{}", number(from, via.from), number(to, via.to));
        let problem = match (from, to) {
            (Some(a), Some(b)) if a == b => Some(("sameLayer", "connects a layer with itself")),
            (Some(a), Some(b)) if kind == ViaType::Micro && a.abs_diff(b) != 1 => Some((
                "notNeighbours",
                "is a microvia but its layers are not neighbours",
            )),
            (Some(_), Some(_)) => None,
            _ => Some(("missingLayer", "ends on a layer the board does not have")),
        };
        if let Some((code, problem)) = problem {
            found.push((
                "via-layers",
                format!("Via on layers {layers} {problem}"),
                at,
                item,
                vec![("layers", layers.clone()), ("problem", code.to_owned())],
            ));
        }
        let allowed = match kind {
            ViaType::Through => true,
            ViaType::Blind | ViaType::Buried => constraints.allow_blind_buried_vias,
            ViaType::Micro => constraints.allow_micro_vias,
        };
        if !allowed {
            let what = match kind {
                ViaType::Through => "Through via",
                ViaType::Blind => "Blind via",
                ViaType::Buried => "Buried via",
                ViaType::Micro => "Microvia",
            };
            found.push((
                "via-type",
                format!("{what} on layers {layers}: the design rules do not allow this via type"),
                at,
                item,
                vec![("type", kind.as_str().to_owned()), ("layers", layers)],
            ));
        }
    }
    for (code, message, at, item, args) in found {
        ctx.report(
            code,
            message,
            at,
            vec![Target::of(item)],
            Detail { args, layer: None },
        );
    }
}

/// A track too narrow for the current of its net (IPC-2152): the message
/// and the finding's arguments.
fn current_capacity(
    ctx: &Context<'_>,
    props: &Props<'_>,
    width: f64,
    layer: Option<CopperLayer>,
) -> Option<(String, Vec<(&'static str, String)>)> {
    let (amperes, source) = ctx.rules.current(props, &ctx.zones)?;
    let thickness = layer.map_or(ew_model::pcb::COPPER_1OZ, |layer| {
        ctx.board.pcb.stackup.copper_thickness(layer)
    }) as f64;
    let allowed = f64::from(ctx.rules.constraints.max_temperature_rise.max(1));
    let area = crate::current::area(width, thickness);
    if crate::current::ipc2152_current(area, allowed) >= amperes {
        return None;
    }
    let needed = crate::current::track_width(amperes, allowed, thickness);
    let rise = crate::current::ipc2152_rise(amperes, area);
    let rise = if rise >= 1000.0 {
        "more than 1000 K".to_owned()
    } else {
        format!("{rise:.0} K")
    };
    let current = format!(
        "{} A",
        format!("{amperes:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
    );
    Some((
        format!(
            "Track width {} carries {current} with a temperature rise of {rise}; {} keeps it within {allowed} K ({source}, IPC-2152)",
            mm(width),
            mm(needed),
        ),
        vec![
            ("actual", mm(width)),
            ("required", mm(needed)),
            ("current", current),
            ("rise", rise),
            ("allowed", format!("{allowed} K")),
            ("source", source.to_string()),
        ],
    ))
}

#[allow(
    clippy::too_many_lines,
    reason = "the size checks of tracks, vias and pads share one pass"
)]
fn widths_and_holes(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let mut seen: HashSet<ItemRef> = HashSet::new();
    let mut found: Vec<(&'static str, String, V, ItemRef, Detail)> = Vec::new();
    for item in &ctx.board.copper {
        if !in_region(item.bbox) || !seen.insert(item.item) {
            continue;
        }
        let layer = ctx.first_layer(item.layers);
        let props = ctx.props(item, layer);
        let at = item.shape.anchor();
        match item.item {
            ItemRef::Track { id } => {
                let Some(track) = ctx.board.pcb.tracks.get(id) else {
                    continue;
                };
                let width = track.width as f64;
                let limits = ctx.rules.track_width(&props, &ctx.zones);
                let center = V::of(track.start).add(V::of(track.end)).scale(0.5);
                if width < limits.min.value {
                    found.push((
                        "track-width",
                        format!(
                            "Track width {} is less than {} ({})",
                            mm(width),
                            mm(limits.min.value),
                            limits.min.source
                        ),
                        center,
                        item.item,
                        Detail {
                            args: vec![
                                ("actual", mm(width)),
                                ("required", mm(limits.min.value)),
                                ("source", limits.min.source.to_string()),
                            ],
                            layer,
                        },
                    ));
                } else if let Some(max) = limits.max.filter(|max| width > max.value) {
                    found.push((
                        "track-width",
                        format!(
                            "Track width {} is more than {} ({})",
                            mm(width),
                            mm(max.value),
                            max.source
                        ),
                        center,
                        item.item,
                        Detail {
                            args: vec![
                                ("actual", mm(width)),
                                ("maximum", mm(max.value)),
                                ("source", max.source.to_string()),
                            ],
                            layer,
                        },
                    ));
                }
                if let Some((message, args)) = current_capacity(ctx, &props, width, layer) {
                    found.push((
                        "track-current",
                        message,
                        center,
                        item.item,
                        Detail { args, layer },
                    ));
                }
            }
            ItemRef::Via { id } => {
                let Some(via) = ctx.board.pcb.vias.get(id) else {
                    continue;
                };
                let limits = ctx.rules.via(&props, &ctx.zones);
                let (d, drill) = (via.diameter as f64, via.drill as f64);
                let ring = (d - drill) / 2.0;
                let checks = [
                    ("via-diameter", "Via diameter", d, &limits.diameter),
                    ("via-drill", "Via drill", drill, &limits.drill),
                    ("annular-ring", "Annular ring", ring, &limits.annular),
                ];
                for (code, what, value, limit) in checks {
                    if value < limit.value {
                        found.push((
                            code,
                            format!(
                                "{what} {} is less than {} ({})",
                                mm(value),
                                mm(limit.value),
                                limit.source
                            ),
                            at,
                            item.item,
                            Detail {
                                args: vec![
                                    ("actual", mm(value)),
                                    ("required", mm(limit.value)),
                                    ("source", limit.source.to_string()),
                                ],
                                layer: None,
                            },
                        ));
                    }
                }
            }
            ItemRef::Pad { footprint, index } => {
                let Some(pad) = ctx
                    .board
                    .footprint(footprint)
                    .and_then(|fp| fp.pads.get(index))
                else {
                    continue;
                };
                let Some(drill) = pad.drill else {
                    continue;
                };
                let limits = ctx.rules.via(&props, &ctx.zones);
                let hole = drill.diameter as f64;
                if hole < limits.hole.value {
                    found.push((
                        "hole-size",
                        format!(
                            "Hole {} is less than {} ({})",
                            mm(hole),
                            mm(limits.hole.value),
                            limits.hole.source
                        ),
                        at,
                        item.item,
                        Detail {
                            args: vec![
                                ("actual", mm(hole)),
                                ("required", mm(limits.hole.value)),
                                ("source", limits.hole.source.to_string()),
                            ],
                            layer: None,
                        },
                    ));
                }
                if pad.kind == PadKind::ThroughHole {
                    let size = pad.size.w.min(pad.size.h) as f64;
                    let ring = (size - drill.slot_length.map_or(hole, |_| hole)) / 2.0;
                    if ring < limits.annular.value {
                        found.push((
                            "annular-ring",
                            format!(
                                "Annular ring {} is less than {} ({})",
                                mm(ring.max(0.0)),
                                mm(limits.annular.value),
                                limits.annular.source
                            ),
                            at,
                            item.item,
                            Detail {
                                args: vec![
                                    ("actual", mm(ring.max(0.0))),
                                    ("required", mm(limits.annular.value)),
                                    ("source", limits.annular.source.to_string()),
                                ],
                                layer: None,
                            },
                        ));
                    }
                }
            }
            ItemRef::Zone { .. } | ItemRef::Shape { .. } => {}
        }
    }
    for (code, message, at, item, detail) in found {
        ctx.report(code, message, at, vec![Target::of(item)], detail);
    }
}

fn hole_spacing(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let reach = ctx.rules.constraints.min_hole_to_hole as f64 * 4.0;
    let mut found = Vec::new();
    for (i, a) in ctx.board.holes.iter().enumerate() {
        let bbox = a.shape.bbox();
        if !in_region(bbox) {
            continue;
        }
        for j in ctx.board.holes_near(bbox.grow(reach)) {
            let b = &ctx.board.holes[j];
            if j == i || (j < i && in_region(b.shape.bbox())) || a.item == b.item {
                continue;
            }
            let pa = Props {
                kind: a.item.kind(),
                drill: Some(a.diameter),
                at: a.shape.anchor(),
                ..Props::default()
            };
            let pb = Props {
                kind: b.item.kind(),
                drill: Some(b.diameter),
                at: b.shape.anchor(),
                ..Props::default()
            };
            let limit = ctx.rules.hole_to_hole(&pa, &pb, &ctx.zones);
            if let Some(gap) = a.shape.gap(&b.shape, limit.value - EPSILON) {
                found.push((
                    a.item,
                    b.item,
                    gap.max(0.0),
                    limit,
                    meeting_point(bbox, b.shape.bbox()),
                ));
            }
        }
    }
    for (a, b, gap, limit, at) in found {
        let (la, lb) = (ctx.describe(a), ctx.describe(b));
        ctx.report(
            "hole-to-hole",
            format!(
                "Holes of {la} and {lb} are {} apart, less than {} ({})",
                mm(gap),
                mm(limit.value),
                limit.source
            ),
            at,
            vec![Target::of(a), Target::of(b)],
            Detail {
                args: vec![
                    ("a", la),
                    ("b", lb),
                    ("actual", mm(gap)),
                    ("required", mm(limit.value)),
                    ("source", limit.source.to_string()),
                ],
                layer: None,
            },
        );
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "edge, outside and footprint checks share the outline"
)]
fn edges_and_outline(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    if ctx.board.outline.area.is_none() {
        return;
    }
    let mut found = Vec::new();
    let mut outside: Vec<(ItemRef, V)> = Vec::new();
    for (index, item) in ctx.board.copper.iter().enumerate() {
        if !in_region(item.bbox) {
            continue;
        }
        if let ItemRef::Pad {
            footprint,
            index: pad,
        } = item.item
        {
            let connector = ctx
                .board
                .footprint(footprint)
                .and_then(|fp| fp.pads.get(pad))
                .is_some_and(|p| p.kind == PadKind::Connector);
            if connector {
                continue;
            }
        }
        let layer = ctx.first_layer(item.layers);
        let props = ctx.props(item, layer);
        let limit = ctx.rules.edge_clearance(&props, &ctx.zones);
        if let Some(gap) = ctx
            .board
            .outline
            .edge_gap(&item.shape, limit.value - EPSILON)
        {
            found.push((index, gap.max(0.0), limit, layer));
        } else if matches!(item.item, ItemRef::Track { .. } | ItemRef::Via { .. })
            && !ctx.board.outline.contains(item.shape.anchor())
        {
            outside.push((item.item, item.shape.anchor()));
        }
    }
    let mut seen = HashSet::new();
    for (index, gap, limit, layer) in found {
        let item = ctx.board.copper[index].item;
        if !seen.insert(item) {
            continue;
        }
        let label = ctx.label(index);
        let at = ctx.board.copper[index].shape.anchor();
        ctx.report(
            "copper-to-edge",
            format!(
                "{label} is {} from the board edge, less than {} ({})",
                mm(gap),
                mm(limit.value),
                limit.source
            ),
            at,
            vec![Target::of(item)],
            Detail {
                args: vec![
                    ("item", label),
                    ("actual", mm(gap)),
                    ("required", mm(limit.value)),
                    ("source", limit.source.to_string()),
                ],
                layer,
            },
        );
    }
    let mut seen = HashSet::new();
    for (item, at) in outside {
        if seen.insert(item) {
            let label = ctx.describe(item);
            ctx.report(
                "outside-board",
                format!("{label} lies outside the board"),
                at,
                vec![Target::of(item)],
                Detail {
                    args: vec![("item", label)],
                    layer: None,
                },
            );
        }
    }
    let pcb = ctx.board.pcb;
    for fp in &pcb.footprints {
        let at = V::of(fp.at);
        if !in_region(BBox::of(at)) || fp.pads.is_empty() {
            continue;
        }
        let xf = crate::items::footprint_xform(fp);
        let all_outside = fp
            .pads
            .iter()
            .all(|pad| !ctx.board.outline.contains(xf.apply(V::of(pad.at))));
        if all_outside {
            ctx.report(
                "outside-board",
                format!("{} lies outside the board", fp.designator),
                at,
                vec![Target::object(fp.id)],
                Detail {
                    args: vec![("item", fp.designator.clone())],
                    layer: None,
                },
            );
        }
    }
}

fn keepouts(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let mut found = Vec::new();
    for area in &ctx.board.keepouts {
        let bbox = area.shape.bbox();
        if !in_region(bbox) {
            continue;
        }
        for j in ctx.board.copper_near(bbox) {
            let item = &ctx.board.copper[j];
            if item.layers & area.layers == 0 {
                continue;
            }
            let forbidden = match item.item {
                ItemRef::Track { .. } => area.rules.tracks,
                ItemRef::Via { .. } => area.rules.vias,
                // A part's own pads may lie in its keep-out area.
                ItemRef::Pad { footprint, .. } if Some(footprint) == area.owner => false,
                ItemRef::Pad { .. } => area.rules.pads || area.rules.footprints,
                ItemRef::Zone { id, .. } => area.rules.pours && id != area.zone,
                ItemRef::Shape { .. } => area.rules.pours,
            };
            // `touches`: also a pad wholly inside the area.
            if forbidden && area.shape.touches(&item.shape) {
                found.push((area.zone, area.name.clone(), j));
            }
        }
    }
    let mut seen = HashSet::new();
    for (zone, name, j) in found {
        let item = ctx.board.copper[j].item;
        if !seen.insert((zone, item)) {
            continue;
        }
        let label = ctx.label(j);
        let at = ctx.board.copper[j].shape.anchor();
        let area = if name.is_empty() {
            "a keep-out area".to_owned()
        } else {
            format!("keep-out area {name}")
        };
        ctx.report(
            "keepout",
            format!("{label} lies in {area}"),
            at,
            vec![Target::of(item), Target::object(zone)],
            Detail {
                args: vec![("item", label), ("area", area)],
                layer: ctx.first_layer(ctx.board.copper[j].layers),
            },
        );
    }
}

/// How close pads and vias may come to where a flexible part meets the
/// rigid board (IPC-2223 asks for at least 1.27 mm; 1 mm is checked).
const FLEX_TRANSITION: f64 = 1_000_000.0;

/// The distance from a shape to the edge of an area, if below `limit`.
fn boundary_gap(area: &Shape, shape: &Shape, limit: f64) -> Option<f64> {
    let Core::Poly(poly) = &area.core else {
        return None;
    };
    let near = shape.bbox().grow(limit);
    let mut best: Option<f64> = None;
    poly.edges_near(near, &mut |a, b| {
        if let Some(gap) = Shape::stadium(a, b, 0.0).gap(shape, limit) {
            best = Some(best.map_or(gap, |own: f64| own.min(gap)));
        }
    });
    best
}

/// The flexible parts of a rigid-flex board: copper on layers the flexible
/// part does not have, holes and parts in it, sharp corners of its tracks
/// (bends crack them; arcs or rounded corners are better), and pads and
/// vias close to where it meets the rigid board.
#[allow(clippy::too_many_lines, reason = "five checks of one area")]
fn flex_regions(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let areas = ctx.board.flex.clone();
    for area in &areas {
        let bbox = area.shape.bbox();
        if !in_region(bbox.grow(FLEX_TRANSITION)) {
            continue;
        }
        let name = if area.name.is_empty() {
            "the flexible part".to_owned()
        } else {
            format!("flexible part {}", area.name)
        };
        let mut missing = Vec::new();
        let mut near = Vec::new();
        for j in ctx.board.copper_near(bbox.grow(FLEX_TRANSITION)) {
            let item = &ctx.board.copper[j];
            let inside = area.shape.touches(&item.shape);
            let lacking = item.layers & !area.layers;
            if inside && lacking != 0 {
                missing.push((j, lacking));
            }
            if matches!(item.item, ItemRef::Pad { .. } | ItemRef::Via { .. })
                && boundary_gap(&area.shape, &item.shape, FLEX_TRANSITION).is_some()
            {
                near.push(j);
            }
        }
        for (j, lacking) in missing {
            let label = ctx.label(j);
            let item = &ctx.board.copper[j];
            let layer = ctx.first_layer(lacking);
            let at = item.shape.anchor();
            let target = Target::of(item.item);
            ctx.report(
                "flex-layer",
                format!("{label} lies in {name} on a layer the flexible part does not have"),
                at,
                vec![target, Target::object(area.zone)],
                Detail {
                    args: vec![("item", label), ("area", name.clone())],
                    layer,
                },
            );
        }
        let mut seen = HashSet::new();
        for j in near {
            let item = &ctx.board.copper[j];
            if !seen.insert(item.item) {
                continue;
            }
            let label = ctx.label(j);
            let at = item.shape.anchor();
            let target = Target::of(item.item);
            ctx.report(
                "flex-transition",
                format!("{label} is closer than 1 mm to the edge of {name}"),
                at,
                vec![target, Target::object(area.zone)],
                Detail {
                    args: vec![
                        ("item", label),
                        ("area", name.clone()),
                        ("limit", mm(FLEX_TRANSITION)),
                    ],
                    layer: None,
                },
            );
        }
        // Holes: vias and through-hole pads.
        let holes: Vec<(ItemRef, V)> = ctx
            .board
            .holes_near(bbox)
            .map(|index| &ctx.board.holes[index])
            .filter(|hole| area.shape.touches(&hole.shape))
            .map(|hole| (hole.item, hole.shape.anchor()))
            .collect();
        for (item, at) in holes {
            let what = ctx.describe(item);
            ctx.report(
                "flex-hole",
                format!("{what} has a hole in {name}"),
                at,
                vec![Target::of(item), Target::object(area.zone)],
                Detail {
                    args: vec![("item", what), ("area", name.clone())],
                    layer: None,
                },
            );
        }
        // Parts.
        let parts: Vec<(Id, V)> = ctx
            .board
            .courtyards
            .iter()
            .filter(|court| {
                court.shapes.iter().any(|s| {
                    s.bbox().intersects(bbox)
                        && area.shape.touches(s)
                        && overlap_area(&area.shape, s) > 1e8
                })
            })
            .map(|court| {
                let b = court
                    .shapes
                    .iter()
                    .fold(BBox::EMPTY, |b, s| b.union(s.bbox()));
                (
                    court.footprint,
                    V::new(
                        f64::midpoint(b.min.x, b.max.x),
                        f64::midpoint(b.min.y, b.max.y),
                    ),
                )
            })
            .collect();
        for (footprint, at) in parts {
            let designator = ctx
                .board
                .footprint(footprint)
                .map_or_else(String::new, |fp| fp.designator.clone());
            ctx.report(
                "flex-part",
                format!("{designator} sits on {name}"),
                at,
                vec![Target::object(footprint), Target::object(area.zone)],
                Detail {
                    args: vec![("part", designator), ("area", name.clone())],
                    layer: None,
                },
            );
        }
        // Sharp corners: two straight tracks of one layer meeting inside.
        let mut ends: HashMap<(CopperLayer, i64, i64), Vec<(Id, V)>> = HashMap::new();
        for track in &ctx.board.pcb.tracks {
            if track.mid.is_some() {
                continue;
            }
            let Some(bit) = ctx.board.layer_bit(track.layer) else {
                continue;
            };
            if bit & area.layers == 0 {
                continue;
            }
            let (a, b) = (V::of(track.start), V::of(track.end));
            for (here, there) in [(a, b), (b, a)] {
                if !bbox.contains(BBox::of(here)) || !area.shape.contains(here) {
                    continue;
                }
                let length = here.dist(there);
                if length <= 0.0 {
                    continue;
                }
                ends.entry((track.layer, here.x.round() as i64, here.y.round() as i64))
                    .or_default()
                    .push((track.id, there.sub(here).scale(1.0 / length)));
            }
        }
        let mut corners: Vec<((CopperLayer, i64, i64), Vec<Id>)> = ends
            .into_iter()
            .filter(|(_, list)| {
                list.len() >= 2
                    && list.iter().enumerate().any(|(i, (_, u))| {
                        list.iter().skip(i + 1).any(|(_, w)| {
                            // Straight on: the directions point apart.
                            u.dot(*w) > -0.9998
                        })
                    })
            })
            .map(|(key, list)| (key, list.into_iter().map(|(id, _)| id).collect()))
            .collect();
        corners.sort_by_key(|(key, _)| (key.1, key.2));
        for ((layer, x, y), tracks) in corners {
            let mut targets: Vec<Target> = tracks.into_iter().map(Target::object).collect();
            targets.push(Target::object(area.zone));
            ctx.report(
                "flex-corner",
                format!("Tracks meet in a sharp corner in {name}"),
                V::new(x as f64, y as f64),
                targets,
                Detail {
                    args: vec![("area", name.clone())],
                    layer: Some(layer),
                },
            );
        }
    }
}

fn courtyards(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let boxes: Vec<BBox> = ctx
        .board
        .courtyards
        .iter()
        .map(|c| c.shapes.iter().fold(BBox::EMPTY, |b, s| b.union(s.bbox())))
        .collect();
    let mut found = Vec::new();
    for (i, a) in ctx.board.courtyards.iter().enumerate() {
        if !in_region(boxes[i]) {
            continue;
        }
        for (j, b) in ctx.board.courtyards.iter().enumerate().skip(i + 1) {
            if a.side != b.side || !boxes[i].intersects(boxes[j]) {
                continue;
            }
            let overlap = a.shapes.iter().any(|sa| {
                b.shapes
                    .iter()
                    .any(|sb| sa.gap(sb, 0.0).is_some() && overlap_area(sa, sb) > 1e8)
            });
            if overlap {
                found.push((a.footprint, b.footprint, meeting_point(boxes[i], boxes[j])));
            }
        }
    }
    for (a, b, at) in found {
        let name = |id: Id| {
            ctx.board
                .footprint(id)
                .map_or_else(String::new, |fp| fp.designator.clone())
        };
        let (na, nb) = (name(a), name(b));
        ctx.report(
            "courtyard-overlap",
            format!("The courtyards of {na} and {nb} overlap"),
            at,
            vec![Target::object(a), Target::object(b)],
            Detail {
                args: vec![("a", na), ("b", nb)],
                layer: None,
            },
        );
    }
}

fn overlap_area(a: &Shape, b: &Shape) -> f64 {
    let (pa, pb) = (a.outlines(0.0, 1_000.0), b.outlines(0.0, 1_000.0));
    crate::poly::area(&crate::poly::intersection(&pa, &pb))
}

fn silkscreen(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let exposed: HashSet<(Side, usize)> = ctx.board.exposed.iter().copied().collect();
    let min_width = ctx.rules.constraints.min_silk_width as f64;
    let mut over = Vec::new();
    let mut thin: HashMap<Id, (f64, V)> = HashMap::new();
    for silk in &ctx.board.silk {
        let bbox = silk.shape.bbox();
        if !in_region(bbox) {
            continue;
        }
        if silk.width > 0.0 && silk.width < min_width {
            thin.entry(silk.object)
                .or_insert((silk.width, silk.shape.anchor()));
        }
        for j in ctx.board.copper_near(bbox) {
            if !exposed.contains(&(silk.side, j)) {
                continue;
            }
            if silk.shape.gap(&ctx.board.copper[j].shape, 0.0).is_some() {
                over.push((
                    silk.object,
                    j,
                    meeting_point(bbox, ctx.board.copper[j].bbox),
                ));
            }
        }
    }
    let mut seen = HashSet::new();
    for (object, j, at) in over {
        let item = ctx.board.copper[j].item;
        if !seen.insert((object, item)) {
            continue;
        }
        let label = ctx.label(j);
        let owner = ctx.board.footprint(object).map_or_else(
            || "Silkscreen".to_owned(),
            |fp| format!("Silkscreen of {}", fp.designator),
        );
        ctx.report(
            "silk-over-pad",
            format!("{owner} lies on {label}"),
            at,
            vec![Target::object(object), Target::of(item)],
            Detail {
                args: vec![("owner", owner.clone()), ("item", label)],
                layer: None,
            },
        );
    }
    let mut thin: Vec<(Id, (f64, V))> = thin.into_iter().collect();
    thin.sort_by_key(|(id, _)| *id);
    for (object, (width, at)) in thin {
        ctx.report(
            "silk-width",
            format!(
                "Silkscreen line width {} is less than {} (board constraints)",
                mm(width),
                mm(min_width)
            ),
            at,
            vec![Target::object(object)],
            Detail {
                args: vec![("actual", mm(width)), ("required", mm(min_width))],
                layer: None,
            },
        );
    }
}

fn dangling(ctx: &mut Context<'_>, conn: &Connectivity, in_region: &Region<'_>) {
    let mut ends: Vec<(ItemRef, V, Option<CopperLayer>)> = Vec::new();
    let mut vias: Vec<(ItemRef, V)> = Vec::new();
    for (i, item) in ctx.board.copper.iter().enumerate() {
        if !in_region(item.bbox) {
            continue;
        }
        match item.item {
            ItemRef::Track { .. } => {
                for end in &item.anchors {
                    // The round end of the track: an end that overlaps other
                    // copper is connected, even if it stops short of its
                    // middle (as KiCad sees it).
                    let probe = Shape::disc(*end, item.shape.radius);
                    let connected = conn.touching[i].iter().any(|&j| {
                        let other = &ctx.board.copper[j as usize];
                        other.item != item.item && other.shape.gap(&probe, 1.0).is_some()
                    });
                    if !connected {
                        ends.push((item.item, *end, ctx.first_layer(item.layers)));
                    }
                }
            }
            ItemRef::Via { .. } => {
                let others: HashSet<ItemRef> = conn.touching[i]
                    .iter()
                    .map(|&j| ctx.board.copper[j as usize].item)
                    .collect();
                if others.len() < 2 {
                    vias.push((item.item, item.shape.anchor()));
                }
            }
            _ => {}
        }
    }
    for (item, at, layer) in ends {
        ctx.report(
            "dangling-track",
            "A track end is not connected".to_owned(),
            at,
            vec![Target::of(item)],
            Detail {
                args: Vec::new(),
                layer,
            },
        );
    }
    for (item, at) in vias {
        ctx.report(
            "dangling-via",
            "A via connects fewer than two items".to_owned(),
            at,
            vec![Target::of(item)],
            Detail::default(),
        );
    }
}

fn board_checks(ctx: &mut Context<'_>, conn: &Connectivity) {
    let pcb = ctx.board.pcb;
    let outline = ctx.board.outline.clone();
    if outline.rings.is_empty() && outline.open_ends.is_empty() {
        ctx.report(
            "no-outline",
            "The board has no outline".to_owned(),
            V::default(),
            Vec::new(),
            Detail::default(),
        );
    }
    for pair in outline.open_ends.chunks(2) {
        ctx.report(
            "outline-open",
            "The board outline is not closed here".to_owned(),
            pair[0],
            Vec::new(),
            Detail::default(),
        );
    }
    for wire in &conn.airwires {
        let (a, b) = (
            V::new(wire.from[0], wire.from[1]),
            V::new(wire.to[0], wire.to[1]),
        );
        let net = ctx
            .nets
            .get(&wire.net)
            .map(|n| n.name.clone())
            .unwrap_or_default();
        let (la, lb) = (ctx.describe(wire.from_item), ctx.describe(wire.to_item));
        ctx.report(
            "unrouted",
            format!("Net {net}: {la} is not connected to {lb}"),
            a.add(b).scale(0.5),
            vec![Target::of(wire.from_item), Target::of(wire.to_item)],
            Detail {
                args: vec![("net", net), ("a", la), ("b", lb)],
                layer: None,
            },
        );
    }
    for zone in &pcb.zones {
        if zone.is_pour() && zone.filled.is_empty() && zone.outline.len() >= 3 {
            let at = V::of(zone.outline[0]);
            ctx.report(
                "zone-unfilled",
                "The zone is not filled".to_owned(),
                at,
                vec![Target::object(zone.id)],
                Detail::default(),
            );
        }
    }
    let mut designators: HashMap<&str, Vec<Id>> = HashMap::new();
    for fp in &pcb.footprints {
        if !fp.designator.is_empty() {
            designators
                .entry(fp.designator.as_str())
                .or_default()
                .push(fp.id);
        }
    }
    let mut duplicates: Vec<(&str, Vec<Id>)> = designators
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .collect();
    duplicates.sort();
    for (name, ids) in duplicates {
        let at = pcb
            .footprints
            .get(ids[0])
            .map_or(V::default(), |fp| V::of(fp.at));
        ctx.report(
            "duplicate-designator",
            format!("{} footprints are called {name}", ids.len()),
            at,
            ids.into_iter().map(Target::object).collect(),
            Detail {
                args: vec![("designator", name.to_owned())],
                layer: None,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, pad, track};
    use ew_model::layer::Layer;
    use ew_model::pcb::{BoardShape, Net, Via, Zone, ZoneFill};
    use ew_model::shape::Geometry;
    use ew_model::units::um;

    fn outline(pcb: &mut Pcb, w: i64, h: i64) {
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-5, -5),
                end: Point::mm(w, h),
            },
            width: um(100),
            filled: false,
        });
    }

    fn codes(report: &Report) -> Vec<&str> {
        report.findings.iter().map(|f| f.code.as_str()).collect()
    }

    fn nets(pcb: &mut Pcb) -> (Id, Id) {
        let (gnd, vcc) = (Id::random(), Id::random());
        for (id, name) in [(gnd, "GND"), (vcc, "VCC")] {
            pcb.nets.insert(Net {
                id,
                name: name.into(),
                class: String::new(),
            });
        }
        (gnd, vcc)
    }

    #[test]
    fn a_routed_board_is_clean() {
        let mut pcb = board_with(Vec::new());
        let (gnd, _) = nets(&mut pcb);
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut fp_obj = pcb.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![
            pad("1", Point::mm(0, 0), Some(gnd)),
            pad("2", Point::mm(10, 0), Some(gnd)),
        ];
        pcb.footprints.insert(fp_obj);
        outline(&mut pcb, 20, 10);
        pcb.tracks.insert(track(
            gnd,
            Point::mm(0, 0),
            Point::mm(10, 0),
            CopperLayer::Top,
        ));
        let report = check(&pcb, None, &Options::default());
        assert!(report.findings.is_empty(), "{:#?}", report.findings);
    }

    #[test]
    fn tracks_must_carry_the_current_of_their_net() {
        let mut pcb = board_with(Vec::new());
        let (gnd, vcc) = nets(&mut pcb);
        outline(&mut pcb, 40, 20);
        // 2 A on VCC: 0.25 mm is far too narrow, 1.5 mm is enough.
        let mut wide = track(vcc, Point::mm(0, 10), Point::mm(20, 10), CopperLayer::Top);
        wide.width = um(1_500);
        pcb.tracks.insert(wide);
        pcb.tracks.insert(track(
            vcc,
            Point::mm(20, 10),
            Point::mm(30, 10),
            CopperLayer::Top,
        ));
        pcb.tracks.insert(track(
            gnd,
            Point::mm(0, 0),
            Point::mm(30, 0),
            CopperLayer::Top,
        ));
        for net in pcb
            .nets
            .iter()
            .filter(|n| n.name == "VCC")
            .map(|n| n.id)
            .collect::<Vec<_>>()
        {
            let mut n = pcb.nets.get(net).unwrap().clone();
            n.class = "Supply".into();
            pcb.nets.insert(n);
        }
        let mut rules = Rules::new(Id::random(), "Rules");
        rules.net_classes.push(ew_model::rules::NetClass {
            name: "Supply".into(),
            current: 2_000,
            ..ew_model::rules::NetClass::power_class()
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        let hot: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.code == "track-current")
            .collect();
        assert_eq!(hot.len(), 1, "{:#?}", report.findings);
        assert_eq!(hot[0].args["actual"], "0.25 mm");
        assert_eq!(hot[0].args["current"], "2 A");
        assert!(hot[0].message.contains("Supply"), "{}", hot[0].message);
        // A custom rule for the short piece: 0.1 A is fine on 0.25 mm.
        rules.custom.push(ew_model::rules::CustomRule {
            name: "branch".into(),
            enabled: true,
            condition: "A.width < 0.3mm".into(),
            constraints: ew_model::rules::RuleConstraints {
                current: Some(100),
                ..ew_model::rules::RuleConstraints::default()
            },
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        assert!(
            !codes(&report).contains(&"track-current"),
            "{:?}",
            codes(&report)
        );
        // A higher allowed temperature rise also lets it pass.
        rules.custom.clear();
        rules.constraints.max_temperature_rise = 200;
        let report = check(&pcb, Some(&rules), &Options::default());
        assert!(!codes(&report).contains(&"track-current"));
    }

    #[test]
    fn rules_can_spare_the_courtyard_of_a_part() {
        let mut pcb = board_with(Vec::new());
        let (gnd, _) = nets(&mut pcb);
        outline(&mut pcb, 40, 20);
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut part = pcb.footprints.get(fp).unwrap().clone();
        part.graphics.push(ew_model::pcb::Graphic {
            layer: Layer::Courtyard(Side::Top),
            geometry: Geometry::Rect {
                start: Point::mm(-2, -2),
                end: Point::mm(2, 2),
            },
            width: um(50),
            filled: false,
        });
        pcb.footprints.insert(part);
        // A thin track from inside the courtyard of U1 and one far away.
        for (start, end) in [
            (Point::mm(0, 0), Point::mm(5, 0)),
            (Point::mm(20, 10), Point::mm(30, 10)),
        ] {
            pcb.tracks.insert(track(gnd, start, end, CopperLayer::Top));
        }
        let mut rules = Rules::new(Id::random(), "Rules");
        rules.custom.push(ew_model::rules::CustomRule {
            name: "supply".into(),
            enabled: true,
            condition: "A.net == 'GND' && !A.intersectsCourtyard('U1')".into(),
            constraints: ew_model::rules::RuleConstraints {
                track_width_min: Some(um(400)),
                ..ew_model::rules::RuleConstraints::default()
            },
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        let thin: Vec<Point> = report
            .findings
            .iter()
            .filter(|f| f.code == "track-width")
            .map(|f| f.at)
            .collect();
        assert_eq!(thin.len(), 1, "{:?}", report.findings);
        assert!(thin[0].x >= Point::mm(20, 0).x, "{thin:?}");
    }

    #[test]
    fn track_ends_whose_copper_overlaps_are_connected() {
        let mut pcb = board_with(Vec::new());
        let (gnd, _) = nets(&mut pcb);
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut fp_obj = pcb.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![
            pad("1", Point::mm(0, 0), Some(gnd)),
            pad("2", Point::mm(10, 0), Some(gnd)),
        ];
        pcb.footprints.insert(fp_obj);
        outline(&mut pcb, 20, 10);
        // 0.25 mm and 0.15 mm wide: the ends are 0.18 mm apart, so the round
        // ends overlap, but neither end lies on the other track.
        pcb.tracks.insert(track(
            gnd,
            Point::mm(0, 0),
            Point::mm(5, 0),
            CopperLayer::Top,
        ));
        let mut thin = track(
            gnd,
            Point::new(5_100_000, 150_000),
            Point::new(10_000_000, 150_000),
            CopperLayer::Top,
        );
        thin.width = um(150);
        pcb.tracks.insert(thin);
        // A stub that really ends in the air.
        pcb.tracks.insert(track(
            gnd,
            Point::mm(10, 0),
            Point::mm(10, 5),
            CopperLayer::Top,
        ));
        let report = check(&pcb, None, &Options::default());
        let dangling: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.code == "dangling-track")
            .map(|f| f.at)
            .collect();
        assert_eq!(dangling, [Point::mm(10, 5)]);
    }

    #[test]
    fn problems_are_found() {
        let mut pcb = board_with(Vec::new());
        let (gnd, vcc) = nets(&mut pcb);
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut fp_obj = pcb.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![
            pad("1", Point::mm(0, 0), Some(gnd)),
            pad("2", Point::mm(10, 0), Some(gnd)),
            pad("3", Point::mm(0, 3), Some(vcc)),
            pad("4", Point::mm(10, 5), Some(vcc)),
        ];
        pcb.footprints.insert(fp_obj);
        outline(&mut pcb, 20, 10);
        // Too thin, and 0.1 mm away from the VCC pad (edge at y = 2.5 mm).
        let mut thin = track(gnd, Point::mm(0, 0), Point::mm(10, 0), CopperLayer::Top);
        thin.width = um(100);
        thin.start = Point::new(0, 0);
        thin.end = Point::new(10_000_000, 0);
        pcb.tracks.insert(thin);
        let mut close = track(gnd, Point::mm(10, 0), Point::mm(10, 0), CopperLayer::Top);
        close.start = Point::new(10_000_000, 0);
        close.end = Point::new(300_000, 2_200_000);
        pcb.tracks.insert(close);
        // A via too small, at the board edge, connected to nothing else.
        pcb.vias.insert(Via {
            id: Id::random(),
            at: Point::new(19_900_000, 5_000_000),
            diameter: um(400),
            drill: um(250),
            net: Some(vcc),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        });
        pcb.zones.insert(Zone {
            id: Id::random(),
            name: "GND".into(),
            net: Some(gnd),
            layers: vec![CopperLayer::Bottom],
            outline: vec![Point::mm(0, 0), Point::mm(5, 0), Point::mm(5, 5)],
            holes: Vec::new(),
            priority: 0,
            keepout: None,
            fill: ZoneFill::default(),
            filled: Vec::new(),
            teardrop: false,
            flex: None,
        });
        let report = check(&pcb, None, &Options::default());
        let codes = codes(&report);
        for code in [
            "track-width",
            "clearance",
            "via-diameter",
            "via-drill",
            "annular-ring",
            "copper-to-edge",
            "dangling-via",
            "zone-unfilled",
            "unrouted",
        ] {
            assert!(codes.contains(&code), "{code} missing in {codes:?}");
        }
        let clearance = report
            .findings
            .iter()
            .find(|f| f.code == "clearance")
            .unwrap();
        assert_eq!(clearance.args["required"], "0.2 mm");
        assert_eq!(clearance.layer.as_deref(), Some("cu.top"));
        // Accepting a finding keeps it but stops counting it.
        let errors = report.counts.errors;
        pcb.drc_exclusions.push(clearance.key.clone());
        let again = check(&pcb, None, &Options::default());
        assert_eq!(again.counts.errors, errors - 1);
        assert_eq!(again.counts.excluded, 1);
        // Severities follow the settings.
        let mut rules = Rules::new(Id::random(), "Rules");
        rules
            .drc
            .severities
            .insert("dangling-via".into(), ErcSeverity::Ignore);
        let quiet = check(&pcb, Some(&rules), &Options::default());
        assert!(!quiet.findings.iter().any(|f| f.code == "dangling-via"));
        // A short.
        pcb.tracks.insert(track(
            vcc,
            Point::mm(10, -2),
            Point::mm(10, 2),
            CopperLayer::Top,
        ));
        let shorted = check(&pcb, None, &Options::default());
        assert!(shorted.findings.iter().any(|f| f.code == "short"));
    }

    #[test]
    fn region_checks_merge_with_the_previous_report() {
        let mut pcb = board_with(Vec::new());
        let (gnd, vcc) = nets(&mut pcb);
        outline(&mut pcb, 40, 10);
        pcb.tracks.insert(track(
            gnd,
            Point::mm(0, 0),
            Point::mm(10, 0),
            CopperLayer::Top,
        ));
        pcb.tracks.insert(track(
            vcc,
            Point::new(0, 300_000),
            Point::new(10_000_000, 300_000),
            CopperLayer::Top,
        ));
        let full = check(&pcb, None, &Options::default());
        assert_eq!(
            full.findings
                .iter()
                .filter(|f| f.code == "clearance")
                .count(),
            1
        );
        // Move the VCC track away and check only around it.
        let id = pcb.tracks.iter().find(|t| t.net == Some(vcc)).unwrap().id;
        let mut moved = pcb.tracks.get(id).unwrap().clone();
        let old = BBox::of(V::of(moved.start)).with(V::of(moved.end));
        moved.start.y = 5_000_000;
        moved.end.y = 5_000_000;
        let new = BBox::of(V::of(moved.start)).with(V::of(moved.end));
        pcb.tracks.insert(moved);
        let region = old.union(new);
        let fresh = check(
            &pcb,
            None,
            &Options {
                region: Some(region),
                ..Options::default()
            },
        );
        let merged = merge(full, fresh, region, 200_000.0);
        assert!(!merged.findings.iter().any(|f| f.code == "clearance"));
    }

    #[test]
    fn findings_beyond_the_listing_limit_are_counted() {
        let hidden = vec![Hidden {
            code: "clearance".into(),
            severity: ErcSeverity::Error,
            count: 5,
            at: Vec::new(),
        }];
        let counts = count(&[], &hidden, 2);
        assert_eq!((counts.errors, counts.warnings, counts.unrouted), (5, 0, 2));
        // A region check keeps the hidden ones of the full check.
        let previous = Report {
            hidden: hidden.clone(),
            ..Report::default()
        };
        let merged = merge(
            previous,
            Report::default(),
            BBox::of(V::new(0.0, 0.0)).grow(1e6),
            0.0,
        );
        assert_eq!(merged.counts.errors, 5);
        assert_eq!(merged.hidden, hidden);
        // With their places, those in the region give way to the new check.
        let placed = vec![Hidden {
            code: "clearance".into(),
            severity: ErcSeverity::Error,
            count: 3,
            at: vec![
                (Point::mm(0, 0), 1),
                (Point::mm(10, 0), 2),
                (Point::mm(20, 0), 3),
            ],
        }];
        let previous = Report {
            hidden: placed,
            ..Report::default()
        };
        let merged = merge(
            previous,
            Report::default(),
            BBox::of(V::new(0.0, 0.0)).grow(1e6),
            0.0,
        );
        assert_eq!(merged.counts.errors, 2);
        assert_eq!(
            merged.hidden[0].at,
            [(Point::mm(10, 0), 2), (Point::mm(20, 0), 3)]
        );
    }

    #[test]
    fn creepage_goes_around_a_slot() {
        let mut pcb = board_with(vec![]);
        outline(&mut pcb, 40, 40);
        let (gnd, vcc) = nets(&mut pcb);
        // Two tracks 3 mm apart (centre to centre).
        pcb.tracks.insert(track(
            gnd,
            Point::mm(10, 10),
            Point::mm(10, 30),
            CopperLayer::Top,
        ));
        pcb.tracks.insert(track(
            vcc,
            Point::mm(13, 10),
            Point::mm(13, 30),
            CopperLayer::Top,
        ));
        let mut rules = Rules::new(Id::random(), "Rules");
        rules.custom.push(ew_model::rules::CustomRule {
            name: "mains".into(),
            enabled: true,
            condition: String::new(),
            constraints: ew_model::rules::RuleConstraints {
                creepage: Some(um(6_000)),
                ..ew_model::rules::RuleConstraints::default()
            },
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        let creepage = report
            .findings
            .iter()
            .find(|f| f.code == "creepage")
            .unwrap_or_else(|| panic!("{:?}", codes(&report)));
        assert_eq!(creepage.args["required"], "6 mm");
        assert!(creepage.message.contains("mains"));
        // A milled slot between them, longer than the tracks: the path goes
        // around its ends and is long enough.
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::new(um(11_200), um(4_000)),
                end: Point::new(um(11_800), um(36_000)),
            },
            width: um(100),
            filled: false,
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        assert!(
            !codes(&report).contains(&"creepage"),
            "{:?}",
            codes(&report)
        );
        // A short slot does not help enough.
        let slot = pcb
            .shapes
            .iter()
            .find(|s| matches!(s.geometry, Geometry::Rect { start, .. } if start.x == um(11_200)))
            .map_or_else(|| panic!("the slot"), |s| s.id);
        pcb.shapes.remove(slot);
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::new(um(11_200), um(18_000)),
                end: Point::new(um(11_800), um(22_000)),
            },
            width: um(100),
            filled: false,
        });
        let report = check(&pcb, Some(&rules), &Options::default());
        assert!(codes(&report).contains(&"creepage"));
    }

    #[test]
    fn vias_in_pads_must_be_filled_and_capped() {
        let net = Id::random();
        let mut pcb = board_with(vec![(Point::mm(5, 5), Some(net))]);
        outline(&mut pcb, 30, 30);
        // board_with places the pad at the footprint origin + (5, 5).
        let fp = pcb
            .footprints
            .iter()
            .next()
            .map_or_else(|| panic!("a footprint"), |f| f.id);
        let centre = pcb
            .footprints
            .get(fp)
            .map(|f| f.at + f.pads[0].at)
            .unwrap_or_default();
        let via = Via {
            id: Id::random(),
            at: centre,
            diameter: um(400),
            drill: um(200),
            net: Some(net),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        };
        let id = via.id;
        pcb.vias.insert(via);
        let report = check(&pcb, None, &Options::default());
        let finding = report.findings.iter().find(|f| f.code == "via-in-pad");
        assert!(finding.is_some(), "{:?}", codes(&report));
        assert_eq!(finding.map(|f| f.severity), Some(ErcSeverity::Warning));
        // Filled and capped: fine.
        if let Some(via) = pcb.vias.get_mut(id) {
            via.fill = Some(ew_model::pcb::ViaFill::FilledCapped);
        }
        let report = check(&pcb, None, &Options::default());
        assert!(!codes(&report).contains(&"via-in-pad"));
    }

    #[test]
    fn padstacks_give_each_layer_its_copper() {
        use ew_model::pcb::{PadLayerShape, PadShape, PadStackLayers};
        let mut pcb = board_with(vec![(Point::mm(0, 0), None)]);
        let fp = pcb
            .footprints
            .iter()
            .next()
            .map_or_else(|| panic!("a footprint"), |f| f.id);
        if let Some(f) = pcb.footprints.get_mut(fp) {
            let pad = &mut f.pads[0];
            pad.layers = vec![ew_model::layer::LayerSpec::AllCopper];
            pad.size = ew_model::units::Size::new(um(2_000), um(2_000));
            pad.stack = vec![PadLayerShape {
                layers: PadStackLayers::Back,
                shape: PadShape::Circle,
                size: ew_model::units::Size::new(um(1_000), um(1_000)),
            }];
        }
        let board = Board::new(&pcb);
        let pads: Vec<&CopperItem> = board
            .copper
            .iter()
            .filter(|c| matches!(c.item, ItemRef::Pad { .. }))
            .collect();
        assert_eq!(pads.len(), 2, "top and bottom");
        let widths: Vec<f64> = pads.iter().map(|c| c.bbox.max.x - c.bbox.min.x).collect();
        assert!(widths.iter().any(|w| (w - 2e6).abs() < 1.0), "{widths:?}");
        assert!(widths.iter().any(|w| (w - 1e6).abs() < 1.0), "{widths:?}");
    }
}
