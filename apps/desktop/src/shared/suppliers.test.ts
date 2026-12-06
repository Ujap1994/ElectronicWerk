import { describe, expect, it } from 'vitest';

import { bestOffer, isSupplierUrl, parsePrice, unitPrice, type SupplierOffer } from './suppliers';

const offer = (
  supplier: 'mouser' | 'digikey',
  stock: number | null,
  breaks: [number, number][],
): SupplierOffer => ({
  supplier,
  sku: `${supplier}-1`,
  mpn: 'RC0603FR-0710KL',
  manufacturer: 'Yageo',
  description: '',
  stock,
  currency: 'EUR',
  breaks: breaks.map(([quantity, price]) => ({ quantity, price })),
  url: 'https://www.mouser.de/x',
});

describe('suppliers', () => {
  it('reads prices written in any locale', () => {
    expect(parsePrice('0,10 €')).toBe(0.1);
    expect(parsePrice('$1.25')).toBe(1.25);
    expect(parsePrice('1.234,50 €')).toBe(1234.5);
    expect(parsePrice('1,234.50')).toBe(1234.5);
    expect(parsePrice('n/a')).toBeNull();
  });

  it('takes the price break the quantity reaches', () => {
    const o = offer('mouser', 100, [
      [1, 0.1],
      [10, 0.05],
      [100, 0.02],
    ]);
    expect(unitPrice(o, 1)).toBe(0.1);
    expect(unitPrice(o, 25)).toBe(0.05);
    expect(unitPrice(o, 1000)).toBe(0.02);
    // Below the minimum order: the first price.
    expect(unitPrice(offer('digikey', 5, [[5, 0.3]]), 2)).toBe(0.3);
  });

  it('prefers an offer with enough stock, then the lower price', () => {
    const cheap = offer('mouser', 3, [[1, 0.01]]);
    const stocked = offer('digikey', 500, [[1, 0.05]]);
    expect(bestOffer([cheap, stocked], 10)).toBe(stocked);
    expect(bestOffer([cheap, stocked], 2)).toBe(cheap);
    expect(bestOffer([], 2)).toBeNull();
  });

  it('opens only the distributors’ https pages', () => {
    expect(isSupplierUrl('https://www.mouser.de/ProductDetail/603-RC0603FR-0710KL')).toBe(true);
    expect(isSupplierUrl('https://www.digikey.com/en/products/detail/x')).toBe(true);
    expect(isSupplierUrl('http://www.mouser.de/')).toBe(false);
    expect(isSupplierUrl('https://mouser.de.evil.com/')).toBe(false);
  });
});
