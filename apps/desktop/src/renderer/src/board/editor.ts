/**
 * The layout editor: tools, snapping, the routing preview and the engine
 * calls of every board edit. Like the schematic editor it plugs into the
 * viewer controller as its interaction; React components observe it with
 * `subscribe`/`snapshot`.
 *
 * The engine does the editing (`pcb.*` methods); this class collects
 * points, asks the router for previews and selects the results.
 */
import type { MessageKey } from '@shared/i18n';

import type { Interaction, ViewerController } from '../viewer/controller';
import { routingArcs, routingCorners, routingMode, routingVia } from './stores';
import { commandFor } from '../shortcuts';
import { offsetOf, type DimensionKind } from './dimension';

export type Point = readonly [number, number];

export type BoardTool =
  | 'select'
  | 'route'
  | 'pair'
  | 'bus'
  | 'via'
  | 'zone'
  | 'keepout'
  | 'flex'
  | 'outline'
  | 'text'
  | 'footprint'
  | 'highlight'
  | 'dimension'
  | 'room';

/** The via type the router places when it changes layers. */
export type ViaChoice = 'through' | 'blind' | 'micro';

/** A track of a preview: what an edit in progress would leave. */
export interface PreviewTrack {
  readonly layer: string;
  readonly width: number;
  readonly start: Point;
  readonly end: Point;
}

/** The reply of `pcb.editPreview`. */
interface EditPreview {
  readonly tracks: readonly PreviewTrack[];
  readonly hidden: readonly string[];
}

/** A via placed while routing. */
export interface RouteVia {
  readonly at: Point;
  readonly from: string;
  readonly to: string;
  readonly micro: boolean;
  readonly diameter: number;
  readonly drill: number;
}

/** A route being drawn. */
/** The other net of a differential pair routed together with the route's net. */
export interface PairState {
  readonly net: string;
  readonly netName: string;
  /** Where the partner begins. */
  readonly start: Point;
  /** Gap between both tracks (edge to edge). */
  readonly gap: number;
  /** The centre line fixed so far. */
  readonly centre: readonly Point[];
  /** The centre line of the live preview. */
  readonly live: readonly Point[];
  /** The partner's track of the live preview (the fixed part included). */
  readonly preview: readonly Point[];
  /** Both tracks of the fixed centre line. */
  readonly fixed: { readonly mine: readonly Point[]; readonly theirs: readonly Point[] };
  /** Earlier fixed states, for Backspace. */
  readonly history: readonly {
    readonly centre: readonly Point[];
    readonly mine: readonly Point[];
    readonly theirs: readonly Point[];
  }[];
  /** The live preview ends on the pads at the target. */
  readonly landed: boolean;
}

export interface RouteState {
  readonly net: string | null;
  readonly netName: string;
  readonly width: number;
  readonly viaDiameter: number;
  readonly viaDrill: number;
  readonly microViaDiameter: number;
  readonly microViaDrill: number;
  /** The via types the design rules allow (`through`, `blind`, `buried`, `micro`). */
  readonly viaTypes: readonly string[];
  /**
   * The track width on each copper layer when the net's class follows an
   * impedance profile: the route changes its width with the layer.
   */
  readonly layerWidths: Readonly<Record<string, number>>;
  /** Direction of the existing track the route started at (bends from it count). */
  readonly startDirection: Point | null;
  /** The layer of the live segment. */
  readonly layer: string;
  /** Start of the live segment. */
  readonly start: Point;
  /** Segments fixed with a click, not yet in the board. */
  readonly fixed: readonly {
    readonly layer: string;
    readonly points: readonly Point[];
    readonly width: number;
  }[];
  /** Vias placed while routing. */
  readonly vias: readonly RouteVia[];
  /** The live path from `start` towards the cursor. */
  readonly preview: readonly Point[];
  readonly reached: boolean;
  readonly viaFits: boolean;
  /** A differential pair: the other net, routed together. */
  readonly pair: PairState | null;
  /**
   * With arc corners: the live path with its corners rounded, including
   * the last `drawnLead` fixed segments that run into it on this layer.
   */
  readonly drawn: readonly Point[] | null;
  readonly drawnLead: number;
  /**
   * Rounded paths of fixed segments on layers the route has left: they
   * replace the fixed segments `from` (included) to `to` (excluded).
   */
  readonly frozen: readonly FrozenPath[];
}

/** The rounded path of fixed segments on a layer the route has left. */
export interface FrozenPath {
  readonly from: number;
  readonly to: number;
  readonly layer: string;
  readonly width: number;
  readonly points: readonly Point[];
}

/** One track of a bus: its net and where it begins. */
export interface BusMember {
  readonly net: string;
  readonly netName: string;
  readonly start: Point;
}

/** A bus being collected (its starts) or routed. */
export interface BusState {
  readonly members: readonly BusMember[];
  /** `false` while the starts are collected. */
  readonly routing: boolean;
  readonly layer: string;
  readonly width: number;
  /** Gap between the tracks (from the engine's first answer). */
  readonly spacing: number | null;
  /** The centre line fixed so far. */
  readonly centre: readonly Point[];
  /** The centre line of the live preview. */
  readonly live: readonly Point[];
  /** Every track of the live preview (the fixed part included). */
  readonly previews: readonly (readonly Point[])[];
  /** Every track of the fixed centre line. */
  readonly fixed: readonly (readonly Point[])[];
  /** Earlier fixed states, for Backspace. */
  readonly history: readonly {
    readonly centre: readonly Point[];
    readonly fixed: readonly (readonly Point[])[];
  }[];
  readonly reached: boolean;
  /** The live preview ends on the pads at the target. */
  readonly landed: boolean;
}

interface BusReply {
  readonly centre: readonly Point[];
  readonly tracks: readonly (readonly Point[])[];
  readonly reached: boolean;
  readonly landed: boolean;
  readonly spacing: number;
}

export interface BoardSnapshot {
  readonly tool: BoardTool;
  /** The cursor on the grid (absolute nm), or `null` outside the canvas. */
  readonly cursor: Point | null;
  /** The active copper layer (`cu.top`, …). */
  readonly layer: string;
  /** Copper layers of the board, from the top. */
  readonly layers: readonly string[];
  readonly route: RouteState | null;
  /** A bus being collected or routed. */
  readonly bus: BusState | null;
  /** Corners of a zone, keep-out or outline being drawn. */
  readonly polygon: readonly Point[];
  /** Outlines are drawn as rectangles or polygons. */
  readonly outlineShape: 'rect' | 'polygon';
  /** Objects being moved: the offset. */
  readonly move: {
    readonly delta: Point;
    /** Alignment guides the move snapped to (absolute x and y), if any. */
    readonly guides?: { readonly x: number | null; readonly y: number | null };
  } | null;
  /** Tracks an edit in progress would leave (a drag), drawn over the board. */
  readonly preview: readonly PreviewTrack[] | null;
  /** A text being typed. */
  readonly prompt: { readonly at: Point; readonly value: string } | null;
  /** The footprint being placed. */
  readonly footprint: string | null;
  /** Rotation (degrees) of the next footprint. */
  readonly rotation: number;
  /** Routes start with the diagonal. */
  readonly diagonal: boolean;
  /** Name of the highlighted net. */
  readonly net: string | null;
  readonly hint: MessageKey | null;
  readonly snap: boolean;
  /** The kind of the next dimension. */
  readonly dimension: DimensionKind;
}

/** What the editor needs from its surroundings. */
export interface BoardHost {
  readonly doc: string;
  call<T>(method: string, params: unknown): Promise<T>;
  error(error: unknown): void;
  /** Opens the footprint chooser. */
  chooseFootprint(): void;
  /** A zone or keep-out outline was drawn: ask for its settings. */
  newZone(outline: readonly Point[], kind: 'zone' | 'keepout' | 'flex', layer: string): void;
  /** Opens the settings of an existing zone. */
  editZone(id: string): void;
  /** The board changed through an edit (for the online DRC). */
  edited(): void;
}

interface EditResult {
  readonly seq: number | null;
  readonly select?: readonly string[];
}

interface StartReply {
  readonly at: Point;
  readonly net: string | null;
  readonly netName: string;
  readonly width: number;
  readonly viaDiameter: number;
  readonly viaDrill: number;
  readonly microViaDiameter?: number;
  readonly microViaDrill?: number;
  readonly viaTypes?: readonly string[];
  readonly previous?: Point | null;
  /** An impedance profile's track width on every copper layer. */
  readonly layerWidths?: Readonly<Record<string, number>>;
  readonly pairWidth?: number;
  readonly pairGap?: number;
  /** With `pair`: the other net of the differential pair and where it begins. */
  readonly partner?: { readonly net: string; readonly netName: string; readonly at: Point } | null;
}

