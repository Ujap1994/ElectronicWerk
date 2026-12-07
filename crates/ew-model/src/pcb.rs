//! Printed circuit boards.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::collection::Collection;
use crate::dimension::Dimension;
use crate::id::Id;
use crate::layer::{CopperLayer, Layer, LayerSpec, Side};
use crate::shape::Geometry;
use crate::text::TextStyle;
use crate::units::{Angle, Nm, Point, Rect, Size, Vec3, um};
use crate::{default_true, impl_keyed, is_default};

/// Kind of dielectric layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DielectricKind {
    /// Rigid core laminate.
    #[default]
    Core,
    /// Prepreg (bonding layer).
    Prepreg,
}

/// One physical layer of the board stack-up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StackupLayer {
    /// Silkscreen print.
    #[serde(rename_all = "camelCase")]
    Silkscreen {
        /// Board side.
        side: Side,
        /// Colour name, for example `white`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        color: String,
    },
    /// Solder mask.
    #[serde(rename_all = "camelCase")]
    SolderMask {
        /// Board side.
        side: Side,
        /// Thickness.
        thickness: Nm,
        /// Colour name, for example `green`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        color: String,
    },
    /// Copper.
    #[serde(rename_all = "camelCase")]
    Copper {
        /// Which copper layer.
        layer: CopperLayer,
        /// User name (empty: the default name is shown).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        /// Thickness.
        thickness: Nm,
    },
    /// Insulating material between copper layers.
    #[serde(rename_all = "camelCase")]
    Dielectric {
        /// Core or prepreg.
        kind: DielectricKind,
        /// Thickness.
        thickness: Nm,
        /// Material, for example `FR4`.
        material: String,
        /// Relative permittivity.
        epsilon_r: f64,
        /// Loss tangent.
        loss_tangent: f64,
    },
}

impl StackupLayer {
    /// Thickness of the layer (silkscreen counts as 0).
    #[must_use]
    pub const fn thickness(&self) -> Nm {
        match self {
            Self::Silkscreen { .. } => 0,
            Self::SolderMask { thickness, .. }
            | Self::Copper { thickness, .. }
            | Self::Dielectric { thickness, .. } => *thickness,
        }
    }
}

/// Standard copper thickness (35 µm, 1 oz/ft²).
pub const COPPER_1OZ: Nm = um(35);
/// Standard solder mask thickness.
pub const MASK_THICKNESS: Nm = um(10);
/// Standard board thickness (1.6 mm).
pub const STANDARD_THICKNESS: Nm = um(1_600);

/// The layer stack of a board, from top to bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stackup {
    /// Layers from top to bottom.
    pub layers: Vec<StackupLayer>,
    /// Surface finish, for example `HASL` or `ENIG`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub finish: String,
}

impl Stackup {
    /// A standard FR4 stack with `copper_layers` copper layers (at least 1)
    /// and the given total thickness.
    #[must_use]
    pub fn standard(copper_layers: u8, thickness: Nm) -> Self {
        let copper = CopperLayer::stack(copper_layers.max(1));
        let count = i64::try_from(copper.len()).unwrap_or(1);
        let dielectrics = (count - 1).max(1);
        let masks = if count > 1 { 2 } else { 1 };
        let fixed = count * COPPER_1OZ + masks * MASK_THICKNESS;
        let available = (thickness - fixed).max(dielectrics * um(50));
        let each = available / dielectrics;
        let first_extra = available - each * dielectrics;

        let mut layers = vec![
            StackupLayer::Silkscreen {
                side: Side::Top,
                color: "white".into(),
            },
            StackupLayer::SolderMask {
                side: Side::Top,
                thickness: MASK_THICKNESS,
                color: "green".into(),
            },
        ];
        for (index, layer) in copper.iter().enumerate() {
            layers.push(StackupLayer::Copper {
                layer: *layer,
                name: String::new(),
                thickness: COPPER_1OZ,
            });
            if index + 1 < copper.len() || copper.len() == 1 {
                let kind = if copper.len() <= 2 || index % 2 == 1 {
                    DielectricKind::Core
                } else {
                    DielectricKind::Prepreg
                };
                layers.push(StackupLayer::Dielectric {
                    kind,
                    thickness: each + if index == 0 { first_extra } else { 0 },
                    material: "FR4".into(),
                    epsilon_r: 4.5,
                    loss_tangent: 0.02,
                });
            }
        }
        if copper.len() > 1 {
            layers.extend([
                StackupLayer::SolderMask {
                    side: Side::Bottom,
                    thickness: MASK_THICKNESS,
                    color: "green".into(),
                },
                StackupLayer::Silkscreen {
                    side: Side::Bottom,
                    color: "white".into(),
                },
            ]);
        }
        Self {
            layers,
            finish: "HASL".into(),
        }
    }

