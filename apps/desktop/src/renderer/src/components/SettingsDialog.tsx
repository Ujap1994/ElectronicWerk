import type { ReactNode } from 'react';

import { LANGUAGES, isLanguage, type LanguageSetting } from '@shared/i18n';
import { WHEEL_ZOOM_SETTINGS, type ThemeSetting, type WorkMode } from '@shared/settings';

import { useAppState } from '../state';
import { AutomationSettings } from '../automation/AutomationSettings';
import { GithubSettings } from '../github/GithubSettings';
import { ProviderSettings } from '../parts/OnlineParts';
import { Modal } from './Modal';
import { ShortcutSettings } from './ShortcutSettings';
import { SupplierSettings } from './SupplierSettings';
import { PluginSettings } from './PluginSettings';

interface SettingsDialogProps {
  readonly onClose: () => void;
  readonly onCheckUpdates: () => void;
}

const THEMES = [
  { value: 'system', label: 'settings.themeSystem' },
  { value: 'light', label: 'settings.themeLight' },
  { value: 'dark', label: 'settings.themeDark' },
] as const satisfies readonly { value: ThemeSetting; label: string }[];

const WORK_MODES = [
  { value: 'beginner', label: 'settings.workModeBeginner' },
  { value: 'advanced', label: 'settings.workModeAdvanced' },
] as const satisfies readonly { value: WorkMode; label: string }[];

function toLanguageSetting(value: string): LanguageSetting {
  return isLanguage(value) ? value : 'system';
}

function toThemeSetting(value: string): ThemeSetting {
  return THEMES.find((theme) => theme.value === value)?.value ?? 'system';
}

export function SettingsDialog({ onClose, onCheckUpdates }: SettingsDialogProps): ReactNode {
  const { t, snapshot, updateSettings, appInfo } = useAppState();
  const { settings } = snapshot;

  return (
    <Modal title={t('settings.title')} onClose={onClose} testId="settings-dialog">
      <label className="field">
        <span className="field__label">{t('settings.language')}</span>
        <select
          className="field__control"
          value={settings.language}
          data-testid="setting-language"
          onChange={(event) => {
            updateSettings({ language: toLanguageSetting(event.target.value) });
          }}
        >
          <option value="system">{t('settings.languageSystem')}</option>
          {LANGUAGES.map((language) => (
            <option key={language} value={language}>
              {t(`languages.${language}`)}
            </option>
          ))}
        </select>
      </label>

      <label className="field">
        <span className="field__label">{t('settings.theme')}</span>
        <select
          className="field__control"
          value={settings.theme}
          data-testid="setting-theme"
          onChange={(event) => {
            updateSettings({ theme: toThemeSetting(event.target.value) });
          }}
        >
          {THEMES.map((theme) => (
            <option key={theme.value} value={theme.value}>
              {t(theme.label)}
            </option>
          ))}
        </select>
      </label>

      <label className="field">
        <span className="field__label">{t('settings.workMode')}</span>
        <select
          className="field__control"
          value={settings.workMode}
          data-testid="setting-work-mode"
          onChange={(event) => {
            const mode = WORK_MODES.find((m) => m.value === event.target.value)?.value;
            updateSettings({ workMode: mode ?? 'beginner' });
          }}
        >
          {WORK_MODES.map((mode) => (
            <option key={mode.value} value={mode.value}>
              {t(mode.label)}
            </option>
          ))}
        </select>
        <span className="field__hint">{t('settings.workModeHint')}</span>
      </label>

      <label className="field">
        <span className="field__label">{t('settings.wheelZoom')}</span>
        <select
          className="field__control"
          value={settings.wheelZoom}
          data-testid="setting-wheel-zoom"
          onChange={(event) => {
            const zoom = WHEEL_ZOOM_SETTINGS.find((z) => z === event.target.value);
            updateSettings({ wheelZoom: zoom ?? 'normal' });
          }}
        >
          <option value="fine">{t('settings.wheelZoomFine')}</option>
          <option value="normal">{t('settings.wheelZoomNormal')}</option>
          <option value="coarse">{t('settings.wheelZoomCoarse')}</option>
        </select>
        <span className="field__hint">{t('settings.wheelZoomHint')}</span>
      </label>

      <ShortcutSettings />

      <SupplierSettings />
      <PluginSettings />

      <fieldset className="field field--group">
        <legend className="field__label">{t('settings.updates')}</legend>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={settings.updates.checkOnStartup}
            data-testid="setting-check-updates"
            onChange={(event) => {
              updateSettings({ updates: { checkOnStartup: event.target.checked } });
            }}
          />
          <span>{t('settings.checkOnStartup')}</span>
        </label>
        {settings.updates.skippedVersion !== null && (
          <div className="field__row" data-testid="skipped-version">
            <span className="field__hint">
              {t('settings.skippedVersion', { version: settings.updates.skippedVersion })}
            </span>
            <button
              type="button"
              className="button button--small"
              onClick={() => {
                updateSettings({ updates: { skippedVersion: null } });
              }}
            >
              {t('settings.resetSkipped')}
            </button>
          </div>
        )}
        <div>
          <button
            type="button"
            className="button"
            data-testid="check-updates-now"
            onClick={onCheckUpdates}
          >
            {t('settings.checkNow')}
          </button>
        </div>
      </fieldset>

      {appInfo.features.github && <GithubSettings />}

      <ProviderSettings />

      <AutomationSettings />
    </Modal>
  );
}
