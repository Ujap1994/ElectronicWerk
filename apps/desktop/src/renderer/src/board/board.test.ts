import { describe, expect, it } from 'vitest';

import {
  alignAxis,
  dedupe,
  leadChain,
  otherLayer,
  silkOf,
  viaBetween,
  viaTypeOf,
  type RouteState,
} from './editor';
import { standardStackup } from './stackup';

describe('layout editor helpers', () => {
  it('finds the silkscreen and the via target layer', () => {
    expect(silkOf('cu.top')).toBe('silk.top');
    expect(silkOf('cu.bottom')).toBe('silk.bottom');
    expect(silkOf('cu.in2')).toBe('silk.top');
    const layers = ['cu.top', 'cu.in1', 'cu.in2', 'cu.bottom'];
    expect(otherLayer('cu.top', layers)).toBe('cu.bottom');
    expect(otherLayer('cu.bottom', layers)).toBe('cu.top');
    expect(otherLayer('cu.in1', layers)).toBe('cu.top');
  });

  it('chooses the via for a layer change', () => {
    const layers = ['cu.top', 'cu.in1', 'cu.in2', 'cu.bottom'];
    const all = ['through', 'blind', 'buried', 'micro'];
    const through = { from: 'cu.top', to: 'cu.bottom', micro: false };
    expect(viaBetween('cu.top', 'cu.in1', layers, 'through', ['through'])).toEqual(through);
    expect(viaBetween('cu.in2', 'cu.top', layers, 'blind', all)).toEqual({
      from: 'cu.top',
      to: 'cu.in2',
      micro: false,
    });
    expect(viaBetween('cu.top', 'cu.bottom', layers, 'blind', ['through'])).toEqual(through);
    expect(viaBetween('cu.in1', 'cu.in2', layers, 'blind', ['through'])).toBe('notAllowed');
    expect(viaBetween('cu.bottom', 'cu.in2', layers, 'micro', all)).toEqual({
      from: 'cu.in2',
      to: 'cu.bottom',
      micro: true,
    });
    expect(viaBetween('cu.top', 'cu.in2', layers, 'micro', all)).toBe('notNeighbours');
    expect(viaBetween('cu.top', 'cu.in1', layers, 'micro', ['through', 'blind'])).toBe(
      'notAllowed',
    );
  });

  it('names via types like the engine', () => {
    expect(viaTypeOf('cu.top', 'cu.bottom', false)).toBe('through');
    expect(viaTypeOf('cu.top', 'cu.in1', false)).toBe('blind');
    expect(viaTypeOf('cu.in2', 'cu.bottom', false)).toBe('blind');
    expect(viaTypeOf('cu.in1', 'cu.in2', false)).toBe('buried');
    expect(viaTypeOf('cu.top', 'cu.in1', true)).toBe('micro');
  });

  it('finds the fixed segments an arc route rounds together with the live path', () => {
    const base: RouteState = {
      net: 'n',
      netName: 'N',
      width: 250_000,
      viaDiameter: 600_000,
      viaDrill: 300_000,
      microViaDiameter: 300_000,
      microViaDrill: 100_000,
      viaTypes: ['through'],
      layerWidths: {},
      startDirection: null,
      layer: 'cu.top',
      start: [20, 10],
      fixed: [
        {
          layer: 'cu.bottom',
          points: [
            [-5, 0],
            [0, 0],
          ],
          width: 250_000,
        },
        {
          layer: 'cu.top',
          points: [
            [0, 0],
            [10, 0],
          ],
          width: 250_000,
        },
        {
          layer: 'cu.top',
          points: [
            [10, 0],
            [15, 5],
            [20, 10],
          ],
          width: 250_000,
        },
      ],
      vias: [{ at: [0, 0], from: 'cu.top', to: 'cu.bottom', micro: false, diameter: 1, drill: 1 }],
      preview: [[20, 10]],
      reached: true,
      viaFits: true,
      pair: null,
      drawn: null,
      drawnLead: 0,
      frozen: [],
    };
    // The two top segments; the via at (0, 0) ends the chain.
    expect(leadChain(base)).toEqual({
      count: 2,
      points: [
        [0, 0],
        [10, 0],
        [15, 5],
        [20, 10],
      ],
    });
    // On another layer nothing runs into the start.
    expect(leadChain({ ...base, layer: 'cu.bottom' })).toEqual({ count: 0, points: [] });
    // Another width (an impedance profile) starts a new chain.
    expect(leadChain({ ...base, width: 200_000 }).count).toBe(0);
  });

  it('drops repeated points', () => {
    expect(
      dedupe([
        [0, 0],
        [0, 0],
        [1, 0],
        [1, 0],
        [0, 0],
      ]),
    ).toEqual([
      [0, 0],
      [1, 0],
      [0, 0],
    ]);
  });

  it('builds standard stack-ups with the requested thickness', () => {
    for (const count of [1, 2, 4, 6, 8]) {
      const stackup = standardStackup(count, 1_600_000);
      const copper = stackup.layers.filter((layer) => layer.type === 'copper');
      expect(copper).toHaveLength(count);
      const total = stackup.layers.reduce(
        (sum, layer) => sum + ('thickness' in layer ? layer.thickness : 0),
        0,
      );
      expect(total).toBe(1_600_000);
    }
    const four = standardStackup(4, 1_600_000);
    const kinds = four.layers.flatMap((layer) => (layer.type === 'dielectric' ? [layer.kind] : []));
    expect(kinds).toEqual(['prepreg', 'core', 'prepreg']);
  });
});

describe('alignAxis', () => {
  it('lines up the nearest edge or centre within the tolerance', () => {
    // A part with edges at 0, 5 and 10 mm moves by 1.95 mm; another part's
    // edge at 12 mm is 0.05 mm away from 10 + 1.95.
    expect(alignAxis([0, 5e6, 10e6], [12e6, 30e6], 1.95e6, 0.2e6)).toEqual({
      d: 2e6,
      at: 12e6,
    });
  });

  it('leaves the move alone when nothing is close', () => {
    expect(alignAxis([0], [5e6], 1e6, 0.2e6)).toEqual({ d: 1e6, at: null });
  });

  it('prefers the closer of two lines', () => {
    expect(alignAxis([0, 10], [100, 112], 105, 20).at).toBe(112);
  });
});
