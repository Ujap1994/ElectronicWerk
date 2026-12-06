/**
 * Prices and stock in the settings: the user's own API keys for Mouser and
 * DigiKey and the currency. The keys go to the main process, which keeps
 * them encrypted; the fields only say whether a key is set.
 */
import { useEffect, useState, type ReactNode } from 'react';

import { CURRENCIES, isCurrency, type SupplierStatus } from '@shared/suppliers';

import { useAppState } from '../state';

export function SupplierSettings(): ReactNode {
  const { t } = useAppState();
  const [status, setStatus] = useState<SupplierStatus | null>(null);
  const [mouserKey, setMouserKey] = useState('');
  const [digikeyId, setDigikeyId] = useState('');
  const [digikeySecret, setDigikeySecret] = useState('');
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void window.ew.suppliers.status().then((next) => {
      if (!cancelled) {
        setStatus(next);
      }
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const save = async (patch: Parameters<typeof window.ew.suppliers.setKeys>[0]): Promise<void> => {
    setStatus(await window.ew.suppliers.setKeys(patch));
    setMouserKey('');
    setDigikeyId('');
    setDigikeySecret('');
    setSaved(true);
  };

  const set = (on: boolean | undefined): string =>
    on === true ? t('suppliers.keySet') : t('suppliers.keyMissing');

  return (
    <details className="field field--group suppliers" data-testid="supplier-settings">
      <summary className="field__label">{t('suppliers.title')}</summary>
      <p className="field__hint">{t('suppliers.hint')}</p>
      <label className="field">
        <span className="field__label">
          {t('suppliers.mouserKey')} · {set(status?.configured.mouser)}
        </span>
        <input
          className="field__control"
          type="password"
          autoComplete="off"
          value={mouserKey}
          placeholder={status?.configured.mouser === true ? '••••••••' : ''}
          data-testid="supplier-mouser-key"
          onChange={(event) => {
            setMouserKey(event.target.value);
          }}
        />
      </label>
      <label className="field">
        <span className="field__label">
          {t('suppliers.digikeyId')} · {set(status?.configured.digikey)}
        </span>
        <input
          className="field__control"
          type="password"
          autoComplete="off"
          value={digikeyId}
          placeholder={status?.configured.digikey === true ? '••••••••' : ''}
          data-testid="supplier-digikey-id"
          onChange={(event) => {
            setDigikeyId(event.target.value);
          }}
        />
      </label>
      <label className="field">
        <span className="field__label">{t('suppliers.digikeySecret')}</span>
        <input
          className="field__control"
          type="password"
          autoComplete="off"
          value={digikeySecret}
          placeholder={status?.configured.digikey === true ? '••••••••' : ''}
          data-testid="supplier-digikey-secret"
          onChange={(event) => {
            setDigikeySecret(event.target.value);
          }}
        />
      </label>
      <label className="field">
        <span className="field__label">{t('suppliers.currency')}</span>
        <select
          className="field__control"
          value={status?.currency ?? 'EUR'}
          data-testid="supplier-currency"
          onChange={(event) => {
            const value = event.target.value;
            if (isCurrency(value)) {
              void save({ currency: value });
            }
          }}
        >
          {CURRENCIES.map((currency) => (
            <option key={currency} value={currency}>
              {currency}
            </option>
          ))}
        </select>
      </label>
      <div className="field__row">
        <button
          type="button"
          className="button button--small button--primary"
          disabled={mouserKey === '' && digikeyId === '' && digikeySecret === ''}
          data-testid="supplier-save"
          onClick={() => {
            void save({
              ...(mouserKey === '' ? {} : { mouserKey }),
              ...(digikeyId === '' ? {} : { digikeyId }),
              ...(digikeySecret === '' ? {} : { digikeySecret }),
            });
          }}
        >
          {t('suppliers.save')}
        </button>
        <button
          type="button"
          className="button button--small"
          disabled={status?.configured.mouser !== true && status?.configured.digikey !== true}
          data-testid="supplier-forget"
          onClick={() => {
            void save({ mouserKey: '', digikeyId: '', digikeySecret: '' });
          }}
        >
          {t('suppliers.forget')}
        </button>
        {saved && (
          <span className="field__hint" role="status">
            {t('suppliers.saved')}
          </span>
        )}
      </div>
      {status !== null && !status.encrypted && (
        <p className="field__hint" data-testid="supplier-plain">
          {t('suppliers.notEncrypted')}
        </p>
      )}
    </details>
  );
}