interface PairReply {
  readonly centre: readonly Point[];
  readonly points: readonly Point[];
  readonly partner: readonly Point[];
  readonly reached: boolean;
  readonly landed: boolean;
}

interface RouteReply {
  readonly points: readonly Point[];
  readonly reached: boolean;
  readonly viaFits?: boolean;
  /** In push-and-shove mode: the tracks pushed aside, or `null` if they cannot make room. */
  readonly shove?: EditPreview | null;
  /** With `arcRadius`: the path with its corners rounded. */
  readonly drawn?: readonly Point[];
}

/**
 * The fixed segments that run into the start of the live path on its
 * layer (same width, no via between them): their corners are rounded
 * together with the live path.
 */
export function leadChain(route: RouteState): { count: number; points: Point[] } {
  const same = (a: Point | undefined, b: Point): boolean => a?.[0] === b[0] && a[1] === b[1];
  const viaAt = (p: Point): boolean => route.vias.some((via) => same(via.at, p));
  let count = 0;
  let points: Point[] = [];
  let joint: Point = route.start;
  for (let i = route.fixed.length - 1; i >= 0; i -= 1) {
    const segment = route.fixed[i];
    if (
      segment?.layer !== route.layer ||
      segment.width !== route.width ||
      !same(segment.points.at(-1), joint) ||
      viaAt(joint)
    ) {
      break;
    }
    points = [...segment.points.slice(0, -1), ...points];
    joint = segment.points[0] ?? joint;
    count += 1;
  }
  return { count, points: count === 0 ? [] : [...points, route.start] };
}

/** How a route deals with the tracks of other nets. */
export type RouteMode = 'walkaround' | 'shove';

const DRAG_THRESHOLD_PX = 4;

const HINTS: Readonly<Record<BoardTool, MessageKey>> = {
  select: 'board.hints.select',
  route: 'board.hints.route',
  pair: 'board.hints.pair',
  bus: 'board.hints.bus',
  via: 'board.hints.via',
  zone: 'board.hints.zone',
  keepout: 'board.hints.zone',
  flex: 'board.hints.zone',
  outline: 'board.hints.outline',
  text: 'board.hints.text',
  footprint: 'board.hints.footprint',
  highlight: 'board.hints.highlight',
  dimension: 'board.hints.dimension',
  room: 'board.hints.room',
};

/** The hint of a tool (a leader asks for other clicks than a dimension). */
function hintOf(tool: BoardTool, dimension: DimensionKind): MessageKey {
  return tool === 'dimension' && dimension === 'leader' ? 'board.hints.leader' : HINTS[tool];
}

/** The silkscreen layer on the side of a copper layer. */
export function silkOf(layer: string): string {
  return layer === 'cu.bottom' ? 'silk.bottom' : 'silk.top';
}

/**
 * The via that takes a route from one copper layer to another with the
 * chosen via type: its first and last layer and whether it is a microvia,
 * or why the rules do not allow it.
 */
export function viaBetween(
  from: string,
  to: string,
  layers: readonly string[],
  choice: ViaChoice,
  allowed: readonly string[],
): { from: string; to: string; micro: boolean } | 'notAllowed' | 'notNeighbours' {
  const first = layers[0] ?? 'cu.top';
  const last = layers.at(-1) ?? 'cu.bottom';
  const a = layers.indexOf(from);
  const b = layers.indexOf(to);
  const [low, high] = a <= b ? [from, to] : [to, from];
  const through = { from: first, to: last, micro: false };
  if (choice === 'through' || a < 0 || b < 0) {
    return through;
  }
  if (choice === 'micro') {
    if (Math.abs(a - b) !== 1) {
      return 'notNeighbours';
    }
    return allowed.includes('micro') ? { from: low, to: high, micro: true } : 'notAllowed';
  }
  if (low === first && high === last) {
    return through;
  }
  return allowed.includes('blind') ? { from: low, to: high, micro: false } : 'notAllowed';
}

/** The type of a via by its layers, as the engine names it. */
export function viaTypeOf(
  from: string,
  to: string,
  micro: boolean,
): 'through' | 'blind' | 'buried' | 'micro' {
  if (micro) {
    return 'micro';
  }
  const outer = (layer: string): boolean => !layer.startsWith('cu.in');
  if (outer(from) && outer(to) && from !== to) {
    return 'through';
  }
  return !outer(from) && !outer(to) ? 'buried' : 'blind';
}

/** The copper layer reached by a via from `layer` (top ↔ bottom). */
export function otherLayer(layer: string, layers: readonly string[]): string {
  const top = layers[0] ?? 'cu.top';
  const bottom = layers.at(-1) ?? 'cu.bottom';
  return layer === top ? bottom : top;
}

/** Points without repeats in a row. */
export function dedupe(points: readonly Point[]): Point[] {
  const out: Point[] = [];
  for (const p of points) {
    const last = out.at(-1);
    if (last?.[0] !== p[0] || last[1] !== p[1]) {
      out.push(p);
    }
  }
  return out;
}

/**
 * The move along one axis that lines a moving coordinate (centre or edge)
 * up with a fixed one, when one comes within `tolerance`: the nearest wins.
 * `at` is the line it lines up with, `null` when the move stays as it is.
 */
export function alignAxis(
  moving: readonly number[],
  fixed: readonly number[],
  delta: number,
  tolerance: number,
): { d: number; at: number | null } {
  let found: { d: number; at: number | null; error: number } = {
    d: delta,
    at: null,
    error: tolerance,
  };
  for (const m of moving) {
    for (const f of fixed) {
      const error = Math.abs(m + delta - f);
      if (error < found.error) {
        found = { d: f - m, at: f, error };
      }
    }
  }
  return { d: found.d, at: found.at };
}

/** The board objects copied last (`pcb.copy`), with their centre. */
let clipboard: { readonly objects: readonly unknown[]; readonly center: Point } | null = null;

/** The points of a copied board object (for the centre of a paste). */
function boardPoints(object: unknown): Point[] {
  if (typeof object !== 'object' || object === null) {
    return [];
  }
  const record = object as Record<string, unknown>;
  const out: Point[] = [];
  const add = (value: unknown): void => {
    if (Array.isArray(value) && value.length === 2) {
      const [x, y] = value as unknown[];
      if (typeof x === 'number' && typeof y === 'number') {
        out.push([x, y]);
      }
    }
  };
  for (const key of ['at', 'start', 'end', 'center']) {
    add(record[key]);
  }
  for (const key of ['outline', 'points']) {
    const list = record[key];
    if (Array.isArray(list)) {
      for (const point of list) {
        add(point);
      }
    }
  }
  const geometry = record['geometry'];
  if (typeof geometry === 'object' && geometry !== null) {
    out.push(...boardPoints(geometry));
  }
  return out;
}

function boardCenter(objects: readonly unknown[]): Point {
  const points = objects.flatMap(boardPoints);
  if (points.length === 0) {
    return [0, 0];
  }
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  return [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2];
}

function rounded(p: Point): Point {
  return [Math.round(p[0]), Math.round(p[1])];
}

/** Commands that pick a tool. */
const TOOL_COMMANDS: ReadonlyMap<string, BoardTool> = new Map<string, BoardTool>([
  ['board.select', 'select'],
  ['board.route', 'route'],
  ['board.pair', 'pair'],
  ['board.bus', 'bus'],
  ['board.zone', 'zone'],
  ['board.keepout', 'keepout'],
  ['board.outline', 'outline'],
  ['board.text', 'text'],
  ['board.highlight', 'highlight'],
  ['board.dimension', 'dimension'],
  ['board.room', 'room'],
]);

