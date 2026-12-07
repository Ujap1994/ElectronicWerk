import { useState, useSyncExternalStore, type ReactNode } from 'react';

import type { MessageKey } from '@shared/i18n';

import { ContextMenu, SEPARATOR, type MenuEntry } from '../components/ContextMenu';
import { Icon, type IconName } from '../components/Icon';
import { useAppState } from '../state';
import type { BoardEditor, BoardTool, RouteMode, ViaChoice } from './editor';
import {
  crossProbing,
  drcState,
  netInspector,
  routingArcs,
  routingCorners,
  routingMode,
  routingVia,
  setRoutingArcs,
  setRoutingCorners,
  setRoutingMode,
  setRoutingVia,
  type BoardCommands,
} from './stores';
import { shortcutLabel } from '../shortcuts';
import { LengthInput } from '../libedit/fields';
import type { Units } from '@shared/project';
import { DIMENSION_KINDS } from './dimension';

const VIA_CHOICES: readonly ViaChoice[] = ['through', 'blind', 'micro'];
/** The tools that route: the toolbar shows the router's options with them. */
const ROUTING_TOOLS: ReadonlySet<BoardTool> = new Set<BoardTool>(['route', 'pair', 'bus', 'via']);
const ROUTE_MODES: readonly RouteMode[] = ['walkaround', 'shove'];