    /// The copper layers from top to bottom.
    pub fn copper_layers(&self) -> impl Iterator<Item = CopperLayer> + '_ {
        self.layers.iter().filter_map(|layer| match layer {
            StackupLayer::Copper { layer, .. } => Some(*layer),
            _ => None,
        })
    }

    /// The thickness of a copper layer (35 µm if the stack-up lacks it).
    #[must_use]
    pub fn copper_thickness(&self, copper: CopperLayer) -> Nm {
        self.layers
            .iter()
            .find_map(|layer| match layer {
                StackupLayer::Copper {
                    layer, thickness, ..
                } if *layer == copper && *thickness > 0 => Some(*thickness),
                _ => None,
            })
            .unwrap_or(COPPER_1OZ)
    }

    /// Number of copper layers.
    #[must_use]
    pub fn copper_count(&self) -> u8 {
        u8::try_from(self.copper_layers().count()).unwrap_or(u8::MAX)
    }

    /// Total thickness.
    #[must_use]
    pub fn thickness(&self) -> Nm {
        self.layers.iter().map(StackupLayer::thickness).sum()
    }

    /// `true` if `layer` exists in this stack-up (non-copper layers always
    /// exist).
    #[must_use]
    pub fn has_layer(&self, layer: Layer) -> bool {
        match layer {
            Layer::Copper(copper) => self.copper_layers().any(|own| own == copper),
            _ => true,
        }
    }
}

/// An electrical net on the board.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Net {
    /// Object id.
    pub id: Id,
    /// Net name.
    pub name: String,
    /// Net class name (empty: `Default`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
}

/// Pad mounting type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadKind {
    /// Surface-mount pad.
    #[default]
    Smd,
    /// Plated through-hole pad.
    ThroughHole,
    /// Non-plated hole (mounting hole).
    NpThroughHole,
    /// Edge connector contact (no paste).
    Connector,
}

/// Pad shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadShape {
    /// Circle (diameter = width).
    Circle,
    /// Rectangle.
    Rect,
    /// Obround (stadium).
    Oval,
    /// Rectangle with rounded corners.
    RoundRect {
        /// Corner radius in thousandths of the shorter side (0–500).
        ratio: u16,
    },
    /// A trapezoid: the size plus a delta applied to opposite edges.
    Trapezoid {
        /// Edge delta.
        delta: Size,
    },
    /// A custom polygon relative to the pad centre.
    Custom {
        /// Outline.
        points: Vec<Point>,
    },
}

/// A drilled hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drill {
    /// Hole diameter (slot width for slots).
    pub diameter: Nm,
    /// Slot length along the pad's x axis, for oval holes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_length: Option<Nm>,
    /// Hole offset from the pad centre.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: Point,
}

/// The copper layers a padstack entry is for, seen from the footprint's
/// own side (the front is the pad's shape itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadStackLayers {
    /// Every inner layer (that has no entry of its own).
    Inner,
    /// The back (the bottom for a part on the top).
    Back,
    /// One inner layer, counted from the footprint's own front (1 is the
    /// first inner layer below it).
    Layer(u8),
}

/// The copper of a pad on some layers, where it differs from the pad.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadLayerShape {
    /// Which layers.
    pub layers: PadStackLayers,
    /// Shape.
    pub shape: PadShape,
    /// Size.
    pub size: Size,
}

/// How a via is filled and covered (IPC-4761 types I to VII).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViaFill {
    /// Type I: tented with a dry film mask.
    Tented,
    /// Type II: tented and covered with liquid mask.
    TentedCovered,
    /// Type III: plugged.
    Plugged,
    /// Type IV: plugged and covered.
    PluggedCovered,
    /// Type V: filled (non-conductive or conductive paste).
    Filled,
    /// Type VI: filled and covered with mask.
    FilledCovered,
    /// Type VII: filled and capped with plated copper (via in pad).
    FilledCapped,
}

impl ViaFill {
    /// The IPC-4761 type number (1 to 7).
    #[must_use]
    pub const fn ipc_type(self) -> u8 {
        match self {
            Self::Tented => 1,
            Self::TentedCovered => 2,
            Self::Plugged => 3,
            Self::PluggedCovered => 4,
            Self::Filled => 5,
            Self::FilledCovered => 6,
            Self::FilledCapped => 7,
        }
    }