export class BoardEditor implements Interaction {
  private state: BoardSnapshot = {
    tool: 'select',
    cursor: null,
    layer: 'cu.top',
    layers: ['cu.top', 'cu.bottom'],
    route: null,
    bus: null,
    polygon: [],
    outlineShape: 'rect',
    move: null,
    preview: null,
    prompt: null,
    footprint: null,
    rotation: 0,
    diagonal: false,
    net: null,
    hint: HINTS.select,
    snap: true,
    dimension: 'aligned',
  };
  private readonly listeners = new Set<() => void>();
  private pointer: Point | null = null;
  private press: { start: Point; screen: Point; moving: boolean; part?: number } | null = null;
  private keyMove: { start: Point; drag: boolean } | null = null;
  private moveIds: string[] = [];
  /** The track a drag moves (its neighbours follow), or `null` for a move. */
  private dragId: string | null = null;
  /** Drag previews: one request at a time, the latest offset wins. */
  private previewing = false;
  private pendingDelta: Point | null = null;
  /** The edits in flight, one after the other. */
  private queue: Promise<unknown> = Promise.resolve();
  /** Routing previews: one request at a time, the latest target wins. */
  private routing = false;
  private pendingTarget: Point | null = null;

  constructor(
    private readonly controller: ViewerController,
    private readonly host: BoardHost,
  ) {}

  // --- Observation ----------------------------------------------------------

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = (): BoardSnapshot => this.state;

  private update(patch: Partial<BoardSnapshot>): void {
    this.state = { ...this.state, ...patch };
    for (const listener of this.listeners) {
      listener();
    }
  }

  /** Takes the copper layers of a new scene; keeps the active one if it still exists. */
  setLayers(layers: readonly string[]): void {
    if (layers.length === 0) {
      return;
    }
    const same =
      layers.length === this.state.layers.length &&
      layers.every((layer, i) => layer === this.state.layers[i]);
    if (same) {
      return;
    }
    const layer = layers.includes(this.state.layer) ? this.state.layer : (layers[0] ?? 'cu.top');
    this.update({ layers, layer });
  }

  // --- Grid -----------------------------------------------------------------

  snapPoint(p: Point): Point {
    const grid = this.controller.baseGrid;
    if (!this.state.snap || grid <= 0) {
      return rounded(p);
    }
    const [ox, oy] = this.controller.absoluteGridOrigin;
    return [ox + Math.round((p[0] - ox) / grid) * grid, oy + Math.round((p[1] - oy) / grid) * grid];
  }

  setSnap(on: boolean): void {
    this.update({ snap: on });
  }

  // --- Tools and layers -----------------------------------------------------

  setTool(tool: BoardTool): void {
    this.finishRoute();
    this.finishBus();
    this.cancel();
    this.update({ tool, hint: hintOf(tool, this.state.dimension), rotation: 0 });
    if (tool !== 'select') {
      this.controller.clearSelection();
    }
  }

  /** Starts placing a footprint of the project libraries. */
  placeFootprint(name: string): void {
    this.cancel();
    this.update({ tool: 'footprint', footprint: name, hint: HINTS.footprint, rotation: 0 });
    this.controller.clearSelection();
  }

  setLayer(layer: string): void {
    if (!this.state.layers.includes(layer) || layer === this.state.layer) {
      return;
    }
    const route = this.state.route;
    if (route !== null) {
      this.switchRouteLayer(layer);
      return;
    }
    this.update({ layer });
  }

  /** The next (or previous) copper layer. */
  stepLayer(direction: 1 | -1): void {
    const layers = this.state.layers;
    const index = layers.indexOf(this.state.route?.layer ?? this.state.layer);
    const next = layers[(index + direction + layers.length) % layers.length];
    if (next !== undefined) {
      this.setLayer(next);
    }
  }

  setOutlineShape(shape: 'rect' | 'polygon'): void {
    this.update({ outlineShape: shape, polygon: [] });
  }

  /** The kind of the next dimension (and the dimension tool). */
  setDimensionKind(kind: DimensionKind): void {
    if (this.state.tool !== 'dimension') {
      this.setTool('dimension');
    }
    this.update({ dimension: kind, polygon: [], prompt: null, hint: hintOf('dimension', kind) });
  }

  /** Ends what is in progress (move, polygon, prompt) without changes. */
  cancel(): void {
    if (this.state.move !== null) {
      this.controller.setMoveOffset(null);
    }
    this.press = null;
    this.keyMove = null;
    this.dragId = null;
    this.update({ move: null, preview: null, polygon: [], prompt: null });
  }

  // --- Engine calls ---------------------------------------------------------

  /**
   * Runs an edit; `null` when it failed. Edits run one after the other: one
   * asked for while another runs waits for it (a click and Enter right
   * after it must not lose the route).
   */
  private edit(method: string, params: Record<string, unknown>): Promise<EditResult | null> {
    const run = async (): Promise<EditResult | null> => {
      try {
        const result = await this.host.call<EditResult>(method, {
          doc: this.host.doc,
          ...params,
        });
        if (result.select !== undefined && result.select.length > 0) {
          this.controller.selectAfterReload(result.select);
        }
        if (result.seq !== null) {
          this.host.edited();
        }
        return result;
      } catch (error) {
        this.host.error(error);
        return null;
      }
    };
    const next = this.queue.then(run);
    this.queue = next;
    return next;
  }

  private run(method: string, params: Record<string, unknown>): void {
    void this.edit(method, params);
  }

  /** Runs a `pcb.edit` operation on the selection. */
  editSelection(op: string, extra: Record<string, unknown> = {}): void {
    const ids = this.selectedObjects();
    if (ids.length > 0) {
      this.run('pcb.edit', { op, ids, ...extra });
    }
  }

  /** The selected board objects (pads and footprint texts count as their footprint). */
  selectedObjects(): string[] {
    return [...new Set(this.controller.selectedIds())];
  }

  rotateSelection(clockwise = false): void {
    this.editSelection('rotate', { angle: clockwise ? 270 : 90 });
  }

  flipSelection(): void {
    this.editSelection('flip');
  }

  deleteSelection(): void {
    const ids = this.selectedObjects();
    if (ids.length > 0) {
      this.controller.clearSelection();
      this.run('pcb.edit', { op: 'delete', ids });
    }
  }

  lockSelection(locked: boolean): void {
    this.editSelection('lock', { locked });
  }

  align(mode: string): void {
    this.editSelection('align', { mode });
  }

  distribute(axis: 'x' | 'y'): void {
    this.editSelection('distribute', { axis });
  }

  /** Copies the selection (pads count as their footprint). */
  async copySelection(): Promise<boolean> {
    const ids = this.selectedObjects();
    if (ids.length === 0) {
      return false;
    }
    try {
      const reply = await this.host.call<{ objects: unknown[] }>('pcb.copy', {
        doc: this.host.doc,
        ids,
      });
      if (reply.objects.length === 0) {
        return false;
      }
      clipboard = { objects: reply.objects, center: boardCenter(reply.objects) };
      return true;
    } catch (error) {
      this.host.error(error);
      return false;
    }
  }

  async cutSelection(): Promise<void> {
    if (await this.copySelection()) {
      this.deleteSelection();
    }
  }

  /** Pastes the copied objects with their centre at `at` (default: the cursor). */
  paste(at?: Point): void {
    if (clipboard === null) {
      return;
    }
    const target = this.snapPoint(at ?? this.state.cursor ?? clipboard.center);
    const center = this.snapPoint(clipboard.center);
    this.run('pcb.paste', {
      objects: clipboard.objects,
      offset: [Math.round(target[0] - center[0]), Math.round(target[1] - center[1])],
    });
  }

  /** A copy of the selection next to it. */
  async duplicateSelection(): Promise<void> {
    if (await this.copySelection()) {
      const step = Math.max(this.controller.baseGrid, 250_000) * 4;
      const center = clipboard?.center ?? [0, 0];
      this.paste([center[0] + step, center[1] - step]);
    }
  }

  get canPaste(): boolean {
    return clipboard !== null;
  }

  /** Swaps the nets of two pads of a footprint; the schematic follows. */
  swapPins(footprint: string, pads: readonly [number, number]): void {
    this.host.call('design.swapPins', { board: this.host.doc, footprint, padIndexes: pads }).then(
      () => {
        this.host.edited();
      },
      (error: unknown) => {
        this.host.error(error);
      },
    );
  }

  /** The pairs of equal units of a part that can swap. */
  async gates(
    footprint: string,
  ): Promise<readonly { readonly units: [number, number]; readonly names: [string, string] }[]> {
    try {
      const reply = await this.host.call<{
        swappable: { units: [number, number]; names: [string, string] }[];
      }>('design.gates', { board: this.host.doc, footprint });
      return reply.swappable;
    } catch (error) {
      this.host.error(error);
      return [];
    }
  }

