//! The `pcb.*` methods of the layout editor: design rules check, zone
//! filling, ratsnest and the design rules. The logic lives in `ew-pcb`;
//! this module finds the documents and turns results into change requests.

use std::collections::{BTreeMap, HashMap};

use ew_model::document::{Document, DocumentKind};
use ew_model::id::Id;
use ew_model::object::Object;
use ew_model::pcb::{FootprintInstance, Pcb};
use ew_model::project::Project;
use ew_model::rules::{DRC_CHECKS, DrcSettings, ErcSeverity, Rules, RulesProps};
use ew_pcb::drc::{self, Report};
use ew_pcb::geom::{BBox, V};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::change::Request;
use crate::error::{EngineError, ErrorCode};

/// History labels of the board methods.
pub mod labels {
    /// `pcb.fillZones`.
    pub const FILL: &str = "fill-zones";
    /// `pcb.unfillZones`.
    pub const UNFILL: &str = "unfill-zones";
    /// `pcb.setRules`.
    pub const RULES: &str = "design-rules";
    /// `pcb.exclude`.
    pub const EXCLUDE: &str = "drc-exclusions";
    /// `pcb.syncApply`.
    pub const UPDATE_BOARD: &str = "update-board";
    /// `pcb.backApply`.
    pub const UPDATE_SCHEMATIC: &str = "update-schematic";
    /// `pcb.place`.
    pub const PLACE: &str = "place-footprint";
    /// `pcb.addTracks`.
    pub const ROUTE: &str = "route";
    /// `pcb.applyPreset`.
    pub const PRESET: &str = "board-preset";
    /// `pcb.importDxf`.
    pub const DXF: &str = "import-dxf";
    /// `pcb.addImage`.
    pub const IMAGE: &str = "add-image";
    /// `pcb.addDimension`.
    pub const DIMENSION: &str = "add-dimension";
    /// `pcb.addRoom`.
    pub const ROOM: &str = "add-room";
    /// `pcb.placeInRoom`.
    pub const PLACE_IN_ROOM: &str = "place-in-room";
    /// `pcb.roomsFromSheets`.
    pub const ROOMS_FROM_SHEETS: &str = "rooms-from-sheets";
    /// `pcb.addQrCode`.
    pub const QR_CODE: &str = "add-qr-code";
    /// `pcb.importSession`.
    pub const SESSION: &str = "import-session";
    /// `pcb.importGerbers`.
    pub const GERBER: &str = "import-gerber";
    /// `pcb.tuneLength`.
    pub const TUNE: &str = "tune-length";
    /// `pcb.matchLengths`.
    pub const MATCH: &str = "match-lengths";
    /// `pcb.teardrops`.
    pub const TEARDROPS: &str = "teardrops";
    /// `pcb.teardrops` with `remove`.
    pub const REMOVE_TEARDROPS: &str = "remove-teardrops";
    /// `pcb.widenTracks`.
    pub const WIDEN: &str = "widen-tracks";
    /// `pcb.placeDesignators`.
    pub const DESIGNATORS: &str = "place-designators";
    /// `pcb.stitch`.
    pub const STITCH: &str = "stitch-vias";
    /// `pcb.stitch` with `remove`.
    pub const REMOVE_STITCH: &str = "remove-stitching";
    /// `pcb.copyChannel`.
    pub const COPY_CHANNEL: &str = "copy-channel";
    /// `pcb.fanout`.
    pub const FANOUT: &str = "fanout";
    /// `pcb.roundCorners`.
    pub const ROUND_CORNERS: &str = "round-corners";
    /// `pcb.paste`.
    pub const PASTE: &str = "paste";
    /// `pcb.roundCorners` with `sharpen`.
    pub const SHARPEN_CORNERS: &str = "sharpen-corners";

    /// The label of a `pcb.edit` operation.
    #[must_use]
    pub const fn edit(op: &ew_pcb::edit::BoardEdit) -> &'static str {
        use ew_pcb::edit::BoardEdit;
        match op {
            BoardEdit::Move { .. } => "move",
            BoardEdit::Rotate { .. } => "rotate",
            BoardEdit::Flip { .. } => "flip",
            BoardEdit::Delete { .. } => "delete",
            BoardEdit::Lock { .. } => "lock",
            BoardEdit::Align { .. } => "align",
            BoardEdit::Distribute { .. } => "distribute",
            BoardEdit::SetLayer { .. } => "set-layer",
            BoardEdit::SetWidth { .. } => "set-width",
            BoardEdit::SetNet { .. } => "set-net",
            BoardEdit::DragTrack { .. } => "drag-track",
            BoardEdit::Group { .. } => "group",
            BoardEdit::Ungroup { .. } => "ungroup",
        }
    }
}

/// What a method does.
pub enum Outcome {
    /// A reply without changes.
    Read(Value),
    /// Requests to commit as one undo step, and the reply to add to the
    /// commit result.
    Commit {
        /// History label.
        label: &'static str,
        /// Requests.
        requests: Vec<Request>,
        /// Extra reply fields.
        reply: Value,
    },
}

/// The last design rules check of every board, for online checks of a
/// region.
#[derive(Debug, Default)]
pub struct DrcCache {
    reports: HashMap<Id, Report>,
    /// The connectivity of the last check of every board, for the next.
    memory: HashMap<Id, ew_pcb::connectivity::Memory>,
    /// Findings of the enclosure check for the next `pcb.drc` (computed by
    /// the engine, which holds the meshes).
    pub mechanical: Vec<drc::Finding>,
}

impl DrcCache {
    /// Forgets every report (a project was opened or closed).
    pub fn clear(&mut self) {
        self.reports.clear();
        self.memory.clear();
        self.mechanical.clear();
    }
}