    /// `true` if solder mask covers the via (no mask opening).
    #[must_use]
    pub const fn covered(self) -> bool {
        matches!(
            self,
            Self::Tented | Self::TentedCovered | Self::PluggedCovered | Self::FilledCovered
        )
    }
}

/// A footprint pad. Coordinates are relative to the footprint origin, as seen
/// from the top.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pad {
    /// Pad id.
    pub id: Id,
    /// Pad number (matches the symbol pin number).
    pub number: String,
    /// Net on the board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Id>,
    /// Mounting type.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: PadKind,
    /// Shape.
    pub shape: PadShape,
    /// Centre.
    pub at: Point,
    /// Rotation relative to the footprint.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: Angle,
    /// Size.
    pub size: Size,
    /// Hole, for through-hole pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<Drill>,
    /// Layers the pad exists on.
    pub layers: Vec<LayerSpec>,
    /// Clearance override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<Nm>,
    /// Solder mask expansion override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin: Option<Nm>,
    /// Other copper on some layers (a padstack): a shape and size for the
    /// inner layers and for the back of a through-hole pad. Empty: the
    /// pad's shape on every layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stack: Vec<PadLayerShape>,
    /// Solder paste margin override (negative shrinks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_margin: Option<Nm>,
}

/// A drawn graphic inside a footprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Graphic {
    /// Layer.
    pub layer: Layer,
    /// Geometry.
    pub geometry: Geometry,
    /// Line width.
    pub width: Nm,
    /// Filled (closed shapes only).
    #[serde(default, skip_serializing_if = "is_default")]
    pub filled: bool,
}

/// What a footprint text shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FootprintTextKind {
    /// The reference designator.
    #[default]
    Designator,
    /// The value.
    Value,
    /// Free text.
    User,
}

/// A text inside a footprint.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintText {
    /// What the text shows.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: FootprintTextKind,
    /// Content for user texts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Layer.
    pub layer: Layer,
    /// Anchor relative to the footprint origin.
    pub at: Point,
    /// Rotation relative to the footprint.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: Angle,
    /// Style.
    pub style: TextStyle,
    /// Shown.
    #[serde(default = "default_true", skip_serializing_if = "Clone::clone")]
    pub visible: bool,
}

/// Scale factors of a 3D model, serialized as `[x, y, z]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scale3(pub [f64; 3]);

impl Default for Scale3 {
    fn default() -> Self {
        Self([1.0; 3])
    }
}

/// A 3D model attached to a footprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model3d {
    /// Model file (STEP or WRL), relative to the project or a library.
    pub path: String,
    /// Offset from the footprint origin.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: Vec3,
    /// Rotation about the x, y and z axes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: [Angle; 3],
    /// Scale factors.
    #[serde(default, skip_serializing_if = "is_default")]
    pub scale: Scale3,
    /// Hidden models are kept but not shown.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
}

/// How a part is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mounting {
    /// Surface mount.
    #[default]
    Smd,
    /// Through hole.
    ThroughHole,
    /// Neither (fiducials, logos, mounting holes).
    Other,
}

/// Footprint assembly attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FootprintAttributes {
    /// Mounting type.
    #[serde(skip_serializing_if = "is_default")]
    pub mounting: Mounting,
    /// Leave out of the bill of materials.
    #[serde(skip_serializing_if = "is_default")]
    pub exclude_from_bom: bool,
    /// Leave out of pick-and-place files.
    #[serde(skip_serializing_if = "is_default")]
    pub exclude_from_placement: bool,
    /// Do not populate.
    #[serde(skip_serializing_if = "is_default")]
    pub dnp: bool,
}

/// A footprint placed on the board. It carries its own copy of the
/// geometry, so a later library change never alters the board silently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintInstance {
    /// Object id.
    pub id: Id,
    /// The schematic component this footprint belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<Id>,
    /// Source footprint name in the project library.
    pub footprint: String,
    /// Reference designator.
    pub designator: String,
    /// Value.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    /// Origin position.
    pub at: Point,
    /// Rotation.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: Angle,
    /// Board side (bottom mirrors the footprint).
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: Side,
    /// Locked against moving.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    /// Pads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<Pad>,
    /// Graphics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<Graphic>,
    /// Texts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<FootprintText>,
    /// 3D models.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<Model3d>,
    /// Further parameters.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
    /// Assembly attributes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub attributes: FootprintAttributes,
    /// Keep-out areas that belong to the part and move with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<FootprintKeepout>,
    /// Net ties: groups of pad numbers whose pads join different nets on
    /// purpose (a star point, the sense lines of a shunt). The design rules
    /// check lets the pads of a group touch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_ties: Vec<Vec<String>>,
}