  /** Swaps two equal units of a part; the schematic follows. */
  swapGates(footprint: string, units: readonly [number, number]): void {
    this.host.call('design.swapGates', { board: this.host.doc, footprint, units }).then(
      () => {
        this.host.edited();
      },
      (error: unknown) => {
        this.host.error(error);
      },
    );
  }

  fillZones(fill = true): void {
    this.run(fill ? 'pcb.fillZones' : 'pcb.unfillZones', {});
  }

  // --- Moving ---------------------------------------------------------------

  startKeyMove(drag: boolean): void {
    const ids = this.selectedObjects();
    const cursor = this.state.cursor;
    if (ids.length === 0 || cursor === null) {
      return;
    }
    this.keyMove = { start: cursor, drag };
    this.beginMove(ids, drag);
  }

  /**
   * Where a moved selection can line up: the centres and edges of the
   * parts that move, and of the parts that stay (absolute nm).
   */
  private alignment: {
    readonly moving: { readonly xs: number[]; readonly ys: number[] };
    readonly fixed: { readonly xs: number[]; readonly ys: number[] };
  } | null = null;

  private collectAlignment(ids: readonly string[]): void {
    const scene = this.controller.currentScene;
    this.alignment = null;
    if (scene === null) {
      return;
    }
    const [ox, oy] = scene.meta.origin;
    const moving = new Set(ids);
    const result = {
      moving: { xs: [] as number[], ys: [] as number[] },
      fixed: { xs: [] as number[], ys: [] as number[] },
    };
    let any = false;
    for (let obj = 0; obj < scene.objectCount; obj += 1) {
      if (scene.parentOf(obj) !== null || scene.typeOf(obj) !== 'footprint') {
        continue;
      }
      const [x0, y0, x1, y1] = scene.box(obj);
      const side = moving.has(scene.idOf(obj)) ? result.moving : result.fixed;
      any ||= side === result.moving;
      side.xs.push(x0 + ox, (x0 + x1) / 2 + ox, x1 + ox);
      side.ys.push(y0 + oy, (y0 + y1) / 2 + oy, y1 + oy);
    }
    if (any && result.fixed.xs.length > 0) {
      this.alignment = result;
    }
  }

  /** Snaps a move to the nearest alignment within a few pixels, per axis. */
  private aligned(delta: Point): {
    delta: Point;
    guides: { x: number | null; y: number | null };
  } {
    const align = this.alignment;
    const scale = this.controller.camera.scale;
    if (align === null || scale <= 0) {
      return { delta, guides: { x: null, y: null } };
    }
    const tolerance = 6 / scale;
    const x = alignAxis(align.moving.xs, align.fixed.xs, delta[0], tolerance);
    const y = alignAxis(align.moving.ys, align.fixed.ys, delta[1], tolerance);
    return {
      delta: [Math.round(x.d), Math.round(y.d)],
      guides: { x: x.at, y: y.at },
    };
  }

  private beginMove(ids: string[], drag: boolean): void {
    this.moveIds = ids;
    const types = this.controller.snapshot().selection.map((s) => s.type);
    // A single track is dragged: its neighbours follow, drawn as a preview.
    this.dragId =
      drag && ids.length === 1 && types.length === 1 && types[0] === 'track'
        ? (ids[0] ?? null)
        : null;
    this.controller.setMoveOffset([0, 0]);
    this.update({ move: { delta: [0, 0] } });
    // Parts line up with the other parts (a dragged track does not).
    if (this.dragId === null) {
      this.collectAlignment(ids);
    } else {
      this.alignment = null;
    }
  }

  private updateMove(start: Point, cursor: Point): void {
    const move = this.state.move;
    if (move === null) {
      return;
    }
    const raw: Point = [cursor[0] - start[0], cursor[1] - start[1]];
    const { delta, guides } = this.aligned(raw);
    if (delta[0] !== move.delta[0] || delta[1] !== move.delta[1]) {
      this.update({ move: { delta, guides } });
      if (this.dragId === null) {
        this.controller.setMoveOffset(delta);
      } else {
        this.requestDragPreview(delta);
      }
    }
  }

  /** Asks the engine what a drag by `delta` would leave. */
  private requestDragPreview(delta: Point): void {
    const id = this.dragId;
    if (id === null) {
      return;
    }
    if (this.previewing) {
      this.pendingDelta = delta;
      return;
    }
    this.previewing = true;
    this.host
      .call<EditPreview>('pcb.editPreview', {
        doc: this.host.doc,
        op: 'dragTrack',
        id,
        offset: rounded(delta),
      })
      .then((reply) => {
        if (this.dragId !== id || this.state.move === null) {
          return;
        }
        // The dragged track stays hidden even when the drag changes nothing.
        const hidden = reply.hidden.length > 0 ? reply.hidden : [];
        this.controller.setMoveOffset([0, 0], hidden);
        this.update({ preview: reply.tracks.length > 0 ? reply.tracks : null });
      })
      .catch(() => undefined)
      .finally(() => {
        this.previewing = false;
        const next = this.pendingDelta;
        this.pendingDelta = null;
        if (next !== null) {
          this.requestDragPreview(next);
        }
      });
  }

  private finishMove(drag: boolean): void {
    const move = this.state.move;
    const dragged = this.dragId;
    this.press = null;
    this.keyMove = null;
    this.dragId = null;
    this.pendingDelta = null;
    if (move === null) {
      return;
    }
    if (move.delta[0] === 0 && move.delta[1] === 0) {
      this.controller.setMoveOffset(null);
      this.update({ move: null, preview: null });
      return;
    }
    this.update({ move: null });
    const ids = this.moveIds;
    const request =
      drag && dragged !== null
        ? this.edit('pcb.edit', { op: 'dragTrack', id: dragged, offset: rounded(move.delta) })
        : this.edit('pcb.edit', { op: 'move', ids, offset: move.delta });
    void request.then((result) => {
      // The board reloads with the result and ends the move; without a
      // change nothing reloads, so the move ends here.
      this.update({ preview: null });
      if ((result?.seq ?? null) === null) {
        this.controller.setMoveOffset(null);
      }
    });
  }

  // --- Net highlight --------------------------------------------------------

  /** Highlights the net of the copper at a point (or clears it). */
  highlightAt(point: Point): void {
    const obj = this.controller.pickAtPoint(point);
    const scene = this.controller.currentScene;
    const net = obj === null || scene === null ? null : scene.netOf(obj);
    this.showNet(net);
  }

  /** Highlights every object of a net. */
  showNet(net: string | null): void {
    const scene = this.controller.currentScene;
    if (net === null || scene === null) {
      this.controller.setHighlight([]);
      this.update({ net: null });
      return;
    }
    const keys: string[] = [];
    for (let obj = 0; obj < scene.objectCount; obj += 1) {
      if (scene.netOf(obj) === net) {
        keys.push(scene.keyOf(obj));
      }
    }
    this.controller.setHighlight(keys);
    this.update({ net });
  }

  // --- Routing --------------------------------------------------------------

  private startRoute(point: Point): void {
    const layer = this.state.layer;
    const pair = this.state.tool === 'pair';
    this.host
      .call<StartReply>('pcb.routeStart', {
        doc: this.host.doc,
        at: rounded(point),
        layer,
        ...(pair ? { pair: true } : {}),
      })
      .then((start) => {
        const at = rounded(start.at);
        const partner = start.partner ?? null;
        if (pair && (partner === null || start.net === null)) {
          this.update({ hint: 'board.hints.noPartner' });
          return;
        }
        const pairWidth = start.pairWidth ?? start.width;
        this.update({
          hint: HINTS[this.state.tool],
          route: {
            net: start.net,
            netName: start.netName,
            width: pair ? pairWidth : start.width,
            viaDiameter: start.viaDiameter,
            viaDrill: start.viaDrill,
            microViaDiameter: start.microViaDiameter ?? start.viaDiameter,
            microViaDrill: start.microViaDrill ?? start.viaDrill,
            viaTypes: start.viaTypes ?? ['through'],
            layerWidths: start.layerWidths ?? {},
            startDirection: start.previous ?? null,
            layer,
            start: at,
            fixed: [],
            vias: [],
            preview: [at],
            reached: true,
            viaFits: true,
            pair:
              pair && partner !== null
                ? {
                    net: partner.net,
                    netName: partner.netName,
                    start: rounded(partner.at),
                    gap: start.pairGap ?? pairWidth,
                    centre: [],
                    live: [],
                    preview: [rounded(partner.at)],
                    fixed: { mine: [], theirs: [] },
                    history: [],
                    landed: false,
                  }
                : null,
            drawn: null,
            drawnLead: 0,
            frozen: [],
          },
        });
        if (start.netName !== '') {
          this.showNet(start.netName);
        }
      })
      .catch((error: unknown) => {
        this.host.error(error);
      });
  }

