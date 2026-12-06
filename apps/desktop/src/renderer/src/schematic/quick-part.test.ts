import { describe, expect, it } from 'vitest';

import { parseQuickPart } from './quick-part';

describe('parseQuickPart', () => {
  it('reads resistors', () => {
    expect(parseQuickPart('10k 0603')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '10k',
      package: '0603',
    });
    expect(parseQuickPart('4k7')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '4k7',
      package: '0603',
    });
    expect(parseQuickPart('4R7 0805')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '4R7',
      package: '0805',
    });
    expect(parseQuickPart('330')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '330',
      package: '0603',
    });
    expect(parseQuickPart('1M 1%')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '1M',
      package: '0603',
    });
    expect(parseQuickPart('330Ω 1206')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '330',
      package: '1206',
    });
    expect(parseQuickPart('10K 1608')).toEqual({
      kind: 'R',
      symbol: 'R',
      value: '10k',
      package: '0603',
    });
  });

  it('reads capacitors and inductors', () => {
    expect(parseQuickPart('100n')).toEqual({
      kind: 'C',
      symbol: 'C',
      value: '100n',
      package: '0603',
    });
    expect(parseQuickPart('100nF 0402')).toEqual({
      kind: 'C',
      symbol: 'C',
      value: '100n',
      package: '0402',
    });
    expect(parseQuickPart('2u2 0805')).toEqual({
      kind: 'C',
      symbol: 'C',
      value: '2u2',
      package: '0805',
    });
    expect(parseQuickPart('4.7µF')).toEqual({
      kind: 'C',
      symbol: 'C',
      value: '4.7u',
      package: '0603',
    });
    expect(parseQuickPart('10uH 1206')).toEqual({
      kind: 'L',
      symbol: 'L',
      value: '10u',
      package: '1206',
    });
    expect(parseQuickPart('100N')).toEqual({
      kind: 'C',
      symbol: 'C',
      value: '100n',
      package: '0603',
    });
    expect(parseQuickPart('1m')).toEqual({ kind: 'R', symbol: 'R', value: '1m', package: '0603' });
  });

  it('reads LEDs', () => {
    expect(parseQuickPart('LED red')).toEqual({
      kind: 'LED',
      symbol: 'LED',
      value: 'red',
      package: '0805',
    });
    expect(parseQuickPart('led 0603')).toEqual({
      kind: 'LED',
      symbol: 'LED',
      value: 'LED',
      package: '0603',
    });
  });

  it('knows common transistors and diodes by their part numbers', () => {
    expect(parseQuickPart('bc847b')).toEqual({
      kind: 'NPN',
      symbol: 'Q_NPN_BEC',
      value: 'BC847B',
      package: 'SOT-23',
    });
    expect(parseQuickPart('2N3904')?.symbol).toBe('Q_NPN_EBC');
    expect(parseQuickPart('BC557')?.symbol).toBe('Q_PNP_CBE');
    expect(parseQuickPart('2N7002')).toEqual({
      kind: 'NMOS',
      symbol: 'Q_NMOS_GSD',
      value: '2N7002',
      package: 'SOT-23',
    });
    expect(parseQuickPart('AO3401')?.symbol).toBe('Q_PMOS_GSD');
    expect(parseQuickPart('1N4148W')?.package).toBe('SOD-123');
    expect(parseQuickPart('SS14')?.package).toBe('SMA');
    expect(parseQuickPart('NE555')).toBeNull();
  });

  it('leaves everything else to the search', () => {
    for (const text of ['', 'LM358', 'R', 'ne555 soic', '0603', '10k 20k', 'usb c', '0']) {
      expect(parseQuickPart(text)).toBeNull();
    }
  });
});
