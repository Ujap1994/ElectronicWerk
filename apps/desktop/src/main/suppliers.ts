/**
 * Prices and stock from Mouser (Search API, API key) and DigiKey (Product
 * Information API v4, OAuth2 client credentials), asked by the main process
 * with the user's own keys. The keys are kept encrypted with the system's
 * key store (Electron `safeStorage`) in `suppliers.json`; they never reach
 * the renderer.
 */
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

import {
  isCurrency,
  parsePrice,
  type Currency,
  type PriceBreak,
  type PriceResult,
  type SupplierId,
  type SupplierKeys,
  type SupplierOffer,
  type SupplierStatus,
} from '@shared/suppliers';

/** Encrypts and decrypts the keys (Electron's `safeStorage`, or plain in tests). */
export interface Cipher {
  available(): Promise<boolean>;
  encrypt(text: string): Promise<string>;
  decrypt(data: string): Promise<string>;
}

interface StoredKeys {
  mouserKey?: string | undefined;
  digikeyId?: string | undefined;
  digikeySecret?: string | undefined;
  currency?: Currency;
}

/** Where the APIs are (tests: a local server). */
export interface SupplierEndpoints {
  readonly mouser: string;
  readonly digikey: string;
}

export const DEFAULT_ENDPOINTS: SupplierEndpoints = {
  mouser: 'https://api.mouser.com',
  digikey: 'https://api.digikey.com',
};

type Fetch = (url: string, init?: RequestInit) => Promise<Response>;

// --- Answers of the APIs ------------------------------------------------------

function record(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
}

function list(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : typeof value === 'number' ? String(value) : '';
}

function count(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return value;
  }
  const digits = text(value).replace(/[^\d]/gu, '');
  return digits === '' ? null : Number(digits);
}

const same = (a: string, b: string): boolean =>
  a.replace(/\s+/gu, '').toLowerCase() === b.replace(/\s+/gu, '').toLowerCase();

/** The offers of a Mouser search answer for a part number (exact matches). */
export function parseMouser(answer: unknown, mpn: string): SupplierOffer[] {
  const parts = list(record(record(answer)['SearchResults'])['Parts']);
  return parts
    .map(record)
    .filter((part) => same(text(part['ManufacturerPartNumber']), mpn))
    .map((part) => {
      const breaks: PriceBreak[] = list(part['PriceBreaks'])
        .map(record)
        .map((entry) => ({
          quantity: count(entry['Quantity']) ?? 1,
          price:
            typeof entry['RawPrice'] === 'number'
              ? entry['RawPrice']
              : (parsePrice(text(entry['Price'])) ?? Number.NaN),
        }))
        .filter((entry) => Number.isFinite(entry.price))
        .sort((a, b) => a.quantity - b.quantity);
      const currency = text(record(list(part['PriceBreaks'])[0])['Currency']);
      return {
        supplier: 'mouser' as const,
        sku: text(part['MouserPartNumber']),
        mpn: text(part['ManufacturerPartNumber']),
        manufacturer: text(part['Manufacturer']),
        description: text(part['Description']),
        stock: count(part['AvailabilityInStock']) ?? count(part['Availability']),
        currency,
        breaks,
        url: text(part['ProductDetailUrl']),
      };
    })
    .filter((offer) => offer.breaks.length > 0 || offer.stock !== null);
}

/** The offer of a DigiKey product details answer. */
export function parseDigikey(answer: unknown, currency: string): SupplierOffer[] {
  const product = record(record(answer)['Product']);
  if (Object.keys(product).length === 0) {
    return [];
  }
  const variations = list(product['ProductVariations']).map(record);
  // Cut tape first (any quantity), then the first packaging that has prices.
  const variation =
    variations.find((v) => /cut tape/iu.test(text(record(v['PackageType'])['Name']))) ??
    variations.find((v) => list(v['StandardPricing']).length > 0) ??
    variations[0] ??
    {};
  const breaks: PriceBreak[] = list(variation['StandardPricing'])
    .map(record)
    .map((entry) => ({
      quantity: count(entry['BreakQuantity']) ?? 1,
      price: typeof entry['UnitPrice'] === 'number' ? entry['UnitPrice'] : Number.NaN,
    }))
    .filter((entry) => Number.isFinite(entry.price))
    .sort((a, b) => a.quantity - b.quantity);
  const description = record(product['Description']);
  return [
    {
      supplier: 'digikey',
      sku: text(variation['DigiKeyProductNumber']),
      mpn: text(product['ManufacturerProductNumber']),
      manufacturer: text(record(product['Manufacturer'])['Name']),
      description: text(description['ProductDescription']) || text(product['Description']) || '',
      stock: count(product['QuantityAvailable']),
      currency,
      breaks,
      url: text(product['ProductUrl']),
    },
  ];
}

