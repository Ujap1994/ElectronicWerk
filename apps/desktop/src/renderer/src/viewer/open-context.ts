import { createContext, use } from 'react';

import type { DocumentSummary } from '@shared/project';

/** Opens a sheet, board or library in a tab (provided by the workspace). */
export const OpenDocumentContext = createContext<((document: DocumentSummary) => void) | null>(
  null,
);

export function useOpenDocument(): ((document: DocumentSummary) => void) | null {
  return use(OpenDocumentContext);
}

/** Documents that open in a tab: sheets and boards in the viewer, libraries in the library editor. */
export function isViewable(document: DocumentSummary): boolean {
  return (
    document.kind === 'schematic' ||
    document.kind === 'pcb' ||
    document.kind === 'library' ||
    document.kind === 'system' ||
    document.kind === 'outputJob'
  );
}

/** Opens the 3D view of a board in a tab (provided by the workspace). */
export const Open3dContext = createContext<((document: DocumentSummary) => void) | null>(null);

export function useOpen3d(): ((document: DocumentSummary) => void) | null {
  return use(Open3dContext);
}

/** Opens the version comparison of a sheet or board in a tab (provided by the workspace). */
export const OpenCompareContext = createContext<((document: DocumentSummary) => void) | null>(null);

export function useOpenCompare(): ((document: DocumentSummary) => void) | null {
  return use(OpenCompareContext);
}

/** Opens the assembly assistant of a board in a tab (provided by the workspace). */
export const OpenAssemblyContext = createContext<((document: DocumentSummary) => void) | null>(
  null,
);

export function useOpenAssembly(): ((document: DocumentSummary) => void) | null {
  return use(OpenAssemblyContext);
}
