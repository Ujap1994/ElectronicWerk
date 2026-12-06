/**
 * Basic parts typed as text in the symbol chooser: `10k 0603` is a
 * resistor, `100n` a capacitor, `10uH 1206` an inductor, `LED red` an LED.
 * The engine makes the part (`library.quickPart`).
 */

export interface QuickPart {
  /** The starter symbol: `R`, `C`, `L` or `LED`. */
  readonly symbol: 'R' | 'C' | 'L' | 'LED';
  readonly value: string;
  /** A footprint wizard preset. */
  readonly package: string;
}

/** The chip sizes of the footprint wizard (also written in metric). */
const CHIPS: ReadonlyMap<string, string> = new Map([
  ['0402', '0402'],
  ['1005', '0402'],
  ['0603', '0603'],
  ['1608', '0603'],
  ['0805', '0805'],
  ['2012', '0805'],
  ['1206', '1206'],
  ['3216', '1206'],
  ['1210', '1210'],
  ['3225', '1210'],
  ['2010', '2010'],
  ['5025', '2010'],
  ['2512', '2512'],
  ['6332', '2512'],
]);

const DEFAULT_PACKAGE: Readonly<Record<QuickPart['symbol'], string>> = {
  R: '0603',
  C: '0603',
  L: '0805',
  LED: '0805',
};

/**
 * A value with an SI prefix and an optional unit: `10k`, `4k7`, `4R7`,
 * `100n`, `2u2`, `100nF`, `10uH`, `330Ω`, `1M`, `0.1u`.
 */
const VALUE = /^(\d+(?:[.,]\d+)?)([pnuµmkKMR]?)(\d*)(f|h|r|Ω|ohm)?$/iu;

function kindOf(prefix: string, unit: string): QuickPart['symbol'] | null {
  const u = unit.toLowerCase();
  if (u === 'f') {
    return 'C';
  }
  if (u === 'h') {
    return 'L';
  }
  if (u === 'r' || u === 'ω' || u === 'ohm') {
    return 'R';
  }
  // No unit: picofarads to microfarads are capacitors, the rest resistors.
  if (prefix === 'p' || prefix === 'n' || prefix === 'u') {
    return 'C';
  }
  return 'R';
}

/** The part a text stands for, or `null` when it is no basic part. */
export function parseQuickPart(text: string): QuickPart | null {
  const words = text
    .trim()
    .split(/\s+/u)
    .filter((word) => word !== '');
  if (words.length === 0 || words.length > 3) {
    return null;
  }
  let chip: string | null = null;
  const rest: string[] = [];
  for (const word of words) {
    const size = CHIPS.get(word);
    if (size !== undefined && chip === null) {
      chip = size;
    } else {
      rest.push(word);
    }
  }
  const led = rest.findIndex((word) => word.toLowerCase() === 'led');
  if (led >= 0) {
    const colour = rest.filter((_, index) => index !== led);
    if (colour.length > 1 || (colour[0] !== undefined && !/^[a-z]+$/iu.test(colour[0]))) {
      return null;
    }
    return { symbol: 'LED', value: colour[0] ?? 'LED', package: chip ?? DEFAULT_PACKAGE.LED };
  }
  // A tolerance may follow the value; it is not part of it.
  const values = rest.filter((word) => !/^\d+(?:[.,]\d+)?%$/u.test(word));
  if (values.length !== 1 || values[0] === undefined) {
    return null;
  }
  const match = VALUE.exec(values[0]);
  if (match === null) {
    return null;
  }
  const [, digits = '', raw = '', decimals = '', unit = ''] = match;
  // Mega and milli differ by case; the other prefixes do not.
  const prefix = raw === 'M' || raw === 'm' ? raw : raw.toLowerCase().replace('µ', 'u');
  // `4R7` is 4.7 Ω: R as the decimal point of a resistor.
  if (prefix === 'r' && unit !== '') {
    return null;
  }
  const symbol = prefix === 'r' ? 'R' : kindOf(prefix, unit);
  if (symbol === null) {
    return null;
  }
  // A bare number below 1 is no resistor anyone types this way.
  if (digits === '0' && prefix === '' && decimals === '') {
    return null;
  }
  const value = `${digits.replace(',', '.')}${prefix === 'r' ? 'R' : prefix}${decimals}`;
  return { symbol, value, package: chip ?? DEFAULT_PACKAGE[symbol] };
}
