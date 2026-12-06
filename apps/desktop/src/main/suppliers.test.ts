import { mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { parseDigikey, parseMouser, SupplierClient, type Cipher } from './suppliers';

const MOUSER = {
  Errors: [],
  SearchResults: {
    NumberOfResult: 2,
    Parts: [
      {
        MouserPartNumber: '603-RC0603FR-0710KL',
        ManufacturerPartNumber: 'RC0603FR-0710KL',
        Manufacturer: 'YAGEO',
        Description: 'Thick Film Resistors - SMD 10K ohm 1%',
        AvailabilityInStock: '1234567',
        Availability: '1234567 In Stock',
        ProductDetailUrl: 'https://www.mouser.de/ProductDetail/603-RC0603FR-0710KL',
        PriceBreaks: [
          { Quantity: 1, Price: '0,09 €', Currency: 'EUR' },
          { Quantity: 100, Price: '0,013 €', Currency: 'EUR' },
          { Quantity: 10, Price: '0,035 €', Currency: 'EUR' },
        ],
      },
      { ManufacturerPartNumber: 'RC0603FR-0710KLX', PriceBreaks: [] },
    ],
  },
};

const DIGIKEY = {
  Product: {
    ManufacturerProductNumber: 'RC0603FR-0710KL',
    Manufacturer: { Id: 13, Name: 'YAGEO' },
    Description: { ProductDescription: 'RES 10K OHM 1% 1/10W 0603' },
    QuantityAvailable: 9_876_543,
    ProductUrl: 'https://www.digikey.de/de/products/detail/yageo/RC0603FR-0710KL/727212',
    ProductVariations: [
      {
        DigiKeyProductNumber: '311-10.0KHRTR-ND',
        PackageType: { Id: 1, Name: 'Tape & Reel (TR)' },
        StandardPricing: [{ BreakQuantity: 5000, UnitPrice: 0.0042 }],
      },
      {
        DigiKeyProductNumber: '311-10.0KHRCT-ND',
        PackageType: { Id: 2, Name: 'Cut Tape (CT)' },
        StandardPricing: [
          { BreakQuantity: 1, UnitPrice: 0.09 },
          { BreakQuantity: 10, UnitPrice: 0.033 },
        ],
      },
    ],
  },
};

const plain: Cipher = {
  available: () => Promise.resolve(false),
  encrypt: (text) => Promise.resolve(`enc:${text}`),
  decrypt: (data) => Promise.resolve(data.replace(/^enc:/u, '')),
};

describe('supplier answers', () => {
  it('reads a Mouser search: exact part numbers, sorted price breaks', () => {
    const [offer, ...rest] = parseMouser(MOUSER, 'rc0603fr-0710kl');
    expect(rest).toHaveLength(0);
    expect(offer?.sku).toBe('603-RC0603FR-0710KL');
    expect(offer?.stock).toBe(1_234_567);
    expect(offer?.currency).toBe('EUR');
    expect(offer?.breaks.map((b) => b.quantity)).toEqual([1, 10, 100]);
    expect(offer?.breaks[2]?.price).toBe(0.013);
  });

  it('reads DigiKey product details, cut tape first', () => {
    const [offer] = parseDigikey(DIGIKEY, 'EUR');
    expect(offer?.sku).toBe('311-10.0KHRCT-ND');
    expect(offer?.manufacturer).toBe('YAGEO');
    expect(offer?.description).toBe('RES 10K OHM 1% 1/10W 0603');
    expect(offer?.stock).toBe(9_876_543);
    expect(offer?.breaks).toEqual([
      { quantity: 1, price: 0.09 },
      { quantity: 10, price: 0.033 },
    ]);
    expect(parseDigikey({}, 'EUR')).toEqual([]);
  });
});

describe('the supplier client', () => {
  it('keeps the keys encrypted and asks both suppliers', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'ew-suppliers-'));
    const asked: string[] = [];
    const fetcher = (url: string): Promise<Response> => {
      asked.push(url.replace(/apiKey=[^&]*/u, 'apiKey=…'));
      const body = url.includes('oauth2')
        ? { access_token: 'token', expires_in: 600 }
        : url.includes('mouser')
          ? MOUSER
          : DIGIKEY;
      return Promise.resolve(new Response(JSON.stringify(body), { status: 200 }));
    };
    const client = new SupplierClient(
      dir,
      plain,
      { mouser: 'https://mouser.test', digikey: 'https://digikey.test' },
      fetcher,
    );
    expect((await client.status()).configured).toEqual({ mouser: false, digikey: false });
    await client.setKeys({
      mouserKey: 'm-key',
      digikeyId: 'id',
      digikeySecret: 'secret',
      currency: 'EUR',
    });
    const stored = readFileSync(join(dir, 'suppliers.json'), 'utf8');
    expect(stored).toContain('enc:m-key');
    expect(stored).not.toContain('"m-key"');
    const [result] = await client.prices(['RC0603FR-0710KL']);
    expect(result?.offers.map((o) => o.supplier)).toEqual(['mouser', 'digikey']);
    expect(asked).toEqual([
      'https://mouser.test/api/v1/search/keyword?apiKey=…',
      'https://digikey.test/v1/oauth2/token',
      'https://digikey.test/products/v4/search/RC0603FR-0710KL/productdetails',
    ]);
    // A second question is answered from the session's cache.
    await client.prices(['RC0603FR-0710KL']);
    expect(asked).toHaveLength(3);
    // The keys come back after a restart; an empty text removes one.
    const again = new SupplierClient(dir, plain);
    expect((await again.status()).configured).toEqual({ mouser: true, digikey: true });
    expect((await again.setKeys({ mouserKey: '' })).configured.mouser).toBe(false);
  });
});