  /** The routing target for a pointer position: a pad of the net snaps to its centre. */
  private routeTarget(point: Point): Point {
    const route = this.state.route;
    const scene = this.controller.currentScene;
    const obj = this.controller.pickAtPoint(point);
    if (route !== null && scene !== null && obj !== null) {
      const type = scene.typeOf(obj);
      const net = scene.netOf(obj);
      const ours = net === route.netName || (route.pair !== null && net === route.pair.netName);
      if ((type === 'pad' || type === 'via') && ours) {
        const [x0, y0, x1, y1] = scene.box(obj);
        const [ox, oy] = scene.meta.origin;
        return rounded([(x0 + x1) / 2 + ox, (y0 + y1) / 2 + oy]);
      }
    }
    return this.snapPoint(point);
  }

  /**
   * The direction of the segment that ends where the live path starts: the
   * last fixed segment on the same layer (not across a via), or the track
   * the route began at.
   */
  private previousDirection(route: RouteState): Point | null {
    const at = route.start;
    if (route.vias.some((via) => via.at[0] === at[0] && via.at[1] === at[1])) {
      return null;
    }
    const last = route.fixed.at(-1);
    if (last === undefined) {
      return route.startDirection;
    }
    const end = last.points.at(-1);
    const before = last.points.at(-2);
    if (last.layer !== route.layer || end === undefined || before === undefined) {
      return null;
    }
    return [end[0] - before[0], end[1] - before[1]];
  }

  private requestRoute(target: Point): void {
    const route = this.state.route;
    if (route === null) {
      return;
    }
    if (this.routing) {
      this.pendingTarget = target;
      return;
    }
    this.routing = true;
    if (route.pair !== null) {
      this.requestPairRoute(route, route.pair, target);
      return;
    }
    const asked = route;
    const shove = routingMode.get() === 'shove';
    const arcs = routingArcs.get();
    const lead = arcs.on ? leadChain(route) : { count: 0, points: [] };
    this.host
      .call<RouteReply>('pcb.route', {
        doc: this.host.doc,
        layer: route.layer,
        net: route.net,
        width: route.width,
        start: route.start,
        target,
        diagonalFirst: this.state.diagonal,
        corners: routingCorners.get(),
        previous: this.previousDirection(route),
        via: route.viaDiameter,
        ...(shove
          ? {
              mode: 'shove',
              fixed: route.fixed.map((s) => ({
                layer: s.layer,
                points: s.points,
                width: Math.round(s.width),
              })),
              vias: this.routeVias(route),
            }
          : {}),
        ...(arcs.on ? { arcRadius: arcs.radius, lead: lead.points.slice(0, -1) } : {}),
      })
      .then((reply) => {
        const current = this.state.route;
        if (current !== null && current.start === asked.start && current.layer === asked.layer) {
          // Pushed tracks are drawn over the board in place of the originals.
          const pushed = reply.shove ?? null;
          this.controller.setPreviewHidden(pushed?.hidden ?? []);
          this.update({
            preview: pushed !== null && pushed.tracks.length > 0 ? pushed.tracks : null,
            route: {
              ...current,
              preview: dedupe(reply.points.map(rounded)),
              reached: reply.reached,
              viaFits: reply.viaFits ?? true,
              drawn: reply.drawn === undefined ? null : reply.drawn.map(rounded),
              drawnLead: reply.drawn === undefined ? 0 : lead.count,
            },
          });
        }
      })
      .catch(() => undefined)
      .finally(() => {
        this.routing = false;
        const next = this.pendingTarget;
        this.pendingTarget = null;
        if (next !== null) {
          this.requestRoute(next);
        }
      });
  }

  /** The preview of a differential pair: both tracks routed together. */
  private requestPairRoute(route: RouteState, pair: PairState, target: Point): void {
    this.host
      .call<PairReply>('pcb.routePair', {
        doc: this.host.doc,
        layer: route.layer,
        net: route.net,
        partner: pair.net,
        width: route.width,
        gap: pair.gap,
        start: route.start,
        partnerStart: pair.start,
        centre: pair.centre,
        target,
        diagonalFirst: this.state.diagonal,
        corners: routingCorners.get(),
      })
      .then((reply) => {
        const current = this.state.route;
        if (current?.pair === undefined || current.pair === null) {
          return;
        }
        if (current.pair.centre !== pair.centre) {
          return;
        }
        this.update({
          route: {
            ...current,
            preview: dedupe(reply.points.map(rounded)),
            reached: reply.reached,
            pair: {
              ...current.pair,
              live: reply.centre.map(rounded),
              preview: dedupe(reply.partner.map(rounded)),
              landed: reply.landed,
            },
          },
        });
      })
      .catch(() => undefined)
      .finally(() => {
        this.routing = false;
        const next = this.pendingTarget;
        this.pendingTarget = null;
        if (next !== null) {
          this.requestRoute(next);
        }
      });
  }

  /** Asks for a new preview (after the corner mode changed). */
  refreshRoute(): void {
    if (this.state.route !== null && this.pointer !== null) {
      this.requestRoute(this.routeTarget(this.pointer));
    }
  }

  /** Fixes the live path; the route continues from its end. */
  private fixPreview(): RouteState | null {
    const route = this.state.route;
    if (route === null) {
      return null;
    }
    const pair = route.pair;
    if (pair !== null) {
      if (pair.live.length <= pair.centre.length || route.preview.length < 2) {
        return route;
      }
      const fixed: RouteState = {
        ...route,
        pair: {
          ...pair,
          history: [...pair.history, { centre: pair.centre, ...pair.fixed }],
          centre: pair.live,
          fixed: { mine: route.preview, theirs: pair.preview },
        },
      };
      this.update({ route: fixed });
      return fixed;
    }
    const points = dedupe(route.preview);
    if (points.length < 2) {
      return route;
    }
    const end = points.at(-1) ?? route.start;
    const fixed = {
      ...route,
      fixed: [...route.fixed, { layer: route.layer, points, width: route.width }],
      start: end,
      preview: [end],
      // The rounded path stays until the next preview arrives.
      drawnLead: route.drawn === null ? 0 : route.drawnLead + 1,
    };
    this.update({ route: fixed });
    return fixed;
  }

  /**
   * Places a via of the chosen type at the end of the live path and
   * continues on `layer`.
   */
  private switchRouteLayer(layer: string): void {
    const current = this.state.route;
    if (current !== null && current.pair !== null) {
      this.update({ hint: 'board.hints.pairLayer' });
      return;
    }
    const route = this.fixPreview();
    if (route === null || layer === route.layer) {
      return;
    }
    const via = viaBetween(route.layer, layer, this.state.layers, routingVia.get(), route.viaTypes);
    if (via === 'notAllowed') {
      this.update({ hint: 'board.hints.viaNotAllowed' });
      return;
    }
    if (via === 'notNeighbours') {
      this.update({ hint: 'board.hints.microNeighbours' });
      return;
    }
    const diameter = via.micro ? route.microViaDiameter : route.viaDiameter;
    const drill = via.micro ? route.microViaDrill : route.viaDrill;
    const place = (): void => {
      // The rounded path on the layer the route leaves stays as it is.
      const frozen: FrozenPath[] =
        route.drawn !== null && route.drawnLead > 0
          ? [
              ...route.frozen,
              {
                from: route.fixed.length - route.drawnLead,
                to: route.fixed.length,
                layer: route.layer,
                width: route.width,
                points: route.drawn,
              },
            ]
          : [...route.frozen];
      this.update({
        layer,
        hint: HINTS.route,
        route: {
          ...route,
          layer,
          width: route.layerWidths[layer] ?? route.width,
          vias: [...route.vias, { at: route.start, ...via, diameter, drill }],
          drawn: null,
          drawnLead: 0,
          frozen,
        },
      });
    };
    const through = via.from === this.state.layers[0] && via.to === this.state.layers.at(-1);
    if (through && !via.micro) {
      if (route.viaFits) {
        place();
      } else {
        this.update({ hint: 'board.hints.viaBlocked' });
      }
      return;
    }
    // A blind, buried or microvia only needs room on its own layers.
    this.host
      .call<{ fits: boolean }>('pcb.viaFits', {
        doc: this.host.doc,
        net: route.net,
        at: route.start,
        diameter,
        layers: [via.from, via.to],
      })
      .then(({ fits }) => {
        if (this.state.route !== route) {
          return;
        }
        if (fits) {
          place();
        } else {
          this.update({ hint: 'board.hints.viaBlocked' });
        }
      })
      .catch((error: unknown) => {
        this.host.error(error);
      });
  }