/// A keep-out area of a footprint, in the footprint's own coordinates
/// and seen from its own side (like its pads).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintKeepout {
    /// Name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The copper layers (the front is the footprint's own side).
    pub layers: Vec<CopperLayer>,
    /// Outline.
    pub outline: Vec<Point>,
    /// What is kept out.
    pub keepout: Keepout,
}

/// The net tie group of a pad: the index of the group its number is in.
#[must_use]
pub fn net_tie_group(ties: &[Vec<String>], number: &str) -> Option<usize> {
    ties.iter()
        .position(|group| group.iter().any(|n| n == number))
}

/// Placeholders of the designator that library footprints carry (KiCad,
/// Altium, Eagle and others).
const DESIGNATOR_PLACEHOLDERS: &[&str] = &[
    "REF**",
    "REF*",
    "${REFERENCE}",
    "Designator",
    ".Designator",
    ">NAME",
    "%R",
    "Ref**",
];
/// Placeholders of the value.
const VALUE_PLACEHOLDERS: &[&str] = &["${VALUE}", ".Comment", ">VALUE", "%V"];

impl FootprintInstance {
    /// The text a footprint text shows on the board. The designator and the
    /// value field always show the part's own designator and value, whatever
    /// placeholder the library footprint carries (`REF**`, `Designator`,
    /// `>NAME` …); a free text that is just such a placeholder shows them
    /// too, and `${REFERENCE}` and `${VALUE}` inside a text are replaced.
    #[must_use]
    pub fn shown_text(&self, text: &FootprintText) -> String {
        let own = |value: &str, fallback: &str| {
            if value.is_empty() {
                fallback.to_owned()
            } else {
                value.to_owned()
            }
        };
        let trimmed = text.text.trim();
        match text.kind {
            FootprintTextKind::Designator => own(&self.designator, &text.text),
            FootprintTextKind::Value => own(&self.value, &text.text),
            FootprintTextKind::User
                if DESIGNATOR_PLACEHOLDERS
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(trimmed)) =>
            {
                own(&self.designator, &text.text)
            }
            FootprintTextKind::User
                if VALUE_PLACEHOLDERS
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(trimmed)) =>
            {
                own(&self.value, &text.text)
            }
            FootprintTextKind::User => text
                .text
                .replace("${REFERENCE}", &self.designator)
                .replace("${VALUE}", &self.value),
        }
    }
}

/// A copper track segment (straight, or an arc through `mid`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    /// Object id.
    pub id: Id,
    /// Copper layer.
    pub layer: CopperLayer,
    /// Net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Id>,
    /// Width.
    pub width: Nm,
    /// Start point.
    pub start: Point,
    /// End point.
    pub end: Point,
    /// A point on the arc, for arc tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid: Option<Point>,
    /// Locked.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
}

/// A via.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Via {
    /// Object id.
    pub id: Id,
    /// Centre.
    pub at: Point,
    /// Pad diameter.
    pub diameter: Nm,
    /// Drill diameter.
    pub drill: Nm,
    /// Net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Id>,
    /// First copper layer.
    #[serde(default = "top_copper", skip_serializing_if = "is_top_copper")]
    pub from: CopperLayer,
    /// Last copper layer.
    #[serde(default = "bottom_copper", skip_serializing_if = "is_bottom_copper")]
    pub to: CopperLayer,
    /// Laser-drilled microvia.
    #[serde(default, skip_serializing_if = "is_default")]
    pub micro: bool,
    /// Filling and covering (IPC-4761); none: as the output settings say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ViaFill>,
    /// Locked.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
}

impl Pad {
    /// The pad as it is on a board copper layer: the shape of the padstack
    /// entry for that layer (`bottom`: the footprint is on the bottom side,
    /// so the board's top is the pad's back and its inner layers count
    /// from the other side; `copper_count`: the board's copper layers).
    #[must_use]
    pub fn on_copper(
        &self,
        layer: CopperLayer,
        bottom: bool,
        copper_count: u8,
    ) -> std::borrow::Cow<'_, Self> {
        self.on_own_copper(if bottom {
            layer.flipped(copper_count)
        } else {
            layer
        })
    }

    /// The pad on one of its own copper layers (the front is the pad's
    /// shape itself): the shape of the padstack entry for that layer.
    #[must_use]
    pub fn on_own_copper(&self, own: CopperLayer) -> std::borrow::Cow<'_, Self> {
        if self.stack.is_empty() {
            return std::borrow::Cow::Borrowed(self);
        }
        let entry = match own {
            CopperLayer::Top => None,
            CopperLayer::Bottom => self.stack.iter().find(|e| e.layers == PadStackLayers::Back),
            CopperLayer::Inner(n) => self
                .stack
                .iter()
                .find(|e| e.layers == PadStackLayers::Layer(n))
                .or_else(|| {
                    self.stack
                        .iter()
                        .find(|e| e.layers == PadStackLayers::Inner)
                }),
        };
        match entry {
            Some(e) => std::borrow::Cow::Owned(Self {
                shape: e.shape.clone(),
                size: e.size,
                stack: Vec::new(),
                ..self.clone()
            }),
            None => std::borrow::Cow::Borrowed(self),
        }
    }
}