// --- The client -----------------------------------------------------------------

export class SupplierClient {
  private keys: StoredKeys = {};
  private readonly file: string;
  /** The keys are read from the file (decrypting takes a moment). */
  private readonly ready: Promise<void>;
  private token: { value: string; until: number } | null = null;
  /** Answers of this session, per supplier, currency and part number. */
  private readonly cache = new Map<string, SupplierOffer[]>();

  constructor(
    directory: string,
    private readonly cipher: Cipher,
    private readonly endpoints: SupplierEndpoints = DEFAULT_ENDPOINTS,
    private readonly fetcher: Fetch = (url, init) => fetch(url, init),
  ) {
    this.file = join(directory, 'suppliers.json');
    this.ready = this.load().then((keys) => {
      this.keys = keys;
    });
  }

  private configured(): Record<SupplierId, boolean> {
    return {
      mouser: (this.keys.mouserKey ?? '') !== '',
      digikey: (this.keys.digikeyId ?? '') !== '' && (this.keys.digikeySecret ?? '') !== '',
    };
  }

  async status(): Promise<SupplierStatus> {
    await this.ready;
    return {
      configured: this.configured(),
      currency: this.keys.currency ?? 'EUR',
      encrypted: await this.cipher.available(),
    };
  }

  /** Takes new keys (untrusted input from the renderer). */
  async setKeys(input: unknown): Promise<SupplierStatus> {
    await this.ready;
    const given = record(input) as SupplierKeys;
    const next: StoredKeys = { ...this.keys };
    for (const key of ['mouserKey', 'digikeyId', 'digikeySecret'] as const) {
      const value = given[key];
      if (typeof value === 'string' && value.length <= 200) {
        // An empty text removes the key.
        next[key] = value.trim() === '' ? undefined : value.trim();
      }
    }
    if (isCurrency(given.currency)) {
      next.currency = given.currency;
    }
    this.keys = next;
    this.token = null;
    this.cache.clear();
    await this.save();
    return this.status();
  }

  /** The offers for part numbers (at most 200 per call). */
  async prices(input: unknown): Promise<PriceResult[]> {
    await this.ready;
    const mpns = list(input)
      .filter((mpn): mpn is string => typeof mpn === 'string' && mpn.trim().length >= 2)
      .map((mpn) => mpn.trim().slice(0, 80))
      .slice(0, 200);
    const results: PriceResult[] = [];
    for (const mpn of [...new Set(mpns)]) {
      const offers: SupplierOffer[] = [];
      const errors: { supplier: SupplierId; message: string }[] = [];
      for (const supplier of ['mouser', 'digikey'] as const) {
        if (!this.configured()[supplier]) {
          continue;
        }
        try {
          offers.push(...(await this.lookup(supplier, mpn)));
        } catch (error) {
          errors.push({
            supplier,
            message: error instanceof Error ? error.message : String(error),
          });
        }
      }
      results.push({ mpn, offers, errors });
    }
    return results;
  }

  private async lookup(supplier: SupplierId, mpn: string): Promise<SupplierOffer[]> {
    const currency = this.keys.currency ?? 'EUR';
    const key = `${supplier}|${currency}|${mpn.toLowerCase()}`;
    const cached = this.cache.get(key);
    if (cached !== undefined) {
      return cached;
    }
    const offers = supplier === 'mouser' ? await this.mouser(mpn) : await this.digikey(mpn);
    this.cache.set(key, offers);
    return offers;
  }

