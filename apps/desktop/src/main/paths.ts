import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

import { app } from 'electron';

/** Directory of the bundled main-process files (`out/main`). */
const mainDir = import.meta.dirname;

/** Absolute paths to the app's runtime files. */
export const paths = {
  preload: join(mainDir, '../preload/index.cjs'),
  /** The preload of plugin windows. */
  pluginPreload: join(mainDir, '../preload/plugin.cjs'),
  engineHost: join(mainDir, 'engine-host.js'),
  /** Worker that tessellates STEP models (started by the engine host). */
  meshWorker: join(mainDir, 'mesh-worker.js'),
  /** A small STEP model for the packaged-app smoke test. */
  smokeModel(): string {
    return app.isPackaged
      ? join(process.resourcesPath, 'smoke', 'box.step')
      : join(
          mainDir,
          '../../../../crates/ew-library/tests/fixtures/kicad/3dmodels/Demo.3dshapes/R_0805.step',
        );
  },
  renderer: join(mainDir, '../renderer'),
  /** Window and dialog icon (Windows/Linux); copied from the renderer's public folder. */
  windowIcon: join(mainDir, '../renderer/favicon.png'),
  /** Dock icon for development runs (packaged macOS apps use the .icns). */
  devDockIcon: join(mainDir, '../../build/icon-macos.png'),
  /** Directory of OpenCASCADE for WebAssembly (`occt-import-js`), used to tessellate STEP models. */
  occtDir(): string {
    if (app.isPackaged) {
      return join(process.resourcesPath, 'occt');
    }
    return dirname(createRequire(import.meta.url).resolve('occt-import-js'));
  },
  /** Directory that holds the native engine addon (`ew_node.<platform>-<arch>.node`). */
  nativeDir(): string {
    // Development: apps/desktop/native (two levels above out/main).
    return app.isPackaged ? join(process.resourcesPath, 'native') : join(mainDir, '../../native');
  },
} as const;

/** Dev server URL injected by electron-vite in development, otherwise `undefined`. */
export function devServerUrl(): string | undefined {
  const url = process.env['ELECTRON_RENDERER_URL'];
  return !app.isPackaged && url !== undefined && url !== '' ? url : undefined;
}

/** `true` when automated tests enabled the test hooks. */
export function testHooksEnabled(): boolean {
  return process.env['EW_TEST_HOOKS'] === '1';
}

/** Test hook: release JSON file used instead of the GitHub API. */
export function testUpdateFeed(): string | undefined {
  const file = process.env['EW_UPDATE_FEED'];
  return testHooksEnabled() && file !== undefined && file !== '' ? file : undefined;
}

/** Test hook: folder with a library `manifest.json` and packs instead of GitHub. */
export function testLibraryFeed(): string | undefined {
  const dir = process.env['EW_LIBRARY_FEED'];
  return testHooksEnabled() && dir !== undefined && dir !== '' ? dir : undefined;
}

/** Delay before the automatic update check (shorter in tests). */
export function updateCheckDelayMs(): number {
  const value = Number(process.env['EW_UPDATE_DELAY_MS']);
  return testHooksEnabled() && Number.isFinite(value) && value >= 0 ? value : 3_000;
}
