import { describe, expect, it } from 'vitest';

import { parseQuickPart } from './quick-part';

describe('parseQuickPart', () => {
  it('reads resistors', () => {
    expect(parseQuickPart('10k 0603')).toEqual({ symbol: 'R', value: '10k', package: '0603' });
    expect(parseQuickPart('4k7')).toEqual({ symbol: 'R', value: '4k7', package: '0603' });
    expect(parseQuickPart('4R7 0805')).toEqual({ symbol: 'R', value: '4R7', package: '0805' });
    expect(parseQuickPart('330')).toEqual({ symbol: 'R', value: '330', package: '0603' });
    expect(parseQuickPart('1M 1%')).toEqual({ symbol: 'R', value: '1M', package: '0603' });
    expect(parseQuickPart('330Ω 1206')).toEqual({ symbol: 'R', value: '330', package: '1206' });
    expect(parseQuickPart('10K 1608')).toEqual({ symbol: 'R', value: '10k', package: '0603' });
  });

  it('reads capacitors and inductors', () => {
    expect(parseQuickPart('100n')).toEqual({ symbol: 'C', value: '100n', package: '0603' });
    expect(parseQuickPart('100nF 0402')).toEqual({ symbol: 'C', value: '100n', package: '0402' });
    expect(parseQuickPart('2u2 0805')).toEqual({ symbol: 'C', value: '2u2', package: '0805' });
    expect(parseQuickPart('4.7µF')).toEqual({ symbol: 'C', value: '4.7u', package: '0603' });
    expect(parseQuickPart('10uH 1206')).toEqual({ symbol: 'L', value: '10u', package: '1206' });
    expect(parseQuickPart('100N')).toEqual({ symbol: 'C', value: '100n', package: '0603' });
    expect(parseQuickPart('1m')).toEqual({ symbol: 'R', value: '1m', package: '0603' });
  });

  it('reads LEDs', () => {
    expect(parseQuickPart('LED red')).toEqual({ symbol: 'LED', value: 'red', package: '0805' });
    expect(parseQuickPart('led 0603')).toEqual({ symbol: 'LED', value: 'LED', package: '0603' });
  });

  it('leaves everything else to the search', () => {
    for (const text of ['', 'LM358', 'R', 'ne555 soic', '0603', '10k 20k', 'usb c', '0']) {
      expect(parseQuickPart(text)).toBeNull();
    }
  });
});
