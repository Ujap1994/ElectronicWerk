/**
 * A stand-in for the Mouser and DigiKey APIs (tests and documentation
 * pictures): a 10 kΩ resistor `RC0603FR-0710KL` at both distributors.
 */
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';

export interface SupplierServer {
  readonly url: string;
  /** Requests so far (`POST /path`, API keys left out). */
  readonly asked: readonly string[];
  close: () => Promise<void>;
}

export async function startSupplierServer(): Promise<SupplierServer> {
  const asked: string[] = [];
  const server: Server = createServer((request, response) => {
    asked.push(
      `${request.method ?? ''} ${(request.url ?? '').replace(/apiKey=[^&]*/u, 'apiKey=…')}`,
    );
    const json = (body: unknown): void => {
      response.writeHead(200, { 'Content-Type': 'application/json' });
      response.end(JSON.stringify(body));
    };
    const url = request.url ?? '';
    if (url.startsWith('/api/v1/search/keyword')) {
      json({
        Errors: [],
        SearchResults: {
          Parts: [
            {
              MouserPartNumber: '603-RC0603FR-0710KL',
              ManufacturerPartNumber: 'RC0603FR-0710KL',
              Manufacturer: 'YAGEO',
              Description: 'Thick Film Resistors - SMD 10 kOhms 1%',
              AvailabilityInStock: '50000',
              ProductDetailUrl: 'https://www.mouser.de/ProductDetail/603-RC0603FR-0710KL',
              PriceBreaks: [
                { Quantity: 1, Price: '0,10 €', Currency: 'EUR' },
                { Quantity: 10, Price: '0,02 €', Currency: 'EUR' },
              ],
            },
          ],
        },
      });
    } else if (url === '/v1/oauth2/token') {
      json({ access_token: 'token', expires_in: 600 });
    } else if (url.includes('/productdetails')) {
      json({
        Product: {
          ManufacturerProductNumber: 'RC0603FR-0710KL',
          Manufacturer: { Name: 'YAGEO' },
          Description: { ProductDescription: 'RES 10K OHM 1% 1/10W 0603' },
          QuantityAvailable: 4,
          ProductUrl: 'https://www.digikey.de/x',
          ProductVariations: [
            {
              DigiKeyProductNumber: '311-10.0KHRCT-ND',
              PackageType: { Name: 'Cut Tape (CT)' },
              StandardPricing: [{ BreakQuantity: 1, UnitPrice: 0.01 }],
            },
          ],
        },
      });
    } else {
      response.writeHead(404);
      response.end();
    }
  });
  await new Promise<void>((resolve) => {
    server.listen(0, '127.0.0.1', resolve);
  });
  const { port } = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${String(port)}`,
    asked,
    close: () =>
      new Promise((resolve) => {
        server.close(() => {
          resolve();
        });
      }),
  };
}