  /** The vias of a route, as the engine takes them. */
  private routeVias(route: RouteState): Record<string, unknown>[] {
    return route.vias.map((via) => ({
      at: via.at,
      diameter: Math.round(via.diameter),
      drill: Math.round(via.drill),
      from: via.from,
      to: via.to,
      micro: via.micro,
    }));
  }

  /**
   * Puts the fixed segments and vias into the board; in push-and-shove
   * mode the tracks they push move aside in the same step.
   */
  finishRoute(): void {
    const route = this.state.route;
    if (route === null) {
      return;
    }
    // Still in the routing tool: say how to get back to the select tool.
    const routing = this.state.tool === 'route' || this.state.tool === 'pair';
    this.update({
      route: null,
      preview: null,
      ...(routing ? { hint: 'board.hints.routeEnded' as const } : {}),
    });
    const pair = route.pair;
    if (pair !== null) {
      if (pair.fixed.mine.length >= 2 && pair.fixed.theirs.length >= 2) {
        void this.edit('pcb.addTracks', {
          net: route.net,
          width: Math.round(route.width),
          segments: [{ layer: route.layer, points: pair.fixed.mine }],
          pair: { net: pair.net, segments: [{ layer: route.layer, points: pair.fixed.theirs }] },
        });
      }
      return;
    }
    if (route.fixed.length === 0 && route.vias.length === 0) {
      this.controller.setPreviewHidden([]);
      return;
    }
    const shove = routingMode.get() === 'shove';
    const arcs = routingArcs.get();
    void this.edit('pcb.addTracks', {
      net: route.net,
      width: Math.round(route.width),
      segments: route.fixed.map((s) => ({
        layer: s.layer,
        points: s.points,
        width: Math.round(s.width),
      })),
      vias: this.routeVias(route),
      ...(shove ? { mode: 'shove', corners: routingCorners.get() } : {}),
      ...(arcs.on ? { arcRadius: Math.round(arcs.radius) } : {}),
    }).then((result) => {
      // The board reloads and shows the pushed tracks; without a change
      // the originals come back.
      if (result?.seq === undefined || result.seq === null) {
        this.controller.setPreviewHidden([]);
      }
    });
  }

  private undoSegment(): void {
    const route = this.state.route;
    if (route === null) {
      return;
    }
    const pair = route.pair;
    if (pair !== null) {
      const last = pair.history.at(-1);
      if (last === undefined) {
        this.update({ route: null, preview: null });
        return;
      }
      this.update({
        route: {
          ...route,
          preview: last.mine.length > 0 ? last.mine : [route.start],
          pair: {
            ...pair,
            history: pair.history.slice(0, -1),
            centre: last.centre,
            live: last.centre,
            fixed: { mine: last.mine, theirs: last.theirs },
            preview: last.theirs.length > 0 ? last.theirs : [pair.start],
            landed: false,
          },
        },
      });
      if (this.pointer !== null) {
        this.requestRoute(this.routeTarget(this.pointer));
      }
      return;
    }
    const last = route.fixed.at(-1);
    if (last === undefined) {
      this.controller.setPreviewHidden([]);
      this.update({ route: null, preview: null });
      return;
    }
    const start = last.points[0] ?? route.start;
    const vias = route.vias.filter((v) => v.at[0] !== route.start[0] || v.at[1] !== route.start[1]);
    const fixed = route.fixed.slice(0, -1);
    this.update({
      layer: last.layer,
      route: {
        ...route,
        fixed,
        start,
        layer: last.layer,
        width: last.width,
        preview: [start],
        vias,
        // The next preview rounds the chain again.
        drawn: null,
        drawnLead: 0,
        // A chain that ends where the route goes on, on the same layer,
        // is live again.
        frozen: route.frozen.filter(
          (path) =>
            path.to < fixed.length || (path.to === fixed.length && path.layer !== last.layer),
        ),
      },
    });
  }

  // --- Bus routing ----------------------------------------------------------

  /**
   * A click with the bus tool: on a pad (or track end) of a net it adds
   * that start (or takes it away again); in free space it starts routing
   * the collected starts; while routing it fixes the live path.
   */
  private busClick(point: Point): void {
    const bus = this.state.bus;
    if (bus?.routing === true) {
      const fixed = this.fixBus();
      if (fixed?.landed === true) {
        this.finishBus();
      }
      return;
    }
    const layer = this.state.layer;
    this.host
      .call<StartReply>('pcb.routeStart', { doc: this.host.doc, at: rounded(point), layer })
      .then((start) => {
        const current = this.state.bus;
        const members = current?.members ?? [];
        if (start.net === null) {
          // Free space: route the collected starts.
          if (members.length < 2) {
            this.update({ hint: 'board.hints.busTwo' });
            return;
          }
          const routing: BusState = {
            members,
            routing: true,
            layer: current?.layer ?? layer,
            width: current?.width ?? start.width,
            spacing: null,
            centre: [],
            live: [],
            previews: members.map((m) => [m.start]),
            fixed: members.map(() => []),
            history: [],
            reached: false,
            landed: false,
          };
          this.update({ bus: routing, hint: 'board.hints.busRoute' });
          this.requestBus(this.busTarget(point));
          return;
        }
        const at = rounded(start.at);
        const known = members.findIndex((m) => m.start[0] === at[0] && m.start[1] === at[1]);
        const next =
          known >= 0
            ? members.filter((_, i) => i !== known)
            : [...members, { net: start.net, netName: start.netName, start: at }];
        this.update({
          hint: 'board.hints.busCollect',
          bus:
            next.length === 0
              ? null
              : {
                  members: next,
                  routing: false,
                  layer: current?.layer ?? layer,
                  width: current?.width ?? start.width,
                  spacing: null,
                  centre: [],
                  live: [],
                  previews: next.map((m) => [m.start]),
                  fixed: next.map(() => []),
                  history: [],
                  reached: false,
                  landed: false,
                },
        });
      })
      .catch((error: unknown) => {
        this.host.error(error);
      });
  }

  /** The target of the bus for a pointer position: pads snap to their centre. */
  private busTarget(point: Point): Point {
    const bus = this.state.bus;
    const scene = this.controller.currentScene;
    const obj = this.controller.pickAtPoint(point);
    if (bus !== null && scene !== null && obj !== null) {
      const net = scene.netOf(obj);
      const type = scene.typeOf(obj);
      if ((type === 'pad' || type === 'via') && bus.members.some((m) => m.netName === net)) {
        const [x0, y0, x1, y1] = scene.box(obj);
        const [ox, oy] = scene.meta.origin;
        return rounded([(x0 + x1) / 2 + ox, (y0 + y1) / 2 + oy]);
      }
    }
    return this.snapPoint(point);
  }

  private busRequesting = false;
  private pendingBusTarget: Point | null = null;

  private requestBus(target: Point): void {
    const bus = this.state.bus;
    if (bus?.routing !== true) {
      return;
    }
    if (this.busRequesting) {
      this.pendingBusTarget = target;
      return;
    }
    this.busRequesting = true;
    const asked = bus.centre;
    this.host
      .call<BusReply>('pcb.routeBus', {
        doc: this.host.doc,
        layer: bus.layer,
        members: bus.members.map((m) => ({ net: m.net, start: m.start })),
        width: bus.width,
        ...(bus.spacing === null ? {} : { spacing: bus.spacing }),
        centre: bus.centre,
        target,
        diagonalFirst: this.state.diagonal,
        corners: routingCorners.get(),
      })
      .then((reply) => {
        const current = this.state.bus;
        if (current?.routing !== true || current.centre !== asked) {
          return;
        }
        this.update({
          bus: {
            ...current,
            spacing: reply.spacing,
            live: reply.centre.map(rounded),
            previews: reply.tracks.map((t) => dedupe(t.map(rounded))),
            reached: reply.reached,
            landed: reply.landed,
          },
        });
      })
      .catch(() => undefined)
      .finally(() => {
        this.busRequesting = false;
        const next = this.pendingBusTarget;
        this.pendingBusTarget = null;
        if (next !== null) {
          this.requestBus(next);
        }
      });
  }

