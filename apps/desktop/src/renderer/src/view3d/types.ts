/**
 * Data of the 3D view as the engine sends them (`board3d.scene`,
 * `board3d.parts`). Lengths are millimetres, z points up, matrices are
 * column-major like three.js stores them.
 */

/** Where one mesh lies in the binary buffer (byte offsets). */
export interface MeshInfo {
  /**
   * `body`, `barrels`, `flex`, or a tile of a layer: `copper:top#9`,
   * `mask:bottom#14`, `copper:in1#5`, …
   */
  readonly key: string;
  readonly vertices: number;
  readonly triangles: number;
  readonly positions: number;
  /** `null`: no normals (flat faces, shaded from their positions). */
  readonly normals: number | null;
  readonly indices: number;
  /** Hash of the content: sent back in `known` for live updates. */
  readonly hash?: string;
  /** `[x0, y0, z0, x1, y1, z1]` in mm. */
  readonly bounds?: readonly number[];
  /** The view already shows this mesh: no data in the buffer. */
  readonly reused?: boolean;
}

export interface Levels {
  readonly bodyTop: number;
  readonly topCopper: number;
  readonly bottomCopper: number;
  readonly topMask: number;
  readonly bottomMask: number;
  readonly copperLayers: number;
}

export type Rgb = readonly [number, number, number];

export interface BoardColors {
  readonly body: Rgb;
  readonly topMask: Rgb;
  readonly bottomMask: Rgb;
  readonly topSilk: Rgb;
  readonly bottomSilk: Rgb;
  readonly copper: Rgb;
  readonly paste: Rgb;
  /** The flexible parts of a rigid-flex board (older engines: none). */
  readonly flex?: Rgb;
  readonly finish: string;
}

export interface BoardInfo {
  readonly name: string;
  readonly levels: Levels;
  readonly colors: BoardColors;
  /** `[x0, y0, z0, x1, y1, z1]`. */
  readonly bounds: readonly number[];
  readonly holes: number;
  readonly warnings: readonly string[];
}

export interface PlacedModel {
  readonly path: string;
  readonly matrix: readonly number[];
}

export interface Part3d {
  readonly id: string;
  readonly designator: string;
  readonly value: string;
  readonly footprint: string;
  readonly side: 'top' | 'bottom';
  readonly dnp: boolean;
  /** The footprint placement. */
  readonly matrix: readonly number[];
  /** The pads' box in footprint coordinates `[x0, y0, x1, y1]`. */
  readonly pads: readonly number[];
  readonly models: readonly PlacedModel[];
}

/** Where the engine found a model. */
export interface ModelSource {
  readonly path: string;
  readonly file?: string;
  readonly format?: 'step' | 'vrml';
  readonly entry?: number;
  readonly mesh?: string;
  /** A body guessed from the footprint (its id) for a part without a model. */
  readonly generated?: string;
}

export interface SceneReply {
  readonly board: BoardInfo;
  readonly meshes: readonly MeshInfo[];
  readonly parts: readonly Part3d[];
  readonly models: readonly ModelSource[];
  readonly data: Uint8Array;
}

export interface PartsReply {
  readonly parts: readonly Part3d[];
  readonly models: readonly ModelSource[];
}

/** Report of `board3d.export`. */
export interface ExportReply {
  readonly placed: number;
  readonly exact: number;
  readonly faceted: number;
  readonly missing: readonly string[];
  readonly warnings: readonly string[];
  readonly bytes: number;
  readonly path: string;
}

/** What the view shows. */
export interface Visibility {
  readonly partsTop: boolean;
  readonly partsBottom: boolean;
  readonly dnp: boolean;
  readonly silk: boolean;
  readonly mask: boolean;
  readonly copper: boolean;
  readonly paste: boolean;
  readonly body: boolean;
  readonly inner: boolean;
}

export type ViewPreset = 'top' | 'bottom' | 'front' | 'back' | 'left' | 'right' | 'iso';

export type Projection = 'perspective' | 'orthographic';

export interface Section {
  readonly axis: 'x' | 'y' | 'z' | null;
  /** 0–1 across the board. */
  readonly position: number;
  readonly flip: boolean;
}

/** A finished measurement. */
export interface Measurement {
  readonly a: readonly [number, number, number];
  readonly b: readonly [number, number, number];
}

/** What a mechanical body is. */
export type MechanicalKind = 'enclosure' | 'lid' | 'panel' | 'screw' | 'carrier' | 'other';

export const MECHANICAL_KINDS: readonly MechanicalKind[] = [
  'enclosure',
  'lid',
  'panel',
  'screw',
  'carrier',
  'other',
];

/** A mechanical body of the board's 3D assembly (`mechanical.list`). */
export interface MechanicalBody {
  readonly id: string;
  readonly name: string;
  /** The STEP file, relative to the project. */
  readonly path: string;
  /** The STEP file on this computer. */
  readonly file: string;
  readonly exists: boolean;
  readonly kind: MechanicalKind;
  /** Nanometres, z from the board's bottom face. */
  readonly position: readonly [number, number, number];
  /** Degrees about x, y and z. */
  readonly rotation: readonly [number, number, number];
  readonly hidden: boolean;
  /** Percent. */
  readonly opacity: number;
  readonly check: boolean;
  /** Model → board coordinates (mm), column-major. */
  readonly matrix: readonly number[];
}

export interface MechanicalList {
  readonly bodies: readonly MechanicalBody[];
  /** Minimum clearance of the design rules (mm). */
  readonly clearance: number;
}

/** A finding of the enclosure check (as in the design rules check). */
export interface EnclosureFinding {
  readonly code: string;
  readonly severity: 'error' | 'warning';
  readonly message: string;
  readonly args: Readonly<Record<string, string>>;
  readonly at: readonly [number, number];
  readonly point?: readonly [number, number, number];
  readonly targets: readonly { readonly id: string }[];
  readonly key: string;
  readonly excluded: boolean;
}

/** Reply of `mechanical.check`. */
export interface EnclosureCheck {
  readonly findings: readonly EnclosureFinding[];
  readonly errors: number;
  readonly warnings: number;
  readonly tessellate: readonly string[];
  readonly unchecked: readonly string[];
  readonly standIns: readonly string[];
  readonly milliseconds: number;
}

/** A finding drawn in the 3D view. */
export interface Marker {
  readonly key: string;
  readonly point: readonly [number, number, number];
  readonly severity: 'error' | 'warning';
}