/// The kind of a via by the layers it connects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViaType {
    /// Through the whole board.
    Through,
    /// From an outer layer to an inner layer.
    Blind,
    /// Between inner layers only.
    Buried,
    /// A laser-drilled microvia between neighbouring layers.
    Micro,
}

impl ViaType {
    /// The name used in files and rule conditions.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Through => "through",
            Self::Blind => "blind",
            Self::Buried => "buried",
            Self::Micro => "micro",
        }
    }
}

impl Via {
    /// The kind of this via: a microvia, or by its first and last layer.
    #[must_use]
    pub fn via_type(&self) -> ViaType {
        if self.micro {
            return ViaType::Micro;
        }
        let outer = |layer: CopperLayer| !matches!(layer, CopperLayer::Inner(_));
        match (outer(self.from), outer(self.to)) {
            (true, true) if self.from != self.to => ViaType::Through,
            (false, false) => ViaType::Buried,
            _ => ViaType::Blind,
        }
    }
}

const fn top_copper() -> CopperLayer {
    CopperLayer::Top
}

const fn bottom_copper() -> CopperLayer {
    CopperLayer::Bottom
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_top_copper(layer: &CopperLayer) -> bool {
    *layer == CopperLayer::Top
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_bottom_copper(layer: &CopperLayer) -> bool {
    *layer == CopperLayer::Bottom
}

/// How pads connect to a copper pour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadConnection {
    /// Thermal relief spokes.
    #[default]
    Thermal,
    /// Solid connection.
    Solid,
    /// Not connected.
    None,
}

/// When isolated pour islands are removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandRemoval {
    /// Always remove islands.
    #[default]
    Always,
    /// Keep islands.
    Never,
    /// Remove islands smaller than this area (nm²).
    BelowArea(u64),
}

/// Copper pour fill settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoneFill {
    /// Clearance to other nets.
    pub clearance: Nm,
    /// Minimum copper width.
    pub min_width: Nm,
    /// Pad connection style.
    #[serde(skip_serializing_if = "is_default")]
    pub pad_connection: PadConnection,
    /// Thermal relief gap.
    pub thermal_gap: Nm,
    /// Thermal spoke width.
    pub thermal_spoke_width: Nm,
    /// Hatched fill (line width, gap) instead of solid copper.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hatch: Option<Size>,
    /// Island removal.
    #[serde(skip_serializing_if = "is_default")]
    pub island_removal: IslandRemoval,
}

impl Default for ZoneFill {
    fn default() -> Self {
        Self {
            clearance: um(300),
            min_width: um(250),
            pad_connection: PadConnection::Thermal,
            thermal_gap: um(500),
            thermal_spoke_width: um(500),
            hatch: None,
            island_removal: IslandRemoval::Always,
        }
    }
}

/// What a keep-out area forbids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches, as in every ECAD keep-out dialog"
)]
pub struct Keepout {
    /// No tracks.
    pub tracks: bool,
    /// No vias.
    pub vias: bool,
    /// No pads.
    pub pads: bool,
    /// No copper pours.
    pub pours: bool,
    /// No footprints.
    pub footprints: bool,
    /// A height area: parts on the area's side may be at most this tall
    /// (measured from the board surface). Made from the enclosure (M17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_height: Option<Nm>,
}

/// A copper pour or keep-out area.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    /// Object id.
    pub id: Id,
    /// Optional name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Net of a copper pour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Id>,
    /// Copper layers.
    pub layers: Vec<CopperLayer>,
    /// Outline (closed polygon).
    pub outline: Vec<Point>,
    /// Cut-outs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
    /// Fill priority (higher fills first).
    #[serde(default, skip_serializing_if = "is_default")]
    pub priority: u32,
    /// Makes this zone a keep-out area instead of a pour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepout: Option<Keepout>,
    /// Fill settings.
    #[serde(default)]
    pub fill: ZoneFill,
    /// The filled copper (computed by the zone filler or imported).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filled: Vec<FilledArea>,
    /// A teardrop: made by the teardrop generator between a track and a
    /// pad or via (and replaced when it runs again).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub teardrop: bool,
    /// Makes this zone the flexible part of a rigid-flex board: inside it
    /// the board has only the zone's copper layers, on a thin flexible
    /// core. Not a pour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex: Option<Flex>,
}

