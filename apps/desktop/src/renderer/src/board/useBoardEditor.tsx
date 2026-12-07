/**
 * Puts the layout editor into the document view of a board: the editor
 * itself, its commands (also for the command palette), the dialogs, the
 * online DRC and cross-probing with the schematic.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from 'react';

import type { DocumentSummary, Units } from '@shared/project';

import { useProject } from '../project/ProjectProvider';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';
import type { ViewerController } from '../viewer/controller';
import {
  FootprintChooser,
  DxfDialog,
  SyncDialog,
  ZoneDialog,
  newZone,
  type ZoneJson,
  type ZoneKind,
} from './dialogs';
import { AutorouterDialog } from './AutorouterDialog';
import { BoardGuide } from './BoardGuide';
import { FanoutDialog } from './FanoutDialog';
import { GerberReferenceDialog } from './GerberReferenceDialog';
import { LengthsDialog } from './LengthsDialog';
import { PowerDialog } from './PowerDialog';
import { ChannelsDialog } from './ChannelsDialog';
import { PictureDialog, type PictureTab } from './PictureDialog';
import { RoundCornersDialog } from './RoundCornersDialog';
import { StitchDialog } from './StitchDialog';
import { TeardropDialog } from './TeardropDialog';
import { runDrc, useDrcUpdates } from './DrcPanel';
import { BoardEditor, type Point } from './editor';
import { RulesDialog } from './RulesDialog';
import { SetupDialog } from './SetupDialog';
import {
  activeBoard,
  crossProbing,
  crossSelection,
  drcState,
  type BoardCommands,
  type DrcFinding,
} from './stores';

type Dialog =
  | { kind: 'chooser' }
  | { kind: 'zone'; zone: ZoneJson; isNew: boolean }
  | { kind: 'sync' }
  | { kind: 'setup' }
  | { kind: 'rules'; tab?: 'checks' }
  | { kind: 'dxf' }
  | { kind: 'autorouter'; nets: string[] }
  | { kind: 'gerberReference' }
  | { kind: 'lengths'; track: string | null }
  | { kind: 'power' }
  | { kind: 'teardrops' }
  | { kind: 'roundCorners'; tracks: string[] }
  | { kind: 'fanout'; footprints: string[] }
  | { kind: 'channels' }
  | { kind: 'stitch'; zone: string | null; tracks: string[] }
  | { kind: 'picture'; tab: PictureTab; center: [number, number] }
  | null;

/** Boards whose guide was closed in this session. */
const guideDismissed = new Set<string>();

export interface BoardUi {
  readonly editor: BoardEditor | null;
  readonly commands: BoardCommands;
  /** The guide of a first board (shown on an empty board until closed). */
  readonly guide: ReactNode;
  readonly dialogs: ReactNode;
  /** Shows a DRC finding: zooms to it and selects its objects. */
  readonly showFinding: (finding: DrcFinding) => void;
  /** Opens the rules dialog on the DRC checks. */
  readonly openRules: () => void;
}

/** The ids of the selected objects of a type. */
function selectedOfType(controller: ViewerController, type: string): string[] {
  return controller
    .snapshot()
    .selection.filter((s) => s.type === type)
    .map((s) => s.id);
}

