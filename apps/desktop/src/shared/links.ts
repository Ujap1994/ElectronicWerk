/** This project on GitHub. */
export const PROJECT_URL = 'https://github.com/Ujap1994/ElectronicWerk';

/** The documentation site (GitHub Pages). */
export const DOCS_URL = 'https://ujap1994.github.io/ElectronicWerk/';

const PROJECT_URL_PATTERNS = [
  /^https:\/\/github\.com\/Ujap1994\/ElectronicWerk(?:[/?#]|$)/u,
  /^https:\/\/ujap1994\.github\.io\/ElectronicWerk(?:[/?#]|$)/u,
];

/**
 * The capability pages of the board makers the design rules know
 * (`pcb.makers`, crates/ew-model/src/rules.rs): opened exactly as listed.
 */
export const MAKER_PAGES: readonly string[] = [
  'https://jlcpcb.com/capabilities/pcb-capabilities',
  'https://www.pcbway.com/capabilities.html',
  'https://community.aisler.net/t/2-layer-simple-design-rules/3735',
  'https://www.eurocircuits.com/pcb-classification-drill-class/',
  'https://docs.oshpark.com/services/two-layer/',
];

/** `true` for https links into this project's repository or documentation. */
export function isProjectUrl(url: string): boolean {
  return PROJECT_URL_PATTERNS.some((pattern) => pattern.test(url));
}