  /** Fixes the live bus path; the bus goes on from its end. */
  private fixBus(): BusState | null {
    const bus = this.state.bus;
    if (bus?.routing !== true) {
      return bus;
    }
    if (bus.live.length <= bus.centre.length || bus.previews.some((t) => t.length < 2)) {
      return bus;
    }
    const fixed: BusState = {
      ...bus,
      history: [...bus.history, { centre: bus.centre, fixed: bus.fixed }],
      centre: bus.live,
      fixed: bus.previews,
    };
    this.update({ bus: fixed });
    return fixed;
  }

  /** Backspace: the last fixed piece of the bus, or the last start collected. */
  private undoBus(): void {
    const bus = this.state.bus;
    if (bus === null) {
      return;
    }
    if (!bus.routing) {
      const members = bus.members.slice(0, -1);
      this.update({ bus: members.length === 0 ? null : { ...bus, members } });
      return;
    }
    const last = bus.history.at(-1);
    if (last === undefined) {
      // Back to collecting.
      this.update({
        bus: { ...bus, routing: false, live: [], previews: bus.members.map((m) => [m.start]) },
        hint: 'board.hints.busCollect',
      });
      return;
    }
    this.update({
      bus: {
        ...bus,
        history: bus.history.slice(0, -1),
        centre: last.centre,
        live: last.centre,
        fixed: last.fixed,
        previews: last.fixed,
        landed: false,
      },
    });
    if (this.pointer !== null) {
      this.requestBus(this.busTarget(this.pointer));
    }
  }

  /** Puts the fixed bus into the board (collected starts are dropped). */
  finishBus(): void {
    const bus = this.state.bus;
    if (bus === null) {
      return;
    }
    const inBus = this.state.tool === 'bus';
    this.update({ bus: null, ...(inBus ? { hint: 'board.hints.busEnded' as const } : {}) });
    const [first, ...others] = bus.members;
    if (!bus.routing || first === undefined || bus.fixed.some((t) => t.length < 2)) {
      return;
    }
    const segments = (points: readonly Point[]): Record<string, unknown>[] => [
      { layer: bus.layer, points },
    ];
    void this.edit('pcb.addTracks', {
      net: first.net,
      width: Math.round(bus.width),
      segments: segments(bus.fixed[0] ?? []),
      bus: others.map((m, i) => ({ net: m.net, segments: segments(bus.fixed[i + 1] ?? []) })),
    });
  }

  // --- Polygons and texts ---------------------------------------------------

  private closePolygon(): void {
    const points = this.state.polygon;
    const tool = this.state.tool;
    if (tool === 'room') {
      // A room asks for its name before it is made.
      const last = points[points.length - 1];
      if (points.length >= 3 && last !== undefined) {
        this.update({ prompt: { at: last, value: '' } });
      } else {
        this.update({ polygon: [] });
      }
      return;
    }
    this.update({ polygon: [] });
    if (tool === 'outline') {
      if (points.length >= 3) {
        this.insertOutline({ polygon: { points } });
      }
      return;
    }
    if (points.length >= 3 && (tool === 'zone' || tool === 'keepout' || tool === 'flex')) {
      this.host.newZone(points, tool, this.state.layer);
    }
  }

  private insertOutline(geometry: Record<string, unknown>): void {
    this.run('edit.apply', {
      label: 'draw-outline',
      changes: [
        {
          op: 'insert',
          doc: this.host.doc,
          object: {
            type: 'boardShape',
            id: crypto.randomUUID(),
            layer: 'outline',
            geometry,
            width: 100_000,
          },
        },
      ],
    });
  }

  submitPrompt(text: string): void {
    const prompt = this.state.prompt;
    this.update({ prompt: null });
    const value = text.trim();
    if (this.state.tool === 'room') {
      const outline = this.state.polygon;
      this.update({ polygon: [] });
      if (value !== '' && outline.length >= 3) {
        this.run('pcb.addRoom', { name: value, outline });
        // Next: select parts (Shift+click) and place them into the room.
        this.update({ tool: 'select', hint: HINTS.select });
      }
      return;
    }
    if (this.state.tool === 'dimension') {
      // The note of a leader.
      const [tip, elbow] = this.state.polygon;
      this.update({ polygon: [] });
      if (value !== '' && tip !== undefined && elbow !== undefined) {
        this.run('pcb.addDimension', { kind: 'leader', start: tip, end: elbow, text: value });
      }
      return;
    }
    if (prompt === null || value === '') {
      return;
    }
    const layer = silkOf(this.state.layer);
    this.run('edit.apply', {
      label: 'add-text',
      changes: [
        {
          op: 'insert',
          doc: this.host.doc,
          object: {
            type: 'boardText',
            id: crypto.randomUUID(),
            layer,
            text: value,
            at: prompt.at,
            style: { size: 1_000_000, thickness: 150_000 },
            mirrored: layer === 'silk.bottom',
          },
        },
      ],
    });
  }

  cancelPrompt(): void {
    const drop = this.state.tool === 'dimension' || this.state.tool === 'room';
    this.update({ prompt: null, polygon: drop ? [] : this.state.polygon });
  }

  // --- Interaction ----------------------------------------------------------