/// The flexible part of a rigid-flex board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Flex {
    /// Thickness of the flexible part, coverlay included.
    pub thickness: Nm,
}

impl Default for Flex {
    fn default() -> Self {
        // Two copper layers on polyimide, with coverlay on both sides.
        Self { thickness: um(120) }
    }
}

impl Zone {
    /// A copper pour (not a keep-out area and not a flexible part).
    #[must_use]
    pub const fn is_pour(&self) -> bool {
        self.keepout.is_none() && self.flex.is_none()
    }
}

/// One filled copper polygon of a zone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilledArea {
    /// The copper layer.
    pub layer: CopperLayer,
    /// The outline.
    pub points: Vec<Point>,
    /// Openings inside the outline (the zone filler keeps them as holes;
    /// imported fills cut them in with slits instead).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
}

/// Free text on the board.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardText {
    /// Object id.
    pub id: Id,
    /// Layer.
    pub layer: Layer,
    /// Content (text variables allowed).
    pub text: String,
    /// Anchor.
    pub at: Point,
    /// Rotation.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: Angle,
    /// Style.
    pub style: TextStyle,
    /// Mirrored (normal for bottom-side texts).
    #[serde(default, skip_serializing_if = "is_default")]
    pub mirrored: bool,
}

/// A drawn graphic on the board (for example the outline).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardShape {
    /// Object id.
    pub id: Id,
    /// Layer.
    pub layer: Layer,
    /// Geometry.
    pub geometry: Geometry,
    /// Line width.
    pub width: Nm,
    /// Filled (closed shapes only).
    #[serde(default, skip_serializing_if = "is_default")]
    pub filled: bool,
}

/// What a mechanical body is (for its name, colour and the checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MechanicalKind {
    /// An enclosure shell (bottom part).
    #[default]
    Enclosure,
    /// A lid or top shell.
    Lid,
    /// A front or back panel.
    Panel,
    /// A screw, standoff or other fastener.
    Screw,
    /// A carrier board or another board the board sits on.
    Carrier,
    /// Anything else.
    Other,
}

/// A mechanical body of the board's 3D assembly (M17): an enclosure
/// part, panel, screw or carrier board from a STEP file, placed around the
/// board and checked against it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MechanicalBody {
    /// Object id.
    pub id: Id,
    /// Name.
    pub name: String,
    /// The STEP file, relative to the project folder.
    pub path: String,
    /// Kind.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: MechanicalKind,
    /// Where the model's origin goes: board coordinates, z from the bottom
    /// of the board.
    #[serde(default, skip_serializing_if = "is_default")]
    pub position: Vec3,
    /// Rotation about the x, y and z axes (applied in that order).
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: [Angle; 3],
    /// Not shown in the 3D view (still checked unless `check` is off).
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// Opacity in percent (100: solid).
    #[serde(default = "full_opacity", skip_serializing_if = "is_full_opacity")]
    pub opacity: u8,
    /// Checked against the board and its parts.
    #[serde(default = "crate::default_true", skip_serializing_if = "is_true")]
    pub check: bool,
}

const fn full_opacity() -> u8 {
    100
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde skip predicate")]
const fn is_full_opacity(value: &u8) -> bool {
    *value == 100
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde skip predicate")]
const fn is_true(value: &bool) -> bool {
    *value
}

/// A room: a named area of the board for placing parts and for rules
/// (`A.inRoom('name')`). Moving a room moves the parts inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    /// Object id.
    pub id: Id,
    /// Name (unique on the board).
    pub name: String,
    /// The area.
    pub outline: Vec<Point>,
    /// Locked: it stays where it is.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
}

impl Room {
    /// The text size of the room's name, which is drawn inside its top-left
    /// corner: a twelfth of its height, 0.5 to 2 mm, at most a quarter of
    /// its width.
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
    pub fn label_size(&self) -> f64 {
        let Some(area) = Rect::from_points(self.outline.iter().copied()) else {
            return 0.0;
        };
        let (w, h) = (
            (area.max.x - area.min.x) as f64,
            (area.max.y - area.min.y) as f64,
        );
        (h / 12.0).clamp(500_000.0, 2_000_000.0).min(w / 4.0)
    }
}

/// Board objects that belong together: a click selects them all, they move
/// and turn together (Altium's unions, KiCad's groups).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// Object id.
    pub id: Id,
    /// Name (may be empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The objects of the group (footprints, tracks, vias, zones, texts,
    /// shapes); each object belongs to at most one group.
    pub members: Vec<Id>,
}

