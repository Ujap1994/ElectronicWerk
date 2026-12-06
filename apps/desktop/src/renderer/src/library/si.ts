/** Numbers typed with SI prefixes (the parametric filters of the catalog). */

/** A number with an SI prefix as typed (`500m`, `1.5`, `2k`, `100µ`); `undefined` if none. */
export function parseSi(text: string): number | undefined {
  const match = /^\s*(\d+(?:[.,]\d+)?)\s*([pnuµmkM]?)\s*[a-zA-Z]?\s*$/u.exec(text);
  if (match === null) {
    return undefined;
  }
  const scale: Readonly<Record<string, number>> = {
    p: 1e-12,
    n: 1e-9,
    u: 1e-6,
    µ: 1e-6,
    m: 1e-3,
    k: 1e3,
    M: 1e6,
  };
  return Number((match[1] ?? '').replace(',', '.')) * (scale[match[2] ?? ''] ?? 1);
}