/** Whether routes walk around the tracks of other nets or push them aside. */
function RouteModeSelect({ editor }: { readonly editor: BoardEditor }): ReactNode {
  const { t } = useAppState();
  const mode = useSyncExternalStore(routingMode.subscribe, routingMode.get);
  return (
    <label className="board-layer" title={t('board.actions.routeModeTip')}>
      <span className="board-layer__label">{t('board.actions.routeMode')}</span>
      <select
        aria-label={t('board.actions.routeMode')}
        value={mode}
        data-testid="board-route-mode"
        onChange={(event) => {
          const value = event.target.value;
          if (value === 'walkaround' || value === 'shove') {
            setRoutingMode(value);
            editor.refreshRoute();
          }
        }}
      >
        {ROUTE_MODES.map((choice) => (
          <option key={choice} value={choice}>
            {t(`board.routeModes.${choice}`)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Arc corners for new routes: on or off, and their radius. */
function ArcControls({
  editor,
  units,
}: {
  readonly editor: BoardEditor;
  readonly units: Units;
}): ReactNode {
  const { t } = useAppState();
  const arcs = useSyncExternalStore(routingArcs.subscribe, routingArcs.get);
  return (
    <>
      <Button
        icon="arcCorner"
        label={t('board.actions.arcs')}
        tip={t('board.actions.arcsTip')}
        pressed={arcs.on}
        testId="board-arcs"
        onClick={() => {
          setRoutingArcs({ ...arcs, on: !arcs.on });
          editor.refreshRoute();
        }}
      />
      {arcs.on && (
        <span className="board-layer" title={t('board.actions.arcRadiusTip')}>
          <span className="board-layer__label">{t('board.actions.arcRadius')}</span>
          <LengthInput
            bare
            label={t('board.actions.arcRadius')}
            value={arcs.radius}
            units={units}
            min={10_000}
            testId="board-arc-radius"
            onSave={(radius) => {
              setRoutingArcs({ on: true, radius });
              editor.refreshRoute();
            }}
          />
        </span>
      )}
    </>
  );
}

/** The via type placed when a route changes layers. */
function ViaSelect(): ReactNode {
  const { t } = useAppState();
  const via = useSyncExternalStore(routingVia.subscribe, routingVia.get);
  return (
    <label className="board-layer" title={t('board.actions.viaTypeTip')}>
      <span className="board-layer__label">{t('board.actions.viaType')}</span>
      <select
        aria-label={t('board.actions.viaType')}
        value={via}
        data-testid="board-via-type"
        onChange={(event) => {
          const value = event.target.value;
          if (value === 'through' || value === 'blind' || value === 'micro') {
            setRoutingVia(value);
          }
        }}
      >
        {VIA_CHOICES.map((choice) => (
          <option key={choice} value={choice}>
            {t(`board.viaTypes.${choice}`)}
          </option>
        ))}
      </select>
    </label>
  );
}

interface ToolSpec {
  readonly tool: BoardTool;
  readonly icon: IconName;
}

/** The layout tools in toolbar order. */
const TOOLS: readonly ToolSpec[] = [
  { tool: 'select', icon: 'pointer' },
  { tool: 'footprint', icon: 'chip' },
  { tool: 'route', icon: 'track' },
  { tool: 'pair', icon: 'pair' },
  { tool: 'bus', icon: 'busRoute' },
  { tool: 'via', icon: 'via' },
  { tool: 'zone', icon: 'zone' },
  { tool: 'keepout', icon: 'keepout' },
  { tool: 'outline', icon: 'outline' },
  { tool: 'text', icon: 'text' },
  { tool: 'dimension', icon: 'dimension' },
  { tool: 'room', icon: 'room' },
  { tool: 'highlight', icon: 'highlight' },
];

function Button({
  icon,
  label,
  tip,
  pressed,
  disabled = false,
  testId,
  onClick,
}: {
  readonly icon: IconName;
  readonly label: string;
  readonly tip: string;
  readonly pressed?: boolean;
  readonly disabled?: boolean;
  readonly testId: string;
  readonly onClick: () => void;
}): ReactNode {
  return (
    <button
      type="button"
      className="viewer-tool"
      title={tip}
      aria-label={label}
      aria-pressed={pressed}
      disabled={disabled}
      data-testid={testId}
      onClick={onClick}
    >
      <Icon name={icon} size={18} />
    </button>
  );
}

/** The layout tools (a column at the left edge of the board). */
export function BoardToolPalette({
  editor,
  commands,
}: {
  readonly editor: BoardEditor;
  readonly commands: BoardCommands;
}): ReactNode {
  const { t, appInfo } = useAppState();
  const mac = appInfo.platform === 'darwin';
  const state = useSyncExternalStore(editor.subscribe, editor.snapshot);
  return (
    <div
      className="tool-palette"
      role="toolbar"
      aria-orientation="vertical"
      aria-label={t('board.toolbar')}
      data-testid="board-tool-palette"
    >
      {TOOLS.map(({ tool, icon }) => {
        const label = t(`board.tools.${tool}` as MessageKey);
        const key = tool === 'select' ? 'Esc' : shortcutLabel(`board.${tool}`, mac);
        return (
          <Button
            key={tool}
            icon={icon}
            label={label}
            tip={`${label} (${key})\n${t(`board.tips.${tool}` as MessageKey)}`}
            pressed={state.tool === tool}
            testId={`board-tool-${tool}`}
            onClick={() => {
              if (tool === 'footprint') {
                commands.placeFootprint();
              } else {
                editor.setTool(tool);
              }
            }}
          />
        );
      })}
    </div>
  );
}

/** The kind of the next dimension (shown while the dimension tool is on). */
function DimensionSelect({ editor }: { readonly editor: BoardEditor }): ReactNode {
  const { t } = useAppState();
  const state = useSyncExternalStore(editor.subscribe, editor.snapshot);
  if (state.tool !== 'dimension') {
    return null;
  }
  return (
    <label className="board-layer" title={t('board.dimensions.kindTip')}>
      <span className="board-layer__label">{t('board.dimensions.kind')}</span>
      <select
        aria-label={t('board.dimensions.kind')}
        value={state.dimension}
        data-testid="board-dimension-kind"
        onChange={(event) => {
          const kind = DIMENSION_KINDS.find((k) => k === event.target.value);
          if (kind !== undefined) {
            editor.setDimensionKind(kind);
          }
        }}
      >
        {DIMENSION_KINDS.map((kind) => (
          <option key={kind} value={kind}>
            {t(`board.dimensions.kinds.${kind}`)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** The active copper layer (Page Up / Page Down). */
function LayerSelect({ editor }: { readonly editor: BoardEditor }): ReactNode {
  const { t } = useAppState();
  const state = useSyncExternalStore(editor.subscribe, editor.snapshot);
  const current = state.route?.layer ?? state.layer;
  return (
    <label className="board-layer" title={`${t('board.activeLayer')} (PgUp/PgDn)`}>
      <span className={`board-layer__swatch board-layer__swatch--${current.replace('.', '-')}`} />
      <select
        aria-label={t('board.activeLayer')}
        value={current}
        data-testid="board-layer"
        onChange={(event) => {
          editor.setLayer(event.target.value);
        }}
      >
        {state.layers.map((layer) => (
          <option key={layer} value={layer}>
            {layerName(t, layer)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** A readable name of a copper layer key. */
export function layerName(t: ReturnType<typeof useAppState>['t'], layer: string): string {
  if (layer === 'cu.top') {
    return t('board.layers.top');
  }
  if (layer === 'cu.bottom') {
    return t('board.layers.bottom');
  }
  const inner = /^cu\.in(\d+)$/u.exec(layer);
  return inner === null ? layer : t('board.layers.inner', { n: inner[1] ?? '' });
}

/** Arrangement commands for several footprints. */
function ArrangeMenu({
  editor,
  onClose,
}: {
  readonly editor: BoardEditor;
  readonly onClose: () => void;
}): ReactNode {
  const { t } = useAppState();
  const items: readonly [string, () => void][] = [
    [
      'left',
      () => {
        editor.align('left');
      },
    ],
    [
      'right',
      () => {
        editor.align('right');
      },
    ],
    [
      'top',
      () => {
        editor.align('top');
      },
    ],
    [
      'bottom',
      () => {
        editor.align('bottom');
      },
    ],
    [
      'centerX',
      () => {
        editor.align('centerX');
      },
    ],
    [
      'centerY',
      () => {
        editor.align('centerY');
      },
    ],
    [
      'distributeX',
      () => {
        editor.distribute('x');
      },
    ],
    [
      'distributeY',
      () => {
        editor.distribute('y');
      },
    ],
  ];
  return (
    <div className="popover board-arrange" role="menu" data-testid="board-arrange-menu">
      {items.map(([key, run]) => (
        <button
          key={key}
          type="button"
          role="menuitem"
          className="popover__item"
          data-testid={`arrange-${key}`}
          onClick={() => {
            run();
            onClose();
          }}
        >
          {t(`board.arrange.${key}` as MessageKey)}
        </button>
      ))}
    </div>
  );
}

/** Edit actions and board commands in the view toolbar. */
/**
 * The board tools that are not needed all the time, with their names, in
 * groups: the board, placement, routing and imports.
 */
function ToolsMenu({ commands }: { readonly commands: BoardCommands }): ReactNode {
  const { t } = useAppState();
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const item = (
    id: string,
    icon: IconName,
    label: MessageKey,
    run: () => void,
    tip?: MessageKey,
  ): MenuEntry => ({
    id,
    icon,
    label: t(label),
    run,
    ...(tip === undefined ? {} : { tip: t(tip) }),
  });
  const entries: MenuEntry[] = [
    item('setup', 'setup', 'board.actions.setup', commands.setup),
    item('guide', 'guide', 'board.guide.title', commands.guide),
    SEPARATOR,
    item(
      'arrange-parts',
      'distribute',
      'board.actions.arrangeParts',
      commands.arrangeParts,
      'board.actions.arrangePartsTip',
    ),
    item('place-designators', 'text', 'board.actions.placeDesignators', commands.placeDesignators),
    item('rooms-from-sheets', 'room', 'board.actions.roomsFromSheets', commands.roomsFromSheets),
    item(
      'channels',
      'channels',
      'board.actions.channels',
      commands.channels,
      'board.actions.channelsTip',
    ),
    SEPARATOR,
    item('fanout', 'fanout', 'board.actions.fanout', commands.fanout, 'board.actions.fanoutTip'),
    item(
      'lengths',
      'length',
      'board.actions.lengths',
      commands.lengths,
      'board.actions.lengthsTip',
    ),
    item(
      'round-corners',
      'roundCorners',
      'board.actions.roundCorners',
      commands.roundCorners,
      'board.actions.roundCornersTip',
    ),
    item(
      'teardrops',
      'teardrop',
      'board.actions.teardrops',
      commands.teardrops,
      'board.actions.teardropsTip',
    ),
    item('widen-tracks', 'track', 'board.actions.widenTracks', commands.widenTracks),
    item('power', 'power', 'board.actions.power', commands.power, 'board.actions.powerTip'),
    item('flex', 'zone', 'board.actions.flex', commands.flex, 'board.actions.flexTip'),
    item('stitch', 'stitch', 'board.actions.stitch', commands.stitch, 'board.actions.stitchTip'),
    SEPARATOR,
    item('dxf', 'importFile', 'board.actions.dxf', commands.importDxf),
    item(
      'gerber-ref',
      'layers',
      'board.actions.gerberRef',
      commands.gerberReference,
      'board.actions.gerberRefTip',
    ),
    item('picture', 'image', 'board.picture.open', commands.picture, 'board.picture.openTip'),
  ];
  return (
    <>
      <button
        type="button"
        className="viewer-tool viewer-tool--text"
        aria-haspopup="menu"
        aria-expanded={at !== null}
        title={t('board.actions.toolsTip')}
        data-testid="board-tools"
        onClick={(event) => {
          if (at !== null) {
            setAt(null);
            return;
          }
          const rect = event.currentTarget.getBoundingClientRect();
          setAt({ x: rect.left, y: rect.bottom + 2 });
        }}
      >
        <Icon name="more" size={18} />
        <span>{t('board.actions.tools')}</span>
      </button>
      {at !== null && (
        <ContextMenu
          x={at.x}
          y={at.y}
          entries={entries}
          label={t('board.actions.tools')}
          testId="board-tools-menu"
          itemPrefix="board-"
          onClose={() => {
            setAt(null);
          }}
        />
      )}
    </>
  );
}

export function BoardActions({
  editor,
  commands,
  hasSelection,
  units,
}: {
  readonly editor: BoardEditor;
  readonly commands: BoardCommands;
  readonly hasSelection: boolean;
  readonly units: Units;
}): ReactNode {
  const { t } = useAppState();
  const drc = useSyncExternalStore(drcState.subscribe, drcState.get);
  const netsOpen = useSyncExternalStore(netInspector.subscribe, netInspector.get);
  const probing = useSyncExternalStore(crossProbing.subscribe, crossProbing.get);
  const corners = useSyncExternalStore(routingCorners.subscribe, routingCorners.get);
  const tool = useSyncExternalStore(editor.subscribe, () => editor.snapshot().tool);
  const [arrange, setArrange] = useState(false);
  // The options of the router only while a routing tool is active.
  const routing = ROUTING_TOOLS.has(tool);
  return (
    <>
      <span className="viewer-tool__separator" />
      <DimensionSelect editor={editor} />
      <LayerSelect editor={editor} />
      {routing && (
        <span className="board-routing" role="group" aria-label={t('board.actions.routing')}>
          <Button
            icon="corner90"
            label={t('board.actions.corners')}
            tip={t('board.actions.cornersTip')}
            pressed={corners === '90'}
            testId="board-corners"
            onClick={() => {
              setRoutingCorners(corners === '90' ? '45' : '90');
              editor.refreshRoute();
            }}
          />
          <ArcControls editor={editor} units={units} />
          <RouteModeSelect editor={editor} />
          <ViaSelect />
        </span>
      )}
      <Button
        icon="rotate"
        label={t('board.actions.rotate')}
        tip={`${t('board.actions.rotate')} (R)`}
        disabled={!hasSelection}
        testId="board-rotate"
        onClick={() => {
          editor.rotateSelection();
        }}
      />
      <Button
        icon="flip"
        label={t('board.actions.flip')}
        tip={`${t('board.actions.flip')} (Shift+F)`}
        disabled={!hasSelection}
        testId="board-flip-side"
        onClick={() => {
          editor.flipSelection();
        }}
      />
      <Button
        icon="lock"
        label={t('board.actions.lock')}
        tip={`${t('board.actions.lock')} (L / Shift+L)`}
        disabled={!hasSelection}
        testId="board-lock"
        onClick={() => {
          editor.lockSelection(true);
        }}
      />
      <span className="board-arrange-anchor">
        <Button
          icon="alignLeft"
          label={t('board.actions.arrange')}
          tip={t('board.actions.arrange')}
          disabled={!hasSelection}
          pressed={arrange}
          testId="board-arrange"
          onClick={() => {
            setArrange(!arrange);
          }}
        />
        {arrange && (
          <ArrangeMenu
            editor={editor}
            onClose={() => {
              setArrange(false);
            }}
          />
        )}
      </span>
      <Button
        icon="trash"
        label={t('board.actions.delete')}
        tip={`${t('board.actions.delete')} (Del)`}
        disabled={!hasSelection}
        testId="board-delete"
        onClick={() => {
          editor.deleteSelection();
        }}
      />
      <span className="viewer-tool__separator" />
      <Button
        icon="sync"
        label={t('board.actions.update')}
        tip={t('board.actions.update')}
        testId="board-update"
        onClick={commands.update}
      />
      <Button
        icon="fill"
        label={t('board.actions.fill')}
        tip={`${t('board.actions.fill')} (Shift+B)`}
        testId="board-fill"
        onClick={commands.fillZones}
      />
      <Button
        icon="erc"
        label={t('board.actions.drc')}
        tip={t('board.actions.drc')}
        pressed={drc.open}
        testId="board-drc"
        onClick={commands.drc}
      />
      <Button
        icon="table"
        label={t('board.nets.open')}
        tip={t('board.nets.openTip')}
        pressed={netsOpen}
        testId="board-nets"
        onClick={() => {
          netInspector.set(!netInspector.get());
        }}
      />
      <Button
        icon="ratsnest"
        label={t('board.actions.ratsnest')}
        tip={t('board.actions.ratsnest')}
        pressed={drc.ratsnest}
        testId="board-ratsnest"
        onClick={() => {
          drcState.set({ ...drcState.get(), ratsnest: !drc.ratsnest });
        }}
      />
      <Button
        icon="schematic"
        label={t('board.actions.crossProbe')}
        tip={t('board.actions.crossProbe')}
        pressed={probing}
        testId="board-cross-probe"
        onClick={() => {
          crossProbing.set(!probing);
        }}
      />
      <Button
        icon="rules"
        label={t('board.actions.rules')}
        tip={t('board.actions.rules')}
        testId="board-rules"
        onClick={commands.rules}
      />
      <Button
        icon="track"
        label={t('board.actions.autorouter')}
        tip={t('board.actions.autorouterTip')}
        testId="board-autorouter"
        onClick={commands.autorouter}
      />
      <ToolsMenu commands={commands} />
    </>
  );
}