/** The layout editor of a board (`enabled` false for sheets). */
export function useBoardEditor({
  controller,
  document,
  enabled,
  units,
  canvasRef,
}: {
  readonly controller: ViewerController;
  readonly document: DocumentSummary;
  readonly enabled: boolean;
  readonly units: Units;
  readonly canvasRef: RefObject<HTMLCanvasElement | null>;
}): BoardUi {
  const { t, engine } = useAppState();
  const { notify } = useProject();
  const doc = document.id;
  const [dialog, setDialog] = useState<Dialog>(null);
  const [guide, setGuide] = useState(
    enabled && (document.stats.footprints ?? 0) === 0 && !guideDismissed.has(doc),
  );

  const editor = useMemo(
    () =>
      enabled
        ? new BoardEditor(controller, {
            doc,
            call: (method, params) => engine.call(method, params),
            error: (error) => {
              notify(errorMessage(t, error), 'error');
            },
            chooseFootprint: () => {
              setDialog({ kind: 'chooser' });
            },
            newZone: (outline: readonly Point[], kind: ZoneKind, layer: string) => {
              setDialog({
                kind: 'zone',
                zone: newZone(outline, kind, layer),
                isNew: true,
              });
            },
            editZone: (id: string) => {
              engine
                .call<{ zones?: ZoneJson[] }>('document.get', { doc })
                .then((board) => {
                  const zone = board.zones?.find((z) => z.id === id);
                  if (zone !== undefined) {
                    setDialog({ kind: 'zone', zone, isNew: false });
                  }
                })
                .catch((error: unknown) => {
                  notify(errorMessage(t, error), 'error');
                });
            },
            edited: () => undefined,
          })
        : null,
    [enabled, controller, doc, engine, notify, t],
  );

  // The online DRC (and with it the ratsnest) of the shown board.
  useDrcUpdates(enabled ? doc : null);

  // Copper layers of each new scene.
  useEffect(() => {
    if (editor === null) {
      return undefined;
    }
    const apply = (): void => {
      const layers = controller
        .snapshot()
        .layers.filter((layer) => layer.group === 'copper')
        .map((layer) => layer.key);
      editor.setLayers(layers);
    };
    apply();
    return controller.subscribe(apply);
  }, [controller, editor]);

  // Cross-probing: board selection → schematic, and back.
  const applyingRef = useRef(false);
  useEffect(() => {
    if (editor === null) {
      return undefined;
    }
    let last = '';
    const offController = controller.subscribe(() => {
      if (applyingRef.current) {
        return;
      }
      const footprints = selectedOfType(controller, 'footprint');
      const key = footprints.join(',');
      if (key === last) {
        return;
      }
      last = key;
      // The 3D view always follows; the schematic only with cross-probing.
      crossSelection.set({ source: 'board', footprints, symbols: [] });
      if (footprints.length === 0 || !crossProbing.get()) {
        return;
      }
      engine
        .call<{ symbols: { doc: string; id: string }[] }>('pcb.crossProbe', { doc, footprints })
        .then((reply) => {
          if (crossSelection.get()?.footprints.join(',') === key) {
            crossSelection.set({ source: 'board', footprints, symbols: reply.symbols });
          }
        })
        .catch(() => undefined);
    });
    const apply = (): void => {
      const selection = crossSelection.get();
      if (
        selection === null ||
        selection.source === 'board' ||
        (selection.source === 'schematic' && !crossProbing.get())
      ) {
        return;
      }
      applyingRef.current = true;
      if (controller.currentScene === null) {
        controller.selectAfterReload(selection.footprints);
      } else {
        controller.selectIds(selection.footprints);
      }
      last = selection.footprints.join(',');
      applyingRef.current = false;
    };
    apply();
    const offStore = crossSelection.subscribe(apply);
    return () => {
      offController();
      offStore();
    };
  }, [controller, editor, engine, doc]);

  const commands: BoardCommands = useMemo(
    () => ({
      drc: () => {
        const state = drcState.get();
        drcState.set({ ...state, open: !state.open || state.doc !== doc });
        void runDrc((method, params) => engine.call(method, params), doc);
      },
      fillZones: () => {
        editor?.fillZones(true);
      },
      update: () => {
        setDialog({ kind: 'sync' });
      },
      setup: () => {
        setDialog({ kind: 'setup' });
      },
      rules: () => {
        setDialog({ kind: 'rules' });
      },
      importDxf: () => {
        setDialog({ kind: 'dxf' });
      },
      autorouter: () => {
        const nets = controller
          .snapshot()
          .selection.map((s) => s.net)
          .filter((net): net is string => net !== null && net !== '');
        setDialog({ kind: 'autorouter', nets: [...new Set(nets)] });
      },
      gerberReference: () => {
        setDialog({ kind: 'gerberReference' });
      },
      placeFootprint: () => {
        setDialog({ kind: 'chooser' });
      },
      channels: () => {
        setDialog({ kind: 'channels' });
      },
      stitch: () => {
        const zones = selectedOfType(controller, 'zone');
        setDialog({
          kind: 'stitch',
          zone: zones.length === 1 ? (zones[0] ?? null) : null,
          tracks: selectedOfType(controller, 'track'),
        });
      },
      teardrops: () => {
        setDialog({ kind: 'teardrops' });
      },
      placeDesignators: () => {
        // The selected parts, else every part with a hidden designator.
        engine
          .call<{ placed: number; noRoom: string[] }>('pcb.placeDesignators', {
            doc,
            footprints: selectedOfType(controller, 'footprint'),
          })
          .then(
            (reply) => {
              notify(
                reply.placed === 0 && reply.noRoom.length === 0
                  ? t('board.designators.none')
                  : reply.noRoom.length === 0
                    ? t('board.designators.done', { count: reply.placed })
                    : t('board.designators.noRoom', {
                        count: reply.placed,
                        parts: reply.noRoom.join(', '),
                      }),
                'info',
              );
            },
            (error: unknown) => {
              notify(errorMessage(t, error), 'error');
            },
          );
      },
      guide: () => {
        guideDismissed.delete(doc);
        setGuide((shown) => !shown);
      },
      arrangeParts: () => {
        const ids = selectedOfType(controller, 'footprint');
        engine
          .call<{ placed: string[]; noRoom: string[] }>('design.arrange', {
            board: doc,
            ...(ids.length > 0 ? { ids } : {}),
          })
          .then(
            (reply) => {
              notify(
                reply.placed.length === 0 && reply.noRoom.length === 0
                  ? t('board.arrangeParts.none')
                  : reply.noRoom.length === 0
                    ? t('board.arrangeParts.done', { count: reply.placed.length })
                    : t('board.arrangeParts.noRoom', {
                        count: reply.placed.length,
                        parts: reply.noRoom.join(', '),
                      }),
                reply.noRoom.length === 0 ? 'info' : 'error',
              );
            },
            (error: unknown) => {
              notify(errorMessage(t, error), 'error');
            },
          );
      },
      widenTracks: () => {
        // The nets of the selected tracks, else every net.
        const nets = controller
          .snapshot()
          .selection.filter((s) => s.type === 'track')
          .map((s) => s.net)
          .filter((net): net is string => net !== null && net !== '');
        engine
          .call<{ tracks: number; length: number }>('pcb.widenTracks', {
            doc,
            nets: [...new Set(nets)],
          })
          .then(
            (reply) => {
              notify(
                reply.tracks === 0
                  ? t('board.widen.none')
                  : t('board.widen.done', {
                      count: reply.tracks,
                      length: (reply.length / 1e9).toFixed(2),
                    }),
                'info',
              );
            },
            (error: unknown) => {
              notify(errorMessage(t, error), 'error');
            },
          );
      },
      fanout: () => {
        // A click on a pad selects the pad: its footprint counts. The
        // engine leaves out what is no footprint.
        const scene = controller.currentScene;
        const parts = controller
          .snapshot()
          .selection.some((s) => s.type === 'footprint' || s.type === 'pad');
        setDialog({
          kind: 'fanout',
          footprints: scene === null || !parts ? [] : controller.selectedIds(),
        });
      },
      roundCorners: () => {
        setDialog({ kind: 'roundCorners', tracks: selectedOfType(controller, 'track') });
      },
      picture: () => {
        setDialog({ kind: 'picture', tab: 'image', center: controller.viewCenter() });
      },
      qrCode: () => {
        setDialog({ kind: 'picture', tab: 'qr', center: controller.viewCenter() });
      },
      roomsFromSheets: () => {
        engine
          .call<{ rooms: { name: string; placed: string[] }[]; select: string[] }>(
            'pcb.roomsFromSheets',
            { doc },
          )
          .then(
            (reply) => {
              controller.selectAfterReload(reply.select);
              notify(t('board.rooms.fromSheetsDone', { count: reply.rooms.length }), 'info');
            },
            (error: unknown) => {
              notify(errorMessage(t, error), 'error');
            },
          );
      },
      lengths: () => {
        const tracks = selectedOfType(controller, 'track');
        setDialog({ kind: 'lengths', track: tracks.length === 1 ? (tracks[0] ?? null) : null });
      },
      power: () => {
        setDialog({ kind: 'power' });
      },
      flex: () => {
        editor?.setTool('flex');
      },
    }),
    [controller, doc, editor, engine, notify, t],
  );

  // The command palette offers the commands of the shown board.
  useEffect(() => {
    if (!enabled) {
      return undefined;
    }
    activeBoard.set(commands);
    return () => {
      activeBoard.set(null);
    };
  }, [enabled, commands]);

  const close = (): void => {
    setDialog(null);
    canvasRef.current?.focus();
  };
  const layers = editor?.snapshot().layers ?? [];
  const dialogs =
    dialog === null || editor === null ? null : dialog.kind === 'chooser' ? (
      <FootprintChooser
        onPick={(name) => {
          setDialog(null);
          editor.placeFootprint(name);
          canvasRef.current?.focus();
        }}
        onClose={close}
      />
    ) : dialog.kind === 'zone' ? (
      <ZoneDialog
        doc={doc}
        zone={dialog.zone}
        layers={layers}
        units={units}
        isNew={dialog.isNew}
        onClose={close}
      />
    ) : dialog.kind === 'sync' ? (
      <SyncDialog
        doc={doc}
        onClose={close}
        onApplied={(select) => {
          // The new parts are shown, not selected: a drag moves one of them.
          if (select.length > 0) {
            controller.clearSelection();
            controller.fitAfterReload();
          }
        }}
      />
    ) : dialog.kind === 'setup' ? (
      <SetupDialog doc={doc} units={units} onClose={close} />
    ) : dialog.kind === 'rules' ? (
      <RulesDialog doc={doc} units={units} initialTab={dialog.tab ?? 'classes'} onClose={close} />
    ) : dialog.kind === 'autorouter' ? (
      <AutorouterDialog
        doc={doc}
        layers={layers}
        nets={dialog.nets}
        onApplied={(select) => {
          if (select.length > 0) {
            controller.selectAfterReload([...select]);
          }
        }}
        onClose={close}
      />
    ) : dialog.kind === 'gerberReference' ? (
      <GerberReferenceDialog doc={doc} onClose={close} />
    ) : dialog.kind === 'channels' ? (
      <ChannelsDialog doc={doc} onClose={close} />
    ) : dialog.kind === 'stitch' ? (
      <StitchDialog
        doc={doc}
        units={units}
        zone={dialog.zone}
        tracks={dialog.tracks}
        onClose={close}
      />
    ) : dialog.kind === 'picture' ? (
      <PictureDialog
        doc={doc}
        units={units}
        center={dialog.center}
        tab={dialog.tab}
        onAdded={(ids) => {
          controller.selectAfterReload(ids);
        }}
        onClose={close}
      />
    ) : dialog.kind === 'teardrops' ? (
      <TeardropDialog doc={doc} units={units} onClose={close} />
    ) : dialog.kind === 'fanout' ? (
      <FanoutDialog
        doc={doc}
        units={units}
        footprints={dialog.footprints}
        onApplied={(select) => {
          if (select.length > 0) {
            controller.selectAfterReload([...select]);
          }
        }}
        onClose={close}
      />
    ) : dialog.kind === 'roundCorners' ? (
      <RoundCornersDialog
        doc={doc}
        units={units}
        tracks={dialog.tracks}
        onApplied={(select) => {
          if (select.length > 0) {
            controller.selectAfterReload([...select]);
          }
        }}
        onClose={close}
      />
    ) : dialog.kind === 'lengths' ? (
      <LengthsDialog doc={doc} units={units} trackId={dialog.track} onClose={close} />
    ) : dialog.kind === 'power' ? (
      <PowerDialog
        doc={doc}
        onShow={(id, at) => {
          close();
          controller.focusOn(at);
          controller.selectIds(id === null ? [] : [id]);
        }}
        onClose={close}
      />
    ) : (
      <DxfDialog doc={doc} units={units} onClose={close} />
    );

  return {
    editor,
    commands,
    dialogs,
    guide:
      enabled && guide ? (
        <BoardGuide
          doc={doc}
          onClose={() => {
            guideDismissed.add(doc);
            setGuide(false);
          }}
        />
      ) : null,
    showFinding: (finding) => {
      controller.focusOn(finding.at);
      controller.selectIds(finding.targets.map((target) => target.id));
      canvasRef.current?.focus();
    },
    openRules: () => {
      setDialog({ kind: 'rules', tab: 'checks' });
    },
  };
}

