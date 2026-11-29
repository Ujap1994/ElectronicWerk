/**
 * Gerber to board: the files the engine found (`import.gerberProbe`) and
 * what the built board holds (`import.gerber`).
 */

export interface GerberFile {
  /** Id for the import: the path, or `archive.zip::entry`. */
  readonly id: string;
  readonly name: string;
  readonly kind: 'gerber' | 'drill' | 'netlist' | 'other';
  /** The X2 file function, if the file has one. */
  readonly function?: string;
  /** The role the engine suggests (`cu.top`, `mask.bottom`, `drill` …). */
  readonly role: string;
  readonly size: number;
}

export interface GerberProbe {
  readonly files: readonly GerberFile[];
  /** Every role a file can have, top to bottom. */
  readonly roles: readonly string[];
  /** A project name from the files. */
  readonly name: string;
}

export interface GerberNote {
  readonly code: string;
  readonly args: readonly string[];
}

export interface GerberSummary {
  readonly layers: number;
  readonly tracks: number;
  readonly vias: number;
  readonly pads: number;
  readonly parts: number;
  readonly loosePads: number;
  readonly zones: number;
  readonly nets: number;
  readonly namedNets: number;
  readonly drawings: number;
  readonly holes: number;
  readonly shift: readonly [number, number];
  readonly notes: readonly GerberNote[];
}

export interface GerberImportOptions {
  readonly files: readonly { readonly id: string; readonly role: string }[];
  readonly name: string;
  readonly location: string;
}

/** `true` if a role is a copper layer. */
export function isCopperRole(role: string): boolean {
  return role.startsWith('cu.');
}
