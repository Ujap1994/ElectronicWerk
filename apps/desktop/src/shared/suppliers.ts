/**
 * Prices and stock of distributors (Mouser, DigiKey), looked up by the
 * manufacturer part number through their official APIs with the user's own
 * keys. The main process asks; the app shows the offers.
 */

export type SupplierId = 'mouser' | 'digikey';

export const SUPPLIERS: readonly SupplierId[] = ['mouser', 'digikey'];

export const CURRENCIES = ['EUR', 'USD', 'GBP', 'CHF'] as const;
export type Currency = (typeof CURRENCIES)[number];

export interface PriceBreak {
  /** From this quantity on … */
  readonly quantity: number;
  /** … each part costs this much (in the offer's currency). */
  readonly price: number;
}

/** One distributor's offer for a part. */
export interface SupplierOffer {
  readonly supplier: SupplierId;
  /** The distributor's order number. */
  readonly sku: string;
  readonly mpn: string;
  readonly manufacturer: string;
  readonly description: string;
  /** Parts in stock (`null`: not said). */
  readonly stock: number | null;
  readonly currency: string;
  readonly breaks: readonly PriceBreak[];
  /** The product page. */
  readonly url: string;
}

/** The offers for one part number, and what went wrong per supplier. */
export interface PriceResult {
  readonly mpn: string;
  readonly offers: readonly SupplierOffer[];
  readonly errors: readonly { readonly supplier: SupplierId; readonly message: string }[];
}

export interface SupplierStatus {
  /** Which suppliers have keys. */
  readonly configured: Readonly<Record<SupplierId, boolean>>;
  readonly currency: Currency;
  /** The keys are encrypted with the system's key store. */
  readonly encrypted: boolean;
}

/** New keys; an empty text removes a key, a missing one keeps it. */
export interface SupplierKeys {
  readonly mouserKey?: string;
  readonly digikeyId?: string;
  readonly digikeySecret?: string;
  readonly currency?: Currency;
}

export function isCurrency(value: unknown): value is Currency {
  return typeof value === 'string' && (CURRENCIES as readonly string[]).includes(value);
}

/** The unit price at a quantity: the break with the largest quantity reached. */
export function unitPrice(offer: SupplierOffer, quantity: number): number | null {
  let best: PriceBreak | null = null;
  for (const entry of offer.breaks) {
    if (
      entry.quantity <= Math.max(quantity, 1) &&
      (best === null || entry.quantity > best.quantity)
    ) {
      best = entry;
    }
  }
  // Below the first break the first price applies (the minimum order).
  return best?.price ?? offer.breaks[0]?.price ?? null;
}

/**
 * The best offer for a quantity: enough stock first, then the lowest unit
 * price; without stock information, the price alone.
 */
export function bestOffer(
  offers: readonly SupplierOffer[],
  quantity: number,
): SupplierOffer | null {
  let best: { offer: SupplierOffer; price: number; stocked: boolean } | null = null;
  for (const offer of offers) {
    const price = unitPrice(offer, quantity);
    if (price === null) {
      continue;
    }
    const stocked = offer.stock === null || offer.stock >= quantity;
    if (
      best === null ||
      (stocked && !best.stocked) ||
      (stocked === best.stocked && price < best.price)
    ) {
      best = { offer, price, stocked };
    }
  }
  return best?.offer ?? null;
}

/**
 * A price written as text (`0,10 €`, `$1.25`, `1.234,50 €`) as a number;
 * `null` when there is none.
 */
export function parsePrice(text: string): number | null {
  const digits = text.replace(/[^\d.,]/gu, '');
  if (digits === '') {
    return null;
  }
  const comma = digits.lastIndexOf(',');
  const dot = digits.lastIndexOf('.');
  // The separator that comes last is the decimal one.
  const normal =
    comma > dot ? digits.replace(/\./gu, '').replace(',', '.') : digits.replace(/,/gu, '');
  const value = Number(normal);
  return Number.isFinite(value) ? value : null;
}

/** `true` for https pages of the supported distributors (opened in the browser). */
export function isSupplierUrl(url: string): boolean {
  try {
    const parsed = new URL(url);
    return (
      parsed.protocol === 'https:' &&
      /^(?:[\w-]+\.)*(?:mouser|digikey)\.(?:com|de|at|ch|co\.uk|fr|it|es|nl|be|dk|se|fi|no|pl|cz|hu|ie|pt|ca|jp|cn|com\.au|in|sg|kr|tw|hk|mx|com\.br)$/u.test(
        parsed.hostname,
      )
    );
  } catch {
    return false;
  }
}
