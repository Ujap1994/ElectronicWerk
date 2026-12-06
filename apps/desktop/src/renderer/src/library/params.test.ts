import { describe, expect, it } from 'vitest';

import { parseSi } from './si';

describe('parseSi', () => {
  it('reads numbers with SI prefixes as typed', () => {
    expect(parseSi('3.3')).toBe(3.3);
    expect(parseSi('3,3')).toBe(3.3);
    expect(parseSi('500m')).toBe(0.5);
    expect(parseSi('500mA')).toBe(0.5);
    expect(parseSi('2k')).toBe(2000);
    expect(parseSi('100µ')).toBeCloseTo(1e-4);
    expect(parseSi('12 V')).toBe(12);
    expect(parseSi('')).toBeUndefined();
    expect(parseSi('abc')).toBeUndefined();
  });
});