  pointerDown(point: Point, event: PointerEvent): boolean {
    if (this.state.prompt !== null) {
      this.cancelPrompt();
    }
    const p = this.snapPoint(point);
    if (this.keyMove !== null) {
      this.finishMove(this.keyMove.drag);
      return true;
    }
    switch (this.state.tool) {
      case 'select': {
        if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) {
          return false;
        }
        const obj = this.controller.pickSelectableAtPoint(point);
        if (obj === null) {
          return false;
        }
        // The hit object itself is selected (a pad shows in the inspector);
        // a drag moves its footprint.
        const root = this.controller.rootOf(obj);
        const fresh = !this.controller.isSelected(obj) && !this.controller.isSelected(root);
        if (fresh) {
          this.controller.select([obj]);
        }
        this.press = {
          start: p,
          screen: this.controller.screenOf(point),
          moving: false,
          // A pad or text of a part that was not selected: a drag moves the part.
          ...(fresh && root !== obj ? { part: root } : {}),
        };
        return true;
      }
      case 'route':
      case 'pair': {
        const route = this.state.route;
        if (route === null) {
          this.startRoute(point);
          return true;
        }
        const fixed = this.fixPreview();
        // A pair that ends on the pads at the target is complete.
        if (fixed?.pair?.landed === true) {
          this.finishRoute();
          return true;
        }
        // A click on copper of the route's net ends the route.
        const obj = this.controller.pickAtPoint(point);
        const scene = this.controller.currentScene;
        const end = fixed?.start;
        const target = this.routeTarget(point);
        if (
          fixed !== null &&
          obj !== null &&
          scene !== null &&
          route.netName !== '' &&
          scene.netOf(obj) === route.netName &&
          fixed.reached &&
          end?.[0] === target[0] &&
          end[1] === target[1]
        ) {
          this.finishRoute();
        }
        return true;
      }
      case 'bus':
        this.busClick(point);
        return true;
      case 'via':
        this.host
          .call<StartReply>('pcb.routeStart', {
            doc: this.host.doc,
            at: rounded(point),
            layer: this.state.layer,
          })
          .then((start) => {
            this.run('pcb.addTracks', {
              net: start.net,
              width: Math.round(start.width),
              vias: [
                {
                  at: p,
                  diameter: Math.round(start.viaDiameter),
                  drill: Math.round(start.viaDrill),
                },
              ],
            });
          })
          .catch((error: unknown) => {
            this.host.error(error);
          });
        return true;
      case 'zone':
      case 'keepout':
      case 'flex':
        this.update({ polygon: [...this.state.polygon, p] });
        return true;
      case 'room': {
        const polygon = this.state.polygon;
        if (this.state.outlineShape === 'rect') {
          const first = polygon[0];
          if (first === undefined) {
            this.update({ polygon: [p] });
          } else if (first[0] !== p[0] && first[1] !== p[1]) {
            // The four corners, then the name.
            this.update({
              polygon: [first, [p[0], first[1]], p, [first[0], p[1]]],
              prompt: { at: p, value: '' },
            });
          }
        } else {
          this.update({ polygon: [...polygon, p] });
        }
        return true;
      }
      case 'outline': {
        const polygon = this.state.polygon;
        if (this.state.outlineShape === 'rect') {
          const first = polygon[0];
          if (first === undefined) {
            this.update({ polygon: [p] });
          } else if (first[0] !== p[0] && first[1] !== p[1]) {
            this.update({ polygon: [] });
            this.insertOutline({ rect: { start: first, end: p } });
          }
        } else {
          this.update({ polygon: [...polygon, p] });
        }
        return true;
      }
      case 'text':
        this.update({ prompt: { at: p, value: '' } });
        return true;
      case 'dimension': {
        const kind = this.state.dimension;
        const points = [...this.state.polygon, p];
        const [a, b, c] = points;
        if (b !== undefined && a?.[0] === b[0] && a[1] === b[1]) {
          return true;
        }
        if (kind === 'leader' && a !== undefined && b !== undefined) {
          this.update({ polygon: [a, b], prompt: { at: b, value: '' } });
          return true;
        }
        if (a !== undefined && b !== undefined && c !== undefined) {
          this.update({ polygon: [] });
          this.run('pcb.addDimension', { kind, start: a, end: b, offset: offsetOf(kind, a, b, c) });
          return true;
        }
        this.update({ polygon: points });
        return true;
      }
      case 'footprint':
        if (this.state.footprint !== null) {
          this.run('pcb.place', {
            footprint: this.state.footprint,
            at: p,
            rotation: this.state.rotation,
            side: this.state.layer === 'cu.bottom' ? 'bottom' : 'top',
          });
        }
        return true;
      case 'highlight':
        this.highlightAt(point);
        return true;
    }
  }

  pointerMove(point: Point): void {
    this.pointer = point;
    const p = this.snapPoint(point);
    const cursor = this.state.cursor;
    if (cursor?.[0] !== p[0] || cursor[1] !== p[1]) {
      this.update({ cursor: p });
      if (this.state.route !== null) {
        this.requestRoute(this.routeTarget(point));
      }
      if (this.state.bus?.routing === true) {
        this.requestBus(this.busTarget(point));
      }
    }
    const press = this.press;
    if (press !== null) {
      if (!press.moving) {
        const screen = this.controller.screenOf(point);
        if (
          Math.hypot(screen[0] - press.screen[0], screen[1] - press.screen[1]) > DRAG_THRESHOLD_PX
        ) {
          press.moving = true;
          if (press.part !== undefined) {
            // The whole part follows the pointer, not only the pad or text.
            this.controller.select([press.part]);
          }
          this.beginMove(this.selectedObjects(), true);
        }
      }
      if (press.moving) {
        this.updateMove(press.start, p);
      }
    } else if (this.keyMove !== null) {
      this.updateMove(this.keyMove.start, p);
    }
  }

  pointerUp(_point: Point, event: PointerEvent): void {
    if (this.press?.moving === true) {
      this.finishMove(!event.altKey);
    }
    this.press = null;
  }

  doubleClick(point: Point): void {
    switch (this.state.tool) {
      case 'route':
      case 'pair':
        this.finishRoute();
        return;
      case 'bus':
        this.finishBus();
        return;
      case 'zone':
      case 'keepout':
      case 'flex':
      case 'outline':
      case 'room':
        // The double click added the last point twice.
        this.update({ polygon: dedupe(this.state.polygon) });
        this.closePolygon();
        return;
      case 'select': {
        const obj = this.controller.pickAtPoint(point);
        const scene = this.controller.currentScene;
        if (obj !== null && scene !== null) {
          const root = this.controller.rootOf(obj);
          if (scene.typeOf(root) === 'zone') {
            this.host.editZone(scene.idOf(root));
          }
        }
        return;
      }
      case 'via':
      case 'text':
      case 'footprint':
      case 'highlight':
      case 'dimension':
        return;
    }
  }

  pointerLeave(): void {
    this.pointer = null;
    this.update({ cursor: null });
  }

  keyDown(event: KeyboardEvent): boolean {
    if (this.state.prompt !== null) {
      return false;
    }
    const command = commandFor('board', event);
    if (command !== null && this.runCommand(command)) {
      return true;
    }
    const mod = event.ctrlKey || event.metaKey;
    if (mod && !event.altKey && !event.shiftKey) {
      switch (event.key.toLowerCase()) {
        case 'c':
          void this.copySelection();
          return true;
        case 'x':
          void this.cutSelection();
          return true;
        case 'v':
          this.paste();
          return true;
        case 'd':
          void this.duplicateSelection();
          return true;
        default:
          break;
      }
    }
    if (mod || event.altKey) {
      return mod && (event.key === 'Delete' || event.key === 'Backspace');
    }
    switch (event.key) {
      case 'Escape':
        return this.escape();
      case 'Enter':
        if (this.state.route !== null) {
          this.fixPreview();
          this.finishRoute();
          return true;
        }
        if (this.state.bus !== null) {
          this.fixBus();
          this.finishBus();
          return true;
        }
        if (this.state.polygon.length > 0) {
          this.closePolygon();
          return true;
        }
        return false;
      case 'Backspace':
        if (this.state.route !== null) {
          this.undoSegment();
          return true;
        }
        if (this.state.bus !== null) {
          this.undoBus();
          return true;
        }
        if (this.state.polygon.length > 0) {
          this.update({ polygon: this.state.polygon.slice(0, -1) });
          return true;
        }
        this.deleteSelection();
        return true;
      case 'Delete':
        this.deleteSelection();
        return true;
      default:
        return false;
    }
  }

  /** Runs a command of a key (see `SHORTCUT_COMMANDS`). */
  private runCommand(command: string): boolean {
    switch (command) {
      case 'board.layerUp':
        this.stepLayer(-1);
        return true;
      case 'board.layerDown':
        this.stepLayer(1);
        return true;
      case 'board.bend':
        if (this.state.tool === 'outline' || this.state.tool === 'room') {
          this.setOutlineShape(this.state.outlineShape === 'rect' ? 'polygon' : 'rect');
        } else {
          this.update({ diagonal: !this.state.diagonal });
          const target = this.pointer === null ? null : this.routeTarget(this.pointer);
          if (target !== null) {
            this.requestRoute(target);
          }
          if (this.state.bus?.routing === true && this.pointer !== null) {
            this.requestBus(this.busTarget(this.pointer));
          }
        }
        return true;
      case 'board.via':
        if (this.state.bus?.routing === true) {
          this.update({ hint: 'board.hints.busLayer' });
          return true;
        }
        if (this.state.route !== null) {
          this.switchRouteLayer(otherLayer(this.state.route.layer, this.state.layers));
        } else {
          this.setTool('via');
        }
        return true;
      case 'board.rotate':
      case 'board.rotateBack': {
        const back = command === 'board.rotateBack';
        if (this.state.tool === 'footprint') {
          this.update({ rotation: (this.state.rotation + (back ? 270 : 90)) % 360 });
        } else {
          this.rotateSelection(back);
        }
        return true;
      }
      case 'board.flip':
        this.flipSelection();
        return true;
      case 'board.fillZones':
        this.fillZones(true);
        return true;
      case 'board.lock':
      case 'board.unlock':
        this.lockSelection(command === 'board.lock');
        return true;
      case 'board.move':
      case 'board.drag':
        this.startKeyMove(command === 'board.drag');
        return true;
      case 'board.group':
      case 'board.ungroup':
        this.editSelection(command === 'board.group' ? 'group' : 'ungroup');
        return true;
      case 'board.highlightAt':
        if (this.pointer !== null) {
          this.highlightAt(this.pointer);
        }
        return true;
      case 'board.footprint':
        this.host.chooseFootprint();
        return true;
      default: {
        const tool = TOOL_COMMANDS.get(command);
        if (tool === undefined) {
          return false;
        }
        this.setTool(tool);
        return true;
      }
    }
  }

  private escape(): boolean {
    if (this.state.route !== null) {
      // The live path is dropped; fixed segments go into the board.
      this.finishRoute();
      return true;
    }
    if (this.state.bus !== null) {
      // Collected starts are dropped; a fixed bus goes into the board.
      this.finishBus();
      return true;
    }
    if (this.state.move !== null || this.keyMove !== null || this.state.polygon.length > 0) {
      this.cancel();
      return true;
    }
    if (this.state.tool !== 'select') {
      this.setTool('select');
      this.update({ footprint: null });
      return true;
    }
    if (this.state.net !== null) {
      this.showNet(null);
      return true;
    }
    return false;
  }
}
