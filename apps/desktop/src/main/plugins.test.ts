import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { PLUGIN_ACCESS, pluginMayCall } from '@shared/plugin-access';
import { checkManifest } from '@shared/plugins';

/** The method names of the engine API, from its source. */
function engineMethods(): string[] {
  const source = readFileSync(
    resolve(import.meta.dirname, '../../../../crates/ew-core/src/rpc.rs'),
    'utf8',
  );
  const start = source.indexOf('pub const METHODS');
  const end = source.indexOf('];', start);
  return [...source.slice(start, end).matchAll(/"([A-Za-z0-9_.]+)"/gu)].map((m) => m[1] ?? '');
}

describe('plugin access', () => {
  it('sorts every engine method, and only those', () => {
    const methods = engineMethods();
    expect(methods.length).toBeGreaterThan(200);
    expect(methods.filter((m) => !Object.hasOwn(PLUGIN_ACCESS, m))).toEqual([]);
    expect(Object.keys(PLUGIN_ACCESS).filter((m) => !methods.includes(m))).toEqual([]);
  });

  it('keeps files, projects and the engine closed', () => {
    for (const method of ['project.save', 'project.open', 'import.kicad', 'outputs.run']) {
      expect(pluginMayCall(method, ['read', 'edit'])).toBe(false);
    }
    expect(pluginMayCall('pcb.drc', ['read'])).toBe(true);
    expect(pluginMayCall('design.set', ['read'])).toBe(false);
    expect(pluginMayCall('design.set', ['edit'])).toBe(true);
    // Editing includes reading.
    expect(pluginMayCall('design.components', ['edit'])).toBe(true);
    expect(pluginMayCall('nothing.here', ['read', 'edit'])).toBe(false);
    expect(pluginMayCall('toString', ['read', 'edit'])).toBe(false);
  });
});

describe('plugin manifests', () => {
  const good = {
    id: 'count-parts',
    name: 'Count parts',
    version: '1.0.0',
    permissions: ['read'],
    commands: [{ id: 'count', title: 'Count the parts' }],
  };

  it('accepts a plugin with defaults', () => {
    const check = checkManifest(good);
    expect(check.ok).toBe(true);
    if (check.ok) {
      expect(check.manifest.main).toBe('main.js');
      expect(check.manifest.apiVersion).toBe(1);
      expect(check.manifest.permissions).toEqual(['read']);
    }
  });

  it('refuses what could reach outside the plugin', () => {
    expect(checkManifest({ ...good, id: '../evil' }).ok).toBe(false);
    expect(checkManifest({ ...good, main: '../main.js' }).ok).toBe(false);
    expect(checkManifest({ ...good, main: 'lib/main.js' }).ok).toBe(false);
    expect(checkManifest({ ...good, permissions: ['files'] }).ok).toBe(false);
    expect(checkManifest({ ...good, commands: [] }).ok).toBe(false);
    expect(checkManifest({ ...good, apiVersion: 2 }).ok).toBe(false);
    expect(
      checkManifest({
        ...good,
        commands: [
          { id: 'a', title: 'A' },
          { id: 'a', title: 'B' },
        ],
      }).ok,
    ).toBe(false);
    expect(checkManifest(null).ok).toBe(false);
  });
});