impl_keyed!(
    Net,
    FootprintInstance,
    Track,
    Via,
    Zone,
    BoardText,
    BoardShape,
    MechanicalBody,
    Group,
    Dimension,
    Room
);

/// A board (`.ewpcb`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pcb {
    /// Document id.
    pub id: Id,
    /// Board name.
    pub name: String,
    /// Layer stack-up.
    pub stackup: Stackup,
    /// Drill and placement origin.
    #[serde(default, skip_serializing_if = "is_default")]
    pub origin: Point,
    /// Nets.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub nets: Collection<Net>,
    /// Footprints.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub footprints: Collection<FootprintInstance>,
    /// Tracks.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub tracks: Collection<Track>,
    /// Vias.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub vias: Collection<Via>,
    /// Pours and keep-out areas.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub zones: Collection<Zone>,
    /// Texts.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub texts: Collection<BoardText>,
    /// Graphics, including the board outline.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub shapes: Collection<BoardShape>,
    /// Mechanical bodies of the 3D assembly (enclosure, panels, screws).
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub mechanical: Collection<MechanicalBody>,
    /// Groups of objects.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub groups: Collection<Group>,
    /// Dimensions and leaders.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub dimensions: Collection<Dimension>,
    /// Rooms.
    #[serde(default, skip_serializing_if = "Collection::is_empty")]
    pub rooms: Collection<Room>,
    /// Design rules check findings marked as accepted (their keys).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drc_exclusions: Vec<String>,
    /// Settings of the power distribution analysis, one per supply net.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub power: Vec<PowerNet>,
}

/// A pad of a part: designator and pad number.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadRef {
    /// Designator of the part.
    pub designator: String,
    /// Pad number.
    pub pad: String,
}

/// A pad that draws current from a supply net.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerLoad {
    /// The pad.
    #[serde(flatten)]
    pub pad: PadRef,
    /// The current it draws, in amperes.
    pub current: f64,
}

/// The power distribution analysis of a supply net: where the current comes
/// from and what the parts draw. Kept with the board, so the analysis can
/// run again after changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerNet {
    /// Net name.
    pub net: String,
    /// The pad the current comes from (the output of a regulator, a
    /// connector).
    pub source: PadRef,
    /// The voltage at the source, in volts (negative for negative supplies).
    pub voltage: f64,
    /// The pads that draw current.
    #[serde(default)]
    pub loads: Vec<PowerLoad>,
}

/// Editable board properties (everything except the objects).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcbProps {
    /// Board name.
    pub name: String,
    /// Stack-up.
    pub stackup: Stackup,
    /// Drill and placement origin.
    #[serde(default)]
    pub origin: Point,
    /// Accepted design rules check findings.
    #[serde(default)]
    pub drc_exclusions: Vec<String>,
    /// Settings of the power distribution analysis.
    #[serde(default)]
    pub power: Vec<PowerNet>,
}

impl Pcb {
    /// An empty board with the given stack-up.
    #[must_use]
    pub fn new(id: Id, name: impl Into<String>, stackup: Stackup) -> Self {
        Self {
            id,
            name: name.into(),
            stackup,
            origin: Point::ORIGIN,
            nets: Collection::new(),
            footprints: Collection::new(),
            tracks: Collection::new(),
            vias: Collection::new(),
            zones: Collection::new(),
            texts: Collection::new(),
            shapes: Collection::new(),
            mechanical: Collection::new(),
            groups: Collection::new(),
            dimensions: Collection::new(),
            rooms: Collection::new(),
            drc_exclusions: Vec::new(),
            power: Vec::new(),
        }
    }

    /// The editable properties.
    #[must_use]
    pub fn props(&self) -> PcbProps {
        PcbProps {
            name: self.name.clone(),
            stackup: self.stackup.clone(),
            origin: self.origin,
            drc_exclusions: self.drc_exclusions.clone(),
            power: self.power.clone(),
        }
    }

    /// Replaces the editable properties.
    pub fn set_props(&mut self, props: PcbProps) {
        self.name = props.name;
        self.stackup = props.stackup;
        self.origin = props.origin;
        self.drc_exclusions = props.drc_exclusions;
        self.power = props.power;
    }

