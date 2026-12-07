import { dialog, type BrowserWindow } from 'electron';

import type { ExportKind, FolderPurpose, ImportKind, ModelFormat } from '@shared/api';
import type { Translate } from '@shared/i18n';

import { testHooksEnabled } from './paths';

/** Answers queued by end-to-end tests instead of showing native dialogs. */
const queued: (string | null)[] = [];

/** Test hook: the next dialog returns `answer` (a path, or `null` for "cancel"). */
export function queueDialogAnswer(answer: string | null): void {
  queued.push(answer);
}

function takeQueued(): { readonly answer: string | null } | null {
  if (!testHooksEnabled() || queued.length === 0) {
    return null;
  }
  return { answer: queued.shift() ?? null };
}

export async function chooseProjectFile(
  window: BrowserWindow | null,
  t: Translate,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.OpenDialogOptions = {
    title: t('dialogs.openProjectTitle'),
    properties: ['openFile'],
    filters: [{ name: t('dialogs.projectFilter'), extensions: ['ewproj'] }],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled ? null : (result.filePaths[0] ?? null);
}

const FOLDER_TITLES = {
  location: 'dialogs.chooseFolderTitle',
  saveAs: 'dialogs.saveAsTitle',
  saveCopy: 'dialogs.saveCopyTitle',
  library: 'dialogs.chooseLibraryTitle',
  exportKicad: 'dialogs.exportKicadTitle',
  plugin: 'dialogs.choosePluginTitle',
} as const satisfies Record<FolderPurpose, Parameters<Translate>[0]>;

export async function chooseFolder(
  window: BrowserWindow | null,
  t: Translate,
  defaultPath: string,
  purpose: FolderPurpose,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.OpenDialogOptions = {
    title: t(FOLDER_TITLES[purpose]),
    defaultPath,
    properties: ['openDirectory', 'createDirectory', 'promptToCreate'],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled ? null : (result.filePaths[0] ?? null);
}

const IMPORT_DIALOGS = {
  kicadProject: {
    title: 'dialogs.importKicadTitle',
    filter: 'dialogs.kicadProjectFilter',
    extensions: ['kicad_pro', 'kicad_sch', 'kicad_pcb'],
  },
  eagleProject: {
    title: 'dialogs.importEagleTitle',
    filter: 'dialogs.eagleProjectFilter',
    extensions: ['sch', 'brd'],
  },
  netlist: {
    title: 'dialogs.importNetlistTitle',
    filter: 'dialogs.netlistFilter',
    extensions: ['net', 'xml', 'csv', 'txt'],
  },
  kicadLibraryFile: {
    title: 'dialogs.importLibraryTitle',
    filter: 'dialogs.kicadLibraryFilter',
    extensions: ['kicad_sym', 'kicad_mod', 'lbr'],
  },
  kicadLibraryFolder: {
    title: 'dialogs.importLibraryFolderTitle',
    filter: null,
    extensions: [],
  },
  dxf: {
    title: 'dialogs.importDxfTitle',
    filter: 'dialogs.dxfFilter',
    extensions: ['dxf'],
  },
  ses: {
    title: 'dialogs.importSesTitle',
    filter: 'dialogs.sesFilter',
    extensions: ['ses'],
  },
  compareFile: {
    title: 'dialogs.compareTitle',
    filter: 'dialogs.documentFilter',
    extensions: ['ewsch', 'ewpcb'],
  },
} as const;

/** Asks for a file or folder to import. */
export async function chooseImport(
  window: BrowserWindow | null,
  t: Translate,
  kind: ImportKind,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const spec = IMPORT_DIALOGS[kind];
  const options: Electron.OpenDialogOptions =
    spec.filter === null
      ? { title: t(spec.title), properties: ['openDirectory'] }
      : {
          title: t(spec.title),
          properties: ['openFile'],
          filters: [{ name: t(spec.filter), extensions: [...spec.extensions] }],
        };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled ? null : (result.filePaths[0] ?? null);
}

/** Extensions of Gerber and drill files. */
export const GERBER_EXTENSIONS = [
  'gbr',
  'ger',
  'gtl',
  'gbl',
  'gts',
  'gbs',
  'gto',
  'gbo',
  'gtp',
  'gbp',
  'gta',
  'gba',
  'gm1',
  'gko',
  'gml',
  'g1',
  'g2',
  'g3',
  'g4',
  'g5',
  'g6',
  'drl',
  'xln',
  'exc',
  'txt',
] as const;

/** Asks for Gerber and drill files (several at once). */
export async function chooseGerbers(
  window: BrowserWindow | null,
  t: Translate,
  forImport = false,
): Promise<readonly string[] | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer === null ? null : stub.answer.split('\n').filter((p) => p !== '');
  }
  const options: Electron.OpenDialogOptions = {
    title: forImport ? t('dialogs.gerberImportTitle') : t('dialogs.gerberTitle'),
    properties: ['openFile', 'multiSelections'],
    filters: [
      forImport
        ? {
            name: t('dialogs.gerberImportFilter'),
            extensions: [...GERBER_EXTENSIONS, 'zip', 'ipc', 'd356', 'gm', 'g7', 'g8'],
          }
        : { name: t('dialogs.gerberFilter'), extensions: [...GERBER_EXTENSIONS] },
      { name: t('dialogs.allFiles'), extensions: ['*'] },
    ],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled || result.filePaths.length === 0 ? null : result.filePaths;
}

/** Lets the user pick a part downloaded from an online library. */
export async function chooseDownload(
  window: BrowserWindow | null,
  t: Translate,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.OpenDialogOptions = {
    title: t('dialogs.downloadTitle'),
    properties: ['openFile'],
    filters: [
      {
        name: t('dialogs.downloadFilter'),
        extensions: ['zip', 'kicad_sym', 'kicad_mod', 'step', 'stp'],
      },
    ],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled || result.filePaths.length === 0 ? null : (result.filePaths[0] ?? null);
}

/** Lets the user pick a PDF datasheet for the part generator. */
export async function chooseDatasheet(
  window: BrowserWindow | null,
  t: Translate,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.OpenDialogOptions = {
    title: t('dialogs.datasheetTitle'),
    properties: ['openFile'],
    filters: [{ name: t('dialogs.datasheetFilter'), extensions: ['pdf'] }],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled || result.filePaths.length === 0 ? null : (result.filePaths[0] ?? null);
}

/** Asks for a STEP file (a mechanical body of the 3D assembly). */
export async function chooseStepFile(
  window: BrowserWindow | null,
  t: Translate,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.OpenDialogOptions = {
    title: t('dialogs.stepTitle'),
    properties: ['openFile'],
    filters: [{ name: t('dialogs.stepFilter'), extensions: ['step', 'stp', 'STEP', 'STP'] }],
  };
  const result =
    window === null
      ? await dialog.showOpenDialog(options)
      : await dialog.showOpenDialog(window, options);
  return result.canceled || result.filePaths.length === 0 ? null : (result.filePaths[0] ?? null);
}

export async function chooseArchiveFile(
  window: BrowserWindow | null,
  t: Translate,
  defaultPath: string,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const options: Electron.SaveDialogOptions = {
    title: t('dialogs.archiveTitle'),
    defaultPath,
    filters: [{ name: t('dialogs.archiveFilter'), extensions: ['zip'] }],
  };
  const result =
    window === null
      ? await dialog.showSaveDialog(options)
      : await dialog.showSaveDialog(window, options);
  return result.canceled || result.filePath === '' ? null : result.filePath;
}

const EXPORT_FILTERS = {
  netlist: ['dialogs.exportNetlist', 'net'],
  csv: ['dialogs.exportCsv', 'csv'],
  bom: ['dialogs.exportCsv', 'csv'],
  svg: ['dialogs.exportSvg', 'svg'],
  pdf: ['dialogs.exportPdf', 'pdf'],
  dsn: ['dialogs.exportDsn', 'dsn'],
} as const satisfies Record<ExportKind, readonly [Parameters<Translate>[0], string]>;

const MODEL_FILTERS = {
  step: ['dialogs.exportStep', ['step', 'stp']],
  glb: ['dialogs.exportGlb', ['glb']],
  vrml: ['dialogs.exportVrml', ['wrl']],
} as const satisfies Record<ModelFormat, readonly [Parameters<Translate>[0], readonly string[]]>;

async function askSavePath(
  window: BrowserWindow | null,
  options: Electron.SaveDialogOptions,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const result =
    window === null
      ? await dialog.showSaveDialog(options)
      : await dialog.showSaveDialog(window, options);
  return result.canceled || result.filePath === '' ? null : result.filePath;
}

/** Asks where to save a 3D model; the engine writes it. */
export function chooseModelFile(
  window: BrowserWindow | null,
  t: Translate,
  format: ModelFormat,
  defaultPath: string,
): Promise<string | null> {
  const [filter, extensions] = MODEL_FILTERS[format];
  return askSavePath(window, {
    title: t('dialogs.exportTitle'),
    defaultPath,
    filters: [{ name: t(filter), extensions: [...extensions] }],
  });
}

/** Asks where to save a PNG image. */
export function chooseImageFile(
  window: BrowserWindow | null,
  t: Translate,
  defaultPath: string,
): Promise<string | null> {
  return askSavePath(window, {
    title: t('dialogs.exportTitle'),
    defaultPath,
    filters: [{ name: t('dialogs.exportPng'), extensions: ['png'] }],
  });
}

export async function chooseExportFile(
  window: BrowserWindow | null,
  t: Translate,
  kind: ExportKind,
  defaultPath: string,
): Promise<string | null> {
  const stub = takeQueued();
  if (stub !== null) {
    return stub.answer;
  }
  const [filter, extension] = EXPORT_FILTERS[kind];
  const options: Electron.SaveDialogOptions = {
    title: t('dialogs.exportTitle'),
    defaultPath,
    filters: [{ name: t(filter), extensions: [extension] }],
  };
  const result =
    window === null
      ? await dialog.showSaveDialog(options)
      : await dialog.showSaveDialog(window, options);
  return result.canceled || result.filePath === '' ? null : result.filePath;
}
