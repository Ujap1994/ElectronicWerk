/**
 * Plugins in the settings: the installed plugins with their permissions
 * and commands, switched on and off or removed, and new plugins installed
 * from a folder after their permissions were shown.
 */
import { useEffect, useState, useSyncExternalStore, type ReactNode } from 'react';

import type { PluginManifest } from '@shared/plugins';

import { installedPlugins, refreshPlugins } from '../plugins/store';
import { useAppState } from '../state';

function permissionText(manifest: PluginManifest, t: ReturnType<typeof useAppState>['t']): string {
  if (manifest.permissions.includes('edit')) {
    return t('plugins.permissionEdit');
  }
  return manifest.permissions.includes('read')
    ? t('plugins.permissionRead')
    : t('plugins.permissionNone');
}

export function PluginSettings(): ReactNode {
  const { t } = useAppState();
  const plugins = useSyncExternalStore(installedPlugins.subscribe, installedPlugins.get);
  const [offer, setOffer] = useState<{ path: string; manifest: PluginManifest } | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    void refreshPlugins();
  }, []);

  const choose = async (): Promise<void> => {
    setMessage(null);
    const chosen = await window.ew.plugins.choose();
    if (chosen === null) {
      return;
    }
    if ('error' in chosen) {
      setMessage(t('plugins.invalid', { error: chosen.error }));
      return;
    }
    setOffer(chosen);
  };

  const install = async (): Promise<void> => {
    if (offer === null) {
      return;
    }
    const result = await window.ew.plugins.install(offer.path);
    if ('error' in result) {
      setMessage(t('plugins.invalid', { error: result.error }));
    } else {
      installedPlugins.set(result);
      setMessage(t('plugins.installed', { name: offer.manifest.name }));
    }
    setOffer(null);
  };

  return (
    <details className="field field--group plugins" data-testid="plugin-settings">
      <summary className="field__label">{t('plugins.title')}</summary>
      <p className="field__hint">{t('plugins.hint')}</p>
      {plugins.length === 0 ? (
        <p className="field__hint">{t('plugins.none')}</p>
      ) : (
        <ul className="plugins__list">
          {plugins.map(({ manifest, enabled }) => (
            <li key={manifest.id} className="plugins__item" data-testid={`plugin-${manifest.id}`}>
              <div className="plugins__head">
                <strong>{manifest.name}</strong>
                <span className="field__hint">
                  {t('plugins.version', { version: manifest.version })}
                  {manifest.author === ''
                    ? ''
                    : ` · ${t('plugins.by', { author: manifest.author })}`}
                </span>
              </div>
              {manifest.description !== '' && <p className="field__hint">{manifest.description}</p>}
              <p className="field__hint">
                {permissionText(manifest, t)} ·{' '}
                {t('plugins.commands', {
                  list: manifest.commands.map((c) => c.title).join(', '),
                })}
              </p>
              <div className="field__row">
                <label className="plugins__toggle">
                  <input
                    type="checkbox"
                    checked={enabled}
                    data-testid={`plugin-enabled-${manifest.id}`}
                    onChange={(event) => {
                      void window.ew.plugins
                        .setEnabled(manifest.id, event.target.checked)
                        .then((next) => {
                          installedPlugins.set(next);
                        });
                    }}
                  />
                  {t('plugins.enabled')}
                </label>
                <button
                  type="button"
                  className="button button--small"
                  data-testid={`plugin-remove-${manifest.id}`}
                  onClick={() => {
                    void window.ew.plugins.remove(manifest.id).then((next) => {
                      installedPlugins.set(next);
                    });
                  }}
                >
                  {t('plugins.remove')}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {offer !== null && (
        <div className="plugins__offer" data-testid="plugin-offer">
          <strong>
            {t('plugins.confirm', { name: offer.manifest.name, version: offer.manifest.version })}
          </strong>
          {offer.manifest.description !== '' && (
            <p className="field__hint">{offer.manifest.description}</p>
          )}
          <p className="field__hint" data-testid="plugin-offer-permissions">
            {permissionText(offer.manifest, t)} ·{' '}
            {t('plugins.commands', {
              list: offer.manifest.commands.map((c) => c.title).join(', '),
            })}
          </p>
          <div className="field__row">
            <button
              type="button"
              className="button button--small button--primary"
              data-testid="plugin-install-confirm"
              onClick={() => {
                void install();
              }}
            >
              {t('plugins.confirmInstall')}
            </button>
            <button
              type="button"
              className="button button--small"
              onClick={() => {
                setOffer(null);
              }}
            >
              {t('plugins.cancel')}
            </button>
          </div>
        </div>
      )}
      <div className="field__row">
        <button
          type="button"
          className="button button--small"
          data-testid="plugin-install"
          onClick={() => {
            void choose();
          }}
        >
          {t('plugins.install')}
        </button>
        <button
          type="button"
          className="button button--small"
          onClick={() => {
            window.ew.plugins.openFolder();
          }}
        >
          {t('plugins.openFolder')}
        </button>
        {message !== null && (
          <span className="field__hint" role="status" data-testid="plugin-message">
            {message}
          </span>
        )}
      </div>
    </details>
  );
}