    /// Bounding box of the board outline, if one is drawn.
    #[must_use]
    pub fn outline_bounds(&self) -> Option<Rect> {
        self.shapes
            .iter()
            .filter(|shape| shape.layer == Layer::Outline)
            .filter_map(|shape| shape.geometry.bounds())
            .reduce(Rect::union)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::mm;

    #[test]
    fn footprint_texts_show_the_parts_own_designator_and_value() {
        use FootprintTextKind::{Designator, User, Value};
        let fp = FootprintInstance {
            id: Id::random(),
            component: None,
            footprint: "SOIC-8".to_owned(),
            designator: "U1".to_owned(),
            value: "NE555".to_owned(),
            at: Point::ORIGIN,
            rotation: Angle::ZERO,
            side: Side::Top,
            locked: false,
            pads: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            models: Vec::new(),
            properties: BTreeMap::new(),
            attributes: FootprintAttributes::default(),
            keepouts: Vec::new(),
            net_ties: Vec::new(),
        };
        let text = |kind: FootprintTextKind, content: &str| FootprintText {
            kind,
            text: content.to_owned(),
            layer: Layer::Silkscreen(Side::Top),
            at: Point::ORIGIN,
            rotation: Angle::ZERO,
            style: TextStyle::board(),
            visible: true,
        };
        for placeholder in ["REF**", "Designator", "${REFERENCE}", ">NAME", ""] {
            assert_eq!(
                fp.shown_text(&text(Designator, placeholder)),
                "U1",
                "{placeholder}"
            );
        }
        assert_eq!(fp.shown_text(&text(Value, "VAL**")), "NE555");
        assert_eq!(fp.shown_text(&text(User, ".Designator")), "U1");
        assert_eq!(fp.shown_text(&text(User, ">VALUE")), "NE555");
        assert_eq!(fp.shown_text(&text(User, "${REFERENCE}-1")), "U1-1");
        assert_eq!(fp.shown_text(&text(User, "Pin 1")), "Pin 1");
    }

    #[test]
    fn standard_stackups_have_the_requested_thickness() {
        for count in [1_u8, 2, 4, 6, 8, 10] {
            let stackup = Stackup::standard(count, STANDARD_THICKNESS);
            assert_eq!(stackup.copper_count(), count);
            assert_eq!(stackup.thickness(), STANDARD_THICKNESS, "{count} layers");
            let json = serde_json::to_string(&stackup).unwrap();
            assert_eq!(serde_json::from_str::<Stackup>(&json).unwrap(), stackup);
        }
        let four = Stackup::standard(4, STANDARD_THICKNESS);
        let kinds: Vec<DielectricKind> = four
            .layers
            .iter()
            .filter_map(|layer| match layer {
                StackupLayer::Dielectric { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                DielectricKind::Prepreg,
                DielectricKind::Core,
                DielectricKind::Prepreg
            ]
        );
        assert!(four.has_layer(Layer::Copper(CopperLayer::Inner(2))));
        assert!(!four.has_layer(Layer::Copper(CopperLayer::Inner(3))));
    }

    #[test]
    fn via_defaults_are_omitted() {
        let via = Via {
            id: Id::from_u128(3),
            at: Point::mm(1, 1),
            diameter: um(600),
            drill: um(300),
            net: None,
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        };
        let json = serde_json::to_string(&via).unwrap();
        assert!(!json.contains("from") && !json.contains("to"), "{json}");
        assert_eq!(serde_json::from_str::<Via>(&json).unwrap(), via);
    }

    #[test]
    fn outline_bounds() {
        let mut pcb = Pcb::new(
            Id::random(),
            "Board",
            Stackup::standard(2, STANDARD_THICKNESS),
        );
        assert!(pcb.outline_bounds().is_none());
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::ORIGIN,
                end: Point::mm(100, 80),
            },
            width: um(100),
            filled: false,
        });
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Silkscreen(Side::Top),
            geometry: Geometry::Line {
                start: Point::mm(-50, 0),
                end: Point::mm(0, 0),
            },
            width: um(100),
            filled: false,
        });
        let bounds = pcb.outline_bounds().unwrap();
        assert_eq!((bounds.width(), bounds.height()), (mm(100), mm(80)));
    }

    #[test]
    fn pad_shapes_serialize_readably() {
        assert_eq!(serde_json::to_string(&PadShape::Rect).unwrap(), r#""rect""#);
        assert_eq!(
            serde_json::to_string(&PadShape::RoundRect { ratio: 250 }).unwrap(),
            r#"{"roundRect":{"ratio":250}}"#
        );
        assert_eq!(
            serde_json::to_string(&IslandRemoval::BelowArea(5)).unwrap(),
            r#"{"belowArea":5}"#
        );
    }
}
