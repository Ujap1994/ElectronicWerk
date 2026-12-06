/**
 * The context menu of the drawing (a right click without moving, the menu
 * key or Shift+F10): what can be done with the selection or at the
 * pointer, with the keys that do the same.
 */
import { useEffect, useState, type ReactNode } from 'react';

import type { BoardEditor } from '../board/editor';
import type { BoardCommands } from '../board/stores';
import type { SchematicEditor } from '../schematic/editor';
import type { EditorCommands } from '../schematic/EditorToolbar';
import { shortcutLabel } from '../shortcuts';
import { useAppState } from '../state';
import type { ContextRequest, ViewerController } from '../viewer/controller';
import { ContextMenu, SEPARATOR, tidy, type MenuEntry } from './ContextMenu';

/** A key press for the editors (they finish or cancel what is in progress). */
function press(key: string): KeyboardEvent {
  return new KeyboardEvent('keydown', { key });
}

export function CanvasMenu({
  controller,
  sheet,
  sheetCommands,
  board,
  boardCommands,
  canvas,
  onShortcuts,
  onMessage,
}: {
  readonly controller: ViewerController;
  readonly sheet: SchematicEditor | null;
  readonly sheetCommands: EditorCommands;
  readonly board: BoardEditor | null;
  readonly boardCommands: BoardCommands;
  readonly canvas: () => HTMLCanvasElement | null;
  readonly onShortcuts: () => void;
  /** Says something in a message (nothing to swap). */
  readonly onMessage: (text: string) => void;
}): ReactNode {
  const { t, appInfo } = useAppState();
  const mac = appInfo.platform === 'darwin';
  const mod = mac ? '⌘' : 'Ctrl+';
  // What was selected when the menu opened: a scene that arrives while it
  // is open must not change its entries.
  const [opened, setOpened] = useState<{
    readonly request: ContextRequest;
    readonly selected: boolean;
  } | null>(null);

  // A second menu (the gate pairs to choose from).
  const [choice, setChoice] = useState<{
    readonly x: number;
    readonly y: number;
    readonly entries: readonly MenuEntry[];
  } | null>(null);
  const editable = sheet !== null || board !== null;
  useEffect(
    () =>
      editable
        ? controller.onContextMenu((request) => {
            setOpened({ request, selected: controller.selectedIds().length > 0 });
          })
        : undefined,
    [controller, editable],
  );

  if (choice !== null) {
    return (
      <ContextMenu
        x={choice.x}
        y={choice.y}
        entries={choice.entries}
        label={t('board.swap.gates')}
        testId="gate-menu"
        onClose={() => {
          setChoice(null);
          canvas()?.focus();
        }}
      />
    );
  }
  if (opened === null || (sheet === null && board === null)) {
    return null;
  }
  const { request, selected } = opened;
  const close = (): void => {
    setOpened(null);
    canvas()?.focus();
  };
  const key = (id: string): string => shortcutLabel(id, mac);
  const point = request.point;
  const view: MenuEntry[] = [
    {
      id: 'fit-all',
      label: t('viewer.menu.fitAll'),
      icon: 'fit',
      shortcut: 'Home',
      run: () => {
        controller.fitAll();
      },
    },
  ];
  if (selected) {
    view.push({
      id: 'fit-selection',
      label: t('viewer.menu.fitSelection'),
      icon: 'focus',
      shortcut: 'F',
      run: () => {
        controller.fitSelection();
      },
    });
  }

  view.push({
    id: 'shortcuts',
    label: t('shortcuts.help.open'),
    icon: 'info',
    shortcut: '?',
    run: onShortcuts,
  });

  let entries: MenuEntry[];
  if (sheet !== null) {
    const state = sheet.snapshot();
    const busy =
      state.tool !== 'select' ||
      state.wire.length > 0 ||
      state.ghost !== null ||
      state.move !== null ||
      state.sheetCorner !== null;
    if (busy) {
      entries = tidy([
        state.wire.length > 0 && {
          id: 'finish',
          label: t('viewer.menu.finish'),
          icon: 'check',
          shortcut: 'Enter',
          run: () => {
            sheet.keyDown(press('Enter'));
          },
        },
        {
          id: 'cancel',
          label: t('viewer.menu.cancel'),
          icon: 'close',
          shortcut: 'Esc',
          run: () => {
            sheet.keyDown(press('Escape'));
          },
        },
        {
          id: 'select-tool',
          label: t('viewer.menu.selectTool'),
          icon: 'pointer',
          run: () => {
            sheet.cancel();
            sheet.setTool('select');
          },
        },
      ]);
    } else if (selected) {
      entries = tidy([
        {
          id: 'rotate',
          label: t('schematic.actions.rotate'),
          icon: 'rotate',
          shortcut: key('schematic.rotate'),
          run: () => {
            sheet.rotateSelection();
          },
        },
        {
          id: 'mirror-h',
          label: t('schematic.actions.mirrorHorizontal'),
          icon: 'mirrorH',
          shortcut: key('schematic.mirrorY'),
          run: () => {
            sheet.mirrorSelection('horizontal');
          },
        },
        {
          id: 'mirror-v',
          label: t('schematic.actions.mirrorVertical'),
          icon: 'mirrorV',
          shortcut: key('schematic.mirrorX'),
          run: () => {
            sheet.mirrorSelection('vertical');
          },
        },
        SEPARATOR,
        request.hit !== null && {
          id: 'highlight-net',
          label: t('viewer.menu.highlightNet'),
          icon: 'highlight',
          shortcut: key('schematic.highlightAt'),
          run: () => {
            sheet.highlightAt(point);
          },
        },
        request.hit !== null && {
          id: 'net-places',
          label: t('viewer.menu.netPlaces'),
          icon: 'search',
          run: () => {
            sheet.navigateAt(point);
          },
        },
        {
          id: 'blocks',
          label: t('schematic.actions.blocks'),
          icon: 'block',
          run: sheetCommands.blocks,
        },
        SEPARATOR,
        {
          id: 'cut',
          label: t('schematic.actions.cut'),
          icon: 'cut',
          shortcut: `${mod}X`,
          run: () => {
            void sheet.cutSelection();
          },
        },
        {
          id: 'copy',
          label: t('schematic.actions.copy'),
          icon: 'copy',
          shortcut: `${mod}C`,
          run: () => {
            void sheet.copySelection();
          },
        },
        {
          id: 'duplicate',
          label: t('schematic.actions.duplicate'),
          icon: 'duplicate',
          shortcut: `${mod}D`,
          run: () => {
            void sheet.duplicateSelection();
          },
        },
        {
          id: 'delete',
          label: t('schematic.actions.delete'),
          icon: 'trash',
          shortcut: 'Del',
          danger: true,
          run: () => {
            sheet.deleteSelection();
          },
        },
        SEPARATOR,
        ...view,
      ]);
    } else {
      entries = tidy([
        {
          id: 'paste',
          label: t('schematic.actions.paste'),
          icon: 'paste',
          shortcut: `${mod}V`,
          disabled: !sheet.canPaste,
          run: () => {
            sheet.paste(sheet.snapPoint(point));
          },
        },
        SEPARATOR,
        {
          id: 'symbol',
          label: t('schematic.tools.symbol'),
          icon: 'chip',
          shortcut: key('schematic.symbol'),
          run: sheetCommands.chooseSymbol,
        },
        {
          id: 'wire',
          label: t('schematic.tools.wire'),
          icon: 'wire',
          shortcut: key('schematic.wire'),
          run: () => {
            sheet.setTool('wire');
          },
        },
        {
          id: 'power',
          label: t('schematic.tools.power'),
          icon: 'ground',
          shortcut: key('schematic.power'),
          run: () => {
            sheet.setTool('power');
          },
        },
        {
          id: 'label',
          label: t('schematic.tools.label'),
          icon: 'label',
          shortcut: key('schematic.label'),
          run: () => {
            sheet.setTool('label');
          },
        },
        SEPARATOR,
        {
          id: 'find',
          label: t('schematic.actions.find'),
          icon: 'search',
          shortcut: `${mod}F`,
          run: sheetCommands.find,
        },
        {
          id: 'erc',
          label: t('schematic.actions.erc'),
          icon: 'erc',
          run: sheetCommands.erc,
        },
        SEPARATOR,
        ...view,
      ]);
    }
  } else if (board !== null) {
    const state = board.snapshot();
    const busy =
      state.tool !== 'select' ||
      state.route !== null ||
      state.bus !== null ||
      state.polygon.length > 0 ||
      state.move !== null;
    const scene = controller.currentScene;
    const net = request.hit === null || scene === null ? null : scene.netOf(request.hit);
    const selection = controller.snapshot().selection;
    const parts = selection.some((entry) => entry.type === 'footprint' && entry.child === null);
    const pads = selection.filter((entry) => entry.type === 'pad' && entry.child !== null);
    // One part (or a pad of it): its gates may swap.
    const owners = new Set(selection.map((entry) => entry.id));
    const single =
      owners.size === 1 &&
      selection.some((entry) => entry.type === 'footprint' || entry.type === 'pad')
        ? ([...owners][0] ?? null)
        : null;
    if (busy) {
      const drawing = state.route !== null || state.bus !== null || state.polygon.length > 0;
      entries = tidy([
        drawing && {
          id: 'finish',
          label: t('viewer.menu.finish'),
          icon: 'check',
          shortcut: 'Enter',
          run: () => {
            board.keyDown(press('Enter'));
          },
        },
        {
          id: 'cancel',
          label: t('viewer.menu.cancel'),
          icon: 'close',
          shortcut: 'Esc',
          run: () => {
            board.keyDown(press('Escape'));
          },
        },
        {
          id: 'select-tool',
          label: t('viewer.menu.selectTool'),
          icon: 'pointer',
          run: () => {
            board.cancel();
            board.setTool('select');
          },
        },
      ]);
    } else if (selected) {
      entries = tidy([
        {
          id: 'rotate',
          label: t('board.actions.rotate'),
          icon: 'rotate',
          shortcut: key('board.rotate'),
          run: () => {
            board.rotateSelection();
          },
        },
        {
          id: 'flip',
          label: t('board.actions.flip'),
          icon: 'flip',
          shortcut: key('board.flip'),
          run: () => {
            board.flipSelection();
          },
        },
        {
          id: 'lock',
          label: t('board.actions.lockOnly'),
          icon: 'lock',
          shortcut: key('board.lock'),
          run: () => {
            board.lockSelection(true);
          },
        },
        {
          id: 'unlock',
          label: t('board.actions.unlock'),
          shortcut: key('board.unlock'),
          run: () => {
            board.lockSelection(false);
          },
        },
        SEPARATOR,
        net !== null &&
          net !== '' && {
            id: 'highlight-net',
            label: t('viewer.menu.highlightNet'),
            icon: 'highlight',
            shortcut: key('board.highlightAt'),
            run: () => {
              board.showNet(net);
            },
          },
        pads.length === 2 &&
          pads[1] !== undefined &&
          pads[0]?.id === pads[1].id && {
            id: 'swap-pins',
            label: t('board.swap.pins'),
            icon: 'sync',
            run: () => {
              board.swapPins(pads[0]?.id ?? '', [
                pads[0]?.child?.index ?? 0,
                pads[1]?.child?.index ?? 0,
              ]);
            },
          },
        single !== null && {
          id: 'swap-gates',
          label: t('board.swap.gates'),
          icon: 'sync',
          run: () => {
            void board.gates(single).then((pairs) => {
              if (pairs.length === 0) {
                onMessage(t('board.swap.noGates'));
              } else if (pairs.length === 1 && pairs[0] !== undefined) {
                board.swapGates(single, pairs[0].units);
              } else {
                setChoice({
                  x: request.clientX,
                  y: request.clientY,
                  entries: pairs.map((pair) => ({
                    id: `gate-${pair.names.join('-')}`,
                    label: t('board.swap.pair', { a: pair.names[0], b: pair.names[1] }),
                    run: () => {
                      board.swapGates(single, pair.units);
                    },
                  })),
                });
              }
            });
          },
        },
        parts && {
          id: 'arrange',
          label: t('board.actions.arrangeSelected'),
          icon: 'distribute',
          run: boardCommands.arrangeParts,
        },
        {
          id: 'group',
          label: t('board.groups.group'),
          icon: 'block',
          shortcut: key('board.group'),
          run: () => {
            board.editSelection('group');
          },
        },
        SEPARATOR,
        {
          id: 'cut',
          label: t('schematic.actions.cut'),
          icon: 'cut',
          shortcut: `${mod}X`,
          run: () => {
            void board.cutSelection();
          },
        },
        {
          id: 'copy',
          label: t('schematic.actions.copy'),
          icon: 'copy',
          shortcut: `${mod}C`,
          run: () => {
            void board.copySelection();
          },
        },
        {
          id: 'duplicate',
          label: t('schematic.actions.duplicate'),
          icon: 'duplicate',
          shortcut: `${mod}D`,
          run: () => {
            void board.duplicateSelection();
          },
        },
        {
          id: 'delete',
          label: t('board.actions.delete'),
          icon: 'trash',
          shortcut: 'Del',
          danger: true,
          run: () => {
            board.deleteSelection();
          },
        },
        SEPARATOR,
        ...view,
      ]);
    } else {
      entries = tidy([
        {
          id: 'paste',
          label: t('schematic.actions.paste'),
          icon: 'paste',
          shortcut: `${mod}V`,
          disabled: !board.canPaste,
          run: () => {
            board.paste(board.snapPoint(point));
          },
        },
        SEPARATOR,
        {
          id: 'update',
          label: t('board.actions.update'),
          icon: 'sync',
          run: boardCommands.update,
        },
        {
          id: 'arrange',
          label: t('board.actions.arrangeParts'),
          icon: 'distribute',
          run: boardCommands.arrangeParts,
        },
        {
          id: 'footprint',
          label: t('board.tools.footprint'),
          icon: 'chip',
          shortcut: key('board.footprint'),
          run: boardCommands.placeFootprint,
        },
        SEPARATOR,
        {
          id: 'route',
          label: t('board.tools.route'),
          icon: 'track',
          shortcut: key('board.route'),
          run: () => {
            board.setTool('route');
          },
        },
        {
          id: 'zone',
          label: t('board.tools.zone'),
          icon: 'zone',
          shortcut: key('board.zone'),
          run: () => {
            board.setTool('zone');
          },
        },
        {
          id: 'fill',
          label: t('board.actions.fill'),
          icon: 'fill',
          shortcut: key('board.fillZones'),
          run: boardCommands.fillZones,
        },
        {
          id: 'autorouter',
          label: t('board.actions.autorouter'),
          icon: 'track',
          run: boardCommands.autorouter,
        },
        {
          id: 'drc',
          label: t('board.actions.drc'),
          icon: 'erc',
          run: boardCommands.drc,
        },
        SEPARATOR,
        {
          id: 'setup',
          label: t('board.actions.setup'),
          icon: 'setup',
          run: boardCommands.setup,
        },
        ...view,
      ]);
    }
  } else {
    entries = view;
  }

  return (
    <ContextMenu
      x={request.clientX}
      y={request.clientY}
      entries={entries}
      label={t('viewer.menu.label')}
      testId="canvas-menu"
      onClose={close}
    />
  );
}
