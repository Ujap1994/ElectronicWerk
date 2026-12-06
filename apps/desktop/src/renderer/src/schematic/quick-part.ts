/**
 * Basic parts typed as text in the symbol chooser: `10k 0603` is a
 * resistor, `100n` a capacitor, `10uH 1206` an inductor, `LED red` an LED.
 * The engine makes the part (`library.quickPart`).
 */

/** What kind of part it is (for its name in the chooser). */
export type QuickKind = 'R' | 'C' | 'L' | 'LED' | 'D' | 'NPN' | 'PNP' | 'NMOS' | 'PMOS';

export interface QuickPart {
  readonly kind: QuickKind;
  /** The symbol the engine makes it with (`R`, `Q_NPN_BEC` …). */
  readonly symbol: string;
  readonly value: string;
  /** A footprint wizard preset. */
  readonly package: string;
}

/**
 * Common discrete parts by their part number: the symbol with the pin order
 * of the package, and the package. (With the base library, the chooser
 * also finds them there, with KiCad's footprints.)
 */
const PART_NUMBERS: readonly {
  readonly pattern: RegExp;
  readonly kind: QuickKind;
  readonly symbol: string;
  readonly package: string;
}[] = [
  // NPN and PNP in SOT-23: 1 base, 2 emitter, 3 collector.
  {
    pattern: /^(BC8(4[6-9]|50|17)[A-C]?|MMBT(3904|2222A?|4401|5551))$/u,
    kind: 'NPN',
    symbol: 'Q_NPN_BEC',
    package: 'SOT-23',
  },
  {
    pattern: /^(BC8(5[6-9]|60|07)[A-C]?|MMBT(3906|2907A?|4403|5401))$/u,
    kind: 'PNP',
    symbol: 'Q_PNP_BEC',
    package: 'SOT-23',
  },
  // TO-92: 2N… emitter, base, collector; BC5… collector, base, emitter.
  { pattern: /^(2N(3904|2222A?|4401|5551))$/u, kind: 'NPN', symbol: 'Q_NPN_EBC', package: 'TO-92' },
  { pattern: /^(2N(3906|2907A?|4403|5401))$/u, kind: 'PNP', symbol: 'Q_PNP_EBC', package: 'TO-92' },
  { pattern: /^(BC(54[6-9]|550|337)[A-C]?)$/u, kind: 'NPN', symbol: 'Q_NPN_CBE', package: 'TO-92' },
  { pattern: /^(BC(55[6-9]|560|327)[A-C]?)$/u, kind: 'PNP', symbol: 'Q_PNP_CBE', package: 'TO-92' },
  // MOSFETs in SOT-23: 1 gate, 2 source, 3 drain.
  {
    pattern:
      /^(2N7002[A-Z]*|BSS138[A-Z]*|AO340[02]A?|SI2302[A-Z]*|IRLML(2502|6344|0030)|DMG2302[A-Z]*)$/u,
    kind: 'NMOS',
    symbol: 'Q_NMOS_GSD',
    package: 'SOT-23',
  },
  {
    pattern: /^(BSS84[A-Z]*|AO340[17]A?|SI2301[A-Z]*|IRLML(6402|2244|9301)|DMG2305[A-Z]*)$/u,
    kind: 'PMOS',
    symbol: 'Q_PMOS_GSD',
    package: 'SOT-23',
  },
  // Diodes: pin 1 is the cathode.
  {
    pattern: /^(1N4148W|1N4448W|B5819W|1N5819HW|MBR0520|BAT42W)$/u,
    kind: 'D',
    symbol: 'D',
    package: 'SOD-123',
  },
  { pattern: /^(1N4148WS|BAT54WS|B5819WS)$/u, kind: 'D', symbol: 'D', package: 'SOD-323' },
  {
    pattern: /^(SS1[2-6]|SS2[2-6]|S1[A-M]|M[1-7]|ES1[A-J]|US1[A-M]|SMAJ\d+C?A)$/u,
    kind: 'D',
    symbol: 'D',
    package: 'SMA',
  },
  { pattern: /^(SS3[2-6]|SS54|S2[A-M]|SMBJ\d+C?A)$/u, kind: 'D', symbol: 'D', package: 'SMB' },
];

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

const DEFAULT_PACKAGE: Readonly<Record<'R' | 'C' | 'L' | 'LED', string>> = {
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

function kindOf(prefix: string, unit: string): 'R' | 'C' | 'L' | null {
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
  // A part number of a common transistor or diode.
  if (words.length === 1 && words[0] !== undefined) {
    const number = words[0].toUpperCase();
    const known = PART_NUMBERS.find((entry) => entry.pattern.test(number));
    if (known !== undefined) {
      return { kind: known.kind, symbol: known.symbol, value: number, package: known.package };
    }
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
    return {
      kind: 'LED',
      symbol: 'LED',
      value: colour[0] ?? 'LED',
      package: chip ?? DEFAULT_PACKAGE.LED,
    };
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
  return { kind: symbol, symbol, value, package: chip ?? DEFAULT_PACKAGE[symbol] };
}
