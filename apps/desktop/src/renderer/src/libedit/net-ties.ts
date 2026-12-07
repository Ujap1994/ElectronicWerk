/** Net tie pad groups of a footprint, edited as text. */

/** Net tie groups as text: `1, 2; 3, 4`. */
export function formatNetTies(groups: readonly (readonly string[])[]): string {
  return groups.map((group) => group.join(', ')).join('; ');
}

/** Reads `1, 2; 3, 4`; groups need two pads at least. */
export function parseNetTies(text: string): string[][] {
  return text
    .split(';')
    .map((group) =>
      group
        .split(',')
        .map((number) => number.trim())
        .filter((number) => number !== ''),
    )
    .filter((group) => group.length > 1);
}