  private async mouser(mpn: string): Promise<SupplierOffer[]> {
    const url = `${this.endpoints.mouser}/api/v1/search/keyword?apiKey=${encodeURIComponent(
      this.keys.mouserKey ?? '',
    )}`;
    const response = await this.fetcher(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify({
        SearchByKeywordRequest: {
          keyword: mpn,
          records: 10,
          startingRecord: 0,
          searchOptions: 'None',
          searchWithYourSignUpLanguage: 'false',
        },
      }),
      signal: AbortSignal.timeout(20_000),
    });
    const answer: unknown = await response.json().catch(() => null);
    const errors = list(record(answer)['Errors']).map((e) => text(record(e)['Message']));
    if (!response.ok || errors.length > 0) {
      throw new Error(errors[0] ?? `Mouser: HTTP ${String(response.status)}`);
    }
    return parseMouser(answer, mpn);
  }

  private async digikeyToken(): Promise<string> {
    if (this.token !== null && this.token.until > Date.now()) {
      return this.token.value;
    }
    const response = await this.fetcher(`${this.endpoints.digikey}/v1/oauth2/token`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({
        client_id: this.keys.digikeyId ?? '',
        client_secret: this.keys.digikeySecret ?? '',
        grant_type: 'client_credentials',
      }).toString(),
      signal: AbortSignal.timeout(20_000),
    });
    const answer = record(await response.json().catch(() => null));
    const value = text(answer['access_token']);
    if (!response.ok || value === '') {
      throw new Error(
        text(answer['error_description']) ||
          text(answer['ErrorMessage']) ||
          `DigiKey sign-in: HTTP ${String(response.status)}`,
      );
    }
    const seconds = count(answer['expires_in']) ?? 600;
    this.token = { value, until: Date.now() + Math.max(30, seconds - 30) * 1000 };
    return value;
  }

  private async digikey(mpn: string): Promise<SupplierOffer[]> {
    const token = await this.digikeyToken();
    const currency = this.keys.currency ?? 'EUR';
    const response = await this.fetcher(
      `${this.endpoints.digikey}/products/v4/search/${encodeURIComponent(mpn)}/productdetails`,
      {
        headers: {
          Accept: 'application/json',
          Authorization: `Bearer ${token}`,
          'X-DIGIKEY-Client-Id': this.keys.digikeyId ?? '',
          'X-DIGIKEY-Locale-Site': currency === 'USD' ? 'US' : currency === 'GBP' ? 'UK' : 'DE',
          'X-DIGIKEY-Locale-Language': 'en',
          'X-DIGIKEY-Locale-Currency': currency,
        },
        signal: AbortSignal.timeout(20_000),
      },
    );
    if (response.status === 404) {
      return [];
    }
    const answer: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      throw new Error(
        text(record(answer)['detail']) ||
          text(record(answer)['ErrorMessage']) ||
          `DigiKey: HTTP ${String(response.status)}`,
      );
    }
    return parseDigikey(answer, currency);
  }

  private async load(): Promise<StoredKeys> {
    try {
      const raw = record(JSON.parse(readFileSync(this.file, 'utf8')));
      const out: StoredKeys = {};
      for (const key of ['mouserKey', 'digikeyId', 'digikeySecret'] as const) {
        const value = raw[key];
        if (typeof value === 'string' && value !== '') {
          out[key] = await this.cipher.decrypt(value);
        }
      }
      if (isCurrency(raw['currency'])) {
        out.currency = raw['currency'];
      }
      return out;
    } catch {
      return {};
    }
  }

  private async save(): Promise<void> {
    const out: Record<string, string> = {};
    for (const key of ['mouserKey', 'digikeyId', 'digikeySecret'] as const) {
      const value = this.keys[key];
      if (value !== undefined) {
        out[key] = await this.cipher.encrypt(value);
      }
    }
    if (this.keys.currency !== undefined) {
      out['currency'] = this.keys.currency;
    }
    mkdirSync(dirname(this.file), { recursive: true });
    const temp = `${this.file}.tmp`;
    writeFileSync(temp, `${JSON.stringify(out, null, 2)}\n`, { mode: 0o600 });
    renameSync(temp, this.file);
  }
}