fn parse<T: DeserializeOwned>(params: &Value) -> Result<T, EngineError> {
    let value = if params.is_null() {
        Value::Object(Map::new())
    } else {
        params.clone()
    };
    serde_json::from_value(value).map_err(|error| EngineError::invalid_params(error.to_string()))
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value, EngineError> {
    serde_json::to_value(value).map_err(EngineError::internal)
}

/// The board with this id.
pub(crate) fn board(project: &Project, doc: Id) -> Result<&Pcb, EngineError> {
    match project.document(doc) {
        Some(Document::Pcb(pcb)) => Ok(pcb),
        Some(_) => Err(EngineError::invalid_params(format!("{doc} is not a board"))),
        None => Err(EngineError::not_found(format!("no document {doc}"))),
    }
}

/// The first rules document of the project.
pub(crate) fn rules(project: &Project) -> Option<(Id, &Rules)> {
    let entry = project.documents_of(DocumentKind::Rules).next()?;
    match project.document(entry.id) {
        Some(Document::Rules(rules)) => Some((entry.id, rules)),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DrcParams {
    doc: Id,
    /// Only check this area (`[x0, y0, x1, y1]` in nm), merged with the
    /// previous report of the board.
    #[serde(default)]
    region: Option<[i64; 4]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ZonesParams {
    doc: Id,
    #[serde(default)]
    zones: Option<Vec<Id>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DocParams {
    #[serde(default)]
    doc: Option<Id>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetRulesParams {
    props: RulesProps,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImpedanceParams {
    doc: Id,
    /// Rules that are still being edited (instead of the saved ones).
    #[serde(default)]
    rules: Option<RulesProps>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ValidateParams {
    condition: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SyncParams {
    doc: Id,
    /// Indices of the changes to apply (all if missing).
    #[serde(default)]
    changes: Option<Vec<usize>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProbeParams {
    doc: Id,
    #[serde(default)]
    symbols: Vec<Id>,
    #[serde(default)]
    footprints: Vec<Id>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CopyParams {
    doc: Id,
    ids: Vec<Id>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PasteParams {
    doc: Id,
    objects: Vec<Object>,
    /// Added to every position (nm).
    #[serde(default)]
    offset: ew_model::units::Point,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditParams {
    doc: Id,
    #[serde(flatten)]
    edit: ew_pcb::edit::BoardEdit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlaceParams {
    doc: Id,
    footprint: String,
    at: ew_model::units::Point,
    #[serde(default)]
    rotation: ew_model::units::Angle,
    #[serde(default)]
    side: ew_model::layer::Side,
    #[serde(default)]
    designator: Option<String>,
    #[serde(default)]
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RouteStartParams {
    doc: Id,
    at: [f64; 2],
    layer: ew_model::layer::CopperLayer,
    /// Also find the other net of a differential pair and where it begins.
    #[serde(default)]
    pair: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RoutePairParams {
    doc: Id,
    layer: ew_model::layer::CopperLayer,
    net: Id,
    partner: Id,
    width: f64,
    gap: f64,
    start: [f64; 2],
    partner_start: [f64; 2],
    /// The centre line fixed so far.
    #[serde(default)]
    centre: Vec<[f64; 2]>,
    target: [f64; 2],
    #[serde(default)]
    diagonal_first: bool,
    #[serde(default)]
    corners: ew_pcb::route::Corners,
}

/// One track of a bus: its net and where it begins.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BusMember {
    #[serde(default)]
    net: Option<Id>,
    start: [f64; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RouteBusParams {
    doc: Id,
    layer: ew_model::layer::CopperLayer,
    members: Vec<BusMember>,
    width: f64,
    /// Gap between the tracks (default: the largest clearance between
    /// their nets).
    #[serde(default)]
    spacing: Option<f64>,
    /// The centre line fixed so far.
    #[serde(default)]
    centre: Vec<[f64; 2]>,
    target: [f64; 2],
    #[serde(default)]
    diagonal_first: bool,
    #[serde(default)]
    corners: ew_pcb::route::Corners,
}

/// The tracks of the other net of a differential pair, added together with
/// the route.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PairTracks {
    net: Id,
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RouteParams {
    doc: Id,
    layer: ew_model::layer::CopperLayer,
    #[serde(default)]
    net: Option<Id>,
    width: f64,
    start: [f64; 2],
    target: [f64; 2],
    #[serde(default)]
    diagonal_first: bool,
    /// `"45"` (default: only 45° bends) or `"90"` (right angles allowed).
    #[serde(default)]
    corners: ew_pcb::route::Corners,
    /// Direction of the segment that ends at the start.
    #[serde(default)]
    previous: Option<[f64; 2]>,
    /// Check whether a via of this diameter fits at the end.
    #[serde(default)]
    via: Option<f64>,
    /// The layers of that via (default: through the board).
    #[serde(default)]
    via_layers: Option<[ew_model::layer::CopperLayer; 2]>,
    /// `walkaround` (default) or `shove`: push the tracks of other nets
    /// aside.
    #[serde(default)]
    mode: RouteMode,
    /// Segments already fixed on this route (they push too).
    #[serde(default)]
    fixed: Vec<Segment>,
    /// Vias already placed on this route.
    #[serde(default)]
    vias: Vec<NewVia>,
    /// Round the corners with arcs of this radius: the reply's `drawn`
    /// holds the rounded path.
    #[serde(default)]
    arc_radius: Option<f64>,
    /// With `arcRadius`: the fixed points on this layer that run into the
    /// start, so the corner between them and the new path is rounded too.
    #[serde(default)]
    lead: Vec<[f64; 2]>,
}

/// How a route deals with the tracks of other nets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RouteMode {
    /// Around them.
    #[default]
    Walkaround,
    /// Push them aside.
    Shove,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImpedanceCalcParams {
    doc: Id,
    layer: ew_model::layer::CopperLayer,
    #[serde(default)]
    differential: bool,
    width: f64,
    #[serde(default)]
    gap: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TuneParams {
    doc: Id,
    track: Id,
    /// How much longer the net gets (nm) …
    #[serde(default)]
    extra: Option<f64>,
    /// … or the length the net should get.
    #[serde(default)]
    length: Option<f64>,
    #[serde(default)]
    spacing: Option<f64>,
    #[serde(default)]
    amplitude: Option<f64>,
    #[serde(default)]
    side: ew_pcb::length::MeanderSide,
    /// Change the board (otherwise only show the result).
    #[serde(default)]
    apply: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MatchParams {
    doc: Id,
    #[serde(default)]
    spacing: Option<f64>,
    #[serde(default)]
    amplitude: Option<f64>,
    #[serde(default)]
    side: ew_pcb::length::MeanderSide,
    #[serde(default)]
    apply: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CopyChannelParams {
    doc: Id,
    /// The repeated sheet.
    sheet: Id,
    /// The instance whose layout is copied.
    from: String,
    /// The instances that get it (all others by default).
    #[serde(default)]
    to: Option<Vec<String>>,
    /// Copy the tracks and vias too.
    #[serde(default = "yes")]
    routing: bool,
    #[serde(default)]
    apply: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StitchParams {
    doc: Id,
    /// Stitch this zone …
    #[serde(default)]
    zone: Option<Id>,
    /// … or fence these tracks.
    #[serde(default)]
    tracks: Vec<Id>,
    /// The net of the vias (a zone's own net by default).
    #[serde(default)]
    net: Option<Id>,
    #[serde(default)]
    pitch: Option<f64>,
    #[serde(default)]
    diameter: Option<f64>,
    #[serde(default)]
    drill: Option<f64>,
    /// Fence: from the track's edge to the via's edge.
    #[serde(default)]
    gap: Option<f64>,
    #[serde(default)]
    staggered: bool,
    /// Remove the free vias of the net there instead.
    #[serde(default)]
    remove: bool,
    #[serde(default)]
    apply: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DesignatorParams {
    doc: Id,
    /// Only these footprints (empty: every part with a hidden designator).
    #[serde(default)]
    footprints: Vec<Id>,
    /// Only report what would change.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct WidenParams {
    doc: Id,
    /// Net name patterns (empty: every net).
    #[serde(default)]
    nets: Vec<String>,
    /// Only report what would change.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TeardropParams {
    doc: Id,
    /// Remove the teardrops instead of making them.
    #[serde(default)]
    remove: bool,
    /// Settings to use and keep in the design rules.
    #[serde(default)]
    settings: Option<ew_model::rules::TeardropSettings>,
}

/// The shape of meanders; missing values come from the track and its class.
struct MeanderParams {
    spacing: Option<f64>,
    amplitude: Option<f64>,
    side: ew_pcb::length::MeanderSide,
}

impl MeanderParams {
    fn options(&self, base: ew_pcb::length::MeanderOptions) -> ew_pcb::length::MeanderOptions {
        ew_pcb::length::MeanderOptions {
            spacing: self.spacing.filter(|s| *s > 0.0).unwrap_or(base.spacing),
            max_amplitude: self
                .amplitude
                .filter(|a| *a > 0.0)
                .unwrap_or(base.max_amplitude),
            side: self.side,
        }
    }

    const fn is_set(&self) -> bool {
        self.spacing.is_some()
            || self.amplitude.is_some()
            || !matches!(self.side, ew_pcb::length::MeanderSide::Auto)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ViaFitsParams {
    doc: Id,
    #[serde(default)]
    net: Option<Id>,
    at: [f64; 2],
    diameter: f64,
    /// First and last layer (default: through the board).
    #[serde(default)]
    layers: Option<[ew_model::layer::CopperLayer; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Segment {
    layer: ew_model::layer::CopperLayer,
    points: Vec<ew_model::units::Point>,
    /// Its own track width (an impedance profile sets one per layer);
    /// otherwise the width of the request.
    #[serde(default)]
    width: Option<ew_model::units::Nm>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewVia {
    at: ew_model::units::Point,
    diameter: ew_model::units::Nm,
    drill: ew_model::units::Nm,
    #[serde(default)]
    from: Option<ew_model::layer::CopperLayer>,
    #[serde(default)]
    to: Option<ew_model::layer::CopperLayer>,
    /// A laser-drilled microvia.
    #[serde(default)]
    micro: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddTracksParams {
    doc: Id,
    #[serde(default)]
    net: Option<Id>,
    width: ew_model::units::Nm,
    #[serde(default)]
    segments: Vec<Segment>,
    #[serde(default)]
    vias: Vec<NewVia>,
    /// `shove` pushes the tracks of other nets aside, as the preview did.
    #[serde(default)]
    mode: RouteMode,
    /// The bends the pushed tracks may have (default `"45"`).
    #[serde(default)]
    corners: ew_pcb::route::Corners,
    /// The other net of a differential pair with its own segments.
    #[serde(default)]
    pair: Option<PairTracks>,
    /// The other tracks of a bus, each with its net.
    #[serde(default)]
    bus: Vec<PairTracks>,
    /// Round the corners of the segments with arcs of this radius (where
    /// the rules leave room).
    #[serde(default)]
    arc_radius: Option<ew_model::units::Nm>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FanoutParams {
    doc: Id,
    footprints: Vec<Id>,
    #[serde(default)]
    style: ew_pcb::fanout::Style,
    #[serde(default)]
    via: ew_pcb::fanout::ViaKind,
    #[serde(default)]
    diameter: Option<ew_model::units::Nm>,
    #[serde(default)]
    drill: Option<ew_model::units::Nm>,
    #[serde(default)]
    width: Option<ew_model::units::Nm>,
    /// Thermal vias in an exposed pad (default on).
    #[serde(default = "yes")]
    thermal: bool,
    #[serde(default)]
    apply: bool,
}

/// Which tracks `pcb.roundCorners` works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CornerScope {
    /// The tracks named.
    #[default]
    Selection,
    /// Every track of the nets of the tracks named.
    Nets,
    /// Every track of the board.
    Board,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RoundCornersParams {
    doc: Id,
    #[serde(default)]
    ids: Vec<Id>,
    #[serde(default)]
    scope: CornerScope,
    /// Radius of the arcs (not needed with `sharpen`).
    #[serde(default)]
    radius: Option<ew_model::units::Nm>,
    /// Turn arcs back into corners.
    #[serde(default)]
    sharpen: bool,
    /// Change the board (otherwise only the preview).
    #[serde(default)]
    apply: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PresetParams {
    doc: Id,
    preset: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DxfPreviewParams {
    path: String,
    #[serde(default)]
    scale: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomParams {
    doc: Id,
    name: String,
    outline: Vec<ew_model::units::Point>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceInRoomParams {
    doc: Id,
    room: Id,
    ids: Vec<Id>,
    /// Gap between parts (default 1 mm).
    #[serde(default)]
    gap: Option<ew_model::units::Nm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomsFromSheetsParams {
    doc: Id,
    #[serde(default)]
    gap: Option<ew_model::units::Nm>,
}

/// Footprints in designator order (`R2` before `R10`).
fn by_designator(mut list: Vec<&FootprintInstance>) -> Vec<&FootprintInstance> {
    list.sort_by(|a, b| ew_schematic::connectivity::natural_cmp(&a.designator, &b.designator));
    list
}

/// Requests that move footprints to new origins.
fn moves(doc: Id, pcb: &Pcb, placed: &[(Id, ew_model::units::Point)]) -> Vec<Request> {
    placed
        .iter()
        .filter_map(|(id, at)| {
            let fp = pcb.footprints.get(*id)?;
            (fp.at != *at).then(|| Request::Update {
                doc,
                object: Object::Footprint(FootprintInstance {
                    at: *at,
                    ..fp.clone()
                }),
            })
        })
        .collect()
}

/// The area of a room parts go into: below the band of its name, with room
/// for the designators above the parts (board y up).
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn below_label(room: &ew_model::pcb::Room, r: ew_model::units::Rect) -> (V, V) {
    let band = room.label_size() * 3.0;
    let top = (r.max.y as f64 - band).max(r.min.y as f64);
    (V::of(r.min), V::new(r.max.x as f64, top))
}

/// One room per schematic sheet for the parts that are neither on the board
/// (inside its outline) nor in a room yet, each packed into its room; the new rooms go
/// in a row below the board. A room named like a sheet is used as it is.
#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "grouping, sizing and placing in one pass"
)]
fn rooms_from_sheets(
    project: &Project,
    params: &RoomsFromSheetsParams,
) -> Result<Outcome, EngineError> {
    let pcb = board(project, params.doc)?;
    let gap = params.gap.unwrap_or(1_000_000).max(0) as f64;
    let margin = 1_500_000.0;
    // The sheet of every part.
    let mut sheet_of: HashMap<Id, String> = HashMap::new();
    for doc in project.documents.values() {
        if let Document::Schematic(sheet) = doc {
            for symbol in &sheet.symbols {
                if let Some(component) = symbol.component {
                    sheet_of
                        .entry(component)
                        .or_insert_with(|| sheet.name.clone());
                }
            }
        }
    }
    let outline = pcb.outline_bounds();
    let on_board = |fp: &FootprintInstance| {
        outline.is_some_and(|r| {
            fp.at.x >= r.min.x && fp.at.x <= r.max.x && fp.at.y >= r.min.y && fp.at.y <= r.max.y
        })
    };
    let mut groups: BTreeMap<String, Vec<&FootprintInstance>> = BTreeMap::new();
    let in_room = |fp: &FootprintInstance| {
        pcb.rooms
            .iter()
            .any(|room| ew_pcb::edit::inside_polygon(&room.outline, fp.at))
    };
    for fp in &pcb.footprints {
        if fp.locked || on_board(fp) || in_room(fp) {
            continue;
        }
        let Some(sheet) = fp.component.and_then(|c| sheet_of.get(&c)) else {
            continue;
        };
        groups.entry(sheet.clone()).or_default().push(fp);
    }
    if groups.is_empty() {
        return Err(EngineError::invalid_params(
            "no parts to place: every part is on the board or in a room already",
        ));
    }
    let mut requests = Vec::new();
    let mut reply_rooms = Vec::new();
    let mut select = Vec::new();
    // New rooms start at the left edge of the board, 10 mm below it.
    let (mut x, top) = outline.map_or((0.0, 0.0), |r| {
        (r.min.x as f64, r.min.y as f64 - 10_000_000.0)
    });
    for (name, parts) in groups {
        let parts = by_designator(parts);
        let existing = pcb.rooms.iter().find(|r| r.name == name);
        let (placed, overflow, room_id) = if let Some(room) = existing {
            let r = ew_model::units::Rect::from_points(room.outline.iter().copied())
                .ok_or_else(|| EngineError::invalid_params("the room has no area"))?;
            let (placed, overflow) = ew_pcb::edit::pack(
                &parts,
                below_label(room, r),
                Some(&room.outline),
                gap,
                margin / 3.0,
            );
            (placed, overflow, room.id)
        } else {
            // A room about as wide as it is high that holds the parts.
            let boxes: Vec<_> = parts
                .iter()
                .map(|fp| ew_pcb::edit::footprint_box(fp))
                .collect();
            let area: f64 = boxes
                .iter()
                .map(|b| (b.max.x - b.min.x + gap) * (b.max.y - b.min.y + gap))
                .sum();
            let widest = boxes.iter().map(|b| b.max.x - b.min.x).fold(0.0, f64::max);
            let width = (area.sqrt() * 1.3).max(widest) + 2.0 * margin;
            let (placed, _) = ew_pcb::edit::pack(
                &parts,
                (V::new(x, top - 1e12), V::new(x + width, top)),
                None,
                gap,
                margin,
            );
            // The bottom of the lowest part, for the room's height.
            let mut bottom = top;
            for (id, at) in &placed {
                if let Some(fp) = pcb.footprints.get(*id) {
                    let b = ew_pcb::edit::footprint_box(fp);
                    let shift = at.y as f64 - fp.at.y as f64;
                    bottom = bottom.min(b.min.y + shift);
                }
            }
            let bottom = bottom - margin;
            let room = ew_model::pcb::Room {
                id: Id::random(),
                name: name.clone(),
                outline: vec![
                    ew_model::units::Point::new(x.round() as i64, top.round() as i64),
                    ew_model::units::Point::new((x + width).round() as i64, top.round() as i64),
                    ew_model::units::Point::new((x + width).round() as i64, bottom.round() as i64),
                    ew_model::units::Point::new(x.round() as i64, bottom.round() as i64),
                ],
                locked: false,
            };
            let id = room.id;
            requests.push(Request::Insert {
                doc: params.doc,
                object: Object::Room(room),
            });
            x += width + 5_000_000.0;
            (placed, Vec::new(), id)
        };
        select.push(room_id);
        requests.extend(moves(params.doc, pcb, &placed));
        let designators = |ids: &[Id]| -> Vec<String> {
            ids.iter()
                .filter_map(|id| pcb.footprints.get(*id).map(|fp| fp.designator.clone()))
                .collect()
        };
        let placed_ids: Vec<Id> = placed.iter().map(|(id, _)| *id).collect();
        reply_rooms.push(json!({
            "name": name,
            "id": room_id,
            "placed": designators(&placed_ids),
            "noRoom": designators(&overflow),
        }));
    }
    Ok(Outcome::Commit {
        label: labels::ROOMS_FROM_SHEETS,
        requests,
        reply: json!({"rooms": reply_rooms, "select": select}),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DimensionParams {
    doc: Id,
    kind: ew_model::dimension::DimensionKind,
    start: ew_model::units::Point,
    end: ew_model::units::Point,
    #[serde(default)]
    offset: ew_model::units::Nm,
    /// Default: `user.1`.
    #[serde(default)]
    layer: Option<ew_model::layer::Layer>,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageParams {
    doc: Id,
    /// Board layer, for example `silk.top` or `cu.top`.
    layer: ew_model::layer::Layer,
    /// The picture from the top: `#` or `1` set, `.` or `0` clear.
    rows: Vec<String>,
    /// Size of one pixel.
    pixel: ew_model::units::Nm,
    /// Middle of the picture.
    center: ew_model::units::Point,
    /// Draw the clear pixels instead.
    #[serde(default)]
    invert: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QrParams {
    doc: Id,
    layer: ew_model::layer::Layer,
    /// What the code says (a web address, a serial number …).
    text: String,
    /// Width of the whole code, quiet zone included.
    size: ew_model::units::Nm,
    center: ew_model::units::Point,
    #[serde(default)]
    ecc: ew_pcb::bitmap::QrEcc,
    /// Draw the light modules (and the quiet zone): a dark code on a light
    /// print, as on silkscreen.
    #[serde(default)]
    invert: bool,
    /// Modules of quiet zone around the code.
    #[serde(default)]
    quiet: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QrPreviewParams {
    text: String,
    #[serde(default)]
    ecc: ew_pcb::bitmap::QrEcc,
    #[serde(default)]
    invert: bool,
    #[serde(default)]
    quiet: usize,
}

/// `pcb.qrCode`: the modules of a QR code as rows, for a preview (no
/// project needed).
pub(crate) fn qr_preview(params: &Value) -> Result<Value, EngineError> {
    let params: QrPreviewParams = parse(params)?;
    if params.text.is_empty() {
        return Err(EngineError::invalid_params("the text is empty"));
    }
    let bitmap = ew_pcb::bitmap::Bitmap::qr(&params.text, params.ecc, params.quiet.min(10))
        .map_err(|e| EngineError::invalid_params(e.to_string()))?;
    let bitmap = if params.invert {
        bitmap.inverted()
    } else {
        bitmap
    };
    let rows: Vec<String> = (0..bitmap.height())
        .map(|y| {
            (0..bitmap.width())
                .map(|x| {
                    let (x, y) = (i64::try_from(x).unwrap_or(0), i64::try_from(y).unwrap_or(0));
                    if bitmap.get(x, y) { '#' } else { '.' }
                })
                .collect()
        })
        .collect();
    Ok(json!({"rows": rows, "modules": bitmap.width()}))
}

/// Filled polygons of a picture, one undo step, grouped so that they move
/// together.
fn picture_outcome(
    label: &'static str,
    doc: Id,
    layer: ew_model::layer::Layer,
    bitmap: &ew_pcb::bitmap::Bitmap,
    pixel: ew_model::units::Nm,
    center: ew_model::units::Point,
) -> Result<Outcome, EngineError> {
    if pixel < 1_000 {
        return Err(EngineError::invalid_params("`pixel` must be at least 1 µm"));
    }
    let polygons = ew_pcb::bitmap::polygons(bitmap, pixel, center);
    if polygons.is_empty() {
        return Err(EngineError::invalid_params("the picture has no set pixels"));
    }
    let mut requests = Vec::new();
    let mut select = Vec::new();
    for points in polygons {
        let shape = ew_model::pcb::BoardShape {
            id: Id::random(),
            layer,
            geometry: ew_model::shape::Geometry::Polygon { points },
            width: 0,
            filled: true,
        };
        select.push(shape.id);
        requests.push(Request::Insert {
            doc,
            object: Object::BoardShape(shape),
        });
    }
    let group = (select.len() > 1).then(|| {
        let group = ew_model::pcb::Group {
            id: Id::random(),
            name: String::new(),
            members: select.clone(),
        };
        let id = group.id;
        requests.push(Request::Insert {
            doc,
            object: Object::Group(group),
        });
        id
    });
    let pixels = |n: usize| i64::try_from(n).unwrap_or(0) * pixel;
    Ok(Outcome::Commit {
        label,
        requests,
        reply: json!({
            "select": select,
            "shapes": select.len(),
            "group": group,
            "width": pixels(bitmap.width()),
            "height": pixels(bitmap.height()),
        }),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DxfParams {
    doc: Id,
    path: String,
    /// Board layer, for example `outline` or `mech.1`.
    layer: ew_model::layer::Layer,
    /// Only these DXF layers (all if missing).
    #[serde(default)]
    layers: Option<Vec<String>>,
    /// Remove the shapes on the target layer first.
    #[serde(default)]
    replace: bool,
    /// nm per drawing unit (the file's units if missing).
    #[serde(default)]
    scale: Option<f64>,
    /// Move the drawing so that its lower left corner lies here.
    #[serde(default)]
    origin: Option<ew_model::units::Point>,
    /// Line width.
    #[serde(default)]
    width: Option<ew_model::units::Nm>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GerberPreviewParams {
    doc: Id,
    /// Gerber and Excellon files.
    paths: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GerberFileParams {
    path: String,
    /// Board layer for the file's drawing (`user.3`, `mech.2`, …).
    layer: ew_model::layer::Layer,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GerberImportParams {
    doc: Id,
    files: Vec<GerberFileParams>,
    /// Move the drawings so that the lower left corner of all of them lies
    /// here (as in the files if missing).
    #[serde(default)]
    origin: Option<ew_model::units::Point>,
    /// Remove the shapes already on the target layers.
    #[serde(default)]
    replace: bool,
}

/// A Gerber or Excellon file: its name, kind and image.
fn read_gerber(path: &str) -> Result<(String, &'static str, ew_output::read::Image), EngineError> {
    let bytes = std::fs::read(path)
        .map_err(|error| EngineError::invalid_params(format!("cannot read {path}: {error}")))?;
    let text = String::from_utf8_lossy(&bytes);
    let name = std::path::Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
    let kind = match ew_output::read::detect(&text) {
        Some(ew_output::read::FileKind::Gerber) => "gerber",
        Some(ew_output::read::FileKind::Excellon) => "drill",
        None => {
            return Err(EngineError::invalid_params(format!(
                "{name} is not a Gerber or Excellon file"
            )));
        }
    };
    let image = ew_output::read::read(&text).ok_or_else(|| {
        EngineError::invalid_params(format!("{name} is not a Gerber or Excellon file"))
    })?;
    Ok((name, kind, image))
}

/// User layers without shapes, for reference drawings.
fn free_user_layers(pcb: &Pcb) -> Vec<ew_model::layer::Layer> {
    use ew_model::layer::Layer;
    let used: std::collections::BTreeSet<Layer> = pcb
        .shapes
        .iter()
        .map(|s| s.layer)
        .chain(pcb.texts.iter().map(|t| t.layer))
        .collect();
    (1..=32)
        .map(Layer::User)
        .filter(|layer| !used.contains(layer))
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SessionParams {
    doc: Id,
    /// The Specctra session file (SES) of an autorouter.
    path: String,
}

fn edit_failed(error: &ew_pcb::edit::EditError) -> EngineError {
    match error {
        ew_pcb::edit::EditError::Unknown(_) => EngineError::not_found(error.to_string()),
        ew_pcb::edit::EditError::Invalid(_) => EngineError::invalid_params(error.to_string()),
    }
}

fn read_dxf(path: &str, scale: Option<f64>) -> Result<ew_pcb::dxf::Drawing, EngineError> {
    let bytes = std::fs::read(path).map_err(|error| EngineError::io(path, &error))?;
    let text = String::from_utf8_lossy(&bytes);
    ew_pcb::dxf::read(&text, scale).map_err(|error| EngineError::invalid_params(error.0))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExcludeParams {
    doc: Id,
    keys: Vec<String>,
    #[serde(default = "yes")]
    excluded: bool,
}

const fn yes() -> bool {
    true
}

/// Runs a `pcb.*` method.
///
/// # Errors
///
/// Unknown documents, invalid parameters, or an unknown method.
#[allow(clippy::too_many_lines, reason = "one match over the methods")]
pub fn call(
    project: &Project,
    method: &str,
    params: &Value,
    cache: &mut DrcCache,
) -> Result<Outcome, EngineError> {
    match method {
        "pcb.drc" => {
            let params: DrcParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let rules = rules(project).map(|(_, r)| r);
            #[allow(clippy::cast_precision_loss, reason = "board coordinates fit f64")]
            let region = params.region.map(|[x0, y0, x1, y1]| {
                BBox::of(V::new(x0 as f64, y0 as f64)).with(V::new(x1 as f64, y1 as f64))
            });
            let mut extra = parity(project, pcb, rules);
            extra.append(&mut cache.mechanical);
            let memory = cache.memory.remove(&params.doc);
            let (report, memory) = match (region, cache.reports.remove(&params.doc)) {
                (Some(region), Some(previous)) => {
                    let (fresh, memory) = drc::check_with(
                        pcb,
                        rules,
                        &drc::Options {
                            region: Some(region),
                            extra,
                        },
                        memory.as_ref(),
                    );
                    let set = ew_pcb::rules::RuleSet::new(rules);
                    let reach = set.max_clearance().max(set.max_creepage());
                    (drc::merge(previous, fresh, region, reach), memory)
                }
                _ => drc::check_with(
                    pcb,
                    rules,
                    &drc::Options {
                        region: None,
                        extra,
                    },
                    memory.as_ref(),
                ),
            };
            let value = to_value(&report)?;
            cache.reports.insert(params.doc, report);
            cache.memory.insert(params.doc, memory);
            Ok(Outcome::Read(value))
        }
        "pcb.nets" => {
            // The net inspector: every net with its class, routed length,
            // tracks, vias, pads and unrouted connections.
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let mut set = ew_pcb::rules::RuleSet::new(rules(project).map(|(_, r)| r));
            set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
            let lengths: HashMap<Id, f64> = ew_pcb::length::report(pcb, &set)
                .nets
                .into_iter()
                .map(|n| (n.net, n.length))
                .collect();
            let mut tracks: HashMap<Id, usize> = HashMap::new();
            for track in &pcb.tracks {
                if let Some(net) = track.net {
                    *tracks.entry(net).or_default() += 1;
                }
            }
            let mut vias: HashMap<Id, usize> = HashMap::new();
            for via in &pcb.vias {
                if let Some(net) = via.net {
                    *vias.entry(net).or_default() += 1;
                }
            }
            let mut pads: HashMap<Id, usize> = HashMap::new();
            for fp in &pcb.footprints {
                for pad in &fp.pads {
                    if let Some(net) = pad.net {
                        *pads.entry(net).or_default() += 1;
                    }
                }
            }
            let items = ew_pcb::items::Board::new(pcb);
            let mut unrouted: HashMap<Id, usize> = HashMap::new();
            for airwire in ew_pcb::connectivity::analyze(&items).airwires {
                *unrouted.entry(airwire.net).or_default() += 1;
            }
            let nets: Vec<Value> = pcb
                .nets
                .iter()
                .map(|net| {
                    json!({
                        "id": net.id,
                        "name": net.name,
                        "class": set.class_name(&net.name, &net.class),
                        "length": lengths.get(&net.id).copied().unwrap_or(0.0),
                        "tracks": tracks.get(&net.id).copied().unwrap_or(0),
                        "vias": vias.get(&net.id).copied().unwrap_or(0),
                        "pads": pads.get(&net.id).copied().unwrap_or(0),
                        "unrouted": unrouted.get(&net.id).copied().unwrap_or(0),
                    })
                })
                .collect();
            Ok(Outcome::Read(json!({ "nets": nets })))
        }
        "pcb.ratsnest" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let board = ew_pcb::items::Board::new(pcb);
            let connectivity = ew_pcb::connectivity::analyze(&board);
            Ok(Outcome::Read(json!({
                "airwires": connectivity.airwires,
                "unrouted": connectivity.airwires.len(),
            })))
        }
        "pcb.fillZones" | "pcb.unfillZones" => {
            let params: ZonesParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let fill = method == "pcb.fillZones";
            let fills: Vec<(Id, Vec<ew_model::pcb::FilledArea>)> = if fill {
                ew_pcb::fill::fill(pcb, rules(project).map(|(_, r)| r), params.zones.as_deref())
                    .into_iter()
                    .map(|filled| (filled.zone, filled.areas))
                    .collect()
            } else {
                pcb.zones
                    .iter()
                    .filter(|z| params.zones.as_ref().is_none_or(|ids| ids.contains(&z.id)))
                    .map(|z| (z.id, Vec::new()))
                    .collect()
            };
            let mut requests = Vec::new();
            let mut areas = 0;
            for (id, filled) in fills {
                let Some(zone) = pcb.zones.get(id) else {
                    continue;
                };
                if zone.filled == filled {
                    continue;
                }
                areas += filled.len();
                let mut zone = zone.clone();
                zone.filled = filled;
                requests.push(Request::Update {
                    doc: params.doc,
                    object: Object::Zone(zone),
                });
            }
            let zones = requests.len();
            if requests.is_empty() {
                return Ok(Outcome::Read(json!({"seq": null, "zones": 0, "areas": 0})));
            }
            Ok(Outcome::Commit {
                label: if fill { labels::FILL } else { labels::UNFILL },
                requests,
                reply: json!({"zones": zones, "areas": areas}),
            })
        }
        "pcb.syncPreview" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let connectivity = ew_schematic::analyze(project);
            let diff = ew_pcb::sync::diff(project, &connectivity, pcb);
            let changes: Vec<Value> = diff
                .changes
                .iter()
                .enumerate()
                .map(|(index, change)| {
                    let mut value = serde_json::to_value(change).unwrap_or(Value::Null);
                    if let Some(map) = value.as_object_mut() {
                        map.insert("index".into(), json!(index));
                        map.insert("description".into(), json!(change.describe()));
                    }
                    value
                })
                .collect();
            Ok(Outcome::Read(
                json!({"changes": changes, "problems": diff.problems}),
            ))
        }
        "pcb.syncApply" => {
            let params: SyncParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let connectivity = ew_schematic::analyze(project);
            let diff = ew_pcb::sync::diff(project, &connectivity, pcb);
            let selected: Vec<usize> = params
                .changes
                .unwrap_or_else(|| (0..diff.changes.len()).collect());
            let edit =
                ew_pcb::sync::apply(project, &connectivity, params.doc, pcb, &diff, &selected);
            if edit.changes.is_empty() {
                return Ok(Outcome::Read(
                    json!({"seq": null, "select": [], "changes": 0}),
                ));
            }
            let count = edit.changes.len();
            Ok(Outcome::Commit {
                label: labels::UPDATE_BOARD,
                requests: crate::schematic::requests(&edit),
                reply: json!({"select": edit.select, "changes": count}),
            })
        }
        "pcb.backPreview" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let connectivity = ew_schematic::analyze(project);
            let changes: Vec<Value> = ew_pcb::sync::back_diff(project, &connectivity, pcb)
                .iter()
                .enumerate()
                .map(|(index, change)| {
                    let mut value = serde_json::to_value(change).unwrap_or(Value::Null);
                    if let Some(map) = value.as_object_mut() {
                        map.insert("index".into(), json!(index));
                        map.insert("description".into(), json!(change.describe()));
                    }
                    value
                })
                .collect();
            Ok(Outcome::Read(json!({"changes": changes})))
        }
        "pcb.backApply" => {
            let params: SyncParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let connectivity = ew_schematic::analyze(project);
            let changes = ew_pcb::sync::back_diff(project, &connectivity, pcb);
            let selected: Vec<usize> = params
                .changes
                .unwrap_or_else(|| (0..changes.len()).collect());
            let edit = ew_pcb::sync::back_apply(project, &connectivity, &changes, &selected);
            if edit.changes.is_empty() {
                return Ok(Outcome::Read(json!({"seq": null, "changes": 0})));
            }
            let count = edit.changes.len();
            Ok(Outcome::Commit {
                label: labels::UPDATE_SCHEMATIC,
                requests: crate::schematic::requests(&edit),
                reply: json!({"changes": count}),
            })
        }
        "pcb.crossProbe" => {
            let params: ProbeParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let connectivity = ew_schematic::analyze(project);
            let footprints =
                ew_pcb::sync::footprints_of(project, &connectivity, pcb, &params.symbols);
            let symbols: Vec<Value> =
                ew_pcb::sync::symbols_of(project, &connectivity, pcb, &params.footprints)
                    .into_iter()
                    .map(|(sheet, id)| json!({"doc": sheet, "id": id}))
                    .collect();
            Ok(Outcome::Read(
                json!({"footprints": footprints, "symbols": symbols}),
            ))
        }
        "pcb.rules" => {
            let params: DocParams = parse(params)?;
            Ok(Outcome::Read(rules_info(project, params.doc)?))
        }
        "pcb.setRules" => {
            let params: SetRulesParams = parse(params)?;
            let Value::Object(props) = to_value(&params.props)? else {
                return Err(EngineError::internal("rules are not an object"));
            };
            let requests = if let Some((doc, _)) = rules(project) {
                vec![Request::SetProps { doc, props }]
            } else {
                let doc = Id::random();
                vec![
                    Request::AddDocument {
                        kind: DocumentKind::Rules,
                        name: params.props.name.clone(),
                        path: None,
                        id: Some(doc),
                    },
                    Request::SetProps { doc, props },
                ]
            };
            Ok(Outcome::Commit {
                label: labels::RULES,
                requests,
                reply: json!({}),
            })
        }
        "pcb.copy" => {
            let params: CopyParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let document = project
                .document(params.doc)
                .ok_or_else(|| EngineError::not_found(format!("no document {}", params.doc)))?;
            // Pads and footprint texts stand for their footprint.
            let mut ids: Vec<Id> = Vec::new();
            for id in &params.ids {
                let id = pcb
                    .footprints
                    .iter()
                    .find(|fp| fp.pads.iter().any(|pad| pad.id == *id))
                    .map_or(*id, |fp| fp.id);
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let objects: Vec<Object> = ids.iter().filter_map(|id| document.object(*id)).collect();
            Ok(Outcome::Read(json!({"objects": objects})))
        }
        "pcb.paste" => {
            let params: PasteParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let edit = ew_pcb::edit::paste(params.doc, pcb, &params.objects, params.offset);
            if edit.changes.is_empty() {
                return Ok(Outcome::Read(
                    json!({"seq": null, "select": [], "changes": 0}),
                ));
            }
            let count = edit.changes.len();
            Ok(Outcome::Commit {
                label: labels::PASTE,
                requests: crate::schematic::requests(&edit),
                reply: json!({"select": edit.select, "changes": count}),
            })
        }
        "pcb.edit" => {
            let params: EditParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let edit = ew_pcb::edit::apply(params.doc, pcb, &params.edit)
                .map_err(|error| edit_failed(&error))?;
            if edit.changes.is_empty() {
                return Ok(Outcome::Read(
                    json!({"seq": null, "select": edit.select, "changes": 0}),
                ));
            }
            let count = edit.changes.len();
            Ok(Outcome::Commit {
                label: labels::edit(&params.edit),
                requests: crate::schematic::requests(&edit),
                reply: json!({"select": edit.select, "changes": count}),
            })
        }
        "pcb.editPreview" => {
            let params: EditParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let edit = ew_pcb::edit::apply(params.doc, pcb, &params.edit)
                .map_err(|error| edit_failed(&error))?;
            Ok(Outcome::Read(track_preview(&edit.changes)))
        }
        "pcb.place" => {
            let params: PlaceParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let def = ew_pcb::sync::footprint_def(project, &params.footprint).ok_or_else(|| {
                EngineError::not_found(format!("no footprint {}", params.footprint))
            })?;
            let designator = params.designator.unwrap_or_else(|| {
                let taken: std::collections::HashSet<&str> = pcb
                    .footprints
                    .iter()
                    .map(|f| f.designator.as_str())
                    .collect();
                (1..=taken.len() + 1)
                    .map(|n| format!("X{n}"))
                    .find(|d| !taken.contains(d.as_str()))
                    .unwrap_or_default()
            });
            let mut fp = ew_pcb::sync::instance(def, &designator, &params.value, params.at);
            fp.rotation = params.rotation;
            fp.side = params.side;
            let id = fp.id;
            Ok(Outcome::Commit {
                label: labels::PLACE,
                requests: vec![Request::Insert {
                    doc: params.doc,
                    object: Object::Footprint(fp),
                }],
                reply: json!({"select": [id], "designator": designator}),
            })
        }
        "pcb.routeStart" => {
            let params: RouteStartParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let start = router.start(V::new(params.at[0], params.at[1]), params.layer);
            let mut value = to_value(&start)?;
            if params.pair {
                let partner = start
                    .net
                    .and_then(|net| ew_pcb::pairs::partner(pcb, net))
                    .and_then(|partner| {
                        let at = ew_pcb::pairs::partner_start(
                            &router,
                            partner,
                            V::new(start.at[0], start.at[1]),
                            params.layer,
                        )?;
                        let name = pcb.nets.get(partner)?.name.clone();
                        Some(json!({"net": partner, "netName": name, "at": [at.x, at.y]}))
                    });
                if let Some(map) = value.as_object_mut() {
                    map.insert("partner".into(), partner.unwrap_or(Value::Null));
                }
            }
            Ok(Outcome::Read(value))
        }
        "pcb.routePair" => {
            let params: RoutePairParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            if params.width <= 0.0 || params.gap <= 0.0 {
                return Err(EngineError::invalid_params(
                    "the width and the gap must be positive",
                ));
            }
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let request = ew_pcb::pairs::PairRequest {
                layer: params.layer,
                net: params.net,
                partner: params.partner,
                width: params.width,
                gap: params.gap,
                start: V::new(params.start[0], params.start[1]),
                partner_start: V::new(params.partner_start[0], params.partner_start[1]),
                centre: params.centre.iter().map(|p| V::new(p[0], p[1])).collect(),
                target: V::new(params.target[0], params.target[1]),
                diagonal_first: params.diagonal_first,
                corners: params.corners,
            };
            Ok(Outcome::Read(to_value(&router.route_pair(&request))?))
        }
        "pcb.routeBus" => {
            let params: RouteBusParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            if params.width <= 0.0 || params.spacing.is_some_and(|s| s <= 0.0) {
                return Err(EngineError::invalid_params(
                    "the width and the spacing must be positive",
                ));
            }
            if params.members.len() < 2 {
                return Err(EngineError::invalid_params(
                    "a bus needs two tracks or more",
                ));
            }
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let nets: Vec<Option<Id>> = params.members.iter().map(|m| m.net).collect();
            let spacing = params
                .spacing
                .unwrap_or_else(|| router.bus_spacing(&nets, params.layer, params.width));
            let request = ew_pcb::bus::BusRequest {
                layer: params.layer,
                nets,
                starts: params
                    .members
                    .iter()
                    .map(|m| V::new(m.start[0], m.start[1]))
                    .collect(),
                width: params.width,
                spacing,
                centre: params.centre.iter().map(|p| V::new(p[0], p[1])).collect(),
                target: V::new(params.target[0], params.target[1]),
                diagonal_first: params.diagonal_first,
                corners: params.corners,
            };
            let mut reply = to_value(&router.route_bus(&request))?;
            if let Some(map) = reply.as_object_mut() {
                map.insert("spacing".into(), json!(spacing));
            }
            Ok(Outcome::Read(reply))
        }
        "pcb.powerPads" => {
            let params: crate::power::PadsParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            Ok(Outcome::Read(crate::power::pads(pcb, &params)?))
        }
        "pcb.powerAnalysis" => {
            let params: crate::power::AnalysisParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            Ok(Outcome::Read(crate::power::analysis(pcb, &params)?))
        }
        "pcb.lengths" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let mut set = ew_pcb::rules::RuleSet::new(rules(project).map(|(_, r)| r));
            set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
            Ok(Outcome::Read(to_value(&ew_pcb::length::report(pcb, &set))?))
        }
        "pcb.tuneLength" => {
            let params: TuneParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let track = pcb
                .tracks
                .get(params.track)
                .ok_or_else(|| EngineError::not_found(format!("no track {}", params.track)))?;
            let net = track
                .net
                .ok_or_else(|| EngineError::invalid_params("the track has no net"))?;
            let before = ew_pcb::length::net_length(pcb, net);
            let extra = match (params.extra, params.length) {
                (Some(extra), None) => extra,
                (None, Some(length)) => length - before,
                _ => {
                    return Err(EngineError::invalid_params("give either extra or length"));
                }
            };
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let class = router.class_of(track.net);
            #[allow(clippy::cast_precision_loss, reason = "track sizes fit f64")]
            let base = ew_pcb::length::MeanderOptions::for_track(
                track.width as f64,
                class.clearance as f64,
            );
            let tuned = router
                .tune(
                    track,
                    extra,
                    &MeanderParams {
                        spacing: params.spacing,
                        amplitude: params.amplitude,
                        side: params.side,
                    }
                    .options(base),
                )
                .ok_or_else(|| {
                    EngineError::invalid_params(
                        "no meander fits on this track: it is too short, curved, locked or hemmed in",
                    )
                })?;
            let reply = json!({
                "extra": tuned.extra,
                "length": before + tuned.extra,
                "reached": tuned.extra + 0.5 >= extra,
            });
            if !params.apply {
                return Ok(Outcome::Read(tuned_preview(
                    reply,
                    &[tuned.track],
                    &tuned.tracks,
                )));
            }
            let mut requests = vec![Request::Delete {
                doc: params.doc,
                id: tuned.track,
            }];
            let select: Vec<Id> = tuned.tracks.iter().map(|t| t.id).collect();
            requests.extend(tuned.tracks.into_iter().map(|track| Request::Insert {
                doc: params.doc,
                object: Object::Track(track),
            }));
            let mut reply = reply;
            if let Some(map) = reply.as_object_mut() {
                map.insert("select".into(), json!(select));
            }
            Ok(Outcome::Commit {
                label: labels::TUNE,
                requests,
                reply,
            })
        }
        "pcb.matchLengths" => {
            let params: MatchParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let saved = rules(project).map(|(_, r)| r);
            let mut set = ew_pcb::rules::RuleSet::new(saved);
            set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
            let report = ew_pcb::length::report(pcb, &set);
            let wanted = ew_pcb::length::shortfalls(&report);
            let given = MeanderParams {
                spacing: params.spacing,
                amplitude: params.amplitude,
                side: params.side,
            };
            #[allow(clippy::cast_precision_loss, reason = "track sizes fit f64")]
            let shape = given.is_set().then(|| {
                let width = pcb.tracks.iter().map(|t| t.width).max().unwrap_or(0) as f64;
                let clearance = set.constraints.min_clearance as f64;
                given.options(ew_pcb::length::MeanderOptions::for_track(width, clearance))
            });
            let done = ew_pcb::length::lengthen(pcb, saved, &wanted, shape);
            let nets: Vec<Value> = done
                .nets
                .iter()
                .map(|(net, wanted, gained)| {
                    json!({
                        "net": net,
                        "name": pcb.nets.get(*net).map_or("", |n| n.name.as_str()),
                        "wanted": wanted,
                        "gained": gained,
                        "reached": gained + 0.5 >= *wanted,
                    })
                })
                .collect();
            let reply = json!({ "nets": nets });
            if !params.apply {
                return Ok(Outcome::Read(tuned_preview(
                    reply,
                    &done.removed,
                    &done.added,
                )));
            }
            if done.added.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            let mut requests: Vec<Request> = done
                .removed
                .iter()
                .map(|id| Request::Delete {
                    doc: params.doc,
                    id: *id,
                })
                .collect();
            requests.extend(done.added.into_iter().map(|track| Request::Insert {
                doc: params.doc,
                object: Object::Track(track),
            }));
            Ok(Outcome::Commit {
                label: labels::MATCH,
                requests,
                reply,
            })
        }
        "pcb.channels" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let connectivity = ew_schematic::analyze(project);
            Ok(Outcome::Read(to_value(&ew_pcb::channels::channels(
                project,
                &connectivity,
                pcb,
            ))?))
        }
        "pcb.copyChannel" => {
            let params: CopyChannelParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let connectivity = ew_schematic::analyze(project);
            let channels = ew_pcb::channels::channels(project, &connectivity, pcb);
            let channel = channels
                .iter()
                .find(|c| c.sheet == params.sheet)
                .ok_or_else(|| {
                    EngineError::not_found(format!("no repeated sheet {}", params.sheet))
                })?;
            if !channel.instances.iter().any(|i| i.key == params.from) {
                return Err(EngineError::not_found(format!(
                    "no instance {}",
                    params.from
                )));
            }
            let to: Vec<String> = params.to.clone().unwrap_or_else(|| {
                channel
                    .instances
                    .iter()
                    .map(|i| i.key.clone())
                    .filter(|k| *k != params.from)
                    .collect()
            });
            let copied =
                ew_pcb::channels::copy_layout(pcb, channel, &params.from, &to, params.routing);
            let reply = json!({
                "moved": copied.footprints.len(),
                "removed": copied.removed.len(),
                "tracks": copied.tracks.len(),
                "vias": copied.vias.len(),
                "skipped": copied.skipped,
            });
            if !params.apply {
                return Ok(Outcome::Read(reply));
            }
            let mut requests: Vec<Request> = copied
                .footprints
                .into_iter()
                .map(|fp| Request::Update {
                    doc: params.doc,
                    object: Object::Footprint(fp),
                })
                .collect();
            requests.extend(copied.removed.iter().map(|id| Request::Delete {
                doc: params.doc,
                id: *id,
            }));
            requests.extend(copied.tracks.into_iter().map(|track| Request::Insert {
                doc: params.doc,
                object: Object::Track(track),
            }));
            requests.extend(copied.vias.into_iter().map(|via| Request::Insert {
                doc: params.doc,
                object: Object::Via(via),
            }));
            if requests.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            Ok(Outcome::Commit {
                label: labels::COPY_CHANNEL,
                requests,
                reply,
            })
        }
        "pcb.stitch" => {
            let params: StitchParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let saved = rules(project).map(|(_, r)| r);
            let zone = params
                .zone
                .map(|id| {
                    pcb.zones
                        .get(id)
                        .ok_or_else(|| EngineError::not_found(format!("no zone {id}")))
                })
                .transpose()?;
            let tracks: Vec<&ew_model::pcb::Track> = params
                .tracks
                .iter()
                .filter_map(|id| pcb.tracks.get(*id))
                .collect();
            if zone.is_none() && tracks.is_empty() {
                return Err(EngineError::invalid_params("give a zone or tracks"));
            }
            let net = params
                .net
                .or_else(|| zone.and_then(|z| z.net))
                .ok_or_else(|| EngineError::invalid_params("the vias need a net"))?;
            if pcb.nets.get(net).is_none() {
                return Err(EngineError::not_found(format!("no net {net}")));
            }
            let router = ew_pcb::route::Router::new(pcb, saved);
            let class = router.class_of(Some(net)).clone();
            #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
            let size = ew_pcb::stitch::ViaSize {
                diameter: params.diameter.unwrap_or(class.via_diameter as f64),
                drill: params.drill.unwrap_or(class.via_drill as f64),
            };
            #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
            let gap = params.gap.unwrap_or(class.clearance as f64);
            // Where: inside the zone, or near the tracks.
            let near = |at: V| -> bool {
                if let Some(zone) = zone {
                    let outline: Vec<V> = zone.outline.iter().map(|p| V::of(*p)).collect();
                    ew_pcb::geom::Poly::new(outline, Vec::new()).contains(at)
                } else {
                    #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
                    tracks.iter().any(|t| {
                        ew_pcb::geom::point_segment(at, V::of(t.start), V::of(t.end))
                            < t.width as f64 / 2.0 + gap + size.diameter + 1.0
                    })
                }
            };
            let removed: Vec<Id> = ew_pcb::stitch::free_vias(pcb, net)
                .into_iter()
                .filter(|via| near(V::of(via.at)))
                .map(|via| via.id)
                .collect();
            let mut after = pcb.clone();
            let mut positions = Vec::new();
            if params.remove {
                for id in &removed {
                    after.vias.remove(*id);
                }
            } else {
                positions = if let Some(zone) = zone {
                    router.stitch_zone(
                        pcb,
                        zone,
                        size,
                        params.pitch.unwrap_or(3_000_000.0),
                        params.staggered,
                    )
                } else {
                    router.fence(&tracks, net, size, params.pitch.unwrap_or(2_000_000.0), gap)
                };
            }
            drop(router);
            let stack: Vec<ew_model::layer::CopperLayer> = pcb.stackup.copper_layers().collect();
            #[allow(clippy::cast_possible_truncation, reason = "via sizes")]
            let vias: Vec<ew_model::pcb::Via> = positions
                .iter()
                .map(|at| ew_model::pcb::Via {
                    id: Id::random(),
                    at: at.point(),
                    diameter: size.diameter.round() as i64,
                    drill: size.drill.round() as i64,
                    net: Some(net),
                    from: stack[0],
                    to: stack[stack.len() - 1],
                    micro: false,
                    fill: None,
                    locked: false,
                })
                .collect();
            let reply = json!({
                "added": vias.len(),
                "removed": if params.remove { removed.len() } else { 0 },
                "vias": positions.iter().map(|p| p.pair()).collect::<Vec<_>>(),
            });
            if !params.apply || (vias.is_empty() && !params.remove) {
                return Ok(Outcome::Read(reply));
            }
            let mut requests: Vec<Request> = Vec::new();
            if params.remove {
                requests.extend(removed.iter().map(|id| Request::Delete {
                    doc: params.doc,
                    id: *id,
                }));
            }
            for via in vias {
                after.vias.insert(via.clone());
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Via(via),
                });
            }
            // The zones fill again around (and through) the new vias.
            requests.extend(refill(params.doc, &after, saved));
            if requests.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            Ok(Outcome::Commit {
                label: if params.remove {
                    labels::REMOVE_STITCH
                } else {
                    labels::STITCH
                },
                requests,
                reply,
            })
        }
        "pcb.fanout" => {
            let params: FanoutParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            // Other selected objects (tracks, vias) are left out.
            let footprints: Vec<Id> = params
                .footprints
                .iter()
                .copied()
                .filter(|id| pcb.footprints.get(*id).is_some())
                .collect();
            if footprints.is_empty() {
                return Err(EngineError::invalid_params("choose the parts to fan out"));
            }
            let positive = |value: Option<ew_model::units::Nm>, what: &str| match value {
                Some(v) if v <= 0 => Err(EngineError::invalid_params(format!(
                    "the {what} must be positive"
                ))),
                #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
                other => Ok(other.map(|v| v as f64)),
            };
            let options = ew_pcb::fanout::Options {
                style: params.style,
                via: params.via,
                diameter: positive(params.diameter, "via diameter")?,
                drill: positive(params.drill, "drill")?,
                width: positive(params.width, "track width")?,
                thermal: params.thermal,
            };
            let result =
                ew_pcb::fanout::fanout(pcb, rules(project).map(|(_, r)| r), &footprints, &options)
                    .map_err(|error| EngineError::invalid_params(error.to_string()))?;
            let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
            for skip in &result.skipped {
                let key = to_value(&skip.reason)?
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                *reasons.entry(key).or_default() += 1;
            }
            let mut reply = json!({
                "parts": result.parts,
                "skipped": result.skipped,
                "reasons": reasons,
                "tracks": result.tracks.len(),
                "vias": result.vias.len(),
            });
            if !params.apply || (result.tracks.is_empty() && result.vias.is_empty()) {
                if let Some(map) = reply.as_object_mut() {
                    map.insert(
                        "preview".into(),
                        json!({
                            "tracks": result.tracks.iter().map(|t| json!({"layer": t.layer, "width": t.width, "start": t.start, "end": t.end})).collect::<Vec<_>>(),
                            "vias": result.vias.iter().map(|v| json!({"at": v.at, "diameter": v.diameter, "inPad": v.fill.is_some()})).collect::<Vec<_>>(),
                        }),
                    );
                }
                return Ok(Outcome::Read(reply));
            }
            let mut select = Vec::new();
            let mut requests = Vec::new();
            for track in result.tracks {
                select.push(track.id);
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Track(track),
                });
            }
            for via in result.vias {
                select.push(via.id);
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Via(via),
                });
            }
            if let Some(map) = reply.as_object_mut() {
                map.insert("select".into(), json!(select));
            }
            Ok(Outcome::Commit {
                label: labels::FANOUT,
                requests,
                reply,
            })
        }
        "pcb.roundCorners" => {
            let params: RoundCornersParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let named: std::collections::HashSet<Id> = params.ids.iter().copied().collect();
            let ids: std::collections::HashSet<Id> = match params.scope {
                CornerScope::Selection => named,
                CornerScope::Nets => {
                    let nets: std::collections::HashSet<Option<Id>> = pcb
                        .tracks
                        .iter()
                        .filter(|t| named.contains(&t.id) && t.net.is_some())
                        .map(|t| t.net)
                        .collect();
                    pcb.tracks
                        .iter()
                        .filter(|t| nets.contains(&t.net))
                        .map(|t| t.id)
                        .collect()
                }
                CornerScope::Board => pcb.tracks.iter().map(|t| t.id).collect(),
            };
            let change = if params.sharpen {
                ew_pcb::arcs::sharpen_tracks(pcb, &ids)
            } else {
                let radius = params
                    .radius
                    .filter(|r| *r > 0)
                    .ok_or_else(|| EngineError::invalid_params("the radius must be positive"))?;
                #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
                let radius = radius as f64;
                ew_pcb::arcs::round_tracks(pcb, rules(project).map(|(_, r)| r), &ids, radius)
            };
            let mut reply = to_value(&change)?;
            if let Some(map) = reply.as_object_mut() {
                map.insert("removed".into(), json!(change.removed.len()));
                map.insert("added".into(), json!(change.added.len()));
            }
            if !params.apply {
                let tracks: Vec<Value> = change
                    .added
                    .iter()
                    .map(|t| {
                        json!({"layer": t.layer, "width": t.width, "start": t.start, "end": t.end, "mid": t.mid})
                    })
                    .collect();
                if let Some(map) = reply.as_object_mut() {
                    map.insert("tracks".into(), json!(tracks));
                    map.insert("hidden".into(), json!(change.removed));
                }
                return Ok(Outcome::Read(reply));
            }
            if change.removed.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            let select: Vec<Id> = change.added.iter().map(|t| t.id).collect();
            let mut requests: Vec<Request> = change
                .removed
                .iter()
                .map(|&id| Request::Delete {
                    doc: params.doc,
                    id,
                })
                .collect();
            requests.extend(change.added.into_iter().map(|track| Request::Insert {
                doc: params.doc,
                object: Object::Track(track),
            }));
            if let Some(map) = reply.as_object_mut() {
                map.insert("select".into(), json!(select));
            }
            Ok(Outcome::Commit {
                label: if params.sharpen {
                    labels::SHARPEN_CORNERS
                } else {
                    labels::ROUND_CORNERS
                },
                requests,
                reply,
            })
        }
        "pcb.placeDesignators" => {
            let params: DesignatorParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let outcome = ew_pcb::designators::place(
                pcb,
                &ew_pcb::designators::Options {
                    footprints: params.footprints,
                    ..ew_pcb::designators::Options::default()
                },
                &ew_output::font::extent,
            );
            let reply = json!({
                "placed": outcome.placed.len(),
                "noRoom": outcome.no_room,
            });
            if params.dry_run || outcome.placed.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            let mut changed: BTreeMap<Id, FootprintInstance> = BTreeMap::new();
            for placed in &outcome.placed {
                let Some(fp) = pcb.footprints.get(placed.footprint) else {
                    continue;
                };
                let fp = changed.entry(fp.id).or_insert_with(|| fp.clone());
                ew_pcb::designators::apply(fp, placed);
            }
            let requests = changed
                .into_values()
                .map(|fp| Request::Update {
                    doc: params.doc,
                    object: Object::Footprint(fp),
                })
                .collect();
            Ok(Outcome::Commit {
                label: labels::DESIGNATORS,
                requests,
                reply,
            })
        }
        "pcb.widenTracks" => {
            let params: WidenParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let saved = rules(project).map(|(_, r)| r);
            let widened = ew_pcb::widen::widen(
                pcb,
                saved,
                &ew_pcb::widen::Options {
                    nets: params.nets,
                    ..ew_pcb::widen::Options::default()
                },
            );
            let mut fresh = pcb.clone();
            let mut length = 0.0;
            for w in &widened {
                if let Some(track) = fresh.tracks.get_mut(w.track) {
                    length += V::of(track.start).sub(V::of(track.end)).len();
                    track.width = w.to;
                }
            }
            let mut reply = json!({
                "tracks": widened.len(),
                "length": length.round(),
                "widened": widened,
            });
            if params.dry_run || widened.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            let mut requests: Vec<Request> = widened
                .iter()
                .filter_map(|w| fresh.tracks.get(w.track))
                .map(|track| Request::Update {
                    doc: params.doc,
                    object: Object::Track(track.clone()),
                })
                .collect();
            // The pours of other nets keep their clearance to the wider
            // tracks: filled zones are filled again.
            let filled: Vec<Id> = pcb
                .zones
                .iter()
                .filter(|z| !z.filled.is_empty())
                .map(|z| z.id)
                .collect();
            let mut zones = 0;
            if !filled.is_empty() {
                for fill in ew_pcb::fill::fill(&fresh, saved, Some(&filled)) {
                    let Some(zone) = pcb.zones.get(fill.zone) else {
                        continue;
                    };
                    if zone.filled == fill.areas {
                        continue;
                    }
                    let mut zone = zone.clone();
                    zone.filled = fill.areas;
                    zones += 1;
                    requests.push(Request::Update {
                        doc: params.doc,
                        object: Object::Zone(zone),
                    });
                }
            }
            reply["zones"] = json!(zones);
            Ok(Outcome::Commit {
                label: labels::WIDEN,
                requests,
                reply,
            })
        }
        "pcb.teardrops" => {
            let params: TeardropParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let saved = rules(project);
            let old: Vec<Id> = pcb
                .zones
                .iter()
                .filter(|z| z.teardrop)
                .map(|z| z.id)
                .collect();
            let mut requests: Vec<Request> = old
                .iter()
                .map(|id| Request::Delete {
                    doc: params.doc,
                    id: *id,
                })
                .collect();
            let mut added = 0;
            if !params.remove {
                let settings = params
                    .settings
                    .or_else(|| saved.map(|(_, r)| r.teardrops))
                    .unwrap_or_default();
                // Made and filled on the board without the old teardrops.
                let mut fresh = pcb.clone();
                for id in &old {
                    fresh.zones.remove(*id);
                }
                let zones = ew_pcb::teardrop::teardrops(&fresh, saved.map(|(_, r)| r), &settings);
                let ids: Vec<Id> = zones.iter().map(|z| z.id).collect();
                for zone in zones {
                    fresh.zones.insert(zone);
                }
                // The pours of other nets are filled again with them: they
                // make room for the teardrops (which have priority).
                let pours: Vec<Id> = fresh
                    .zones
                    .iter()
                    .filter(|z| !z.teardrop && !z.filled.is_empty())
                    .map(|z| z.id)
                    .collect();
                let mut all = ids.clone();
                all.extend(&pours);
                let fills = ew_pcb::fill::fill(&fresh, saved.map(|(_, r)| r), Some(&all));
                for id in &pours {
                    let Some(mut zone) = fresh.zones.get(*id).cloned() else {
                        continue;
                    };
                    let Some(fill) = fills.iter().find(|f| f.zone == *id) else {
                        continue;
                    };
                    if zone.filled != fill.areas {
                        zone.filled.clone_from(&fill.areas);
                        requests.push(Request::Update {
                            doc: params.doc,
                            object: Object::Zone(zone),
                        });
                    }
                }
                for id in &ids {
                    let Some(mut zone) = fresh.zones.get(*id).cloned() else {
                        continue;
                    };
                    zone.filled = fills
                        .iter()
                        .find(|f| f.zone == *id)
                        .map(|f| f.areas.clone())
                        .unwrap_or_default();
                    added += 1;
                    requests.push(Request::Insert {
                        doc: params.doc,
                        object: Object::Zone(zone),
                    });
                }
                // The settings stay with the design rules.
                if let Some(settings) = params.settings
                    && saved.is_none_or(|(_, r)| r.teardrops != settings)
                {
                    let mut props = saved.map_or_else(
                        || Rules::new(Id::random(), "Design rules").props(),
                        |(_, r)| r.props(),
                    );
                    props.teardrops = settings;
                    let Value::Object(props) = to_value(&props)? else {
                        return Err(EngineError::internal("rules are not an object"));
                    };
                    if let Some((doc, _)) = saved {
                        requests.push(Request::SetProps { doc, props });
                    } else {
                        let doc = Id::random();
                        requests.push(Request::AddDocument {
                            kind: DocumentKind::Rules,
                            name: "Design rules".into(),
                            path: None,
                            id: Some(doc),
                        });
                        requests.push(Request::SetProps { doc, props });
                    }
                }
            }
            let reply = json!({"added": added, "removed": old.len()});
            if requests.is_empty() {
                return Ok(Outcome::Read(reply));
            }
            Ok(Outcome::Commit {
                label: if params.remove {
                    labels::REMOVE_TEARDROPS
                } else {
                    labels::TEARDROPS
                },
                requests,
                reply,
            })
        }
        "pcb.pairs" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            Ok(Outcome::Read(pair_table(pcb)))
        }
        "pcb.route" => {
            let params: RouteParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let request = ew_pcb::route::Request {
                layer: params.layer,
                net: params.net,
                partner: None,
                bus: Vec::new(),
                width: params.width,
                start: V::new(params.start[0], params.start[1]),
                target: V::new(params.target[0], params.target[1]),
                diagonal_first: params.diagonal_first,
                corners: params.corners,
                previous: params.previous.map(|[x, y]| V::new(x, y)),
            };
            let (route, shoved) = if params.mode == RouteMode::Shove {
                let placed = heads(pcb, params.net, params.width, &params.fixed, &params.vias);
                let found = router.route_shoving(&request, &placed);
                (
                    ew_pcb::route::Route {
                        points: found.points,
                        reached: found.reached,
                    },
                    Some(found.shoved),
                )
            } else {
                (router.route(&request), None)
            };
            let mut value = to_value(&route)?;
            if let Some(radius) = params.arc_radius.filter(|r| *r > 0.0) {
                let mut points: Vec<V> = params.lead.iter().map(|&[x, y]| V::new(x, y)).collect();
                points.extend(route.points.iter().map(|&[x, y]| V::new(x, y)));
                let pushed = shoved.as_ref().and_then(Option::as_ref);
                let (removed, added) = pushed.map_or((&[][..], &[][..]), |s| {
                    (s.removed.as_slice(), s.added.as_slice())
                });
                let skip = |item: ew_pcb::items::ItemRef| matches!(item, ew_pcb::items::ItemRef::Track { id } if removed.contains(&id));
                let rounded = router.round_route(&request, &points, radius, &skip, added);
                let drawn: Vec<[f64; 2]> = rounded.points().into_iter().map(V::pair).collect();
                if let Some(map) = value.as_object_mut() {
                    map.insert("drawn".into(), json!(drawn));
                }
            }
            if let (Some(shoved), Some(map)) = (shoved, value.as_object_mut()) {
                map.insert(
                    "shove".into(),
                    shoved.as_ref().map_or(Value::Null, shove_preview),
                );
            }
            if let (Some(diameter), Some(end)) = (params.via, route.points.last()) {
                let fits = router.via_fits(
                    params.net,
                    V::new(end[0], end[1]),
                    diameter,
                    params.via_layers.map(|[a, b]| (a, b)),
                );
                if let Some(map) = value.as_object_mut() {
                    map.insert("viaFits".into(), json!(fits));
                }
            }
            Ok(Outcome::Read(value))
        }
        "pcb.impedance" => {
            let params: ImpedanceParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let edited = params.rules.map(|props| {
                let mut edited = Rules::new(Id::random(), &props.name);
                edited.set_props(props);
                edited
            });
            let rules = edited.as_ref().or_else(|| rules(project).map(|(_, r)| r));
            Ok(Outcome::Read(impedance_table(pcb, rules)))
        }
        "pcb.impedanceCalc" => {
            let params: ImpedanceCalcParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let structure =
                ew_pcb::impedance::structure(&pcb.stackup, params.layer).ok_or_else(|| {
                    EngineError::invalid_params(format!(
                        "the layer {} has no plane next to it",
                        params.layer
                    ))
                })?;
            let kind = if params.differential {
                ew_pcb::impedance::Kind::Differential
            } else {
                ew_pcb::impedance::Kind::Single
            };
            let value = ew_pcb::impedance::impedance(&structure, kind, params.width, params.gap);
            Ok(Outcome::Read(
                json!({"impedance": value, "structure": structure}),
            ))
        }
        "pcb.viaFits" => {
            let params: ViaFitsParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let router = ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r));
            let fits = router.via_fits(
                params.net,
                V::new(params.at[0], params.at[1]),
                params.diameter,
                params.layers.map(|[a, b]| (a, b)),
            );
            Ok(Outcome::Read(json!({ "fits": fits })))
        }
        "pcb.addTracks" => {
            let params: AddTracksParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            if params.width <= 0 {
                return Err(EngineError::invalid_params("the width must be positive"));
            }
            if let Some(net) = params.net
                && pcb.nets.get(net).is_none()
            {
                return Err(EngineError::not_found(format!("no net {net}")));
            }
            for other in params.pair.iter().chain(&params.bus) {
                if pcb.nets.get(other.net).is_none() {
                    return Err(EngineError::not_found(format!("no net {}", other.net)));
                }
            }
            let mut requests = Vec::new();
            let mut select = Vec::new();
            let own = params.segments.iter().map(|s| (params.net, s));
            let partner = params
                .pair
                .iter()
                .chain(&params.bus)
                .flat_map(|pair| pair.segments.iter().map(|s| (Some(pair.net), s)));
            for (_, segment) in own.clone().chain(partner.clone()) {
                if !pcb
                    .stackup
                    .has_layer(ew_model::layer::Layer::Copper(segment.layer))
                {
                    return Err(EngineError::invalid_params(format!(
                        "the board has no layer {}",
                        segment.layer
                    )));
                }
            }
            let radius = params.arc_radius.filter(|r| *r > 0);
            let router = (params.mode == RouteMode::Shove || radius.is_some())
                .then(|| ew_pcb::route::Router::new(pcb, rules(project).map(|(_, r)| r)));
            let shoved = match (&router, params.mode) {
                (Some(router), RouteMode::Shove) => {
                    #[allow(clippy::cast_precision_loss, reason = "track widths fit f64")]
                    let width = params.width as f64;
                    Some(
                        router
                            .shove(
                                &heads(pcb, params.net, width, &params.segments, &params.vias),
                                params.corners,
                            )
                            .ok_or_else(|| {
                                EngineError::invalid_params(
                                    "the tracks of other nets cannot make room for this route",
                                )
                            })?,
                    )
                }
                _ => None,
            };
            let mut tracks: Vec<ew_model::pcb::Track> = Vec::new();
            if let (Some(radius), Some(router)) = (radius, &router) {
                // Own segments that run into each other on one layer are
                // rounded as one path, so the corners between them get arcs
                // too; the partner of a pair keeps its corners.
                let (removed, added) = shoved.as_ref().map_or((&[][..], &[][..]), |s| {
                    (s.removed.as_slice(), s.added.as_slice())
                });
                let skip = |item: ew_pcb::items::ItemRef| matches!(item, ew_pcb::items::ItemRef::Track { id } if removed.contains(&id));
                for chain in route_chains(&params.segments, &params.vias, params.width) {
                    #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
                    let request = ew_pcb::route::Request {
                        layer: chain.layer,
                        net: params.net,
                        partner: None,
                        bus: Vec::new(),
                        width: chain.width as f64,
                        start: chain.points[0],
                        target: chain.points[chain.points.len() - 1],
                        diagonal_first: false,
                        corners: params.corners,
                        previous: None,
                    };
                    #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
                    let rounded =
                        router.round_route(&request, &chain.points, radius as f64, &skip, added);
                    let template = ew_model::pcb::Track {
                        id: Id::random(),
                        layer: chain.layer,
                        net: params.net,
                        width: chain.width,
                        start: ew_model::units::Point::ORIGIN,
                        end: ew_model::units::Point::ORIGIN,
                        mid: None,
                        locked: false,
                    };
                    tracks.extend(ew_pcb::arcs::tracks_of(&rounded.pieces, &template));
                }
                for (net, segment) in partner {
                    tracks.extend(straight_tracks(net, segment, params.width));
                }
            } else {
                for (net, segment) in own.chain(partner) {
                    tracks.extend(straight_tracks(net, segment, params.width));
                }
            }
            for track in tracks {
                select.push(track.id);
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Track(track),
                });
            }
            if let Some(shoved) = shoved {
                for id in shoved.removed {
                    requests.push(Request::Delete {
                        doc: params.doc,
                        id,
                    });
                }
                for track in shoved.added {
                    requests.push(Request::Insert {
                        doc: params.doc,
                        object: Object::Track(track),
                    });
                }
            }
            let stack: Vec<ew_model::layer::CopperLayer> = pcb.stackup.copper_layers().collect();
            for via in &params.vias {
                let via = ew_model::pcb::Via {
                    id: Id::random(),
                    at: via.at,
                    diameter: via.diameter,
                    drill: via.drill,
                    net: params.net,
                    from: via.from.unwrap_or(stack[0]),
                    to: via.to.unwrap_or(stack[stack.len() - 1]),
                    micro: via.micro,
                    fill: None,
                    locked: false,
                };
                select.push(via.id);
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Via(via),
                });
            }
            if requests.is_empty() {
                return Ok(Outcome::Read(
                    json!({"seq": null, "select": [], "changes": 0}),
                ));
            }
            let count = requests.len();
            Ok(Outcome::Commit {
                label: labels::ROUTE,
                requests,
                reply: json!({"select": select, "changes": count}),
            })
        }
        "pcb.presets" => Ok(Outcome::Read(to_value(&ew_pcb::presets::presets())?)),
        "pcb.makers" => Ok(Outcome::Read(to_value(&ew_model::rules::makers())?)),
        "pcb.applyPreset" => {
            let params: PresetParams = parse(params)?;
            board(project, params.doc)?;
            let preset = ew_pcb::presets::preset(&params.preset)
                .ok_or_else(|| EngineError::not_found(format!("no preset {}", params.preset)))?;
            let defaults = Rules::new(Id::from_u128(0), "Design rules");
            let current = rules(project).map_or(&defaults, |(_, r)| r);
            let new_rules = preset.apply_to(current);
            let Value::Object(rules_props) = to_value(&new_rules.props())? else {
                return Err(EngineError::internal("rules are not an object"));
            };
            let mut requests = vec![Request::SetProps {
                doc: params.doc,
                props: Map::from_iter([("stackup".to_owned(), to_value(&preset.stackup())?)]),
            }];
            if let Some((doc, _)) = rules(project) {
                requests.push(Request::SetProps {
                    doc,
                    props: rules_props,
                });
            } else {
                let doc = Id::random();
                requests.push(Request::AddDocument {
                    kind: DocumentKind::Rules,
                    name: "Design rules".into(),
                    path: None,
                    id: Some(doc),
                });
                requests.push(Request::SetProps {
                    doc,
                    props: rules_props,
                });
            }
            Ok(Outcome::Commit {
                label: labels::PRESET,
                requests,
                reply: json!({}),
            })
        }
        "pcb.dxfPreview" => {
            let params: DxfPreviewParams = parse(params)?;
            Ok(Outcome::Read(to_value(&read_dxf(
                &params.path,
                params.scale,
            )?)?))
        }
        "pcb.addRoom" => {
            let params: RoomParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let name = params.name.trim().to_owned();
            if name.is_empty() {
                return Err(EngineError::invalid_params("a room needs a name"));
            }
            if pcb.rooms.iter().any(|r| r.name == name) {
                return Err(EngineError::conflict(format!(
                    "there is a room named {name} already"
                )));
            }
            if params.outline.len() < 3 {
                return Err(EngineError::invalid_params(
                    "a room needs at least three corners",
                ));
            }
            let room = ew_model::pcb::Room {
                id: Id::random(),
                name,
                outline: params.outline,
                locked: false,
            };
            let id = room.id;
            Ok(Outcome::Commit {
                label: labels::ROOM,
                requests: vec![Request::Insert {
                    doc: params.doc,
                    object: Object::Room(room),
                }],
                reply: json!({"select": [id], "id": id}),
            })
        }
        "pcb.placeInRoom" => {
            let params: PlaceInRoomParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let room = pcb
                .rooms
                .get(params.room)
                .ok_or_else(|| EngineError::not_found(format!("no room {}", params.room)))?;
            let r = ew_model::units::Rect::from_points(room.outline.iter().copied())
                .ok_or_else(|| EngineError::invalid_params("the room has no area"))?;
            let parts = by_designator(
                params
                    .ids
                    .iter()
                    .filter_map(|id| pcb.footprints.get(*id))
                    .filter(|fp| !fp.locked)
                    .collect(),
            );
            if parts.is_empty() {
                return Err(EngineError::invalid_params(
                    "select the parts to place (unlocked footprints)",
                ));
            }
            #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
            let gap = params.gap.unwrap_or(1_000_000).max(0) as f64;
            let (placed, overflow) = ew_pcb::edit::pack(
                &parts,
                below_label(room, r),
                Some(&room.outline),
                gap,
                500_000.0,
            );
            let names = |ids: Vec<Id>| -> Vec<String> {
                ids.iter()
                    .filter_map(|id| pcb.footprints.get(*id).map(|fp| fp.designator.clone()))
                    .collect()
            };
            let placed_ids: Vec<Id> = placed.iter().map(|(id, _)| *id).collect();
            Ok(Outcome::Commit {
                label: labels::PLACE_IN_ROOM,
                requests: moves(params.doc, pcb, &placed),
                reply: json!({
                    "placed": names(placed_ids.clone()),
                    "noRoom": names(overflow),
                    "select": placed_ids,
                }),
            })
        }
        "pcb.roomsFromSheets" => rooms_from_sheets(project, &parse(params)?),
        "pcb.addDimension" => {
            let params: DimensionParams = parse(params)?;
            board(project, params.doc)?;
            if params.start == params.end {
                return Err(EngineError::invalid_params(
                    "start and end are the same point",
                ));
            }
            if params.kind == ew_model::dimension::DimensionKind::Leader
                && params.text.trim().is_empty()
            {
                return Err(EngineError::invalid_params("a leader needs a text"));
            }
            let mut dim = ew_model::dimension::new_dimension(
                Id::random(),
                params.layer.unwrap_or(ew_model::layer::Layer::User(1)),
                params.kind,
                params.start,
                params.end,
                params.offset,
            );
            dim.text = params.text;
            let id = dim.id;
            Ok(Outcome::Commit {
                label: labels::DIMENSION,
                requests: vec![Request::Insert {
                    doc: params.doc,
                    object: Object::Dimension(dim),
                }],
                reply: json!({"select": [id], "id": id}),
            })
        }
        "pcb.addImage" => {
            let params: ImageParams = parse(params)?;
            board(project, params.doc)?;
            let bitmap = ew_pcb::bitmap::Bitmap::from_rows(&params.rows)
                .map_err(|e| EngineError::invalid_params(e.to_string()))?;
            let bitmap = if params.invert {
                bitmap.inverted()
            } else {
                bitmap
            };
            picture_outcome(
                labels::IMAGE,
                params.doc,
                params.layer,
                &bitmap,
                params.pixel,
                params.center,
            )
        }
        "pcb.addQrCode" => {
            let params: QrParams = parse(params)?;
            board(project, params.doc)?;
            if params.text.is_empty() {
                return Err(EngineError::invalid_params("the text is empty"));
            }
            let bitmap = ew_pcb::bitmap::Bitmap::qr(&params.text, params.ecc, params.quiet.min(10))
                .map_err(|e| EngineError::invalid_params(e.to_string()))?;
            let bitmap = if params.invert {
                bitmap.inverted()
            } else {
                bitmap
            };
            let modules = i64::try_from(bitmap.width()).unwrap_or(1).max(1);
            picture_outcome(
                labels::QR_CODE,
                params.doc,
                params.layer,
                &bitmap,
                params.size / modules,
                params.center,
            )
        }
        "pcb.importDxf" => {
            let params: DxfParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let drawing = read_dxf(&params.path, params.scale)?;
            let shapes: Vec<&ew_model::shape::Geometry> = drawing
                .shapes
                .iter()
                .filter(|(layer, _)| params.layers.as_ref().is_none_or(|l| l.contains(layer)))
                .map(|(_, g)| g)
                .collect();
            if shapes.is_empty() {
                return Err(EngineError::invalid_params(
                    "the drawing has no shapes to import",
                ));
            }
            let bounds = ew_model::units::Rect::from_points(shapes.iter().flat_map(|g| g.points()));
            // The board's y axis points up: the lower left corner is the minimum.
            let shift = match (params.origin, bounds) {
                (Some(origin), Some(b)) => {
                    ew_model::units::Point::new(origin.x - b.min.x, origin.y - b.min.y)
                }
                _ => ew_model::units::Point::ORIGIN,
            };
            let mut requests = Vec::new();
            if params.replace {
                for shape in pcb.shapes.iter().filter(|s| s.layer == params.layer) {
                    requests.push(Request::Delete {
                        doc: params.doc,
                        id: shape.id,
                    });
                }
            }
            let width = params.width.unwrap_or(100_000);
            let mut select = Vec::new();
            for geometry in shapes {
                let moved = ew_pcb::edit::shifted(geometry, shift);
                let shape = ew_model::pcb::BoardShape {
                    id: Id::random(),
                    layer: params.layer,
                    geometry: moved,
                    width,
                    filled: false,
                };
                select.push(shape.id);
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::BoardShape(shape),
                });
            }
            let count = select.len();
            Ok(Outcome::Commit {
                label: labels::DXF,
                requests,
                reply: json!({"select": select, "shapes": count}),
            })
        }
        "pcb.exportSpecctra" => {
            let params: DocParams = parse(params)?;
            let doc = params
                .doc
                .ok_or_else(|| EngineError::invalid_params("missing doc"))?;
            let pcb = board(project, doc)?;
            let mut set = ew_pcb::rules::RuleSet::new(rules(project).map(|(_, r)| r));
            set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
            let text = ew_pcb::specctra::write_dsn(&ew_pcb::specctra::DsnInput {
                pcb,
                rules: &set,
                host: concat!("ElectronicWerk ", env!("CARGO_PKG_VERSION")),
            });
            Ok(Outcome::Read(json!({
                "file": format!("{}.dsn", ew_output::job::sanitize(&pcb.name)),
                "text": text,
            })))
        }
        "pcb.importSession" => {
            let params: SessionParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let text = std::fs::read_to_string(&params.path).map_err(|error| {
                EngineError::invalid_params(format!("cannot read {}: {error}", params.path))
            })?;
            let session = ew_pcb::specctra::read_ses(&text)
                .map_err(|error| EngineError::invalid_params(error.0))?;
            let mut set = ew_pcb::rules::RuleSet::new(rules(project).map(|(_, r)| r));
            set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
            let plan = ew_pcb::specctra::plan_session(pcb, &set, &session);
            if plan.tracks.is_empty() && plan.vias.is_empty() {
                return Err(EngineError::invalid_params(
                    "the session has no routing for the nets of this board",
                ));
            }
            let mut requests = Vec::new();
            for id in plan.remove_tracks.iter().chain(&plan.remove_vias) {
                requests.push(Request::Delete {
                    doc: params.doc,
                    id: *id,
                });
            }
            let reply = json!({
                "tracks": plan.tracks.len(),
                "vias": plan.vias.len(),
                "removedTracks": plan.remove_tracks.len(),
                "removedVias": plan.remove_vias.len(),
                "unknownNets": plan.unknown_nets,
                "unknownLayers": plan.unknown_layers,
            });
            for track in plan.tracks {
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Track(track),
                });
            }
            for via in plan.vias {
                requests.push(Request::Insert {
                    doc: params.doc,
                    object: Object::Via(via),
                });
            }
            Ok(Outcome::Commit {
                label: labels::SESSION,
                requests,
                reply,
            })
        }
        "pcb.gerberPreview" => {
            let params: GerberPreviewParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let mut free = free_user_layers(pcb).into_iter();
            let mut files = Vec::new();
            for path in &params.paths {
                let (name, kind, image) = read_gerber(path)?;
                let function = ew_output::viewer::function_of(&ew_output::viewer::ViewerFile {
                    name: name.clone(),
                    image: image.clone(),
                });
                // In board orientation (y down), nanometres.
                // Gerber and the board both have y pointing up.
                let bounds = image.bounds().map(|[x0, y0, x1, y1]| {
                    let (low, high) = (V::new(x0, y0).point(), V::new(x1, y1).point());
                    [low.x, low.y, high.x, high.y]
                });
                files.push(json!({
                    "path": path,
                    "name": name,
                    "kind": kind,
                    "function": function,
                    "objects": image.objects.len(),
                    "bounds": bounds,
                    "layer": free.next().map(|l| l.to_string()),
                }));
            }
            Ok(Outcome::Read(json!({ "files": files })))
        }
        "pcb.importGerbers" => {
            let params: GerberImportParams = parse(params)?;
            board(project, params.doc)?;
            if params.files.is_empty() {
                return Err(EngineError::invalid_params("no files to import"));
            }
            let mut drawings = Vec::new();
            for file in &params.files {
                let (name, _, image) = read_gerber(&file.path)?;
                // File coordinates and the board both have y pointing up.
                let areas: Vec<Vec<ew_model::units::Point>> = ew_output::reference::areas(&image)
                    .into_iter()
                    .map(|ring| ring.into_iter().map(V::point).collect())
                    .collect();
                drawings.push((name, file.layer, areas));
            }
            let bounds = ew_model::units::Rect::from_points(
                drawings
                    .iter()
                    .flat_map(|(_, _, areas)| areas.iter().flatten().copied()),
            );
            let shift = match (params.origin, bounds) {
                (Some(origin), Some(b)) => {
                    ew_model::units::Point::new(origin.x - b.min.x, origin.y - b.min.y)
                }
                _ => ew_model::units::Point::ORIGIN,
            };
            let pcb = board(project, params.doc)?;
            let mut requests = Vec::new();
            if params.replace {
                let targets: Vec<ew_model::layer::Layer> =
                    params.files.iter().map(|f| f.layer).collect();
                for shape in pcb.shapes.iter().filter(|s| targets.contains(&s.layer)) {
                    requests.push(Request::Delete {
                        doc: params.doc,
                        id: shape.id,
                    });
                }
            }
            let mut layers = Vec::new();
            let mut total = 0;
            for (name, layer, areas) in drawings {
                let count = areas.len();
                for ring in areas {
                    let points = ring
                        .into_iter()
                        .map(|p| ew_model::units::Point::new(p.x + shift.x, p.y + shift.y))
                        .collect();
                    requests.push(Request::Insert {
                        doc: params.doc,
                        object: Object::BoardShape(ew_model::pcb::BoardShape {
                            id: Id::random(),
                            layer,
                            geometry: ew_model::shape::Geometry::Polygon { points },
                            width: 0,
                            filled: true,
                        }),
                    });
                }
                total += count;
                layers.push(json!({"file": name, "layer": layer.to_string(), "shapes": count}));
            }
            if total == 0 {
                return Err(EngineError::invalid_params(
                    "the files have nothing to draw",
                ));
            }
            Ok(Outcome::Commit {
                label: labels::GERBER,
                requests,
                reply: json!({"shapes": total, "layers": layers}),
            })
        }
        "pcb.validateRule" => {
            let params: ValidateParams = parse(params)?;
            Ok(Outcome::Read(
                match ew_pcb::rules::validate(&params.condition) {
                    None => json!({"ok": true}),
                    Some((message, position)) => {
                        json!({"ok": false, "message": message, "position": position})
                    }
                },
            ))
        }
        "pcb.exclude" => {
            let params: ExcludeParams = parse(params)?;
            let pcb = board(project, params.doc)?;
            let mut list = pcb.drc_exclusions.clone();
            if params.excluded {
                for key in params.keys {
                    if !list.contains(&key) {
                        list.push(key);
                    }
                }
            } else {
                list.retain(|key| !params.keys.contains(key));
            }
            list.sort();
            if let Some(report) = cache.reports.get_mut(&params.doc) {
                for finding in &mut report.findings {
                    finding.excluded = list.contains(&finding.key);
                }
            }
            Ok(Outcome::Commit {
                label: labels::EXCLUDE,
                requests: vec![Request::SetProps {
                    doc: params.doc,
                    props: Map::from_iter([("drcExclusions".to_owned(), json!(list))]),
                }],
                reply: json!({}),
            })
        }
        other => Err(EngineError::new(
            ErrorCode::MethodNotFound,
            format!("unknown method `{other}`"),
        )),
    }
}

/// Findings for the differences between schematic and board.
#[allow(clippy::too_many_lines, reason = "one arm per kind of difference")]
fn parity(project: &Project, pcb: &Pcb, rules: Option<&Rules>) -> Vec<drc::Finding> {
    use ew_pcb::sync::Change;
    let connectivity = ew_schematic::analyze(project);
    let has_parts = !ew_pcb::sync::parts(project, &connectivity).0.is_empty();
    if !has_parts {
        return Vec::new();
    }
    let defaults = DrcSettings::default();
    let settings = rules.map_or(&defaults, |r| &r.drc);
    let diff = ew_pcb::sync::diff(project, &connectivity, pcb);
    let mut out = Vec::new();
    for change in &diff.changes {
        let (code, at, targets, args): (
            &str,
            ew_model::units::Point,
            Vec<drc::Target>,
            Vec<(&str, String)>,
        ) = match change {
            Change::AddFootprint { designator, .. } => (
                "missing-footprint",
                ew_model::units::Point::ORIGIN,
                Vec::new(),
                vec![("designator", designator.clone())],
            ),
            Change::RemoveFootprint { id, designator } => (
                "extra-footprint",
                pcb.footprints
                    .get(*id)
                    .map_or(ew_model::units::Point::ORIGIN, |fp| fp.at),
                vec![drc::Target { id: *id, pad: None }],
                vec![("designator", designator.clone())],
            ),
            Change::SetPadNet {
                id,
                designator,
                pad,
                from,
                to,
            } => {
                let fp = pcb.footprints.get(*id);
                let index = fp.and_then(|fp| fp.pads.iter().position(|p| p.number == *pad));
                let at = fp.map_or(ew_model::units::Point::ORIGIN, |fp| {
                    let xf = ew_pcb::items::footprint_xform(fp);
                    index
                        .and_then(|i| fp.pads.get(i))
                        .map_or(fp.at, |p| xf.apply(V::of(p.at)).point())
                });
                (
                    "net-mismatch",
                    at,
                    vec![drc::Target {
                        id: *id,
                        pad: index,
                    }],
                    vec![
                        ("pad", format!("{designator}-{pad}")),
                        ("board", from.clone().unwrap_or_default()),
                        ("schematic", to.clone().unwrap_or_default()),
                    ],
                )
            }
            _ => continue,
        };
        let severity = settings.severity(code);
        if severity == ErcSeverity::Ignore {
            continue;
        }
        let message = match code {
            "missing-footprint" => {
                format!("{} is in the schematic but not on the board", args[0].1)
            }
            "extra-footprint" => format!("{} is on the board but not in the schematic", args[0].1),
            _ => format!(
                "Pad {} is on net {} on the board but on {} in the schematic",
                args[0].1,
                if args[1].1.is_empty() {
                    "(none)"
                } else {
                    &args[1].1
                },
                if args[2].1.is_empty() {
                    "(none)"
                } else {
                    &args[2].1
                }
            ),
        };
        let key = format!(
            "{code}:{}",
            args.iter()
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
                .join("/")
        );
        out.push(drc::Finding {
            code: code.to_owned(),
            severity,
            message,
            args: args.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
            at,
            layer: None,
            point: None,
            targets,
            key,
            excluded: false,
        });
    }
    out
}

/// The design rules with what the editors need around them: the checks
/// with their severities and, for a board, which nets fall into which
/// class.
fn rules_info(project: &Project, doc: Option<Id>) -> Result<Value, EngineError> {
    let found = rules(project);
    let defaults = Rules::new(Id::from_u128(0), "Design rules");
    let (rules_doc, rules) = found.map_or((None, &defaults), |(id, r)| (Some(id), r));
    let settings: &DrcSettings = &rules.drc;
    let checks: Vec<Value> = DRC_CHECKS
        .iter()
        .map(|(code, default)| {
            json!({
                "code": code,
                "default": default,
                "severity": settings.severity(code),
            })
        })
        .collect();
    let mut classes: BTreeMap<String, Vec<String>> = rules
        .net_classes
        .iter()
        .map(|class| (class.name.clone(), Vec::new()))
        .collect();
    if let Some(doc) = doc {
        let pcb = board(project, doc)?;
        let set = ew_pcb::rules::RuleSet::new(Some(rules));
        for net in &pcb.nets {
            let class = set.class_name(&net.name, &net.class);
            classes.entry(class).or_default().push(net.name.clone());
        }
        for nets in classes.values_mut() {
            nets.sort_by(|a, b| ew_schematic::connectivity::natural_cmp(a, b));
        }
    }
    let errors = ew_pcb::rules::RuleSet::new(Some(rules)).errors;
    Ok(json!({
        "doc": rules_doc,
        "rules": rules.props(),
        "checks": checks,
        "nets": classes,
        "errors": errors,
        "severities": [ErcSeverity::Error, ErcSeverity::Warning, ErcSeverity::Ignore],
    }))
}

/// The impedance view of a board: the interfaces of the beginner mode, the
/// structure of every copper layer and every profile on every layer.
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn impedance_table(pcb: &Pcb, rules: Option<&Rules>) -> Value {
    let set = ew_pcb::rules::RuleSet::new(rules);
    let layers: Vec<ew_model::layer::CopperLayer> = pcb.stackup.copper_layers().collect();
    let structures: Vec<Value> = layers
        .iter()
        .map(|&layer| {
            json!({
                "layer": layer,
                "structure": ew_pcb::impedance::structure(&pcb.stackup, layer),
            })
        })
        .collect();
    let min_width = set.constraints.min_track_width as f64;
    let profiles: Vec<Value> = set
        .profiles
        .iter()
        .map(|profile| {
            // The smallest gap: the largest clearance of the classes that
            // use the profile (at least the board minimum).
            let clearance = rules
                .and_then(|r| {
                    r.net_classes
                        .iter()
                        .filter(|c| c.impedance == profile.name)
                        .map(|c| c.clearance)
                        .max()
                })
                .unwrap_or(0)
                .max(set.constraints.min_clearance) as f64;
            let per_layer: Vec<Value> = layers
                .iter()
                .map(|&layer| {
                    json!({
                        "layer": layer,
                        "layout": ew_pcb::impedance::layout(profile, &pcb.stackup, layer, min_width, clearance),
                    })
                })
                .collect();
            json!({"profile": profile, "layers": per_layer})
        })
        .collect();
    json!({
        "presets": ew_pcb::impedance::PRESETS,
        "layers": structures,
        "profiles": profiles,
    })
}

/// Updates for the zones of a board whose fill changes when they are filled
/// again.
pub(crate) fn refill(doc: Id, pcb: &Pcb, rules: Option<&Rules>) -> Vec<Request> {
    ew_pcb::fill::fill(pcb, rules, None)
        .into_iter()
        .filter_map(|filled| {
            let zone = pcb.zones.get(filled.zone)?;
            (zone.filled != filled.areas).then(|| {
                let mut zone = zone.clone();
                zone.filled = filled.areas;
                Request::Update {
                    doc,
                    object: Object::Zone(zone),
                }
            })
        })
        .collect()
}

/// A preview of meanders: the new tracks and the tracks they replace, as
/// `pcb.editPreview` shows them.
fn tuned_preview(mut reply: Value, hidden: &[Id], tracks: &[ew_model::pcb::Track]) -> Value {
    if let Some(map) = reply.as_object_mut() {
        map.insert("hidden".into(), json!(hidden));
        map.insert(
            "tracks".into(),
            json!(
                tracks
                    .iter()
                    .map(|t| json!({"layer": t.layer, "width": t.width, "start": t.start, "end": t.end}))
                    .collect::<Vec<_>>()
            ),
        );
    }
    reply
}

/// The differential pairs of a board with the routed length of both nets
/// and their difference (skew), in nm.
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn pair_table(pcb: &Pcb) -> Value {
    let length = |net: Id| -> f64 {
        pcb.tracks
            .iter()
            .filter(|t| t.net == Some(net))
            .map(|t| V::of(t.start).dist(V::of(t.end)))
            .sum()
    };
    let name = |net: Id| pcb.nets.get(net).map_or(String::new(), |n| n.name.clone());
    let pairs: Vec<Value> = ew_pcb::pairs::pairs(pcb)
        .into_iter()
        .map(|pair| {
            let (p, n) = (length(pair.positive), length(pair.negative));
            json!({
                "name": pair.name,
                "positive": {"net": pair.positive, "name": name(pair.positive), "length": p},
                "negative": {"net": pair.negative, "name": name(pair.negative), "length": n},
                "skew": (p - n).abs(),
            })
        })
        .collect();
    json!({ "pairs": pairs })
}

/// The straight tracks of a segment of a new route.
fn straight_tracks(
    net: Option<Id>,
    segment: &Segment,
    width: ew_model::units::Nm,
) -> impl Iterator<Item = ew_model::pcb::Track> + '_ {
    segment
        .points
        .windows(2)
        .filter(|pair| pair[0] != pair[1])
        .map(move |pair| ew_model::pcb::Track {
            id: Id::random(),
            layer: segment.layer,
            net,
            width: segment.width.unwrap_or(width),
            start: pair[0],
            end: pair[1],
            mid: None,
            locked: false,
        })
}

/// Segments of a new route joined where they run into each other: on the
/// same layer, with the same width and without a via at the joint.
struct RouteChain {
    layer: ew_model::layer::CopperLayer,
    width: ew_model::units::Nm,
    points: Vec<V>,
}

fn route_chains(
    segments: &[Segment],
    vias: &[NewVia],
    width: ew_model::units::Nm,
) -> Vec<RouteChain> {
    let mut out: Vec<RouteChain> = Vec::new();
    let mut last_end: Option<ew_model::units::Point> = None;
    for segment in segments.iter().filter(|s| s.points.len() >= 2) {
        let own_width = segment.width.unwrap_or(width);
        let first = segment.points[0];
        let joins = last_end == Some(first)
            && !vias.iter().any(|v| v.at == first)
            && out
                .last()
                .is_some_and(|c| c.layer == segment.layer && c.width == own_width);
        let points = segment.points.iter().map(|p| V::of(*p));
        match out.last_mut() {
            Some(chain) if joins => chain.points.extend(points.skip(1)),
            _ => out.push(RouteChain {
                layer: segment.layer,
                width: own_width,
                points: points.collect(),
            }),
        }
        last_end = segment.points.last().copied();
    }
    out
}

/// The copper of a route that pushes in push-and-shove mode: its segments
/// and its vias (on every layer between their first and last one).
#[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
fn heads(
    pcb: &Pcb,
    net: Option<Id>,
    width: f64,
    segments: &[Segment],
    vias: &[NewVia],
) -> Vec<ew_pcb::shove::Head> {
    let stack: Vec<ew_model::layer::CopperLayer> = pcb.stackup.copper_layers().collect();
    let mut out: Vec<ew_pcb::shove::Head> = segments
        .iter()
        .filter(|s| s.points.len() >= 2)
        .map(|s| ew_pcb::shove::Head {
            layers: vec![s.layer],
            net,
            width: s.width.map_or(width, |w| w as f64),
            points: s.points.iter().map(|p| V::of(*p)).collect(),
        })
        .collect();
    for via in vias {
        let index = |layer: Option<ew_model::layer::CopperLayer>, fallback: usize| {
            layer
                .and_then(|l| stack.iter().position(|own| *own == l))
                .unwrap_or(fallback)
        };
        let (a, b) = (
            index(via.from, 0),
            index(via.to, stack.len().saturating_sub(1)),
        );
        out.push(ew_pcb::shove::Head {
            layers: stack[a.min(b)..=a.max(b)].to_vec(),
            net,
            width: via.diameter as f64,
            points: vec![V::of(via.at)],
        });
    }
    out
}

/// What a push changes, for the preview: the pushed tracks (`tracks`) and
/// the tracks they replace (`hidden`).
fn shove_preview(shoved: &ew_pcb::shove::Shoved) -> Value {
    let tracks: Vec<Value> = shoved
        .added
        .iter()
        .map(|t| json!({"layer": t.layer, "width": t.width, "start": t.start, "end": t.end}))
        .collect();
    json!({ "tracks": tracks, "hidden": shoved.removed })
}

/// The tracks an edit would leave, for a preview: the changed and new
/// tracks (`tracks`) and the objects they replace or remove (`hidden`).
fn track_preview(changes: &[ew_schematic::edit::Change]) -> Value {
    use ew_model::object::Object;
    use ew_schematic::edit::Change;
    let mut tracks = Vec::new();
    let mut hidden = Vec::new();
    for change in changes {
        match change {
            Change::Update {
                object: Object::Track(track),
                ..
            }
            | Change::Insert {
                object: Object::Track(track),
                ..
            } => {
                if matches!(change, Change::Update { .. }) {
                    hidden.push(track.id);
                }
                tracks.push(json!({
                    "layer": track.layer,
                    "width": track.width,
                    "start": track.start,
                    "end": track.end,
                }));
            }
            Change::Update { object, .. } => hidden.push(object.id()),
            Change::Delete { id, .. } => hidden.push(*id),
            Change::Insert { .. } => {}
        }
    }
    json!({ "tracks": tracks, "hidden": hidden })
}
