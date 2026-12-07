import type { EngineErrorCode } from '@shared/engine';
import type { MessageKey, Translate } from '@shared/i18n';

import { VALIDATION_CODES } from '@shared/project';

import { EngineError } from '../engine-client';

/** Translation keys of the engine's transaction labels. */
const HISTORY_LABELS: Readonly<Record<string, MessageKey>> = {
  'add-document': 'history.addDocument',
  'add-sheet': 'history.addSheet',
  'remove-document': 'history.removeDocument',
  'rename-document': 'history.renameDocument',
  'set-document-properties': 'history.setDocumentProperties',
  'set-project-properties': 'history.setProjectProperties',
  apply: 'history.apply',
  recover: 'history.recover',
  'import-netlist': 'history.importNetlist',
  'import-library': 'history.importLibrary',
  'import-download': 'history.importDownload',
  'add-from-library': 'history.addFromLibrary',
  'place-symbol': 'history.placeSymbol',
  'draw-wire': 'history.drawWire',
  'add-label': 'history.addLabel',
  'add-power-port': 'history.addPowerPort',
  'add-no-connect': 'history.addNoConnect',
  'add-junction': 'history.addJunction',
  'add-text': 'history.addText',
  move: 'history.move',
  'add-image': 'history.addImage',
  'add-qr-code': 'history.addQrCode',
  'add-dimension': 'history.addDimension',
  'add-room': 'history.addRoom',
  'place-in-room': 'history.placeInRoom',
  'rooms-from-sheets': 'history.roomsFromSheets',
  'place-block': 'history.placeBlock',
  group: 'history.group',
  ungroup: 'history.ungroup',
  drag: 'history.drag',
  rotate: 'history.rotate',
  mirror: 'history.mirror',
  delete: 'history.delete',
  paste: 'history.paste',
  annotate: 'history.annotate',
  replace: 'history.replace',
  'sync-sheet-pins': 'history.syncSheetPins',
  'snap-to-grid': 'history.snapToGrid',
  'edit-properties': 'history.editProperties',
  'erc-settings': 'history.ercSettings',
  'create-library-item': 'history.createLibraryItem',
  'delete-library-item': 'history.deleteLibraryItem',
  'rename-library-item': 'history.renameLibraryItem',
  'edit-library-item': 'history.editLibraryItem',
  'edit-symbol': 'history.editSymbol',
  'edit-footprint': 'history.editFootprint',
  'connect-pins': 'history.connectPins',
  'edit-part': 'history.editPart',
  'edit-parts': 'history.editParts',
  'add-footprint': 'history.addFootprint',
  'update-board': 'history.updateBoard',
  'update-schematic': 'history.updateSchematic',
  'place-footprint': 'history.placeFootprint',
  'place-footprints': 'history.placeFootprints',
  route: 'history.route',
  'auto-route': 'history.autoRoute',
  'fill-zones': 'history.fillZones',
  'add-zone': 'history.addZone',
  'add-keepout': 'history.addKeepout',
  'add-flex': 'history.addFlex',
  'edit-zone': 'history.editZone',
  'unfill-zones': 'history.unfillZones',
  'tune-length': 'history.tuneLength',
  'match-lengths': 'history.matchLengths',
  teardrops: 'history.teardrops',
  'remove-teardrops': 'history.removeTeardrops',
  'widen-tracks': 'history.widenTracks',
  'place-designators': 'history.placeDesignators',
  'round-corners': 'history.roundCorners',
  fanout: 'history.fanout',
  'sharpen-corners': 'history.sharpenCorners',
  'stitch-vias': 'history.stitchVias',
  'remove-stitching': 'history.removeStitching',
  'copy-channel': 'history.copyChannel',
  'generate-part': 'history.generatePart',
  'add-mechanical': 'history.addMechanical',
  'edit-mechanical': 'history.editMechanical',
  'remove-mechanical': 'history.removeMechanical',
  'make-enclosure': 'history.makeEnclosure',
  'outline-from-enclosure': 'history.outlineFromEnclosure',
  'areas-from-enclosure': 'history.areasFromEnclosure',
  'system-boards': 'history.systemBoards',
  'system-links': 'history.systemLinks',
  'system-cables': 'history.systemCables',
  'edit-system': 'history.editSystem',
  'rename-signal': 'history.renameSignal',
};

/** A readable name for an undo/redo step (scripts may use their own labels). */
export function historyLabel(t: Translate, label: string): string {
  const key = HISTORY_LABELS[label];
  return key === undefined ? label : t(key);
}

/** A user-facing message for a failed engine call. */
export function errorMessage(t: Translate, error: unknown): string {
  if (!(error instanceof EngineError)) {
    return t('errors.generic', { message: error instanceof Error ? error.message : String(error) });
  }
  const message = error.message;
  const code: EngineErrorCode = error.code;
  switch (code) {
    case 'disconnected':
    case 'timeout':
    case 'hostError':
      return t('errors.engine');
    case 'noProject':
      return t('errors.noProject');
    case 'projectOpen':
      return t('errors.projectOpen');
    case 'unsavedChanges':
      return t('errors.unsavedChanges');
    case 'recoveryPending':
      return t('errors.recoveryPending');
    case 'conflict':
      return t('errors.conflict', { message });
    case 'notFound':
      return t('errors.notFound', { message });
    case 'alreadyExists':
      return t('errors.alreadyExists');
    case 'ioError':
      return t('errors.ioError', { message });
    case 'formatError':
      return t('errors.formatError', { message });
    case 'newerFormat':
      return t('errors.newerFormat');
    case 'changedOnDisk':
      return t('errors.changedOnDisk', { files: message.replace(/^[^:]*:\s*/u, '') });
    case 'invalidParams':
      return t('errors.invalidParams', { message });
    case 'internal':
    case 'invalidRequest':
    case 'methodNotFound':
      return t('errors.generic', { message });
  }
}

/** A translated validation message (falls back to the engine's English text). */
export function issueMessage(
  t: Translate,
  issue: {
    readonly code: string;
    readonly message: string;
    readonly params?: Readonly<Record<string, string>>;
  },
): string {
  if (!VALIDATION_CODES.has(issue.code)) {
    return issue.message;
  }
  return t(`validation.codes.${issue.code}` as MessageKey, issue.params ?? {});
}