/**
 * Cross-probing on a schematic sheet: selected symbols select their
 * footprints on the board, and a board selection selects symbols here.
 */
export function useSchematicCrossProbe(
  controller: ViewerController,
  doc: string,
  enabled: boolean,
  boardDoc: string | null,
): void {
  const { engine } = useAppState();
  const applyingRef = useRef(false);
  useEffect(() => {
    if (!enabled) {
      return undefined;
    }
    let last = '';
    const offController = controller.subscribe(() => {
      if (applyingRef.current || !crossProbing.get() || boardDoc === null) {
        return;
      }
      const symbols = selectedOfType(controller, 'symbol');
      const key = symbols.join(',');
      if (key === last) {
        return;
      }
      last = key;
      if (symbols.length === 0) {
        return;
      }
      engine
        .call<{ footprints: string[] }>('pcb.crossProbe', { doc: boardDoc, symbols })
        .then((reply) => {
          crossSelection.set({
            source: 'schematic',
            footprints: reply.footprints,
            symbols: symbols.map((id) => ({ doc, id })),
          });
        })
        .catch(() => undefined);
    });
    const apply = (): void => {
      const selection = crossSelection.get();
      if (selection === null || selection.source === 'schematic' || !crossProbing.get()) {
        return;
      }
      const ids = selection.symbols.filter((s) => s.doc === doc).map((s) => s.id);
      if (ids.length === 0 && selection.footprints.length > 0) {
        // Symbols arrive with a second update.
        return;
      }
      applyingRef.current = true;
      if (controller.currentScene === null) {
        controller.selectAfterReload(ids);
      } else {
        controller.selectIds(ids);
      }
      last = ids.join(',');
      applyingRef.current = false;
    };
    apply();
    const offStore = crossSelection.subscribe(apply);
    return () => {
      offController();
      offStore();
    };
  }, [controller, engine, doc, enabled, boardDoc]);
}
