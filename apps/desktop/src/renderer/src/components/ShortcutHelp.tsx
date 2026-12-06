/**
 * The keys of an editor at a glance (? on the drawing, the context menu or
 * the command palette): its commands with the keys the user set, the keys
 * of the view and the fixed editing keys.
 */
import type { ReactNode } from 'react';

import type { MessageKey } from '@shared/i18n';
import { SHORTCUT_COMMANDS, type ShortcutContext } from '@shared/shortcuts';

import { shortcutLabel } from '../shortcuts';
import { useAppState } from '../state';
import { Modal } from './Modal';

interface Row {
  readonly keys: string;
  readonly label: string;
  readonly id: string;
}

function Section({ title, rows }: { readonly title: string; readonly rows: readonly Row[] }) {
  return (
    <section className="shortcut-help__section">
      <h3 className="shortcut-help__heading">{title}</h3>
      <dl className="shortcut-help__list">
        {rows.map((row) => (
          <div key={row.id} className="shortcut-help__row" data-testid={`shortcut-help-${row.id}`}>
            <dt>
              <kbd className="shortcut-help__key">{row.keys}</kbd>
            </dt>
            <dd className="shortcut-help__label">{row.label}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

export function ShortcutHelp({
  context,
  onClose,
}: {
  readonly context: ShortcutContext;
  readonly onClose: () => void;
}): ReactNode {
  const { t, appInfo } = useAppState();
  const mac = appInfo.platform === 'darwin';
  const mod = mac ? '⌘' : 'Ctrl+';
  const key = (id: string): string => t(`shortcuts.help.keys.${id}` as MessageKey);
  const commands: Row[] = SHORTCUT_COMMANDS.filter((command) => command.context === context).map(
    (command) => ({
      id: command.id,
      keys: shortcutLabel(command.id, mac),
      label: t(`shortcuts.commands.${command.id}` as MessageKey),
    }),
  );
  const view: Row[] = [
    { id: 'fit', keys: 'Home', label: key('fit') },
    { id: 'fitSelection', keys: 'F', label: key('fitSelection') },
    { id: 'zoom', keys: '+ / −', label: key('zoom') },
    { id: 'wheel', keys: t('shortcuts.help.wheel'), label: key('wheel') },
    { id: 'pan', keys: t('shortcuts.help.arrows'), label: key('pan') },
    { id: 'panDrag', keys: t('shortcuts.help.rightDrag'), label: key('panDrag') },
    ...(context === 'board' ? [{ id: 'flipView', keys: 'B', label: key('flipView') }] : []),
    { id: 'menu', keys: t('shortcuts.help.rightClick'), label: key('menu') },
  ];
  const editing: Row[] = [
    { id: 'escape', keys: 'Esc', label: key('escape') },
    { id: 'enter', keys: 'Enter', label: key('enter') },
    { id: 'backspace', keys: mac ? '⌫' : 'Backspace', label: key('backspace') },
    { id: 'delete', keys: mac ? '⌦ / ⌫' : 'Del', label: key('delete') },
    {
      id: 'undo',
      keys: mac ? '⌘Z / ⇧⌘Z' : 'Ctrl+Z / Ctrl+Y',
      label: key('undo'),
    },
    { id: 'selectAll', keys: `${mod}A`, label: key('selectAll') },
    ...(context === 'schematic'
      ? [
          { id: 'clipboard', keys: `${mod}X / C / V / D`, label: key('clipboard') },
          { id: 'find', keys: `${mod}F`, label: key('find') },
        ]
      : []),
    { id: 'palette', keys: `${mod}K`, label: key('palette') },
    { id: 'help', keys: '?', label: key('help') },
  ];
  return (
    <Modal
      title={`${t('shortcuts.help.open')} · ${t(`shortcuts.contexts.${context}`)}`}
      testId="shortcut-help"
      className="dialog--wide"
      onClose={onClose}
    >
      <div className="shortcut-help">
        <Section title={t('shortcuts.help.commands')} rows={commands} />
        <div className="shortcut-help__column">
          <Section title={t('shortcuts.help.view')} rows={view} />
          <Section title={t('shortcuts.help.editing')} rows={editing} />
        </div>
      </div>
      <p className="field__hint">{t('shortcuts.help.hint')}</p>
    </Modal>
  );
}
